//! The link with Premiere Pro: CTnext's own plug-in inside Premiere (`premiere/CTnext`,
//! a UXP plug-in) connects to CTnext over a WebSocket on 127.0.0.1, CTnext sends it
//! "turn this control so many notches" (`Action::Premiere`), and it changes that
//! setting of the selected clips: Motion, Opacity, Crop and Lumetri Color, the commands
//! an original Premiere profile has on its dials. It sends back what went wrong and,
//! when asked in its panel, a report of what Premiere shows (to check names and units
//! on a real Premiere: the plug-in was written without one).
//!
//! The control names are those of the original profiles ("motionScale",
//! "Lumetri.Basic.Exposure"), so their amber dials are linked by name (`from_original`).

use crate::config::{Action, Profile};
use crate::util::LockExt;
use std::collections::VecDeque;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// CTnext's port on this Mac (the same number is in `premiere/CTnext/index.js`).
pub const PORT: u16 = 47391;

/// The plug-in version this CTnext goes with (its `VERSION`).
pub const LINK_VERSION: u32 = 6;

/// The most notches one action turns (the plug-in refuses more).
pub const MAX_STEP: i32 = 100;

/// The controls, by the original profiles' names, with their English names
/// (translated with `i18n::tr`). The plug-in's `logic.js` has the same list.
pub const CONTROLS: &[(&str, &str)] = &[
    ("motionPositionX", "Position (horizontal)"),
    ("motionPositionY", "Position (vertical)"),
    ("motionScale", "Scale"),
    ("opacityOpacity", "Opacity"),
    ("cropLeft", "Crop left"),
    ("cropTop", "Crop top"),
    ("cropRight", "Crop right"),
    ("cropBottom", "Crop bottom"),
    ("cropEdgeFeather", "Crop edge feather"),
    ("Lumetri.Basic.Exposure", "Lumetri: Exposure"),
    ("Lumetri.Basic.Contrast", "Lumetri: Contrast"),
    ("Lumetri.Basic.Highlights", "Lumetri: Highlights"),
    ("Lumetri.Basic.Shadows", "Lumetri: Shadows"),
    ("Lumetri.Basic.Whites", "Lumetri: Whites"),
    ("Lumetri.Basic.Blacks", "Lumetri: Blacks"),
    ("Lumetri.Basic.Temperature", "Lumetri: Temperature"),
    ("Lumetri.Basic.Tint", "Lumetri: Tint"),
    ("Lumetri.Basic.Saturation", "Lumetri: Saturation"),
    ("Lumetri.Creative.FadedFilm", "Lumetri: Faded film"),
    ("Lumetri.Creative.Sharpen", "Lumetri: Sharpen"),
    ("Lumetri.Creative.Intensity", "Lumetri: Look intensity"),
    ("Lumetri.Creative.Vibrance", "Lumetri: Vibrance"),
    ("Lumetri.Creative.Saturation", "Lumetri: Creative saturation"),
    ("Lumetri.Creative.TintBalance", "Lumetri: Tint balance"),
    ("Lumetri.HSLSecondary.Key.Denoise", "Lumetri HSL: Denoise"),
    ("Lumetri.HSLSecondary.Key.Blur", "Lumetri HSL: Blur"),
    ("Lumetri.HSLSecondary.Temperature", "Lumetri HSL: Temperature"),
    ("Lumetri.HSLSecondary.Tint", "Lumetri HSL: Tint"),
    ("Lumetri.HSLSecondary.Contrast", "Lumetri HSL: Contrast"),
    ("Lumetri.HSLSecondary.Sharpen", "Lumetri HSL: Sharpen"),
];

/// The controls of Premiere's Color mode (Premiere 27): our name, the name to show and
/// the key Premiere has for it. Premiere gives a plug-in nothing of what that mode
/// sets, so these go another way than `CONTROLS`: the key is held as on the keyboard
/// and the pointer moved, which is how Premiere changes such a control by hand (see
/// `actions::colour_mode`). A trial: the keys are those of Premiere's standard
/// shortcuts for that mode as others describe them, not tried in a Premiere of ours.
pub const COLOUR_MODE: &[(&str, &str, &str)] = &[
    ("ColorMode.Contrast", "Color mode: Contrast", "q"),
    ("ColorMode.Exposure", "Color mode: Exposure", "w"),
    ("ColorMode.Temperature", "Color mode: Temperature", "e"),
    ("ColorMode.Balance", "Color mode: Balance", "r"),
    ("ColorMode.Saturation", "Color mode: Saturation", "t"),
    ("ColorMode.SatShift", "Color mode: Sat shift", "a"),
    ("ColorMode.HueShift", "Color mode: Hue shift", "s"),
    ("ColorMode.LumShift", "Color mode: Lum shift", "d"),
    ("ColorMode.Texture", "Color mode: Texture", "z"),
    ("ColorMode.Sharpness", "Color mode: Sharpness", "x"),
];

