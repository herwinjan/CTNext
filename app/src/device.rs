//! Talks to the console over its serial port on two background threads.

use crate::protocol::{self, Control, Display, InputEvent, cmd};
use crate::util::LockExt;
use std::collections::{BTreeMap, VecDeque};
use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::time::{Duration, Instant};

pub enum DeviceCmd {
    SetColor(Control, [u8; 3]),
    Brightness(u8),
    Draw {
        display: Display,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        rgba: Vec<u8>,
    },
    /// Several pictures that appear together: all are sent first, then every screen
    /// is told to show them, so nothing shows half old, half new.
    DrawAll(Vec<Picture>),
    /// Writes "<label>: N ms" to the log, N counted from `since`, once everything
    /// before it has reached the console (to measure how long redrawing takes).
    Timed {
        label: String,
        since: std::time::Instant,
    },
    Vibrate(u8),
    Close,
}

/// One picture for `DrawAll`.
pub struct Picture {
    pub display: Display,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub rgba: Vec<u8>,
}

pub enum DeviceMsg {
    /// `link`: which connection (see `Link::id`); news of an older one is not about this one.
    Connected {
        port: String,
        link: u64,
    },
    /// `busy`: another program holds the port (the Logi service, say), so it may be taken over.
    Disconnected {
        why: String,
        busy: bool,
        link: u64,
    },
    Log(String),
    /// The console did not confirm a picture (or pictures were left out to stay
    /// small): what it shows is not known now.
    Missed,
    /// Presses or touches wait in the link's input (see `Link::take_input`).
    InputReady,
}

#[derive(Clone, Debug)]
pub struct PortInfo {
    pub name: String,
    pub label: String,
    pub is_console: bool,
    /// Which console it is, when it is one.
    pub model: Option<protocol::Model>,
    /// The maker and product numbers of a USB device (for the log: consoles of
    /// one name differ in how their screens are addressed).
    pub usb: Option<(u16, u16)>,
}

/// Lists serial ports, consoles first.
pub fn list_ports() -> Vec<PortInfo> {
    let mut out: Vec<PortInfo> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !p.port_name.starts_with("/dev/tty."))
        .map(|p| {
            let (label, model, usb) = match &p.port_type {
                serialport::SerialPortType::UsbPort(u) => {
                    let product = u.product.clone().unwrap_or_else(|| t!("USB device").into());
                    (format!("{product} ({})", p.port_name), protocol::Model::from_usb(u.vid, u.pid), Some((u.vid, u.pid)))
                }
                _ => (p.port_name.clone(), None, None),
            };
            PortInfo { name: p.port_name, label, is_console: model.is_some(), model, usb }
        })
        .collect();
    out.sort_by_key(|p| !p.is_console);
    out
}

pub struct Device {
    link: Link,
}

/// Presses, turns and touches waiting to be handled, at most.
pub const INPUT_CAP: usize = 256;

/// Presses, turns and touches on their way from the console to the engine: one
/// bounded queue all the way. The reader never waits for room (it also passes on the
/// console's confirmations): when the queue is full, new input is left out and that
/// is noted beside the queue, and the engine is woken right away, so it lets go of
/// everything held without needing more input.
pub struct Input {
    buf: Mutex<InputBuf>,
    /// a wake-up is on its way to the engine (so there is never more than one)
    woken: AtomicBool,
}

#[derive(Default)]
struct InputBuf {
    /// each with the moment it came in (to keep it apart from a profile switch after it)
    events: VecDeque<(Instant, InputEvent)>,
    lost: bool,
}

/// What the engine takes from the input in one go.
#[derive(Debug, Default)]
pub struct Taken {
    pub events: Vec<InputEvent>,
    /// input was left out: what is held down is not known (the waiting rest is dropped too)
    pub lost: bool,
    /// more is waiting: come back straight away
    pub more: bool,
}

impl Input {
    fn new() -> Input {
        Input { buf: Mutex::new(InputBuf::default()), woken: AtomicBool::new(false) }
    }

    /// From the reader; never waits. True when the engine must be woken now.
    fn push(&self, ev: InputEvent) -> bool {
        {
            let mut b = self.buf.lk();
            if b.events.len() >= INPUT_CAP {
                b.lost = true;
            } else {
                b.events.push_back((Instant::now(), ev));
            }
        }
        !self.woken.swap(true, Ordering::SeqCst)
    }

