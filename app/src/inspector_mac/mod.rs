//! The Inspector: a real macOS window next to the main window that shows and edits what
//! is chosen in the drawing (like Info in Pages or Keynote). On top the control as it
//! looks, its name; below three tabs: Appearance, Action, More.
//!
//! The window only shows and asks; what is changed goes to the app as an `Edit`.
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

use crate::config::{Accent, Action, GraphSpan, KeyStyle, PALETTE, ValueLook, Warn};
use crate::plugins_mac::{V, form, hold, label, note, vstack};
use crate::render::Canvas;
use crate::settings_mac::{empty, hstack, ns};
use crate::util::LockExt;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSButton, NSColor, NSColorWell, NSControl, NSFont, NSImage, NSImageView, NSModalResponse, NSPanel, NSPopUpButton, NSScrollView,
    NSSegmentedControl, NSTextField, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSData, NSObjectProtocol, NSPoint, NSRect, NSSize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

mod pages;
mod shot;
pub use shot::*;
mod draw;
use draw::*;
#[cfg(test)]
mod tests;

/// A change made in the Inspector.
#[derive(Clone, Debug)]
pub enum Edit {
    Name(String),
    /// A knob's own text under its name (empty: CTnext's).
    Hint(String),
    /// A touch key's own letters for its tile (empty: from its name).
    Letters(String),
    /// A touch key gets a second state (true) or goes back to one state.
    SeveralStates(bool),
    /// Which state of a key with several is edited (from 0).
    ShowState(usize),
    /// A key with several states gets one more after the last (and shows it).
    AddState,
    /// The state shown of a key with several is removed.
    RemoveState,
    Style(KeyStyle),
    Accent(Accent),
    /// How a plug-in's value shows on the key.
    ValueLook(ValueLook),
    /// The key red above / below this number (None: no limit).
    WarnAbove(Option<f64>),
    WarnBelow(Option<f64>),
    /// How much time its graph shows.
    GraphSpan(GraphSpan),
    Color([u8; 3]),
    PageColor(bool),
    Symbol(String),
    AppIcon,
    Picture,
    NoIcon,
    Tint(bool),
    BlockW(u8),
    BlockH(u8),
    /// Keys wide and high, after "this hides keys in use" was answered with yes.
    BlockSure(u8, u8),
    /// ... answered with no: the size menus show the size it has again.
    BlockKeep,
    Fit(bool),
    /// What it does, all of it: which of its actions (see `ActionInfo::actions`), and it.
    Action(usize, Action),
    /// Do it now, to try (which of its actions).
    Test(usize),
    // the wheel's pages
    /// Edit the plain wheel (None) or a wheel page.
    WheelPick(Option<usize>),
    WheelNew,
    WheelLayout(usize),
    /// Colour wheel page: which of Final Cut Pro's wheels (0 global … 3 highlights).
    WheelColour(usize),
    /// The ring's colour (None: as set in Settings).
    WheelRing(Option<[u8; 3]>),
    WheelTapNext(bool),
    /// When it is on the wheel: 0 always, 1 with this page, 2 only through a button.
    WheelPlace(usize),
    WheelCopy,
    /// Asked to delete it: the window asks first.
    WheelDeleteAsk,
    WheelDelete,
    /// The plain wheel is the default again.
    WheelPlainDefault,
    /// A button back to what it did originally.
    RestoreStandard,
    /// Everything back to empty: no text, picture or action, black.
    Clear,
    /// An area's or slider's name.
    ItemName(usize, String),
    /// An area or slider filled in with a Lightroom slider: item, slider, its name.
    ItemLightroom(usize, String, String),
    ItemOp(ItemOp),
}

/// Changing the sliders of a wheel page with a list.
#[derive(Clone, Copy, Debug)]
pub enum ItemOp {
    Up(usize),
    Down(usize),
    Remove(usize),
    Add,
}

/// What the Inspector shows of the wheel's pages.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WheelInfo {
    /// The wheel pages' names.
    pub pages: Vec<String>,
    /// The one edited (None: the plain wheel).
    pub edit: Option<usize>,
    pub layouts: Vec<String>,
    pub layout: usize,
    /// A colour wheel page: which of Final Cut Pro's wheels it is (None: another layout).
    pub colour: Option<usize>,
    /// The ring's colour ([0, 0, 0]: as set in Settings).
    pub ring: [u8; 3],
    pub tap_next: bool,
    /// 0 always, 1 with this page, 2 only through a button.
    pub place: usize,
    /// The page on the left now (for "with page …").
    pub key_page: String,
    /// Other pages it is with too.
    pub others: usize,
    /// On the plain wheel: the wheel page that is the default instead, if any.
    pub default_page: Option<String>,
    /// How swiping over the wheel's screen reaches the screen edited (empty: say nothing).
    pub swipe: String,
}

/// Where a setting belongs: which of the control's actions (a knob has three), and which
/// step of it when that is a macro.
pub type Loc = (usize, Option<usize>);

/// A line in the action menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// A group's name (not a choice).
    Header,
    Kind(usize),
    Plugin(String),
}

/// What the Action tab needs to know.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ActionInfo {
    /// Its actions: which one (0 press, 1 turn left, 2 turn right), the words before it
    /// ("When I press:"), and it.
    pub actions: Vec<(usize, String, Action)>,
    /// The menu: what each line picks and its text.
    pub menu: Vec<(Pick, String)>,
    pub pages: Vec<String>,
    pub knob_pages: Vec<String>,
    pub wheel_pages: Vec<String>,
    pub profiles: Vec<String>,
    /// Apps: name and where it is.
    pub apps: Vec<(String, String)>,
    /// The plug-in settings of the page.
    pub page_plugins: BTreeMap<String, BTreeMap<String, String>>,
    /// The state of a plug-in's lists (to build anew when one comes in).
    pub lists: String,
    /// A kind still set in the main window (an original command not known yet; a macro in
    /// a macro).
    pub elsewhere: bool,
    /// Raycast: commands (link, title, what is shown, arguments) and scripts (path, title, shown).
    pub rc_commands: Vec<(String, String, String, Vec<String>)>,
    pub rc_scripts: Vec<(String, String, String)>,
    /// Shortcuts used everywhere: (name, keys).
    pub quick: Vec<(String, String)>,
    /// Not a touch key (a knob, a button, the wheel): actions that show something on a
    /// key's screen are greyed out (see `config::TOUCH_KEY_ONLY`).
    pub not_a_key: bool,
    /// A knob: "Info on the key" shows beside it, on the side screen.
    pub knob: bool,
    /// A round or square button: actions that last while it is held can be chosen (see
    /// `config::BUTTON_ONLY`).
    pub button: bool,
    /// Before an action's settings: its area or slider, with its name (which → item,
    /// heading, name).
    pub names: BTreeMap<usize, (usize, String, String)>,
    /// Before an action's settings: ↑ ↓ ✕ for its slider (which → item, how many).
    pub item_tools: BTreeMap<usize, (usize, usize)>,
    /// At the end: a button to add a slider (its text).
    pub add_item: Option<String>,
    /// The apps that are running of those whose actions need them in front (see
    /// `actions::front_needed`): Try brings them there first.
    pub running: Vec<&'static str>,
    /// A profile for Lightroom: its sliders (id, name), to fill an area or slider in with.
    pub lightroom: Vec<(String, String)>,
}

/// What kind of control is shown (what it can have).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    TouchKey,
    Knob,
    Button,
    Wheel,
}

