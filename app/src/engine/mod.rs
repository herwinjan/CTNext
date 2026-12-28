//! The console worker: runs on its own thread so knobs, buttons and screens
//! keep working while the CTnext window is hidden behind other apps
//! (macOS stops drawing covered windows, so the window can't do this job).

use crate::actions;
use crate::config::{Action, KeyBinding, KnobBinding, Page, Profile};
use crate::device::{DeviceCmd, DeviceMsg};
use crate::protocol::{self, Control, InputEvent};
use crate::render::{self, Canvas, Renderer};
use crate::util::LockExt;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod input;
use input::*;
mod worker;
pub use worker::*;
#[cfg(test)]
mod tests;

/// State shared by the window and the worker.
pub struct Live {
    /// The window with the drawing of the console is on screen (plug-in values are kept
    /// up to date for it too, also without a console).
    pub drawing_shown: bool,
    pub profiles: Vec<Profile>,
    pub profile: usize,
    pub page: usize,
    pub knob_page: usize,
    /// Keys with several states that are not in their first now: (profile, page, key)
    /// to the state shown (from 0). Kept while CTnext runs (not saved: a restart starts
    /// every key in its first state).
    pub key_states: BTreeMap<(usize, usize, usize), usize>,
    /// The stopwatches of keys with a Timer action: (profile, page, key). Kept while
    /// CTnext runs, as `key_states`.
    pub timers: HashMap<(usize, usize, usize), Stopwatch>,
    /// The Mac is locked or asleep: the console is dark (see `sleep_mac`).
    pub asleep: bool,
    /// Where each profile was when it was left (by name): key page, knob page, wheel
    /// page. Coming back to it shows that again (while CTnext runs; not saved).
    pub left_at: HashMap<String, (usize, usize, Option<usize>)>,
    /// Keys and strips are one screen (newer firmware; always on a Live).
    pub combined: bool,
    /// Which console this is for: a Live gets nothing for a wheel or square buttons.
    pub model: protocol::Model,
    pub brightness: u8,
    pub follow: bool,
    /// "Advanced view" is on: traces for finding faults go to the log too.
    pub trace: bool,
    pub pressed: HashSet<Control>,
    /// The button holding the console's Fn (its Fn page, the Fn actions of keys and
    /// knobs), if any.
    pub fn_held_by: Option<Control>,
    /// The button holding the Mac's Fn key down, if any (the same button, unless it
    /// works for only one of the two).
    pub mac_fn_by: Option<Control>,
    /// When the Fn button went down, and whether anything else was used meanwhile.
    pub fn_down_at: Option<Instant>,
    pub fn_combined: bool,
    /// A button doing its Fn action now (the Mac's Fn is let go meanwhile).
    pub fn_action_by: Option<Control>,
    /// A page shown while a button is held (the Fn page, or "Show a page while held"):
    /// where to go back to when it is let go.
    pub peek: Option<Peek>,
    /// Buttons holding a modifier key down ("Toets vasthouden").
    pub holding: HashMap<Control, String>,
    pub flash: HashMap<Control, Instant>,
    pub touches: HashMap<u8, (u16, u16, usize, usize)>,
    /// When each touch began (for the tap log).
    pub touch_began: HashMap<u8, Instant>,
    /// The last tap on each touch key, and the key last tapped with what it showed
    /// then: its changes in the next seconds go to the log (to find double taps).
    pub last_tap: HashMap<usize, Instant>,
    pub tap_trace: Option<(usize, Instant, String)>,
    pub knob_rot: [f32; 7],
    pub wheel_note: (String, String),
    /// Picture shown on the wheel with the note (file, white).
    pub wheel_icon: (String, bool),
    pub serial: Option<String>,
    pub version: Option<String>,
    pub logs: Vec<String>,
    pub generation: u64,
    pub settings_changed: bool,
    /// A short buzz confirms each button press (setting "Trilletje bij knopdruk").
    pub vibrate: bool,
    /// Where the wheel screen's rim begins (see `Config::ghost_rim`).
    pub ghost_rim: u16,
    /// A Lightroom tool is open (crop, masking, spot removal...): its own pages
    /// and, for crop and masking, its own wheel.
    pub crop: Option<ToolMode>,
    /// The wheel page on the big wheel (None: the profile's plain wheel).
    pub wheel_page: Option<usize>,
    /// On that page: the chosen slider (list) or the picked area (areas).
    pub wheel_item: Option<usize>,
    /// A finger is on the wheel screen: where and when it came down, and whether
    /// the wheel was turned meanwhile (then it was no tap).
    pub wheel_touch: Option<(u16, u16, Instant, bool)>,
    /// Colour wheel: where the finger on the wheel's screen was last, to follow it.
    pub wheel_slide: Option<(u16, u16)>,
    /// A list on the wheel: the height the finger last moved the list from, and where it
    /// was at the last report (see `input::list_slide`).
    pub list_slide: Option<(i32, i32)>,
    /// The wheel page whose area opened the one shown (a selector's "Tone Curve", say):
    /// a swipe sideways goes back to it.
    pub wheel_back: Option<usize>,
    /// Where Lightroom's slider stands that the wheel changes now (see `wheel_slider`).
    pub lr_slider: Option<crate::lightroom::Slider>,
    /// The finger on the wheel screen slid through a list or over a colour wheel (so
    /// that touch was no tap, and not because the wheel turned).
    pub slid: bool,
    /// The finger on the wheel screen swiped to another screen: the rest of that touch
    /// does nothing (no slide through the new page's list or colour wheel).
    pub swiped: bool,
    /// When a swipe last went to another screen: just after it, the wheel screen takes
    /// no tap and no tap with two fingers (see `input::AFTER_SWIPE`).
    pub swipe_at: Option<Instant>,
    /// Where the console last reported a finger on the wheel screen.
    pub wheel_last: Option<(u16, u16)>,
    /// Two fingers on the wheel screen (the console gives them the same number: the
    /// second shows as a jump), see `input::second_finger`. Such a touch is no tap,
    /// swipe or slide.
    pub wheel_two: Option<TwoFingers>,
    /// Ring around the wheel's screen (setting, see Config::wheel_ring).
    pub wheel_ring: u8,
    /// Apps that never switch the profile (empty: the option is off).
    pub ignored_apps: Vec<String>,
    /// Strength of the button lamps in percent.
    pub lamp_brightness: u8,
    /// Keyboard mode: held by this button, or locked on (Fn + keyboard button).
    pub keyboard_held: Option<Control>,
    pub keyboard_locked: bool,
    /// The control last used on the console, counted (the window selects it to edit).
    pub last_used: Option<(Control, u64)>,
    /// Where "Terug" goes: (profile, page) before each move made on the console.
    pub back: Vec<(usize, usize)>,
    /// Why this profile is on (shown in the window's title strip).
    pub why: String,
    /// The app in front as last reported (in order with the console's input).
    pub front: Option<actions::FrontApp>,
    /// The apps using a microphone now (in a call), as last reported.
    /// The Premiere control whose working turn was last logged, and when.
    pub premiere_logged: Option<(String, Instant)>,
    pub calls: Vec<actions::FrontApp>,
    /// Recent ghost touches of the wheel screen: (x, y, when).
    ghost_spots: Vec<(u16, u16, Instant)>,
    /// Show what knobs and the wheel do under their names (setting).
    pub show_hints: bool,
    /// Letter tiles on keys without a picture (setting).
    pub letter_tiles: bool,
}

/// Where the console was before a page was shown while a button is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peek {
    /// The button held.
    pub by: Control,
    pub profile: usize,
    pub page: usize,
    pub knob_page: usize,
    pub wheel_page: Option<usize>,
}

/// What 1-8 do in keyboard mode: the keys printed under them.
fn keyboard_key(round: u8) -> Action {
    let key = |k: &str| Action::Shortcut { keys: k.into() };
    let hold = |k: &str| Action::HoldKey { key: k.into() };
    match round {
        0 => key("tab"),
        1 => hold("shift"),
        2 => hold("ctrl"),
        3 => hold("alt"),
        4 => hold("cmd"),
        5 => key("space"),
        6 => key("forwarddelete"),
        _ => key("delete"),
    }
}

/// Square buttons that are dark and do nothing in keyboard mode: Undo, Save, E.
fn dark_in_keyboard_mode(square: u8) -> bool {
    matches!(square, 2 | 3 | 11)
}

/// In keyboard mode A-D are the arrows printed on them (unlike the original console,
/// where they rest).
fn keyboard_arrow(square: u8) -> Option<Action> {
    let key = match square {
        6 => "up",
        7 => "down",
        8 => "left",
        9 => "right",
        _ => return None,
    };
    Some(Action::Shortcut { keys: key.into() })
}

/// A Lightroom tool mode, as the original's layout modes: the keys and knobs jump to
/// the tool's pages, and two tools have a two-part wheel (tap a half or press the
/// wheel to switch): crop ("Adjust Crop Wheel": straighten / size) and masking
/// ("Brush Wheel": feather / brush size).
#[derive(Clone, Debug, PartialEq)]
pub struct ToolMode {
    /// Lightroom's name of the tool: crop, masking, dust...
    pub tool: String,
    /// The chosen half of the two-part wheel (0 = top).
    pub half: usize,
    pub angle: Option<f32>,
    /// Pages to return to when the tool closes.
    pub back: Option<(usize, usize)>,
}

/// Start of the imported page names for a tool Lightroom reports, from the original
/// profile's layout modes (crop, dust, redeye, upright, white_balance,
/// defringe_color, hue_target, masking).
pub fn tool_pages(tool: &str) -> Option<&'static str> {
    Some(match tool {
        "crop" => "Crop Overlay · ",
        "masking" | "localized" | "gradient" | "circularGradient" => "Masking · ",
        "dust" | "remove" => "Remove · ",
        "redeye" => "Red Eye Correction · ",
        "upright" => "Guided Upright · ",
        "white_balance" | "whiteBalance" | "wb" => "White Balance Selector · ",
        "defringe_color" | "defringe" => "Fringe Color Selector · ",
        "hue_target" | "targetedAdjustment" => "Target Adjustment · ",
        _ => return None,
    })
}

