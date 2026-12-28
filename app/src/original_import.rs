//! Makes a CTnext profile from an original Loupedeck profile (`.lp5`) of any app but
//! Lightroom Classic (that one has its own import, see `lrc_layout`).
//!
//! What such a file holds, and so what can be taken over:
//! - the layout: key pages, knob pages, wheel pages, the workspaces that tie them
//!   together, and the fixed buttons;
//! - the person's own actions and macros (shortcuts, text, pauses), and the general
//!   commands (another page, scrolling, the clock);
//! - of the commands of the app's own plug-in only the name. What they did was inside
//!   that plug-in, so they come in as `Action::Unavailable` with their name: on the right
//!   control, shown in amber, for the person to give a shortcut. Nothing is guessed.
//!
//! One exception: the Final Cut Pro plug-in named its shortcut commands after Final Cut's
//! own commands, and Final Cut Pro itself lists the keys of those (`final_cut_keys`).

use crate::config::{Action, KeyBinding, KnobBinding, MAX_PAGES, MAX_STEPS, MAX_WAIT_MS, PALETTE, Page, Profile, WheelLayout, WheelPage};
use crate::lp5::{Original, Part};
use serde_json::Value;
use std::collections::BTreeMap;

/// Colour of controls whose original command CTnext cannot do.
const UNAVAILABLE: [u8; 3] = [185, 125, 45];
/// The most items of a wheel page taken over (a wheel page shows a handful).
const MAX_WHEEL_ITEMS: usize = 32;
/// How deep a macro may call other macros: a macro that calls itself must end.
const MAX_DEPTH: usize = 4;
/// The most commands of a macro's own looked into for a step's key.
const MAX_INLINE: usize = 1000;

/// What an import made.
pub struct Made {
    pub profile: Profile,
    /// Actions that work as they are.
    pub working: usize,
    /// Actions that came in by name only (shown in amber).
    pub open: usize,
}

/// The parts of the original, by kind, and the keys of the app's own commands.
struct Source<'a> {
    touches: Vec<&'a Part>,
    knobs: Vec<&'a Part>,
    wheels: Vec<&'a Part>,
    workspaces: Vec<&'a Part>,
    macros: Vec<&'a Part>,
    /// The dials the profile defines itself: steps for turning left, right, and a reset.
    turns: Vec<&'a Part>,
    /// How many more commands may be worked out for this profile. Macros that call
    /// macros that call macros multiply (200 steps, four deep: over a thousand million);
    /// a real profile needs a few thousand.
    work: std::cell::Cell<usize>,
    own: Vec<&'a Part>,
    /// The pictures the file holds for controls (see `Original::pictures`).
    pictures: &'a BTreeMap<String, Vec<u8>>,
    /// The looks the person gave controls themselves (see `Original::designs`).
    designs: &'a BTreeMap<String, crate::lp5::Design>,
    /// The shortcut of a command of the app's plug-in, when that is known for sure (for a
    /// press, or for turning left (-1) or right (1)).
    app_keys: &'a dyn Fn(&str, Option<i32>) -> Option<String>,
}

fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

/// The part after "$@Generic___" (the original wrote it with and without a capital).
fn generic(raw: &str) -> Option<&str> {
    const PREFIX: &str = "$@Generic___";
    raw.get(..PREFIX.len()).filter(|p| p.eq_ignore_ascii_case(PREFIX)).and_then(|_| raw.get(PREFIX.len()..))
}

/// What a pressed original command becomes when nothing else of the profile is needed
/// to know it. Also used for profiles imported before CTnext knew these: their amber
/// keys with such a command are taken over when the settings are read.
pub fn context_free(raw: &str) -> Option<Action> {
    // the Mac's volume knob pressed: sound on/off (the owner's choice)
    if raw == "$DefaultMac___ResetVolume" {
        return Some(Action::Mute);
    }
    let rest = generic(raw)?;
    let (kind, argument) = rest.split_once("___").unwrap_or((rest, ""));
    match kind {
        // a click where the pointer is; the argument says what is held ("AltLeft")
        "@MouseClick" | "@MouseClickLeft" | "@MouseClickRight" | "@MouseDoubleClick" => {
            let button = match kind {
                "@MouseClickRight" => "right",
                "@MouseDoubleClick" => "double",
                _ => "left",
            };
            let with = match argument {
                a if a.starts_with("Alt") => "alt",
                a if a.starts_with("Shift") => "shift",
                a if a.starts_with("Control") => "ctrl",
                a if a.starts_with("Meta") || a.starts_with("Command") => "cmd",
                _ => "",
            };
            Some(Action::Click { button: button.into(), with: with.into() })
        }
        // the original's own settings window: CTnext's window is where they are now
        "@ActivateLoupedeckConfiguration" => Some(Action::System { function: "ctnext_window".into() }),
        // the default profile's clipboard folder: CTnext's clipboard key (shows what was
        // copied, pastes it); other folders stay by name
        "#DynamicFolder" if argument.ends_with("ClipboardDynamicFolder") => Some(Action::Clipboard),
        _ => None,
    }
}

/// Does this action, or a step inside it, still wait for the person to fill it in?
fn open(a: &Action) -> bool {
    match a {
        Action::Unavailable { .. } => true,
        Action::Sequence { steps } => steps.iter().any(open),
        _ => false,
    }
}

/// "ControlOrCommand+Shift+KeyD" (with or without the original's "___…" tail) as a
/// CTnext shortcut; None for what CTnext has no key for.
fn shortcut(spec: &str) -> Option<String> {
    if let Some(keys) = crate::lrc_layout::keyboard_key(spec) {
        return Some(keys);
    }
    let combo = spec.split("___").next()?;
    let mut parts = Vec::new();
    for part in combo.split('+') {
        parts.push(match part {
            "ControlOrCommand" | "Command" | "Meta" => "cmd".to_string(),
            "Shift" => "shift".into(),
            "AltOrOption" | "Alt" | "Option" => "alt".into(),
            "Control" => "ctrl".into(),
            "Backspace" | "Back" => "delete".into(),
            "Equals" => "=".into(),
            // (the plus and minus of the number pad: keys of their own)
            "Add" => "numplus".into(),
            "Subtract" => "numminus".into(),
            "Enter" | "Return" => "return".into(),
            "Minus" => "-".into(),
            "Equal" => "=".into(),
            "BracketLeft" => "[".into(),
            "BracketRight" => "]".into(),
            "Semicolon" => ";".into(),
            "Quote" => "'".into(),
            "Backquote" => "`".into(),
            "Backslash" => "\\".into(),
            "None" | "" => return None,
            p => match by_place(p) {
                Some((code, american)) => key_at(crate::keyboard_mac::made_by(code), american),
                None => p.strip_prefix("Key").or_else(|| p.strip_prefix("Digit")).or_else(|| p.strip_prefix("Arrow")).unwrap_or(p).to_lowercase(),
            },
        });
    }
    let keys = parts.join("+");
    // (only keys CTnext can really press)
    crate::actions::key_known(&crate::actions::parse_shortcut(&keys).1).then_some(keys)
}

/// What the original Final Cut profiles call their own actions, and the command of
/// Final Cut Pro each is (see `Source::own_key`). Our own reading of the names; left out
/// where the name does not say which command it is.
const OWN_NAMES: [(&str, &str); 26] = [
    ("Next Edit", "NextEdit"),
    ("Previous Edit", "PreviousEdit"),
    ("Trim Start", "TrimStart"),
    ("Trim End", "TrimEnd"),
    ("Trim to Selection", "TrimSelection"),
    ("Previous Keyframe", "PreviousKeyframe"),
    ("Next Keyframe", "NextKeyframe"),
    ("Lower Volume 1db", "VolumeDown"),
    ("Raise Volume 1db", "VolumeUp"),
    ("Select Left Audio Edge", "SelectLeftEdgeAudio"),
    ("Select Right Audio Edge", "SelectRightEdgeAudio"),
    ("Select Left Edge", "SelectLeftEdge"),
    ("Select Right Edge", "SelectRightEdge"),
    ("Select Left Video Edge", "SelectLeftEdgeVideo"),
    ("Select Right Video Edge", "SelectRightEdgeVideo"),
    ("Play Selection", "PlaySelected"),
    ("Select L&R AUDIO Edit Edges", "SelectLeftRightEdgeAudio"),
    ("Select L&R VIDEO Edit Edges", "SelectLeftRightEdgeVideo"),
    ("Show More Filmstrip Frames", "ShowMoreFilmstripFrames"),
    ("Roll Counterclockwise", "RollCounterclockwise"),
    ("Roll Clockwise", "RollClockwise"),
    ("Pos. Timecode Entry", "ShowTimecodeEntryPlusDelta"),
    ("Neg. Timecode Entry", "ShowTimecodeEntryMinusDelta"),
    ("Override Corrections", "ToggleOverrideConnections"),
    ("Next Marker", "NextMarker"),
    ("Previous Marker", "PreviousMarker"),
];

/// Dials of the original Final Cut profiles that are two keys of the original's own
/// shortcut set, by their name: (the name, the command for a turn left, for a turn
/// right). Our own reading of the names.
const OWN_DIALS: [(&str, &str, &str); 6] = [
    ("Volume", "VolumeDown", "VolumeUp"),
    ("Select Edit", "PreviousEdit", "NextEdit"),
    ("Zoom Timeline", "ZoomOut", "ZoomIn"),
    ("Clip Height", "DecreaseThumbnailSize", "IncreaseThumbnailSize"),
    ("Select KF", "PreviousKeyframe", "NextKeyframe"),
    ("Nudge Marker", "NudgeMarkerLeft", "NudgeMarkerRight"),
];

/// A key the original names by its place on the keyboard, not by what it makes ("Oem2":
/// the key right of the full stop): the key's number, and what an American keyboard
/// has there. On a German keyboard "Oem2" and "Oem6" are the minus and the plus.
fn by_place(name: &str) -> Option<(u16, &'static str)> {
    Some(match name {
        "Oem1" => (41, ";"),
        "Oem2" => (44, "/"),
        "Oem3" => (50, "`"),
        "Oem4" => (33, "["),
        "Oem5" => (42, "\\"),
        "Oem6" => (30, "]"),
        "Oem7" => (39, "'"),
        "OemMinus" => (27, "-"),
        "OemPlus" => (24, "="),
        "OemComma" => (43, ","),
        "OemPeriod" => (47, "."),
        _ => return None,
    })
}

/// The name of the key at a place: what the keyboard in use makes there (`made`), or
/// what an American one does while that is not known. A plus is named, since "+" joins
/// the parts of a shortcut.
fn key_at(made: Option<char>, american: &str) -> String {
    match made {
        Some('+') => "plus".into(),
        Some(c) => c.to_lowercase().to_string(),
        None => american.into(),
    }
}

/// The words Premiere Pro's command names are made of ("pasteattributes"), for reading
/// them apart. Our own list, from the names in a tester's profile.
const PREMIERE_WORDS: [&str; 125] = [
    "add",
    "adjustment",
    "all",
    "and",
    "apply",
    "area",
    "around",
    "as",
    "at",
    "attributes",
    "audio",
    "auto",
    "back",
    "backward",
    "bin",
    "bypass",
    "clear",
    "clip",
    "color",
    "common",
    "controls",
    "copy",
    "cut",
    "default",
    "delete",
    "deselect",
    "down",
    "dynamic",
    "ease",
    "edit",
    "effect",
    "effects",
    "ellipse",
    "enable",
    "enabled",
    "expand",
    "expander",
    "export",
    "file",
    "fit",
    "footage",
    "forward",
    "frame",
    "fullscreen",
    "gain",
    "goto",
    "hand",
    "high",
    "import",
    "in",
    "insert",
    "interpolation",
    "keyframe",
    "layer",
    "line",
    "linear",
    "lock",
    "lumetri",
    "marker",
    "mixer",
    "monitor",
    "mono",
    "movie",
    "new",
    "next",
    "nudge",
    "open",
    "options",
    "out",
    "overlay",
    "overlays",
    "paste",
    "pen",
    "play",
    "pointer",
    "prev",
    "previous",
    "program",
    "project",
    "projects",
    "properties",
    "range",
    "rate",
    "razor",
    "redo",
    "remove",
    "replace",
    "reveal",
    "ripple",
    "roll",
    "rough",
    "safe",
    "save",
    "screen",
    "scrubbing",
    "select",
    "selection",
    "sequence",
    "set",
    "shape",
    "source",
    "speed",
    "split",
    "step",
    "stereo",
    "stretch",
    "target",
    "text",
    "timeline",
    "timelines",
    "to",
    "toggle",
    "tone",
    "track",
    "tracks",
    "transition",
    "transport",
    "undo",
    "units",
    "up",
    "user",
    "video",
    "volume",
    "window",
    "workspace",
];