/// The chosen control as the Inspector shows it.
/// A touch key's number: how it shows, over what time its graph goes, when it is red.
#[derive(Clone, Copy, PartialEq)]
pub struct ValueInfo {
    pub look: ValueLook,
    pub span: GraphSpan,
    pub warn: Warn,
    /// Where the number comes from (None: the key shows none; these are greyed out).
    pub source: ValueSource,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ValueSource {
    None,
    Plugin,
    Meter,
}

#[derive(Clone, PartialEq)]
pub struct Shown {
    /// Which control on which page: when it changes, the window is built anew.
    pub key: String,
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    pub name: String,
    pub color: [u8; 3],
    pub page_color: bool,
    pub icon: String,
    pub tint: bool,
    pub style: KeyStyle,
    pub accent: Accent,
    /// A touch key: how a plug-in's value or a meter shows, its graph, and the limits
    /// that turn it red.
    pub value: Option<ValueInfo>,
    pub plugin: bool,
    /// Its plug-in action shows a picture (a cover) in the icon's place.
    pub cover: bool,
    /// Keys wide/high, the most possible, and a picture's fit (touch keys).
    pub block: (u8, u8, u8, u8, bool),
    pub action: String,
    /// What it does, to set here (keys and buttons).
    pub act: Option<ActionInfo>,
    /// The wheel's pages (the wheel only).
    pub wheel: Option<WheelInfo>,
    /// A round or square button: what it did originally (when it does something else now).
    pub standard: Option<String>,
    /// A plug-in can't reach what this shows: why.
    pub problem: Option<String>,
    /// The control as it looks now, and per style (touch keys).
    pub preview: Option<Canvas>,
    pub styles: Vec<Canvas>,
    /// A knob: its own text under the name, and what CTnext shows there without one.
    pub hint: Option<(String, String)>,
    /// A touch key: its own letters for its tile, and the automatic ones from its name.
    pub letters: Option<(String, String)>,
    /// A touch key with several states: the one edited (from 0) and how many it has.
    pub states: Option<(usize, usize)>,
}

impl PartialEq for Canvas {
    fn eq(&self, o: &Canvas) -> bool {
        self.w == o.w && self.h == o.h && self.rgba == o.rgba
    }
}

enum Slot {
    Do(Edit),
    Accent(Vec<Accent>),
    ValueLook(Vec<ValueLook>),
    GraphSpan(Vec<GraphSpan>),
    /// A limit's field: above (true) or below.
    Warn(bool),
    Size(bool),
    Name,
    /// A knob's own text under its name.
    Hint,
    /// A touch key's own letters.
    Letters,
    /// Which state of a key with several is edited.
    State,
    Well,
    Check(fn(bool) -> Edit),
    /// The bar with Appearance / Action / More.
    Tabs,
    /// The action menu (of an action, or of a step of a macro).
    Kind(Loc, Vec<Pick>),
    /// A setting of an action (or of a step).
    Field(Loc, Field),
    /// Record a shortcut.
    Record(Loc),
    /// "Choose…" for the file or folder of an "Open file or folder" action.
    ChooseFile(Loc),
    /// Add, move or remove a step of an action's macro.
    Step(usize, StepOp),
    /// An area's or slider's name (which item).
    ItemName(usize),
    /// Fill an area or slider in with a Lightroom slider (item; the sliders).
    ItemLightroom(usize, Vec<(String, String)>),
    /// The wheel page to edit: what the menu's lines pick (None: the plain wheel; past the
    /// pages: a new one).
    WheelPick(usize),
    WheelLayout,
    WheelColour,
    /// One of "when is it on the wheel".
    WheelPlace(usize),
    /// The icon menu: symbol, app, picture, none.
    IconMenu,
    /// A long list: opens the search sheet (where, the setting, its lines).
    Search(Loc, Field, Vec<String>),
}

/// The search sheet of a long list while open.
struct Search {
    loc: Loc,
    field: Field,
    labels: Vec<String>,
    /// What a search looks in, per line: its label and its value (an item's id, say).
    keys: Vec<String>,
    /// The lines shown now (indexes into `labels`).
    shown: Vec<usize>,
    input: Retained<objc2_app_kit::NSSearchField>,
    scroll: Retained<NSScrollView>,
}

/// Text to search in: small letters, "_" and "." as spaces (sensor.p1_meter_power
/// is found by "p1 meter" and by "p1_meter").
fn search_text(s: &str) -> String {
    s.to_lowercase().replace(['_', '.'], " ")
}

/// The lines whose text has all the words searched for.
fn search_lines(keys: &[String], query: &str) -> Vec<usize> {
    let words: Vec<String> = search_text(query).split_whitespace().map(str::to_string).collect();
    keys.iter().enumerate().filter(|(_, k)| words.iter().all(|w| k.contains(w.as_str()))).map(|(i, _)| i).collect()
}

/// Changing the steps of a macro.
#[derive(Clone, Copy, Debug)]
pub enum StepOp {
    /// The action becomes the first step of a macro, with an empty one after it.
    Then,
    Add,
    Up(usize),
    Down(usize),
    Remove(usize),
    /// A step that is a macro itself: its steps take its place (it does the same, and
    /// each step can be changed here).
    Unfold(usize),
}

/// The action (or step `path` of a macro) as it is.
fn step_of(a: &Action, path: Option<usize>) -> Option<&Action> {
    match (path, a) {
        (None, a) => Some(a),
        (Some(i), Action::Sequence { steps }) => steps.get(i),
        _ => None,
    }
}

/// The action with step `path` (or all of it) replaced.
fn with_step(a: &Action, path: Option<usize>, new: Action) -> Action {
    match (path, a) {
        (Some(i), Action::Sequence { steps }) => {
            let mut steps = steps.clone();
            if let Some(s) = steps.get_mut(i) {
                *s = new;
            }
            Action::Sequence { steps }
        }
        _ => new,
    }
}

/// The steps changed.
fn step_op(a: &Action, op: StepOp) -> Option<Action> {
    match (op, a) {
        (StepOp::Then, Action::Sequence { .. }) => None,
        (StepOp::Then, a) => Some(Action::Sequence { steps: vec![a.clone(), Action::None] }),
        (op, Action::Sequence { steps }) => {
            let mut steps = steps.clone();
            match op {
                StepOp::Add => steps.push(Action::None),
                StepOp::Up(i) if i > 0 && i < steps.len() => steps.swap(i - 1, i),
                StepOp::Down(i) if i + 1 < steps.len() => steps.swap(i, i + 1),
                StepOp::Unfold(i) if matches!(steps.get(i), Some(Action::Sequence { .. })) => {
                    if let Action::Sequence { steps: inner } = steps.remove(i) {
                        for (n, s) in inner.into_iter().enumerate() {
                            steps.insert(i + n, s);
                        }
                    }
                    // (as long as any macro may be)
                    steps.truncate(crate::config::MAX_STEPS);
                }
                StepOp::Remove(i) if i < steps.len() => {
                    steps.remove(i);
                    // one left: no macro any more
                    if steps.len() == 1 {
                        return steps.pop();
                    }
                }
                _ => return None,
            }
            Some(Action::Sequence { steps })
        }
        _ => None,
    }
}

/// A setting of an action.
#[derive(Clone, Debug)]
pub enum Field {
    Keys,
    Text,
    Url,
    /// The file or folder of "Open file or folder".
    Path,
    Command,
    /// An app: the paths in the list's order.
    App(Vec<String>),
    Int(IntField),
    Choose(ChooseField, Vec<String>),
    /// A plug-in's action: their ids.
    PluginAction(Vec<String>),
    /// A plug-in's setting: its id and the values in the list's order (none: typed).
    PluginParam(String, Vec<String>, Vec<String>),
    Drag,
    /// "Open app": only bring it to the front.
    FrontOnly,
    /// The processor meter: the graphics load too.
    WithGpu,
    /// A shortcut used everywhere, picked from a list: the keys.
    QuickKeys(Vec<String>),
    /// Lightroom: the slider or command (values in the list's order).
    LrParam(Vec<String>),
    LrDirection,
    /// Raycast: a command (link, title, its arguments), or a script (path, title).
    RcCommand(Vec<(String, String, Vec<String>)>),
    RcArg(String),
    RcScript(Vec<(String, String)>),
}

#[derive(Clone, Copy, Debug)]
pub enum IntField {
    Step,
    Dx,
    Dy,
    Ms,
    Level,
}

#[derive(Clone, Copy, Debug)]
pub enum ChooseField {
    /// A sound output (its name; empty: the next one).
    Output,
    Page,
    /// The page shown while the Fn button is held ("" none).
    FnPage,
    /// Who the Fn button works for (an index into `crate::config::FnTo::ALL`).
    FnTo,
    KnobPage,
    WheelPage,
    Profile,
    Media,
    System,
    Hold,
    Info,
    FinalCut,
    Resolve,
    Premiere,
    FinalCutApply,
    /// A click: which button.
    Click,
    /// A click: the key held with it.
    ClickWith,
}

/// The state of a plug-in action's lists, asked as the Action tab asks them (to build it
/// anew when one comes in).
pub fn lists_state(info: &ActionInfo) -> String {
    info.actions.iter().map(|(_, _, a)| plugin_lists_state(info, a)).collect::<Vec<_>>().join("||")
}

fn plugin_lists_state(info: &ActionInfo, a: &Action) -> String {
    let Action::Plugin { plugin, action, params, .. } = a else { return String::new() };
    let Some(m) = crate::plugins::manifest(plugin) else { return String::new() };
    let Some(spec) = m.action(action) else { return String::new() };
    let state = |c: crate::plugins::Choices| match c {
        crate::plugins::Choices::Loading => "loading".to_string(),
        crate::plugins::Choices::Failed(e) => format!("failed {e}"),
        crate::plugins::Choices::Ready(items) => format!("{} {:?}", items.len(), items.first().map(|c| &c.value)),
    };
    let page = info.page_plugins.get(plugin).cloned().unwrap_or_default();
    let mut above = page.clone();
    for s in &m.page_settings {
        if let Some(v) = params.get(&s.id).filter(|v| !v.is_empty()) {
            above.insert(s.id.clone(), v.clone());
        }
    }
    let mut out = Vec::new();
    for p in &spec.params {
        if !p.choices.is_empty() {
            out.push(state(crate::plugins::choices(plugin, &p.choices, &above)));
        }
        if let Some(v) = params.get(&p.id).filter(|v| !v.is_empty()) {
            above.insert(p.id.clone(), v.clone());
        }
    }
    for s in m.page_settings.iter().filter(|s| !s.choices.is_empty()) {
        out.push(state(crate::plugins::choices(plugin, &s.choices, &page)));
    }
    out.join("|")
}

/// The action with one setting changed (`text`: what a field says; `index`: what a list
/// has chosen, -1 for none).
/// A path with the home folder as "~/" (so a profile works for someone else too).
fn home_short(path: &str) -> String {
    let Some(home) = dirs::home_dir().map(|h| h.to_string_lossy().to_string()) else { return path.to_string() };
    match path.strip_prefix(&home) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_string(),
    }
}

