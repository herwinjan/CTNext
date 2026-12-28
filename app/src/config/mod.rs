//! Profiles, pages and what every control does. Saved as JSON.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

mod exchange;
pub use exchange::*;
mod profile;
pub use profile::*;
mod store;
pub use store::*;
#[cfg(test)]
mod tests;

/// The last part of a path ("Windows 11.vmwarevm"), for a short description.
fn file_name(path: &str) -> String {
    std::path::Path::new(path.trim_end_matches('/')).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string())
}

/// An info key that is a meter of the Mac (not the clock, date or moon).
pub fn is_meter(what: &str) -> bool {
    matches!(what, "cpu" | "cpu_gpu" | "gpu" | "memory" | "battery")
}

/// The kinds of action that only work on a touch key: they show something on its screen
/// (the clock and meters, the clipboard, the stopwatch). Elsewhere they are greyed out.
pub const TOUCH_KEY_ONLY: [usize; 3] = [26, 36, 39];

/// The kinds of action that only work on a round or square button: they last as long as
/// it is held (a page shown meanwhile). Elsewhere they are greyed out.
pub const BUTTON_ONLY: [usize; 1] = [42];

impl Action {
    /// (for an action left out of the settings file while there is none)
    pub fn is_nothing(&self) -> bool {
        *self == Action::None
    }
}

/// (for a flag that is left out of the settings file while off)
fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "type")]
pub enum Action {
    #[default]
    None,
    Lightroom {
        parameter: String,
        direction: i32,
    },
    /// e.g. "cmd+shift+z", "ctrl+left", "f5", "return"
    Shortcut {
        keys: String,
    },
    /// Types a piece of text.
    Text {
        text: String,
    },
    OpenApp {
        name: String,
        /// Only bring it to the front when it runs: no new window, as clicking it in the
        /// Dock would open when it has none (Finder). Not running: opened as usual.
        #[serde(default, skip_serializing_if = "is_false")]
        front_only: bool,
    },
    OpenUrl {
        url: String,
    },
    Shell {
        command: String,
    },
    Volume {
        step: i32,
    },
    Mute,
    Scroll {
        dx: i32,
        dy: i32,
    },
    NextPage,
    PrevPage,
    GotoPage {
        page: usize,
    },
    GotoKnobPage {
        page: usize,
    },
    Unavailable {
        command: String,
    },
    Brightness {
        step: i32,
    },
    /// A command of a Raycast extension, run through its deeplink.
    Raycast {
        link: String,
        title: String,
        #[serde(default)]
        args: BTreeMap<String, String>,
    },
    /// A Raycast script command, run directly (fast and silent).
    RaycastScript {
        path: String,
        title: String,
    },
    /// Media control for whatever is playing: playpause, pause (everything), play, next, previous.
    Media {
        command: String,
    },
    /// Several actions, one after the other.
    Sequence {
        steps: Vec<Action>,
    },
    /// A pause between the steps of a sequence.
    Wait {
        ms: u32,
    },
    /// A macOS function opened directly (Mission Control...), so macOS can't take
    /// the keys away.
    System {
        function: String,
    },
    /// The Mac's own Fn (Globe) key: held down for as long as the button is held. With a
    /// page: that page of the profile is shown meanwhile (the "Fn page"), and the one
    /// before comes back when it is let go.
    MacFn {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<usize>,
        /// Who sees Fn held: the Mac, the console (the Fn page and Fn actions), or both.
        #[serde(default, skip_serializing_if = "FnTo::is_both")]
        to: FnTo,
    },
    /// Shows a page of the profile for as long as the button is held; let go, the page
    /// before comes back (round and square buttons only).
    HoldPage {
        page: usize,
    },
    /// Show one of the profile's wheel pages on the big wheel.
    GotoWheelPage {
        page: usize,
    },
    /// The big wheel back to the one of the page shown (its own wheel page, or the
    /// profile's plain wheel).
    WheelHome,
    /// In "Several actions": the app that was in front at the press comes back to the
    /// front (after a step that brought another one forward).
    BackToApp,
    /// Hold a modifier key (alt, cmd, shift, ctrl) down for as long as the button is held.
    HoldKey {
        key: String,
    },
    /// Move the mouse pointer, or drag with the button held (`drag`).
    Mouse {
        dx: i32,
        dy: i32,
        drag: bool,
    },
    /// A key that shows the time, date, moon or a clock ("time", "date", "moon", "clock").
    Info {
        what: String,
    },
    /// Keyboard mode: while held, 1-8 are the keys printed on them; with Fn it stays on
    /// (a tap turns it off again), as on the original console.
    KeyboardMode,
    /// Back to the main profile (the first one).
    MainProfile,
    /// The Mac's volume to a fixed level (0-100), e.g. pressing the volume knob.
    SetVolume {
        level: u8,
    },
    /// Another profile on the console (by name, so it survives reordering).
    GotoProfile {
        name: String,
    },
    /// Back to the profile and page before the last change made on the console.
    Back,
    /// One control of Final Cut Pro's colour wheels (see `finalcut::CONTROLS`), `step`
    /// steps up or down; 0 puts it back at rest.
    FinalCut {
        control: String,
        #[serde(default)]
        step: i32,
    },
    /// One of the colour controls of DaVinci Resolve's Color page (see
    /// `resolve::CONTROLS`), `step` steps up or down; 0 puts it back.
    Resolve {
        control: String,
        #[serde(default)]
        step: i32,
    },
    /// One of Premiere Pro's effect settings of the selected clips (see
    /// `premiere_link::CONTROLS`), through CTnext's plug-in in Premiere: `step` notches
    /// up or down; 0 puts it back.
    Premiere {
        control: String,
        #[serde(default)]
        step: i32,
    },
    /// A mouse click where the pointer is: `button` "left", "right" or "double" (a
    /// double click with the left button), with `with` held ("", "alt", "cmd", "shift",
    /// "ctrl").
    Click {
        button: String,
        #[serde(default)]
        with: String,
    },
    /// Opens a file or folder as a double-click in Finder would (a document in its app,
    /// a virtual machine in VMware Fusion, a folder in Finder). "~/" is the home folder.
    OpenFile {
        path: String,
    },
    /// Plays sound through output `device` (its name, as Sound settings shows it) from
    /// now on; empty: the next output (round).
    AudioOutput {
        device: String,
    },
    /// Plays a sound file ("~/" is the home folder); pressed again while it plays, it
    /// stops.
    PlaySound {
        path: String,
    },
    /// A stopwatch on a touch key: a tap starts or pauses it, holding the key a moment
    /// sets it back to zero. Its time is not saved (a restart starts at zero).
    Timer,
    /// A key that shows the start of what is on the Mac's clipboard, and pastes it (⌘V)
    /// when pressed. What an app marks as secret (a password) is not shown.
    Clipboard,
    /// Applies an effect ("effect") or a transition ("transition") of Final Cut Pro to
    /// what is selected there, by its name in Final Cut's browser.
    FinalCutApply {
        what: String,
        name: String,
    },
    /// An action of a plug-in (see the plugins module).
    Plugin {
        plugin: String,
        action: String,
        #[serde(default)]
        params: BTreeMap<String, String>,
        /// The settings of the page it was pressed on (filled in at the press, so a page
        /// change before it runs does not change them; None: not filled in yet).
        #[serde(skip)]
        page: Option<BTreeMap<String, String>>,
    },
}

/// The macOS functions, with their names in the editor.
pub const SYSTEM: [(&str, &str); 10] = [
    ("mission_control", "Mission Control"),
    ("app_windows", "Windows of this app (App Exposé)"),
    ("desktop", "Show desktop"),
    ("apps", "Apps (Launchpad)"),
    ("screenshot", "Screenshot"),
    ("spotlight", "Spotlight"),
    ("display_sleep", "Display off"),
    // the Mac's brightness keys: the built-in screen (as the original did, not an external one)
    ("brightness_up", "Mac screen brighter"),
    ("brightness_down", "Mac screen darker"),
    ("ctnext_window", "Show the CTnext window"),
];

