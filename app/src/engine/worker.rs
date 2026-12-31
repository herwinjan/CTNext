//! The worker thread itself: takes in messages and console input, runs actions on the computer and keeps the console's screens and lamps up to date.

use super::*;

pub(super) fn draw(dev: &crate::device::Link, display: protocol::Display, x: u16, y: u16, c: Canvas) {
    dev.send(DeviceCmd::Draw { display, x, y, w: c.w as u16, h: c.h as u16, rgba: c.rgba });
}

pub(super) fn key_pos(live: &Live, i: usize) -> (protocol::Display, u16, u16) {
    let (col, row) = ((i % 4) as u16, (i / 4) as u16);
    if live.combined { (protocol::DISPLAY_MAIN, 60 + col * 90, row * 90) } else { (protocol::DISPLAY_CENTER, col * 90, row * 90) }
}

pub(super) fn strip_pos(live: &Live, right: bool) -> (protocol::Display, u16) {
    match (live.combined, right) {
        (true, false) => (protocol::DISPLAY_MAIN, 0),
        (true, true) => (protocol::DISPLAY_MAIN, 420),
        (false, false) => (protocol::DISPLAY_LEFT, 0),
        (false, true) => (protocol::DISPLAY_RIGHT, 0),
    }
}

pub struct Engine {
    pub live: Arc<Mutex<Live>>,
    pub tx: Sender<EngineIn>,
}

impl Engine {
    /// `ui` receives connection news; `wake` asks the window to repaint.
    pub fn start(live: Arc<Mutex<Live>>, ui: Sender<DeviceMsg>, wake: impl Fn() + Send + 'static) -> Engine {
        let (tx, rx) = mpsc::channel();
        let l = live.clone();
        // without its worker the console stays dark; the log says why (no crash at start)
        if let Err(e) = std::thread::Builder::new().name("ctnext-console".into()).spawn({
            let tx = tx.clone();
            move || run(l, rx, tx, ui, wake)
        }) {
            crate::util::logfile::write(&format!("The console worker could not start: {e}"));
        }
        Engine { live, tx }
    }

    pub fn send(&self, m: EngineIn) {
        let _ = self.tx.send(m);
    }
}

/// A macro's view of CTnext: console steps through the worker, the rest on the Mac.
pub(super) struct MacroWorld {
    live: Arc<Mutex<Live>>,
    me: Sender<EngineIn>,
    stop: u64,
    /// The profile it started in, until the macro switches apps itself.
    tied_to: Option<usize>,
    lightroom: bool,
    /// The app in front when the macro was asked for.
    start: Option<actions::FrontApp>,
}

impl MacroWorld {
    /// `stop`: the stop version when the macro was asked for (a stop since then ends it).
    /// `start`: the app in front when it was asked for; `profile`: the profile it was
    /// asked for in (when another one is on by now, the macro stops before it begins).
    pub(super) fn new(
        live: Arc<Mutex<Live>>,
        me: Sender<EngineIn>,
        lightroom: bool,
        stop: u64,
        start: Option<actions::FrontApp>,
        profile: usize,
    ) -> MacroWorld {
        MacroWorld { live, me, stop, tied_to: Some(profile), lightroom, start }
    }
}

/// How long a macro waits for the console worker to do a step...
pub(super) const STEP_TIMEOUT: Duration = Duration::from_secs(2);
/// ...and the worker no longer does it after this (well before the macro gives up).
pub(super) const STEP_DEADLINE: Duration = Duration::from_millis(1500);