fn changed_action(a: &Action, f: &Field, text: &str, index: isize, on: bool) -> Option<Action> {
    let mut a = a.clone();
    let int = || text.trim().parse::<i64>().ok();
    let pick = |values: &[String]| (index >= 0).then(|| values.get(index as usize).cloned()).flatten();
    match (f, &mut a) {
        (Field::Keys, Action::Shortcut { keys }) => *keys = crate::config::shortcut_from_signs(text),
        (Field::Text, Action::Text { text: t }) => *t = text.to_string(),
        (Field::Text, Action::FinalCutApply { name, .. }) => *name = text.trim().chars().take(crate::finalcut::MAX_NAME).collect(),
        (Field::Url, Action::OpenUrl { url }) => *url = text.trim().to_string(),
        (Field::Path, Action::OpenFile { path } | Action::PlaySound { path }) => *path = text.trim().to_string(),
        (Field::Command, Action::Shell { command }) => *command = text.to_string(),
        (Field::App(paths), Action::OpenApp { name, .. }) => *name = pick(paths).unwrap_or_else(|| text.trim().to_string()),
        (Field::Int(IntField::Ms), Action::Wait { ms }) => *ms = crate::config::wait_ms(text)?,
        (Field::Int(which), _) => {
            let v = int()?;
            match (which, &mut a) {
                (
                    IntField::Step,
                    Action::Volume { step }
                    | Action::Brightness { step }
                    | Action::FinalCut { step, .. }
                    | Action::Resolve { step, .. }
                    | Action::Premiere { step, .. },
                ) => *step = v.clamp(-100, 100) as i32,
                (IntField::Dx, Action::Scroll { dx, .. } | Action::Mouse { dx, .. }) => *dx = v.clamp(-500, 500) as i32,
                (IntField::Dy, Action::Scroll { dy, .. } | Action::Mouse { dy, .. }) => *dy = v.clamp(-500, 500) as i32,
                (IntField::Level, Action::SetVolume { level }) => *level = v.clamp(0, 100) as u8,
                _ => return None,
            }
        }
        (Field::Choose(which, values), _) => {
            let v = pick(values)?;
            match (which, &mut a) {
                (ChooseField::Page, Action::GotoPage { page } | Action::HoldPage { page })
                | (ChooseField::KnobPage, Action::GotoKnobPage { page })
                | (ChooseField::WheelPage, Action::GotoWheelPage { page }) => *page = v.parse().ok()?,
                (ChooseField::FnPage, Action::MacFn { page, .. }) => *page = v.parse().ok(),
                (ChooseField::FnTo, Action::MacFn { to, .. }) => *to = *crate::config::FnTo::ALL.get(v.parse::<usize>().ok()?)?,
                (ChooseField::Profile, Action::GotoProfile { name }) => *name = v,
                (ChooseField::Media, Action::Media { command }) => *command = v,
                (ChooseField::System, Action::System { function }) => *function = v,
                (ChooseField::Hold, Action::HoldKey { key }) => *key = v,
                (ChooseField::Info, Action::Info { what }) => *what = v,
                (ChooseField::Output, Action::AudioOutput { device }) => *device = v,
                (ChooseField::Click, Action::Click { button, .. }) => *button = v,
                (ChooseField::ClickWith, Action::Click { with, .. }) => *with = v,
                (ChooseField::FinalCut, Action::FinalCut { control, .. }) => *control = v,
                (ChooseField::Resolve, Action::Resolve { control, .. }) => *control = v,
                (ChooseField::Premiere, Action::Premiere { control, .. }) => *control = v,
                (ChooseField::FinalCutApply, Action::FinalCutApply { what, .. }) => *what = v,
                _ => return None,
            }
        }
        (Field::PluginAction(ids), Action::Plugin { plugin, action, params, .. }) => {
            let id = pick(ids)?;
            if *action == id {
                return None;
            }
            // a fresh action: its own defaults, but the device or server chosen stays
            let m = crate::plugins::manifest(plugin)?;
            params.retain(|k, _| m.page_settings.iter().any(|s| s.id == *k));
            if let Some(spec) = m.action(&id) {
                for p in &spec.params {
                    if !p.default.is_empty() {
                        params.insert(p.id.clone(), p.default.clone());
                    }
                }
            }
            *action = id;
        }
        (Field::PluginParam(id, values, labels), Action::Plugin { params, .. }) => {
            let v = if values.is_empty() {
                text.trim().to_string()
            } else {
                // picked, or typed: a label or a value as it is
                pick(values)
                    .or_else(|| labels.iter().position(|l| l == text.trim()).and_then(|i| values.get(i).cloned()))
                    .or_else(|| values.iter().find(|v| *v == text.trim()).cloned())?
            };
            if v.is_empty() {
                params.remove(id);
            } else {
                params.insert(id.clone(), v);
            }
        }
        (Field::Drag, Action::Mouse { drag, .. }) => *drag = on,
        (Field::FrontOnly, Action::OpenApp { front_only, .. }) => *front_only = on,
        (Field::WithGpu, Action::Info { what }) => *what = if on { "cpu_gpu" } else { "cpu" }.into(),
        (Field::QuickKeys(keys), Action::Shortcut { keys: k }) => *k = pick(keys)?,
        (Field::LrParam(values), Action::Lightroom { parameter, direction }) => {
            *parameter = pick(values)?;
            if crate::lightroom::is_command(parameter) || parameter.starts_with("Export~") {
                *direction = 0;
            }
        }
        (Field::LrDirection, Action::Lightroom { direction, .. }) => *direction = [-1, 0, 1][index.clamp(0, 2) as usize],
        (Field::RcCommand(list), Action::Raycast { link, title, args }) => {
            let (l, t, a) = (index >= 0).then(|| list.get(index as usize)).flatten().or_else(|| list.iter().find(|(_, t, _)| t == text.trim()))?;
            *link = l.clone();
            *title = t.clone();
            *args = a.iter().map(|n| (n.clone(), String::new())).collect();
        }
        (Field::RcArg(name), Action::Raycast { args, .. }) => {
            args.insert(name.clone(), text.to_string());
        }
        (Field::RcScript(list), Action::RaycastScript { path, title }) => {
            let (p, t) = (index >= 0).then(|| list.get(index as usize)).flatten().or_else(|| list.iter().find(|(_, t)| t == text.trim()))?;
            *path = p.clone();
            *title = t.clone();
        }
        _ => return None,
    }
    Some(a)
}

