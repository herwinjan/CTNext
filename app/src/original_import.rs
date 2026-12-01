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
            "Backspace" => "delete".into(),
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
            p => p.strip_prefix("Key").or_else(|| p.strip_prefix("Digit")).or_else(|| p.strip_prefix("Arrow")).unwrap_or(p).to_lowercase(),
        });
    }
    let keys = parts.join("+");
    // (only keys CTnext can really press)
    crate::actions::key_known(&crate::actions::parse_shortcut(&keys).1).then_some(keys)
}

/// A name to read for a command that has none of its own: its last part, in words.
/// "$FinalCutPro___Shortcuts___CopyAttributes" -> "Copy Attributes".
fn words(raw: &str) -> String {
    let last = raw.rsplit("___").next().unwrap_or(raw).trim_start_matches(['$', '@', '#']);
    let last = last.rsplit(['.', '/']).next().unwrap_or(last);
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
            return match self.turns.iter().find(|t| !argument.is_empty() && string(&t.raw, "name") == argument) {
                Some(t) => self.steps_of(t, side, depth),
                None => unavailable(),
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
                key_action(spec).or_else(|| crate::lrc_layout::lone_modifier(spec).map(|key| Action::HoldKey { key: key.into() }))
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
            ("$DefaultMac___Brightness", Some(d)) => Some(Action::Brightness { step: d.signum() }),
            ("$DefaultMac___VolumeMute", None) => Some(Action::Mute),
            ("$DefaultMac___MediaPlayPause", None) => Some(Action::Media { command: "playpause".into() }),
            ("$DefaultMac___Finder", None) => Some(Action::OpenApp { name: "Finder".into() }),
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
            _ => crate::finalcut::from_original(raw, direction)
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
        let inline = m.raw["actionEditorCommands"].as_array().cloned().unwrap_or_default();
        let mut steps = Vec::new();
        for a in m.raw[list].as_array().into_iter().flatten().filter_map(|a| a.as_str()).take(MAX_STEPS) {
            let own_key = inline.iter().find(|c| string(c, "name") == a).and_then(|c| key_action(c["actionParameters"]["keyboardKey"].as_str()?));
            match own_key.unwrap_or_else(|| self.command(a, None, depth + 1)) {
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
        KeyBinding { label: self.title(press), color: if open(&action) { UNAVAILABLE } else { color }, action, fn_action, ..Default::default() }
    }

    fn knob(&self, turn: &str, press: &str) -> KnobBinding {
        KnobBinding {
            label: if turn.is_empty() { self.title(press) } else { self.title(turn) },
            left: self.command(turn, Some(-1), 0),
            right: self.command(turn, Some(1), 0),
            press: self.command(press, None, 0),
            ..Default::default()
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
        WheelPage { name: w.name.replace("\\n", " "), layout, items, turn, colour_wheel: which.unwrap_or(0) as u8, ..Default::default() }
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

/// The app a profile of this plug-in is for, as a profile's "for app" value. The
/// original only names its own plug-in, so the apps CTnext knows are listed here; for
/// another app its name is the best guess (the person sees it in Profile settings).
fn app_of(original: &Original) -> String {
    match original.plugin.as_str() {
        "FinalCutPro" => "bundle:com.apple.FinalCut|Final Cut Pro".into(),
        "Photoshop" => "bundle:com.adobe.Photoshop|Adobe Photoshop".into(),
        // the profile for everything without one of its own
        "DefaultMac" | "DefaultWin" | "" => String::new(),
        _ => original.app.clone(),
    }
}

/// The CTnext profile of an original profile. `app_keys` gives the shortcut of a command
/// of the app's own plug-in where that is known (see `final_cut_keys`).
pub fn profile_from(original: &Original, app_keys: &dyn Fn(&str, Option<i32>) -> Option<String>) -> Made {
    let of = |kind: &str, most: usize| -> Vec<&Part> { original.parts.iter().filter(|p| p.kind == kind).take(most).collect() };
    let s = Source {
        touches: of("Schermtoetsen", MAX_PAGES),
        knobs: of("Draaiknoppen", MAX_PAGES),
        wheels: of("Wiel", MAX_PAGES),
        workspaces: of("Werkruimten", MAX_PAGES),
        macros: of("Macro", 1000),
        turns: of("Draaimacro", 1000),
        work: std::cell::Cell::new(MAX_WORK),
        own: of("Eigen actie", 1000),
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
        let color = PALETTE[i % PALETTE.len()];
        let mut page = Page::empty(&page_name(touch, i, t!("Page")), color);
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
        if k.action == Action::MacFn {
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

/// Commands of Final Cut Pro without a key of their own that do the same as another
/// command: (the command, the one with a key).
const SAME_AS: [(&str, &str); 2] = [("NextClip", "Down"), ("PreviousClip", "Up")];

/// `ctnext --import-check <file>`: what `profile_from` makes of a file, in words: the
/// pages, how many actions work, and the commands that came in by name only.
pub fn check(file: &std::path::Path) -> String {
    use std::fmt::Write;
    let original = match crate::lp5::read(file) {
        Ok(o) => o,
        Err(e) => return format!("Not read: {e}\n"),
    };
    let apps: Vec<String> = crate::catalog::list_apps().into_iter().map(|a| a.path).collect();
    let keys = if original.plugin == "FinalCutPro" { final_cut_keys(&apps, &crate::finalcut_set::kept_here()) } else { BTreeMap::new() };
    let made = profile_from(&original, &|raw, direction| final_cut_shortcut(&keys, raw, direction));
    let p = &made.profile;
    let mut out = String::new();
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
        assert_eq!(p.pages.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Basics", "Tools", "Colour"]);
        assert_eq!(p.knob_pages.len(), 2);
        assert_eq!(p.wheel_pages.len(), 2);
        // a key that went to another page goes to that page, and is named after it
        assert_eq!(p.pages[0].keys[0].action, Action::GotoPage { page: 1 });
        assert_eq!(p.pages[0].keys[0].label, "Tools");
        // a workspace: its first key page, which brings its own knobs and wheel
        assert_eq!(p.pages[0].keys[1].action, Action::GotoPage { page: 2 });
        assert_eq!(p.default_knobs(2), 1);
        assert_eq!(p.default_wheel(2), Some(1));
        assert_eq!(p.default_knobs(1), 0);
        // the round button of the original, with the workspace's name
        assert_eq!(p.round[0].action, Action::GotoPage { page: 2 });
        assert_eq!(p.round[0].label, "Colour");
    }

    #[test]
    fn the_home_button_goes_to_the_workspace_the_original_calls_home() {
        let home = |p: &Profile| p.square.iter().find(|k| k.fn_action == Action::MainProfile).map(|k| k.action.clone());
        // the sample's home is its second workspace, whose first key page is the third
        assert_eq!(home(&profile_from(&sample(), &no_keys).profile), Some(Action::GotoPage { page: 2 }));
        // a home that is not in the file leaves the button as on a new profile
        let mut lost = sample();
        lost.home = "NOWHERE".into();
        assert_eq!(home(&profile_from(&lost, &no_keys).profile), home(&Profile::general()));
    }

    #[test]
    fn own_shortcuts_and_macros_work_and_the_apps_commands_keep_their_name() {
        let made = profile_from(&sample(), &no_keys);
        let keys = &made.profile.pages[0].keys;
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
        let knobs = &made.profile.knob_pages[0].knobs;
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
        let key = &made.profile.pages[0].keys[4];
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