/// The key of a control of Premiere's Color mode; None for any other control.
pub fn colour_mode_key(control: &str) -> Option<&'static str> {
    COLOUR_MODE.iter().find(|(c, _, _)| *c == control).map(|(_, _, key)| *key)
}

/// Every control to choose from, with its English name: the plug-in's, then those of
/// Color mode.
pub fn choices() -> Vec<(&'static str, &'static str)> {
    CONTROLS.iter().copied().chain(COLOUR_MODE.iter().map(|(c, l, _)| (*c, *l))).collect()
}

/// A control's name to show (its own name when it is not in the list).
pub fn label(control: &str) -> String {
    choices().iter().find(|(c, _)| *c == control).map(|(_, l)| crate::i18n::tr(l).to_string()).unwrap_or_else(|| control.to_string())
}

/// How far the pointer goes for a turn of a Color mode control, and whether the key
/// has to be let go and pressed anew first: `offset` is how far the pointer is from
/// where the key went down (up is negative), `room` how far it may go either way.
/// Turning up moves the pointer up. A turn that would leave the room starts again
/// from the middle, so a long turn does not stop at the screen's edge.
pub fn colour_mode_move(offset: f64, step: i32, room: f64) -> (f64, bool) {
    let by = -f64::from(step.clamp(-MAX_STEP, MAX_STEP)) * COLOUR_MODE_POINTS;
    if (offset + by).abs() > room { (by.clamp(-room, room), true) } else { (offset + by, false) }
}

/// Points the pointer moves per notch of a dial for a Color mode control (3 was far
/// too little on the first console it was tried on).
pub const COLOUR_MODE_POINTS: f64 = 8.0;

/// How far the pointer goes from where the key went down before the key is pressed
/// anew there. Small: the pointer stays about where its owner left it (over the
/// picture, where Premiere shows its scope while a control changes).
pub const COLOUR_MODE_ROOM: f64 = 120.0;

/// A line for the log from the Color mode controls (they work without the plug-in).
pub fn say(text: String) {
    note(Note::Said(text));
}

/// What an original Premiere command on a dial becomes: turning one of its effect
/// settings (`-1`/`1`), or its reset on a press (step 0). None for any other command.
pub fn from_original(raw: &str, direction: Option<i32>) -> Option<Action> {
    let rest = raw.strip_prefix("$PremierePro___")?;
    let (kind, name) = rest.split_once("___")?;
    // (the original has two position dials per axis; both move the same setting)
    let name = match name {
        "motionPositionX1" => "motionPositionX",
        "motionPositionY1" => "motionPositionY",
        n => n,
    };
    let control = CONTROLS.iter().find(|(c, _)| *c == name)?.0;
    let step = match (kind, direction) {
        ("JsxEffectAdjustment" | "ChangeLumetri", Some(d)) if d != 0 => d.signum(),
        ("ResetJsxEffectAdjustment" | "ResetChangeLumetri", None) => 0,
        _ => return None,
    };
    Some(Action::Premiere { control: control.into(), step })
}

/// The amber Premiere dials of a profile that this link can turn get their action.
/// Gives back how many.
pub fn relink(p: &mut Profile) -> usize {
    crate::original_import::relink_with(p, &mut |raw, direction| from_original(raw, direction))
}

/// What the plug-in tells CTnext.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// It connected: its version and Premiere's.
    Hello { version: u32, premiere: String },
    /// Something it could not do (one line).
    Error(String),
    /// "Report for CTnext": what Premiere shows of the selected clip, line by line.
    Report(Vec<String>),
    /// A turn that worked: the control and what its setting became (as text).
    /// `ms`: how long it took in Premiere from when the plug-in got it (0 from a
    /// plug-in that does not say).
    Done { control: String, value: String, ms: u32 },
    /// The connection with the plug-in ended.
    Closed,
    /// A line for the log that is not from the plug-in (the Color mode controls).
    Said(String),
}