/// What each half of a tool's wheel does when turned one step to the right or left.
fn wheel_half(tool: &str, half: usize, right: bool, fast: bool) -> Option<Action> {
    let step = if fast { 2 } else { 1 } * if right { 1 } else { -1 };
    Some(match (tool, half) {
        ("crop", 0) => Action::Lightroom { parameter: "CropRotate".into(), direction: step },
        ("crop", _) => Action::Lightroom { parameter: "CropSize".into(), direction: step },
        // Lightroom's own brush keys: shift+] / shift+[ feather, ] / [ size.
        ("masking", 0) => Action::Shortcut { keys: if right { "shift+]" } else { "shift+[" }.into() },
        ("masking", _) => Action::Shortcut { keys: if right { "]" } else { "[" }.into() },
        _ => return None,
    })
}

fn wheel_titles(tool: &str) -> Option<[&'static str; 2]> {
    match tool {
        "crop" => Some([t!("Rotate"), t!("Size")]),
        "masking" => Some([t!("Feather"), t!("Brush")]),
        _ => None,
    }
}

/// A key combination as short as it gets on the console: "Cmd+Z", "←" (the console's
/// font has no ⌘ or ⇧).
fn short_keys(keys: &str) -> String {
    keys.split('+')
        .map(|k| match k.trim().to_lowercase().as_str() {
            "cmd" | "command" => "Cmd".to_string(),
            "shift" => "Shift".into(),
            "alt" | "option" | "opt" => "Alt".into(),
            "ctrl" | "control" => "Ctrl".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "return" | "enter" => "Enter".into(),
            "escape" | "esc" => "Esc".into(),
            "delete" | "backspace" => t!("Bksp").into(),
            "forwarddelete" | "del" => "Del".into(),
            "space" => t!("Space").into(),
            "tab" => "Tab".into(),
            "" => "+".into(),
            k => k.to_uppercase(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// What a knob does, as short as possible: turning (only when it are keys) and
/// pressing ("●"). Lines that are too long for the screen are left out when drawn.
pub(crate) fn knob_hint(k: &KnobBinding) -> String {
    let mut lines = Vec::new();
    if let (Action::Shortcut { keys: l }, Action::Shortcut { keys: r }) = (&k.left, &k.right) {
        let (l, r) = (short_keys(l), short_keys(r));
        // the same modifiers on both sides are said once: "Cmd -/="
        let lp = l.rfind('+').map(|i| &l[..i]);
        let rp = r.rfind('+').map(|i| &r[..i]);
        lines.push(match (lp, rp) {
            (Some(a), Some(b)) if a == b && l.len() > a.len() + 1 && r.len() > b.len() + 1 => format!("{a} {}/{}", &l[a.len() + 1..], &r[b.len() + 1..]),
            _ => format!("{l}/{r}"),
        });
    }
    let press = match &k.press {
        Action::Shortcut { keys } => Some(short_keys(keys)),
        Action::Lightroom { direction: 0, parameter } if !crate::lightroom::is_command(parameter) => Some(t!("reset").into()),
        Action::Mute => Some(t!("mute").into()),
        _ => None,
    };
    if let Some(p) = press {
        lines.push(format!("● {p}"));
    }
    lines.join("\n")
}

/// What a clipboard key says: its own name (if any) over what is on the clipboard.
fn clipboard_label(name: &str, peek: &crate::pasteboard_mac::Peek) -> String {
    use crate::pasteboard_mac::Peek;
    let shown = match peek {
        Peek::Text(t) => t.clone(),
        Peek::Hidden => "•••".to_string(),
        Peek::Other => t!("Picture or file").to_string(),
        Peek::Empty => t!("Empty").to_string(),
    };
    if name.trim().is_empty() { shown } else { format!("{}\n{shown}", name.trim()) }
}

/// The text under a knob's name on the side screen: your own, else (with the hints on)
/// what CTnext says it does. Your own shows also with the hints off: you typed it.
/// What an info knob shows (one of its three actions is "Info on the key"), if it is one.
fn knob_info(k: &KnobBinding) -> Option<&str> {
    [&k.press, &k.left, &k.right].into_iter().find_map(|a| if let Action::Info { what } = a { Some(what.as_str()) } else { None })
}

/// An info knob's value in its corner of the side screen: two short lines at most.
fn info_line(what: &str) -> String {
    let short = |m: Option<crate::meters::Reading>| m.map(|m| m.text).unwrap_or_else(|| "—".into());
    match what {
        "cpu_gpu" => format!("CPU {}\nGPU {}", short(crate::meters::reading("cpu")), short(crate::meters::reading("gpu"))),
        w if crate::config::is_meter(w) => match crate::meters::reading(w) {
            Some(m) if m.detail.is_empty() => m.text,
            Some(m) => format!("{}\n{}", m.text, m.detail),
            None => t!("none").into(),
        },
        _ => {
            let t = crate::util::clock::Local::now();
            match what {
                "seconds" => t.time_with_seconds(),
                "date" => t.date_short(),
                "week" => format!("{} {}", t!("week"), t.iso_week()),
                "moon" => crate::util::clock::moon_next_lines(&t).0,
                _ => t.time(),
            }
        }
    }
}

fn knob_text(k: &KnobBinding, show_hints: bool) -> String {
    match k.hint.trim() {
        "" if show_hints => knob_hint(k),
        "" => String::new(),
        own => own.to_string(),
    }
}

/// The round screen for a wheel page.
/// `values`: per item a plug-in's value to show under its name ("" for none).
/// The symbols that stand for play and pause: a key with one of them (or none)
/// takes the one a plug-in gives for the state, so ▶ and ⏸ say what a press does.
const STATE_SYMBOLS: [&str; 3] = ["tabler:player-play", "tabler:player-pause", "tabler:player-stop"];

/// The picture a plug-in key shows, and whether it is drawn white: the plug-in's
/// symbol for the state when the key has none of its own or one of the same kind.
fn state_icon<'a>(own: &'a str, tint: bool, f: &'a crate::plugins::Face) -> (&'a str, bool) {
    let Some(icon) = f.icon.as_deref() else { return (own, tint) };
    let modern = crate::symbols::modernise(own);
    let own_kind = modern.as_deref().unwrap_or(own);
    if own.is_empty() {
        (icon, true)
    } else if STATE_SYMBOLS.contains(&own_kind) {
        (icon, tint)
    } else {
        (own, tint)
    }
}

fn wheel_page_canvas(r: &Renderer, wp: &crate::config::WheelPage, item: Option<usize>, rotation: f32, values: &[String]) -> Canvas {
    let with_value = |i: usize| -> String {
        let label = wp.items.get(i).map(|b| b.label.as_str()).unwrap_or("");
        match values.get(i).map(String::as_str).unwrap_or("") {
            "" => label.to_string(),
            v if label.is_empty() => v.to_string(),
            v => format!("{label}\n{v}"),
        }
    };
    use crate::config::WheelLayout;
    match wp.layout {
        WheelLayout::Clock => return r.wheel_clock(&crate::util::clock::Local::now(), rotation),
        WheelLayout::Info => return r.wheel_info(&crate::util::clock::Local::now(), rotation),
        WheelLayout::Colour => {
            let which = [t!("Global"), t!("Shadows"), t!("Midtones"), t!("Highlights")].get(wp.colour_wheel as usize).copied().unwrap_or("");
            return r.wheel_colour(&wp.name, which);
        }
        _ => {}
    }
    if wp.layout == WheelLayout::List {
        let n = wp.items.len();
        let i = item.unwrap_or(0).min(n.saturating_sub(1));
        if n == 0 {
            return r.wheel(&wp.name, "", rotation, "", false);
        }
        // a value goes in the line under it
        let label = wp.items.get(i).map(|b| b.label.as_str()).unwrap_or("");
        let under = match values.get(i).map(String::as_str).unwrap_or("") {
            "" => format!("{} · {}/{}", wp.name, i + 1, n),
            v => v.replace('\n', " · "),
        };
        return r.wheel_list(label, &under, rotation);
    }
    let labels: Vec<String> = (0..wp.layout.zones()).map(with_value).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let icons: Vec<(&str, bool)> = (0..wp.layout.zones()).map(|i| wp.items.get(i).map_or(("", false), |b| (b.icon.as_str(), b.icon_tint))).collect();
    r.wheel_zones(wp.layout, &labels, &icons, item, rotation)
}

/// Where on the wheel's ring a slider at `at` (0..=1 over its range) is shown, as a turn:
/// its left end at the lower left, its right end at the lower right.
fn slider_turn(at: f32) -> f32 {
    (at - 0.5) * 0.75
}

/// Waveform the console plays for a press: effect 1, a short firm click
/// (the console's vibration command 0x1B takes one waveform number).
pub const PRESS_BUZZ: u8 = 1;

/// The colour of a key that shows a plug-in's state. `own`: the colour you chose;
/// `cover`: a picture lies over it.
fn face_color(own: [u8; 3], face: &crate::plugins::Face, cover: bool) -> [u8; 3] {
    // can't reach it: what it last said no longer counts, so its own colour, dimmed
    if face.problem.is_some() {
        return render::darken(own, 0.4);
    }
    let color = face.tone.map_or(own, crate::plugins::Tone::color);
    if face.on == Some(false) && !cover { render::darken(color, 0.4) } else { color }
}

/// A key's stopwatch: the time gathered before, and since when it runs (None: paused).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stopwatch {
    pub banked: Duration,
    pub since: Option<Instant>,
}

/// Holding a stopwatch key at least this long sets it back to zero (a tap: start or pause).
pub const TIMER_RESET_HOLD: Duration = Duration::from_millis(700);

impl Stopwatch {
    pub fn elapsed(&self, now: Instant) -> Duration {
        self.banked + self.since.map(|s| now.saturating_duration_since(s)).unwrap_or_default()
    }

    /// A press of `held` long: a tap starts or pauses it, a hold sets it back to zero
    /// (and stopped).
    pub fn press(&mut self, held: Duration, now: Instant) {
        if held >= TIMER_RESET_HOLD {
            *self = Stopwatch::default();
        } else if self.since.is_some() {
            *self = Stopwatch { banked: self.elapsed(now), since: None };
        } else {
            self.since = Some(now);
        }
    }

    /// "4:07", "1:02:03" (over an hour), "0:00" at rest.
    pub fn text(&self, now: Instant) -> String {
        let s = self.elapsed(now).as_secs();
        let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
        if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
    }
}

/// The profile to go to when the app of profile `shown` no longer runs: the first one
/// for all apps. None: stay (a profile for all apps, its app still running, or no
/// profile for all apps to go to).
pub(crate) fn after_closed_app(profiles: &[Profile], shown: usize, running: impl Fn(&str) -> bool) -> Option<usize> {
    let app = profiles.get(shown)?.app.trim();
    if app.is_empty() || running(app) {
        return None;
    }
    profiles.iter().position(|p| p.app.trim().is_empty()).filter(|&t| t != shown)
}

impl Live {
    /// A line for the window's log from outside the worker (a plug-in). The worker
    /// trims the log on its rounds, which can be an hour apart without a console: so a
    /// plug-in that only writes lines can't make it grow meanwhile, it is trimmed here too.
    pub fn add_log(&mut self, line: String) {
        self.logs.push(line);
        if self.logs.len() > 2 * worker::MAX_LOGS {
            self.logs.drain(..worker::MAX_LOGS);
        }
    }

    /// What a touch key shows now, in words: its plug-in state (for the tap log).
    fn key_state(&self, k: usize) -> String {
        let Some(f) = crate::plugins::face(&format!("k{k}")) else { return "—".into() };
        let mut parts = Vec::new();
        match f.icon.as_deref() {
            Some("tabler:player-pause") => parts.push("⏸ (plays)".to_string()),
            Some("tabler:player-play") => parts.push("▶ (stopped)".to_string()),
            Some(i) => parts.push(i.to_string()),
            None => {}
        }
        if !f.text.is_empty() {
            parts.push(format!("\"{}\"", f.text.replace('\n', " / ")));
        }
        if let Some(on) = f.on {
            parts.push(if on { "on".into() } else { "off".into() });
        }
        if let Some(t) = f.tone {
            parts.push(format!("{t:?}").to_lowercase());
        }
        if let Some(p) = f.problem {
            parts.push(format!("problem: {p}"));
        }
        if parts.is_empty() { "—".into() } else { parts.join(", ") }
    }

    /// A tap on touch key k in the log: how long, how soon after the last one, what
    /// it does and what the key showed; its changes after it follow (trace_tap_result).
    fn log_tap(&mut self, k: usize, a: &Action, held: Option<Duration>, id: u8, now: Instant) {
        let held = held.map(|d| format!("{} ms", d.as_millis())).unwrap_or_else(|| "?".into());
        let since = self
            .last_tap
            .insert(k, now)
            .map(|t| now.saturating_duration_since(t))
            .filter(|d| *d < Duration::from_secs(10))
            .map(|d| format!(", {} ms after the previous tap", d.as_millis()))
            .unwrap_or_default();
        let state = self.key_state(k);
        let expected = match crate::plugins::face(&format!("k{k}")).and_then(|f| f.icon) {
            Some(i) if i == "tabler:player-pause" => " → expected: pause",
            Some(i) if i == "tabler:player-play" => " → expected: play",
            _ => "",
        };
        self.logs.push(format!("Tap key {} (touch {id}, held {held}{since}): {} | shows: {state}{expected}", k + 1, a.describe()));
        self.tap_trace = Some((k, now, state));
    }

    /// After a tap: each change the plug-in reports for that key, for 10 seconds.
    fn trace_tap_result(&mut self) {
        let Some((k, at, before)) = self.tap_trace.clone() else { return };
        let after = at.elapsed();
        if after > Duration::from_secs(10) {
            self.tap_trace = None;
            return;
        }
        let now = self.key_state(k);
        if now != before {
            self.logs.push(format!("Key {} {} ms after the tap: {now}", k + 1, after.as_millis()));
            self.tap_trace = Some((k, at, now));
        }
    }

    pub fn new(profiles: Vec<Profile>, brightness: u8, combined: bool, follow: bool) -> Live {
        let page =
            profiles.first().filter(|p| crate::lightroom::is_classic(&p.app)).map(|p| p.lightroom_page.min(p.pages.len().saturating_sub(1))).unwrap_or(0);
        let knob_page = profiles[0].default_knobs(page);
        Live {
            drawing_shown: false,
            profiles,
            profile: 0,
            page,
            knob_page,
            combined,
            model: Default::default(),
            brightness,
            follow,
            trace: false,
            pressed: HashSet::new(),
            fn_held_by: None,
            mac_fn_by: None,
            fn_down_at: None,
            fn_combined: false,
            fn_action_by: None,
            peek: None,
            holding: HashMap::new(),
            flash: HashMap::new(),
            touches: HashMap::new(),
            touch_began: HashMap::new(),
            last_tap: HashMap::new(),
            tap_trace: None,
            knob_rot: [0.0; 7],
            wheel_note: (String::new(), String::new()),
            wheel_icon: (String::new(), false),
            serial: None,
            version: None,
            logs: Vec::new(),
            generation: 1,
            settings_changed: false,
            vibrate: true,
            ghost_rim: crate::config::GHOST_RIM,
            crop: None,
            wheel_page: None,
            wheel_item: None,
            wheel_touch: None,
            list_slide: None,
            wheel_back: None,
            lr_slider: None,
            slid: false,
            swiped: false,
            swipe_at: None,
            wheel_last: None,
            wheel_two: None,
            wheel_slide: None,
            wheel_ring: 0,
            ignored_apps: Vec::new(),
            lamp_brightness: 100,
            keyboard_held: None,
            keyboard_locked: false,
            last_used: None,
            back: Vec::new(),
            why: String::new(),
            front: None,
            calls: Vec::new(),
            premiere_logged: None,
            ghost_spots: Vec::new(),
            show_hints: false,
            letter_tiles: false,
            key_states: BTreeMap::new(),
            timers: HashMap::new(),
            asleep: false,
            left_at: HashMap::new(),
        }
        .with_wheel_for_page()
    }

    /// Shows the wheel page that belongs to the current key page.
    fn with_wheel_for_page(mut self) -> Live {
        self.show_wheel_page(self.prof().default_wheel(self.page));
        self
    }

    /// Switches the big wheel to a wheel page (None: the plain wheel).
    pub fn show_wheel_page(&mut self, page: Option<usize>) {
        let page = page.filter(|p| *p < self.prof().wheel_pages.len());
        self.wheel_page = page;
        // (set again by a tap that opened this page from another one)
        self.wheel_back = None;
        // a list starts on its first slider, areas on "nothing picked"
        self.wheel_item = page.and_then(|p| {
            let wp = &self.prof().wheel_pages[p];
            (wp.layout == crate::config::WheelLayout::List && !wp.items.is_empty()).then_some(0)
        });
    }

    pub fn cur_wheel_page(&self) -> Option<&crate::config::WheelPage> {
        self.wheel_page.and_then(|p| self.prof().wheel_pages.get(p))
    }

    pub fn prof(&self) -> &Profile {
        &self.profiles[self.profile.min(self.profiles.len().saturating_sub(1))]
    }

    pub fn cur_page(&self) -> &Page {
        let p = self.prof();
        &p.pages[self.page.min(p.pages.len().saturating_sub(1))]
    }

    pub fn knob_page(&self) -> &Page {
        &self.prof().knob_pages()[self.knob_page.min(self.prof().knob_pages().len().saturating_sub(1))]
    }

    /// Horizontal swipes change keys; vertical swipes change both knob strips.
    pub fn swipe(&mut self, dx: f32, dy: f32) -> bool {
        if dx.abs().max(dy.abs()) < 30.0 {
            return false;
        }
        let vertical = dy.abs() > dx.abs();
        let delta = if (if vertical { dy } else { dx }) < 0.0 { 1 } else { -1 };
        self.step(vertical, delta, false)
    }

    /// One page on (`delta` 1) or back (-1): the knob settings when `knobs`, else the
    /// keys. Returns true when it changed. On the console a swipe stays among the pages
    /// of the group the current one is in (an original's workspace); `every_page` is the
    /// window's arrows, which have to reach every page: a page alone in its group (an
    /// imported HOME) could not be left with them otherwise.
    pub fn step(&mut self, knobs: bool, delta: isize, every_page: bool) -> bool {
        let current = if knobs { self.knob_page } else { self.page };
        let pages = if knobs { self.prof().knob_pages() } else { &self.prof().pages };
        let next = if every_page {
            current.saturating_add_signed(delta).min(pages.len().saturating_sub(1))
        } else {
            crate::config::page_step(pages, current, delta, false)
        };
        if next == current {
            return false;
        }
        if knobs {
            self.knob_page = next;
            self.wheel_note = (self.knob_page().name.clone(), format!("draaiknoppen {}", next + 1));
            self.wheel_icon = Default::default();
        } else {
            // Swiping the keys leaves the knob bank in place.
            let bank = self.knob_page;
            self.set_page(next);
            self.knob_page = bank;
        }
        true
    }

    /// Shows page `page` for as long as button `by` is held (see `peek`). Returns true
    /// when the page changed. A page that is not there, the page already shown or a
    /// second button while one is held change nothing.
    pub fn start_peek(&mut self, by: Control, page: usize) -> bool {
        if self.peek.is_some() || page >= self.prof().pages.len() || page == self.page {
            return false;
        }
        let peek = Peek { by, profile: self.profile, page: self.page, knob_page: self.knob_page, wheel_page: self.wheel_page };
        self.set_page(page);
        self.peek = Some(peek);
        true
    }

    /// Button `c` was let go: the page from before it was held comes back (true: it did).
    pub fn end_peek(&mut self, c: Control) -> bool {
        match self.peek.take() {
            Some(peek) if peek.by == c => {
                self.back_from_peek(peek);
                true
            }
            other => {
                self.peek = other;
                false
            }
        }
    }

    /// Back to the pages from before a page was shown while held (as far as they are
    /// still there: the window may have removed some meanwhile).
    fn back_from_peek(&mut self, peek: Peek) {
        if peek.profile != self.profile {
            return;
        }
        self.set_page(peek.page);
        self.knob_page = peek.knob_page.min(self.prof().knob_pages().len().saturating_sub(1));
        self.show_wheel_page(peek.wheel_page.filter(|w| *w < self.prof().wheel_pages.len()));
    }

    /// A page is shown while a console Fn button is held: its keys and knobs do what
    /// they do on that page (not their Fn actions), and the Mac must not see Fn with them.
    pub fn peeking_with_fn(&self) -> bool {
        self.fn_held_by.is_some() && self.peek.as_ref().is_some_and(|p| Some(p.by) == self.fn_held_by)
    }

    /// Returns true when the page actually changed.
    pub fn set_page(&mut self, p: usize) -> bool {
        let n = self.prof().pages.len();
        let p = p.min(n - 1);
        if p == self.page {
            return false;
        }
        self.page = p;
        self.knob_page = self.prof().default_knobs(p);
        // like the original's workspaces: each page brings its own wheel page. Not when
        // the wheel already shows a page of that same workspace: paging through the
        // key pages of a workspace leaves the wheel page you chose there.
        if !self.prof().wheel_pages.is_empty() {
            let to = self.prof().default_wheel(p);
            let group = |page: Option<usize>| page.and_then(|w| self.prof().wheel_pages.get(w)).map(|w| w.group.clone()).filter(|g| !g.is_empty());
            if group(to).is_none() || group(to) != group(self.wheel_page) {
                self.show_wheel_page(to);
            }
        }
        let name = self.cur_page().name.clone();
        self.wheel_note = (name, t!("page {p0} of {p1}", p0 = p + 1, p1 = n));
        self.wheel_icon = Default::default();
        true
    }

    /// New settings from the window: the profiles, and which profile and page it shows.
    /// When that is another profile than before (one before it was removed, say), its
    /// own knob and wheel pages come with it: the numbers of the old one's would show
    /// pages of this one that do not belong to the key page (or none at all).
    pub fn take_profiles(&mut self, profiles: Vec<Profile>, shown: usize, page: usize) {
        if profiles.is_empty() {
            return;
        }
        let before = self.prof().name.clone();
        // which keys show another state than their first goes by place: when profiles or pages were
        // added, removed or moved, those places may be other keys now (all first again)
        let places = |ps: &[Profile]| ps.iter().map(|p| (p.name.clone(), p.pages.iter().map(|g| g.name.clone()).collect::<Vec<_>>())).collect::<Vec<_>>();
        if places(&self.profiles) != places(&profiles) {
            self.key_states.clear();
        }
        self.profiles = profiles;
        self.profile = shown.min(self.profiles.len().saturating_sub(1));
        // (within the pages it has: the window clamps first now, a new caller might not)
        self.page = page.min(self.prof().pages.len().saturating_sub(1));
        let page = self.page;
        if self.prof().name != before {
            self.knob_page = self.prof().default_knobs(page);
            self.show_wheel_page(self.prof().default_wheel(page));
            return;
        }
        self.knob_page = self.knob_page.min(self.prof().knob_pages().len().saturating_sub(1));
        // (a wheel page removed: the one for the key page)
        if self.wheel_page.is_some_and(|w| w >= self.prof().wheel_pages.len()) {
            self.show_wheel_page(self.prof().default_wheel(page));
        }
    }

    pub fn set_profile(&mut self, i: usize) -> bool {
        if i == self.profile || i >= self.profiles.len() {
            return false;
        }
        // a page shown while a button is held: the profile is left where it was before
        // (and letting go later leaves the new profile alone)
        if let Some(peek) = self.peek.take() {
            self.back_from_peek(peek);
        }
        // where this one is now, for when it comes back
        let leaving = self.prof().name.clone();
        self.left_at.insert(leaving, (self.page, self.knob_page, self.wheel_page));
        self.profile = i;
        self.page = if crate::lightroom::is_classic(&self.prof().app) { self.prof().lightroom_page.min(self.prof().pages.len().saturating_sub(1)) } else { 0 };
        self.knob_page = self.prof().default_knobs(self.page);
        self.show_wheel_page(self.prof().default_wheel(self.page));
        // back to where it was left, as far as those pages are still there
        if let Some(&(page, knobs, wheel)) = self.left_at.get(&self.prof().name)
            && page < self.prof().pages.len()
        {
            self.page = page;
            self.knob_page = knobs.min(self.prof().knob_pages().len().saturating_sub(1));
            self.show_wheel_page(wheel.filter(|w| *w < self.prof().wheel_pages.len()));
        }
        self.touches.clear();
        self.touch_began.clear();
        // keyboard mode locked on: only a keyboard button can unlock it, so a profile
        // without one would keep the round buttons Tab, Shift… for good
        if self.keyboard_locked && !self.prof().square.iter().any(|k| k.action == Action::KeyboardMode) {
            self.keyboard_locked = false;
        }
        self.wheel_note = (self.prof().name.clone(), t!("profile").into());
        self.wheel_icon = Default::default();
        let n = self.prof().name.clone();
        self.logs.push(t!("Profile: {n}", n = n));
        true
    }

    /// The profile that wants to stay on while its app is in a call, the highest in
    /// the list when there are more.
    fn call_profile(&self) -> Option<usize> {
        self.profiles.iter().position(|p| p.in_call_first && self.calls.iter().any(|c| actions::app_matches(&p.app, c)))
    }

    /// The apps in a call changed: the profile follows (a call's profile comes first,
    /// after it the one of the app in front).
    pub fn calls_changed(&mut self, calls: Vec<actions::FrontApp>) -> bool {
        self.calls = calls;
        if let Some(front) = self.front.clone() {
            return self.follow_front(&front);
        }
        match self.call_profile() {
            Some(t) if self.follow => self.call_switch(t),
            _ => false,
        }
    }

    fn call_switch(&mut self, t: usize) -> bool {
        let app = crate::catalog::app_display(&self.profiles[t].app);
        self.why = t!("automatic: {app} in a call", app = app);
        self.set_profile(t)
    }

    /// Picks the profile that belongs to the app in front.
    pub fn follow_front(&mut self, front: &actions::FrontApp) -> bool {
        let n = front.name.to_lowercase();
        if !self.follow {
            return false;
        }
        // a call goes first: its keys stay at hand while working in another app
        if let Some(t) = self.call_profile() {
            return self.call_switch(t);
        }
        // CTnext itself, or a helper popping up for a moment, keeps the profile as it
        // is; unless its app was closed (quitting Safari brings back the window behind
        // it, often CTnext's): then the profile for all apps
        let path = front.path.to_lowercase();
        if n.contains("ctnext")
            || n.contains("paneel")
            || self.ignored_apps.iter().any(|a| {
                let a = a.trim().to_lowercase();
                !a.is_empty() && (n == a || path.ends_with(&format!("/{a}.app")))
            })
        {
            let Some(t) = after_closed_app(&self.profiles, self.profile, actions::app_is_running) else { return false };
            self.why = t!("{app} was closed", app = crate::catalog::app_display(&self.prof().app));
            return self.set_profile(t);
        }
        let own = self.profiles.iter().position(|p| actions::app_matches(&p.app, front));
        let target = own.or_else(|| self.profiles.iter().position(|p| p.app.trim().is_empty()));
        let app = crate::catalog::app_display(&front.name);
        match target {
            Some(t) => {
                self.why = if own.is_some() { t!("automatic: {app} in front", app = app) } else { t!("{app} in front, has no profile of its own", app = app) };
                // (the window sees the new reason also when the profile stays)
                self.set_profile(t)
            }
            None => false,
        }
    }

    #[cfg(test)]
    fn pages_key_action_for_test(&mut self, key: usize, a: Action) {
        let (p, page) = (self.profile, self.page);
        self.profiles[p].pages[page].keys[key].action = a;
    }

    pub fn keyboard_mode(&self) -> bool {
        self.keyboard_held.is_some() || self.keyboard_locked
    }

    /// The lamp of a square button: its colour, off when it does nothing.
    pub fn square_color(&self, i: usize) -> [u8; 3] {
        let b = &self.prof().square[i];
        if self.keyboard_mode() {
            if dark_in_keyboard_mode(i as u8) {
                return [0, 0, 0];
            }
            if keyboard_arrow(i as u8).is_some() {
                return [255, 255, 255];
            }
            // the keyboard button: red while locked on, as on the original
            if b.action == Action::KeyboardMode {
                return if self.keyboard_locked { [255, 40, 30] } else { [255, 255, 255] };
            }
        }
        if is_hush(&b.action) {
            return hush_lamp(b.color);
        }
        if b.action == Action::None && b.fn_action == Action::None { [0, 0, 0] } else { b.color }
    }

    pub fn led_color(&self, i: usize) -> [u8; 3] {
        // keyboard mode: 1-8 are keys, all soft white
        if self.keyboard_mode() {
            return [255, 255, 255];
        }
        let b = &self.prof().round[i];
        match b.action {
            // another page's button: half as bright as the one of the page you are on
            Action::GotoPage { page } if page != self.page => render::darken(b.color, 0.5),
            // the same for another profile
            Action::GotoProfile { ref name } if *name != self.prof().name => render::darken(b.color, 0.5),
            Action::None => [0, 0, 0],
            ref a if is_hush(a) => hush_lamp(b.color),
            _ => b.color,
        }
    }

    pub fn key_canvas(&self, r: &Renderer, i: usize) -> Canvas {
        self.key_picture(r, i, None, false)
    }

    /// A key as the console shows it, in another style if asked (the Inspector's choices);
    /// `whole`: a block's whole picture instead of this key's part of it.
    pub fn key_picture(&self, r: &Renderer, i: usize, style: Option<crate::config::KeyStyle>, whole: bool) -> Canvas {
        // a key under a block shows its part of the block
        let page = self.cur_page();
        let o = page.key_owners()[i];
        let (cols, rows) = page.block_size(o);
        let owner = &self.key_shown(o);
        if owner.action.shows_live() && o != i {
            return Canvas::new(90, 90, [0, 0, 0]);
        }
        let picture = matches!(owner.action, Action::Plugin { .. }).then(|| crate::plugins::image(&format!("k{o}"))).flatten();
        if !owner.action.shows_live() && ((cols, rows) != (1, 1) || picture.is_some()) {
            let face = matches!(owner.action, Action::Plugin { .. }).then(|| crate::plugins::face(&format!("k{o}"))).flatten().unwrap_or_default();
            // off: dimmed; not over a cover (paused, the colour you chose stays as it is,
            // like the cover itself)
            let color = face_color(page.key_color(owner), &face, picture.is_some());
            let pressed = self.pressed.contains(&Control::Key(o as u8));
            r.set_tiles(false);
            // can't reach it: its own name only, dimmed, with a sign
            let problem = face.problem.is_some();
            let look = if problem {
                render::Look { style: style.unwrap_or(owner.style), accent: owner.accent, level: None, on: None }
            } else {
                render::Look { style: style.unwrap_or(owner.style), accent: owner.accent, level: face.level, on: face.on }
            };
            let text = if problem { "" } else { face.text.as_str() };
            let (icon, tint) = if problem { (owner.icon.as_str(), owner.icon_tint) } else { state_icon(&owner.icon, owner.icon_tint, &face) };
            // a cover takes the icon's place (the Inspector greys the icon out), also while
            // there is no cover
            let icon = if crate::plugins::brings_picture(&owner.action) { "" } else { icon };
            // a plug-in's number over several keys: large, or with its graph, as on one key
            let kind = owner.value_look.for_value(text);
            if picture.is_none() && !text.is_empty() && kind != crate::config::ValueLook::Even {
                let color = if owner.warn.hit(text) { crate::plugins::Tone::Alert.color() } else { color };
                let series = (kind == crate::config::ValueLook::Graph).then(|| crate::plugins::series_of(&format!("k{o}"))).flatten();
                let c = match series {
                    Some(series) => {
                        let columns = crate::history::columns(&series, owner.graph_span.seconds(), render::Renderer::graph_columns(cols));
                        r.block_graph(cols, rows, &owner.label, text, &columns, owner.warn, Default::default(), color, pressed, &look)
                    }
                    None => {
                        let kind = if kind == crate::config::ValueLook::Graph { crate::config::ValueLook::Large } else { kind };
                        r.block_value(cols, rows, kind, &owner.label, text, color, pressed, icon, tint, &look)
                    }
                };
                if whole {
                    return c;
                }
                return c.crop((i % 4 - o % 4) * 90, (i / 4 - o / 4) * 90, 90, 90);
            }
            let mut c = r.block(
                cols,
                rows,
                &owner.label,
                color,
                pressed,
                icon,
                tint,
                picture.as_deref().filter(|_| !problem).map(|p| (p, owner.block.fit)),
                text,
                &look,
            );
            if problem {
                r.problem_badge(&mut c);
            }
            // a picture's own bar (an album cover's progress: the plug-in's choice)
            if picture.is_some()
                && !problem
                && owner.accent != crate::config::Accent::Value
                && let Some(level) = face.level
            {
                r.level_bar(&mut c, level, color);
            }
            if whole {
                return c;
            }
            return c.crop((i % 4 - o % 4) * 90, (i / 4 - o / 4) * 90, 90, 90);
        }
        let k = &self.key_shown(i);
        let pressed = self.pressed.contains(&Control::Key(i as u8));
        let color = if k.label.is_empty() && k.action == Action::None && k.icon.is_empty() { [0, 0, 0] } else { page.key_color(k) };
        let mut look = render::Look { style: style.unwrap_or(k.style), accent: k.accent, level: None, on: None };
        if let Action::Info { what } = &k.action {
            // a meter of the Mac with its graph: kept from when it shows
            if k.value_look == crate::config::ValueLook::Graph
                && graph_capable(&k.action)
                && let Some(m) = crate::meters::reading(what)
            {
                let series = format!("mac:{what}");
                crate::history::add(&series, f64::from(m.fraction) * 100.0);
                let name = if k.label.trim().is_empty() { crate::meters::name(what).to_string() } else { k.label.clone() };
                let columns = crate::history::columns(&series, k.graph_span.seconds(), GRAPH_COLUMNS);
                let color = if k.warn.hit(&m.text) { crate::plugins::Tone::Alert.color() } else { k.color };
                // the memory's pressure as a bar under it; the battery's power beside its name
                let power = (what == "battery").then(crate::meters::battery).flatten().map(|b| match (b.state, b.plugged) {
                    (crate::meters::Charge::Charging, _) => render::Power::Charging,
                    (_, true) => render::Power::Plugged,
                    _ => render::Power::OnBattery,
                });
                let extra = render::GraphExtra { bar: (what == "memory").then(|| (m.fraction, render::severity_of(&m, true))), power };
                // (the sign says it is charging; the ⚡ in the text would say it twice)
                let text = if power.is_some() { m.text.trim_end_matches(" ⚡").to_string() } else { m.text.clone() };
                return r.key_graph(&name, &text, &columns, k.warn, extra, color, pressed, &look);
            }
            return r.key_info(what, k.color, pressed, &look, &crate::util::clock::Local::now());
        }
        // a sound output key: lit while its output is the one in use (the others dimmed);
        // "the next one" says which one is in use now
        if let Action::AudioOutput { device } = &k.action {
            let now = crate::audio_mac::current_output();
            r.set_tiles(false);
            if device.is_empty() {
                let label = if k.label.is_empty() { k.action.describe() } else { k.label.clone() };
                let label = match now {
                    Some(n) => format!("{label}\n{n}"),
                    None => label,
                };
                return r.key_styled(&label, color, pressed, &k.icon, k.icon_tint, &look);
            }
            look.on = Some(now.as_deref() == Some(device.as_str()));
            let label = if k.label.is_empty() { k.action.describe() } else { k.label.clone() };
            return r.key_styled(&label, color, pressed, &k.icon, k.icon_tint, &look);
        }
        if k.action == Action::Timer {
            let w = self.timers.get(&(self.profile, self.page, i)).copied().unwrap_or_default();
            return r.key_timer(&k.label, &w.text(Instant::now()), w.since.is_some(), k.color);
        }
        if k.action == Action::Clipboard {
            r.set_tiles(false);
            return r.key_styled(&clipboard_label(&k.label, &crate::pasteboard_mac::peek()), color, pressed, &k.icon, k.icon_tint, &look);
        }
        // a plug-in's value on the key: a text under the name, dimmed when off, a bar
        if let Action::Plugin { .. } = &k.action
            && let Some(f) = crate::plugins::face(&format!("k{i}"))
        {
            // can't reach it: its own name only, dimmed, with a sign (the reason: in the Inspector)
            if f.problem.is_some() {
                r.set_tiles(false);
                let mut c = r.key_styled(&k.label, face_color(color, &f, false), pressed, &k.icon, k.icon_tint, &look);
                r.problem_badge(&mut c);
                return c;
            }
            // past a limit you set: red, over the colour the plug-in gives
            let color = if k.warn.hit(&f.text) { crate::plugins::Tone::Alert.color() } else { face_color(color, &f, false) };
            r.set_tiles(false);
            look.level = f.level;
            look.on = f.on;
            let (icon, tint) = state_icon(&k.icon, k.icon_tint, &f);
            let icon = if crate::plugins::brings_picture(&k.action) { "" } else { icon };
            let kind = k.value_look.for_value(&f.text);
            if kind == crate::config::ValueLook::Graph
                && let Some(series) = crate::plugins::series_of(&format!("k{i}"))
            {
                let columns = crate::history::columns(&series, k.graph_span.seconds(), GRAPH_COLUMNS);
                return r.key_graph(&k.label, &f.text, &columns, k.warn, Default::default(), color, pressed, &look);
            }
            if !f.text.is_empty() && kind != crate::config::ValueLook::Even {
                return r.key_value(kind, &k.label, &f.text, color, pressed, icon, tint, &look);
            }
            let label = match (k.label.is_empty(), f.text.is_empty()) {
                (_, true) => k.label.clone(),
                (true, false) => f.text.clone(),
                (false, false) => format!("{}\n{}", k.label, f.text),
            };
            return r.key_styled(&label, color, pressed, icon, tint, &look);
        }
        r.set_tiles(self.letter_tiles);
        // An action without a name or picture: what it does, in grey, or the key would
        // look as empty as one that does nothing.
        if k.label.is_empty() && k.icon.is_empty() && !matches!(k.action, Action::None | Action::Unavailable { .. }) {
            let mut c = r.key_styled("", color, pressed, "", false, &look);
            r.text_in_box(&mut c, &k.action.describe(), 7.0, 16.0, 76.0, 58.0, 13.0, [150, 150, 160]);
            return c;
        }
        r.set_letters(&k.letters);
        let c = r.key_styled(&k.label, color, pressed, &k.icon, k.icon_tint, &look);
        r.set_letters("");
        c
    }

    /// Touch key `i` of this page as it is shown now: a key with several states shows
    /// (and does) the state it is in.
    pub fn key_shown(&self, i: usize) -> KeyBinding {
        let k = self.cur_page().keys.get(i).cloned().unwrap_or_default();
        k.in_state(self.state_of_key(i))
    }

    /// The state touch key `i` of this page is in (from 0; always within its states:
    /// one removed since starts it at the first again).
    pub fn state_of_key(&self, i: usize) -> usize {
        let count = self.cur_page().keys.get(i).map_or(1, KeyBinding::state_count);
        self.key_states.get(&(self.profile, self.page, i)).copied().filter(|s| *s < count).unwrap_or(0)
    }

    /// A press of `held` long on stopwatch key `i` of this page.
    pub fn press_timer(&mut self, i: usize, held: Duration, now: Instant) {
        self.timers.entry((self.profile, self.page, i)).or_default().press(held, now);
    }

    /// A press on touch key `i`: what it does now. A key with several states does what
    /// the state shown does and goes to the next (after the last, the first again).
    pub fn press_key(&mut self, i: usize) -> Action {
        let k = self.key_shown(i);
        let count = k.state_count();
        if count > 1 {
            let at = (self.profile, self.page, i);
            match (self.state_of_key(i) + 1) % count {
                0 => self.key_states.remove(&at),
                next => self.key_states.insert(at, next),
            };
        }
        k.action
    }

    /// How often the console shows a clock now: every second (a clock with a
    /// seconds hand on the wheel), every minute (time or date), or not at all.
    pub fn clock_tick(&self) -> Option<Duration> {
        use crate::config::WheelLayout;
        let wheel = self.crop.is_none().then(|| self.cur_wheel_page()).flatten().map(|w| w.layout);
        if wheel == Some(WheelLayout::Clock) {
            return Some(Duration::from_secs(1));
        }
        // (a clipboard key: looked at each second; only a change is sent to the console)
        // (what each key shows now: a key with two states may be in its second)
        let shown: Vec<Action> = (0..self.cur_page().keys.len()).map(|i| self.key_shown(i).action).collect();
        let timing = (0..shown.len()).any(|i| shown[i] == Action::Timer && self.timers.get(&(self.profile, self.page, i)).is_some_and(|w| w.since.is_some()));
        if timing || shown.iter().any(|a| matches!(a, Action::Info { what } if what == "seconds") || *a == Action::Clipboard) {
            return Some(Duration::from_secs(1));
        }
        // (and the knobs that show the clock or a meter of the Mac beside them)
        let infos: Vec<&str> = shown
            .iter()
            .filter_map(|a| if let Action::Info { what } = a { Some(what.as_str()) } else { None })
            .chain(self.knob_page().knobs.iter().filter_map(knob_info))
            .collect();
        if infos.contains(&"seconds") {
            return Some(Duration::from_secs(1));
        }
        // (a sound output key: its light follows the output in use, also when it is
        // changed elsewhere, in Sound settings say)
        if shown.iter().any(|a| matches!(a, Action::AudioOutput { .. })) {
            return Some(Duration::from_secs(2));
        }
        // (the Mac's meters: looked at every two seconds; the battery is read less often)
        if infos.iter().any(|w| crate::config::is_meter(w)) {
            return Some(Duration::from_secs(2));
        }
        // (a graph moves on with the time, also while its value stays the same; only a
        // change of its picture is sent)
        if !self.graph_keys().is_empty() {
            return Some(Duration::from_secs(10));
        }
        let keys = !infos.is_empty();
        // (a paused stopwatch shows a time that does not change: no tick needed)
        (keys || wheel == Some(WheelLayout::Info)).then(|| Duration::from_secs(60))
    }

    /// The keys and knobs showing a plug-in action now, with the page's settings for it
    /// (ids: "k0".."k11" for keys, "n0".."n5" for knobs).
    pub fn plugin_watch(&self) -> Vec<crate::plugins::Watch> {
        let settings = &self.cur_page().plugins;
        let mut out = Vec::new();
        let mut add = |id: String, a: &Action| {
            if let Action::Plugin { plugin, action, params, .. } = a
                && !plugin.is_empty()
            {
                out.push(crate::plugins::Watch {
                    id,
                    plugin: plugin.clone(),
                    action: action.clone(),
                    params: params.clone(),
                    page: settings.get(plugin).cloned().unwrap_or_default(),
                });
            }
        };
        let owners = self.cur_page().key_owners();
        for i in 0..self.cur_page().keys.len() {
            // a key under a block does nothing of its own; one with two states, what it shows
            if owners.get(i) == Some(&i) {
                add(format!("k{i}"), &self.key_shown(i).action);
            }
        }
        for (i, k) in self.knob_page().knobs.iter().enumerate() {
            if let Some(a) = [&k.right, &k.press, &k.left].into_iter().find(|a| matches!(a, Action::Plugin { .. })) {
                add(format!("n{i}"), a);
            }
        }
        // the wheel: the items of its page shown now ("w0".."w3"), or the wheel itself
        let plugin_of = |b: &KnobBinding| [&b.press, &b.right, &b.left].into_iter().find(|a| matches!(a, Action::Plugin { .. })).cloned();
        if self.crop.is_none() {
            match self.cur_wheel_page() {
                Some(wp) => {
                    for (z, it) in wp.items.iter().enumerate() {
                        if let Some(a) = plugin_of(it) {
                            add(format!("w{z}"), &a);
                        }
                    }
                }
                None => {
                    if let Some(a) = plugin_of(&self.prof().wheel) {
                        add("wheel".into(), &a);
                    }
                }
            }
        }
        out
    }

    /// The keys on this page with a plug-in action.
    pub fn plugin_keys(&self) -> Vec<usize> {
        let page = self.cur_page();
        let owners = page.key_owners();
        (0..page.keys.len().min(12)).filter(|&i| matches!(self.key_shown(owners[i]).action, Action::Plugin { .. })).collect()
    }

    /// The keys to draw again with these: whole blocks.
    pub fn with_blocks(&self, keys: &BTreeSet<usize>) -> BTreeSet<usize> {
        let owners = self.cur_page().key_owners();
        (0..12).filter(|&i| keys.iter().any(|&k| k < 12 && owners[k] == owners[i])).collect()
    }

    /// The side screens with a knob that shows the clock or a meter (left, right).
    pub fn info_strips(&self) -> [bool; 2] {
        let k = &self.knob_page().knobs;
        let any = |r: std::ops::Range<usize>| r.into_iter().any(|i| k.get(i).is_some_and(|k| knob_info(k).is_some()));
        [any(0..3), any(3..6)]
    }

    /// Indices of the keys on this page that show the time or the clipboard.
    pub fn info_keys(&self) -> Vec<usize> {
        let graphs = self.graph_keys();
        (0..self.cur_page().keys.len())
            .filter(|&i| self.key_shown(i).action.shows_live() || matches!(self.key_shown(i).action, Action::AudioOutput { .. }) || graphs.contains(&i))
            .collect()
    }

    /// The graphs of plug-in values on every page of every profile, to keep up to date
    /// also while they are not shown (a page of graphs behind Fn is full when it comes),
    /// leaving out what `shown` already measures. Ids "g<profile>:<page>:<key>", the same
    /// each time, so a plug-in keeps following them.
    pub fn graph_watches(&self, shown: &[crate::plugins::Watch]) -> Vec<crate::plugins::Watch> {
        let mut measured: HashSet<String> = shown.iter().map(|w| w.series()).collect();
        let mut out = Vec::new();
        for (pi, p) in self.profiles.iter().enumerate() {
            for (gi, page) in p.pages.iter().enumerate() {
                for (ki, k) in page.keys.iter().enumerate() {
                    let Action::Plugin { plugin, action, params, .. } = &k.action else { continue };
                    if k.value_look != crate::config::ValueLook::Graph || plugin.is_empty() {
                        continue;
                    }
                    let w = crate::plugins::Watch {
                        id: format!("g{pi}:{gi}:{ki}"),
                        plugin: plugin.clone(),
                        action: action.clone(),
                        params: params.clone(),
                        page: page.plugins.get(plugin).cloned().unwrap_or_default(),
                    };
                    // (the same thing measured once; bounded, however many pages)
                    if out.len() < MAX_GRAPHS_ELSEWHERE && measured.insert(w.series()) {
                        out.push(w);
                    }
                }
            }
        }
        out
    }

    /// The Mac's meters that a graph shows somewhere, on any page of any profile.
    pub fn graph_meters(&self) -> BTreeSet<String> {
        self.profiles
            .iter()
            .flat_map(|p| p.pages.iter())
            .flat_map(|page| page.keys.iter())
            .filter(|k| k.value_look == crate::config::ValueLook::Graph && graph_capable(&k.action))
            .filter_map(|k| if let Action::Info { what } = &k.action { Some(what.clone()) } else { None })
            .collect()
    }

    /// The keys of this page that show a graph of a plug-in's value or a meter of the Mac.
    pub fn graph_keys(&self) -> Vec<usize> {
        (0..self.cur_page().keys.len())
            .filter(|&i| {
                let k = self.key_shown(i);
                k.value_look == crate::config::ValueLook::Graph && graph_capable(&k.action)
            })
            .collect()
    }

    /// Where ghost touches came lately (a quirk of the console's wheel screen: always
    /// about the same spot).
    fn remember_ghost(&mut self, x: u16, y: u16, now: Instant) {
        self.ghost_spots.retain(|(_, _, at)| now.duration_since(*at) < GHOST_SPOT_MEMORY);
        if self.ghost_spots.len() >= 16 {
            self.ghost_spots.remove(0);
        }
        self.ghost_spots.push((x, y, now));
    }

    /// A short still touch where ghosts came in the last minute.
    fn ghost_spot_near(&self, sx: u16, sy: u16, x: u16, y: u16, held: Duration, now: Instant) -> bool {
        let still = sx.abs_diff(x) <= 3 && sy.abs_diff(y) <= 3;
        still
            && held < GHOST_SPOT_HELD
            && self.ghost_spots.iter().any(|(gx, gy, at)| now.duration_since(*at) < GHOST_SPOT_MEMORY && gx.abs_diff(sx) <= 4 && gy.abs_diff(sy) <= 4)
    }

    /// Notes a control used on the console (see `last_used`).
    fn used(&mut self, c: Control) {
        let n = self.last_used.map_or(1, |(_, n)| n + 1);
        self.last_used = Some((c, n));
    }

    pub fn strip_canvas(&self, r: &Renderer, right: bool) -> Canvas {
        let base = if right { 3 } else { 0 };
        let k = &self.knob_page().knobs;
        let active = (0..3).find(|i| self.pressed.contains(&Control::Knob((base + i) as u8)));
        let cell = |i: usize| (k[base + i].label.as_str(), k[base + i].icon.as_str(), k[base + i].icon_tint, k[base + i].color);
        let hints: [String; 3] = std::array::from_fn(|i| {
            // a plug-in's value (the volume, say) comes before the hint
            let face = crate::plugins::face(&format!("n{}", base + i)).filter(|f| !f.text.is_empty() || f.problem.is_some());
            // a console Fn button held: what the knob does with Fn
            let kb = &k[base + i];
            if self.fn_held_by.is_some() && !self.peeking_with_fn() && [&kb.fn_left, &kb.fn_right, &kb.fn_press].iter().any(|a| **a != Action::None) {
                let part = |a: &Action| if *a == Action::None { "—".to_string() } else { a.describe() };
                return format!("Fn ← {}\nFn → {}", part(&kb.fn_left), part(&kb.fn_right));
            }
            // an info knob: its value (the clock, a meter of the Mac) in place of the hint
            if let Some(what) = knob_info(&k[base + i]) {
                return info_line(what);
            }
            match face {
                Some(f) if f.problem.is_some() => render::PROBLEM.to_string(),
                Some(f) => f.text,
                None => knob_text(&k[base + i], self.show_hints),
            }
        });
        r.strip([cell(0), cell(1), cell(2)], [hints[0].as_str(), hints[1].as_str(), hints[2].as_str()], active)
    }

    /// Follows Lightroom: opening the crop tool shows the crop pages and turns the
    /// wheel into the crop wheel; closing it returns to where you were.
    pub fn follow_lightroom(&mut self, state: &crate::lightroom::LrState) -> bool {
        if !crate::lightroom::is_classic(&self.prof().app) {
            return self.crop.take().is_some();
        }
        // Brush and gradient tools live in the Masking panel since Lightroom 11.
        let tool = if matches!(state.tool.as_str(), "localized" | "gradient" | "circularGradient") { "masking" } else { state.tool.as_str() };
        if let Some(prefix) = tool_pages(tool) {
            if let Some(c) = self.crop.as_mut().filter(|c| c.tool == tool) {
                let changed = c.angle != state.angle;
                c.angle = state.angle;
                return changed;
            }
            // Switching straight from one tool to another keeps the way back.
            let back = self.crop.as_ref().and_then(|c| c.back).unwrap_or((self.page, self.knob_page));
            let page = self.prof().pages.iter().position(|p| p.name.starts_with(prefix));
            if let Some(p) = page {
                self.set_page(p);
                self.knob_page = self.prof().default_knobs(p);
            }
            // The original's crop wheel starts on straighten, its brush wheel on feather.
            self.crop = Some(ToolMode { tool: tool.into(), half: 0, angle: state.angle, back: page.map(|_| back) });
            true
        } else if let Some(c) = self.crop.take() {
            if let Some((page, knobs)) = c.back {
                self.set_page(page);
                self.knob_page = knobs.min(self.prof().knob_pages().len().saturating_sub(1));
            }
            self.wheel_note = Default::default();
            true
        } else {
            false
        }
    }

    /// The Lightroom slider the big wheel changes now: the chosen one of a list or an
    /// area on a wheel page of a Lightroom Classic profile.
    pub fn wheel_slider(&self) -> Option<String> {
        if self.crop.is_some() || !crate::lightroom::is_classic(&self.prof().app) {
            return None;
        }
        let wp = self.cur_wheel_page()?;
        let item = wp.items.get(self.wheel_item?)?;
        match &item.right {
            Action::Lightroom { parameter, .. } if !crate::lightroom::is_command(parameter) => Some(parameter.clone()),
            _ => None,
        }
    }

    /// The dot on the wheel's ring: where the slider the wheel changes stands in Lightroom
    /// (its left end at the lower left, its right end at the lower right), else how far
    /// the wheel was turned.
    pub(super) fn ring_turn(&self) -> f32 {
        match self.shown_slider() {
            Some(s) => slider_turn(s.at),
            None => self.knob_rot[6] / 40.0,
        }
    }

    /// Lightroom's answer about the slider the wheel changes now, if it is about that one.
    fn shown_slider(&self) -> Option<&crate::lightroom::Slider> {
        let name = self.wheel_slider()?;
        self.lr_slider.as_ref().filter(|s| s.name == name)
    }

    /// The marks beside the ring for that slider: its two ends, and its 0 (or, without
    /// one in its range, its middle). Empty when the dot shows no slider.
    pub(super) fn ring_marks(&self) -> Vec<f32> {
        self.shown_slider().map(|s| vec![slider_turn(0.0), slider_turn(s.zero.unwrap_or(0.5)), slider_turn(1.0)]).unwrap_or_default()
    }

    pub fn wheel_canvas(&self, r: &Renderer) -> Canvas {
        let mut c = self.wheel_canvas_plain(r);
        r.ring_marks(&mut c, &self.ring_marks());
        c
    }

    fn wheel_canvas_plain(&self, r: &Renderer) -> Canvas {
        let page_color = self.cur_page().keys.iter().map(|k| k.color).find(|c| *c != [0, 0, 0]).unwrap_or([150, 90, 255]);
        // a wheel page with its own ring colour uses that
        let ring = match self.cur_wheel_page().map(|w| w.ring).filter(|c| *c != [0, 0, 0]) {
            Some(c) if self.crop.is_none() => render::Ring::Color(c),
            _ => render::Ring::from_setting(self.wheel_ring, page_color),
        };
        r.set_ring(ring);
        if let Some((c, titles)) = self.crop.as_ref().and_then(|c| wheel_titles(&c.tool).map(|t| (c, t))) {
            let angle = c.angle.filter(|_| c.tool == "crop").map(|a| format!("{a:+.2}°")).unwrap_or_default();
            return r.wheel_split(titles, [angle.as_str(), ""], c.half, self.knob_rot[6] / 40.0);
        }
        if let Some(wp) = self.cur_wheel_page() {
            // values of plug-in actions in its items
            let values: Vec<String> = (0..wp.items.len())
                .map(|z| {
                    crate::plugins::face(&format!("w{z}")).map(|f| if f.problem.is_some() { render::PROBLEM.to_string() } else { f.text }).unwrap_or_default()
                })
                .collect();
            let mut c = wheel_page_canvas(r, wp, self.wheel_item, self.ring_turn(), &values);
            self.wheel_dots(r, &mut c, wp.tap_next);
            return c;
        }
        let w = &self.prof().wheel;
        let (t, s, icon) = if self.wheel_note.0.is_empty() {
            // a plug-in's value (e.g. a volume) instead of the page's name
            let under = crate::plugins::face("wheel")
                .map(|f| if f.problem.is_some() { render::PROBLEM.to_string() } else { f.text })
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| self.cur_page().name.clone());
            (w.label.clone(), under, (w.icon.clone(), w.icon_tint))
        } else {
            (self.wheel_note.0.clone(), self.wheel_note.1.clone(), self.wheel_icon.clone())
        };
        let mut c = r.wheel(&t, &s, self.knob_rot[6] / 40.0, &icon.0, icon.1);
        if self.show_hints && self.wheel_note.0.is_empty() {
            // the big wheel can't be pressed: only what turning does
            let hint = knob_hint(&KnobBinding { press: Action::None, ..w.clone() }).replace('\n', "   ");
            r.lines_in_box(&mut c, &hint, 40.0, 162.0, 160.0, 24.0, 16.0, [175, 175, 185]);
        }
        self.wheel_dots(r, &mut c, false);
        c
    }

    /// Which of how many screens the wheel shows: of the row a swipe goes through (see
    /// `config::wheel_row`), or, on a page set to "tap: next page" outside such a row,
    /// of all the wheel pages that tapping goes round.
    fn wheel_dots(&self, r: &Renderer, c: &mut Canvas, tap_next: bool) {
        let row = crate::config::wheel_row(self.prof(), self.wheel_page);
        if let Some(i) = row.iter().position(|s| *s == self.wheel_page).filter(|_| row.len() > 1) {
            r.page_dots(c, i, row.len());
        } else if tap_next && let Some(i) = self.wheel_page {
            r.page_dots(c, i, self.prof().wheel_pages.len());
        }
    }

    fn knob_binding(&self, c: Control) -> KnobBinding {
        match c {
            Control::Wheel => self.prof().wheel.clone(),
            Control::Knob(i) => self.knob_page().knobs[i as usize].clone(),
            _ => KnobBinding::default(),
        }
    }
}

pub enum EngineIn {
    Dev(DeviceMsg),
    Attach(crate::device::Link),
    Redraw,
    Brightness(u8),
    /// The app in front changed (seen at that moment); None: macOS can't say now.
    FrontApp(Option<actions::FrontApp>, Instant),
    /// The apps using a microphone now (in a call).
    Calls(Vec<actions::FrontApp>),
    Run(Action),
    Lightroom(crate::lightroom::LrState),
    /// Lightroom couldn't do a command (its message).
    LightroomError(String),
    /// What CTnext's plug-in in Premiere Pro said.
    Premiere(crate::premiere_link::Note),
    /// A console step of a running macro; the sender hears whether it was done.
    /// It is only done while the macro is still on: not stopped since `stop`, the
    /// profile still `profile` (when tied to it), and before `deadline`.
    /// `done` answers whether it ran, and the profile right after it (in the same moment:
    /// a switch by someone else a moment later is not taken for the macro's own).
    Step {
        action: Action,
        done: Sender<Option<usize>>,
        stop: u64,
        profile: Option<usize>,
        deadline: Instant,
    },
    /// A plug-in has new values to show.
    PluginFaces,
    /// A plug-in gives its signal: a short buzz.
    PluginBuzz,
    /// The Mac is locked or asleep (true): the console's screens and lamps go dark.
    Asleep(bool),
}

/// What one batch of messages asks for.
#[derive(Default)]
struct Fx {
    /// What to do on the computer, in the order it was asked for: a key held with
    /// Shift and let go again must reach the Mac as Shift down, key, Shift up.
    ops: Vec<Op>,
    /// The profile the input being handled now belongs to (set before each).
    profile: usize,
    /// The plug-in settings of the page it was on (plug-in actions take these along,
    /// also when the page changes before they run).
    plugin_page: BTreeMap<String, BTreeMap<String, String>>,
    all: bool,
    wheel: bool,
    keys: BTreeSet<usize>,
    strips: [bool; 2],
    brightness: Option<u8>,
    /// Play the press confirmation once this batch.
    buzz: bool,
    /// A plug-in's signal: buzzes also when the buzz for touches is off (it has its own
    /// switch, per plug-in).
    signal: bool,
    /// Log how long redrawing takes (label, started).
    timed: Option<(String, Instant)>,
}

/// One thing to do on the computer.
#[derive(Debug, PartialEq)]
enum Op {
    /// An action, with the stop version when it was asked for: after a stop (or a
    /// lost connection) in between, it is not done. A macro also carries the app that
    /// was in front when it was asked for: its keys may only go there.
    /// The last number is the profile it was asked for in (its Lightroom check uses
    /// that one, also when the profile switched before it is done).
    Run(Action, u64, Option<actions::FrontApp>, usize),
    /// The Mac's Fn key going down (true) or up (false).
    MacFn(bool),
    /// A modifier key going down (true) or up (false).
    Hold(String, bool),
    /// Fn was tapped on its own: do what a short Globe/Fn press does on this Mac.
    FnTap,
}

impl Fx {
    /// From now on, input belongs to the profile and page on now.
    fn at(&mut self, live: &Live) {
        self.profile = live.profile;
        self.plugin_page = live.cur_page().plugins.clone();
    }
    /// Plug-in actions (also in macros) get the settings of the page they were asked on.
    fn fill_plugin_page(&self, a: &mut Action) {
        a.walk_mut(&mut |x| {
            // (the media action has no place for it: kept apart, see hush::set_page)
            if is_hush(x) {
                crate::hush::set_page(self.plugin_page.clone());
            }
            if let Action::Plugin { plugin, page, .. } = x
                && page.is_none()
            {
                *page = Some(self.plugin_page.get(plugin.as_str()).cloned().unwrap_or_default());
            }
        });
    }
    fn push_run(&mut self, mut a: Action) {
        self.fill_plugin_page(&mut a);
        self.ops.push(Op::Run(a, crate::macros::stop_version(), None, self.profile));
    }
    /// A macro, asked for while `front` was the app in front.
    fn push_macro(&mut self, steps: Vec<Action>, front: Option<actions::FrontApp>) {
        let mut a = Action::Sequence { steps };
        self.fill_plugin_page(&mut a);
        self.ops.push(Op::Run(a, crate::macros::stop_version(), front, self.profile));
    }
    fn push_mac_fn(&mut self, down: bool) {
        self.ops.push(Op::MacFn(down));
    }
    fn push_hold(&mut self, key: (String, bool)) {
        self.ops.push(Op::Hold(key.0, key.1));
    }
}

#[cfg(test)]
impl Fx {
    fn run(&self) -> Vec<Action> {
        self.ops.iter().filter_map(|o| if let Op::Run(a, _, _, _) = o { Some(a.clone()) } else { None }).collect()
    }
    fn mac_fn(&self) -> Vec<bool> {
        self.ops.iter().filter_map(|o| if let Op::MacFn(d) = o { Some(*d) } else { None }).collect()
    }
    fn hold(&self) -> Vec<(String, bool)> {
        self.ops.iter().filter_map(|o| if let Op::Hold(k, d) = o { Some((k.clone(), *d)) } else { None }).collect()
    }
    fn fn_tap(&self) -> bool {
        self.ops.contains(&Op::FnTap)
    }
}

/// Columns of a key's graph: one per pixel of its width.
const GRAPH_COLUMNS: usize = 74;
/// Graphs kept up to date while not shown, at most (a plug-in asks for each).
const MAX_GRAPHS_ELSEWHERE: usize = 64;
/// How often the Mac's meters with a graph are measured while not shown.
pub(super) const METERS_EVERY: Duration = Duration::from_secs(10);

/// Whether an action's key can show a graph: a plug-in's value, or a meter of the Mac
/// with one number (not the processor and graphics chip together).
pub fn graph_capable(a: &Action) -> bool {
    match a {
        Action::Plugin { .. } => true,
        Action::Info { what } => matches!(what.as_str(), "cpu" | "gpu" | "memory" | "battery"),
        _ => false,
    }
}

/// Two fingers on the wheel screen: since when, where each is, and whether one lifted
/// (then the first is the one still down).
#[derive(Clone, Copy, Debug)]
pub struct TwoFingers {
    pub at: Instant,
    pub fingers: [(u16, u16); 2],
    /// Where each finger was when the second came (see `tap`).
    pub landed: [(u16, u16); 2],
    pub lifted: bool,
    /// Lifting both can be a tap with two fingers: not when the first finger had
    /// already slid or swiped (a contact near the end of a swipe is no tap).
    pub tap: bool,
}

/// What the console shows now (a fingerprint of each picture, the lamps, the brightness).
#[derive(Default)]
struct Shown {
    keys: [u64; 12],
    strips: [u64; 2],
    wheel: u64,
    /// 8 round buttons, then 12 square ones.
    leds: [Option<[u8; 3]>; 20],
    brightness: Option<u8>,
}

fn fingerprint(c: &Canvas) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    c.rgba.hash(&mut h);
    // 0 means "nothing shown yet"
    h.finish().max(1)
}