pub struct Ivars {
    slots: RefCell<Vec<Slot>>,
    edits: Arc<Mutex<Vec<Edit>>>,
    wake: Rc<dyn Fn()>,
    /// The symbol sheet while open (closed when one is picked).
    sheet: RefCell<Option<(Retained<NSWindow>, Retained<NSWindow>)>>,
    /// The tabs' pages, the place they are shown in, and the one shown.
    pages: RefCell<Vec<Retained<NSView>>>,
    holder: RefCell<Option<Retained<NSView>>>,
    tab: std::cell::Cell<usize>,
    /// The actions as shown (a setting changes them), by which one.
    action: RefCell<BTreeMap<usize, Action>>,
    /// Recording a shortcut: the key monitor and the button.
    recording: RefCell<Option<(Retained<AnyObject>, Retained<NSButton>)>>,
    /// The search sheet of a long list, while open.
    search: RefCell<Option<Search>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and Target has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CTnextInspectorTarget"]
    #[ivars = Ivars]
    pub struct Target;

    impl Target {
        #[unsafe(method(changed:))]
        fn changed(&self, sender: &NSControl) {
            // (the file panel opens after the slots are let go: the window may be built
            // anew while it is open)
            let mut choose: Option<Loc> = None;
            let edit = {
                let slots = self.ivars().slots.borrow();
                let index = || crate::controls_mac::chosen(sender);
                let state = || crate::controls_mac::is_on(sender);
                match slots.get(sender.tag().max(0) as usize) {
                    Some(Slot::Do(e)) => Some(e.clone()),
                    Some(Slot::Accent(list)) => list.get(index().max(0) as usize).map(|a| Edit::Accent(*a)),
                    Some(Slot::ValueLook(list)) => list.get(index().max(0) as usize).map(|v| Edit::ValueLook(*v)),
                    Some(Slot::GraphSpan(list)) => list.get(index().max(0) as usize).map(|g| Edit::GraphSpan(*g)),
                    Some(Slot::Warn(above)) => {
                        // (empty or not a number: no limit)
                        let limit = crate::config::leading_number(&sender.stringValue().to_string());
                        Some(if *above { Edit::WarnAbove(limit) } else { Edit::WarnBelow(limit) })
                    }
                    Some(Slot::Size(wide)) => {
                        let n = (index().max(0) + 1) as u8;
                        Some(if *wide { Edit::BlockW(n) } else { Edit::BlockH(n) })
                    }
                    Some(Slot::Name) => Some(Edit::Name(sender.stringValue().to_string())),
                    Some(Slot::Hint) => Some(Edit::Hint(sender.stringValue().to_string())),
                    Some(Slot::Letters) => Some(Edit::Letters(crate::render::tile_letters(&sender.stringValue().to_string()))),
                    Some(Slot::State) => Some(Edit::ShowState(index().max(0) as usize)),
                    Some(Slot::Well) => {
                        crate::controls_mac::color(sender).and_then(|c| rgb(&c)).map(Edit::Color)
                    }
                    Some(Slot::Check(f)) => Some(f(state())),
                    Some(Slot::Kind((which, path), picks)) => {
                        let which = *which;
                        let top = self.ivars().action.borrow().get(&which).cloned().unwrap_or_default();
                        let now = step_of(&top, *path).cloned().unwrap_or_default();
                        let new = match picks.get(index().max(0) as usize) {
                            Some(Pick::Kind(k)) if *k != now.kind_index() || matches!(now, Action::Plugin { .. }) => {
                                let mut a = Action::from_kind(*k);
                                // "several actions": what it did becomes the first
                                if let (Action::Sequence { steps }, false) = (&mut a, now == Action::None || path.is_some()) {
                                    steps[0] = now.clone();
                                    steps.push(Action::None);
                                }
                                Some(a)
                            }
                            // the plug-in it already is: nothing changes (its settings stay)
                            Some(Pick::Plugin(id)) if matches!(&now, Action::Plugin { plugin, .. } if plugin == id) => None,
                            Some(Pick::Plugin(id)) => Some(Action::Plugin { plugin: id.clone(), action: String::new(), params: Default::default(), page: None }),
                            _ => None,
                        };
                        new.map(|n| Edit::Action(which, with_step(&top, *path, n)))
                    }
                    Some(Slot::Field((which, path), f)) => {
                        let which = *which;
                        let text = sender.stringValue().to_string();
                        let i = index();
                        let on = state();
                        let top = self.ivars().action.borrow().get(&which).cloned().unwrap_or_default();
                        step_of(&top, *path).and_then(|a| changed_action(a, f, &text, i, on)).map(|n| Edit::Action(which, with_step(&top, *path, n)))
                    }
                    Some(Slot::Record(loc)) => {
                        self.record(sender, *loc);
                        None
                    }
                    Some(Slot::ChooseFile(loc)) => {
                        choose = Some(*loc);
                        None
                    }
                    Some(Slot::Search(loc, f, labels)) => {
                        self.open_search(sender, *loc, f.clone(), labels.clone());
                        None
                    }
                    Some(Slot::ItemName(j)) => Some(Edit::ItemName(*j, sender.stringValue().to_string())),
                    Some(Slot::ItemLightroom(j, sliders)) => {
                        // line 0 is the menu's title
                        let i = index();
                        (i > 0).then(|| sliders.get(i as usize - 1)).flatten().map(|(id, name)| Edit::ItemLightroom(*j, id.clone(), name.clone()))
                    }
                    Some(Slot::WheelPick(pages)) => {
                        let i = index().max(0) as usize;
                        Some(if i == 0 { Edit::WheelPick(None) } else if i <= *pages { Edit::WheelPick(Some(i - 1)) } else { Edit::WheelNew })
                    }
                    Some(Slot::WheelLayout) => Some(Edit::WheelLayout(index().max(0) as usize)),
                    Some(Slot::WheelColour) => Some(Edit::WheelColour(index().max(0) as usize)),
                    Some(Slot::WheelPlace(p)) => Some(Edit::WheelPlace(*p)),
                    // line 0 is the menu's title
                    Some(Slot::IconMenu) => match index() {
                        1 => Some(Edit::Symbol(String::new())),
                        2 => Some(Edit::AppIcon),
                        3 => Some(Edit::Picture),
                        4 => Some(Edit::NoIcon),
                        _ => None,
                    },
                    Some(Slot::Step(which, op)) => {
                        let top = self.ivars().action.borrow().get(which).cloned().unwrap_or_default();
                        step_op(&top, *op).map(|a| Edit::Action(*which, a))
                    }
                    Some(Slot::Tabs) => {
                        // another tab: shown here, nothing to tell the app
                        let i = crate::controls_mac::chosen(sender);
                        let i = i.max(0) as usize;
                        self.ivars().tab.set(i);
                        if let (Some(h), Some(p)) = (self.ivars().holder.borrow().as_ref(), self.ivars().pages.borrow().get(i)) {
                            hold(h, p);
                        }
                        None
                    }
                    None => None,
                }
            };
            let edit = edit.or_else(|| choose.and_then(|loc| self.choose_file(loc)));
            if let Some(e) = edit {
                // a symbol picked: its sheet closes
                if let Edit::Action(which, a) = &e {
                    self.ivars().action.borrow_mut().insert(*which, a.clone());
                }
                if matches!(e, Edit::Symbol(_)) {
                    self.close_sheet();
                }
                self.ivars().edits.lk().push(e);
                (self.ivars().wake)();
            }
        }
    }