/// How long the log stays quiet about turns of the same control that worked (a knob
/// turned for a while would fill the log with a line per notch).
const DONE_QUIET: Duration = Duration::from_secs(10);

/// A turn that took this long in Premiere is in the log, each time.
pub const SLOW_MS: u32 = 1000;

/// Whether a turn that worked goes into the log: the first of a control, and one after
/// a while without. `last`: the control last logged and when; kept up to date here.
pub fn worth_logging(last: &mut Option<(String, Instant)>, control: &str, now: Instant) -> bool {
    let quiet = last.as_ref().is_some_and(|(c, at)| c == control && now.saturating_duration_since(*at) < DONE_QUIET);
    if !quiet {
        *last = Some((control.to_string(), now));
    }
    !quiet
}

/// The longest message taken from the plug-in.
const MAX_MESSAGE: usize = 64 * 1024;
/// The most lines of a report.
const MAX_REPORT_LINES: usize = 800;

/// Text from the plug-in as a line for the log: no control characters (no line breaks
/// that could pass for other log lines), at most `max` characters.
fn clean(text: &str, max: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

/// A message of the plug-in, checked: None for anything else. The plug-in is trusted no
/// further than "some program on this Mac": what it says only goes into the log.
pub fn parse_message(text: &str) -> Option<Note> {
    if text.len() > MAX_MESSAGE {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    match v.get("type")?.as_str()? {
        "hello" => {
            let version = u32::try_from(v.get("version")?.as_u64()?).ok()?;
            let premiere = clean(v.get("premiere").and_then(|p| p.as_str()).unwrap_or(""), 40);
            Some(Note::Hello { version, premiere })
        }
        "error" => Some(Note::Error(clean(v.get("text")?.as_str()?, 300))).filter(|n| !matches!(n, Note::Error(t) if t.is_empty())),
        "done" => {
            // (only a control of ours: its name goes into the log)
            let control = CONTROLS.iter().find(|(c, _)| v.get("control").and_then(|x| x.as_str()) == Some(*c))?.0;
            let ms = v.get("ms").and_then(|x| x.as_u64()).map_or(0, |ms| ms.min(600_000) as u32);
            Some(Note::Done { control: control.into(), value: clean(v.get("value").and_then(|x| x.as_str()).unwrap_or(""), 60), ms })
        }
        "report" => {
            let lines: Vec<String> = v.get("text")?.as_str()?.lines().take(MAX_REPORT_LINES).map(|l| clean(l, 200)).filter(|l| !l.is_empty()).collect();
            Some(Note::Report(lines))
        }
        _ => None,
    }
}

/// The message for the plug-in that turns `control` by `step` notches.
fn turn_message(control: &str, step: i32) -> String {
    serde_json::json!({ "type": "turn", "control": control, "step": step }).to_string()
}

/// How the link stands.
#[derive(Default)]
struct State {
    /// The plug-in that said hello on the connection there is now: its version.
    connected: Option<u32>,
    /// What it told, waiting for `take_notes`.
    notes: VecDeque<Note>,
}

static STATE: Mutex<State> = Mutex::new(State { connected: None, notes: VecDeque::new() });
static OUTBOX: OnceLock<Mutex<Sender<String>>> = OnceLock::new();
/// The listening could not start (the port taken): why.
static NOT_LISTENING: Mutex<Option<String>> = Mutex::new(None);

/// Starts listening for the plug-in (once; later calls do nothing).
pub fn start() {
    OUTBOX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(listener) => {
                let spawned = std::thread::Builder::new().name("premiere-link".into()).spawn(move || serve(listener, rx));
                if let Err(e) = spawned {
                    *NOT_LISTENING.lk() = Some(e.to_string());
                }
            }
            Err(e) => *NOT_LISTENING.lk() = Some(e.to_string()),
        }
        Mutex::new(tx)
    });
}

/// What the plug-in told since the last call.
pub fn take_notes() -> Vec<Note> {
    STATE.lk().notes.drain(..).collect()
}