/// A name to read for one of Premiere Pro's own commands
/// ("global_cmd.edit.pasteattributes" -> "Paste Attributes"): the parts after the first,
/// each read apart into words. The part that only says where the command lives (edit,
/// common…) is left out when more follows. None when a part is not made of words we
/// know: the plain name is better than a wrong reading.
fn premiere_name(id: &str) -> Option<String> {
    // ("monitor_cmd" inside a name is a part like the first: it only says where)
    let mut parts: Vec<&str> = id.split('.').skip(1).flat_map(|p| p.split('_')).filter(|p| !p.is_empty() && *p != "cmd").take(8).collect();
    if parts.len() > 1 && ["edit", "common", "tlnav", "uif", "tools"].contains(&parts[0]) {
        parts.remove(0);
    }
    let mut out: Vec<String> = Vec::new();
    for part in parts {
        // (a number in front only orders Premiere's tools: "06razor")
        let ordered = part.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_');
        let part = if ordered.is_empty() { part } else { ordered }.to_lowercase();
        if part.is_empty() || part.len() > 60 {
            continue;
        }
        // the fewest words that make up the part, found from the end backwards
        let n = part.len();
        let mut best: Vec<Option<(usize, usize)>> = vec![None; n + 1];
        best[n] = Some((0, n));
        for at in (0..n).rev() {
            if !part.is_char_boundary(at) {
                continue;
            }
            let rest = &part[at..];
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            let ends = PREMIERE_WORDS.iter().filter(|w| rest.starts_with(**w)).map(|w| at + w.len()).chain((digits > 0).then_some(at + digits));
            best[at] = ends.filter_map(|end| best[end].map(|(count, _)| (count + 1, end))).min();
        }
        let mut at = 0;
        while at < n {
            let (_, end) = best[at]?;
            let word = &part[at..end];
            let mut letters = word.chars();
            out.push(letters.next().map(|c| c.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default());
            at = end;
        }
    }
    (!out.is_empty()).then(|| out.join(" ").chars().take(40).collect())
}

/// How a key names a picture of the file until `store_pictures` has stored it.
const PICTURE: &str = "lp5:";

/// Puts the pictures of the file on the keys that name one (see `Source::key`): `store`
/// keeps a picture and says where (None: it is no picture CTnext can show, or nothing
/// is to be kept), and the key then has no picture. Gives how many keys got theirs.
pub fn store_pictures(profile: &mut Profile, pictures: &BTreeMap<String, Vec<u8>>, store: impl Fn(&[u8]) -> Option<String>) -> usize {
    let mut stored = 0;
    for key in profile.pages.iter_mut().flat_map(|p| p.keys.iter_mut()) {
        let Some(command) = key.icon.strip_prefix(PICTURE) else { continue };
        match pictures.get(command).and_then(|bytes| store(bytes)) {
            Some(path) => {
                key.icon = path;
                stored += 1;
            }
            None => {
                key.icon.clear();
                key.style = Default::default();
            }
        }
    }
    // (a dial has a picture only from the look the person made for it)
    let dials = profile.pages.iter_mut().chain(profile.knob_pages.iter_mut()).flat_map(|p| p.knobs.iter_mut());
    let wheels = profile.wheel_pages.iter_mut().flat_map(|w| w.items.iter_mut().chain(std::iter::once(&mut w.turn)));
    for knob in dials.chain(wheels).chain(std::iter::once(&mut profile.wheel)) {
        let Some(command) = knob.icon.strip_prefix(PICTURE) else { continue };
        match pictures.get(command).and_then(|bytes| store(bytes)) {
            Some(path) => {
                knob.icon = path;
                stored += 1;
            }
            None => knob.icon.clear(),
        }
    }
    stored
}

/// The picture for a command of an original plug-in: one of CTnext's own symbols where
/// it has one that fits (the original's pictures are its maker's and are not taken
/// over), and whether it is drawn in white. Empty for none.
fn symbol(raw: &str, name: &str) -> (String, bool) {
    let command = raw.strip_prefix("$FinalCutPro___").map(|c| c.strip_prefix("Shortcuts___").unwrap_or(c));
    let capture_one = raw.strip_prefix("$CaptureOne___").and_then(crate::symbols::capture_one);
    // (a command we know, else what the control is called: "Play/Pause")
    match command.and_then(crate::symbols::final_cut).or(capture_one).or_else(|| crate::symbols::by_name(name)) {
        Some(name) => (format!("tabler:{name}"), true),
        None => (String::new(), false),
    }
}

/// A name to read for a command that has none of its own: its last part, in words.
/// "$FinalCutPro___Shortcuts___CopyAttributes" -> "Copy Attributes".
fn words(raw: &str) -> String {
    if let Some(name) = raw.strip_prefix("$PremierePro___Commands___").and_then(premiere_name) {
        return name;
    }
    let last = raw.rsplit("___").next().unwrap_or(raw).trim_start_matches(['$', '@', '#']);
    let last = last.rsplit(['.', '/']).next().unwrap_or(last);
    // A code instead of a name (the long number some plug-ins give a command, or a part
    // the file refers to but does not hold) says nothing in pieces: no name then.
    let bare: String = last.chars().filter(|c| !"-_{} ".contains(*c)).collect();
    if bare.len() >= 12 && bare.chars().all(|c| c.is_ascii_hexdigit()) {
        return String::new();
    }
    let mut out = String::new();
    let mut before = ' ';
    for c in last.chars().take(60) {
        let c = if c == '-' || c == '_' { ' ' } else { c };
        if (c.is_uppercase() && before.is_lowercase()) || (c.is_ascii_digit() && before.is_alphabetic()) {
            out.push(' ');
        }
        if !(c == ' ' && out.ends_with(' ')) {
            out.push(c);
        }
        before = c;
    }
    out.trim().to_string()
}

impl Source<'_> {
    fn position(list: &[&Part], id: &str) -> Option<usize> {
        if id.is_empty() { None } else { list.iter().position(|p| string(&p.raw, "name") == id) }
    }

    /// The first key page of a workspace.
    fn workspace_page(&self, id: &str) -> Option<usize> {
        let ws = self.workspaces.get(Self::position(&self.workspaces, id)?)?;
        Self::position(&self.touches, ws.raw["touchPageNames"][0].as_str()?)
    }

    /// The group of a page: the name of the workspace that lists it under `list` (with
    /// its mode in front when the profile has several modes). Empty for a page of none.
    fn group_of(&self, page: &Part, list: &str, with_mode: bool) -> String {
        let id = string(&page.raw, "name");
        let Some(ws) = self.workspaces.iter().find(|w| w.raw[list].as_array().is_some_and(|ids| ids.iter().any(|v| v.as_str() == Some(id)))) else {
            return String::new();
        };
        let name = ws.name.replace("\\n", " ");
        // (a workspace without a name is still a group of its own)
        let name = if name.trim().is_empty() { string(&ws.raw, "name").to_string() } else { name };
        let name = if with_mode { format!("{} · {name}", ws.mode) } else { name };
        name.chars().take(60).collect()
    }

    /// A key of the profile's own as an action (see `key_action`), with one thing more:
    /// the original software put a shortcut set of its own in Final Cut, and the
    /// profile's own keys are keys of that set (Command-Shift-P: volume up). In another
    /// set those keys do nothing or something else. The profile says what it meant by
    /// such a key, in the names of its own actions ("Raise Volume 1db"): where that is
    /// a command of the app whose key is known, that key is pressed instead.
    fn own_key(&self, spec: &str) -> Option<Action> {
        let action = key_action(spec)?;
        let Action::Shortcut { keys } = &action else { return Some(action) };
        let meant = self.own.iter().take(1000).find_map(|o| {
            let theirs = o.raw["actionParameters"]["parameters"]["keyboardKey"].as_str()?;
            let command = OWN_NAMES.iter().find(|(name, _)| o.name.trim().eq_ignore_ascii_case(name))?.1;
            (shortcut(theirs).as_ref() == Some(keys)).then_some(command)
        });
        let known = meant.and_then(|command| (self.app_keys)(&format!("$FinalCutPro___Shortcuts___{command}"), None));
        Some(known.map_or(action, |keys| Action::Shortcut { keys }))
    }

    /// The workspace a key page belongs to.
    fn workspace_of(&self, touch: &Part) -> Option<&Part> {
        let id = string(&touch.raw, "name");
        self.workspaces.iter().find(|w| w.raw["touchPageNames"].as_array().is_some_and(|ids| ids.iter().any(|v| v.as_str() == Some(id)))).copied()
    }

    /// What an original command becomes. `direction`: turning left (-1) or right (1);
    /// None for a press.
    fn command(&self, raw: &str, direction: Option<i32>, depth: usize) -> Action {
        let unavailable = || Action::Unavailable { command: raw.chars().take(200).collect() };
        // (a profile made to take for ever: what is left of it comes in by name)
        let Some(left) = self.work.get().checked_sub(1) else { return unavailable() };
        self.work.set(left);
        if direction.is_none()
            && let Some(a) = context_free(raw)
        {
            return a;
        }
        let Some(rest) = generic(raw) else {
            return if raw.is_empty() { Action::None } else { self.app_command(raw, direction).unwrap_or_else(unavailable) };
        };
        let (kind, argument) = rest.split_once("___").unwrap_or((rest, ""));
        // "Main|<workspace>|<page>": the last part is what is meant
        let target = argument.rsplit('|').next().unwrap_or("");
        if kind == "@MacroAdjustment" {
            // a dial of the profile's own: its steps for this turn, or its reset for a press
            let side = match direction.map(i32::signum) {
                Some(d) if d < 0 => "actionsLeft",
                Some(_) => "actionsRight",
                None => "actionsReset",
            };
            let Some(turn) = self.turns.iter().find(|t| !argument.is_empty() && string(&t.raw, "name") == argument) else { return unavailable() };
            // a dial the original profiles are known to have, by its name: the two
            // commands of the app it stands for, when their keys are known (its own
            // keys are those of the original's shortcut set: see `own_key`)
            let meant = OWN_DIALS
                .iter()
                .find(|(name, _, _)| turn.name.trim().eq_ignore_ascii_case(name))
                .zip(direction)
                .and_then(|((_, left, right), d)| (self.app_keys)(&format!("$FinalCutPro___Shortcuts___{}", if d < 0 { left } else { right }), None));
            return match meant {
                Some(keys) => Action::Shortcut { keys },
                None => self.steps_of(turn, side, depth),
            };
        }
        if let Some(d) = direction {
            let d = d.signum();
            return match kind {
                "" | "@None" => Action::None,
                "@MouseWheel" => Action::Scroll { dx: 0, dy: -3 * d },
                "@MouseDragAndDropHorizontally" => Action::Mouse { dx: 2 * d, dy: 0, drag: true },
                "@MouseDragAndDropVertically" => Action::Mouse { dx: 0, dy: 2 * d, drag: true },
                _ => unavailable(),
            };
        }
        let made = match kind {
            "" | "@None" => Some(Action::None),
            "@ChangeTouchPage" => Self::position(&self.touches, target).map(|page| Action::GotoPage { page }),
            "@ChangeEncoderPage" => Self::position(&self.knobs, target).map(|page| Action::GotoKnobPage { page }),
            "@ChangeWheelPage" => Self::position(&self.wheels, target).map(|page| Action::GotoWheelPage { page }),
            "@ChangeWorkspace" => self.workspace_page(target).map(|page| Action::GotoPage { page }),
            "@NextTouchPage" => Some(Action::NextPage),
            "@GoBack" => Some(Action::Back),
            "@Sleep" => argument.parse::<u32>().ok().map(|ms| Action::Wait { ms: ms.min(MAX_WAIT_MS) }),
            "@TypeText" => (!argument.is_empty()).then(|| Action::Text { text: argument.chars().take(2000).collect() }),
            "@KeyboardShortcut" => shortcut(argument)
                .map(|keys| Action::Shortcut { keys })
                .or_else(|| crate::lrc_layout::lone_modifier(argument).map(|key| Action::HoldKey { key: key.into() })),
            "@KeyboardModifier" => {
                let key = match argument {
                    "AltLeft" | "AltRight" => Some("alt"),
                    "ShiftLeft" | "ShiftRight" => Some("shift"),
                    "ControlLeft" | "ControlRight" => Some("ctrl"),
                    "MetaLeft" | "MetaRight" => Some("cmd"),
                    _ => None,
                };
                key.map(|key| Action::HoldKey { key: key.into() })
            }
            "@ButtonClock" => Some(Action::Info { what: "time".into() }),
            "Loupedeck.GenericPlugin.DateTimeDynamicAction" => {
                let what = match argument {
                    "Date" => Some("date"),
                    "MoonPhase" => Some("moon"),
                    "WeekNumber" => Some("week"),
                    _ => None,
                };
                what.map(|what| Action::Info { what: what.into() })
            }
            "@Macro" => self.macros.iter().find(|m| string(&m.raw, "name") == argument).map(|m| self.macro_steps(m, depth)),
            "@ProfileAction" => self.own.iter().find(|o| !argument.is_empty() && string(&o.raw, "name").ends_with(argument)).and_then(|o| {
                let spec = o.raw["actionParameters"]["parameters"]["keyboardKey"].as_str()?;
                self.own_key(spec).or_else(|| crate::lrc_layout::lone_modifier(spec).map(|key| Action::HoldKey { key: key.into() }))
            }),
            _ => None,
        };
        made.unwrap_or_else(unavailable)
    }

    /// The commands of the plug-ins whose meaning is certain: the Mac's own volume,
    /// brightness and media keys, and the app's commands whose key is known.
    fn app_command(&self, raw: &str, direction: Option<i32>) -> Option<Action> {
        match (raw, direction) {
            ("$DefaultMac___Volume", Some(d)) => Some(Action::Volume { step: 2 * d.signum() }),
            // the Mac's own screen (the owner: "is de helderheid van het Mac-scherm geweest"),
            // not the console's
            ("$DefaultMac___Brightness", Some(d)) => Some(Action::System { function: if d > 0 { "brightness_up" } else { "brightness_down" }.into() }),
            ("$DefaultMac___VolumeMute", None) => Some(Action::Mute),
            ("$DefaultMac___MediaPlayPause", None) => Some(Action::Media { command: "playpause".into() }),
            ("$DefaultMac___Finder", None) => Some(Action::OpenApp { name: "Finder".into(), front_only: false }),
            // The original profile puts a "reset" on the press of its nudge dials, but its
            // plug-in has no reset for those: nudging has nothing to go back to. An empty
            // press says that; an amber one would ask for a shortcut that cannot exist.
            ("$FinalCutPro___ResetNudgeHorizontally" | "$FinalCutPro___ResetNudgeVertically", None) => Some(Action::None),
            // The plug-in's "Select Edit" dial: to the next or previous edit, and select it
            // there (Final Cut has no single command for that; this is CTnext's reading of
            // the name, the original's own steps are not known).
            ("$FinalCutPro___SelectNextEdit", Some(d)) => {
                let go = if d < 0 { "$FinalCutPro___Shortcuts___PreviousEdit" } else { "$FinalCutPro___Shortcuts___NextEdit" };
                let steps = [go, "$FinalCutPro___Shortcuts___SelectLeftEdge"].map(|raw| (self.app_keys)(raw, None).map(|keys| Action::Shortcut { keys }));
                steps.into_iter().collect::<Option<Vec<_>>>().map(|steps| Action::Sequence { steps })
            }
            // The plug-in's "Select Clip" dial: to the next or previous clip, and select
            // the clip under the playhead (CTnext's reading of the name, as above).
            ("$FinalCutPro___SelectClip", Some(d)) => {
                let go = if d < 0 { "$FinalCutPro___Shortcuts___PreviousClip" } else { "$FinalCutPro___Shortcuts___NextClip" };
                let steps = [go, "$FinalCutPro___Shortcuts___SelectClipAtPlayhead"].map(|raw| (self.app_keys)(raw, None).map(|keys| Action::Shortcut { keys }));
                steps.into_iter().collect::<Option<Vec<_>>>().map(|steps| Action::Sequence { steps })
            }
            _ => crate::finalcut::from_original(raw, direction)
                .or_else(|| crate::premiere_link::from_original(raw, direction))
                .or_else(|| (self.app_keys)(raw, direction.map(i32::signum)).map(|keys| Action::Shortcut { keys })),
        }
    }

    /// A macro of the original as several actions after each other. Macros it calls are
    /// laid out in it; one that has nothing left is no action at all.
    fn macro_steps(&self, m: &Part, depth: usize) -> Action {
        self.steps_of(m, "actions", depth)
    }

    /// One list of steps of a macro or of a dial of the profile's own (`list`: which).
    fn steps_of(&self, m: &Part, list: &str, depth: usize) -> Action {
        if depth >= MAX_DEPTH {
            return Action::Unavailable { command: m.name.chars().take(200).collect() };
        }
        // looked into, not copied, and only as far as a macro can have steps: a file with
        // a huge list must not make every step of every macro slow
        let all = m.raw["actionEditorCommands"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let inline = &all[..all.len().min(MAX_INLINE)];
        let mut steps = Vec::new();
        for a in m.raw[list].as_array().into_iter().flatten().filter_map(|a| a.as_str()).take(MAX_STEPS) {
            let own_key = inline.iter().find(|c| string(c, "name") == a).and_then(|c| self.own_key(c["actionParameters"]["keyboardKey"].as_str()?));
            // A step of a dial's turn that is itself something to turn (the mouse wheel:
            // "Zoom In/Out" is scrolling) goes the way the dial is turned; any other
            // step is a press.
            let way = match list {
                "actionsLeft" => Some(-1),
                "actionsRight" => Some(1),
                _ => None,
            };
            let step = own_key.unwrap_or_else(|| match (self.command(a, None, depth + 1), way) {
                (pressed, Some(way)) if open(&pressed) => match self.command(a, Some(way), depth + 1) {
                    turned if open(&turned) => pressed,
                    turned => turned,
                },
                (pressed, _) => pressed,
            });
            match step {
                Action::None => {}
                Action::Sequence { steps: inner } => steps.extend(inner),
                step => steps.push(step),
            }
            if steps.len() >= MAX_STEPS {
                steps.truncate(MAX_STEPS);
                break;
            }
        }
        match steps.len() {
            0 => Action::None,
            1 => steps.remove(0),
            _ => Action::Sequence { steps },
        }
    }

    /// The name to show for a command.
    fn title(&self, raw: &str) -> String {
        let Some(rest) = generic(raw) else { return words(raw) };
        let (kind, argument) = rest.split_once("___").unwrap_or((rest, ""));
        let target = argument.rsplit('|').next().unwrap_or("");
        let named = |list: &[&Part], id: &str| Self::position(list, id).and_then(|i| list.get(i)).map(|p| p.name.replace("\\n", " "));
        let name = match kind {
            "" | "@None" => Some(String::new()),
            "@ChangeTouchPage" => named(&self.touches, target),
            "@ChangeEncoderPage" => named(&self.knobs, target),
            "@ChangeWheelPage" => named(&self.wheels, target),
            "@ChangeWorkspace" => named(&self.workspaces, target),
            "@Macro" => named(&self.macros, argument),
            "@MacroAdjustment" => named(&self.turns, argument),
            "@ProfileAction" => {
                self.own.iter().find(|o| !argument.is_empty() && string(&o.raw, "name").ends_with(argument)).map(|o| o.name.replace("\\n", " "))
            }
            "@TypeText" => Some(argument.chars().take(16).collect()),
            "@KeyboardShortcut" => shortcut(argument).or_else(|| crate::lrc_layout::lone_modifier(argument).map(str::to_string)),
            "@MouseWheel" => Some(t!("Scroll").into()),
            "@MouseDragAndDropHorizontally" => Some(t!("Slide sideways").into()),
            "@MouseDragAndDropVertically" => Some(t!("Slide up and down").into()),
            "@GoBack" => Some(t!("Back").into()),
            "@ButtonClock" | "Loupedeck.GenericPlugin.DateTimeDynamicAction" => Some(String::new()),
            _ => None,
        };
        name.unwrap_or_else(|| words(raw))
    }

    fn key(&self, press: &str, fn_press: &str, color: [u8; 3]) -> KeyBinding {
        let action = self.command(press, None, 0);
        let fn_action = match self.command(fn_press, None, 0) {
            // (an Fn action that cannot run would only be in the way: it is not shown on the key)
            a if open(&a) => Action::None,
            a => a,
        };
        let label = self.title(press);
        let (icon, icon_tint) = symbol(press, &label);
        let key = KeyBinding { label, color: if open(&action) { UNAVAILABLE } else { color }, action, fn_action, icon, icon_tint, ..Default::default() };
        // The picture the person put on the key themselves, when the file holds one: it
        // is the whole key (its name is drawn in it). Named here; `store_pictures`
        // puts the picture itself in place.
        // The look they made for it in the original's own editor goes first: its colour,
        // its drawing (in the key's ink, like a symbol) and the text they typed. A
        // command that cannot run yet keeps the colour that says so.
        if let Some(look) = self.designs.get(&press.to_lowercase()) {
            let mut key = key;
            if key.color != UNAVAILABLE {
                // (filled: the colour as they chose it, not a dark shade of it)
                key.color = look.color;
                key.style = crate::config::KeyStyle::Filled;
            }
            if look.drawing {
                key.icon = format!("{PICTURE}{}", crate::lp5::design_picture(&press.to_lowercase()));
                key.icon_tint = true;
            }
            if let Some(text) = &look.text {
                key.label = text.clone();
            }
            return key;
        }
        match self.pictures.contains_key(&press.to_lowercase()) {
            true => KeyBinding { icon: format!("{PICTURE}{}", press.to_lowercase()), icon_tint: false, style: crate::config::KeyStyle::IconOnly, ..key },
            false => key,
        }
    }

    fn knob(&self, turn: &str, press: &str) -> KnobBinding {
        let label = if turn.is_empty() { self.title(press) } else { self.title(turn) };
        let (icon, icon_tint) = symbol(if turn.is_empty() { press } else { turn }, &label);
        // the look they made for the dial themselves (see `key`)
        let own = if turn.is_empty() { press } else { turn }.to_lowercase();
        let look = self.designs.get(&own);
        let (label, icon, icon_tint) = match look {
            Some(l) => (
                l.text.clone().unwrap_or(label),
                if l.drawing { format!("{PICTURE}{}", crate::lp5::design_picture(&own)) } else { icon },
                l.drawing || icon_tint,
            ),
            None => (label, icon, icon_tint),
        };
        KnobBinding {
            color: look.map_or([0, 0, 0], |l| l.color),
            label,
            left: self.command(turn, Some(-1), 0),
            right: self.command(turn, Some(1), 0),
            // the volume dial without a press of its own (on the HOME page of the Final Cut
            // profile for the CT): pressing puts the volume back to 0 dB, as on the
            // Audio page, where the original says so
            press: if press.is_empty() && turn == "$FinalCutPro___AdjustVolume" {
                Action::FinalCut { control: "volume_reset".into(), step: 0 }
            } else {
                self.command(press, None, 0)
            },
            icon,
            icon_tint,
            ..KnobBinding::default()
        }
    }

    fn wheel_page(&self, w: &Part) -> WheelPage {
        let template = string(&w.raw, "templateName");
        let layout = match template {
            "WheelToolGeneric2x1Vertical" => WheelLayout::Halves,
            "WheelToolGeneric3x1Horizontal" | "WheelToolGeneric3x1Vertical" => WheelLayout::Thirds,
            "WheelToolGeneric2x2" => WheelLayout::Grid,
            "WheelToolGeneric2x2Cross" => WheelLayout::Cross,
            "WheelToolAnalogClock" => WheelLayout::Clock,
            "WheelToolBasicInfo" => WheelLayout::Info,
            _ if colour_wheel(template).is_some() => WheelLayout::Colour,
            // a list, and the plug-in's own wheels (a shuttle): a plain page
            _ => WheelLayout::List,
        };
        let params = &w.raw["parameters"];
        let items = if template.starts_with("WheelToolGeneric") {
            string(params, "actions")
                .split(',')
                .filter(|a| !a.is_empty())
                .take(MAX_WHEEL_ITEMS)
                .map(|a| {
                    let mut item = self.knob(a, "");
                    // not something to turn: an area to tap
                    if open(&item.left) || open(&item.right) {
                        item.left = Action::None;
                        item.right = Action::None;
                        item.press = self.command(a, None, 0);
                    } else if crate::premiere::is_dial(a) {
                        // a dial for going through the film: a tap on its area, once
                        // chosen, plays or stops
                        item.press = Some(self.command(a, None, 0)).filter(|p| !open(p)).unwrap_or(Action::None);
                    }
                    item
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut turn = self.knob(string(params, "adjustment"), "");
        if open(&turn.left) || open(&turn.right) {
            // (the wheel itself has no place to show an amber name: left for the person to set)
            turn = KnobBinding::default();
        }
        // The plug-ins' own wheels for moving through a film have no actions in the file.
        // With the app's keys known they get the app's own commands: the page the
        // profile calls a jog wheel steps a frame at a time and its press plays or
        // pauses; the app's shuttle plays backward or forward, faster with every click
        // (as its J and L keys do), and its press stops.
        let moving = match template {
            "WheelToolShuttle" => Some(["JumpToPreviousFrame", "JumpToNextFrame", "PlayPause"]),
            "FinalCutPro___WheelToolShuttle" => Some(["JogBackward", "JogForward", "Stop"]),
            _ => None,
        };
        if let Some(commands) = moving {
            let key = |command: &str| (self.app_keys)(&format!("$FinalCutPro___Shortcuts___{command}"), None).map(|keys| Action::Shortcut { keys });
            if let [Some(left), Some(right), Some(press)] = commands.map(key) {
                turn = KnobBinding { left, right, press, ..Default::default() };
            }
        }
        // The plug-in's colour wheels: a finger on the screen pushes the colour (that is
        // the layout itself); turning is that wheel's saturation, pressing takes its
        // colour out again.
        let which = colour_wheel(template);
        if let Some(wheel) = which {
            let name = ["global", "shadows", "midtones", "highlights"][wheel];
            let to = |control: String, step: i32| Action::FinalCut { control, step };
            turn = KnobBinding {
                left: to(format!("{name}_saturation"), -1),
                right: to(format!("{name}_saturation"), 1),
                press: to(format!("{name}_red"), 0),
                ..Default::default()
            };
        }
        let group = self.group_of(w, "wheelPageNames", false);
        WheelPage { name: w.name.replace("\\n", " "), layout, items, turn, colour_wheel: which.unwrap_or(0) as u8, group, ..Default::default() }
    }
}

/// Which of Final Cut Pro's colour wheels a wheel page of the original plug-in is (0
/// global … 3 highlights); None for another kind of page.
fn colour_wheel(template: &str) -> Option<usize> {
    let which = template.strip_prefix("FinalCutPro___").unwrap_or(template).strip_prefix("WheelToolColorWheel")?;
    ["Master", "Shadows", "Midtones", "Highlights"].iter().position(|w| *w == which)
}

/// The most commands worked out for one profile (see `Source::work`): the largest
/// original profile on record (Lightroom Classic for the CT) needs about 3,000.
const MAX_WORK: usize = 300_000;

/// What a key the person put on a control does: a shortcut, or one of the Mac's own sound
/// keys (which are no shortcut: they are the Mac's volume).
fn key_action(spec: &str) -> Option<Action> {
    match spec.split("___").next().unwrap_or("") {
        "VolumeUp" => Some(Action::Volume { step: 2 }),
        "VolumeDown" => Some(Action::Volume { step: -2 }),
        "VolumeMute" => Some(Action::Mute),
        _ => shortcut(spec).map(|keys| Action::Shortcut { keys }),
    }
}

/// Premiere Pro by its fixed macOS name (com.adobe.PremierePro.25, .26 …): its shown
/// name changes every year ("Adobe Premiere Pro CC", "… 2025"), so an original
/// profile's name for it does not fit the Premiere that runs now.
pub const PREMIERE: &str = "bundle:com.adobe.PremierePro|Adobe Premiere Pro";

/// A profile's "for app" that is Premiere Pro by a bare name, as an import before
/// 0.45.7 wrote it from the original file: Premiere by its fixed name. A path (an app
/// picked from the list) or any other name stays as it is.
pub fn premiere_by_name(app: &str) -> Option<&'static str> {
    let a = app.trim();
    (!a.contains('/') && !a.starts_with("bundle:") && a.to_lowercase().starts_with("adobe premiere pro")).then_some(PREMIERE)
}

/// The app a profile of this plug-in is for, as a profile's "for app" value. The
/// original only names its own plug-in, so the apps CTnext knows are listed here; for
/// another app its name is the best guess (the person sees it in Profile settings).
fn app_of(original: &Original) -> String {
    match original.plugin.as_str() {
        "FinalCutPro" => "bundle:com.apple.FinalCut|Final Cut Pro".into(),
        "Photoshop" => "bundle:com.adobe.Photoshop|Adobe Photoshop".into(),
        "PremierePro" => PREMIERE.into(),
        // the profile for everything without one of its own
        "DefaultMac" | "DefaultWin" => String::new(),
        // A profile for an app the original had no plug-in for (DaVinci Resolve: only
        // shortcuts): the file names the app. It came in as a second profile for all
        // apps before. By its fixed name when the file has it, which fits every version.
        _ if !original.bundle.is_empty() && !original.app.trim().is_empty() => format!("bundle:{}|{}", original.bundle, original.app.trim()),
        _ => original.app.clone(),
    }
}

/// A key of a Final Cut profile that opens the colour inspector (`colour` is that
/// shortcut) and goes to a page for one kind of correction: it makes Final Cut show
/// that correction too. The original only changed the pages of the console, so the
/// press seemed to do nothing in Final Cut, and the first turn of a dial had to switch.
/// The kind is the one most dials of the page it goes to are on; without such dials,
/// the one kind of correction the key page it goes to can add. No clear kind: none.
fn show_corrections(profile: &mut Profile, colour: &str) {
    let on_dials = |page: usize| -> Option<usize> {
        let knobs = &profile.knob_pages.get(page)?.knobs;
        let mut count = BTreeMap::new();
        for action in knobs.iter().map(|k| &k.right) {
            if let Action::FinalCut { control, .. } = action
                && let Some(place) =
                    crate::finalcut::place(control).filter(|p| !matches!(p, crate::finalcut::Place::Video { .. } | crate::finalcut::Place::Volume { .. }))
                && !crate::finalcut::is_command(control)
            {
                *count.entry(place.kind()).or_insert(0usize) += 1;
            }
        }
        // (a page of wheel dials with one dial of another correction is a wheels page)
        let most = count.values().copied().max()?;
        let mut kinds = count.iter().filter(|(_, n)| **n == most).map(|(kind, _)| *kind);
        kinds.next().filter(|_| kinds.next().is_none())
    };
    let on_keys = |page: usize| -> Option<usize> {
        let mut kinds = profile.pages.get(page)?.keys.iter().filter_map(|k| match &k.action {
            Action::FinalCut { control, .. } if control.starts_with("add_") => crate::finalcut::place(control).map(|p| p.kind()),
            _ => None,
        });
        let first = kinds.next()?;
        kinds.all(|k| k == first).then_some(first)
    };
    let mut found = Vec::new();
    for (p, page) in profile.pages.iter().enumerate() {
        for (k, key) in page.keys.iter().enumerate() {
            let Action::Sequence { steps } = &key.action else { continue };
            let Some(at) = steps.iter().position(|s| matches!(s, Action::Shortcut { keys } if keys == colour)) else { continue };
            if steps.iter().any(|s| matches!(s, Action::FinalCut { .. })) {
                continue;
            }
            let dials = steps.iter().rev().find_map(|s| if let Action::GotoKnobPage { page } = s { Some(*page) } else { None });
            let keys = steps.iter().rev().find_map(|s| if let Action::GotoPage { page } = s { Some(*page) } else { None });
            let kind = dials.and_then(on_dials).or_else(|| keys.and_then(on_keys));
            if let Some(control) = kind.and_then(crate::finalcut::show_control) {
                found.push((p, k, at + 1, control));
            }
        }
    }
    for (p, k, at, control) in found {
        if let Action::Sequence { steps } = &mut profile.pages[p].keys[k].action {
            steps.insert(at, Action::FinalCut { control: control.into(), step: 0 });
        }
    }
}

/// Dials for Final Cut's colour board. In the original a key to the colour board leads
/// to dials that drag the mouse: you had to hold the pointer over a puck. CTnext can
/// turn the pucks themselves, so such a key gets three pages of dials of its own, one
/// per tab of the board (colour, saturation, exposure), each with the four pucks; the
/// keys that switch the board's tab (`tabs`: their shortcuts) switch the dials along.
/// Only where the key's dials did nothing in Final Cut, and only once.
fn board_dials(profile: &mut Profile, tabs: &[Option<String>; 3]) {
    const PAGES: [(&str, &str); 3] = [("Board Color", "color"), ("Board Saturation", "saturation"), ("Board Exposure", "exposure")];
    const PUCKS: [(&str, &str); 4] = [("Global", "global"), ("Shadows", "shadows"), ("Midtones", "midtones"), ("Highlights", "highlights")];
    if profile.knob_pages.iter().any(|p| p.name == PAGES[0].0) || profile.knob_pages.len() + PAGES.len() > MAX_PAGES {
        return;
    }
    let plain = |page: usize| profile.knob_pages.get(page).is_some_and(|p| !p.knobs.iter().any(|k| matches!(k.right, Action::FinalCut { .. })));
    // the keys that show the board and then go to dials that are not Final Cut's
    let mut keys = Vec::new();
    for (p, page) in profile.pages.iter().enumerate() {
        for (k, key) in page.keys.iter().enumerate() {
            let Action::Sequence { steps } = &key.action else { continue };
            let shows = steps.iter().any(|s| matches!(s, Action::FinalCut { control, .. } if control == "show_board"));
            let dials = steps.iter().position(|s| matches!(s, Action::GotoKnobPage { page } if plain(*page)));
            if let (true, Some(step)) = (shows, dials) {
                let to = steps.iter().rev().find_map(|s| if let Action::GotoPage { page } = s { Some(*page) } else { None });
                keys.push((p, k, step, to));
            }
        }
    }
    let Some((_, _, step, _)) = keys.first().copied() else { return };
    // (in the group of the dials they take the place of)
    let group = match &profile.pages[keys[0].0].keys[keys[0].1].action {
        Action::Sequence { steps } => match steps.get(step) {
            Some(Action::GotoKnobPage { page }) => profile.knob_pages.get(*page).map(|p| p.group.clone()).unwrap_or_default(),
            _ => String::new(),
        },
        _ => String::new(),
    };
    let first = profile.knob_pages.len();
    for (name, tab) in PAGES {
        let mut page = Page::empty(name, PALETTE[1]);
        page.group = group.clone();
        for (k, (label, puck)) in PUCKS.iter().enumerate() {
            let control = format!("board_{tab}_{puck}");
            page.knobs[k] = KnobBinding {
                label: (*label).into(),
                left: Action::FinalCut { control: control.clone(), step: -1 },
                right: Action::FinalCut { control: control.clone(), step: 1 },
                press: Action::FinalCut { control, step: 0 },
                ..Default::default()
            };
        }
        if tab == "color" {
            // (the colour tab has a second thing to turn per puck: the two dials left
            // over are the angle of the whole picture's puck and of the midtones)
            for (k, (label, puck)) in [(4, ("Global angle", "global")), (5, ("Midtones angle", "midtones"))] {
                let control = format!("board_angle_{puck}");
                page.knobs[k] = KnobBinding {
                    label: label.into(),
                    left: Action::FinalCut { control: control.clone(), step: -1 },
                    right: Action::FinalCut { control: control.clone(), step: 1 },
                    press: Action::FinalCut { control, step: 0 },
                    ..Default::default()
                };
            }
        }
        profile.knob_pages.push(page);
    }
    let mut board_pages = std::collections::BTreeSet::new();
    for (p, k, step, to) in keys {
        if let Action::Sequence { steps } = &mut profile.pages[p].keys[k].action {
            steps[step] = Action::GotoKnobPage { page: first };
        }
        board_pages.extend(to);
    }
    // on the key pages those keys lead to: a key that switches the board's tab brings
    // the dials of that tab
    for page in board_pages {
        let Some(page) = profile.pages.get_mut(page) else { continue };
        for key in &mut page.keys {
            let tab = match &key.action {
                Action::Shortcut { keys } => tabs.iter().position(|t| t.as_ref() == Some(keys)),
                _ => None,
            };
            if let Some(tab) = tab {
                key.action = Action::Sequence { steps: vec![key.action.clone(), Action::GotoKnobPage { page: first + tab }] };
            }
        }
    }
}

/// A key that brings the dials of one colour wheel ("Wheels Shadows") also puts that
/// colour wheel on the wheel's screen. In the original the wheel page was changed by
/// hand; without this the wheel pages of the shadows, midtones and highlights could
/// not be reached at all.
fn wheels_for_dials(profile: &mut Profile) {
    const RANGES: [&str; 4] = ["global_", "shadows_", "midtones_", "highlights_"];
    let wheel_of = |page: usize| -> Option<usize> {
        let mut count = [0usize; 4];
        for knob in &profile.knob_pages.get(page)?.knobs {
            if let Action::FinalCut { control, .. } = &knob.right
                && let Some(range) = RANGES.iter().position(|r| control.starts_with(r))
            {
                count[range] += 1;
            }
        }
        let most = *count.iter().max()?;
        let mut ranges = (0..4).filter(|r| most > 0 && count[*r] == most);
        let range = ranges.next().filter(|_| ranges.next().is_none())?;
        profile.wheel_pages.iter().position(|w| w.layout == WheelLayout::Colour && usize::from(w.colour_wheel) == range)
    };
    let mut found = Vec::new();
    for (p, page) in profile.pages.iter().enumerate() {
        for (k, key) in page.keys.iter().enumerate() {
            let Action::Sequence { steps } = &key.action else { continue };
            if !steps.iter().any(|s| matches!(s, Action::FinalCut { control, .. } if control == "show_wheels"))
                || steps.iter().any(|s| matches!(s, Action::GotoWheelPage { .. }))
            {
                continue;
            }
            let dials = steps.iter().rev().find_map(|s| if let Action::GotoKnobPage { page } = s { Some(*page) } else { None });
            if let Some(wheel) = dials.and_then(wheel_of) {
                found.push((p, k, wheel));
            }
        }
    }
    for (p, k, wheel) in found {
        if let Action::Sequence { steps } = &mut profile.pages[p].keys[k].action {
            steps.push(Action::GotoWheelPage { page: wheel });
        }
    }
}

/// A wheel for DaVinci Resolve with three ways of turning, as Resolve's own editing
/// keyboard has them: jog (a frame at a time), shuttle (play backward or forward, faster
/// with every click) and scroll (a second at a time). Tap an area to choose the way;
/// the fourth area plays and stops. Resolve's standard keys do it. Every workspace
/// whose wheel steps through frames gets this page after that one, so a swipe over the
/// wheel's screen reaches it. Only for a Resolve profile, and only once.
fn resolve_wheels(profile: &mut Profile) {
    const NAME: &str = "Jog / Shuttle / Scroll";
    if !profile.app.to_lowercase().contains("davinciresolve") || profile.wheel_pages.iter().any(|w| w.name == NAME) {
        return;
    }
    let key = |keys: &str| Action::Shortcut { keys: keys.into() };
    let pictured = |label: &str| crate::symbols::by_name(label).map(|s| format!("tabler:{s}")).unwrap_or_default();
    let area = |label: &str, left: &str, right: &str| KnobBinding {
        label: label.into(),
        left: key(left),
        right: key(right),
        icon: pictured(label),
        icon_tint: true,
        ..Default::default()
    };
    let steps_frames = |w: &WheelPage| w.turn.left == key("left") && w.turn.right == key("right");
    let mut done = std::collections::BTreeSet::new();
    let mut at = 0;
    while at < profile.wheel_pages.len() && profile.wheel_pages.len() < MAX_PAGES {
        let page = &profile.wheel_pages[at];
        if !steps_frames(page) || page.name == NAME || !done.insert(page.group.clone()) {
            at += 1;
            continue;
        }
        let new = WheelPage {
            name: NAME.into(),
            layout: WheelLayout::Cross,
            // (top, right, bottom, left)
            items: vec![
                area("Jog", "left", "right"),
                area("Scroll", "shift+left", "shift+right"),
                KnobBinding { label: "Play / Stop".into(), press: key("space"), icon: pictured("Play"), icon_tint: true, ..Default::default() },
                area("Shuttle", "j", "l"),
            ],
            turn: KnobBinding { left: key("left"), right: key("right"), press: key("space"), ..Default::default() },
            group: page.group.clone(),
            ..Default::default()
        };
        insert_wheel_page(profile, at + 1, new);
        at += 2;
    }
}

/// Dials and a wheel for DaVinci Resolve's colour controls. An original Resolve profile
/// has dials that drag the mouse on its colour pages: the pointer had to be put on a
/// control by hand first. CTnext turns Resolve's primaries itself (`Action::Resolve`),
/// so the workspace of those pages gets five pages of dials and a wheel page for them,
/// and its key pages start with those. The original pages stay (a swipe reaches them).
/// Only for a Resolve profile, and only once.
fn resolve_colour(profile: &mut Profile) {
    const PAGES: [(&str, [(&str, &str); 6]); 5] = [
        ("Primaries", [("Temp", "temp"), ("Tint", "tint"), ("Contrast", "contrast"), ("Saturation", "saturation"), ("Hue", "hue"), ("Pivot", "pivot")]),
        (
            "Lift",
            [("Lift", "lift_y"), ("Lift R", "lift_r"), ("Lift G", "lift_g"), ("Lift B", "lift_b"), ("Shadows", "shadows"), ("Color Boost", "color_boost")],
        ),
        (
            "Gamma",
            [
                ("Gamma", "gamma_y"),
                ("Gamma R", "gamma_r"),
                ("Gamma G", "gamma_g"),
                ("Gamma B", "gamma_b"),
                ("Mid/Detail", "mid_detail"),
                ("Lum Mix", "lum_mix"),
            ],
        ),
        ("Gain", [("Gain", "gain_y"), ("Gain R", "gain_r"), ("Gain G", "gain_g"), ("Gain B", "gain_b"), ("Highlights", "highlights"), ("", "")]),
        ("Offset", [("Offset R", "offset_r"), ("Offset G", "offset_g"), ("Offset B", "offset_b"), ("", ""), ("", ""), ("", "")]),
    ];
    const WHEEL: &str = "Lift / Gamma / Gain";
    if !profile.app.to_lowercase().contains("davinciresolve") || profile.knob_pages.iter().any(|p| p.name == PAGES[0].0) {
        return;
    }
    let drags = |a: &Action| matches!(a, Action::Mouse { drag: true, .. });
    // the workspace whose dials drag the mouse
    let Some(old_dials) = profile.knob_pages.iter().position(|p| p.knobs.iter().any(|k| drags(&k.right))) else { return };
    if profile.knob_pages.len() + PAGES.len() > MAX_PAGES || profile.wheel_pages.len() >= MAX_PAGES {
        return;
    }
    let group = profile.knob_pages[old_dials].group.clone();
    let dial = |label: &str, control: &str| KnobBinding {
        label: label.into(),
        left: Action::Resolve { control: control.into(), step: -1 },
        right: Action::Resolve { control: control.into(), step: 1 },
        press: Action::Resolve { control: control.into(), step: 0 },
        ..Default::default()
    };
    let first = profile.knob_pages.len();
    for (name, dials) in PAGES {
        let mut page = Page::empty(name, PALETTE[1]);
        page.group = group.clone();
        for (k, (label, control)) in dials.iter().enumerate().filter(|(_, (_, control))| !control.is_empty()) {
            page.knobs[k] = dial(label, control);
        }
        profile.knob_pages.push(page);
    }
    // the wheel: tap for the next of the three, turn for its brightness
    let wheel = WheelPage {
        name: WHEEL.into(),
        layout: WheelLayout::List,
        items: vec![dial("Lift", "lift_y"), dial("Gamma", "gamma_y"), dial("Gain", "gain_y"), dial("Saturation", "saturation"), dial("Contrast", "contrast")],
        group: profile
            .wheel_pages
            .iter()
            .find(|w| drags(&w.turn.right) || w.items.iter().any(|i| drags(&i.right)))
            .map(|w| w.group.clone())
            .unwrap_or_else(|| group.clone()),
        ..Default::default()
    };
    profile.wheel_pages.push(wheel);
    let new_wheel = profile.wheel_pages.len() - 1;
    // the key pages that started with the dragging dials or wheel start with these
    for page in 0..profile.pages.len() {
        if profile.knob_defaults.get(&page) == Some(&old_dials) {
            profile.knob_defaults.insert(page, first);
            let old_wheel = profile.wheel_defaults.get(&page).and_then(|w| profile.wheel_pages.get(*w));
            if old_wheel.is_none_or(|w| drags(&w.turn.right) || w.items.iter().any(|i| drags(&i.right))) {
                profile.wheel_defaults.insert(page, new_wheel);
            }
        }
    }
}

/// Puts a wheel page at a place in the list; everything that points at a later wheel
/// page (keys, areas, the wheel page a key page starts with) moves along.
fn insert_wheel_page(profile: &mut Profile, at: usize, page: WheelPage) {
    fn moved(action: &mut Action, at: usize) {
        match action {
            Action::GotoWheelPage { page } if *page >= at => *page += 1,
            Action::Sequence { steps } => steps.iter_mut().for_each(|s| moved(s, at)),
            _ => {}
        }
    }
    let at = at.min(profile.wheel_pages.len());
    profile.wheel_pages.insert(at, page);
    for p in profile.pages.iter_mut().chain(profile.knob_pages.iter_mut()) {
        p.keys.iter_mut().for_each(|k| [&mut k.action, &mut k.fn_action].into_iter().for_each(|a| moved(a, at)));
        p.knobs
            .iter_mut()
            .for_each(|k| [&mut k.left, &mut k.right, &mut k.press, &mut k.fn_left, &mut k.fn_right, &mut k.fn_press].into_iter().for_each(|a| moved(a, at)));
    }
    for k in profile.round.iter_mut().chain(profile.square.iter_mut()) {
        [&mut k.action, &mut k.fn_action].into_iter().for_each(|a| moved(a, at));
    }
    for w in profile.wheel_pages.iter_mut() {
        w.items.iter_mut().chain(std::iter::once(&mut w.turn)).for_each(|k| [&mut k.left, &mut k.right, &mut k.press].into_iter().for_each(|a| moved(a, at)));
    }
    for wheel in profile.wheel_defaults.values_mut().chain(profile.wheel_default.iter_mut()) {
        if *wheel >= at {
            *wheel += 1;
        }
    }
}

/// Dials for Final Cut's curves. The original has a key page for them with only keys
/// that add a curves correction: nothing shows in Final Cut when you go there and there
/// is nothing to turn. CTnext can move the ends of the curves, so that page gets three
/// pages of dials (the dark ends and the light ends of the colour curves, and the ends
/// of three of the hue/saturation curves) with a key for each on the page's free keys,
/// and the key that leads to the page shows the colour curves. Only once.
fn curve_dials(profile: &mut Profile) {
    const CURVES: [(&str, &str); 4] = [("Luma", "luma"), ("Red", "red"), ("Green", "green"), ("Blue", "blue")];
    const HUESAT: [(&str, &str); 6] = [
        ("Luma vs Sat start", "luma_sat_low"),
        ("Luma vs Sat end", "luma_sat_high"),
        ("Sat vs Sat start", "sat_sat_low"),
        ("Sat vs Sat end", "sat_sat_high"),
        ("Orange vs Sat start", "orange_sat_low"),
        ("Orange vs Sat end", "orange_sat_high"),
    ];
    const NAMES: [&str; 3] = ["Curves Dark", "Curves Light", "Hue/Sat Curves"];
    if profile.knob_pages.iter().any(|p| p.name == NAMES[0]) || profile.knob_pages.len() + NAMES.len() > MAX_PAGES {
        return;
    }
    // the key page of the curves: the one that can add a curves correction
    let adds = |page: &Page, control: &str| page.keys.iter().any(|k| matches!(&k.action, Action::FinalCut { control: c, .. } if c == control));
    let Some(curves_page) = profile.pages.iter().position(|p| adds(p, "add_curves")) else { return };
    let dial = |label: &str, control: String| KnobBinding {
        label: label.into(),
        left: Action::FinalCut { control: control.clone(), step: -1 },
        right: Action::FinalCut { control: control.clone(), step: 1 },
        press: Action::FinalCut { control, step: 0 },
        ..Default::default()
    };
    let first = profile.knob_pages.len();
    let group = profile.pages[curves_page].group.clone();
    for (n, name) in NAMES.iter().enumerate() {
        let mut page = Page::empty(name, PALETTE[1]);
        page.group = group.clone();
        match n {
            0 | 1 => {
                for (k, (label, curve)) in CURVES.iter().enumerate() {
                    page.knobs[k] = dial(label, format!("curve_{curve}_{}", if n == 0 { "low" } else { "high" }));
                }
            }
            _ => {
                for (k, (label, control)) in HUESAT.iter().enumerate() {
                    page.knobs[k] = dial(label, format!("huesat_{control}"));
                }
            }
        }
        profile.knob_pages.push(page);
    }
    let go = |show: &str, page: usize| Action::Sequence { steps: vec![Action::FinalCut { control: show.into(), step: 0 }, Action::GotoKnobPage { page }] };
    // on the page's free keys (not the first, where the original has its way back)
    let color = profile.pages[curves_page].keys.iter().map(|k| k.color).find(|c| *c != UNAVAILABLE).unwrap_or(PALETTE[1]);
    let new = [("Curves Dark", go("show_curves", first)), ("Curves Light", go("show_curves", first + 1)), ("Hue/Sat Curves", go("show_huesat", first + 2))];
    let mut free = profile.pages[curves_page].keys.iter_mut().skip(1).filter(|k| k.action == Action::None);
    for (label, action) in new {
        if let Some(key) = free.next() {
            *key = KeyBinding { label: label.into(), color, action, ..Default::default() };
        }
    }
    // the keys that lead to that page show the colour curves and bring their dials
    for page in &mut profile.pages {
        for key in &mut page.keys {
            let Action::Sequence { steps } = &mut key.action else { continue };
            let Some(at) = steps.iter().position(|s| *s == Action::GotoPage { page: curves_page }) else { continue };
            if steps.iter().any(|s| matches!(s, Action::FinalCut { .. })) {
                continue;
            }
            steps.retain(|s| !matches!(s, Action::GotoKnobPage { .. }));
            let at = at.min(steps.len());
            steps.insert(at, Action::FinalCut { control: "show_curves".into(), step: 0 });
            steps.push(Action::GotoKnobPage { page: first });
        }
    }
}

/// `show_corrections` for a profile that is in the settings already, with the key the
/// shortcut set CTnext made has for the colour inspector, or Final Cut's standard one.
pub fn show_final_cut_corrections(profile: &mut Profile) {
    let keys = final_cut_keys(&[], &crate::finalcut_set::kept_here());
    let colour = keys.get("GoToColorBoard").cloned().unwrap_or_else(|| "cmd+6".into());
    show_corrections(profile, &colour);
}

/// The colour of the nth key page of an imported profile: the colours a new profile's
/// pages get, without the one that looks like the amber of a control that cannot run
/// yet. A tester's whole page of working keys looked "not available" in that colour.
fn page_colour(n: usize) -> [u8; 3] {
    let like_amber = |c: &[u8; 3]| c[0] > 200 && c[1] > 130 && c[2] < 90;
    let colours: Vec<[u8; 3]> = PALETTE.iter().copied().filter(|c| !like_amber(c)).collect();
    colours.get(n % colours.len().max(1)).copied().unwrap_or(PALETTE[0])
}

/// The CTnext profile of an original profile. `app_keys` gives the shortcut of a command
/// of the app's own plug-in where that is known (see `final_cut_keys`).
pub fn profile_from(original: &Original, app_keys: &dyn Fn(&str, Option<i32>) -> Option<String>) -> Made {
    let of = |kind: &str, most: usize| -> Vec<&Part> { original.parts.iter().filter(|p| p.kind == kind).take(most).collect() };
    // The pages in the order of the original's workspaces, the one its Home button goes
    // to first (the original starts there, and so does a CTnext profile: on its first
    // page), and inside a workspace in the workspace's own order. In the file they are
    // in the order they were made. Pages of no workspace come last.
    let mut workspaces = of("Werkruimten", MAX_PAGES);
    workspaces.sort_by_key(|w| original.home.is_empty() || string(&w.raw, "name") != original.home);
    fn in_order<'a>(workspaces: &[&Part], pages: Vec<&'a Part>, list: &str) -> Vec<&'a Part> {
        let ids = workspaces.iter().flat_map(|w| w.raw[list].as_array().into_iter().flatten().take(MAX_PAGES)).filter_map(|v| v.as_str());
        let mut out: Vec<&Part> = Vec::new();
        for page in ids.filter_map(|id| pages.iter().find(|p| string(&p.raw, "name") == id)).chain(pages.iter()) {
            if !out.iter().any(|o| std::ptr::eq(*o, *page)) {
                out.push(page);
            }
        }
        out
    }
    let s = Source {
        touches: in_order(&workspaces, of("Schermtoetsen", MAX_PAGES), "touchPageNames"),
        knobs: in_order(&workspaces, of("Draaiknoppen", MAX_PAGES), "encoderPageNames"),
        wheels: of("Wiel", MAX_PAGES),
        workspaces,
        macros: of("Macro", 1000),
        turns: of("Draaimacro", 1000),
        work: std::cell::Cell::new(MAX_WORK),
        own: of("Eigen actie", 1000),
        pictures: &original.pictures,
        designs: &original.designs,
        app_keys,
    };
    let mut profile = Profile::general();
    profile.name = if original.name.trim().is_empty() { "Loupedeck".into() } else { original.name.chars().take(40).collect() };
    profile.app = app_of(original);
    // several modes (Photoshop: Main and Camera Raw): the mode goes in front of the name
    let modes = s.touches.iter().map(|p| p.mode.as_str()).collect::<std::collections::BTreeSet<_>>().len();
    let page_name = |p: &Part, n: usize, what: &str| {
        let name = p.name.replace("\\n", " ");
        let name = if name.trim().is_empty() { format!("{what} {}", n + 1) } else { name };
        if modes > 1 { format!("{} · {name}", p.mode) } else { name }
    };

    if !s.touches.is_empty() {
        profile.pages.clear();
        profile.knob_defaults = BTreeMap::new();
    }
    for (i, touch) in s.touches.iter().enumerate() {
        let color = page_colour(i);
        let mut page = Page::empty(&page_name(touch, i, t!("Page")), color);
        page.group = s.group_of(touch, "touchPageNames", modes > 1);
        for (k, c) in touch.raw["controls"].as_array().into_iter().flatten().take(12).enumerate() {
            page.keys[k] = s.key(string(c, "pressAction"), string(c, "fnPressAction"), color);
        }
        profile.pages.push(page);
        // the knob page and the wheel page of the page's workspace come along with it
        if let Some(ws) = s.workspace_of(touch) {
            if let Some(bank) = ws.raw["encoderPageNames"][0].as_str().and_then(|id| Source::position(&s.knobs, id)) {
                profile.knob_defaults.insert(i, bank);
            }
            if let Some(wheel) = ws.raw["wheelPageNames"][0].as_str().and_then(|id| Source::position(&s.wheels, id)) {
                profile.wheel_defaults.insert(i, wheel);
            }
        }
    }
    profile.knob_pages = s
        .knobs
        .iter()
        .enumerate()
        .map(|(i, src)| {
            let mut page = Page::empty(&page_name(src, i, t!("Knobs")), PALETTE[1]);
            page.group = s.group_of(src, "encoderPageNames", modes > 1);
            for (k, c) in src.raw["controls"].as_array().into_iter().flatten().take(6).enumerate() {
                page.knobs[k] = s.knob(string(c, "rotateAction"), string(c, "pressAction"));
            }
            page
        })
        .collect();
    profile.wheel_pages = s.wheels.iter().map(|w| s.wheel_page(w)).collect();
    // (these pages are the person's own now: nothing may add or rename them later)
    profile.wheel_pages_added = true;

    // the fixed buttons: what the original left empty, or CTnext cannot do, stays as it
    // is on a new profile
    let fixed = |name: &str| {
        original.parts.iter().find(|p| p.kind == "Vaste knoppen" && p.name.starts_with(name)).map(|p| p.raw["controls"].as_array().cloned().unwrap_or_default())
    };
    // The Home button is not in the list of buttons: the original names the workspace it
    // goes to. Without this it went to the first page, which is often another one.
    if let Some(page) = s.workspace_page(&original.home) {
        for k in profile.square.iter_mut().filter(|k| k.action == (Action::GotoPage { page: 0 })) {
            k.action = Action::GotoPage { page };
        }
    }
    // the original counts the square buttons per block, column by column
    const SQUARE: [usize; 12] = [0, 2, 4, 1, 3, 5, 6, 8, 10, 7, 9, 11];
    let set = |k: &mut KeyBinding, c: &Value, named: bool| {
        if matches!(k.action, Action::MacFn { .. }) {
            return;
        }
        let press = string(c, "pressAction");
        let action = s.command(press, None, 0);
        if action != Action::None && !open(&action) {
            k.action = action;
            // (square buttons keep the name printed on them)
            if named {
                k.label = s.title(press);
            }
        }
        let fn_action = s.command(string(c, "fnPressAction"), None, 0);
        if fn_action != Action::None && !open(&fn_action) {
            k.fn_action = fn_action;
        }
    };
    for (k, c) in profile.round.iter_mut().zip(fixed("Ronde").unwrap_or_default().iter()) {
        set(k, c, true);
    }
    for (n, c) in fixed("Vierkante").unwrap_or_default().iter().enumerate().take(12) {
        if let Some(k) = profile.square.get_mut(SQUARE[n]) {
            set(k, c, false);
        }
    }
    // a round button of a new profile that went to a page this profile does not have
    let pages = profile.pages.len();
    for k in profile.round.iter_mut().filter(|k| matches!(k.action, Action::GotoPage { page } if page >= pages)) {
        *k = KeyBinding { color: k.color, ..Default::default() };
    }
    profile.normalise();

    let (mut working, mut unfilled) = (0, 0);
    let mut count = |a: &Action| match a {
        Action::None => {}
        a if open(a) => unfilled += 1,
        _ => working += 1,
    };
    resolve_wheels(&mut profile);
    resolve_colour(&mut profile);
    if let Some(colour) = app_keys("$FinalCutPro___Shortcuts___GoToColorBoard", None) {
        show_corrections(&mut profile, &colour);
        let tabs = ["Color", "Saturation", "Exposure"].map(|tab| app_keys(&format!("$FinalCutPro___Shortcuts___ColorBoard-SwitchTo{tab}Tab"), None));
        board_dials(&mut profile, &tabs);
        curve_dials(&mut profile);
        wheels_for_dials(&mut profile);
    }
    for p in profile.pages.iter().chain(profile.knob_pages.iter()) {
        p.keys.iter().for_each(|k| [&k.action, &k.fn_action].into_iter().for_each(&mut count));
        // (turning left and right is one thing to the person)
        p.knobs.iter().for_each(|k| [&k.right, &k.press].into_iter().for_each(&mut count));
    }
    for w in &profile.wheel_pages {
        w.items.iter().chain(std::iter::once(&w.turn)).for_each(|k| [&k.right, &k.press].into_iter().for_each(&mut count));
    }
    Made { profile, working, open: unfilled }
}

/// The keys of Final Cut Pro's commands, from the list in Final Cut Pro itself (as JSON:
/// `{"Copy": {"characterString": "c", "modifiers": "command"}, …}`, a command with
/// several keys has a list). Keys CTnext cannot press are left out.
pub fn command_set_keys(list: &Value) -> BTreeMap<String, String> {
    let key_of = |binding: &Value| -> Option<String> {
        let character = binding["characterString"].as_str()?;
        let mut parts = Vec::new();
        let mut keypad = false;
        for m in binding["modifiers"].as_str().unwrap_or("").split_whitespace() {
            match m {
                "command" => parts.push("cmd"),
                "option" => parts.push("alt"),
                "control" => parts.push("ctrl"),
                "shift" => parts.push("shift"),
                "keypad" => keypad = true,
                // (how macOS marks the arrow keys)
                "function" => {}
                _ => return None,
            }
        }
        let key = match character {
            "NSLeftArrowFunctionKey" => "left".to_string(),
            "NSRightArrowFunctionKey" => "right".into(),
            "NSUpArrowFunctionKey" => "up".into(),
            "NSDownArrowFunctionKey" => "down".into(),
            "NSDeleteCharacter" => "delete".into(),
            "NSDeleteFunctionKey" => "forwarddelete".into(),
            "NSTabCharacter" => "tab".into(),
            "NSHomeFunctionKey" => "home".into(),
            "NSEndFunctionKey" => "end".into(),
            " " => "space".into(),
            c => {
                let mut chars = c.chars();
                let (Some(one), None) = (chars.next(), chars.next()) else { return None };
                // a shifted sign says which character comes out, not which keys make it,
                // and a key of the number pad is another key: not guessed. A capital is
                // its letter with Shift, when Shift is named too.
                if keypad || one == '?' || (one.is_uppercase() && !parts.contains(&"shift")) {
                    return None;
                }
                // A plus is a key of its own on the keyboards whose sets name it (the
                // German one): "plus" is that key where there is one.
                if one == '+' { "plus".to_string() } else { one.to_lowercase().to_string() }
            }
        };
        if !crate::actions::key_known(&key) {
            return None;
        }
        parts.sort_unstable();
        parts.dedup();
        Some(parts.into_iter().chain(std::iter::once(key.as_str())).collect::<Vec<_>>().join("+"))
    };
    let mut out = BTreeMap::new();
    for (command, bindings) in list.as_object().into_iter().flatten().take(5000) {
        let key = match bindings {
            Value::Array(several) => several.iter().take(20).find_map(key_of),
            one => key_of(one),
        };
        if let Some(key) = key {
            out.insert(command.clone(), key);
        }
    }
    out
}

/// Final Cut Pro's own list of shortcuts, read from the Final Cut Pro on this Mac (empty
/// when it is not there). It is the list Final Cut Pro starts with: someone who changed
/// their keys in Final Cut Pro changes them here too.
pub fn final_cut_keys(apps: &[String], own: &std::path::Path) -> BTreeMap<String, String> {
    // the set CTnext made for Final Cut (`finalcut_set`), for as long as it is kept: the
    // person imported it there, so its keys are the ones that work
    if let Some(set) = crate::finalcut_set::read_plist(own) {
        return command_set_keys(&set);
    }
    let Some(app) = crate::actions::app_path_for_bundle("com.apple.FinalCut", apps) else { return BTreeMap::new() };
    let resources = std::path::Path::new(&app).join("Contents/Resources");
    // (the standard set of the language Final Cut runs in: they differ)
    let Some(file) = crate::finalcut_set::standard(&resources, &crate::finalcut_set::languages()) else { return BTreeMap::new() };
    crate::finalcut_set::read_plist(&file).map(|v| command_set_keys(&v)).unwrap_or_default()
}

/// The commands of Final Cut Pro that the original profiles' own names and the plug-in's
/// commands stand for (see the tables here): they get a key first in CTnext's shortcut
/// set, which has fewer free combinations than Final Cut has commands without a key.
pub fn final_cut_commands_meant() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    out.extend(FINAL_CUT_PRESS.iter().map(|(_, own)| *own));
    out.extend(FINAL_CUT_TURN.iter().flat_map(|(_, left, right)| [*left, *right]));
    out.extend(OWN_NAMES.iter().map(|(_, own)| *own));
    out.extend(OWN_DIALS.iter().flat_map(|(_, left, right)| [*left, *right]));
    out
}