    impl Target {
        /// Typed in the search sheet: the lines that match (Return: the first one).
        #[unsafe(method(searchTyped:))]
        fn search_typed(&self, _sender: &NSControl) {
            let mtm = MainThreadMarker::from(self);
            let enter = objc2_app_kit::NSApplication::sharedApplication(mtm).currentEvent()
                .is_some_and(|e| e.r#type() == objc2_app_kit::NSEventType::KeyDown && e.keyCode() == 36);
            if enter {
                let first = self.ivars().search.borrow().as_ref().and_then(|s| s.shown.first().copied());
                if let Some(i) = first {
                    self.search_pick(i);
                }
                return;
            }
            self.show_search_lines();
        }

        /// A line of the search sheet clicked.
        #[unsafe(method(searchPicked:))]
        fn search_picked(&self, sender: &NSControl) {
            self.search_pick(sender.tag().max(0) as usize);
        }

        /// A symbol in the symbol sheet clicked: its name is the button's tooltip.
        #[unsafe(method(symbolPicked:))]
        fn symbol_picked(&self, sender: &NSButton) {
            let Some(name) = sender.toolTip().map(|n| n.to_string()) else { return };
            self.close_sheet();
            self.ivars().edits.lk().push(Edit::Symbol(name));
            (self.ivars().wake)();
        }
    }

    impl Target {
        /// A pick from a combo box's list: at once (its action only comes on Return or
        /// leaving the field).
        /// The name typed: at once, letter by letter (the preview follows). Other text
        /// fields wait for Return or leaving them: the window is built anew after them.
        #[unsafe(method(controlTextDidChange:))]
        fn text_changed(&self, n: &objc2_foundation::NSNotification) {
            let Some(obj) = n.object() else { return };
            let Some(field) = obj.downcast_ref::<NSControl>() else { return };
            let is_name = matches!(self.ivars().slots.borrow().get(field.tag().max(0) as usize), Some(Slot::Name));
            if is_name {
                self.ivars().edits.lk().push(Edit::Name(field.stringValue().to_string()));
                (self.ivars().wake)();
            }
        }

        #[unsafe(method(comboBoxSelectionDidChange:))]
        fn combo_picked(&self, n: &objc2_foundation::NSNotification) {
            if let Some(obj) = n.object()
                && let Some(c) = obj.downcast_ref::<NSControl>()
            {
                // SAFETY: changed: is our own method on this class and takes one NSControl, which c is.
                let _: () = unsafe { msg_send![self, changed: c] };
            }
        }
    }

    unsafe impl NSObjectProtocol for Target {}
);

define_class!(
    // SAFETY: NSPanel has no subclassing requirements; this one only says it may take the
    // keyboard (a borderless window may not, by itself: its text fields need it).
    #[unsafe(super(NSPanel, NSWindow))]
    #[thread_kind = MainThreadOnly]
    #[name = "CTnextDockPanel"]
    pub struct DockPanel;

    impl DockPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }
        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }
    }
);

/// How wide the Inspector is, at the side of the main window (points).
pub const WIDTH: f64 = 480.0;

/// The width a tab has inside it (the margins of `pad_full` off).
pub(super) const ROOM: f64 = WIDTH - 32.0;