impl crate::macros::World for MacroWorld {
    fn console(&mut self, a: &Action) -> bool {
        let (done, heard) = mpsc::channel();
        let step = EngineIn::Step { action: a.clone(), done, stop: self.stop, profile: self.tied_to, deadline: Instant::now() + STEP_DEADLINE };
        let after = if self.me.send(step).is_ok() { heard.recv_timeout(STEP_TIMEOUT).ok().flatten() } else { None };
        // a step that switched the profile itself: the rest of the macro belongs to the profile
        // that step made (as the worker saw it right then; a later switch by someone else
        // still stops the macro)
        if let Some(p) = after
            && self.tied_to.is_some()
            && matches!(a, Action::GotoProfile { .. } | Action::MainProfile | Action::Back)
        {
            self.tied_to = Some(p);
        }
        after.is_some()
    }
    fn computer(&mut self, a: &Action) -> Result<(), String> {
        // the next steps count on the app being there: wait for macOS's answer
        if let Action::OpenApp { name, front_only } = a {
            // (brought forward it is there at once; the next steps wait for the front app)
            if *front_only && actions::bring_forward(name) {
                return Ok(());
            }
            return actions::open_app_and_wait(name, Duration::from_secs(10));
        }
        let a = if self.lightroom { crate::lightroom::route(a, crate::lightroom::running_version()) } else { a.clone() };
        actions::run(&a)
    }
    fn front(&mut self) -> Option<actions::FrontApp> {
        actions::front_app()
    }
    fn start_app(&mut self) -> Option<actions::FrontApp> {
        self.start.clone()
    }
    fn cancelled(&mut self) -> bool {
        crate::macros::stop_version() != self.stop || self.tied_to.is_some_and(|p| p != self.live.lk().profile)
    }
    fn left_app(&mut self) {
        self.tied_to = None;
    }
    fn sleep(&mut self, d: Duration) {
        std::thread::sleep(d);
    }
    fn log(&mut self, line: String) {
        self.live.lk().logs.push(line);
    }
}

/// Messages handled per round of the worker.
pub(super) const MAX_BATCH: usize = 64;
/// Log lines kept for the window; more are counted, not kept.
pub(super) const MAX_LOGS: usize = 200;

/// What is held or touched is not known any more (console gone, input left out):
/// let go of everything, so no key or the Mac's Fn stays down, and stop macros.
pub(super) fn forget_input(l: &mut Live, fx: &mut Fx) {
    l.touches.clear();
    l.touch_began.clear();
    l.pressed.clear();
    l.wheel_touch = None;
    l.wheel_last = None;
    l.wheel_two = None;
    l.fn_down_at = None;
    l.fn_action_by = None;
    if l.keyboard_held.take().is_some() {
        fx.all = true;
    }
    // a page shown while a button was held: the one before
    if let Some(peek) = l.peek {
        fx.all |= l.end_peek(peek.by);
    }
    if l.fn_held_by.take().is_some() {
        fx.all = true;
    }
    if l.mac_fn_by.take().is_some() {
        // never leave the Mac's Fn key stuck
        fx.push_mac_fn(false);
    }
    // nor a held modifier
    for (_, key) in l.holding.drain() {
        fx.push_hold((key, false));
    }
    // what was asked before but not done yet is off too (macros above all); the
    // key releases stay
    fx.ops.retain(|o| matches!(o, Op::MacFn(_) | Op::Hold(..)));
    crate::macros::stop_all();
}

/// Handles what was taken from the console's input; input that was left out means
/// nothing held is known any more.
pub(super) fn handle_taken(l: &mut Live, taken: crate::device::Taken, fx: &mut Fx) {
    if taken.lost {
        forget_input(l, fx);
        l.logs.push(t!("The console sent more than CTnext could keep up with; all held keys were released").into());
        fx.all = true;
    }
    for ev in taken.events {
        handle_input(l, ev, fx);
    }
}