/// The mouse clicks, with their names in the editor.
pub const CLICKS: [(&str, &str); 3] = [("left", "Click"), ("right", "Right-click"), ("double", "Double-click")];

/// The media commands, with their names in the editor.
pub const MEDIA: [(&str, &str); 6] = [
    ("playpause", "Play/pause"),
    ("pause", "Pause everything"),
    ("hush", "Pause and resume"),
    ("play", "Play"),
    ("next", "Next track"),
    ("previous", "Previous track"),
];

/// What an info key can show.
pub const INFO: &[(&str, &str)] = &[
    ("time", "time"),
    ("seconds", "time with seconds"),
    ("date", "date"),
    ("week", "week number"),
    ("moon", "moon phase"),
    ("clock", "clock"),
    ("cpu", "the Mac's processor load"),
    // (the processor with the graphics chip under it: "Also the graphics load" on "cpu")
    ("cpu_gpu", "the Mac's processor and graphics load"),
    ("gpu", "the Mac's graphics load"),
    ("memory", "the Mac's memory in use"),
    ("battery", "the Mac's battery"),
];

/// Where item `i` of a list ends up when the item at `from` moves to `to`.
pub fn moved_index(i: usize, from: usize, to: usize) -> usize {
    if i == from {
        to
    } else if from < to && i > from && i <= to {
        i - 1
    } else if from > to && i >= to && i < from {
        i + 1
    } else {
        i
    }
}

/// Limits on settings that come from a file or the clipboard.
pub const MAX_STEPS: usize = 200;
/// How deep macros can sit inside macros in a settings file (an agent may go 2 deep).
pub const MAX_MACRO_DEPTH: usize = 8;
pub const MAX_WAIT_MS: u32 = 60_000;

/// The Mac's signs for the modifier keys, in the order macOS writes them.
const MODIFIER_SIGNS: &[(&[&str], char)] = &[(&["ctrl", "control"], '⌃'), (&["alt", "option", "opt"], '⌥'), (&["shift"], '⇧'), (&["cmd", "command"], '⌘')];
const KEY_SIGNS: &[(&str, &str)] = &[
    ("return", "↩"),
    ("tab", "⇥"),
    ("space", "␣"),
    ("delete", "⌫"),
    ("forwarddelete", "⌦"),
    ("escape", "⎋"),
    ("left", "←"),
    ("right", "→"),
    ("up", "↑"),
    ("down", "↓"),
    ("home", "↖"),
    ("end", "↘"),
    ("pageup", "⇞"),
    ("pagedown", "⇟"),
];

/// A shortcut as the Mac writes it: "cmd+shift+z" → "⇧⌘Z". With a modifier we have no
/// sign for, the text stays as it is.
pub fn shortcut_signs(keys: &str) -> String {
    let (modifiers, key) = crate::actions::parse_shortcut(keys);
    let sign = |m: &String| MODIFIER_SIGNS.iter().find(|(names, _)| names.contains(&m.as_str())).map(|(_, s)| *s);
    if key.is_empty() || modifiers.iter().any(|m| sign(m).is_none()) {
        return keys.to_string();
    }
    let mut out: String = MODIFIER_SIGNS.iter().filter(|(names, _)| modifiers.iter().any(|m| names.contains(&m.as_str()))).map(|(_, s)| *s).collect();
    match KEY_SIGNS.iter().find(|(name, _)| *name == key) {
        Some((_, s)) => out.push_str(s),
        None => out.push_str(&key.to_uppercase()),
    }
    out
}

/// What was typed in a shortcut field, as we keep it: "⇧⌘Z" → "cmd+shift+z". Text in
/// words ("cmd+z") stays as typed, in lower case.
pub fn shortcut_from_signs(text: &str) -> String {
    let text = text.trim();
    let mut parts: Vec<String> = Vec::new();
    let mut rest = String::new();
    for c in text.chars() {
        match MODIFIER_SIGNS.iter().find(|(_, s)| *s == c) {
            Some((names, _)) => parts.push(names[0].to_string()),
            None => rest.push(c),
        }
    }
    let rest = rest.trim().trim_matches('+');
    let key = KEY_SIGNS.iter().find(|(_, s)| *s == rest).map(|(name, _)| name.to_string());
    if parts.is_empty() && key.is_none() {
        // in words, or one key ("F5"): key names are lower case everywhere
        return text.to_lowercase();
    }
    // the order we write them in everywhere: cmd first
    parts.sort_by_key(|p| ["cmd", "ctrl", "alt", "shift"].iter().position(|m| m == p));
    parts.dedup();
    parts.extend(key.or_else(|| (!rest.is_empty()).then(|| rest.to_lowercase())));
    parts.join("+")
}

/// A wait as people write it, in seconds: "0.3", "1", "1.25" (with a comma in Dutch).
pub fn seconds_text(ms: u32) -> String {
    format!("{}", ms as f64 / 1000.0).replace('.', t!("."))
}

/// The wait in a typed number of seconds ("0,5" or "0.5"); `None` when it is no number.
pub fn wait_ms(text: &str) -> Option<u32> {
    let s: f64 = text.trim().replace(',', ".").parse().ok()?;
    // not a number, or below zero: refused; too long: the longest wait
    (s.is_finite() && s >= 0.0).then(|| (s * 1000.0).round().min(MAX_WAIT_MS as f64) as u32)
}
/// Pages (and knob pages, wheel pages) one profile may have, parts of a wheel page.
pub const MAX_PAGES: usize = 100;
pub(crate) const MAX_WHEEL_ITEMS: usize = 64;
const MAX_TEXT: usize = 10_000;

impl Action {
    /// This action and, for "Meerdere acties", every step in it (steps first).
    pub fn walk_mut(&mut self, f: &mut dyn FnMut(&mut Action)) {
        if let Action::Sequence { steps } = self {
            for s in steps {
                s.walk_mut(f);
            }
        }
        f(self);
    }

    /// Macros inside macros deeper than `MAX_MACRO_DEPTH` do nothing: a settings file
    /// can't make running, showing or checking a macro go on without end.
    pub fn cap_depth(&mut self, depth: usize) {
        if let Action::Sequence { steps } = self {
            if depth >= MAX_MACRO_DEPTH {
                *self = Action::None;
                return;
            }
            steps.iter_mut().for_each(|s| s.cap_depth(depth + 1));
        }
    }

    /// Starts a program, app, script or link: such actions from someone else's
    /// settings only come in after the person saw them and said yes.
    pub fn starts_programs(&self) -> bool {
        matches!(
            self,
            Action::Shell { .. }
                | Action::RaycastScript { .. }
                | Action::OpenUrl { .. }
                | Action::Raycast { .. }
                | Action::OpenApp { .. }
                | Action::OpenFile { .. }
        )
    }

    /// A key press that types a character: one key (a letter, a digit, a sign), with
    /// nothing held but Shift.
    fn types_a_character(&self) -> bool {
        let Action::Shortcut { keys } = self else { return false };
        let (mods, key) = crate::actions::parse_shortcut(keys);
        key.chars().count() == 1 && mods.iter().all(|m| m == "shift")
    }