impl Target {
    fn new(mtm: MainThreadMarker, ivars: Ivars) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: plain NSObject init of a freshly allocated instance of our own class, as define_class! expects.
        unsafe { msg_send![super(this), init] }
    }

    /// Closes the open sheet (symbols, search, delete), if any. Taken out first: ending a
    /// sheet runs its handler at once, and that looks at `sheet` again.
    fn close_sheet(&self) {
        let open = self.ivars().sheet.borrow_mut().take();
        if let Some((parent, sheet)) = open {
            parent.endSheet(&sheet);
        }
        self.ivars().search.borrow_mut().take();
    }

    /// Before another control is shown: whatever was still going on for the old one stops,
    /// so it can't act on the new one (an open sheet, a shortcut being recorded).
    fn let_go(&self) {
        self.close_sheet();
        let recording = self.ivars().recording.borrow_mut().take();
        if let Some((monitor, b)) = recording {
            // SAFETY: the monitor came from addLocalMonitorForEventsMatchingMask and is removed once: it was just taken out of `recording`.
            unsafe { objc2_app_kit::NSEvent::removeMonitor(&monitor) };
            b.setTitle(&ns(t!("Record")));
        }
    }

    /// Records a shortcut: the next key pressed (with Cmd, Shift…) becomes it; Esc stops.
    /// The file or folder picked in macOS's open panel, as the action's new path (the
    /// home folder as "~/"); None when cancelled.
    fn choose_file(&self, (which, path): Loc) -> Option<Edit> {
        let mtm = MainThreadMarker::from(self);
        let panel = objc2_app_kit::NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(true);
        panel.setAllowsMultipleSelection(false);
        // (a package, such as a virtual machine or an app, is one thing to pick)
        panel.setTreatsFilePackagesAsDirectories(false);
        if panel.runModal() != objc2_app_kit::NSModalResponseOK {
            return None;
        }
        let chosen = panel.URL()?.path()?.to_string();
        let text = home_short(&chosen);
        let top = self.ivars().action.borrow().get(&which).cloned().unwrap_or_default();
        step_of(&top, path).and_then(|a| changed_action(a, &Field::Path, &text, 0, false)).map(|n| Edit::Action(which, with_step(&top, path, n)))
    }

    fn record(&self, sender: &NSControl, (which, path): Loc) {
        // a second click: stop
        if let Some((monitor, b)) = self.ivars().recording.borrow_mut().take() {
            // SAFETY: the monitor came from addLocalMonitorForEventsMatchingMask and is removed once: it was just taken out of `recording`.
            unsafe { objc2_app_kit::NSEvent::removeMonitor(&monitor) };
            b.setTitle(&ns(t!("Record")));
            return;
        }
        let Some(button) = sender.downcast_ref::<NSButton>().map(|b| b.retain()) else { return };
        button.setTitle(&ns(t!("Press the keys…")));
        let me = self.retain();
        let block = RcBlock::new(move |ev: NonNull<objc2_app_kit::NSEvent>| -> *mut objc2_app_kit::NSEvent {
            use objc2_app_kit::NSEventModifierFlags as M;
            // SAFETY: AppKit passes a valid NSEvent that lives for the whole handler call.
            let ev = unsafe { ev.as_ref() };
            let flags = ev.modifierFlags();
            let stop = || {
                if let Some((monitor, b)) = me.ivars().recording.borrow_mut().take() {
                    // SAFETY: the monitor came from addLocalMonitorForEventsMatchingMask and is removed once: it was just taken out of `recording`.
                    unsafe { objc2_app_kit::NSEvent::removeMonitor(&monitor) };
                    b.setTitle(&ns(t!("Record")));
                }
            };
            let code = ev.keyCode();
            if code == 53 && !flags.intersects(M::Command | M::Shift | M::Option | M::Control) {
                stop();
                return std::ptr::null_mut();
            }
            let Some(name) = crate::actions::key_name(code) else { return ev as *const _ as *mut _ };
            let mut parts = Vec::new();
            if flags.contains(M::Control) {
                parts.push("ctrl");
            }
            if flags.contains(M::Option) {
                parts.push("alt");
            }
            if flags.contains(M::Shift) {
                parts.push("shift");
            }
            if flags.contains(M::Command) {
                parts.push("cmd");
            }
            parts.push(name);
            let keys = parts.join("+");
            stop();
            let top = me.ivars().action.borrow().get(&which).cloned().unwrap_or_default();
            let a = with_step(&top, path, Action::Shortcut { keys });
            me.ivars().action.borrow_mut().insert(which, a.clone());
            me.ivars().edits.lk().push(Edit::Action(which, a));
            (me.ivars().wake)();
            std::ptr::null_mut()
        });
        // SAFETY: AppKit copies the handler block; it reads the event and our own state only; the monitor is kept in `recording` and removed exactly once.
        let monitor = unsafe { objc2_app_kit::NSEvent::addLocalMonitorForEventsMatchingMask_handler(objc2_app_kit::NSEventMask::KeyDown, &block) };
        if let Some(m) = monitor {
            *self.ivars().recording.borrow_mut() = Some((m, button));
        }
    }

    fn slot(&self, s: Slot) -> isize {
        let mut slots = self.ivars().slots.borrow_mut();
        slots.push(s);
        slots.len() as isize - 1
    }

    /// The search sheet for a long list: type a bit of a name (anywhere in it, or in its
    /// id), click a line or press Return for the first.
    fn open_search(&self, sender: &NSControl, loc: Loc, field: Field, labels: Vec<String>) {
        let mtm = MainThreadMarker::from(self);
        let Some(parent) = sender.window() else { return };
        let values: &[String] = match &field {
            Field::PluginParam(_, values, _) | Field::Choose(_, values) | Field::LrParam(values) => values,
            _ => &[],
        };
        let keys = labels.iter().enumerate().map(|(i, l)| search_text(&format!("{l} {}", values.get(i).map(String::as_str).unwrap_or("")))).collect();
        let input = objc2_app_kit::NSSearchField::initWithFrame(
            objc2_app_kit::NSSearchField::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(380.0, 26.0)),
        );
        input.setPlaceholderString(Some(&ns(t!("Type part of a name"))));
        input.widthAnchor().constraintEqualToConstant(380.0).setActive(true);
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            input.setTarget(Some(self));
            input.setAction(Some(sel!(searchTyped:)));
        }
        let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(380.0, 320.0)));
        scroll.setHasVerticalScroller(true);
        scroll.widthAnchor().constraintEqualToConstant(380.0).setActive(true);
        scroll.heightAnchor().constraintEqualToConstant(320.0).setActive(true);
        let both = vstack(mtm, &[input.v(), scroll.v()], 8.0);
        both.setFrameSize(NSSize::new(380.0, 354.0));
        *self.ivars().search.borrow_mut() = Some(Search { loc, field, labels, keys, shown: Vec::new(), input: input.clone(), scroll });
        self.show_search_lines();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&ns(t!("Choose")));
        alert.addButtonWithTitle(&ns(t!("Cancel")));
        alert.setAccessoryView(Some(&both));
        let me = self.retain();
        let block = RcBlock::new(move |_: NSModalResponse| {
            if let Ok(mut s) = me.ivars().sheet.try_borrow_mut() {
                s.take();
            }
            if let Ok(mut s) = me.ivars().search.try_borrow_mut() {
                s.take();
            }
        });
        alert.beginSheetModalForWindow_completionHandler(&parent, Some(&block));
        *self.ivars().sheet.borrow_mut() = Some((parent, alert.window()));
        alert.window().makeFirstResponder(Some(&input));
    }

    /// The lines of the search sheet that match what is typed (at most 300).
    fn show_search_lines(&self) {
        let mtm = MainThreadMarker::from(self);
        let mut search = self.ivars().search.borrow_mut();
        let Some(s) = search.as_mut() else { return };
        s.shown = search_lines(&s.keys, &s.input.stringValue().to_string());
        let mut lines: Vec<Retained<NSView>> = Vec::new();
        for &i in s.shown.iter().take(300) {
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(&s.labels[i]), Some(self), Some(sel!(searchPicked:)), mtm) };
            b.setBordered(false);
            b.setAlignment(objc2_app_kit::NSTextAlignment::Left);
            b.setTag(i as isize);
            b.widthAnchor().constraintEqualToConstant(356.0).setActive(true);
            lines.push(b.v());
        }
        if s.shown.is_empty() {
            lines.push(label(mtm, t!("Nothing found")).v());
        } else if s.shown.len() > 300 {
            lines.push(label(mtm, &t!("… and {n} more: type more of the name", n = s.shown.len() - 300)).v());
        }
        let list = vstack(mtm, &lines, 2.0);
        let size = list.fittingSize();
        list.setFrame(NSRect::new(NSPoint::new(4.0, 4.0), size));
        // from the top down
        // SAFETY: init of a freshly allocated NSView subclass of ours, on the main thread.
        let doc: Retained<TopDown> = unsafe { msg_send![TopDown::alloc(mtm), init] };
        doc.setFrameSize(NSSize::new(370.0, size.height + 8.0));
        doc.addSubview(&list);
        s.scroll.setDocumentView(Some(&doc));
    }

    /// A line picked in the search sheet: the setting changes, the sheet closes.
    fn search_pick(&self, i: usize) {
        let Some(s) = self.ivars().search.borrow_mut().take() else { return };
        let (which, path) = s.loc;
        let top = self.ivars().action.borrow().get(&which).cloned().unwrap_or_default();
        let edit = step_of(&top, path)
            .and_then(|a| changed_action(a, &s.field, &s.labels[i], i as isize, false))
            .map(|n| Edit::Action(which, with_step(&top, path, n)));
        // taken first: ending the sheet calls its handler, which looks at it again
        let open = self.ivars().sheet.borrow_mut().take();
        if let Some((parent, sheet)) = open {
            parent.endSheet(&sheet);
        }
        if let Some(e) = edit {
            if let Edit::Action(which, a) = &e {
                self.ivars().action.borrow_mut().insert(*which, a.clone());
            }
            self.ivars().edits.lk().push(e);
            (self.ivars().wake)();
        }
    }
}

/// A colour as RGB (in sRGB).
fn rgb(c: &NSColor) -> Option<[u8; 3]> {
    let c = c.colorUsingColorSpace(&objc2_app_kit::NSColorSpace::sRGBColorSpace())?;
    let f = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some([f(c.redComponent()), f(c.greenComponent()), f(c.blueComponent())])
}