/// What CTnext's plug-in in Premiere Pro said: in the log, and what it could not do
/// also on the wheel, as Lightroom's messages are.
pub(super) fn premiere_note(l: &mut Live, note: crate::premiere_link::Note, fx: &mut Fx) {
    use crate::premiere_link::Note;
    match note {
        Note::Hello { version, premiere } => {
            l.logs.push(t!("Premiere Pro link connected (Premiere {premiere}, plug-in {version})", premiere = premiere, version = version.to_string()));
            if version < crate::premiere_link::LINK_VERSION {
                l.logs.push(crate::premiere_link::status());
            }
        }
        Note::Error(text) => {
            // (the plug-in speaks English: said in the chosen language where known)
            let text = crate::i18n::tr_message(&text);
            l.logs.push(format!("Premiere Pro: {text}"));
            l.wheel_note = ("Premiere Pro".into(), text);
            l.wheel_icon = Default::default();
            fx.wheel = true;
        }
        Note::Done { control, value, ms } => {
            let name = crate::premiere_link::label(&control);
            if ms >= crate::premiere_link::SLOW_MS {
                l.logs.push(t!("Premiere Pro: {name} took {ms} ms in Premiere", name = name, ms = ms.to_string()));
            }
            if crate::premiere_link::worth_logging(&mut l.premiere_logged, &control, Instant::now()) {
                l.logs.push(format!("Premiere Pro: {name} = {value}"));
            }
            // what the setting became, on the wheel's screen (not over a wheel page
            // the user is on)
            if l.wheel_page.is_none() && !value.is_empty() {
                l.wheel_note = (name, value);
                fx.wheel = true;
            }
        }
        Note::Closed => l.logs.push(t!("Premiere Pro link closed").into()),
        Note::Said(text) => l.logs.push(format!("Premiere Pro: {text}")),
        Note::Report(lines) => {
            l.logs.push(t!("Premiere Pro report ({p0} lines):", p0 = lines.len().to_string()));
            l.logs.extend(lines.into_iter().map(|line| format!("  {line}")));
        }
    }
}

/// Whether an action may go now, for the profile it was asked for in: Lightroom
/// control only in a Lightroom profile and only while Lightroom is in front. Some(is
/// that a Lightroom profile) when it may go, None when not.
pub(super) fn lightroom_gate(profile_app: &str, front: Option<&actions::FrontApp>, a: &Action) -> Option<bool> {
    let lightroom_profile = crate::lightroom::is_classic(profile_app);
    let lightroom_front = !lightroom_profile || front.is_some_and(|f| actions::app_matches(profile_app, f));
    (lightroom_front && (lightroom_profile || !matches!(a, Action::Lightroom { .. }))).then_some(lightroom_profile)
}

/// The app in front changed (None: macOS can't say now): remember it for new macros,
/// and follow it with the profile.
pub(super) fn front_changed(l: &mut Live, front: Option<actions::FrontApp>, fx: &mut Fx) {
    l.front = front.clone();
    let Some(name) = front else { return };
    if l.follow_front(&name) {
        fx.all = true;
        fx.timed = Some((t!("Profile switch to {p0}", p0 = l.prof().name), Instant::now()));
    }
    let off = l.crop.is_some() && !crate::lightroom::is_classic(&l.prof().app);
    if off {
        fx.all |= l.follow_lightroom(&Default::default());
    }
}

/// Sends pictures again that the console should already show (issue #9: now and then
/// its wheel stayed black, although the console had confirmed the picture). CTnext
/// sends only what changed, so such a screen stayed dark until its picture changed.
/// The clock is passed in, so this is tested without waiting.
#[derive(Default)]
pub(super) struct Refresh {
    /// Everything once more, a moment after the console came on.
    all_at: Option<Instant>,
    /// The wheel again, also when nothing on it changed.
    wheel_at: Option<Instant>,
}

impl Refresh {
    /// A console just connected or lit up is still busy starting its screens.
    pub(super) const AFTER_START: Duration = Duration::from_secs(3);
    /// A dark wheel stays dark for at most this long.
    pub(super) const WHEEL_EVERY: Duration = Duration::from_secs(60);

    /// The console came on (connected, or lit up after the Mac slept).
    pub(super) fn started(&mut self, now: Instant) {
        self.all_at = Some(now + Self::AFTER_START);
        self.wheel_at = Some(now + Self::WHEEL_EVERY);
    }

    /// The console is gone: nothing to send again.
    pub(super) fn stop(&mut self) {
        *self = Refresh::default();
    }

    /// When the worker must wake up for this, if at all.
    pub(super) fn next(&self) -> Option<Instant> {
        [self.all_at, self.wheel_at].into_iter().flatten().min()
    }