    /// For the engine: at most `max` events, in order.
    pub fn take(&self, max: usize) -> Taken {
        self.take_before(None, max)
    }

    /// Only what came in before `at` (all, for None): input from before a profile
    /// switch is handled under the profile it was meant for.
    pub fn take_before(&self, at: Option<Instant>, max: usize) -> Taken {
        if at.is_none() {
            self.woken.store(false, Ordering::SeqCst);
        }
        let mut b = self.buf.lk();
        if std::mem::take(&mut b.lost) {
            b.events.clear();
            return Taken { lost: true, ..Default::default() };
        }
        let before = b.events.iter().take(max).take_while(|(t, _)| at.is_none_or(|a| *t < a)).count();
        let events = b.events.drain(..before).map(|(_, e)| e).collect();
        Taken { events, lost: false, more: !b.events.is_empty() }
    }
}

/// What the console should show and do next. It is kept small however fast the
/// engine asks: one picture per place (a newer one replaces the waiting one), one
/// colour per lamp, one brightness, a few buzzes. The worker takes it all at once
/// and sends it without holding the lock.
#[derive(Default)]
struct Wanted {
    /// one per place (screen, x, y, size), oldest first
    pictures: Vec<Picture>,
    bytes: usize,
    colors: BTreeMap<u8, [u8; 3]>,
    brightness: Option<u8>,
    buzz: VecDeque<u8>,
    timed: Vec<(String, Instant)>,
    /// pictures were left out to stay small: everything must be sent again
    overflowed: bool,
}

const MAX_PICTURES: usize = 64;
/// About 5 full sets of the console's screens (480x270 + 240x240 RGBA each).
const MAX_BYTES: usize = 4 << 20;
const MAX_BUZZ: usize = 8;

impl Wanted {
    /// Puts a command in; true for "close".
    fn put(&mut self, c: DeviceCmd) -> bool {
        match c {
            DeviceCmd::SetColor(control, rgb) => {
                if let Some(id) = control.device_id() {
                    self.colors.insert(id, rgb);
                }
            }
            DeviceCmd::Brightness(b) => self.brightness = Some(b),
            DeviceCmd::Vibrate(p) => {
                if self.buzz.len() >= MAX_BUZZ {
                    self.buzz.pop_front();
                }
                self.buzz.push_back(p);
            }
            DeviceCmd::Draw { display, x, y, w, h, rgba } => self.picture(Picture { display, x, y, w, h, rgba }),
            DeviceCmd::DrawAll(pictures) => pictures.into_iter().for_each(|p| self.picture(p)),
            DeviceCmd::Timed { label, since } => {
                if self.timed.len() < 8 {
                    self.timed.push((label, since));
                }
            }
            DeviceCmd::Close => return true,
        }
        false
    }

    fn picture(&mut self, p: Picture) {
        let place = |q: &Picture| (q.display.id, q.x, q.y, q.w, q.h);
        if let Some(i) = self.pictures.iter().position(|q| place(q) == place(&p)) {
            self.bytes -= self.pictures.remove(i).rgba.len();
        }
        self.bytes += p.rgba.len();
        self.pictures.push(p);
        while self.pictures.len() > MAX_PICTURES || self.bytes > MAX_BYTES {
            let old = self.pictures.remove(0);
            self.bytes -= old.rgba.len();
            self.overflowed = true;
        }
    }
}

struct Shared {
    /// Tells this connection apart from earlier ones (their late news is not about this one).
    id: u64,
    wanted: Mutex<Wanted>,
    input: Input,
    /// one token: "there is something new" (more tokens are not needed)
    wake: SyncSender<()>,
    stop: AtomicBool,
}

/// How the engine hands things to the console. Never blocks: newer things replace
/// older waiting ones; "close" goes before everything.
#[derive(Clone)]
pub struct Link(Arc<Shared>);

impl Link {
    pub(crate) fn new() -> (Link, Receiver<()>) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let (wake, woken) = mpsc::sync_channel(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        (Link(Arc::new(Shared { id, wanted: Mutex::new(Wanted::default()), input: Input::new(), wake, stop: AtomicBool::new(false) })), woken)
    }