fn note(n: Note) {
    let mut s = STATE.lk();
    // (a plug-in that keeps talking while nobody reads fills no memory)
    if s.notes.len() < 100 {
        s.notes.push_back(n);
    }
}

/// Whether a WebSocket request comes from a web page (a browser sends its page's
/// address as Origin): a page must not take the place of Premiere's plug-in.
fn from_a_web_page(origin: Option<&str>) -> bool {
    origin.is_some_and(|o| {
        let o = o.trim().to_ascii_lowercase();
        o.starts_with("http://") || o.starts_with("https://")
    })
}

/// The link's thread: one plug-in at a time (a new connection replaces the old one),
/// sending what `run` queued and reading what the plug-in says.
fn serve(listener: TcpListener, outbox: Receiver<String>) {
    if listener.set_nonblocking(true).is_err() {
        return;
    }
    let mut client: Option<tungstenite::WebSocket<TcpStream>> = None;
    loop {
        match listener.accept() {
            Ok((stream, from)) if from.ip().is_loopback() => {
                if let Some(ws) = accept(stream) {
                    client = Some(ws);
                    STATE.lk().connected = None;
                }
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
        let Some(ws) = client.as_mut() else {
            // (nothing connected: what was asked is not kept for later)
            while outbox.try_recv().is_ok() {}
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        let mut lost = false;
        while let Ok(text) = outbox.try_recv() {
            if ws.send(tungstenite::Message::text(text)).is_err() {
                lost = true;
                break;
            }
        }
        if !lost {
            match ws.read() {
                Ok(tungstenite::Message::Text(t)) => match parse_message(t.as_str()) {
                    Some(Note::Hello { version, premiere }) => {
                        STATE.lk().connected = Some(version);
                        note(Note::Hello { version, premiere });
                    }
                    Some(n) => note(n),
                    None => {}
                },
                Ok(tungstenite::Message::Close(_)) => lost = true,
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(_) => lost = true,
            }
        }
        if lost {
            client = None;
            STATE.lk().connected = None;
            note(Note::Closed);
        }
    }
}

/// The WebSocket handshake of a new connection, with its limits; None when refused.
fn accept(stream: TcpStream) -> Option<tungstenite::WebSocket<TcpStream>> {
    stream.set_nonblocking(false).ok()?;
    // (the handshake may not hang the link: a client that says nothing is dropped)
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
    let config = tungstenite::protocol::WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
    let check = |request: &tungstenite::handshake::server::Request, response| {
        let origin = request.headers().get("origin").and_then(|o| o.to_str().ok());
        if from_a_web_page(origin) {
            let mut refused = tungstenite::handshake::server::ErrorResponse::new(None);
            *refused.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
            return Err(refused);
        }
        Ok(response)
    };
    let ws = tungstenite::accept_hdr_with_config(stream, check, Some(config)).ok()?;
    // (from now on a short wait, so sending is not held up by reading)
    ws.get_ref().set_read_timeout(Some(Duration::from_millis(20))).ok()?;
    Some(ws)
}

/// Whether the plug-in is connected now (its version).
pub fn connected() -> Option<u32> {
    STATE.lk().connected
}

/// The link's state in words, for the log and the edit panel.
pub fn status() -> String {
    if let Some(why) = NOT_LISTENING.lk().clone() {
        return t!("The Premiere Pro link could not start: {why}", why = why);
    }
    match connected() {
        Some(v) if v >= LINK_VERSION => t!("Premiere Pro link active.").into(),
        Some(_) => t!("Premiere Pro runs an older CTnext link: choose Connect Premiere Pro… in CTnext's File menu and install it again.").into(),
        None => t!("No connection with Premiere Pro. Open CTnext's panel there (Window → UXP Plugins → CTnext) and keep it open; not installed yet? Choose Connect Premiere Pro… in CTnext's File menu.").into(),
    }
}

/// Turns a control of the selected clips in Premiere (step 0: puts it back).
pub fn run(control: &str, step: i32) -> Result<(), String> {
    if step.abs() > MAX_STEP {
        return Err(t!("Unknown Premiere Pro control").into());
    }
    if let Some(key) = colour_mode_key(control) {
        return crate::actions::colour_mode(&label(control), key, step);
    }
    if !CONTROLS.iter().any(|(c, _)| *c == control) {
        return Err(t!("Unknown Premiere Pro control").into());
    }
    start();
    if connected().is_none() {
        // (said once a minute, not on every notch of a knob turned meanwhile)
        return if say_not_connected() { Err(status()) } else { Ok(()) };
    }
    let outbox = OUTBOX.get().ok_or_else(status)?;
    outbox.lk().send(turn_message(control, step)).map_err(|_| status())
}

/// When the link last said it was not connected: to say so once a minute, not on
/// every notch of a knob.
static LAST_SAID: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether "not connected" should be said now (once a minute at most).
pub fn say_not_connected() -> bool {
    let mut last = LAST_SAID.lk();
    if last.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
        return false;
    }
    *last = Some(Instant::now());
    true
}

/// The plug-in's files, built into CTnext.
const FILES: &[(&str, &str)] = &[
    ("manifest.json", include_str!("../premiere/CTnext/manifest.json")),
    ("index.html", include_str!("../premiere/CTnext/index.html")),
    ("index.js", include_str!("../premiere/CTnext/index.js")),
    ("logic.js", include_str!("../premiere/CTnext/logic.js")),
];

/// The plug-in as Creative Cloud installs it: a `.ccx`, a zip with the manifest at its top.
pub fn ccx() -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut out);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, text) in FILES {
            zip.start_file(*name, options).map_err(|e| e.to_string())?;
            zip.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        }
        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(out.into_inner())
}