/// Commands of the original Final Cut Pro plug-in that are a command of Final Cut Pro
/// under another name: (the plug-in's name, Final Cut's own name).
const FINAL_CUT_PRESS: [(&str, &str); 10] = [
    ("ExitFullscreen", "ExitFullscreen"),
    ("BladeAtPlayhead", "BladeAtPlayhead"),
    ("TrimStart", "TrimStart"),
    ("TrimEnd", "TrimEnd"),
    ("TrimSelection", "TrimSelection"),
    ("EnterFullscreen", "PlayFullscreen"),
    ("SelectAboveTimelineItem", "SelectUpperItem"),
    ("SelectBelowTimelineItem", "SelectLowerItem"),
    ("ResetAdjustTimelineZoom", "ZoomToFit"),
    ("ResetAdjustVolume", "VolumeZero"),
];

/// What the plug-in had on a dial, as the two commands of Final Cut Pro that do it one
/// step at a time: (the plug-in's name, turning left, turning right). The colour dials
/// (wheels, saturation, temperature…) are not here: Final Cut Pro has no command that
/// changes one of those by a step.
const FINAL_CUT_TURN: [(&str, &str, &str); 12] = [
    ("AdjustTimelineZoom", "ZoomOut", "ZoomIn"),
    ("AdjustClipHeight", "DecreaseThumbnailSize", "IncreaseThumbnailSize"),
    ("AdjustWaveformSize", "ClipAppearanceAudioSmaller", "ClipAppearanceAudioBigger"),
    ("AdjustVolume", "VolumeDown", "VolumeUp"),
    ("Navigate1Frame", "JumpToPreviousFrame", "JumpToNextFrame"),
    ("Navigate10Frames", "JumpBackward10Frames", "JumpForward10Frames"),
    ("NudgeHorizontally", "NudgeLeft", "NudgeRight"),
    ("NudgeVertically", "NudgeDown", "NudgeUp"),
    ("ChangeEdit", "PreviousEdit", "NextEdit"),
    ("ChangeMarker", "PreviousMarker", "NextMarker"),
    ("ChangeKeyframe", "PreviousKeyframe", "NextKeyframe"),
    ("ChangeClip", "SelectPreviousItem", "SelectNextItem"),
];