    /// Which connection this is (each new one gets a higher number).
    pub fn id(&self) -> u64 {
        self.0.id
    }

    pub fn send(&self, c: DeviceCmd) {
        if self.0.wanted.lk().put(c) {
            self.0.stop.store(true, Ordering::SeqCst);
        }
        let _ = self.0.wake.try_send(());
    }

    /// What waits to go to the console: the screens of its pictures, and the buttons
    /// whose lamps are set (for tests of the engine).
    #[cfg(test)]
    pub fn waiting(&self) -> (Vec<[u8; 2]>, Vec<u8>) {
        let w = self.0.wanted.lk();
        (w.pictures.iter().map(|p| p.display.id).collect(), w.colors.keys().copied().collect())
    }

    /// As the reader does it (for tests of the engine).
    #[cfg(test)]
    pub fn push_input(&self, ev: InputEvent) -> bool {
        self.0.input.push(ev)
    }

    /// Input from the console waiting to be handled (see `Input`).
    pub fn take_input(&self, max: usize) -> Taken {
        self.0.input.take(max)
    }

    /// Input that came in before `at` (see `Input::take_before`).
    pub fn take_input_before(&self, at: Instant, max: usize) -> Taken {
        self.0.input.take_before(Some(at), max)
    }

    fn take(&self) -> Wanted {
        std::mem::take(&mut *self.0.wanted.lk())
    }

    fn stopped(&self) -> bool {
        self.0.stop.load(Ordering::SeqCst)
    }
}

/// Waits for the console's confirmation of `id`, at most `limit`, in short bits so a
/// close is noticed at once. Err(()) = closing.
fn wait_ack(acks: &Receiver<u8>, id: u8, limit: Duration, stopped: &dyn Fn() -> bool) -> Result<bool, ()> {
    let deadline = Instant::now() + limit;
    loop {
        if stopped() {
            return Err(());
        }
        let Some(left) = deadline.checked_duration_since(Instant::now()) else { return Ok(false) };
        match acks.recv_timeout(left.min(Duration::from_millis(50))) {
            Ok(t) if t == id => return Ok(true),
            Ok(_) | Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(false),
        }
    }
}

/// Pictures the console did not (fully) confirm, in a row. A picture is one whole
/// update: if any part of it goes unconfirmed, it counts as missed, and only a
/// picture confirmed in full counts as good again.
#[derive(Default)]
struct Misses(u32);

impl Misses {
    const LIMIT: u32 = 3;

    /// After one picture: Ok(true) = tell the engine (it sends everything again);
    /// Err = so many in a row that the connection is started afresh.
    fn after(&mut self, confirmed: bool) -> Result<bool, String> {
        if confirmed {
            self.0 = 0;
            return Ok(false);
        }
        self.0 += 1;
        if self.0 >= Self::LIMIT { Err(t!("The console no longer confirms pictures").into()) } else { Ok(true) }
    }
}

impl Device {
    /// Connects in the background; everything the console says goes to `emit`.
    pub fn connect(port: String, emit: impl Fn(DeviceMsg) + Send + Sync + 'static) -> Device {
        let emit: Arc<dyn Fn(DeviceMsg) + Send + Sync> = Arc::new(emit);
        // news about the connection (few messages; input goes through `Input`)
        let (out, out_rx) = mpsc::channel::<DeviceMsg>();
        let news = emit.clone();
        std::thread::spawn(move || {
            for m in out_rx {
                news(m);
            }
        });
        let wake = Arc::new(|| {});
        let (link, woken) = Link::new();
        let worker_link = link.clone();
        std::thread::spawn(move || {
            let w = wake.clone();
            let result = match open(&port) {
                Ok(p) => run(p, &port, &worker_link, woken, &out, emit, move || w()).map_err(|e| (e, false)),
                Err(e) => Err(e),
            };
            let (why, busy) = match result {
                Ok(()) => (t!("Connection closed").to_string(), false),
                Err(e) => e,
            };
            let _ = out.send(DeviceMsg::Disconnected { why, busy, link: worker_link.id() });
            wake();
        });
        Device { link }
    }