    /// What is due at `now`: (everything, the wheel). The wheel then comes again a
    /// minute later; everything only once per start.
    pub(super) fn due(&mut self, now: Instant) -> (bool, bool) {
        let all = self.all_at.is_some_and(|at| now >= at);
        if all {
            self.all_at = None;
        }
        let wheel = self.wheel_at.is_some_and(|at| now >= at);
        if wheel || all {
            self.wheel_at = Some(now + Self::WHEEL_EVERY);
        }
        (all, wheel && !all)
    }
}

pub(super) fn run(live: Arc<Mutex<Live>>, rx: Receiver<EngineIn>, me: Sender<EngineIn>, ui: Sender<DeviceMsg>, wake: impl Fn()) {
    let renderer = Renderer::new();
    let mut dev: Option<crate::device::Link> = None;
    let mut online = false;
    let mut wheel_pending = false;
    let mut last_wheel = Instant::now() - Duration::from_secs(1);
    const WHEEL_GAP: Duration = Duration::from_millis(120);
    // what the console shows now, so nothing is sent twice
    let mut shown = Shown::default();
    // the plug-in values the console shows now (asked of the plug-ins)
    let mut watching: Vec<crate::plugins::Watch> = Vec::new();
    // more console input is waiting: don't sleep
    let mut more_input = false;
    // pictures sent again although nothing changed (see Refresh)
    let mut refresh = Refresh::default();
    // the Mac's meters with a graph somewhere: measured also while not shown
    let mut meters_at = Instant::now();
    loop {
        let mut wait = if more_input {
            Duration::ZERO
        } else if wheel_pending {
            WHEEL_GAP.saturating_sub(last_wheel.elapsed())
        } else {
            Duration::from_secs(3600)
        };
        if let Some(at) = refresh.next() {
            wait = wait.min(at.saturating_duration_since(Instant::now()));
        }
        wait = wait.min(meters_at.saturating_duration_since(Instant::now()));
        // a clock on the console: wake up at the next second or minute
        let tick = live.lk().clock_tick();
        let mut clock_at = None;
        if let Some(every) = tick {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
            let into = Duration::from_millis((now.as_millis() % every.as_millis()) as u64);
            let until = every.saturating_sub(into) + Duration::from_millis(20);
            clock_at = Some(Instant::now() + until);
            wait = wait.min(until);
        }
        let mut batch = Vec::new();
        let mut clock_due = false;
        match rx.recv_timeout(wait) {
            Ok(m) => batch.push(m),
            // only when the next second or minute came (not on each round of a wheel turn,
            // which also ends in a timeout, after no wait at all)
            Err(RecvTimeoutError::Timeout) => clock_due = clock_at.is_some_and(|at| Instant::now() >= at),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // at most so many at once: a steady stream of input never holds up the
        // screens and stop requests (the rest comes on the next round)
        batch.extend(rx.try_iter().take(MAX_BATCH));
        let mut fx = Fx::default();
        if Instant::now() >= meters_at {
            // (not under the lock: reading the battery asks macOS)
            let meters = live.lk().graph_meters();
            for what in &meters {
                if let Some(m) = crate::meters::reading(what) {
                    crate::history::add(&format!("mac:{what}"), f64::from(m.fraction) * 100.0);
                }
            }
            // (nothing to measure: looked at again in a minute, for a graph added since)
            meters_at = Instant::now() + if meters.is_empty() { Duration::from_secs(60) } else { METERS_EVERY };
        }
        match refresh.due(Instant::now()) {
            (true, _) => {
                // as if the console showed nothing of ours: everything goes again
                shown = Shown::default();
                fx.all = true;
            }
            (false, true) => {
                shown.wheel = 0;
                fx.wheel = true;
            }
            (false, false) => {}
        }
        if clock_due {
            let l = live.lk();
            fx.wheel = l.cur_wheel_page().is_some_and(|w| matches!(w.layout, crate::config::WheelLayout::Clock | crate::config::WheelLayout::Info));
            fx.keys.extend(l.info_keys());
            fx.strips = l.info_strips();
        }
        {
            let mut l = live.lk();
            for m in batch {
                match m {
                    // taken below, from the link's bounded input
                    EngineIn::Dev(DeviceMsg::InputReady) => {}
                    EngineIn::Dev(DeviceMsg::Connected { port, link }) => {
                        online = true;
                        fx.all = true;
                        // a fresh connection: the console shows nothing of ours yet
                        shown = Shown::default();
                        refresh.started(Instant::now());
                        let _ = ui.send(DeviceMsg::Connected { port, link });
                    }
                    // the end of an older connection, arriving after a newer one was attached:
                    // not about this one (it would leave the new one unused)
                    EngineIn::Dev(DeviceMsg::Disconnected { link, .. }) if dev.as_ref().is_some_and(|d| d.id() != link) => {}
                    EngineIn::Dev(DeviceMsg::Disconnected { why, busy, link }) => {
                        online = false;
                        dev = None;
                        refresh.stop();
                        forget_input(&mut l, &mut fx);
                        l.serial = None;
                        l.version = None;
                        let _ = ui.send(DeviceMsg::Disconnected { why, busy, link });
                    }
                    EngineIn::Dev(DeviceMsg::Missed) => {
                        // not sure what the console shows now: send it all again
                        shown = Shown::default();
                        fx.all = true;
                    }
                    EngineIn::Dev(DeviceMsg::Log(s)) => {
                        let _ = ui.send(DeviceMsg::Log(s));
                    }
                    EngineIn::Attach(s) => dev = Some(s),
                    EngineIn::Redraw => fx.all = true,
                    EngineIn::Brightness(b) => {
                        l.brightness = b;
                        fx.brightness = Some(b);
                    }
                    EngineIn::FrontApp(front, seen) => {
                        // presses made before the switch belong to the profile they were made in
                        if let Some(d) = dev.as_ref() {
                            handle_taken(&mut l, d.take_input_before(seen, crate::device::INPUT_CAP), &mut fx);
                        }
                        front_changed(&mut l, front, &mut fx);
                    }
                    EngineIn::Calls(calls) => {
                        if l.calls_changed(calls) {
                            fx.all = true;
                            fx.timed = Some((t!("Profile switch to {p0}", p0 = l.prof().name), Instant::now()));
                        }
                    }
                    EngineIn::Premiere(note) => premiere_note(&mut l, note, &mut fx),
                    EngineIn::LightroomError(text) => {
                        l.logs.push(format!("Lightroom: {text}"));
                        l.wheel_note = ("Lightroom".into(), text);
                        l.wheel_icon = Default::default();
                        fx.wheel = true;
                    }
                    EngineIn::Lightroom(state) => {
                        if l.lr_slider != state.slider {
                            l.lr_slider = state.slider.clone();
                            fx.wheel = true;
                        }
                        let was = l.crop.is_some();
                        if l.follow_lightroom(&state) {
                            if was != l.crop.is_some() {
                                fx.all = true;
                            } else {
                                fx.wheel = true;
                            }
                        }
                    }
                    EngineIn::Step { action, done, stop, profile, deadline } => {
                        let still_on = crate::macros::stop_version() == stop && profile.is_none_or(|p| p == l.profile) && Instant::now() < deadline;
                        if still_on {
                            fx.at(&l);
                            apply(&mut l, action, &mut fx);
                        }
                        let _ = done.send(still_on.then_some(l.profile));
                    }
                    EngineIn::PluginFaces => {
                        l.trace_tap_result();
                        fx.keys.extend(l.plugin_keys());
                        fx.strips = [true, true];
                        fx.wheel = true;
                    }
                    EngineIn::PluginBuzz => fx.signal = true,
                    EngineIn::Asleep(dark) => {
                        // the lamps and the brightness follow (see send_lamps)
                        if l.asleep && !dark && online {
                            refresh.started(Instant::now());
                        }
                        l.asleep = dark;
                        fx.all = true;
                    }
                    EngineIn::Run(a) => {
                        fx.at(&l);
                        match a {
                            Action::Wait { .. }
                            | Action::NextPage
                            | Action::PrevPage
                            | Action::GotoPage { .. }
                            | Action::GotoKnobPage { .. }
                            | Action::GotoWheelPage { .. }
                            | Action::WheelHome
                            | Action::MainProfile
                            | Action::GotoProfile { .. }
                            | Action::Back
                            | Action::Brightness { .. }
                            | Action::Sequence { .. } => apply(&mut l, a, &mut fx),
                            other => fx.push_run(other),
                        }
                    }
                }
            }
            // input from the console, a batch at a time (in order, after the messages
            // above: a disconnect in them already dropped the link)
            if let Some(d) = dev.as_ref() {
                let taken = d.take_input(MAX_BATCH);
                more_input = taken.more;
                handle_taken(&mut l, taken, &mut fx);
            } else {
                more_input = false;
            }
            l.generation += 1;
            if l.logs.len() > MAX_LOGS {
                let left_out = l.logs.len() - MAX_LOGS;
                l.logs.drain(..left_out);
                l.logs.push(format!("({left_out} meldingen weggelaten)"));
            }
        }

        run_ops(&live, &me, &mut fx);
        wake();

        // what the plug-ins should keep up to date: only while the console or its drawing
        // in the window is there
        let want = {
            let l = live.lk();
            if (online && dev.is_some()) || l.drawing_shown {
                // what is shown, and the graphs elsewhere (kept up to date unseen)
                let mut shown = l.plugin_watch();
                let elsewhere = l.graph_watches(&shown);
                shown.extend(elsewhere);
                shown
            } else {
                Vec::new()
            }
        };
        if want != watching {
            watching = want.clone();
            crate::plugins::watch(want);
        }

        // 2. update the console
        let Some(d) = dev.as_ref().filter(|_| online) else {
            wheel_pending = false;
            continue;
        };
        let l = live.lk();
        // while the Mac sleeps, goes to sleep or is locked the console is dark and quiet:
        // only the brightness and lamps go off. Pictures (a clock, a meter) wait until it
        // lights up again, which draws everything anew: sending them kept the USB busy
        // while the Mac went to sleep, and a missed answer then reconnected (issue #8).
        if l.asleep {
            if fx.all {
                send_lamps(d, &l, &mut shown);
            }
            wheel_pending = false;
            continue;
        }
        if (fx.buzz && l.vibrate) || fx.signal {
            d.send(DeviceCmd::Vibrate(PRESS_BUZZ));
        }
        // (while the Mac sleeps the console stays dark: the new brightness comes after)
        if let Some(b) = fx.brightness.filter(|_| !l.asleep) {
            d.send(DeviceCmd::Brightness(b));
        }
        if fx.all {
            send_lamps(d, &l, &mut shown);
            fx.keys.extend(0..12);
            fx.strips = [true, true];
            fx.wheel = true;
        }
        if fx.keys.len() == 12 && fx.strips == [true, true] {
            draw_whole_page(d, &l, &renderer, &mut shown);
            last_wheel = Instant::now();
            wheel_pending = false;
            fx.wheel = false;
        } else {
            draw_changed(d, &l, &renderer, &mut shown, &fx);
        }
        if !l.model.has_lower_half() {
            // (a console without a wheel: nothing to show on one)
            wheel_pending = false;
        } else if fx.wheel || wheel_pending {
            if fx.all || last_wheel.elapsed() >= WHEEL_GAP {
                let c = l.wheel_canvas(&renderer);
                let mark = fingerprint(&c);
                if shown.wheel != mark {
                    shown.wheel = mark;
                    draw(d, protocol::DISPLAY_WHEEL, 0, 0, c);
                }
                last_wheel = Instant::now();
                wheel_pending = false;
            } else {
                wheel_pending = true;
            }
        }
        // how long it took until everything reached the console (in the log)
        if let Some((label, since)) = fx.timed.take() {
            d.send(DeviceCmd::Timed { label, since });
        }
    }
}

/// Does what was asked on the computer, right away and in order (the worker's step 1).
pub(super) fn run_ops(live: &Arc<Mutex<Live>>, me: &Sender<EngineIn>, fx: &mut Fx) {
    // the app in front, asked once for all these actions
    let front_now = fx.ops.iter().any(|o| matches!(o, Op::Run(..))).then(actions::front_app).flatten();
    // 1. do what was asked on the computer, right away and in order
    let mut outdated = false;
    for op in std::mem::take(&mut fx.ops) {
        let a = match op {
            Op::MacFn(down) => {
                if let Err(e) = actions::mac_fn(down) {
                    live.lk().logs.push(t!("Fn key failed: {e}", e = e));
                }
                continue;
            }
            Op::Hold(key, down) => {
                if let Err(e) = actions::hold_key(&key, down) {
                    live.lk().logs.push(t!("Holding the key failed: {e}", e = e));
                }
                continue;
            }
            Op::FnTap => {
                if let Err(e) = actions::fn_tap() {
                    live.lk().logs.push(t!("Tapping the Fn key failed: {e}", e = e));
                }
                continue;
            }
            Op::Run(a, stop, front, profile) if stop == crate::macros::stop_version() => (a, stop, front, profile),
            Op::Run(a, _, _, _) => {
                live.lk().logs.push(t!("Not done after a stop: {p0}", p0 = a.describe()));
                continue;
            }
        };
        let (a, stop, front, profile) = a;
        let a = &a;
        // checked against the profile the action was asked for in
        let profile_app = live.lk().profiles.get(profile).map(|p| p.app.clone()).unwrap_or_default();
        let Some(lightroom_profile) = lightroom_gate(&profile_app, front_now.as_ref(), a) else {
            live.lk().logs.push(t!("Lightroom control skipped: link this profile to Lightroom Classic and make that app active.").into());
            continue;
        };
        if let Action::Sequence { steps } = a {
            // its own thread: waits must not hold up the console
            let Some(slot) = crate::macros::Slot::take() else {
                live.lk().logs.push(t!("{p0} macros are already running; this one was skipped", p0 = crate::macros::MAX_RUNNING));
                continue;
            };
            let steps = steps.clone();
            let world = MacroWorld::new(live.clone(), me.clone(), lightroom_profile, stop, front.clone(), profile);
            let _ = std::thread::Builder::new().name("ctnext-macro".into()).spawn(move || {
                let mut world = world;
                crate::macros::run(&steps, &mut world);
                drop(slot);
            });
            continue;
        }
        let routed = if lightroom_profile { crate::lightroom::route(a, crate::lightroom::running_version()) } else { a.clone() };
        if let Err(e) = actions::run(&routed) {
            outdated |= e == crate::i18n::tr(crate::lightroom::OUTDATED_HELP);
            live.lk().logs.push(t!("Action failed ({p0}): {e}", p0 = a.describe(), e = e));
        }
    }
    if outdated {
        // Say it on the console too: otherwise the knob just seems dead.
        let mut l = live.lk();
        l.wheel_note = (t!("Update Lightroom").into(), t!("Plug-in Extras → Connect CTnext").into());
        l.wheel_icon = Default::default();
        fx.wheel = true;
    }
}

/// The screen brightness and the lamps of the buttons, where they differ from what the console shows.
pub(super) fn send_lamps(d: &crate::device::Link, l: &Live, shown: &mut Shown) {
    // the Mac locked or asleep: screens dark and lamps off
    let brightness = if l.asleep { 0 } else { l.brightness };
    if shown.brightness != Some(brightness) {
        shown.brightness = Some(brightness);
        d.send(DeviceCmd::Brightness(brightness));
    }
    for (i, led) in shown.leds.iter_mut().enumerate() {
        if i >= 8 && !l.model.has_lower_half() {
            // (no square buttons on this console)
            break;
        }
        let (control, color) = if i < 8 { (Control::Round(i as u8), l.led_color(i)) } else { (Control::Square((i - 8) as u8), l.square_color(i - 8)) };
        // the lamps at the chosen strength
        let pct = if l.asleep { 0 } else { l.lamp_brightness.min(100) as u32 };
        let color = color.map(|v| (v as u32 * pct / 100) as u8);
        if *led != Some(color) {
            *led = Some(color);
            d.send(DeviceCmd::SetColor(control, color));
        }
    }
}

/// A whole new page (keys, both strips and the wheel), shown together.
pub(super) fn draw_whole_page(d: &crate::device::Link, l: &Live, renderer: &Renderer, shown: &mut Shown) {
    // A whole new page: everything at once, in as few pictures as possible
    // (with "Eén groot scherm" the top is one picture), shown together.
    let keys: Vec<Canvas> = (0..12).map(|k| l.key_canvas(renderer, k)).collect();
    let strips = [l.strip_canvas(renderer, false), l.strip_canvas(renderer, true)];
    let key_marks: Vec<u64> = keys.iter().map(fingerprint).collect();
    let strip_marks = [fingerprint(&strips[0]), fingerprint(&strips[1])];
    let mut pictures = Vec::new();
    let picture = |display, x: u16, c: Canvas| crate::device::Picture { display, x, y: 0, w: c.w as u16, h: c.h as u16, rgba: c.rgba };
    let keys_changed = key_marks[..] != shown.keys[..];
    if l.combined {
        if keys_changed || strip_marks != shown.strips {
            let mut top = Canvas::new(480, 270, [0, 0, 0]);
            top.blit(&strips[0], 0, 0);
            top.blit(&strips[1], 420, 0);
            for (k, c) in keys.iter().enumerate() {
                top.blit(c, 60 + (k % 4) * 90, (k / 4) * 90);
            }
            pictures.push(picture(protocol::DISPLAY_MAIN, 0, top));
        }
    } else {
        if keys_changed {
            let mut center = Canvas::new(360, 270, [0, 0, 0]);
            for (k, c) in keys.iter().enumerate() {
                center.blit(c, (k % 4) * 90, (k / 4) * 90);
            }
            pictures.push(picture(protocol::DISPLAY_CENTER, 0, center));
        }
        for (i, c) in strips.into_iter().enumerate() {
            if strip_marks[i] != shown.strips[i] {
                pictures.push(picture(if i == 0 { protocol::DISPLAY_LEFT } else { protocol::DISPLAY_RIGHT }, 0, c));
            }
        }
    }
    let wheel = l.wheel_canvas(renderer);
    let wheel_mark = fingerprint(&wheel);
    if wheel_mark != shown.wheel && l.model.has_lower_half() {
        pictures.push(picture(protocol::DISPLAY_WHEEL, 0, wheel));
        shown.wheel = wheel_mark;
    }
    shown.keys.copy_from_slice(&key_marks);
    shown.strips = strip_marks;
    if !pictures.is_empty() {
        d.send(DeviceCmd::DrawAll(pictures));
    }
}

/// Only the keys and strips that changed.
pub(super) fn draw_changed(d: &crate::device::Link, l: &Live, renderer: &Renderer, shown: &mut Shown, fx: &Fx) {
    for k in l.with_blocks(&fx.keys) {
        let c = l.key_canvas(renderer, k);
        let mark = fingerprint(&c);
        if shown.keys[k] != mark {
            shown.keys[k] = mark;
            let (disp, x, y) = key_pos(l, k);
            draw(d, disp, x, y, c);
        }
    }
    for (i, &s) in fx.strips.iter().enumerate() {
        if s {
            let c = l.strip_canvas(renderer, i == 1);
            let mark = fingerprint(&c);
            if shown.strips[i] != mark {
                shown.strips[i] = mark;
                let (disp, x) = strip_pos(l, i == 1);
                draw(d, disp, x, 0, c);
            }
        }
    }
}

/// Keeps macOS from putting CTnext to sleep (App Nap) while it is in the
/// background, so the console reacts instantly.
pub fn keep_awake() {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
    let info = NSProcessInfo::processInfo();
    let token = info.beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical,
        &NSString::from_str("CTnext drives your console"),
    );
    std::mem::forget(token);
}