/// The shortcut of a command of the Final Cut Pro plug-in, from Final Cut's own list
/// (`keys`): for a press, or for turning left (-1) or right (1). None when Final Cut Pro
/// has no key for it.
pub fn final_cut_shortcut(keys: &BTreeMap<String, String>, raw: &str, direction: Option<i32>) -> Option<String> {
    let name = raw.strip_prefix("$FinalCutPro___")?;
    let own = match direction {
        // (the plug-in's "Shortcuts" are Final Cut's commands under their own name)
        None => name.strip_prefix("Shortcuts___").or_else(|| FINAL_CUT_PRESS.iter().find(|(theirs, _)| *theirs == name).map(|(_, own)| *own))?,
        Some(d) => FINAL_CUT_TURN.iter().find(|(theirs, _, _)| *theirs == name).map(|(_, left, right)| if d < 0 { *left } else { *right })?,
    };
    // Leaving full screen is the Escape key itself; it is no command with a key in
    // Final Cut's list.
    if own == "ExitFullscreen" {
        return Some("escape".into());
    }
    keys.get(own).cloned().or_else(|| {
        // a command without a key that does the same as one with a key (in Final Cut's
        // own list both call the same thing: next clip is the down arrow)
        let same = SAME_AS.iter().find(|(command, _)| *command == own)?.1;
        keys.get(same).cloned()
    })
}

/// The keys of the commands of the app an original profile is for, as found on this
/// Mac: Final Cut Pro's, Capture One's and Premiere Pro's (its newest shortcut file). Empty for any other app.
pub fn app_keys(plugin: &str, apps: &[String]) -> BTreeMap<String, String> {
    match plugin {
        "FinalCutPro" => final_cut_keys(apps, &crate::finalcut_set::kept_here()),
        "CaptureOne" => crate::captureone::keys_in(&crate::captureone::folder_here()),
        "PremierePro" => crate::premiere::keys_here(),
        _ => BTreeMap::new(),
    }
}

/// The shortcut for a command of an original plug-in, with the keys of `app_keys`.
pub fn app_shortcut(plugin: &str, keys: &BTreeMap<String, String>, raw: &str, direction: Option<i32>) -> Option<String> {
    match plugin {
        "CaptureOne" => crate::captureone::shortcut(keys, raw, direction),
        "PremierePro" => crate::premiere::shortcut(keys, raw, direction),
        _ => final_cut_shortcut(keys, raw, direction),
    }
}