    /// To be judged before it comes in: it starts something, or acts through a plug-in
    /// (a script or any service on a Home Assistant server, say), or it is a macro with
    /// such a step (judged as a whole: an app opened, then text typed into it). Typing
    /// can start things too: a macro that types text (⌘Space, "Terminal", Return, then a
    /// command), or text with a Return in it (typed into a terminal, it runs).
    pub fn needs_review(&self) -> bool {
        match self {
            // (typing one key at a time is typing too, and a click lands where the pointer
            // is: a macro of ⌘Space, t, e, r, m… and Return opens a program and gives it a
            // command just as "type text" does)
            Action::Sequence { steps } => {
                steps.iter().any(|s| s.needs_review() || matches!(s, Action::Text { .. } | Action::Click { .. }) || s.types_a_character())
            }
            Action::Plugin { plugin, .. } => !plugin.is_empty(),
            Action::Text { text } => text.contains(['\n', '\r']),
            a => a.starts_programs(),
        }
    }

    /// What it really does: the command, script path, link and arguments, not the
    /// title its maker gave it.
    pub fn full_detail(&self) -> String {
        match self {
            Action::Shell { command } => t!("Command: {command}", command = command),
            Action::RaycastScript { path, title } => t!("Script: {path}   (named \"{title}\")", path = path, title = title),
            Action::Raycast { link, args, title } => {
                let filled: Vec<String> = args.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k}={v}")).collect();
                t!(
                    "Raycast link: {link}{p0}   (named \"{title}\")",
                    link = link,
                    p0 = if filled.is_empty() { String::new() } else { t!(" with {p0}", p0 = filled.join(", ")) },
                    title = title
                )
            }
            Action::OpenUrl { url } => t!("Link: {url}", url = url),
            Action::OpenFile { path } => t!("Open file: {p0}", p0 = path),
            Action::OpenApp { name, .. } => t!("Open app: {name}", name = name),
            Action::Text { text } => t!("Type: {text}", text = format!("{text:?}")),
            // the plug-in, the action and every value it gets (a service's JSON too)
            Action::Plugin { plugin, action, params, .. } if !plugin.is_empty() => {
                let all: Vec<String> = params.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k}={v}")).collect();
                let all = if all.is_empty() { String::new() } else { format!("   [{}]", all.join(", ")) };
                t!("Plug-in {plugin}, action {action}: {p0}{p1}", plugin = plugin, action = action, p0 = self.describe(), p1 = all)
            }
            Action::Sequence { steps } => {
                let parts: Vec<String> = steps.iter().filter(|s| **s != Action::None).map(Action::full_detail).collect();
                t!("Macro: {p0}", p0 = parts.join("  →  "))
            }
            other => other.describe(),
        }
    }

    /// Keeps numbers and sizes within what the console and the Mac can take.
    fn keep_in_bounds(&mut self) {
        match self {
            Action::Wait { ms } => *ms = (*ms).min(MAX_WAIT_MS),
            Action::SetVolume { level } => *level = (*level).min(100),
            Action::Volume { step } | Action::Brightness { step } => *step = (*step).clamp(-100, 100),
            Action::FinalCutApply { what, name } => {
                if what.len() > 20 {
                    what.clear();
                }
                if name.chars().count() > crate::finalcut::MAX_NAME {
                    *name = name.chars().take(crate::finalcut::MAX_NAME).collect();
                }
            }
            Action::FinalCut { control, step } | Action::Resolve { control, step } | Action::Premiere { control, step } => {
                *step = (*step).clamp(-crate::finalcut::MAX_STEP, crate::finalcut::MAX_STEP);
                if control.len() > 40 {
                    control.clear();
                }
            }
            Action::Scroll { dx, dy } | Action::Mouse { dx, dy, .. } => {
                *dx = (*dx).clamp(-500, 500);
                *dy = (*dy).clamp(-500, 500);
            }
            Action::Sequence { steps } => steps.truncate(MAX_STEPS),
            // (from a file: only what the lists offer; anything else a plain click)
            Action::Click { button, with } => {
                if !CLICKS.iter().any(|(v, _)| v == button) {
                    *button = "left".into();
                }
                if !crate::actions::HOLD_KEYS.iter().any(|(v, _)| v == with) {
                    with.clear();
                }
            }
            Action::Text { text } if text.chars().count() > MAX_TEXT => *text = text.chars().take(MAX_TEXT).collect(),
            Action::Plugin { plugin, action, params, .. } => {
                // ids are plain ASCII (see the plugins module): anything else can't be one
                for id in [plugin, action] {
                    if id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
                        id.clear();
                    }
                }
                params.retain(|k, _| k.len() <= 40 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
                while params.len() > 20 {
                    params.pop_last();
                }
                for v in params.values_mut() {
                    if v.chars().count() > 1000 {
                        *v = v.chars().take(1000).collect();
                    }
                }
            }
            _ => {}
        }
    }
    pub const KINDS: [&'static str; 46] = [
        "Nothing",
        "Shortcut",
        "Type text",
        "Open app",
        "Open website",
        "Run command",
        "Volume",
        "Sound on/off",
        "Scroll",
        "Next page",
        "Previous page",
        "Go to page",
        "Console brightness",
        "Raycast command",
        "Raycast script",
        "Lightroom Classic",
        "Original command (not available yet)",
        "Go to knob page",
        "Media control",
        "Several actions",
        "Wait",
        "macOS function",
        "Fn (hold)",
        "Go to wheel page",
        "Hold key (Alt, Cmd…)",
        "Move / drag the mouse",
        "Info on the key (clock, date, meters…)",
        "Keyboard mode",
        "Go to main profile",
        "Volume to a fixed level",
        "Go to profile",
        "Back",
        "Plug-in",
        "Final Cut Pro control",
        "Final Cut Pro effect or transition",
        "DaVinci Resolve control",
        "Clipboard: show and paste",
        "Mouse click",
        "Open file or folder",
        "Stopwatch",
        "Sound output",
        "Play a sound",
        "Show a page while held",
        "Back to the page's wheel",
        "Premiere Pro",
        "Back to the app that was in front",
    ];

    pub fn kind_index(&self) -> usize {
        match self {
            Action::Unavailable { .. } => 16,
            Action::GotoKnobPage { .. } => 17,
            Action::Lightroom { .. } => 15,
            Action::None => 0,
            Action::Shortcut { .. } => 1,
            Action::Text { .. } => 2,
            Action::OpenApp { .. } => 3,
            Action::OpenUrl { .. } => 4,
            Action::Shell { .. } => 5,
            Action::Volume { .. } => 6,
            Action::Mute => 7,
            Action::Scroll { .. } => 8,
            Action::NextPage => 9,
            Action::PrevPage => 10,
            Action::GotoPage { .. } => 11,
            Action::Brightness { .. } => 12,
            Action::Raycast { .. } => 13,
            Action::RaycastScript { .. } => 14,
            Action::Media { .. } => 18,
            Action::Sequence { .. } => 19,
            Action::Wait { .. } => 20,
            Action::System { .. } => 21,
            Action::MacFn { .. } => 22,
            Action::GotoWheelPage { .. } => 23,
            Action::HoldKey { .. } => 24,
            Action::Mouse { .. } => 25,
            Action::Info { .. } => 26,
            Action::KeyboardMode => 27,
            Action::MainProfile => 28,
            Action::SetVolume { .. } => 29,
            Action::GotoProfile { .. } => 30,
            Action::Back => 31,
            Action::Plugin { .. } => 32,
            Action::FinalCut { .. } => 33,
            Action::FinalCutApply { .. } => 34,
            Action::Resolve { .. } => 35,
            Action::Clipboard => 36,
            Action::Click { .. } => 37,
            Action::OpenFile { .. } => 38,
            Action::Timer => 39,
            Action::AudioOutput { .. } => 40,
            Action::PlaySound { .. } => 41,
            Action::HoldPage { .. } => 42,
            Action::WheelHome => 43,
            Action::Premiere { .. } => 44,
            Action::BackToApp => 45,
        }
    }

    pub fn from_kind(i: usize) -> Action {
        match i {
            16 => Action::Unavailable { command: String::new() },
            17 => Action::GotoKnobPage { page: 0 },
            15 => Action::Lightroom { parameter: "Exposure2012".into(), direction: 1 },
            1 => Action::Shortcut { keys: "cmd+c".into() },
            2 => Action::Text { text: String::new() },
            3 => Action::OpenApp { name: "Safari".into(), front_only: false },
            4 => Action::OpenUrl { url: "https://".into() },
            5 => Action::Shell { command: String::new() },
            6 => Action::Volume { step: 5 },
            7 => Action::Mute,
            8 => Action::Scroll { dx: 0, dy: 3 },
            9 => Action::NextPage,
            10 => Action::PrevPage,
            11 => Action::GotoPage { page: 0 },
            12 => Action::Brightness { step: 1 },
            13 => Action::Raycast { link: String::new(), title: String::new(), args: BTreeMap::new() },
            14 => Action::RaycastScript { path: String::new(), title: String::new() },
            18 => Action::Media { command: "pause".into() },
            19 => Action::Sequence { steps: vec![Action::None] },
            20 => Action::Wait { ms: 300 },
            21 => Action::System { function: "mission_control".into() },
            22 => Action::MacFn { page: None, to: FnTo::Both },
            23 => Action::GotoWheelPage { page: 0 },
            24 => Action::HoldKey { key: "alt".into() },
            25 => Action::Mouse { dx: 2, dy: 0, drag: false },
            26 => Action::Info { what: "time".into() },
            27 => Action::KeyboardMode,
            28 => Action::MainProfile,
            29 => Action::SetVolume { level: 30 },
            30 => Action::GotoProfile { name: String::new() },
            31 => Action::Back,
            32 => Action::Plugin { plugin: String::new(), action: String::new(), params: BTreeMap::new(), page: None },
            33 => Action::FinalCut { control: "temperature".into(), step: 1 },
            34 => Action::FinalCutApply { what: "effect".into(), name: String::new() },
            35 => Action::Resolve { control: "contrast".into(), step: 1 },
            36 => Action::Clipboard,
            37 => Action::Click { button: "left".into(), with: String::new() },
            38 => Action::OpenFile { path: String::new() },
            39 => Action::Timer,
            40 => Action::AudioOutput { device: String::new() },
            41 => Action::PlaySound { path: String::new() },
            42 => Action::HoldPage { page: 0 },
            43 => Action::WheelHome,
            44 => Action::Premiere { control: "motionScale".into(), step: 1 },
            45 => Action::BackToApp,
            _ => Action::None,
        }
    }

    /// A key that keeps its picture up to date by itself (time, date, clipboard): never
    /// part of a block, drawn anew on the clock's tick.
    pub fn shows_live(&self) -> bool {
        matches!(self, Action::Info { .. } | Action::Clipboard | Action::Timer)
    }

    pub fn describe(&self) -> String {
        match self {
            Action::Lightroom { parameter, direction } => {
                if let Some(label) = crate::lightroom::argument_label(parameter) {
                    return t!("LrC: {label}", label = label);
                }
                let label = crate::lightroom::PARAMETERS
                    .iter()
                    .chain(crate::lightroom::COMMANDS.iter())
                    .find(|(id, _)| id == parameter)
                    .map(|(_, label)| crate::i18n::tr(label))
                    .unwrap_or(parameter);
                if crate::lightroom::is_command(parameter) {
                    return t!("LrC: {label}", label = label);
                }
                t!(
                    "LrC: {label} {p0}",
                    label = label,
                    p0 = match direction {
                        -1 => "−",
                        0 => t!("reset"),
                        _ => "+",
                    }
                )
            }
            Action::Unavailable { command } => t!("Not available yet: {command}", command = command),
            Action::GotoKnobPage { page } => t!("Knob page {p0}", p0 = page + 1),
            Action::None => "—".into(),
            Action::Shortcut { keys } => t!("Key {keys}", keys = keys),
            Action::Text { text } => t!("Type \"{text}\"", text = text),
            Action::OpenApp { name, .. } => t!("Open {p0}", p0 = crate::catalog::app_display(name)),
            Action::OpenUrl { url } => t!("Open {url}", url = url),
            Action::OpenFile { path } => t!("Open {p0}", p0 = file_name(path)),
            Action::Shell { command } => format!("$ {command}"),
            Action::Volume { step } => t!("Volume {step}", step = format!("{step:+}")),
            Action::Mute => "Sound on/off".into(),
            Action::Scroll { dx, dy } => t!("Scroll {dx},{dy}", dx = format!("{dx:+}"), dy = format!("{dy:+}")),
            Action::NextPage => "Next page".into(),
            Action::PrevPage => "Previous page".into(),
            Action::GotoPage { page } => t!("Page {p0}", p0 = page + 1),
            Action::Brightness { step } => t!("Brightness {step}", step = format!("{step:+}")),
            Action::Raycast { title, .. } => t!("Raycast: {title}", title = title),
            Action::RaycastScript { title, .. } => t!("Raycast: {title}", title = title),
            Action::FinalCutApply { name, .. } if name.trim().is_empty() => t!("Final Cut: effect (not chosen yet)").into(),
            Action::FinalCutApply { what, name } => {
                if what == "transition" {
                    t!("Final Cut transition: {name}", name = name)
                } else {
                    t!("Final Cut effect: {name}", name = name)
                }
            }
            Action::FinalCut { control, step } => {
                let name = crate::finalcut::CONTROLS
                    .iter()
                    .find(|(c, _)| c == control)
                    .map(|(_, n)| crate::i18n::tr(n).to_string())
                    .unwrap_or_else(|| control.clone());
                if crate::finalcut::is_command(control) {
                    t!("Final Cut: {name}", name = name)
                } else if *step == 0 {
                    t!("Final Cut: {name} back", name = name)
                } else {
                    t!("Final Cut: {name} {step}", name = name, step = format!("{step:+}"))
                }
            }
            Action::Resolve { control, step } => {
                let name =
                    crate::resolve::CONTROLS.iter().find(|(c, _)| c == control).map(|(_, n)| crate::i18n::tr(n).to_string()).unwrap_or_else(|| control.clone());
                if *step == 0 { t!("Resolve: {name} back", name = name) } else { t!("Resolve: {name} {step}", name = name, step = format!("{step:+}")) }
            }
            Action::Premiere { control, step } => {
                let name = crate::premiere_link::label(control);
                if *step == 0 { t!("Premiere: {name} back", name = name) } else { t!("Premiere: {name} {step}", name = name, step = format!("{step:+}")) }
            }
            Action::Media { command } => {
                MEDIA.iter().find(|(c, _)| c == command).map(|(_, n)| crate::i18n::tr(n).to_string()).unwrap_or_else(|| command.clone())
            }
            Action::Sequence { steps } => {
                let parts: Vec<String> = steps.iter().filter(|s| **s != Action::None).map(|s| s.describe()).collect();
                if parts.is_empty() { t!("Several actions (empty)").into() } else { parts.join(" → ") }
            }
            Action::Wait { ms } => t!("Wait {s} s", s = seconds_text(*ms)),
            Action::MacFn { to: FnTo::Mac, .. } => t!("The Mac's Fn key only").into(),
            Action::MacFn { page: None, to: FnTo::Both } => t!("The Mac's Fn key").into(),
            Action::MacFn { page: Some(page), to: FnTo::Both } => t!("The Mac's Fn key, page {p0} meanwhile", p0 = page + 1),
            Action::MacFn { page: None, to: FnTo::Console } => t!("The console's Fn only").into(),
            Action::MacFn { page: Some(page), to: FnTo::Console } => t!("The console's Fn only, page {p0} meanwhile", p0 = page + 1),
            Action::HoldPage { page } => t!("Page {p0} while held", p0 = page + 1),
            Action::GotoWheelPage { page } => t!("Wheel page {p0}", p0 = page + 1),
            Action::WheelHome => t!("Back to the page's wheel").into(),
            Action::BackToApp => t!("Back to the app that was in front").into(),
            Action::KeyboardMode => "Keyboard mode".into(),
            Action::MainProfile => "Go to main profile".into(),
            Action::SetVolume { level } => t!("Volume to {level}%", level = level),
            Action::GotoProfile { name } => t!("Profile {name}", name = name),
            Action::Back => t!("Back").into(),
            Action::Clipboard => t!("Clipboard").into(),
            Action::Timer => t!("Stopwatch").into(),
            Action::AudioOutput { device } if device.is_empty() => t!("Next sound output").into(),
            Action::AudioOutput { device } => t!("Sound to {p0}", p0 = device),
            Action::PlaySound { path } => t!("Play {p0}", p0 = file_name(path)),
            Action::Click { button, with } => {
                let b = CLICKS.iter().find(|(v, _)| v == button).map(|(_, n)| crate::i18n::tr(n).to_string()).unwrap_or_else(|| button.clone());
                let w = crate::actions::HOLD_KEYS.iter().find(|(v, _)| v == with).map(|(_, n)| n.to_string());
                match w {
                    Some(w) => format!("{w} + {b}"),
                    None => b,
                }
            }
            Action::Plugin { plugin, action, .. } if plugin.is_empty() || action.is_empty() => t!("Plug-in (not chosen yet)").into(),
            Action::Plugin { plugin, action, params, .. } => crate::plugins::describe(plugin, action, params),
            Action::Info { what } => INFO.iter().find(|(w, _)| w == what).map(|(_, n)| t!("Shows {n}", n = crate::i18n::tr(n))).unwrap_or_default(),
            Action::Mouse { dx, dy, drag } => format!("{} {dx:+},{dy:+}", if *drag { t!("Drag") } else { t!("Mouse") }),
            Action::HoldKey { key } => t!("Hold {p0}", p0 = crate::actions::HOLD_KEYS.iter().find(|(k, _)| k == key).map(|(_, n)| *n).unwrap_or(key)),
            Action::System { function } => {
                SYSTEM.iter().find(|(f, _)| f == function).map(|(_, n)| crate::i18n::tr(n).to_string()).unwrap_or_else(|| function.clone())
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct KeyBinding {
    pub label: String,
    pub color: [u8; 3],
    pub action: Action,
    /// Picture on the key (a PNG made by CTnext), empty for none.
    #[serde(default)]
    pub icon: String,
    /// Draw the picture in white (for symbols).
    #[serde(default)]
    pub icon_tint: bool,
    /// What the button does while a console Fn button is held (None: the Mac's
    /// own Fn combination, as before).
    #[serde(default)]
    pub fn_action: Action,
    /// A touch key can cover the keys to its right and below: one picture over all
    /// (e.g. an album cover from a plug-in).
    #[serde(default, skip_serializing_if = "Block::is_plain")]
    pub block: Block,
    /// How the touch key looks (see `KeyStyle`).
    #[serde(default, skip_serializing_if = "KeyStyle::is_default")]
    pub style: KeyStyle,
    /// What it shows along its edge (see `Accent`).
    #[serde(default, skip_serializing_if = "Accent::is_none")]
    pub accent: Accent,
    /// Its colour is the page's (the colour of the page's first key) instead of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub page_color: bool,
    /// A touch key with several states: a press does what the state shown does and goes
    /// to the next (after the last, the first again). This is the second state; the first
    /// is the key's own name, picture and action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<KeyState>,
    /// States 3, 4, … of a key with more than two (see `second`; at most `MAX_STATES` in
    /// all). Apart from `second`, so a key with two is written as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<KeyState>,
    /// The letters on its tile when it has no picture (empty: from its name; up to three).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub letters: String,
    /// How a plug-in's value and the key's name share the key (see `ValueLook`).
    #[serde(default, skip_serializing_if = "ValueLook::is_default")]
    pub value_look: ValueLook,
    /// The key turns red while a plug-in's number is past these (see `Warn`).
    #[serde(default, skip_serializing_if = "Warn::is_off")]
    pub warn: Warn,
    /// How much time its graph shows (with `ValueLook::Graph`).
    #[serde(default, skip_serializing_if = "GraphSpan::is_default")]
    pub graph_span: GraphSpan,
}

/// Who an Fn button works for: the Mac's Fn key, the console's Fn (its Fn page and the
/// controls' Fn actions), or both (as before this choice existed).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default, Hash)]
#[serde(rename_all = "snake_case")]
pub enum FnTo {
    #[default]
    Both,
    Console,
    Mac,
}

impl FnTo {
    pub const ALL: [FnTo; 3] = [FnTo::Both, FnTo::Console, FnTo::Mac];

    fn is_both(&self) -> bool {
        *self == FnTo::Both
    }

    /// The Mac's Fn key is held.
    pub fn mac(self) -> bool {
        self != FnTo::Console
    }

    /// The console's Fn: the Fn page and the Fn actions of keys and knobs.
    pub fn console(self) -> bool {
        self != FnTo::Mac
    }

    pub fn name(self) -> &'static str {
        match self {
            FnTo::Both => t!("Mac and console"),
            FnTo::Console => t!("Console only"),
            FnTo::Mac => t!("Mac only"),
        }
    }
}

/// How much time a key's graph shows.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum GraphSpan {
    Minutes15,
    #[default]
    Hour,
    Day,
}

impl GraphSpan {
    pub const ALL: [GraphSpan; 3] = [GraphSpan::Minutes15, GraphSpan::Hour, GraphSpan::Day];

    fn is_default(&self) -> bool {
        *self == GraphSpan::Hour
    }

    pub fn seconds(self) -> i64 {
        match self {
            GraphSpan::Minutes15 => 15 * 60,
            GraphSpan::Hour => 3600,
            GraphSpan::Day => 24 * 3600,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            GraphSpan::Minutes15 => t!("the last 15 minutes"),
            GraphSpan::Hour => t!("the last hour"),
            GraphSpan::Day => t!("the last 24 hours"),
        }
    }
}

/// How a touch key with a plug-in's value (a temperature, a meter) shows it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ValueLook {
    /// A number large with the name small above it; a word (On, Playing) as before.
    #[default]
    Auto,
    /// The value large, the name small above it.
    Large,
    /// The name and the value the same size, one under the other (as before 0.48.8).
    Even,
    /// Only the value, large.
    ValueOnly,
    /// The key's picture small on top, the value large under it.
    IconValue,
    /// The value with a small graph of its last values under it (see `GraphSpan`).
    Graph,
}