/// A picture of CTnext's as an NSImage (`points`: its size on screen).
fn image(c: &Canvas, points: f64) -> Option<Retained<NSImage>> {
    let mut bytes = Vec::new();
    {
        let mut e = png::Encoder::new(&mut bytes, c.w as u32, c.h as u32);
        e.set_color(png::ColorType::Rgba);
        e.write_header().ok()?.write_image_data(&c.rgba).ok()?;
    }
    let data = NSData::with_bytes(&bytes);
    let img = NSImage::initWithData(NSImage::alloc(), &data)?;
    img.setSize(NSSize::new(points, points * c.h as f64 / c.w.max(1) as f64));
    Some(img)
}

pub struct Inspector {
    mtm: MainThreadMarker,
    window: Retained<NSWindow>,
    target: Retained<Target>,
    edits: Arc<Mutex<Vec<Edit>>>,
    shown: Option<Shown>,
    // what is updated without building anew
    preview: Option<Retained<NSImageView>>,
    name: Option<Retained<NSTextField>>,
    /// The row to pick, add and remove a key's states (for the width check).
    states_row: Option<Retained<NSView>>,
    style_buttons: Vec<Retained<NSButton>>,
    /// The colour swatches with their colour: the ring moves without building anew (that
    /// would take the colour well away while you drag in it).
    swatches: Vec<(Retained<NSButton>, [u8; 3])>,
    /// While building: which action and step of a macro the settings are for.
    path: std::cell::Cell<Loc>,
    /// Typing finished only as another control was chosen: for the one shown before.
    late: Vec<Edit>,
    /// A wheel page was renamed while its name was typed: the lists follow afterwards.
    names_stale: bool,
    /// Built anew at the next refresh, though nothing changed (a size menu put back).
    stale: bool,
}