/// After a new shortcut set for Final Cut Pro (`old`: the keys of the set before, `new`:
/// of this one): the Final Cut profiles follow keys that moved (`rekey`), and amber keys
/// of any profile that are a Final Cut command get theirs (`relink`). Gives back both
/// counts. The menu item and `ctnext --final-cut-set-use` both do it this way.
pub fn follow_new_final_cut_set(profiles: &mut [Profile], old: &BTreeMap<String, String>, new: &BTreeMap<String, String>) -> (usize, usize) {
    // (only the Final Cut profiles: another app may use the same combination)
    let final_cut = |p: &Profile| p.app.contains("com.apple.FinalCut") || p.app.contains("Final Cut");
    let moved = profiles.iter_mut().filter(|p| final_cut(p)).map(|p| rekey(p, old, new)).sum();
    let linked = profiles.iter_mut().map(|p| relink(p, "FinalCutPro", new)).sum();
    (moved, linked)
}

/// After a new shortcut set for Final Cut Pro: every shortcut of a Final Cut profile that
/// was a command's key in the old set (`old`: command → keys) and is another key in the
/// new one (`new`) becomes the new key, so it does the same command as before. A command
/// that has no key any more comes in by name (amber). Gives back how many changed.
pub fn rekey(p: &mut Profile, old: &BTreeMap<String, String>, new: &BTreeMap<String, String>) -> usize {
    // only keys that moved: what stayed the same (the standard keys) is left alone
    let moved: BTreeMap<&str, &str> = old.iter().filter(|(c, k)| new.get(*c) != Some(*k)).map(|(c, k)| (k.as_str(), c.as_str())).collect();
    let mut n = 0;
    p.for_each_action_mut(&mut |a| {
        if let Action::Shortcut { keys } = a
            && let Some(command) = moved.get(keys.as_str())
        {
            *a = match new.get(*command) {
                Some(k) => Action::Shortcut { keys: k.clone() },
                None => Action::Unavailable { command: format!("$FinalCutPro___Shortcuts___{command}") },
            };
            n += 1;
        }
    });
    n
}

/// The amber keys and dials of a profile that are a command of `plugin`'s app (its
/// commands start "$<plugin>___") get the key that command has in `keys` now: after a
/// new shortcut set, without importing the original again (which would undo your own
/// changes). Only amber ones: what you set yourself stays. Gives back how many.
pub fn relink(p: &mut Profile, plugin: &str, keys: &BTreeMap<String, String>) -> usize {
    relink_with(p, &mut |command, direction| {
        command
            .strip_prefix('$')
            .and_then(|c| c.strip_prefix(plugin))
            .is_some_and(|c| c.starts_with("___"))
            .then(|| app_shortcut(plugin, keys, command, direction).map(|k| Action::Shortcut { keys: k }))
            .flatten()
    })
}

/// Every amber key and dial of a profile (also inside a macro) whose original command
/// `known` gives an action for now (with the way a dial turns: -1, 1; None for a
/// press) gets that action. Gives back how many.
pub fn relink_with(p: &mut Profile, known: &mut dyn FnMut(&str, Option<i32>) -> Option<Action>) -> usize {
    fn fix(a: &mut Action, known: &mut dyn FnMut(&str, Option<i32>) -> Option<Action>, direction: Option<i32>, n: &mut usize) {
        match a {
            Action::Unavailable { command } => {
                if let Some(new) = known(command, direction) {
                    *a = new;
                    *n += 1;
                }
            }
            Action::Sequence { steps } => steps.iter_mut().for_each(|s| fix(s, known, direction, n)),
            _ => {}
        }
    }
    let mut n = 0;
    let knob = |k: &mut KnobBinding, known: &mut dyn FnMut(&str, Option<i32>) -> Option<Action>, n: &mut usize| {
        fix(&mut k.left, known, Some(-1), n);
        fix(&mut k.right, known, Some(1), n);
        fix(&mut k.press, known, None, n);
    };
    for page in p.pages.iter_mut().chain(p.knob_pages.iter_mut()) {
        for k in &mut page.keys {
            fix(&mut k.action, known, None, &mut n);
            fix(&mut k.fn_action, known, None, &mut n);
            for s in k.other_states_mut() {
                fix(&mut s.action, known, None, &mut n);
            }
        }
        for k in &mut page.knobs {
            knob(k, known, &mut n);
        }
    }
    for k in p.round.iter_mut().chain(p.square.iter_mut()) {
        fix(&mut k.action, known, None, &mut n);
        fix(&mut k.fn_action, known, None, &mut n);
    }
    knob(&mut p.wheel, known, &mut n);
    for w in &mut p.wheel_pages {
        for k in &mut w.items {
            // An area of the wheel's screen whose command could not turn when it came
            // in was left as something to tap. A command that turns now (both ways)
            // becomes what the wheel does while that area is chosen.
            if k.left == Action::None
                && k.right == Action::None
                && let Action::Unavailable { command } = &k.press
                && let (Some(left), Some(right)) = (known(command, Some(-1)), known(command, Some(1)))
                // (a plain command is the same both ways: that one stays something to tap)
                && left != right
            {
                k.press = known(command, None).unwrap_or(Action::None);
                k.left = left;
                k.right = right;
                n += 1;
                continue;
            }
            knob(k, known, &mut n);
        }
        knob(&mut w.turn, known, &mut n);
    }
    n
}

/// The keys of a profile that have a name and no picture get one of CTnext's symbols
/// where one fits the name (as a profile taken over now would): for a profile taken
/// over by an earlier version that knew fewer names. A picture that is there stays.
/// Gives back how many.
pub fn fill_symbols(p: &mut Profile) -> usize {
    let mut n = 0;
    for key in p.pages.iter_mut().flat_map(|page| page.keys.iter_mut()) {
        if key.icon.is_empty()
            && !key.label.is_empty()
            && let Some(name) = crate::symbols::by_name(&key.label)
        {
            key.icon = format!("tabler:{name}");
            key.icon_tint = true;
            n += 1;
        }
    }
    n
}

/// Commands of Final Cut Pro without a key of their own that do the same as another
/// command: (the command, the one with a key).
const SAME_AS: [(&str, &str); 2] = [("NextClip", "Down"), ("PreviousClip", "Up")];

/// `ctnext --import-original <file>`: takes over an original profile of another app than
/// Lightroom into the settings, in place of the profile of the same name for the same
/// app when there is one (as the window does after asking). For when CTnext is not
/// running: a running CTnext would write its own settings over it.
pub fn import_into_settings(file: &std::path::Path) -> String {
    let original = match crate::lp5::read(file) {
        Ok(o) => o,
        Err(e) => return format!("Not read: {e}\n"),
    };
    if original.plugin.eq_ignore_ascii_case("Lightroom") {
        return "A Lightroom profile is taken over in the window (File → Import Original Loupedeck Profile…)\n".into();
    }
    let apps: Vec<String> = crate::catalog::list_apps().into_iter().map(|a| a.path).collect();
    let keys = app_keys(&original.plugin, &apps);
    let made = profile_from(&original, &|raw, direction| app_shortcut(&original.plugin, &keys, raw, direction));
    let mut settings = crate::config::Config::load();
    if settings.load_problem.is_some() || settings.save_blocked {
        return "The settings could not be read: nothing was changed\n".into();
    }
    let (name, working, open) = (made.profile.name.clone(), made.working, made.open);
    let mut made = made;
    // (the owner runs this on a file of their choice; what starts something is said, as the window shows it)
    let found = crate::config::review(&mut |f| made.profile.for_each_top("", f));
    let mut said = String::new();
    for f in &found {
        said.push_str(&format!("Starts something: {}: {}\n", f.place, f.what.chars().take(400).collect::<String>()));
    }
    store_pictures(&mut made.profile, &original.pictures, crate::icons::store_picture);
    let how = match settings.profiles.iter().position(|p| p.name == made.profile.name && p.app == made.profile.app) {
        Some(at) => {
            settings.profiles[at] = made.profile;
            "replaced the earlier one"
        }
        None => {
            crate::config::add_profiles(&mut settings.profiles, vec![made.profile]);
            "added"
        }
    };
    match settings.save() {
        Ok(()) => format!("{said}Profile \"{name}\" {how}: {working} actions work, {open} came in by name only\n"),
        Err(e) => format!("Not saved: {e}\n"),
    }
}