impl ValueLook {
    pub const ALL: [ValueLook; 6] = [ValueLook::Auto, ValueLook::Large, ValueLook::Even, ValueLook::ValueOnly, ValueLook::IconValue, ValueLook::Graph];

    fn is_default(&self) -> bool {
        *self == ValueLook::Auto
    }

    pub fn name(self) -> &'static str {
        match self {
            ValueLook::Auto => t!("Automatic: a number large"),
            ValueLook::Large => t!("Value large, name small"),
            ValueLook::Even => t!("Name and value the same size"),
            ValueLook::ValueOnly => t!("Only the value"),
            ValueLook::IconValue => t!("Picture and value"),
            ValueLook::Graph => t!("Value with a graph"),
        }
    }

    /// What it comes to for this value: Auto is Large for a number, Even for a word.
    pub fn for_value(self, value: &str) -> ValueLook {
        match self {
            ValueLook::Auto if leading_number(value).is_some() => ValueLook::Large,
            ValueLook::Auto => ValueLook::Even,
            other => other,
        }
    }
}

/// Limits for a plug-in's number on a key: past one, the key turns red (CO above 50 ppm,
/// a freezer above -15 °C, a battery below 20 %).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Warn {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<f64>,
}

impl Warn {
    fn is_off(&self) -> bool {
        self.above.is_none() && self.below.is_none()
    }