/// Writes the plug-in next to CTnext's settings and opens it: Creative Cloud asks
/// whether to install it in Premiere Pro. Gives back where it was written.
pub fn install() -> Result<std::path::PathBuf, String> {
    let dir = dirs::config_dir().ok_or(t!("No home folder found"))?.join("CTnext").join("Premiere Pro");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("CTnext.ccx");
    std::fs::write(&file, ccx()?).map_err(|e| e.to_string())?;
    let opened = std::process::Command::new("/usr/bin/open").arg(&file).status().map_err(|e| e.to_string())?;
    if !opened.success() {
        return Err(t!("Creative Cloud could not open the plug-in. Is Creative Cloud installed?").into());
    }
    start();
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_original_premiere_dial_turns_its_setting_and_its_press_puts_it_back() {
        let a = from_original("$PremierePro___JsxEffectAdjustment___motionScale", Some(1));
        assert_eq!(a, Some(Action::Premiere { control: "motionScale".into(), step: 1 }));
        let a = from_original("$PremierePro___ChangeLumetri___Lumetri.Basic.Exposure", Some(-3));
        assert_eq!(a, Some(Action::Premiere { control: "Lumetri.Basic.Exposure".into(), step: -1 }));
        let a = from_original("$PremierePro___ResetChangeLumetri___Lumetri.Basic.Exposure", None);
        assert_eq!(a, Some(Action::Premiere { control: "Lumetri.Basic.Exposure".into(), step: 0 }));
        // the second position dial moves the same setting
        let a = from_original("$PremierePro___JsxEffectAdjustment___motionPositionX1", Some(1));
        assert_eq!(a, Some(Action::Premiere { control: "motionPositionX".into(), step: 1 }));
        // what the link does not know stays amber: other commands, a reset turned, a turn pressed
        for (raw, d) in [
            ("$PremierePro___ChangeLumetri___Lumetri.HSLSecondary.Key.HueRange", Some(1)),
            ("$PremierePro___ChangeLumetriPanelMode___3", None),
            ("$PremierePro___Commands___global_cmd.edit.copy", None),
            ("$PremierePro___JsxEffectAdjustment___motionScale", None),
            ("$PremierePro___ResetJsxEffectAdjustment___motionScale", Some(1)),
            ("$FinalCutPro___JsxEffectAdjustment___motionScale", Some(1)),
            ("$PremierePro___JsxEffectAdjustment___", Some(1)),
        ] {
            assert_eq!(from_original(raw, d), None, "{raw}");
        }
    }

    #[test]
    fn a_profile_imported_before_the_link_gets_its_dials_without_losing_what_was_set_by_hand() {
        let mut p = Profile::empty();
        let knobs = &mut p.pages[0].knobs;
        assert!(knobs.len() >= 2);
        knobs[0].left = Action::Unavailable { command: "$PremierePro___JsxEffectAdjustment___opacityOpacity".into() };
        knobs[0].right = Action::Unavailable { command: "$PremierePro___JsxEffectAdjustment___opacityOpacity".into() };
        knobs[0].press = Action::Unavailable { command: "$PremierePro___ResetJsxEffectAdjustment___opacityOpacity".into() };
        knobs[1].right = Action::Shortcut { keys: "cmd+z".into() };
        assert_eq!(relink(&mut p), 3);
        let k = &p.pages[0].knobs;
        assert_eq!(k[0].left, Action::Premiere { control: "opacityOpacity".into(), step: -1 });
        assert_eq!(k[0].press, Action::Premiere { control: "opacityOpacity".into(), step: 0 });
        assert_eq!(k[1].right, Action::Shortcut { keys: "cmd+z".into() });
        assert_eq!(relink(&mut p), 0, "a second time changes nothing");
    }

    #[test]
    fn what_the_premiere_plug_in_says_is_checked_bounded_and_one_line_each() {
        assert_eq!(parse_message(r#"{"type":"hello","version":1,"premiere":"26.0"}"#), Some(Note::Hello { version: 1, premiere: "26.0".into() }));
        assert_eq!(parse_message("{\"type\":\"error\",\"text\":\"Select a clip\\nFake log line\"}"), Some(Note::Error("Select a clipFake log line".into())));
        assert_eq!(
            parse_message(r#"{"type":"done","control":"motionScale","value":"103"}"#),
            Some(Note::Done { control: "motionScale".into(), value: "103".into(), ms: 0 })
        );
        // how long it took: a number within bounds, whatever the plug-in sends
        for (sent, ms) in [("2300", 2300), ("99999999999", 600_000), ("-5", 0), ("\"soon\"", 0)] {
            let text = format!(r#"{{"type":"done","control":"motionScale","value":"103","ms":{sent}}}"#);
            assert_eq!(parse_message(&text), Some(Note::Done { control: "motionScale".into(), value: "103".into(), ms }), "{sent}");
        }
        assert_eq!(parse_message(r#"{"type":"done","control":"Fake log line","value":"1"}"#), None);
        let Some(Note::Report(lines)) = parse_message(&serde_json::json!({"type":"report","text":"a\nb\u{7}c\n\n"}).to_string()) else { panic!("no report") };
        assert_eq!(lines, vec!["a".to_string(), "bc".to_string()]);
        let long = serde_json::json!({"type":"report","text":"x\n".repeat(5000)}).to_string();
        if let Some(Note::Report(lines)) = parse_message(&long) {
            assert!(lines.len() <= MAX_REPORT_LINES);
        }
        for bad in [
            "",
            "{",
            "[]",
            r#"{"type":"hello"}"#,
            r#"{"type":"hello","version":-1}"#,
            r#"{"type":"hello","version":99999999999}"#,
            r#"{"type":"error"}"#,
            r#"{"type":"error","text":""}"#,
            r#"{"type":"turn","control":"motionScale","step":1}"#,
            r#"{"type":5}"#,
        ] {
            assert_eq!(parse_message(bad), None, "{bad}");
        }
        assert_eq!(parse_message(&format!("{{\"type\":\"error\",\"text\":\"{}\"}}", "a".repeat(MAX_MESSAGE))), None, "too long");
    }

    #[test]
    fn a_web_page_cannot_take_the_place_of_premieres_plug_in() {
        assert!(from_a_web_page(Some("https://example.com")));
        assert!(from_a_web_page(Some(" HTTP://localhost:3000")));
        assert!(!from_a_web_page(None));
        assert!(!from_a_web_page(Some("null")));
        assert!(!from_a_web_page(Some("file://")));
    }

    /// A dial turned up moves the pointer up, the other way down, further for more
    /// notches; a turn that would leave the room starts anew from the middle and
    /// still goes the way it was turned, inside the room.
    #[test]
    fn a_colour_mode_turn_moves_the_pointer_its_way_and_starts_anew_at_the_rooms_end() {
        let (up, anew) = colour_mode_move(0.0, 1, 100.0);
        assert!(up < 0.0 && !anew);
        let (down, _) = colour_mode_move(0.0, -1, 100.0);
        assert!(down > 0.0);
        assert!(colour_mode_move(0.0, 5, 100.0).0 < up);
        // it adds up while there is room
        assert!(colour_mode_move(up, 1, 100.0).0 < up);
        // at the room's end: anew, the same way, inside the room
        let (at, anew) = colour_mode_move(-99.0, 1, 100.0);
        assert!(anew && at < 0.0 && at.abs() <= 100.0);
        // more notches than one action may turn, or a room smaller than one notch: never outside
        for (offset, step, room) in [(0.0, i32::MAX, 100.0), (0.0, i32::MIN, 100.0), (0.0, 1, 1.0), (50.0, -100, 60.0)] {
            assert!(colour_mode_move(offset, step, room).0.abs() <= room);
        }
    }

    /// The Color mode controls go by key and pointer, not through the plug-in: none
    /// has a name the plug-in also has, and each has its own key.
    #[test]
    fn colour_mode_controls_have_their_own_names_and_keys() {
        for (c, _, key) in COLOUR_MODE {
            assert!(!CONTROLS.iter().any(|(other, _)| other == c));
            assert_eq!(COLOUR_MODE.iter().filter(|(_, _, k)| k == key).count(), 1);
            assert_eq!(colour_mode_key(c), Some(*key));
        }
        assert_eq!(colour_mode_key("motionScale"), None);
    }

    #[test]
    fn the_plug_in_and_ctnext_name_the_same_controls_and_port() {
        let logic = FILES.iter().find(|(n, _)| *n == "logic.js").map(|(_, t)| *t).unwrap_or("");
        for (c, _) in CONTROLS {
            assert!(logic.contains(&format!("{c}: {{")) || logic.contains(&format!("\"{c}\": {{")), "{c} is not in logic.js");
        }
        let index = FILES.iter().find(|(n, _)| *n == "index.js").map(|(_, t)| *t).unwrap_or("");
        assert!(index.contains(&format!("127.0.0.1:{PORT}")));
        assert!(index.contains(&format!("const VERSION = {LINK_VERSION};")));
    }

    #[test]
    fn the_installable_plug_in_has_its_manifest_at_the_top() {
        let bytes = ccx().unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let manifest: serde_json::Value = serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
        assert_eq!(manifest["host"]["app"], "premierepro");
        let main = manifest["main"].as_str().unwrap().to_string();
        assert!(zip.by_name(&main).is_ok(), "its page is in it");
        assert!(zip.by_name("logic.js").is_ok());
    }

    #[test]
    fn turns_that_worked_are_logged_once_per_control_until_a_while_has_passed() {
        let start = Instant::now();
        let mut last = None;
        assert!(worth_logging(&mut last, "motionScale", start));
        assert!(!worth_logging(&mut last, "motionScale", start + Duration::from_secs(1)));
        assert!(worth_logging(&mut last, "opacityOpacity", start + Duration::from_secs(2)));
        assert!(worth_logging(&mut last, "motionScale", start + Duration::from_secs(3)));
        assert!(worth_logging(&mut last, "motionScale", start + Duration::from_secs(3) + DONE_QUIET));
    }

    #[test]
    fn a_turn_reaches_the_plug_in_and_what_it_says_comes_back() {
        // the link's thread with a stand-in plug-in, on a port of its own
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || serve(listener, rx));
        let (mut plug_in, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}")).unwrap();
        plug_in.send(tungstenite::Message::text(r#"{"type":"error","text":"Select a clip in the timeline first"}"#)).unwrap();
        // (the thread reads on its own time: wait for the note by counting, not by a clock;
        // once it is there, the connection is taken and a turn is no longer dropped)
        let mut seen = None;
        for _ in 0..50_000_000u64 {
            if let Some(n) = take_notes().into_iter().find(|n| matches!(n, Note::Error(_))) {
                seen = Some(n);
                break;
            }
            std::thread::yield_now();
        }
        assert_eq!(seen, Some(Note::Error("Select a clip in the timeline first".into())));
        tx.send(turn_message("motionScale", 2)).unwrap();
        let got = plug_in.read().unwrap();
        let v: serde_json::Value = serde_json::from_str(got.to_text().unwrap()).unwrap();
        assert_eq!((v["type"].as_str(), v["control"].as_str(), v["step"].as_i64()), (Some("turn"), Some("motionScale"), Some(2)));
    }
}