impl Inspector {
    pub fn new(mtm: MainThreadMarker, edits: Arc<Mutex<Vec<Edit>>>, wake: impl Fn() + 'static) -> Inspector {
        let target = Target::new(
            mtm,
            Ivars {
                slots: RefCell::new(Vec::new()),
                edits: edits.clone(),
                wake: Rc::new(wake),
                sheet: RefCell::new(None),
                search: RefCell::new(None),
                pages: RefCell::new(Vec::new()),
                holder: RefCell::new(None),
                tab: std::cell::Cell::new(0),
                action: RefCell::new(BTreeMap::new()),
                recording: RefCell::new(None),
            },
        );
        // a panel without a frame of its own, laid against the main window's side (see dock)
        // SAFETY: NSPanel's designated initializer on a freshly allocated instance of our subclass, with valid geometry, style and backing values, on the main thread.
        let panel: Retained<DockPanel> = unsafe {
            msg_send![DockPanel::alloc(mtm), initWithContentRect: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WIDTH, 640.0)),
                styleMask: NSWindowStyleMask::Borderless, backing: objc2_app_kit::NSBackingStoreType::Buffered, defer: false]
        };
        let panel: Retained<NSPanel> = panel.into_super();
        // the keyboard only when a text field needs it: the main window stays the active one
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setHidesOnDeactivate(false);
        let window: Retained<NSWindow> = panel.into_super();
        // SAFETY: the window is owned by a Retained we keep, so AppKit must not release it when it closes; false asks exactly that.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setHasShadow(false);
        window.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(40.0 / 255.0, 40.0 / 255.0, 42.0 / 255.0, 1.0)));
        Inspector {
            mtm,
            window,
            target,
            edits,
            shown: None,
            preview: None,
            name: None,
            states_row: None,
            style_buttons: Vec::new(),
            swatches: Vec::new(),
            path: std::cell::Cell::new((0, None)),
            late: Vec::new(),
            names_stale: false,
            stale: false,
        }
    }

    /// Lies against the right side of the main window's content, as high as it; moves and
    /// sizes with it.
    pub fn dock(&self, main: &NSWindow) {
        let attached = self.window.parentWindow().is_some_and(|p| std::ptr::eq(&*p, main));
        if !attached {
            // SAFETY: both are live windows; the child stays with its parent until removed
            unsafe { main.addChildWindow_ordered(&self.window, objc2_app_kit::NSWindowOrderingMode::Above) };
        }
        let content = main.contentRectForFrameRect(main.frame());
        let want = NSRect::new(NSPoint::new(content.origin.x + content.size.width - WIDTH, content.origin.y), NSSize::new(WIDTH, content.size.height));
        let now = self.window.frame();
        if (now.origin.x - want.origin.x).abs() > 0.5
            || (now.origin.y - want.origin.y).abs() > 0.5
            || (now.size.width - want.size.width).abs() > 0.5
            || (now.size.height - want.size.height).abs() > 0.5
        {
            self.window.setFrame_display(want, true);
        }
        if !self.window.isVisible() {
            self.window.orderFront(None);
        }
    }

    /// Away (the main window's side is free again).
    pub fn hide(&self) {
        if let Some(parent) = self.window.parentWindow() {
            parent.removeChildWindow(&self.window);
        }
        self.window.orderOut(None);
    }

    /// Shows the chosen control; built anew when another one is chosen, else only what
    /// changed (the preview, the style chosen, the name when it isn't being typed).
    pub fn refresh(&mut self, s: Option<Shown>) {
        // wheel page names are compared apart: typing one changes them letter by letter,
        // and building anew then would take the field away after every letter
        let without_names = |x: &Shown| {
            let mut x = x.clone();
            if let Some(w) = &mut x.wheel {
                w.pages.clear();
            }
            if let Some(a) = &mut x.act {
                a.wheel_pages.clear();
            }
            x
        };
        let same = match (&self.shown, &s) {
            (Some(a), Some(b)) => {
                let (a, b) = (without_names(a), without_names(b));
                a.key == b.key
                    && a.kind == b.kind
                    && a.plugin == b.plugin
                    && a.icon == b.icon
                    && a.block == b.block
                    && a.accent == b.accent
                    // (another look greys "Graph of" out or in; limits typed are not this)
                    && a.value.map(|v| (v.look, v.source)) == b.value.map(|v| (v.look, v.source))
                    && a.page_color == b.page_color
                    && a.tint == b.tint
                    && a.action == b.action
                    && a.act == b.act
                    && a.wheel == b.wheel
                    && a.standard == b.standard
                    && a.problem == b.problem
                    // (sent when the typing is done, or by "Use": the field shows it)
                    && a.hint == b.hint
            }
            (None, None) => true,
            _ => false,
        };
        let names_changed = same
            && match (&self.shown, &s) {
                (Some(a), Some(b)) => {
                    a.wheel.as_ref().map(|w| &w.pages) != b.wheel.as_ref().map(|w| &w.pages)
                        || a.act.as_ref().map(|x| &x.wheel_pages) != b.act.as_ref().map(|x| &x.wheel_pages)
                }
                _ => false,
            };
        self.names_stale |= names_changed;
        // the lists show the new names once the typing is over
        let same = same && !(self.names_stale && !self.typing_name()) && !std::mem::take(&mut self.stale);
        if !same {
            self.names_stale = false;
            let other = self.shown.as_ref().map(|o| &o.key) != s.as_ref().map(|n| &n.key);
            if other {
                self.target.let_go();
            }
            // A field still being typed in sends its text when it goes: let it go now,
            // while its tag still means what it meant. For another control that text belongs
            // to the old one: handed back apart (`take_late`), so it goes to the old one and
            // can't land on the new one ("Kopieer" from a round button on a touch key).
            let queued = self.target.ivars().edits.lk().len();
            self.window.makeFirstResponder(None);
            if other {
                let mut edits = self.target.ivars().edits.lk();
                let at = queued.min(edits.len());
                self.late.extend(edits.drain(at..));
            }
            self.build(s.as_ref());
        } else if let Some(s) = &s {
            if let (Some(v), Some(p)) = (&self.preview, &s.preview)
                && self.shown.as_ref().and_then(|o| o.preview.as_ref()) != Some(p)
            {
                let shaped = if s.kind == Kind::Wheel { crate::render::round_screen(p) } else { clear_corners(p) };
                v.setImage(image(&shaped, 120.0).as_deref());
            }
            let style_changed = self.shown.as_ref().is_none_or(|o| o.style != s.style);
            for (i, b) in self.style_buttons.iter().enumerate() {
                if let Some(c) = s.styles.get(i)
                    && (style_changed || self.shown.as_ref().and_then(|o| o.styles.get(i)) != Some(c))
                {
                    b.setImage(image(&style_picture(c, KeyStyle::ALL.get(i) == Some(&s.style), accent_color()), 60.0).as_deref());
                }
            }
            // another colour chosen: the ring goes to it
            if self.shown.as_ref().is_some_and(|o| o.color != s.color || o.page_color != s.page_color) {
                for (b, c) in &self.swatches {
                    b.setImage(image(&dot(*c, *c == s.color && !s.page_color), 22.0).as_deref());
                }
            }
            if let Some(f) = &self.name
                && !self.typing_name()
                && f.stringValue().to_string() != s.name
            {
                f.setStringValue(&ns(&s.name));
            }
        }
        self.shown = s;
    }

    fn button(&self, title: &str, e: Edit) -> Retained<NSButton> {
        let tgt: &AnyObject = &self.target;
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(tgt), Some(sel!(changed:)), self.mtm) };
        b.setTag(self.target.slot(Slot::Do(e)));
        b
    }

    fn check(&self, title: &str, on: bool, f: fn(bool) -> Edit) -> Retained<NSButton> {
        let tgt: &AnyObject = &self.target;
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(title), Some(tgt), Some(sel!(changed:)), self.mtm) };
        b.setTag(self.target.slot(Slot::Check(f)));
        b.setState(if on { 1 } else { 0 });
        b
    }

    fn popup(&self, items: &[String], chosen: usize, slot: Slot, width: f64) -> Retained<NSPopUpButton> {
        let tgt: &AnyObject = &self.target;
        let p = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(self.mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, 26.0)), false);
        for i in items {
            p.addItemWithTitle(&ns(i));
        }
        p.selectItemAtIndex(chosen as isize);
        p.setTag(self.target.slot(slot));
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            p.setTarget(Some(tgt));
            p.setAction(Some(sel!(changed:)));
        }
        p.widthAnchor().constraintEqualToConstant(width).setActive(true);
        p
    }

    /// "The block hides these keys": made bigger only when that is answered with yes;
    /// otherwise the size menus show the size it has again.
    pub fn ask_cover(&self, names: &[String], w: u8, h: u8) {
        let alert = NSAlert::new(self.mtm);
        alert.setMessageText(&ns(&t!("The block covers {keys}", keys = names.join(", "))));
        alert.setInformativeText(&ns(t!("Those keys are kept, out of sight: make the block smaller again and they are back.")));
        alert.addButtonWithTitle(&ns(t!("Make it bigger")));
        alert.addButtonWithTitle(&ns(t!("Cancel")));
        let target = self.target.clone();
        let block = RcBlock::new(move |r: NSModalResponse| {
            if let Ok(mut s) = target.ivars().sheet.try_borrow_mut() {
                s.take();
            }
            if r == objc2_app_kit::NSAlertFirstButtonReturn {
                target.ivars().edits.lk().push(Edit::BlockSure(w, h));
            } else {
                // (not built anew while the question is open: that would close it at once)
                target.ivars().edits.lk().push(Edit::BlockKeep);
            }
            (target.ivars().wake)();
        });
        alert.beginSheetModalForWindow_completionHandler(&self.window, Some(&block));
        *self.target.ivars().sheet.borrow_mut() = Some((self.window.clone(), alert.window()));
    }

    /// Builds the window anew at the next refresh.
    pub fn rebuild(&mut self) {
        self.stale = true;
    }

    /// "Delete this wheel page?"
    pub fn ask_delete_wheel(&self, name: &str) {
        let alert = NSAlert::new(self.mtm);
        alert.setMessageText(&ns(&t!("Delete {name}?", name = name)));
        alert.setInformativeText(&ns(t!("Buttons that went to this wheel page then do nothing any more. Undo (⌘Z) does work.")));
        alert.addButtonWithTitle(&ns(t!("Delete")));
        alert.addButtonWithTitle(&ns(t!("Cancel")));
        let target = self.target.clone();
        let block = RcBlock::new(move |r: NSModalResponse| {
            if let Ok(mut s) = target.ivars().sheet.try_borrow_mut() {
                s.take();
            }
            if r == objc2_app_kit::NSAlertFirstButtonReturn {
                target.ivars().edits.lk().push(Edit::WheelDelete);
                (target.ivars().wake)();
            }
        });
        alert.beginSheetModalForWindow_completionHandler(&self.window, Some(&block));
        *self.target.ivars().sheet.borrow_mut() = Some((self.window.clone(), alert.window()));
    }

    /// The sheet with the symbols to pick from.
    pub fn pick_symbol(&self) {
        let mtm = self.mtm;
        let tgt: &AnyObject = &self.target;
        let per_row = 8;
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        let mut row: Vec<Retained<NSView>> = Vec::new();
        for (name, _) in crate::symbols::PICKER {
            let Some(img) = crate::icons::tabler(name, 64) else { continue };
            let c = Canvas { w: img.w, h: img.h, rgba: img.px };
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            let b = unsafe { NSButton::buttonWithImage_target_action(&image(&c, 26.0).unwrap_or_default(), Some(tgt), Some(sel!(symbolPicked:)), mtm) };
            b.setBezelStyle(objc2_app_kit::NSBezelStyle::SmallSquare);
            b.setToolTip(Some(&ns(name)));
            b.widthAnchor().constraintEqualToConstant(40.0).setActive(true);
            b.heightAnchor().constraintEqualToConstant(36.0).setActive(true);
            row.push(b.v());
            if row.len() == per_row {
                rows.push(hstack(mtm, &std::mem::take(&mut row)));
            }
        }
        if !row.is_empty() {
            rows.push(hstack(mtm, &row));
        }
        let grid = vstack(mtm, &rows, 4.0);
        grid.setFrameSize(grid.fittingSize());
        let scroll =
            NSScrollView::initWithFrame(NSScrollView::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(grid.fittingSize().width + 20.0, 360.0)));
        scroll.setHasVerticalScroller(true);
        scroll.setDocumentView(Some(&grid));
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&ns(t!("Choose a symbol")));
        alert.addButtonWithTitle(&ns(t!("Cancel")));
        alert.setAccessoryView(Some(&scroll));
        let target = self.target.clone();
        let block = RcBlock::new(move |_: NSModalResponse| {
            if let Ok(mut s) = target.ivars().sheet.try_borrow_mut() {
                s.take();
            }
        });
        alert.beginSheetModalForWindow_completionHandler(&self.window, Some(&block));
        *self.target.ivars().sheet.borrow_mut() = Some((self.window.clone(), alert.window()));
    }

    /// Draws the window into a PNG (for checking it).
    pub fn save_picture(&self, path: &str) -> Result<(), String> {
        save_window(&self.window, path)
    }

    pub fn take_edits(&self) -> Vec<Edit> {
        std::mem::take(&mut *self.edits.lk())
    }

    /// Whether the name field is being typed in now.
    fn typing_name(&self) -> bool {
        let Some(f) = &self.name else { return false };
        self.window.firstResponder().is_some_and(|r| {
            let editor: Option<Retained<objc2_app_kit::NSText>> = f.currentEditor();
            editor.is_some_and(|e| std::ptr::eq(&*r as *const _ as *const u8, &*e as *const _ as *const u8))
        })
    }

    /// What was typed for the control shown before the last change of control.
    pub fn take_late(&mut self) -> Vec<Edit> {
        std::mem::take(&mut self.late)
    }
}