    /// Whether this value is past a limit (a value without a number never is).
    pub fn hit(&self, value: &str) -> bool {
        let Some(v) = leading_number(value) else { return false };
        self.above.is_some_and(|a| a.is_finite() && v > a) || self.below.is_some_and(|b| b.is_finite() && v < b)
    }
}

/// The number a value starts with ("17,5 °C", "-3.2 W", "45%"): a comma or a point
/// as the decimal sign, as plug-ins write it in the language chosen. None for a word,
/// an address with more than one point ("84.86.210.235") or anything else.
pub fn leading_number(value: &str) -> Option<f64> {
    let t = value.trim_start();
    let end = t.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+'))).unwrap_or(t.len());
    let (number, rest) = t.split_at(end);
    // (a number glued to letters is a name, like "2nd floor"; a unit after a space,
    // a % or a ° is fine)
    if rest.chars().next().is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    let number = number.replace(',', ".");
    if number.matches('.').count() > 1 || !number.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    number.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The second state of a key with two (see `KeyBinding::second`).
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct KeyState {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub icon_tint: bool,
    #[serde(default)]
    pub action: Action,
    /// Its own colour and style; None: as the first state (a second state made before
    /// it had its own, or never changed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<StateLook>,
}

/// The colour and style of a state of a key with two.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct StateLook {
    pub color: [u8; 3],
    #[serde(default)]
    pub page_color: bool,
    #[serde(default)]
    pub style: KeyStyle,
    #[serde(default)]
    pub accent: Accent,
}