/// `ctnext --import-check <file>`: what `profile_from` makes of a file, in words: the
/// pages, how many actions work, and the commands that came in by name only.
pub fn check(file: &std::path::Path) -> String {
    use std::fmt::Write;
    let original = match crate::lp5::read(file) {
        Ok(o) => o,
        Err(e) => return format!("Not read: {e}\n"),
    };
    let apps: Vec<String> = crate::catalog::list_apps().into_iter().map(|a| a.path).collect();
    let keys = app_keys(&original.plugin, &apps);
    let made = profile_from(&original, &|raw, direction| app_shortcut(&original.plugin, &keys, raw, direction));
    // (a check keeps nothing: the keys are counted, not given their picture)
    let mut made = made;
    let pictured = store_pictures(&mut made.profile, &original.pictures, |bytes| crate::icons::picture_path(bytes).map(|_| String::new()));
    let p = &made.profile;
    let mut out = String::new();
    let _ = writeln!(out, "Pictures in the file: {}, of which on a key: {pictured}", original.pictures.len());
    // what importing it in the window asks about first (see `ask_outside`)
    let found = crate::config::review(&mut |f| p.clone().for_each_top("", f));
    let _ = writeln!(
        out,
        "Actions that start something (asked about first): {}, all shown in one question: {}",
        found.len(),
        crate::config::review_listing(&found).1
    );
    for f in &found {
        let _ = writeln!(out, "  {}: {}", f.place, f.what.chars().take(120).collect::<String>());
    }
    let _ = writeln!(out, "Profile \"{}\" (plug-in {}, app in the file \"{}\"), for app: \"{}\"", p.name, original.plugin, original.app, p.app);
    let _ = writeln!(out, "Keys of the app's own commands found: {}", keys.len());
    let _ = writeln!(out, "{} actions work, {} came in by name only", made.working, made.open);
    let mut names = std::collections::BTreeSet::new();
    let mut note = |a: &Action| {
        let mut all = vec![a];
        if let Action::Sequence { steps } = a {
            all.extend(steps.iter());
        }
        for a in all {
            if let Action::Unavailable { command } = a {
                names.insert(command.clone());
            }
        }
    };
    for (kind, pages) in [("Key page", &p.pages), ("Knob page", &p.knob_pages)] {
        for (i, page) in pages.iter().enumerate() {
            let _ = writeln!(out, "{kind} {}: {}", i + 1, page.name);
            for (k, key) in page.keys.iter().enumerate().filter(|(_, k)| k.action != Action::None) {
                let _ = writeln!(out, "    key {:2}  {:22} {:?}", k + 1, key.label, key.action);
                note(&key.action);
            }
            for (k, knob) in page.knobs.iter().enumerate().filter(|(_, k)| k.left != Action::None || k.press != Action::None) {
                let _ = writeln!(out, "    knob {}  {:22} turn {:?} / press {:?}", k + 1, knob.label, knob.right, knob.press);
                [&knob.left, &knob.right, &knob.press].into_iter().for_each(&mut note);
            }
        }
    }
    for (i, w) in p.wheel_pages.iter().enumerate() {
        let _ = writeln!(out, "Wheel page {}: {} ({:?}, {} items, turn {:?})", i + 1, w.name, w.layout, w.items.len(), w.turn.right);
        for item in &w.items {
            let _ = writeln!(out, "    {:22} turn {:?} / press {:?}", item.label, item.right, item.press);
            [&item.left, &item.right, &item.press].into_iter().for_each(&mut note);
        }
    }
    for (what, keys) in [("Round", &p.round), ("Square", &p.square)] {
        for (i, k) in keys.iter().enumerate() {
            let _ = writeln!(out, "{what} {:2}  {:14} {:?} / Fn {:?}", i + 1, k.label, k.action, k.fn_action);
        }
    }
    let _ = writeln!(out, "By name only ({}):", names.len());
    for n in names {
        let _ = writeln!(out, "    {n}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_keys(_: &str, _: Option<i32>) -> Option<String> {
        None
    }

    /// A small profile of another app: two workspaces, pages that link to each other, a
    /// macro, an own shortcut and commands of the app's plug-in.
    fn sample() -> Original {
        let button = |press: &str, fn_press: &str| format!(r#"{{"pressAction":"{press}","fnPressAction":"{fn_press}"}}"#);
        let keys_a = [
            button("$@Generic___@ChangeTouchPage___Main|W1|T2", ""),
            button("$@Generic___@ChangeWorkspace___Main|W2", ""),
            button("$@Generic___@Macro___M1", ""),
            button("$@Generic___@ProfileAction___OWN1", ""),
            button("$Editor___Shortcuts___CopyAttributes", "$Editor___Shortcuts___Paste"),
            button("$@Generic___@KeyboardShortcut___ControlOrCommand+KeyA", ""),
            button("$@generic___@None", ""),
            button("$@Generic___@Macro___LOOP", ""),
        ]
        .join(",");
        let info = format!(
            r#"{{"displayName":"My edit","nativePluginName":"Editor",
            "layout":{{"layoutModes":[{{"modeName":"Main","homeWorkspaceName":"W2",
              "touchPages":[{{"name":"T1","displayName":"Basics","controls":[{keys_a}]}},{{"name":"T2","displayName":"Tools","controls":[]}},{{"name":"T3","displayName":"Colour","controls":[]}}],
              "encoderPages":[{{"name":"E1","displayName":"Edit dials","controls":[{{"rotateAction":"$@Generic___@MouseWheel","pressAction":""}},{{"rotateAction":"$Editor___Zoom","pressAction":"$Editor___ResetZoom"}}]}},
                              {{"name":"E2","displayName":"Colour dials","controls":[]}}],
              "wheelPages":[{{"name":"WH1","displayName":"Jog","templateName":"EditorShuttle","parameters":{{}}}},
                            {{"name":"WH2","displayName":"Pick","templateName":"WheelToolGeneric2x1Vertical","parameters":{{"adjustment":"$@Generic___@MouseWheel","actions":"$@Generic___@KeyboardShortcut___Space,$Editor___Blade"}}}}],
              "workspaces":[{{"name":"W1","displayName":"Editing","touchPageNames":["T1","T2"],"encoderPageNames":["E1"],"wheelPageNames":["WH1"]}},
                            {{"name":"W2","displayName":"Colour","touchPageNames":["T3"],"encoderPageNames":["E2"],"wheelPageNames":["WH2"]}}]}}],
              "roundPage":{{"name":"R","displayName":"","controls":[{{"pressAction":"$@Generic___@ChangeWorkspace___Main|W2","fnPressAction":""}},{{"pressAction":"$Editor___Unknown","fnPressAction":""}}]}},
              "squarePage":null}},
            "macroCommands":[{{"name":"M1","displayName":"Save twice","actions":["K1","$@Generic___@Sleep___50","$Editor___Shortcuts___Paste","$@Generic___@Macro___M2"],
                 "actionEditorCommands":[{{"name":"K1","actionParameters":{{"keyboardKey":"ControlOrCommand+KeyS___1___Cmd+S___"}}}}]}},
               {{"name":"M2","displayName":"Inner","actions":["$@Generic___@TypeText___hello"],"actionEditorCommands":[]}},
               {{"name":"LOOP","displayName":"Loop","actions":["$@Generic___@Macro___LOOP","$@Generic___@Sleep___10"],"actionEditorCommands":[]}}],
            "profileActions":[{{"name":"$@Generic___@ProfileAction___OWN1","displayName":"Blade all","actionParameters":{{"parameters":{{"keyboardKey":"ControlOrCommand+Shift+KeyB___1___x___"}}}}}}]}}"#
        );
        crate::lp5::from_profile_info(&info).unwrap()
    }

    #[test]
    fn the_pages_of_another_apps_profile_come_over_with_their_links() {
        let made = profile_from(&sample(), &no_keys);
        let p = &made.profile;
        assert_eq!(p.name, "My edit");
        // the pages by workspace, the one the Home button goes to first (the file has
        // them as they were made: Basics, Tools, Colour), and each in its group
        assert_eq!(p.pages.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Colour", "Basics", "Tools"]);
        assert_eq!(p.pages.iter().map(|x| x.group.as_str()).collect::<Vec<_>>(), ["Colour", "Editing", "Editing"]);
        assert_eq!(
            p.knob_pages.iter().map(|x| (x.name.as_str(), x.group.as_str())).collect::<Vec<_>>(),
            [("Colour dials", "Colour"), ("Edit dials", "Editing")]
        );
        assert_eq!(p.wheel_pages.len(), 2);
        let (colour, basics, tools) = (at(&p.pages, "Colour"), at(&p.pages, "Basics"), at(&p.pages, "Tools"));
        // a key that went to another page goes to that page, and is named after it
        assert_eq!(p.pages[basics].keys[0].action, Action::GotoPage { page: tools });
        assert_eq!(p.pages[basics].keys[0].label, "Tools");
        // a workspace: its first key page, which brings its own knobs and wheel
        assert_eq!(p.pages[basics].keys[1].action, Action::GotoPage { page: colour });
        assert_eq!(p.default_knobs(colour), at(&p.knob_pages, "Colour dials"));
        assert_eq!(p.default_wheel(colour), Some(1));
        assert_eq!(p.default_knobs(tools), at(&p.knob_pages, "Edit dials"));
        // the round button of the original, with the workspace's name
        assert_eq!(p.round[0].action, Action::GotoPage { page: colour });
        assert_eq!(p.round[0].label, "Colour");
    }

    /// Where the page with this name is in a list of pages.
    fn at(pages: &[Page], name: &str) -> usize {
        pages.iter().position(|p| p.name == name).unwrap_or_else(|| panic!("no page {name}"))
    }

    #[test]
    fn the_home_button_goes_to_the_workspace_the_original_calls_home() {
        let home = |p: &Profile| p.square.iter().find(|k| k.fn_action == Action::MainProfile).map(|k| k.action.clone());
        // the sample's home is its second workspace: the Home button goes to its key
        // page, which is also the page the profile starts on (the first)
        let made = profile_from(&sample(), &no_keys).profile;
        assert_eq!(home(&made), Some(Action::GotoPage { page: at(&made.pages, "Colour") }));
        assert_eq!(at(&made.pages, "Colour"), 0);
        // a home that is not in the file leaves the button as on a new profile
        let mut lost = sample();
        lost.home = "NOWHERE".into();
        let made = profile_from(&lost, &no_keys).profile;
        assert_eq!(home(&made), home(&Profile::general()));
        // and the pages then go by the order of the workspaces alone
        assert_eq!(made.pages.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Basics", "Tools", "Colour"]);
    }

    #[test]
    fn own_shortcuts_and_macros_work_and_the_apps_commands_keep_their_name() {
        let made = profile_from(&sample(), &no_keys);
        let keys = &made.profile.pages[at(&made.profile.pages, "Basics")].keys;
        // the macro: its own key, the pause, and the macro it calls laid out in it; the
        // app's command in it stays, by name
        assert_eq!(
            keys[2].action,
            Action::Sequence {
                steps: vec![
                    Action::Shortcut { keys: "cmd+s".into() },
                    Action::Wait { ms: 50 },
                    Action::Unavailable { command: "$Editor___Shortcuts___Paste".into() },
                    Action::Text { text: "hello".into() },
                ]
            }
        );
        assert_eq!(keys[2].label, "Save twice");
        assert_eq!(keys[3].action, Action::Shortcut { keys: "cmd+shift+b".into() });
        assert_eq!(keys[3].label, "Blade all");
        assert_eq!(keys[5].action, Action::Shortcut { keys: "cmd+a".into() });
        // a command of the app's plug-in: on its key, by name, in the colour that says so
        assert_eq!(keys[4].action, Action::Unavailable { command: "$Editor___Shortcuts___CopyAttributes".into() });
        assert_eq!(keys[4].label, "Copy Attributes");
        assert_ne!(keys[4].color, keys[5].color);
        assert_eq!(keys[4].color, keys[2].color, "a macro with a step that cannot run is marked too");
        assert_eq!(keys[6].action, Action::None);
        // a knob: scrolling works, the app's own adjustment keeps its name
        let knobs = &made.profile.knob_pages[at(&made.profile.knob_pages, "Edit dials")].knobs;
        assert!(matches!(knobs[0].left, Action::Scroll { .. }) && knobs[0].left != knobs[0].right);
        assert_eq!(knobs[1].right, Action::Unavailable { command: "$Editor___Zoom".into() });
        assert_eq!(knobs[1].label, "Zoom");
        // a round button CTnext cannot do keeps what a new profile has there
        assert_eq!(made.profile.round[1].action, Profile::general().round[1].action);
        assert!(made.working > 0 && made.open > 0);
    }

    #[test]
    fn a_command_whose_key_is_known_becomes_that_shortcut() {
        let keys = command_set_keys(&serde_json::json!({ "Paste": { "characterString": "v", "modifiers": "command" } }));
        let known = |raw: &str, _: Option<i32>| raw.strip_prefix("$Editor___Shortcuts___").and_then(|n| keys.get(n).cloned());
        let made = profile_from(&sample(), &known);
        let key = &made.profile.pages[at(&made.profile.pages, "Basics")].keys[4];
        // (the Fn action of that key was the known one; its press action still is not)
        assert_eq!(key.fn_action, Action::Shortcut { keys: "cmd+v".into() });
        assert!(matches!(key.action, Action::Unavailable { .. }));
        let without = profile_from(&sample(), &no_keys);
        assert!(made.open < without.open && made.working > without.working);
    }

    #[test]
    fn a_macro_that_calls_itself_ends() {
        let made = profile_from(&sample(), &no_keys);
        // (it got here: no endless loop) and what is left is small
        let steps = match &made.profile.pages[0].keys[7].action {
            Action::Sequence { steps } => steps.len(),
            _ => 1,
        };
        assert!(steps <= MAX_DEPTH + 1);
    }

    #[test]
    fn the_select_edit_dial_goes_to_the_edit_and_selects_it_and_a_nudge_has_no_reset() {
        let keys = BTreeMap::from([("NextEdit", "'"), ("PreviousEdit", ";"), ("SelectLeftEdge", "[")].map(|(k, v)| (k.to_string(), v.to_string())));
        let wheel = |keys: BTreeMap<String, String>| {
            let info = r#"{"displayName":"P","nativePluginName":"FinalCutPro","layout":{"layoutModes":[{"modeName":"Main",
                "touchPages":[{"name":"T","displayName":"T","controls":[]}],
                "encoderPages":[{"name":"E","displayName":"E","controls":[{"rotateAction":"$FinalCutPro___NudgeHorizontally","pressAction":"$FinalCutPro___ResetNudgeHorizontally"}]}],
                "wheelPages":[{"name":"W","displayName":"W","templateName":"WheelToolGeneric2x1Vertical","parameters":{"adjustment":"","actions":"$FinalCutPro___SelectNextEdit"}}],
                "workspaces":[]}]}}"#;
            let original = crate::lp5::from_profile_info(info).unwrap();
            profile_from(&original, &|raw, direction| final_cut_shortcut(&keys, raw, direction)).profile
        };
        let p = wheel(keys);
        let item = &p.wheel_pages[0].items[0];
        let shortcut = |k: &str| Action::Shortcut { keys: k.into() };
        assert_eq!(item.right, Action::Sequence { steps: vec![shortcut("'"), shortcut("[")] });
        assert_eq!(item.left, Action::Sequence { steps: vec![shortcut(";"), shortcut("[")] });
        // the press of a nudge dial is empty, not amber
        assert_eq!(p.knob_pages[0].knobs[0].press, Action::None);
        // without the keys the dial stays amber rather than doing half of it
        let bare = wheel(BTreeMap::new());
        assert!(matches!(bare.wheel_pages[0].items[0].press, Action::Unavailable { .. }));
    }

    #[test]
    fn a_key_without_a_picture_gets_a_symbol_for_its_name_and_a_picture_that_is_there_stays() {
        let mut p = Profile::empty();
        let keys = &mut p.pages[0].keys;
        keys[0].label = "Select All".into();
        keys[1] = KeyBinding { label: "Select All".into(), icon: "own.png".into(), ..Default::default() };
        keys[2].label = "Edit Basics".into();
        assert_eq!(fill_symbols(&mut p), 1);
        let keys = &p.pages[0].keys;
        assert!(!keys[0].icon.is_empty());
        assert_eq!(keys[1].icon, "own.png");
        assert!(keys[2].icon.is_empty(), "a name no symbol fits stays without");
        assert_eq!(fill_symbols(&mut p), 0, "a second time changes nothing");
    }

    #[test]
    fn a_wheel_area_whose_command_turns_now_is_turned_and_a_plain_command_stays_a_tap() {
        let amber = |command: &str| KnobBinding { press: Action::Unavailable { command: command.into() }, ..Default::default() };
        let mut p = Profile::empty();
        p.wheel_pages = vec![WheelPage { items: vec![amber("$X___Dial"), amber("$X___Plain")], ..Default::default() }];
        let sc = |keys: &str| Action::Shortcut { keys: keys.into() };
        let key = |keys: &str| Some(sc(keys));
        let n = relink_with(&mut p, &mut |raw, d| match (raw, d) {
            ("$X___Dial", Some(d)) => key(if d < 0 { "left" } else { "right" }),
            ("$X___Dial", None) => key("space"),
            ("$X___Plain", _) => key("cmd+c"),
            _ => None,
        });
        assert_eq!(n, 2);
        let items = &p.wheel_pages[0].items;
        assert_eq!([&items[0].left, &items[0].right, &items[0].press], [&sc("left"), &sc("right"), &sc("space")]);
        assert_eq!([&items[1].left, &items[1].right, &items[1].press], [&Action::None, &Action::None, &sc("cmd+c")]);
    }

    #[test]
    fn the_jog_wheel_steps_frames_and_the_shuttle_plays_when_the_apps_keys_are_known() {
        let info = r#"{"displayName":"P","nativePluginName":"FinalCutPro","layout":{"layoutModes":[{"modeName":"Main",
            "touchPages":[{"name":"T","displayName":"T","controls":[]}],"encoderPages":[],
            "wheelPages":[{"name":"J","displayName":"Jog Wheel","templateName":"WheelToolShuttle","parameters":{}},
                          {"name":"S","displayName":"Shuttle","templateName":"FinalCutPro___WheelToolShuttle","parameters":{}}],
            "workspaces":[]}]}}"#;
        let original = crate::lp5::from_profile_info(info).unwrap();
        let keys: BTreeMap<String, String> =
            [("JumpToPreviousFrame", "left"), ("JumpToNextFrame", "right"), ("PlayPause", "space"), ("JogBackward", "j"), ("JogForward", "l"), ("Stop", "k")]
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .into();
        let p = profile_from(&original, &|raw, direction| final_cut_shortcut(&keys, raw, direction)).profile;
        let shortcut = |k: &str| Action::Shortcut { keys: k.into() };
        let (jog, shuttle) = (&p.wheel_pages[0].turn, &p.wheel_pages[1].turn);
        assert_eq!([&jog.left, &jog.right, &jog.press], [&shortcut("left"), &shortcut("right"), &shortcut("space")]);
        assert_eq!([&shuttle.left, &shuttle.right, &shuttle.press], [&shortcut("j"), &shortcut("l"), &shortcut("k")]);
        // one key missing: the wheel stays empty rather than half working
        let mut fewer = keys.clone();
        fewer.remove("Stop");
        let p = profile_from(&original, &|raw, direction| final_cut_shortcut(&fewer, raw, direction)).profile;
        assert_eq!(p.wheel_pages[1].turn.right, Action::None);
        assert_ne!(p.wheel_pages[0].turn.right, Action::None);
    }

    #[test]
    fn a_dial_of_the_profiles_own_turns_with_its_own_steps_and_the_macs_sound_keys_are_the_volume() {
        let info = r#"{"displayName":"P","nativePluginName":"Editor","layout":{"layoutModes":[{"modeName":"Main",
            "touchPages":[{"name":"T","displayName":"T","controls":[{"pressAction":"$@Generic___@ProfileAction___MUTE","fnPressAction":""}]}],
            "encoderPages":[{"name":"E","displayName":"E","controls":[
                {"rotateAction":"$@Generic___@MacroAdjustment___VOL","pressAction":"$@Generic___@MacroAdjustment___VOL"},
                {"rotateAction":"$@Generic___@MacroAdjustment___ZOOM","pressAction":""},
                {"rotateAction":"$@Generic___@MacroAdjustment___GONE","pressAction":""}]}],
            "wheelPages":[],"workspaces":[]}]},
            "macroAdjustments":[
              {"name":"VOL","displayName":"Mac Volume","actionsLeft":["L"],"actionsRight":["R"],"actionsReset":[],
               "actionEditorCommands":[{"name":"L","actionParameters":{"keyboardKey":"VolumeDown___1035___VolumeDown___"}},{"name":"R","actionParameters":{"keyboardKey":"VolumeUp___1035___VolumeUp___"}}]},
              {"name":"ZOOM","displayName":"Zoom","actionsLeft":["A","A"],"actionsRight":["B"],"actionsReset":[],
               "actionEditorCommands":[{"name":"A","actionParameters":{"keyboardKey":"ControlOrCommand+Shift+KeyF___1___x___"}},{"name":"B","actionParameters":{"keyboardKey":"ControlOrCommand+Shift+KeyS___1___x___"}}]}],
            "profileActions":[{"name":"$@Generic___@ProfileAction___MUTE","displayName":"Key: (Volume Mute)","actionParameters":{"parameters":{"keyboardKey":"VolumeMute___1035___VolumeMute___"}}}]}"#;
        let p = profile_from(&crate::lp5::from_profile_info(info).unwrap(), &no_keys).profile;
        let knobs = &p.knob_pages[0].knobs;
        // quieter to the left, louder to the right, and no reset: an empty press
        let (Action::Volume { step: left }, Action::Volume { step: right }) = (&knobs[0].left, &knobs[0].right) else { panic!("{:?}", knobs[0]) };
        assert!(*left < 0 && *right > 0);
        assert_eq!(knobs[0].press, Action::None);
        // its own shortcuts, two steps to the left
        assert!(matches!(&knobs[1].left, Action::Sequence { steps } if steps.len() == 2));
        assert!(matches!(knobs[1].right, Action::Shortcut { .. }));
        // a dial that is not in the file keeps its name
        assert!(matches!(knobs[2].right, Action::Unavailable { .. }));
        assert_eq!(p.pages[0].keys[0].action, Action::Mute);
    }

    #[test]
    fn a_new_shortcut_set_gives_amber_final_cut_keys_their_key_and_leaves_the_rest() {
        let mut p = Profile::general();
        let amber = |c: &str| Action::Unavailable { command: c.into() };
        p.pages[0].keys[0].action = amber("$FinalCutPro___ResetAdjustVolume");
        p.pages[0].keys[1].action = amber("$FinalCutPro___NoSuchCommand");
        p.pages[0].keys[2].action = amber("$CaptureOne___ResetExposure");
        p.pages[0].keys[3].action = Action::Shortcut { keys: "cmd+z".into() };
        p.knob_pages = vec![Page::empty("k", [0, 0, 0])];
        p.knob_pages[0].knobs[0].left = amber("$FinalCutPro___AdjustVolume");
        p.knob_pages[0].knobs[0].right = amber("$FinalCutPro___AdjustVolume");
        let keys: BTreeMap<String, String> = [("VolumeZero", "ctrl+alt+shift+v"), ("VolumeDown", "ctrl+-"), ("VolumeUp", "ctrl+=")]
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        assert_eq!(relink(&mut p, "FinalCutPro", &keys), 3);
        assert_eq!(p.pages[0].keys[0].action, Action::Shortcut { keys: "ctrl+alt+shift+v".into() });
        assert_eq!(p.knob_pages[0].knobs[0].left, Action::Shortcut { keys: "ctrl+-".into() });
        assert_eq!(p.knob_pages[0].knobs[0].right, Action::Shortcut { keys: "ctrl+=".into() });
        // no key for it, another app's, or set by hand: as it was
        assert_eq!(p.pages[0].keys[1].action, amber("$FinalCutPro___NoSuchCommand"));
        assert_eq!(p.pages[0].keys[2].action, amber("$CaptureOne___ResetExposure"));
        assert_eq!(p.pages[0].keys[3].action, Action::Shortcut { keys: "cmd+z".into() });
    }

    #[test]
    fn after_a_new_final_cut_set_every_key_does_the_command_it_did() {
        let map = |pairs: &[(&str, &str)]| pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<BTreeMap<_, _>>();
        let old = map(&[("Copy", "cmd+c"), ("Blade", "ctrl+alt+shift+a"), ("Fade", "ctrl+alt+shift+b"), ("Gone", "ctrl+alt+shift+c")]);
        let new = map(&[("Copy", "cmd+c"), ("Blade", "ctrl+alt+shift+b"), ("Fade", "ctrl+alt+shift+a")]);
        let mut p = Profile::general();
        let sc = |k: &str| Action::Shortcut { keys: k.into() };
        p.pages[0].keys[0].action = sc("ctrl+alt+shift+a");
        p.pages[0].keys[1].action = sc("ctrl+alt+shift+b");
        p.pages[0].keys[2].action = sc("cmd+c");
        p.pages[0].keys[3].action = sc("ctrl+alt+shift+c");
        assert_eq!(rekey(&mut p, &old, &new), 3);
        // the two that swapped keys still do their own command
        assert_eq!(p.pages[0].keys[0].action, sc("ctrl+alt+shift+b"));
        assert_eq!(p.pages[0].keys[1].action, sc("ctrl+alt+shift+a"));
        assert_eq!(p.pages[0].keys[2].action, sc("cmd+c"));
        assert_eq!(p.pages[0].keys[3].action, Action::Unavailable { command: "$FinalCutPro___Shortcuts___Gone".into() });
    }

    #[test]
    fn a_final_cut_volume_dial_without_a_press_puts_the_volume_back_when_pressed() {
        let info = r#"{"displayName":"P","nativePluginName":"FinalCutPro","layout":{"layoutModes":[{"modeName":"Main",
            "touchPages":[{"name":"T","displayName":"T","controls":[]}],
            "encoderPages":[{"name":"E","displayName":"E","controls":[
                {"rotateAction":"$FinalCutPro___AdjustVolume","pressAction":""},
                {"rotateAction":"$FinalCutPro___AdjustTimelineZoom","pressAction":""}]}],
            "wheelPages":[],"workspaces":[]}]}}"#;
        let p = profile_from(&crate::lp5::from_profile_info(info).unwrap(), &no_keys).profile;
        let knobs = &p.knob_pages[0].knobs;
        assert_eq!(knobs[0].press, Action::FinalCut { control: "volume_reset".into(), step: 0 });
        // another dial keeps its empty press
        assert_eq!(knobs[1].press, Action::None);
    }

    #[test]
    fn mouse_clicks_the_settings_window_and_the_clipboard_folder_come_over() {
        let info = r#"{"displayName":"P","nativePluginName":"Editor","layout":{"layoutModes":[{"modeName":"Main",
            "touchPages":[{"name":"T","displayName":"T","controls":[
                {"pressAction":"$@Generic___@MouseClick___AltLeft","fnPressAction":""},
                {"pressAction":"$@Generic___@MouseClickRight","fnPressAction":""},
                {"pressAction":"$@generic___@ActivateLoupedeckConfiguration","fnPressAction":""},
                {"pressAction":"$@Generic___#DynamicFolder___DynamicFolder#Loupedeck.GenericPlugin.ClipboardDynamicFolder","fnPressAction":""},
                {"pressAction":"$@Generic___#DynamicFolder___DynamicFolder#Some.Other.Folder","fnPressAction":""}]}],
            "encoderPages":[{"name":"E","displayName":"E","controls":[{"rotateAction":"$DefaultMac___Brightness","pressAction":""}]}],"wheelPages":[],"workspaces":[]}]}}"#;
        let p = profile_from(&crate::lp5::from_profile_info(info).unwrap(), &no_keys).profile;
        let keys = &p.pages[0].keys;
        assert_eq!(keys[0].action, Action::Click { button: "left".into(), with: "alt".into() });
        assert_eq!(keys[1].action, Action::Click { button: "right".into(), with: String::new() });
        assert_eq!(keys[2].action, Action::System { function: "ctnext_window".into() });
        assert_eq!(keys[3].action, Action::Clipboard);
        // a folder CTnext has nothing for keeps its name
        assert!(matches!(keys[4].action, Action::Unavailable { .. }));
        // the default profile's brightness dial: the Mac's own screen
        let dial = &p.knob_pages[0].knobs[0];
        assert_eq!(dial.left, Action::System { function: "brightness_down".into() });
        assert_eq!(dial.right, Action::System { function: "brightness_up".into() });
    }

    #[test]
    fn the_plug_ins_colour_wheel_pages_become_colour_wheels_of_the_right_wheel() {
        let info = r#"{"displayName":"P","nativePluginName":"FinalCutPro","layout":{"layoutModes":[{"modeName":"Main",
            "touchPages":[{"name":"T","displayName":"T","controls":[]}],"encoderPages":[],
            "wheelPages":[{"name":"A","displayName":"Midtones Wheel","templateName":"WheelToolColorWheelMidtones","parameters":{}},
                          {"name":"B","displayName":"Master","templateName":"FinalCutPro___WheelToolColorWheelMaster","parameters":{}},
                          {"name":"C","displayName":"Odd","templateName":"WheelToolColorWheelPurple","parameters":{}}],
            "workspaces":[]}]}}"#;
        let p = profile_from(&crate::lp5::from_profile_info(info).unwrap(), &no_keys).profile;
        let pages = &p.wheel_pages;
        assert_eq!((pages[0].layout, pages[0].colour_wheel), (WheelLayout::Colour, 2));
        assert_eq!((pages[1].layout, pages[1].colour_wheel), (WheelLayout::Colour, 0));
        // turning is that wheel's saturation, both ways
        assert!(
            matches!((&pages[0].turn.left, &pages[0].turn.right), (Action::FinalCut { control: l, step: a }, Action::FinalCut { control: r, step: b }) if l == "midtones_saturation" && l == r && *a < 0 && *b > 0)
        );
        // a wheel the plug-in does not have is a plain page
        assert_eq!(pages[2].layout, WheelLayout::List);
    }

    #[test]
    fn macros_that_call_macros_that_call_macros_do_not_take_for_ever() {
        // four macros of 200 steps, each step the next macro, the last one empty: without
        // a limit that is 200 × 200 × 200 calls for every key that names the first
        let steps = |to: &str| vec![format!("$@Generic___@Macro___{to}"); 200];
        let chain = |name: &str, to: &str| serde_json::json!({ "name": name, "displayName": name, "actions": steps(to), "actionEditorCommands": [] });
        let key = serde_json::json!({ "pressAction": "$@Generic___@Macro___A", "fnPressAction": "$@Generic___@Macro___A" });
        let turn = serde_json::json!({ "rotateAction": "$@Generic___@MacroAdjustment___T", "pressAction": "$@Generic___@MacroAdjustment___T" });
        let info = serde_json::json!({
            "displayName": "Slow", "nativePluginName": "Editor",
            "layout": { "layoutModes": [{ "modeName": "Main",
                "touchPages": (0..40).map(|i| serde_json::json!({ "name": format!("T{i}"), "displayName": "T", "controls": vec![key.clone(); 12] })).collect::<Vec<_>>(),
                "encoderPages": [{ "name": "E", "displayName": "E", "controls": vec![turn; 6] }],
                "wheelPages": [], "workspaces": [] }] },
            "macroCommands": [chain("A", "B"), chain("B", "C"), chain("C", "D"), serde_json::json!({ "name": "D", "displayName": "D", "actions": [], "actionEditorCommands": [] })],
            "macroAdjustments": [{ "name": "T", "displayName": "T", "actionsLeft": steps("A"), "actionsRight": steps("A"), "actionsReset": steps("A"), "actionEditorCommands": [] }],
        });
        let original = crate::lp5::from_profile_info(&info.to_string()).unwrap();
        let source = |work: usize| {
            let of = |kind: &str| -> Vec<&Part> { original.parts.iter().filter(|p| p.kind == kind).collect() };
            Source {
                touches: of("Schermtoetsen"),
                knobs: of("Draaiknoppen"),
                wheels: vec![],
                workspaces: vec![],
                macros: of("Macro"),
                turns: of("Draaimacro"),
                own: vec![],
                pictures: &original.pictures,
                designs: &original.designs,
                app_keys: &no_keys,
                work: std::cell::Cell::new(work),
            }
        };
        // the work that one key asks for is more than the whole profile's allowance…
        let s = source(usize::MAX);
        s.command("$@Generic___@Macro___C", None, 2);
        let one_level = usize::MAX - s.work.get();
        assert!(one_level > 100 && one_level.pow(3) > MAX_WORK * 10, "{one_level}");
        // …so the import stops working things out, and still gives a profile
        let made = profile_from(&original, &no_keys);
        assert_eq!(made.profile.pages.len(), 40);
    }

    #[test]
    fn a_command_without_a_key_borrows_the_key_of_the_command_that_does_the_same() {
        let mut keys = BTreeMap::from([("Down".to_string(), "down".to_string())]);
        assert_eq!(final_cut_shortcut(&keys, "$FinalCutPro___Shortcuts___NextClip", None).as_deref(), Some("down"));
        // without that key there is nothing to borrow
        assert_eq!(final_cut_shortcut(&keys, "$FinalCutPro___Shortcuts___PreviousClip", None), None);
        // its own key goes first
        keys.insert("NextClip".into(), "cmd+down".into());
        assert_eq!(final_cut_shortcut(&keys, "$FinalCutPro___Shortcuts___NextClip", None).as_deref(), Some("cmd+down"));
        assert_eq!(final_cut_shortcut(&BTreeMap::new(), "$FinalCutPro___ExitFullscreen", None).as_deref(), Some("escape"));
    }

    #[test]
    fn a_key_to_a_page_of_colour_dials_also_shows_that_correction_in_final_cut() {
        let dial = |control: &str| KnobBinding { right: Action::FinalCut { control: control.into(), step: 1 }, ..Default::default() };
        let go = |steps: Vec<Action>| KeyBinding { action: Action::Sequence { steps }, ..Default::default() };
        let colour = || Action::Shortcut { keys: "cmd+6".into() };
        let mut profile = Profile::general();
        profile.knob_pages = vec![Page::empty("wheels", [0; 3]), Page::empty("mouse", [0; 3]), Page::empty("mixed", [0; 3])];
        profile.knob_pages[0].knobs = vec![dial("temperature"), dial("adj_contrast"), dial("tint")];
        profile.knob_pages[2].knobs = vec![dial("temperature"), dial("adj_contrast")];
        profile.pages = vec![Page::empty("keys", [0; 3]), Page::empty("board", [0; 3]), Page::empty("curves", [0; 3])];
        profile.pages[1].keys = vec![KeyBinding { action: Action::FinalCut { control: "add_board".into(), step: 0 }, ..Default::default() }];
        profile.pages[2].keys =
            ["add_curves", "add_huesat"].map(|c| KeyBinding { action: Action::FinalCut { control: c.into(), step: 0 }, ..Default::default() }).to_vec();
        profile.pages[0].keys = vec![
            go(vec![colour(), Action::GotoKnobPage { page: 0 }]),
            go(vec![colour(), Action::GotoPage { page: 1 }, Action::GotoKnobPage { page: 1 }]),
            go(vec![colour(), Action::GotoPage { page: 2 }, Action::GotoKnobPage { page: 1 }]),
            go(vec![colour(), Action::GotoKnobPage { page: 2 }]),
            go(vec![colour(), Action::GotoKnobPage { page: 99 }]),
            go(vec![Action::Shortcut { keys: "cmd+7".into() }, Action::GotoKnobPage { page: 0 }]),
        ];
        let actions = |p: &Profile| p.pages[0].keys.iter().map(|k| k.action.clone()).collect::<Vec<_>>();
        let before = actions(&profile);
        show_corrections(&mut profile, "cmd+6");
        let shown = |k: usize| match &profile.pages[0].keys[k].action {
            Action::Sequence { steps } => steps.iter().find_map(|s| if let Action::FinalCut { control, .. } = s { Some(control.clone()) } else { None }),
            _ => None,
        };
        // most dials on the wheels: the wheels; no dials of Final Cut: what the key page adds
        assert_eq!(shown(0).as_deref(), Some("show_wheels"));
        assert_eq!(shown(1).as_deref(), Some("show_board"));
        // two kinds to add, as many dials of one kind as of another, a page that is not
        // there, another shortcut: left as they were
        assert_eq!(actions(&profile)[2..], before[2..]);
        // and a second time changes nothing more
        let once = actions(&profile);
        show_corrections(&mut profile, "cmd+6");
        assert_eq!(actions(&profile), once);
    }

    #[test]
    fn a_key_to_the_colour_board_gets_dials_for_the_board_itself() {
        let drag = KnobBinding { right: Action::Mouse { dx: 2, dy: 0, drag: true }, ..Default::default() };
        let tab = |keys: &str| KeyBinding { action: Action::Shortcut { keys: keys.into() }, ..Default::default() };
        let mut profile = Profile::general();
        profile.knob_pages = vec![Page::empty("mouse", [0; 3])];
        profile.knob_pages[0].knobs = vec![drag];
        profile.knob_pages[0].group = "Color".into();
        profile.pages = vec![Page::empty("keys", [0; 3]), Page::empty("board", [0; 3])];
        profile.pages[0].keys = vec![KeyBinding {
            action: Action::Sequence {
                steps: vec![Action::FinalCut { control: "show_board".into(), step: 0 }, Action::GotoPage { page: 1 }, Action::GotoKnobPage { page: 0 }],
            },
            ..Default::default()
        }];
        profile.pages[1].keys = vec![tab("cmd+ctrl+c"), tab("cmd+ctrl+s"), tab("cmd+ctrl+e"), tab("cmd+x")];
        let tabs = [Some("cmd+ctrl+c".to_string()), Some("cmd+ctrl+s".to_string()), None];
        board_dials(&mut profile, &tabs);
        // three pages of dials came, in the group of the ones they stand in for, and
        // every dial is one of Final Cut's colour board
        assert_eq!(profile.knob_pages.len(), 4);
        for page in &profile.knob_pages[1..] {
            assert_eq!(page.group, "Color");
            let on_board = |a: &Action| matches!(a, Action::FinalCut { control, .. } if matches!(crate::finalcut::place(control), Some(crate::finalcut::Place::Board { .. })));
            assert!(page.knobs.iter().filter(|k| k.right != Action::None).count() >= 4);
            assert!(
                page.knobs
                    .iter()
                    .filter(|k| k.right != Action::None)
                    .all(|k| on_board(&k.left) && on_board(&k.right) && on_board(&k.press) && k.left != k.right)
            );
        }
        // the key goes to the first of them, and a key that switches tab to its own
        let goes = |a: &Action| match a {
            Action::Sequence { steps } => steps.iter().rev().find_map(|s| if let Action::GotoKnobPage { page } = s { Some(*page) } else { None }),
            _ => None,
        };
        assert_eq!(goes(&profile.pages[0].keys[0].action), Some(1));
        assert_eq!(goes(&profile.pages[1].keys[1].action), Some(2));
        // a tab whose key is not known, and another key, stay as they were
        assert_eq!(profile.pages[1].keys[2].action, Action::Shortcut { keys: "cmd+ctrl+e".into() });
        assert_eq!(profile.pages[1].keys[3].action, Action::Shortcut { keys: "cmd+x".into() });
        // a second time adds nothing
        board_dials(&mut profile, &tabs);
        assert_eq!(profile.knob_pages.len(), 4);
    }

    #[test]
    fn the_page_of_the_curves_gets_dials_and_keys_for_them() {
        let key = |action: Action| KeyBinding { action, ..Default::default() };
        let mut profile = Profile::general();
        profile.knob_pages = vec![Page::empty("mouse", [0; 3])];
        profile.pages = vec![Page::empty("keys", [0; 3]), Page::empty("curves", [0; 3])];
        profile.pages[1].group = "Color".into();
        profile.pages[1].keys[0] = key(Action::Back);
        profile.pages[1].keys[8] = key(Action::FinalCut { control: "add_curves".into(), step: 0 });
        profile.pages[0].keys[0] =
            key(Action::Sequence { steps: vec![Action::Shortcut { keys: "cmd+6".into() }, Action::GotoPage { page: 1 }, Action::GotoKnobPage { page: 0 }] });
        profile.pages[0].keys[1] = key(Action::Sequence { steps: vec![Action::GotoPage { page: 0 }] });
        let other = profile.pages[0].keys[1].action.clone();
        curve_dials(&mut profile);
        // three pages of dials in the page's group, every dial on an end of a curve
        assert_eq!(profile.knob_pages.len(), 4);
        let on_curve =
            |a: &Action| matches!(a, Action::FinalCut { control, .. } if matches!(crate::finalcut::place(control), Some(crate::finalcut::Place::Curve { .. })));
        for page in &profile.knob_pages[1..] {
            assert_eq!(page.group, "Color");
            let used: Vec<_> = page.knobs.iter().filter(|k| k.right != Action::None).collect();
            assert!(used.len() >= 4 && used.iter().all(|k| on_curve(&k.left) && on_curve(&k.right) && on_curve(&k.press) && k.left != k.right));
        }
        // the key to the page shows the curves and brings their dials, not the old ones
        let Action::Sequence { steps } = &profile.pages[0].keys[0].action else { panic!() };
        assert!(steps.contains(&Action::FinalCut { control: "show_curves".into(), step: 0 }));
        assert_eq!(steps.iter().filter_map(|s| if let Action::GotoKnobPage { page } = s { Some(*page) } else { None }).collect::<Vec<_>>(), [1]);
        assert_eq!(profile.pages[0].keys[1].action, other);
        // three free keys of the page lead to the three pages of dials; the first key
        // and the key that was there stay
        let leads: Vec<usize> = profile.pages[1]
            .keys
            .iter()
            .filter_map(|k| match &k.action {
                Action::Sequence { steps } => steps.iter().find_map(|s| if let Action::GotoKnobPage { page } = s { Some(*page) } else { None }),
                _ => None,
            })
            .collect();
        assert_eq!(leads, [1, 2, 3]);
        assert_eq!(profile.pages[1].keys[0].action, Action::Back);
        assert_eq!(profile.pages[1].keys[8].action, Action::FinalCut { control: "add_curves".into(), step: 0 });
        // a second time, and a profile without such a page: nothing more
        let before = profile.knob_pages.len();
        curve_dials(&mut profile);
        assert_eq!(profile.knob_pages.len(), before);
        let mut plain = Profile::general();
        let pages = plain.knob_pages.len();
        curve_dials(&mut plain);
        assert_eq!(plain.knob_pages.len(), pages);
    }

    #[test]
    fn a_key_of_the_originals_own_shortcut_set_becomes_the_key_of_the_command_it_meant() {
        // (the original's set has volume up on Command-Shift-P; the profile names it)
        let info = r#"{"displayName":"FCP","nativePluginName":"FinalCutPro",
            "layout":{"layoutModes":[{"modeName":"Main",
              "touchPages":[{"name":"T1","displayName":"Keys","controls":[
                 {"pressAction":"$@Generic___@ProfileAction___UP","fnPressAction":""},
                 {"pressAction":"$@Generic___@ProfileAction___OTHER","fnPressAction":""}]}],
              "encoderPages":[{"name":"E1","displayName":"Dials","controls":[{"rotateAction":"$@Generic___@MacroAdjustment___VOL","pressAction":""}]}],
              "wheelPages":[],"workspaces":[]}],"roundPage":null,"squarePage":null},
            "macroAdjustments":[{"name":"VOL","displayName":"Volume","actionsLeft":["L"],"actionsRight":["R"],"actionsReset":[],
               "actionEditorCommands":[{"name":"L","actionParameters":{"keyboardKey":"ControlOrCommand+Shift+KeyE___1___x___"}},{"name":"R","actionParameters":{"keyboardKey":"ControlOrCommand+Shift+KeyP___1___x___"}}]}],
            "profileActions":[
               {"name":"$@Generic___@ProfileAction___UP","displayName":"Raise Volume 1db","actionParameters":{"parameters":{"keyboardKey":"ControlOrCommand+Shift+KeyP___1___x___"}}},
               {"name":"$@Generic___@ProfileAction___DOWN","displayName":"Lower Volume 1db","actionParameters":{"parameters":{"keyboardKey":"ControlOrCommand+Shift+KeyE___1___x___"}}},
               {"name":"$@Generic___@ProfileAction___OTHER","displayName":"Something of mine","actionParameters":{"parameters":{"keyboardKey":"ControlOrCommand+Shift+KeyQ___1___x___"}}}]}"#;
        let original = crate::lp5::from_profile_info(info).unwrap();
        let keys = command_set_keys(&serde_json::json!({
            "VolumeUp": { "characterString": "=", "modifiers": "control" },
            "VolumeDown": { "characterString": "-", "modifiers": "control" },
        }));
        let made = profile_from(&original, &|raw, direction| final_cut_shortcut(&keys, raw, direction)).profile;
        // the dial and the key press the keys Final Cut has for volume down and up
        let dial = &made.knob_pages[0].knobs[0];
        assert_eq!((&dial.left, &dial.right), (&Action::Shortcut { keys: keys["VolumeDown"].clone() }, &Action::Shortcut { keys: keys["VolumeUp"].clone() }));
        assert_eq!(made.pages[0].keys[0].action, Action::Shortcut { keys: keys["VolumeUp"].clone() });
        // a dial known by its name alone, as an older file has it (keys, no names)
        let older = info.replace("Raise Volume 1db", "A").replace("Lower Volume 1db", "B");
        let made_older = profile_from(&crate::lp5::from_profile_info(&older).unwrap(), &|raw, direction| final_cut_shortcut(&keys, raw, direction)).profile;
        assert_eq!(made_older.knob_pages[0].knobs[0].right, Action::Shortcut { keys: keys["VolumeUp"].clone() });
        assert_eq!(made_older.pages[0].keys[0].action, Action::Shortcut { keys: "cmd+shift+p".into() });
        // an action of the person's own under another name keeps its own key, and so
        // does everything when the command's key is not known
        assert_eq!(made.pages[0].keys[1].action, Action::Shortcut { keys: "cmd+shift+q".into() });
        let without = profile_from(&original, &no_keys).profile;
        assert_eq!(without.pages[0].keys[0].action, Action::Shortcut { keys: "cmd+shift+p".into() });
    }

    #[test]
    fn a_key_to_the_dials_of_one_colour_wheel_puts_that_wheel_on_the_wheels_screen() {
        let dial = |control: &str| KnobBinding { right: Action::FinalCut { control: control.into(), step: 1 }, ..Default::default() };
        let colour = |which: u8| WheelPage { layout: WheelLayout::Colour, colour_wheel: which, ..Default::default() };
        let key = |page: usize| KeyBinding {
            action: Action::Sequence { steps: vec![Action::FinalCut { control: "show_wheels".into(), step: 0 }, Action::GotoKnobPage { page }] },
            ..Default::default()
        };
        let mut profile = Profile::general();
        profile.wheel_pages = vec![WheelPage::default(), colour(0), colour(1), colour(1)];
        profile.knob_pages = vec![Page::empty("shadows", [0; 3]), Page::empty("mixed", [0; 3]), Page::empty("general", [0; 3])];
        profile.knob_pages[0].knobs = vec![dial("shadows_saturation"), dial("shadows_red"), dial("temperature")];
        profile.knob_pages[1].knobs = vec![dial("shadows_saturation"), dial("midtones_red")];
        profile.knob_pages[2].knobs = vec![dial("temperature"), dial("global_saturation")];
        profile.pages = vec![Page::empty("keys", [0; 3])];
        profile.pages[0].keys = vec![key(0), key(1), key(2), key(9)];
        wheels_for_dials(&mut profile);
        let wheel = |k: usize| match &profile.pages[0].keys[k].action {
            Action::Sequence { steps } => steps.iter().find_map(|s| if let Action::GotoWheelPage { page } = s { Some(*page) } else { None }),
            _ => None,
        };
        // the first colour wheel page of that wheel; none where the dials are of two
        // wheels, or the page is not there
        assert_eq!([wheel(0), wheel(1), wheel(2), wheel(3)], [Some(2), None, Some(1), None]);
        // a second time adds nothing
        let before = profile.pages[0].keys[0].action.clone();
        wheels_for_dials(&mut profile);
        assert_eq!(profile.pages[0].keys[0].action, before);
    }

    #[test]
    fn a_dial_of_the_profiles_own_that_scrolls_scrolls_the_way_it_is_turned() {
        // (from the original Capture One profile: "Zoom In/Out" is the mouse wheel)
        let info = r#"{"displayName":"P","nativePluginName":"Editor","layout":{"layoutModes":[{"modeName":"Main",
            "touchPages":[{"name":"T","displayName":"T","controls":[]}],
            "encoderPages":[{"name":"E","displayName":"E","controls":[{"rotateAction":"$@Generic___@MacroAdjustment___ZOOM","pressAction":""},
                                                                      {"rotateAction":"$@Generic___@MacroAdjustment___OTHER","pressAction":""}]}],
            "wheelPages":[],"workspaces":[]}]},
            "macroAdjustments":[{"name":"ZOOM","displayName":"Zoom In/Out","actionsLeft":["$@generic___@MouseWheel"],"actionsRight":["$@generic___@MouseWheel"],"actionsReset":[]},
                                {"name":"OTHER","displayName":"Other","actionsLeft":["$Editor___Unknown"],"actionsRight":["$@generic___@KeyboardShortcut___ArrowRight"],"actionsReset":[]}]}"#;
        let made = profile_from(&crate::lp5::from_profile_info(info).unwrap(), &no_keys).profile;
        let zoom = &made.knob_pages[0].knobs[0];
        assert!(matches!(zoom.left, Action::Scroll { .. }) && matches!(zoom.right, Action::Scroll { .. }) && zoom.left != zoom.right, "{zoom:?}");
        assert_eq!(zoom.label, "Zoom In/Out");
        // a step that cannot be done either way stays by name, and a key stays a key
        let other = &made.knob_pages[0].knobs[1];
        assert_eq!(other.left, Action::Unavailable { command: "$Editor___Unknown".into() });
        assert_eq!(other.right, Action::Shortcut { keys: "right".into() });
    }

    #[test]
    fn a_profile_for_an_app_without_a_plug_in_is_for_that_app() {
        let mut original = sample();
        (original.plugin, original.app, original.bundle) = (String::new(), "DaVinci Resolve".into(), "com.blackmagic-design.davinciresolve".into());
        let app = profile_from(&original, &no_keys).profile.app;
        let front = |bundle: &str| crate::actions::FrontApp { name: "x".into(), path: String::new(), bundle: bundle.into() };
        assert!(crate::actions::app_matches(&app, &front("com.blackmagic-design.davinciresolve")));
        assert!(!crate::actions::app_matches(&app, &front("com.apple.Safari")));
        // without a fixed name: the app's name; the profile for everything stays that
        original.bundle = String::new();
        assert_eq!(profile_from(&original, &no_keys).profile.app, "DaVinci Resolve");
        original.plugin = "DefaultMac".into();
        assert_eq!(profile_from(&original, &no_keys).profile.app, "");
    }

    #[test]
    fn a_premiere_profile_comes_forward_with_every_premiere_of_today() {
        let front = |bundle: &str, name: &str| crate::actions::FrontApp { name: name.into(), path: String::new(), bundle: bundle.into() };
        let today = front("com.adobe.PremierePro.25", "Adobe Premiere Pro 2025");
        let mut original = sample();
        (original.plugin, original.app) = ("PremierePro".into(), "Adobe Premiere Pro CC".into());
        let app = profile_from(&original, &no_keys).profile.app;
        assert!(crate::actions::app_matches(&app, &today));
        assert!(!crate::actions::app_matches(&app, &front("com.adobe.Photoshop", "Adobe Photoshop 2025")));
        // a profile imported before: its bare name never matched; after loading it does
        let mut earlier = profile_from(&original, &no_keys).profile;
        earlier.app = "Adobe Premiere Pro CC".into();
        assert!(!crate::actions::app_matches(&earlier.app, &today));
        earlier.normalise();
        assert!(crate::actions::app_matches(&earlier.app, &today));
        // an app picked from the list, or another app, stays as chosen
        for kept in ["/Applications/Adobe Premiere Pro 2025/Adobe Premiere Pro 2025.app", "Adobe Premiere Rush", "Safari"] {
            assert_eq!(premiere_by_name(kept), None, "{kept}");
        }
    }

    #[test]
    fn the_keys_of_the_number_pad_and_other_names_of_keys_are_known() {
        for (spec, keys) in [("ControlOrCommand+Equals", "cmd+="), ("Shift+Back", "shift+delete"), ("Add", "numplus"), ("Subtract", "numminus")] {
            assert_eq!(shortcut(spec).as_deref(), Some(keys), "{spec}");
        }
        assert_ne!(shortcut("Add"), shortcut("Equals"));
    }

    #[test]
    fn a_resolve_profile_gets_a_wheel_with_jog_shuttle_and_scroll_per_workspace() {
        let key = |keys: &str| Action::Shortcut { keys: keys.into() };
        let frames = |group: &str| WheelPage {
            name: "Navigation".into(),
            group: group.into(),
            turn: KnobBinding { left: key("left"), right: key("right"), ..Default::default() },
            ..Default::default()
        };
        let mut profile = Profile::general();
        profile.app = "bundle:com.blackmagic-design.davinciresolve|DaVinci Resolve".into();
        profile.wheel_pages =
            vec![frames("Edit"), WheelPage { name: "Clock".into(), group: "Home".into(), ..Default::default() }, frames("Color"), frames("Edit")];
        profile.wheel_defaults = [(0, 0), (1, 1), (2, 2)].into();
        profile.pages[0].keys[0].action = Action::Sequence { steps: vec![Action::GotoWheelPage { page: 2 }] };
        resolve_wheels(&mut profile);
        // one new page after the first frame-stepping page of each workspace, in its group
        let names: Vec<(&str, &str)> = profile.wheel_pages.iter().map(|w| (w.name.as_str(), w.group.as_str())).collect();
        assert_eq!(names.len(), 6);
        assert_eq!((names[1].1, names[4].1), ("Edit", "Color"));
        assert!(names[1].0 == names[4].0 && names[1].0 != "Navigation");
        // its areas: three ways of turning that differ, and one that only plays
        let page = &profile.wheel_pages[1];
        let turns: Vec<_> = page.items.iter().filter(|i| i.right != Action::None).map(|i| (&i.left, &i.right)).collect();
        assert_eq!(turns.len(), 3);
        assert!(turns.iter().all(|(l, r)| l != r) && turns[0] != turns[1] && turns[1] != turns[2] && turns[0] != turns[2]);
        assert_eq!(page.items.iter().filter(|i| i.right == Action::None && i.press != Action::None).count(), 1);
        // what pointed at a later wheel page still points at it
        assert_eq!(profile.pages[0].keys[0].action, Action::Sequence { steps: vec![Action::GotoWheelPage { page: 3 }] });
        assert_eq!(profile.wheel_defaults.get(&2), Some(&3));
        assert_eq!(profile.wheel_defaults.get(&0), Some(&0));
        // a second time, and another app's profile: nothing
        resolve_wheels(&mut profile);
        assert_eq!(profile.wheel_pages.len(), 6);
        let mut other = Profile::general();
        other.wheel_pages = vec![frames("Edit")];
        resolve_wheels(&mut other);
        assert_eq!(other.wheel_pages.len(), 1);
    }

    #[test]
    fn the_colour_pages_of_a_resolve_profile_get_dials_and_a_wheel_for_resolves_own_controls() {
        let drag = KnobBinding { right: Action::Mouse { dx: 2, dy: 0, drag: true }, ..Default::default() };
        let mut profile = Profile::general();
        profile.app = "bundle:com.blackmagic-design.davinciresolve|DaVinci Resolve".into();
        profile.pages = vec![Page::empty("edit", [0; 3]), Page::empty("colour", [0; 3])];
        profile.knob_pages = vec![Page::empty("edit dials", [0; 3]), Page::empty("colour dials", [0; 3])];
        profile.knob_pages[1].knobs[0] = drag.clone();
        profile.knob_pages[1].group = "Color".into();
        profile.wheel_pages = vec![WheelPage::default(), WheelPage { name: "Mouse".into(), group: "Color".into(), turn: drag, ..Default::default() }];
        profile.knob_defaults = [(0, 0), (1, 1)].into();
        profile.wheel_defaults = [(0, 0), (1, 1)].into();
        resolve_colour(&mut profile);
        // five pages of dials in the colour workspace, each dial one of Resolve's controls
        let new = &profile.knob_pages[2..];
        assert_eq!(new.len(), 5);
        let controls: Vec<&str> = new
            .iter()
            .flat_map(|p| p.knobs.iter())
            .filter_map(|k| match (&k.left, &k.right, &k.press) {
                (Action::Resolve { control: l, step: sl }, Action::Resolve { control: r, step: sr }, Action::Resolve { control: p, step: 0 })
                    if l == r && r == p && sl < &0 && sr > &0 =>
                {
                    Some(r.as_str())
                }
                _ => None,
            })
            .collect();
        assert!(new.iter().all(|p| p.group == "Color"));
        // every control of Resolve is on exactly one dial
        let mut once: Vec<&str> = controls.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!((controls.len(), once.len()), (crate::resolve::CONTROLS.len(), crate::resolve::CONTROLS.len()));
        assert!(controls.iter().all(|c| crate::resolve::index(c).is_some()));
        // the colour page starts with the new dials and the new wheel, the edit page not
        assert_eq!((profile.default_knobs(1), profile.default_knobs(0)), (2, 0));
        let wheel = profile.default_wheel(1).unwrap();
        assert!(wheel == profile.wheel_pages.len() - 1 && profile.wheel_pages[wheel].group == "Color");
        assert_eq!(profile.default_wheel(0), Some(0));
        // a second time, and a profile of another app: nothing
        let (dials, wheels) = (profile.knob_pages.len(), profile.wheel_pages.len());
        resolve_colour(&mut profile);
        assert_eq!((profile.knob_pages.len(), profile.wheel_pages.len()), (dials, wheels));
        let mut other = Profile::general();
        other.knob_pages = vec![Page::empty("x", [0; 3])];
        other.knob_pages[0].knobs[0] = KnobBinding { right: Action::Mouse { dx: 2, dy: 0, drag: true }, ..Default::default() };
        resolve_colour(&mut other);
        assert_eq!(other.knob_pages.len(), 1);
    }

    #[test]
    fn no_page_of_an_import_has_the_colour_that_says_not_available() {
        // the page colour nearest to the amber is the one that is never used
        let far = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).map(|(x, y)| (i32::from(*x) - i32::from(y)).abs()).sum::<i32>();
        let nearest = PALETTE.iter().copied().min_by_key(|c| far(*c, UNAVAILABLE)).unwrap();
        for n in 0..40 {
            let colour = page_colour(n);
            assert!(PALETTE.contains(&colour) && colour != nearest, "page {n}: {colour:?}");
        }
        // and the pages still differ from their neighbours
        assert_ne!(page_colour(2), page_colour(3));
    }

    #[test]
    fn a_picture_the_file_holds_for_a_key_is_on_that_key() {
        // (a real PNG, one pixel: what is stored must be a picture)
        let png: Vec<u8> = {
            let mut out = Vec::new();
            let mut e = png::Encoder::new(&mut out, 1, 1);
            e.set_color(png::ColorType::Rgba);
            e.write_header().unwrap().write_image_data(&[1, 2, 3, 255]).unwrap();
            out
        };
        let mut original = sample();
        // (the file writes the command in other capitals than the layout does)
        original.pictures.insert("$@generic___@macro___m1".into(), png.clone());
        original.pictures.insert("$editor___shortcuts___copyattributes".into(), b"no picture".to_vec());
        let mut profile = profile_from(&original, &no_keys).profile;
        let stored = store_pictures(&mut profile, &original.pictures, crate::icons::store_picture);
        assert_eq!(stored, 1);
        let keys = &profile.pages[at(&profile.pages, "Basics")].keys;
        // the key of that macro shows the picture alone, kept in CTnext's own folder
        assert!(std::path::Path::new(&keys[2].icon).starts_with(crate::icons::icons_dir()), "{}", keys[2].icon);
        assert_eq!(std::fs::read(&keys[2].icon).unwrap(), png);
        assert_eq!(keys[2].style, crate::config::KeyStyle::IconOnly);
        // what is no picture leaves the key as it would have been, and no key is left
        // naming a picture that was not stored
        assert!(keys[4].icon.is_empty() && keys[4].style == Default::default());
        assert!(profile.pages.iter().flat_map(|p| &p.keys).all(|k| !k.icon.starts_with(PICTURE)));
        // nothing kept: no key has one; and a second time changes nothing
        let mut again = profile_from(&original, &no_keys).profile;
        assert_eq!(store_pictures(&mut again, &original.pictures, |_| None), 0);
        assert!(again.pages.iter().flat_map(|p| &p.keys).all(|k| k.icon.is_empty() || k.icon.starts_with("tabler:")));
        assert_eq!(store_pictures(&mut profile, &original.pictures, crate::icons::store_picture), 0);
    }

    /// The look the person made for a key in the original's own editor: its colour, its
    /// text and its drawing in the key's ink; without one the key is as before.
    #[test]
    fn a_key_gets_the_look_its_owner_made_for_it() {
        let plain = profile_from(&sample(), &no_keys).profile;
        let mut original = sample();
        let command = "$@generic___@keyboardshortcut___controlorcommand+keya";
        let png =
            crate::icons::drawing_png(r#"<svg width="32" height="32" xmlns="http://www.w3.org/2000/svg"><rect x="4" y="4" width="24" height="24"/></svg>"#)
                .unwrap();
        original.pictures.insert(crate::lp5::design_picture(command), png.clone());
        let look = crate::lp5::Design { color: [10, 150, 20], drawing: true, text: Some("Mine".into()) };
        original.designs.insert(command.into(), look.clone());
        // (one for a command that cannot run yet)
        original.designs.insert("$@generic___@macro___m1".into(), crate::lp5::Design { drawing: false, text: Some("Not yet".into()), ..look });
        let mut profile = profile_from(&original, &no_keys).profile;
        assert_eq!(store_pictures(&mut profile, &original.pictures, crate::icons::store_picture), 1);
        let page = at(&profile.pages, "Basics");
        let i = profile.pages[page].keys.iter().position(|k| k.icon_tint && k.label == "Mine").unwrap();
        let (key, before) = (&profile.pages[page].keys[i], &plain.pages[page].keys[i]);
        assert_eq!(key.color, [10, 150, 20]);
        assert_ne!(key.color, before.color);
        assert_eq!(std::fs::read(&key.icon).unwrap(), png);
        // what it does is what it did
        assert_eq!(key.action, before.action);
        // a command that cannot run yet keeps the colour that says so, with their text
        let (open, was) = (&profile.pages[page].keys[2], &plain.pages[page].keys[2]);
        assert_eq!((open.color, open.label.as_str()), (was.color, "Not yet"));
        // a key without a look is as it was
        let (other, was) = (&profile.pages[page].keys[0], &plain.pages[page].keys[0]);
        assert_eq!((other.color, &other.label, &other.icon), (was.color, &was.label, &was.icon));
    }

    #[test]
    fn a_premiere_command_is_read_apart_into_words() {
        for (id, name) in [
            ("global_cmd.edit.selectall", "Select All"),
            ("global_cmd.edit.pasteattributes", "Paste Attributes"),
            ("global_cmd.clip.enable", "Clip Enable"),
            ("global_cmd.tools.06razor", "Razor"),
            ("global_cmd.tlnav.toggle.target.audio.2", "Toggle Target Audio 2"),
            ("global_cmd.clip.audiooptions.nudgevolumedown3", "Clip Audio Options Nudge Volume Down 3"),
        ] {
            assert_eq!(words(&format!("$PremierePro___Commands___{id}")), name);
        }
        // a long one is cut off, not left out
        assert!(words("$PremierePro___Commands___global_cmd.marker.setsequenceinoutmarkeraroundtargetclip").starts_with("Marker Set Sequence In Out"));
        // a part we cannot read apart keeps the plain name, as before; nonsense is no name
        assert_eq!(words("$PremierePro___Commands___global_cmd.edit.zzzunknownzzz"), "zzzunknownzzz");
        let long = "x".repeat(500);
        for odd in ["", ".", "a..b", long.as_str(), "cmd.\u{e9}t\u{e9}"] {
            assert_eq!(premiere_name(odd), None, "{odd:?}");
        }
    }

    #[test]
    fn a_final_cut_command_gets_one_of_our_symbols_and_another_apps_none() {
        let (icon, white) = symbol("$FinalCutPro___Shortcuts___CopyAttributes", "");
        assert!(icon.starts_with("tabler:") && white);
        assert_eq!(symbol("$FinalCutPro___TrimStart", "").0, symbol("$FinalCutPro___Shortcuts___TrimStart", "").0);
        for none in ["$Editor___Shortcuts___CopyAttributes", "$FinalCutPro___Shortcuts___SomethingNew", "", "$@Generic___@Macro___M1"] {
            assert_eq!(symbol(none, "Something"), (String::new(), false), "{none}");
        }
        // a macro of the person's own gets one by what it is called
        assert!(symbol("$@Generic___@Macro___M1", "Play/Pause").0.starts_with("tabler:"));
    }

    #[test]
    fn a_command_that_is_a_code_gets_no_name_and_one_with_words_keeps_them() {
        for code in [
            "$CaptureOne___1ee2a8d0-2512-41d5-985e-5d3393e331de",
            "$@Generic___@MacroAdjustment___A4B7EDE9703F414992733B6B944C4307",
            "{6d7fdc4f-705c-4bb6-bb4d-ed0321fe07ca}",
        ] {
            assert_eq!(words(code), "", "{code}");
        }
        // names that happen to be made of the letters a to f, or are short, stay
        for (name, shown) in [
            ("$FinalCutPro___Shortcuts___CopyAttributes", "Copy Attributes"),
            ("$X___Fade", "Fade"),
            ("$X___Rate2", "Rate 2"),
            ("$X___AddedFacade", "Added Facade"),
        ] {
            assert_eq!(words(name), shown);
        }
    }

    #[test]
    fn a_key_the_original_names_by_its_place_is_a_shortcut() {
        // (from a tester's profile: a dial with Command-Shift and the two keys that are
        // minus and plus on a German keyboard; here no keyboard is known: American)
        let (left, right) = (shortcut("Command+Shift+Oem2"), shortcut("Command+Shift+Oem6"));
        assert!(left.is_some() && right.is_some() && left != right, "{left:?} {right:?}");
        let (mods, key) = crate::actions::parse_shortcut(&left.unwrap_or_default());
        assert!(mods == ["cmd", "shift"] && crate::actions::key_known(&key));
        // with a keyboard known, the name is what that keyboard has at the place
        assert_eq!(key_at(Some('+'), "]"), "plus");
        assert_eq!(key_at(Some('Ü'), "["), "ü");
        assert_eq!(key_at(None, "["), "[");
        for odd in ["Oem", "Oem99", "OemClear", "oem2"] {
            assert_eq!(by_place(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_plus_in_final_cuts_list_is_the_plus_key_and_not_the_one_of_the_number_pad() {
        // (the German standard set: zooming in is Command with the plus key)
        let keys = command_set_keys(&serde_json::json!({
            "ZoomIn": [{ "characterString": "+", "modifiers": "command keypad" }, { "characterString": "+", "modifiers": "command" }],
            "ZoomOut": { "characterString": "-", "modifiers": "command" },
        }));
        let (mods, key) = crate::actions::parse_shortcut(&keys["ZoomIn"]);
        assert!(crate::actions::key_known(&key) && mods == ["cmd"], "{:?}", keys.get("ZoomIn"));
        assert_ne!(keys["ZoomIn"], keys["ZoomOut"]);
    }

    #[test]
    fn final_cuts_own_list_gives_keys_and_leaves_out_what_cannot_be_pressed() {
        let keys = command_set_keys(&serde_json::json!({
            "Copy": { "characterString": "c", "modifiers": "command" },
            "BladeAll": { "characterString": "b", "modifiers": "command shift" },
            "Next": { "characterString": "NSRightArrowFunctionKey", "modifiers": "keypad function" },
            "Start": [{ "characterString": "9", "modifiers": "keypad" }, { "characterString": "i", "modifiers": "" }],
            "Capital": { "characterString": "F", "modifiers": "" },
            "PlayFullscreen": { "characterString": "F", "modifiers": "shift command" },
            "ZoomIn": { "characterString": "=", "modifiers": "command" },
            "ZoomOut": { "characterString": "-", "modifiers": "command" },
            "Nothing": { "characterString": "", "modifiers": "" },
            "Strange": { "characterString": "c", "modifiers": "hyper" },
        }));
        assert_eq!(keys.get("Copy").map(String::as_str), Some("cmd+c"));
        assert_eq!(keys.get("Next").map(String::as_str), Some("right"));
        // the first key that can be pressed, not the one of the number pad
        assert_eq!(keys.get("Start").map(String::as_str), Some("i"));
        let (mods, key) = crate::actions::parse_shortcut(&keys["BladeAll"]);
        assert_eq!(key, "b");
        assert!(mods.contains(&"cmd".to_string()) && mods.contains(&"shift".to_string()));
        for missing in ["Capital", "Nothing", "Strange"] {
            assert!(!keys.contains_key(missing), "{missing}");
        }
        assert_eq!(final_cut_shortcut(&keys, "$FinalCutPro___Shortcuts___Copy", None).as_deref(), Some("cmd+c"));
        assert_eq!(final_cut_shortcut(&keys, "$FinalCutPro___Copy", None), None);
        // a capital with Shift named is that letter with Shift
        assert_eq!(final_cut_shortcut(&keys, "$FinalCutPro___EnterFullscreen", None).as_deref(), Some("cmd+shift+f"));
        // a dial: one command of Final Cut Pro for each way, and none for a press
        let (left, right) =
            (final_cut_shortcut(&keys, "$FinalCutPro___AdjustTimelineZoom", Some(-1)), final_cut_shortcut(&keys, "$FinalCutPro___AdjustTimelineZoom", Some(1)));
        assert_eq!((left.as_deref(), right.as_deref()), (Some("cmd+-"), Some("cmd+=")));
        assert_eq!(final_cut_shortcut(&keys, "$FinalCutPro___AdjustTimelineZoom", None), None);
        // a colour dial has no command in Final Cut Pro: it stays what it was, a name
        assert_eq!(final_cut_shortcut(&keys, "$FinalCutPro___MasterSaturation", Some(1)), None);
    }

    #[test]
    fn damaged_and_oversized_profiles_give_a_profile_and_never_a_crash() {
        // a list that is not a list, numbers where names belong, links to nowhere
        for list in [serde_json::json!(null), serde_json::json!([1, 2]), serde_json::json!({ "A": 5, "B": [null, {}], "C": { "characterString": 7 } })] {
            assert!(command_set_keys(&list).is_empty());
        }
        let odd = r#"{"displayName":"","nativePluginName":7,"layout":{"layoutModes":[{"modeName":null,
            "touchPages":[{"name":5,"displayName":null,"controls":[{"pressAction":7},null,"x",{"pressAction":"$@Generic___@ChangeTouchPage___"},
               {"pressAction":"$@Generic___@ChangeWorkspace___Main|nowhere"},{"pressAction":"$@Generic___@Sleep___99999999999"},{"pressAction":"$@Generic___@Macro___"},{"pressAction":"$@Gén"}]}],
            "encoderPages":[{"controls":"no"}],"wheelPages":[{"templateName":"WheelToolGeneric2x2","parameters":{"actions":",,,","adjustment":5}}],
            "workspaces":[{"touchPageNames":"T1"}]}],"roundPage":{"controls":{}},"squarePage":{"controls":[{},{},{},{},{},{},{},{},{},{},{},{},{},{}]}}}"#;
        let made = profile_from(&crate::lp5::from_profile_info(odd).unwrap(), &no_keys);
        assert_eq!(made.profile.pages.len(), 1);
        assert_eq!(made.profile.round.len(), 8);
        // more pages and wheel items than CTnext takes
        let pages: Vec<String> = (0..MAX_PAGES + 50).map(|i| format!(r#"{{"name":"T{i}","displayName":"P{i}","controls":[]}}"#)).collect();
        let actions = vec!["$@Generic___@KeyboardShortcut___Space"; MAX_WHEEL_ITEMS + 50].join(",");
        let big = format!(
            r#"{{"displayName":"Big","layout":{{"layoutModes":[{{"modeName":"Main","touchPages":[{}],"wheelPages":[{{"templateName":"WheelToolGenericList","parameters":{{"actions":"{actions}"}}}}]}}]}}}}"#,
            pages.join(",")
        );
        let made = profile_from(&crate::lp5::from_profile_info(&big).unwrap(), &no_keys);
        assert!(made.profile.pages.len() <= MAX_PAGES);
        assert!(made.profile.wheel_pages[0].items.len() <= MAX_WHEEL_ITEMS);
    }
}