fn apply(live: &mut Live, a: Action, fx: &mut Fx) {
    // where we are, for "Terug" (only when this action really moves)
    let here = (live.profile, live.page);
    let moves = matches!(a, Action::NextPage | Action::PrevPage | Action::GotoPage { .. } | Action::MainProfile | Action::GotoProfile { .. });
    // "Pause and resume": its button's lamp shows whether something is paused
    if is_hush(&a) {
        fx.all = true;
    }
    apply_here(live, a, fx);
    if moves && (live.profile, live.page) != here {
        live.back.push(here);
        if live.back.len() > MAX_BACK {
            live.back.remove(0);
        }
    }
}

/// "Pause and resume" (media).
fn is_hush(a: &Action) -> bool {
    matches!(a, Action::Media { command } if command == "hush")
}

/// The lamp of a "Pause and resume" button: lit while something is paused, dim otherwise.
fn hush_lamp(color: [u8; 3]) -> [u8; 3] {
    if crate::hush::active() { color } else { render::darken(color, 0.25) }
}

/// How many steps "Terug" remembers.
const MAX_BACK: usize = 20;

fn apply_here(live: &mut Live, a: Action, fx: &mut Fx) {
    match a {
        Action::None => {}
        Action::GotoProfile { name } => match live.profiles.iter().position(|p| p.name == name) {
            Some(i) => {
                live.why = t!("chosen on the console").into();
                fx.all |= live.set_profile(i);
            }
            None => live.logs.push(t!("Profile \"{name}\" does not exist (any more)", name = name)),
        },
        Action::Back => {
            live.why = t!("back, on the console").into();
            // pages of a profile that is gone or shorter now are skipped
            while let Some((profile, page)) = live.back.pop() {
                if profile < live.profiles.len() && page < live.profiles[profile].pages.len() {
                    fx.all |= live.set_profile(profile);
                    fx.all |= live.set_page(page);
                    break;
                }
            }
        }
        Action::NextPage => {
            let next = crate::config::page_step(&live.prof().pages, live.page, 1, true);
            fx.all |= live.set_page(next);
        }
        Action::PrevPage => {
            let previous = crate::config::page_step(&live.prof().pages, live.page, -1, true);
            fx.all |= live.set_page(previous);
        }
        Action::GotoPage { page } => fx.all |= live.set_page(page),
        // (only as long as a round or square button is held: see `input::pressed`)
        Action::HoldPage { .. } => {}
        Action::GotoKnobPage { page } => {
            live.knob_page = page.min(live.prof().knob_pages().len().saturating_sub(1));
            fx.all = true;
        }
        Action::MainProfile => {
            live.why = t!("main profile, chosen on the console").into();
            fx.all |= live.set_profile(0);
        }
        Action::GotoWheelPage { page } => {
            live.show_wheel_page(Some(page));
            fx.wheel = true;
        }
        Action::WheelHome => {
            let home = live.prof().default_wheel(live.page);
            live.show_wheel_page(home);
            fx.wheel = true;
        }
        Action::Brightness { step } => {
            live.brightness = (live.brightness as i32 + step).clamp(0, 10) as u8;
            live.wheel_note = (t!("Brightness").into(), format!("{} / 10", live.brightness));
            live.wheel_icon = Default::default();
            live.settings_changed = true;
            fx.brightness = Some(live.brightness);
            fx.wheel = true;
        }
        // one runner does all steps in order, also the console's (see macros.rs)
        // the app in front now (as the worker knows it, in order with the input) is the
        // one the macro's keys are for
        Action::Sequence { steps } => {
            if steps.iter().any(|s| *s != Action::None) {
                fx.push_macro(steps, live.front.clone());
            }
        }
        // a wait on its own also goes to a runner: the worker itself never waits
        Action::Wait { .. } => fx.push_macro(vec![a], live.front.clone()),
        other => fx.push_run(other),
    }
}