/// The states a touch key can have at most (its own and `second` included).
pub const MAX_STATES: usize = 8;

impl KeyBinding {
    /// How many states it has: 1 for a plain key.
    pub fn state_count(&self) -> usize {
        match self.second {
            Some(_) => (2 + self.more.len()).min(MAX_STATES),
            None => 1,
        }
    }

    /// State `i` (from 0) other than its own: `second` for 1, then `more`.
    fn other_state_mut(&mut self, i: usize) -> Option<&mut KeyState> {
        if i >= self.state_count() {
            return None;
        }
        match i {
            0 => None,
            1 => self.second.as_mut(),
            _ => self.more.get_mut(i - 2),
        }
    }

    /// Its states other than its own (the second, then the others).
    pub fn other_states_mut(&mut self) -> impl Iterator<Item = &mut KeyState> {
        self.second.iter_mut().chain(self.more.iter_mut())
    }

    /// Its states other than its own (the second, then the others).
    pub fn other_states(&self) -> impl Iterator<Item = &KeyState> {
        self.second.iter().chain(self.more.iter())
    }

    /// The key as it shows and acts in state `i` (from 0): that state's name, picture,
    /// colour, style and action in the key's place. A state it does not have: its own.
    pub fn in_state(&self, i: usize) -> KeyBinding {
        let mut k = self.clone();
        k.swap_with_state(i);
        k
    }

    /// Changes `f` makes to the key go to state `i`: it takes the key's place while
    /// they are made (a state it does not have: the key itself).
    pub fn edit_state<R>(&mut self, i: usize, f: impl FnOnce(&mut KeyBinding) -> R) -> R {
        self.swap_with_state(i);
        let r = f(self);
        self.swap_with_state(i);
        r
    }

    /// Its own state and state `i` change places (name, picture, colour, style, action):
    /// to show or edit state `i` as if it were the key. Done twice, all is as before.
    /// Nothing for 0 or a state it does not have.
    pub fn swap_with_state(&mut self, i: usize) {
        let (mut label, mut icon, mut icon_tint, mut action) =
            (std::mem::take(&mut self.label), std::mem::take(&mut self.icon), self.icon_tint, std::mem::take(&mut self.action));
        let mine = StateLook { color: self.color, page_color: self.page_color, style: self.style, accent: self.accent };
        let mut theirs = mine;
        if let Some(s) = self.other_state_mut(i) {
            std::mem::swap(&mut label, &mut s.label);
            std::mem::swap(&mut icon, &mut s.icon);
            std::mem::swap(&mut icon_tint, &mut s.icon_tint);
            std::mem::swap(&mut action, &mut s.action);
            // (none of its own yet: it looks as the first)
            theirs = s.look.replace(mine).unwrap_or(mine);
        }
        (self.label, self.icon, self.icon_tint, self.action) = (label, icon, icon_tint, action);
        self.color = theirs.color;
        self.page_color = theirs.page_color;
        self.style = theirs.style;
        self.accent = theirs.accent;
    }

    /// A new state after the last: it looks as the key's own, doing nothing yet. Its
    /// number (from 0); None when it has `MAX_STATES` already.
    pub fn add_state(&mut self) -> Option<usize> {
        self.normalise_states();
        let n = self.state_count();
        if n >= MAX_STATES {
            return None;
        }
        let new = KeyState { label: self.label.clone(), icon: self.icon.clone(), icon_tint: self.icon_tint, action: Action::None, look: None };
        match self.second {
            None => self.second = Some(new),
            Some(_) => self.more.push(new),
        }
        Some(n)
    }

    /// Removes state `i` (from 0); the ones after it move up. Removing its own state,
    /// the second takes its place. A key with one state keeps it (nothing to remove).
    pub fn remove_state(&mut self, i: usize) {
        let n = self.state_count();
        if n < 2 || i >= n {
            return;
        }
        if i == 0 {
            self.swap_with_state(1);
            return self.remove_state(1);
        }
        if i == 1 {
            self.second = if self.more.is_empty() { None } else { Some(self.more.remove(0)) };
        } else if i - 2 < self.more.len() {
            self.more.remove(i - 2);
        }
    }

    /// States from a file as this CTnext keeps them: states beyond `MAX_STATES` are left
    /// out, and further states without a second make the first of them the second.
    pub fn normalise_states(&mut self) {
        if self.second.is_none() && !self.more.is_empty() {
            self.second = Some(self.more.remove(0));
        }
        self.more.truncate(MAX_STATES - 2);
    }
}

/// How a touch key looks.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum KeyStyle {
    /// Dark, in a deep shade of its colour (as before).
    #[default]
    Dark,
    /// Filled with its colour.
    Filled,
    /// Black with a border in its colour.
    Outlined,
    /// A large icon only (its name when it has none).
    IconOnly,
    /// Black; icon and name in its colour.
    Minimal,
}

impl KeyStyle {
    pub const ALL: [KeyStyle; 5] = [KeyStyle::Dark, KeyStyle::Filled, KeyStyle::Outlined, KeyStyle::IconOnly, KeyStyle::Minimal];

    fn is_default(&self) -> bool {
        *self == KeyStyle::Dark
    }

    pub fn name(self) -> &'static str {
        match self {
            KeyStyle::Dark => t!("Dark"),
            KeyStyle::Filled => t!("Filled"),
            KeyStyle::Outlined => t!("Outlined"),
            KeyStyle::IconOnly => t!("Icon only"),
            KeyStyle::Minimal => t!("Minimal"),
        }
    }
}

/// What a touch key shows along its edge.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    #[default]
    None,
    /// A line in its colour along the bottom.
    Stripe,
    /// A border in its colour.
    Border,
    /// Its colour glowing up from the bottom.
    Glow,
    /// A plug-in's value as a bar (a volume, a song's progress).
    Value,
    /// A plug-in's on/off: the line along the bottom lights up when it is on.
    OnOff,
}