    pub fn link(&self) -> Link {
        self.link.clone()
    }

    pub fn send(&self, c: DeviceCmd) {
        self.link.send(c);
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.link.send(DeviceCmd::Close);
    }
}

fn handshake(port: &mut Box<dyn serialport::SerialPort>) -> Result<(), String> {
    for attempt in 0..2 {
        if attempt == 1 {
            // The console may still be in frame mode from an earlier session.
            let _ = port.write_all(&protocol::CLOSE_FRAME);
            std::thread::sleep(Duration::from_millis(300));
            let _ = port.clear(serialport::ClearBuffer::Input);
        }
        port.write_all(protocol::UPGRADE_REQUEST).map_err(|e| t!("Writing failed: {e}", e = e))?;
        let start = Instant::now();
        let mut got = Vec::new();
        let mut buf = [0u8; 256];
        while start.elapsed() < Duration::from_millis(1500) {
            match port.read(&mut buf) {
                Ok(n) if n > 0 => {
                    got.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&got);
                    if text.contains("HTTP/1.1") && (text.contains("\r\n\r\n") || text.contains("\n\n")) {
                        return Ok(());
                    }
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => return Err(t!("Reading failed: {e}", e = e)),
            }
        }
    }
    Err(t!("The device did not answer the greeting").into())
}

/// Opens the port; the error says whether another program holds it (true).
fn open(port_name: &str) -> Result<Box<dyn serialport::SerialPort>, (String, bool)> {
    serialport::new(port_name, 256_000).timeout(Duration::from_millis(50)).open().map_err(|e| {
        // the system's own words (English), not our translated text, decide "busy"
        let busy = e.to_string().to_lowercase().contains("busy") || e.to_string().contains("exclusive");
        if busy {
            (t!("Port busy: another program (e.g. the Logi service) is using the device. ({e})", e = e).to_string(), true)
        } else {
            (t!("Cannot open {port_name}: {e}", port_name = port_name, e = e).to_string(), false)
        }
    })
}