impl Accent {
    pub const ALL: [Accent; 6] = [Accent::None, Accent::Stripe, Accent::Border, Accent::Glow, Accent::Value, Accent::OnOff];

    fn is_none(&self) -> bool {
        *self == Accent::None
    }

    /// Only for an action of a plug-in (that shows a value).
    pub fn needs_plugin(self) -> bool {
        matches!(self, Accent::Value | Accent::OnOff)
    }

    pub fn name(self) -> &'static str {
        match self {
            Accent::None => t!("None"),
            Accent::Stripe => t!("Line at the bottom"),
            Accent::Border => t!("Border"),
            Accent::Glow => t!("Glow"),
            Accent::Value => t!("Value as a bar"),
            Accent::OnOff => t!("Lights up when on"),
        }
    }
}

/// How many keys a touch key covers, and how a picture fills them.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Block {
    /// Keys wide (1-4) and high (1-3).
    pub w: u8,
    pub h: u8,
    /// A picture whole, with black edges (true), or filling it all, cut off at the edges.
    #[serde(default)]
    pub fit: bool,
}

impl Default for Block {
    fn default() -> Block {
        Block { w: 1, h: 1, fit: false }
    }
}

impl Block {
    fn is_plain(&self) -> bool {
        *self == Block::default()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct KnobBinding {
    pub label: String,
    pub left: Action,
    pub right: Action,
    pub press: Action,
    /// Picture next to the label on the side screen (and on the wheel).
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub icon_tint: bool,
    /// Colour of its part of the side screen, as the keys have (black: none).
    #[serde(default)]
    pub color: [u8; 3],
    /// Own text under the name on the side screen, in place of what CTnext says it does
    /// ("● Shift+Z"). Empty: CTnext's.
    #[serde(default)]
    pub hint: String,
    /// With a console Fn button held: turning left, right and pressing (None: as without
    /// Fn, and the Mac sees Fn). A knob with two jobs: coarse and fine, say.
    #[serde(default, skip_serializing_if = "Action::is_nothing")]
    pub fn_left: Action,
    #[serde(default, skip_serializing_if = "Action::is_nothing")]
    pub fn_right: Action,
    #[serde(default, skip_serializing_if = "Action::is_nothing")]
    pub fn_press: Action,
}

/// How a wheel page uses the round screen.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default, PartialEq)]
pub enum WheelLayout {
    /// A list of sliders: tap the top or bottom to pick one, turn to change it,
    /// press the wheel to reset it.
    #[default]
    List,
    /// Two areas, top and bottom.
    Halves,
    /// Three areas side by side.
    Thirds,
    /// Four areas in a 2x2 grid.
    Grid,
    /// Four areas as a cross: top, right, bottom, left.
    Cross,
    /// An analogue clock with the date.
    Clock,
    /// The time, the date and the moon.
    Info,
    /// A colour wheel of Final Cut Pro: sliding a finger over the screen pushes that
    /// wheel's colour the same way (see `WheelPage::colour_wheel`).
    Colour,
}

impl WheelLayout {
    pub fn zones(self) -> usize {
        match self {
            WheelLayout::List | WheelLayout::Clock | WheelLayout::Info | WheelLayout::Colour => 0,
            WheelLayout::Halves => 2,
            WheelLayout::Thirds => 3,
            WheelLayout::Grid | WheelLayout::Cross => 4,
        }
    }

    /// Which area a touch at (x, y) on the 240x240 screen falls in.
    pub fn zone_at(self, x: u16, y: u16) -> usize {
        let (x, y) = (x.min(239) as i32, y.min(239) as i32);
        match self {
            WheelLayout::List | WheelLayout::Halves | WheelLayout::Clock | WheelLayout::Info | WheelLayout::Colour => usize::from(y >= 120),
            WheelLayout::Thirds => (x / 80) as usize,
            WheelLayout::Grid => usize::from(y >= 120) * 2 + usize::from(x >= 120),
            WheelLayout::Cross => {
                let (dx, dy) = (x - 120, y - 120);
                if dy.abs() >= dx.abs() {
                    if dy < 0 { 0 } else { 2 }
                } else if dx > 0 {
                    1
                } else {
                    3
                }
            }
        }
    }
}

/// One page of the big wheel's round screen.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WheelPage {
    pub name: String,
    pub layout: WheelLayout,
    /// List: the sliders (label, turn left/right, press = reset).
    /// Areas: one per area; an area that can be turned is picked by tapping it,
    /// otherwise tapping it runs its press action.
    pub items: Vec<KnobBinding>,
    /// Areas: what turning does until an area is picked.
    #[serde(default)]
    pub turn: KnobBinding,
    /// A tap on the wheel's screen goes to the next wheel page (instead of picking
    /// in this one); the screen shows which one of how many.
    #[serde(default)]
    pub tap_next: bool,
    /// The group of wheel pages it belongs to (an original profile's workspace): a
    /// swipe over the wheel's screen goes to the next or previous one of the group.
    /// Empty: none, and a swipe does nothing (every page made in CTnext itself).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Colour of the ring around the screen on this page; black = as set in Instellingen.
    #[serde(default)]
    pub ring: [u8; 3],
    /// Colour wheel: which of Final Cut Pro's wheels (0 global, 1 shadows, 2 midtones,
    /// 3 highlights).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub colour_wheel: u8,
    /// A tap with two fingers on the wheel's screen (unset: back to the page's wheel).
    #[serde(default = "wheel_home", skip_serializing_if = "is_wheel_home")]
    pub two_fingers: Action,
}

impl Default for WheelPage {
    fn default() -> Self {
        WheelPage {
            name: String::new(),
            layout: WheelLayout::default(),
            items: Vec::new(),
            turn: KnobBinding::default(),
            tap_next: false,
            group: String::new(),
            ring: [0, 0, 0],
            colour_wheel: 0,
            two_fingers: wheel_home(),
        }
    }
}

fn wheel_home() -> Action {
    Action::WheelHome
}

fn is_wheel_home(a: &Action) -> bool {
    *a == Action::WheelHome
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Page {
    pub name: String,
    pub keys: Vec<KeyBinding>,
    /// Six side knobs: left top..bottom, then right top..bottom.
    pub knobs: Vec<KnobBinding>,
    /// Per plug-in, this page's own settings (e.g. which device); empty: its default.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plugins: BTreeMap<String, BTreeMap<String, String>>,
    /// The group of pages it belongs to (an original profile's workspace: "Color").
    /// Swiping and next/previous page stay among the pages of one group; a key that
    /// goes to a page leads from one group to another. Empty: the pages without one,
    /// which are a group together (every profile made in CTnext itself).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub original_layout: bool,
    /// CTnext's own Lightroom layout (the ready-made profile): an imported original
    /// profile is never put into it.
    #[serde(default)]
    pub own_layout: bool,
    #[serde(default)]
    pub knob_pages: Vec<Page>,
    #[serde(default)]
    pub knob_defaults: BTreeMap<usize, usize>,
    #[serde(default)]
    pub lightroom_prepared: bool,
    #[serde(default)]
    pub lightroom_navigation_fixed: bool,
    #[serde(default)]
    pub lightroom_page: usize,
    /// Pages of the big wheel's round screen (from the original profile).
    #[serde(default)]
    pub wheel_pages: Vec<WheelPage>,
    /// Key page -> the wheel page it shows first (like the original's workspaces).
    #[serde(default)]
    pub wheel_defaults: BTreeMap<usize, usize>,
    /// The wheel page shown on every key page without its own (None: the plain wheel).
    #[serde(default)]
    pub wheel_default: Option<usize>,
    /// Version of the names on imported wheel pages (see lrc_layout).
    #[serde(default)]
    pub wheel_labels: u32,
    /// The original profile's fixed buttons (and their Fn actions) were taken over once.
    #[serde(default)]
    pub fixed_imported: bool,
    /// Held modifier keys of the original's fixed buttons were taken over once.
    #[serde(default)]
    pub hold_keys_imported: bool,
    /// Fixed buttons going to a workspace also switch Lightroom's module (once).
    #[serde(default)]
    pub workspace_modules_imported: bool,
    /// The two Fn buttons were linked once to the Mac's Fn key.
    #[serde(default)]
    pub mac_fn_linked: bool,
    /// Once: Library dials that an earlier import gave a Develop slider were turned into
    /// Quick Develop (see `lrc_layout::relink`); what the owner chooses after that stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quick_develop_set: bool,
    /// The imported wheel pages were made once: removing them all later keeps them gone.
    #[serde(default)]
    pub wheel_pages_added: bool,
    /// Lightroom symbols were put on keys once: a picture you take away stays away.
    #[serde(default)]
    pub icons_added: bool,
    /// While its app is in a call (uses a microphone), this profile stays on the console
    /// whichever app is in front.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_call_first: bool,
    pub name: String,
    /// Name of the app this profile follows ("" = general profile).
    pub app: String,
    pub pages: Vec<Page>,
    pub wheel: KnobBinding,
    pub round: Vec<KeyBinding>,
    pub square: Vec<KeyBinding>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    /// Set when the settings file could not be read at start-up (what happened);
    /// never saved.
    #[serde(skip)]
    pub load_problem: Option<String>,
    /// The old settings file could be neither read nor kept aside: saving over it
    /// would lose it, so nothing is saved.
    #[serde(skip)]
    pub save_blocked: bool,
    pub profiles: Vec<Profile>,
    pub brightness: u8,
    pub follow_front_app: bool,
    pub auto_connect: bool,
    pub combined_screen: bool,
    #[serde(default)]
    pub take_over: bool,
    /// Following the app in front ignores these helper apps (Raycast, Spotlight...):
    /// the profile stays as it was while they pop up.
    #[serde(default = "yes")]
    pub ignore_helpers: bool,
    #[serde(default = "helper_apps")]
    pub helper_apps: Vec<String>,
    /// Strength of the button lamps in percent (they are very bright at full).
    #[serde(default = "lamp_default")]
    pub lamp_brightness: u8,
    /// Keyboard mode, Fn+Home and Fn+Enter and the page buttons were set up once.
    #[serde(default)]
    pub keyboard_mode_set: bool,
    /// The square buttons got their own colours once (Fn blue).
    #[serde(default)]
    pub square_colors_set: bool,
    /// Final Cut profiles imported before 0.41.22 got, once, the step that makes a key
    /// to a colour page show that correction in Final Cut.
    #[serde(default)]
    pub final_cut_shows_set: bool,
    /// Ring around the wheel's screen: 0 rainbow, 1 page colour, 2 thin line, 3 none.
    #[serde(default)]
    pub wheel_ring: u8,
    /// The app templates (Photoshop, DxO, Final Cut, browsers) were added once.
    #[serde(default)]
    pub templates_added: bool,
    /// Name shown on the drawing of the console.
    #[serde(default = "default_name")]
    pub panel_name: String,
    #[serde(default)]
    pub show_in_dock: bool,
    /// While on, the Dock icon is only shown while the main or settings window is open.
    #[serde(default)]
    pub dock_settings_only: bool,
    #[serde(default)]
    pub show_window_at_start: bool,
    /// The Inspector was open: it opens again at the start.
    #[serde(default)]
    pub inspector_open: bool,
    /// Keep the Logi Plugin Service (and the old Loupedeck app) closed, also without
    /// the console. Off: they are left alone (to try them).
    #[serde(default)]
    pub keep_logi_closed: bool,
    /// Whether the "Wat is CTnext?" help in the main window is unfolded.
    #[serde(default = "default_true")]
    pub help_open: bool,
    #[serde(default)]
    pub start_at_login: bool,
    /// Shows connection details and the event log in the main window.
    #[serde(default)]
    pub advanced: bool,
    pub last_port: Option<String>,
    /// A short buzz on the console confirms each button press.
    #[serde(default = "yes")]
    pub vibrate: bool,
    /// How far from the middle of the wheel screen (in points; its edge is at 120) the
    /// rim begins where a short still touch is one the console made up. Only in the
    /// settings file, for a console whose made-up touches come further inside than
    /// usual (the owner's: seen from 85 on, 28 Dec); the standard is what was seen first.
    #[serde(default = "ghost_rim_standard")]
    pub ghost_rim: u16,
    /// The language of CTnext ("" = the one of macOS; "en", "nl", …).
    #[serde(default)]
    pub language: String,
    /// Under the knobs' and the wheel's names: what turning and pressing do.
    #[serde(default = "yes")]
    pub show_hints: bool,
    /// Keys without a picture get a tile with two letters (off unless chosen: a key
    /// without a picture shows its name only).
    #[serde(default)]
    pub letter_tiles: bool,
    /// Once a day: ask GitHub whether a newer CTnext is out (see `update.rs`).
    #[serde(default = "yes")]
    pub check_updates: bool,
    /// Per plug-in: allowed or not, and its defaults.
    #[serde(default)]
    pub plugins: BTreeMap<String, crate::plugins::Setup>,
    /// Which console CTnext is for, chosen by hand (None: the one that is connected).
    #[serde(default)]
    pub model_choice: Option<crate::protocol::Model>,
    /// The console that was last connected: what the window draws while none is.
    #[serde(default)]
    pub last_model: crate::protocol::Model,
    /// The console that was last connected only knows the one large screen (the later
    /// CT): CTnext uses that, whatever `combined_screen` says.
    #[serde(default)]
    pub last_one_screen: bool,
    /// AI agents on this Mac may read and change the profiles (see the mcp module).
    /// Off until the owner turns it on.
    #[serde(default)]
    pub agent_access: bool,
}

pub const GHOST_RIM: u16 = 97;
/// The rim never begins nearer the middle than this (the areas of a wheel page are
/// there) and never beyond the screen's edge.
pub const GHOST_RIM_RANGE: std::ops::RangeInclusive<u16> = 70..=120;

fn ghost_rim_standard() -> u16 {
    GHOST_RIM
}

fn yes() -> bool {
    true
}

/// 15%: chosen on the console itself (2026-11-21); full strength is glaring.
fn lamp_default() -> u8 {
    15
}

/// Colour of the two Fn buttons' lamps.
pub const FN_BLUE: [u8; 3] = [0, 122, 255];

/// Apps that pop up over others for a moment: no reason to switch profiles.
pub fn helper_apps() -> Vec<String> {
    [
        "Raycast",
        "Spotlight",
        "Alfred",
        "1Password",
        "Wachtwoorden",
        "Passwords",
        "Berichtencentrum",
        "Notification Center",
        "NotificationCenter",
        "Bedieningspaneel",
        "Control Center",
        "Control Centre",
        "CleanShot X",
        "Screenshot",
        "Screenshot",
        "loginwindow",
        "Dock",
        "SystemUIServer",
    ]
    .map(String::from)
    .to_vec()
}

fn sc(k: &str) -> Action {
    Action::Shortcut { keys: k.into() }
}

fn key(label: &str, color: [u8; 3], action: Action) -> KeyBinding {
    KeyBinding { label: label.into(), color, action, ..Default::default() }
}

fn knob(label: &str, left: Action, right: Action, press: Action) -> KnobBinding {
    KnobBinding { label: label.into(), left, right, press, ..Default::default() }
}

pub const PALETTE: [[u8; 3]; 8] =
    [[150, 60, 230], [40, 140, 255], [30, 200, 140], [250, 180, 40], [255, 90, 80], [240, 90, 200], [90, 210, 230], [200, 200, 200]];