fn run(
    mut port: Box<dyn serialport::SerialPort>,
    port_name: &str,
    link: &Link,
    woken: Receiver<()>,
    out: &Sender<DeviceMsg>,
    emit: Arc<dyn Fn(DeviceMsg) + Send + Sync>,
    wake: impl Fn() + Send + Sync + 'static,
) -> Result<(), String> {
    handshake(&mut port)?;
    let _ = out.send(DeviceMsg::Connected { port: port_name.to_string(), link: link.id() });
    wake();

    let stop = Arc::new(AtomicBool::new(false));
    let (ack_tx, ack_rx) = mpsc::sync_channel::<u8>(64);
    let mut reader = port.try_clone().map_err(|e| t!("Cloning the port failed: {e}", e = e))?;
    let reader_out = out.clone();
    let reader_stop = stop.clone();
    let reader_alive = Arc::new(AtomicBool::new(true));
    let alive = reader_alive.clone();
    let wake = Arc::new(wake);
    let reader_wake = wake.clone();
    let reader_link = link.clone();
    std::thread::spawn(move || {
        let mut parser = protocol::FrameParser::default();
        let mut buf = [0u8; 1024];
        while !reader_stop.load(Ordering::Relaxed) {
            match reader.read(&mut buf) {
                Ok(n) if n > 0 => {
                    for payload in parser.push(&buf[..n]) {
                        if let Some(ev) = protocol::decode(&payload) {
                            if let InputEvent::Reply { transaction, .. } = &ev {
                                // (old confirmations nobody waits for are simply dropped)
                                let _ = ack_tx.try_send(*transaction);
                            }
                            // never waits; wakes the engine once, also when input was left out
                            if reader_link.0.input.push(ev) {
                                emit(DeviceMsg::InputReady);
                            }
                            reader_wake();
                        }
                    }
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => {
                    let _ = reader_out.send(DeviceMsg::Log(t!("Read error: {e}", e = e)));
                    break;
                }
            }
        }
        alive.store(false, Ordering::Relaxed);
    });

    let mut txn: u8 = 0;
    let mut send = |port: &mut Box<dyn serialport::SerialPort>, command: u8, data: &[u8]| -> Result<u8, String> {
        txn = txn.wrapping_add(1);
        if txn == 0 {
            txn = 1;
        }
        let msg = protocol::message(command, txn, data);
        port.write_all(&protocol::frame(&msg)).map_err(|e| t!("Writing failed: {e}", e = e))?;
        Ok(txn)
    };
    let stopped = || link.stopped();
    let ack = |id: u8| wait_ack(&ack_rx, id, Duration::from_millis(800), &stopped).map_err(|()| String::new());
    let mut misses = Misses::default();

    // Ask who we are talking to; replies show up in the log.
    send(&mut port, cmd::SERIAL, &[])?;
    send(&mut port, cmd::VERSION, &[])?;

    let result = loop {
        if link.stopped() {
            break Ok(());
        }
        if !reader_alive.load(Ordering::Relaxed) {
            break Err(t!("The device was unplugged").to_string());
        }
        match woken.recv_timeout(Duration::from_millis(200)) {
            Ok(()) => {}
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break Ok(()),
        }
        // everything wanted now, in one go; new wishes collect meanwhile
        let w = link.take();
        if w.overflowed {
            let _ = out.send(DeviceMsg::Missed);
        }
        // an empty error means "closing": checked between frames and while waiting
        let r: Result<(), String> = (|| {
            if let Some(b) = w.brightness {
                send(&mut port, cmd::BRIGHTNESS, &[b.min(10)])?;
            }
            for (id, rgb) in &w.colors {
                if stopped() {
                    return Err(String::new());
                }
                send(&mut port, cmd::SET_COLOR, &[*id, rgb[0], rgb[1], rgb[2]])?;
            }
            if !w.pictures.is_empty() {
                // all pictures first, then each screen shows them at once; it counts
                // as shown only when every part of it was confirmed
                while ack_rx.try_recv().is_ok() {}
                let mut ok = true;
                for p in &w.pictures {
                    if stopped() {
                        return Err(String::new());
                    }
                    let data = protocol::framebuffer_data(p.display, p.x, p.y, p.w, p.h, &p.rgba);
                    let id = send(&mut port, cmd::FRAMEBUFFER, &data)?;
                    ok &= ack(id)?;
                }
                let mut shown: Vec<[u8; 2]> = Vec::new();
                for p in &w.pictures {
                    if !shown.contains(&p.display.id) {
                        if stopped() {
                            return Err(String::new());
                        }
                        shown.push(p.display.id);
                        let id = send(&mut port, cmd::DRAW, &p.display.id)?;
                        ok &= ack(id)?;
                    }
                }
                if misses.after(ok)? {
                    let _ = out.send(DeviceMsg::Missed);
                }
            }
            for p in &w.buzz {
                send(&mut port, cmd::VIBRATE, &[*p])?;
            }
            for (label, since) in &w.timed {
                let _ = out.send(DeviceMsg::Log(format!("{label}: {} ms", since.elapsed().as_millis())));
            }
            Ok(())
        })();
        match r {
            Ok(()) => {}
            Err(e) if e.is_empty() => break Ok(()),
            Err(e) => break Err(e),
        }
    };
    stop.store(true, Ordering::Relaxed);
    let _ = port.write_all(&protocol::CLOSE_FRAME);
    let _ = port.flush();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(x: u16, v: u8) -> Picture {
        Picture { display: protocol::DISPLAY_CENTER, x, y: 0, w: 90, h: 90, rgba: vec![v; 90 * 90 * 4] }
    }

    #[test]
    fn thousands_of_updates_stay_small_and_the_newest_wins() {
        let (link, _woken) = Link::new();
        for i in 0..5000u32 {
            // 12 keys, over and over, each with a new picture
            link.send(DeviceCmd::Draw {
                display: protocol::DISPLAY_CENTER,
                x: (i % 4) as u16 * 90,
                y: ((i / 4) % 3) as u16 * 90,
                w: 90,
                h: 90,
                rgba: vec![(i % 251) as u8; 90 * 90 * 4],
            });
            link.send(DeviceCmd::SetColor(Control::Round((i % 8) as u8), [i as u8, 0, 0]));
            link.send(DeviceCmd::Vibrate(1));
        }
        let w = link.take();
        assert_eq!(w.pictures.len(), 12);
        assert!(w.bytes <= MAX_BYTES && w.colors.len() == 8 && w.buzz.len() <= MAX_BUZZ);
        assert!(!w.overflowed);
        // the last picture of each place is the one kept
        let last = w.pictures.last().unwrap();
        assert_eq!((last.x, last.y, last.rgba[0]), (270, 90, (4999 % 251) as u8));
        // and every place holds its own newest picture (place of update i: x = i % 4, y = (i / 4) % 3)
        for p in &w.pictures {
            let newest = (0..5000u32).rev().find(|i| (i % 4) as u16 * 90 == p.x && ((i / 4) % 3) as u16 * 90 == p.y).unwrap();
            assert_eq!(p.rgba[0], (newest % 251) as u8);
        }
        // pictures of ever new places: the oldest go, and the engine is told to send all again
        let (link, _woken) = Link::new();
        for i in 0..500u16 {
            link.send(DeviceCmd::Draw { display: protocol::DISPLAY_CENTER, x: i, y: 0, w: 90, h: 90, rgba: vec![0; 90 * 90 * 4] });
        }
        let w = link.take();
        assert!(w.pictures.len() <= MAX_PICTURES && w.bytes <= MAX_BYTES && w.overflowed);
    }

    #[test]
    fn input_stays_bounded_and_a_lost_release_is_noticed_without_more_input() {
        let input = Input::new();
        let mut wakes = 0;
        // 4096 presses while the engine is busy: only one wake-up, at most INPUT_CAP kept
        for _ in 0..4096 {
            if input.push(InputEvent::Pressed(Control::Round(0))) {
                wakes += 1;
            }
        }
        assert_eq!(wakes, 1);
        assert!(input.buf.lk().events.len() <= INPUT_CAP);
        // the release that mattered was among what was left out; then all is quiet.
        // The one wake-up already on its way brings the engine here, which learns of it:
        let t = input.take(64);
        assert!(t.lost && t.events.is_empty());
        // and starts clean
        let t = input.take(64);
        assert!(!t.lost && t.events.is_empty() && !t.more);
        // in order, a batch at a time
        for i in 0..100u8 {
            input.push(InputEvent::Turned(Control::Knob(0), i as i8));
        }
        let t = input.take(64);
        assert!(t.more && t.events.len() == 64 && matches!(t.events[0], InputEvent::Turned(_, 0)));
        assert!(input.push(InputEvent::Pressed(Control::Round(1))), "after a take the next input wakes again");
    }

    #[test]
    fn closing_is_seen_at_once_also_while_waiting_for_a_confirmation() {
        let (link, _woken) = Link::new();
        link.send(DeviceCmd::DrawAll(vec![pic(0, 1), pic(90, 1)]));
        link.send(DeviceCmd::Close);
        assert!(link.stopped());
        let (_acks_tx, acks) = mpsc::sync_channel::<u8>(4);
        let l2 = link.clone();
        // Err (closed), not Ok(false) (waited out the limit): the closing was seen first
        assert_eq!(wait_ack(&acks, 7, Duration::from_secs(60), &|| l2.stopped()), Err(()));
        // and without closing, a missing confirmation ends with "not confirmed"
        let (link, _w) = Link::new();
        assert_eq!(wait_ack(&acks, 7, Duration::from_millis(120), &|| link.stopped()), Ok(false));
    }

    #[test]
    fn half_confirmed_pictures_still_end_in_a_fresh_connection() {
        // each picture: the picture data unconfirmed, its "show" confirmed
        let mut m = Misses::default();
        let picture = |m: &mut Misses| {
            let (data, show) = (false, true);
            m.after(data && show)
        };
        assert_eq!(picture(&mut m), Ok(true));
        assert_eq!(picture(&mut m), Ok(true));
        assert!(picture(&mut m).is_err());
        // a fully confirmed picture in between starts the count again
        let mut m = Misses::default();
        assert_eq!(m.after(false), Ok(true));
        assert_eq!(m.after(true), Ok(false));
        assert_eq!(m.after(false), Ok(true));
        assert_eq!(m.after(false), Ok(true));
        assert!(m.after(false).is_err());
    }
}
