//! The Inspector (a real macOS window, see inspector_mac): what it shows of the control
//! chosen in the drawing, and the changes made in it.

use super::*;
use crate::config::{KEY_COLUMNS, KEY_ROWS, KeyStyle, KnobBinding};
use crate::inspector_mac::{ActionInfo, Edit, Inspector, ItemOp, Kind, Pick, Shown, WheelInfo};
use crate::render::{Canvas, Look};

/// The Inspector and what it asks for.
#[derive(Default)]
pub struct InspectorWindow {
    /// Asked to show it (a click in the drawing).
    pub open: bool,
    /// Asked to show or hide it (menu: Inspector, ⌘I).
    pub toggle: bool,
    native: Option<Inspector>,
    edits: std::sync::Arc<std::sync::Mutex<Vec<Edit>>>,
    /// What the Inspector showed when its changes were made.
    shown_for: Option<Target>,
    /// What the symbol sheet was opened for (its choice comes later).
    sheet_for: Option<Target>,
    /// A key with two states whose second state is being edited: (profile, page, key).
    second: Option<(usize, usize, Control)>,
}

/// The control a change is for: profile, page, knob page, the control, the wheel page.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Target {
    profile: usize,
    page: usize,
    bank: usize,
    control: Control,
    wheel: Option<usize>,
    /// The second state of a key with two.
    second: bool,
}

/// The main window (the one CTnext draws in).
fn main_window() -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
    let mtm = objc2::MainThreadMarker::new()?;
    objc2_app_kit::NSApplication::sharedApplication(mtm).windows().iter().find(|w| super::is_main_window(w) && w.isVisible() && !w.isMiniaturized())
}

/// The parts of a control the Inspector changes.
enum Part<'a> {
    Key(&'a mut KeyBinding),
    Knob(&'a mut KnobBinding),
}

impl CtnextApp {
    /// The Inspector lies against the main window's right side while it is on (asked for
    /// with ⌘I or a click in the drawing; remembered), shows the control chosen, and makes
    /// the changes made in it.
    pub(super) fn inspector_window(&mut self, ctx: &egui::Context, now: f64) {
        if self.screenshot.is_some() {
            return;
        }
        if std::mem::take(&mut self.inspector.toggle) {
            self.cfg.inspector_open = !self.cfg.inspector_open;
            self.save_at = Some(now + 1.0);
        }
        if std::mem::take(&mut self.inspector.open) && !self.cfg.inspector_open {
            self.cfg.inspector_open = true;
            self.save_at = Some(now + 1.0);
        }
        let main = if self.cfg.inspector_open && self.main_visible { main_window() } else { None };
        let Some(main) = main else {
            if let Some(n) = &self.inspector.native {
                n.hide();
            }
            return;
        };
        let Some(mtm) = objc2::MainThreadMarker::new() else { return };
        if self.inspector.native.is_none() {
            let c = ctx.clone();
            self.inspector.native = Some(Inspector::new(mtm, self.inspector.edits.clone(), move || c.request_repaint()));
        }
        if let Some(n) = &self.inspector.native {
            n.dock(&main);
        }
        let edits = self.inspector.native.as_ref().map(|n| n.take_edits()).unwrap_or_default();
        for e in edits {
            // only for the control it was made for: the console may have gone to another
            // page or profile since (a symbol sheet stays open a while)
            let made_for = match &e {
                Edit::Symbol(name) if !name.is_empty() => self.inspector.sheet_for.take(),
                _ => self.inspector.shown_for,
            };
            if made_for != self.inspector_target() {
                self.log(t!("Not changed: the Inspector shows another control now"));
                continue;
            }
            self.inspector_edit(e, now);
            self.inspector.shown_for = self.inspector_target();
        }
        let was = self.inspector.shown_for;
        self.inspector.shown_for = self.inspector_target();
        let shown = self.inspector_shown();
        let late = match &mut self.inspector.native {
            Some(n) => {
                n.refresh(shown);
                n.take_late()
            }
            None => Vec::new(),
        };
        // typing that ended because another control was chosen belongs to the one before
        if let Some(was) = was.filter(|w| Some(*w) != self.inspector.shown_for) {
            for e in late {
                self.late_edit(was, e, now);
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
    }

    /// A field's text that was committed only as another control was chosen: put on the
    /// control it was typed for (its text and actions; anything else is left).
    fn late_edit(&mut self, t: Target, e: Edit, now: f64) {
        let Some(p) = self.cfg.profiles.get_mut(t.profile) else { return };
        let part = match t.control {
            Control::Key(i) => p.pages.get_mut(t.page).and_then(|pg| pg.keys.get_mut(i as usize)).map(Part::Key),
            Control::Round(i) => p.round.get_mut(i as usize).map(Part::Key),
            Control::Square(i) => p.square.get_mut(i as usize).map(Part::Key),
            Control::Knob(i) => p.knob_pages_mut().get_mut(t.bank).and_then(|b| b.knobs.get_mut(i as usize)).map(Part::Knob),
            Control::Wheel if t.wheel.is_none() => Some(Part::Knob(&mut p.wheel)),
            _ => None,
        };
        let done = match (part, e) {
            // (typed for the second state of a key with two: it goes there)
            (Some(Part::Key(k)), Edit::Name(n)) => {
                match (&mut k.second, t.second) {
                    (Some(s), true) => s.label = n,
                    _ => k.label = n,
                }
                true
            }
            (Some(Part::Key(k)), Edit::Letters(l)) => {
                k.letters = l;
                true
            }
            (Some(Part::Key(k)), Edit::Action(3, a)) => {
                k.fn_action = a;
                true
            }
            (Some(Part::Key(k)), Edit::Action(_, a)) => {
                match (&mut k.second, t.second) {
                    (Some(s), true) => s.action = a,
                    _ => k.action = a,
                }
                true
            }
            (Some(Part::Knob(k)), Edit::Name(n)) => {
                k.label = n;
                true
            }
            (Some(Part::Knob(k)), Edit::Hint(h)) => {
                k.hint = h;
                true
            }
            (Some(Part::Knob(k)), Edit::Action(1, a)) => {
                k.left = a;
                true
            }
            (Some(Part::Knob(k)), Edit::Action(2, a)) => {
                k.right = a;
                true
            }
            (Some(Part::Knob(k)), Edit::Action(_, a)) => {
                k.press = a;
                true
            }
            _ => false,
        };
        if done {
            self.changed(now);
        }
    }

    /// Try: does the action now. One that works only in an app in front (Final Cut Pro,
    /// DaVinci Resolve) brings that app there first and waits for it (at most 3 s), then
    /// does it: from this window CTnext itself is in front. Keys go to the app that was
    /// in front before CTnext, the same way (see `try_in`).
    fn try_action(&mut self, a: Action, now: f64) {
        self.log(t!("Test: {p0}", p0 = a.describe()));
        // a stopwatch is the key's own: Try taps it (start or pause), as on the console
        if a == Action::Timer
            && let Some(Control::Key(i)) = self.selected
        {
            self.engine.live.lk().press_timer(i as usize, std::time::Duration::ZERO, std::time::Instant::now());
            return self.engine.send(EngineIn::Redraw);
        }
        let Some(app) = crate::actions::try_in(&a, self.other_app.as_ref()) else { return self.run_action(a, now) };
        if !crate::actions::bring_to_front(&app) {
            return self.log(t!("Try needs that app to be running: open it first."));
        }
        let (tx, live) = (self.engine.tx.clone(), self.engine.live.clone());
        std::thread::spawn(move || {
            for _ in 0..60 {
                if crate::actions::app_in_front(&app) {
                    // (a moment more: its window takes keys only once it is active)
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    let _ = tx.send(EngineIn::Run(a));
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            // (said, not silently dropped: the press seemed to do nothing otherwise)
            live.lk().add_log(t!("Try: the app did not come to the front within 3 seconds, so nothing was pressed.").into());
        });
    }

    /// The control the Inspector is about now.
    fn inspector_target(&self) -> Option<Target> {
        Some(Target {
            profile: self.profile,
            page: self.page,
            bank: self.knob_bank(),
            control: self.selected?,
            wheel: self.wheel_edit,
            second: self.editing_second(),
        })
    }

    /// The Inspector shows the second state of the key chosen (a key with two states).
    fn editing_second(&self) -> bool {
        let Some(c @ Control::Key(i)) = self.selected else { return false };
        self.inspector.second == Some((self.profile, self.page, c))
            && self.prof().pages.get(self.page).and_then(|p| p.keys.get(i as usize)).is_some_and(|k| k.second.is_some())
    }

    /// Room for the Inspector at the right side of the main window, while it is on.
    pub(super) fn inspector_room(&self) -> Option<f32> {
        (self.cfg.inspector_open && self.screenshot.is_none()).then_some(crate::inspector_mac::WIDTH as f32)
    }

    /// The control chosen, as the Inspector shows it.
    fn inspector_shown(&self) -> Option<Shown> {
        let c = self.selected?;
        let p = self.prof();
        let page = p.pages.get(self.page)?;
        let r = &self.renderer;
        let key = format!("{}-{}-{}-{:?}", self.profile, self.page, self.knob_bank(), c);
        let subtitle_page = t!("on page \"{p0}\"", p0 = page.name);
        let shared = t!("same on every page · its lamp lights in the chosen color").to_string();
        let plain = |label: &str, color: [u8; 3], icon: &str, tint: bool| r.key_styled(label, color, false, icon, tint, &Look::default());
        match c {
            Control::Key(i) => {
                let own = page.keys.get(i as usize)?;
                let i = i as usize;
                // a key with two states: the state edited, as if it were the key
                let second = self.editing_second();
                let mut swapped = own.clone();
                if second {
                    swapped.swap_state();
                }
                let k = &swapped;
                let key = if second { format!("{key}-second") } else { key };
                // exactly as the console shows it (a plug-in's value too), and in each style;
                // a key with two states: the state edited (the console may show the other)
                let (preview, styles) = if k.second.is_some() {
                    let look = |style| Look { style, accent: k.accent, ..Look::default() };
                    let draw = |style| r.key_styled(&k.label, page.key_color(k), false, &k.icon, k.icon_tint, &look(style));
                    (draw(k.style), KeyStyle::ALL.iter().map(|s| draw(*s)).collect::<Vec<_>>())
                } else {
                    let l = self.engine.live.lk();
                    (l.key_picture(r, i, None, true), KeyStyle::ALL.iter().map(|s| l.key_picture(r, i, Some(*s), false)).collect::<Vec<_>>())
                };
                Some(Shown {
                    act: Some(self.press_info(&k.action)),
                    wheel: None,
                    standard: None,
                    problem: crate::plugins::face(&format!("k{}", page.key_owners()[i])).and_then(|f| f.problem),
                    key,
                    kind: Kind::TouchKey,
                    title: c.name(),
                    subtitle: subtitle_page,
                    name: k.label.clone(),
                    color: k.color,
                    page_color: k.page_color,
                    icon: k.icon.clone(),
                    tint: k.icon_tint,
                    style: k.style,
                    accent: k.accent,
                    plugin: matches!(k.action, Action::Plugin { .. }),
                    cover: crate::plugins::brings_picture(&k.action),
                    block: (k.block.w, k.block.h, (KEY_COLUMNS - i % KEY_COLUMNS) as u8, (KEY_ROWS - i / KEY_COLUMNS) as u8, k.block.fit),
                    action: k.action.describe(),
                    preview: Some(preview),
                    styles,
                    hint: None,
                    letters: Some((k.letters.clone(), crate::render::initials(&k.label))),
                    two_states: k.second.is_some().then_some(second),
                })
            }
            Control::Round(i) | Control::Square(i) => {
                let b = if matches!(c, Control::Round(_)) { p.round.get(i as usize)? } else { p.square.get(i as usize)? };
                let mut lamp = Canvas::new(90, 90, [0, 0, 0]);
                lamp.disc(45.0, 45.0, 40.0, [24, 24, 28]);
                lamp.ring(45.0, 45.0, 36.0, 41.0, b.color);
                r.text_in_box(&mut lamp, if b.label.is_empty() { "" } else { &b.label }, 14.0, 20.0, 62.0, 50.0, 18.0, [235, 235, 240]);
                Some(Shown {
                    act: Some(self.button_info(b)),
                    wheel: None,
                    standard: p.standard_fixed(matches!(c, Control::Square(_)), i as usize).map(|a| a.describe()),
                    problem: None,
                    key,
                    kind: Kind::Button,
                    title: c.name(),
                    subtitle: shared,
                    name: b.label.clone(),
                    color: b.color,
                    page_color: false,
                    icon: b.icon.clone(),
                    tint: b.icon_tint,
                    style: KeyStyle::Dark,
                    accent: Default::default(),
                    plugin: false,
                    cover: false,
                    block: (1, 1, 1, 1, false),
                    action: b.action.describe(),
                    preview: Some(lamp),
                    styles: Vec::new(),
                    hint: None,
                    letters: None,
                    two_states: None,
                })
            }
            Control::Knob(i) => {
                let k = p.knob_pages().get(self.knob_bank())?.knobs.get(i as usize)?;
                Some(Shown {
                    act: Some(self.knob_info(k, true)),
                    wheel: None,
                    standard: None,
                    problem: crate::plugins::face(&format!("n{i}")).and_then(|f| f.problem),
                    key,
                    kind: Kind::Knob,
                    title: c.name(),
                    subtitle: subtitle_page,
                    name: k.label.clone(),
                    color: k.color,
                    page_color: false,
                    icon: k.icon.clone(),
                    tint: k.icon_tint,
                    style: KeyStyle::Dark,
                    accent: Default::default(),
                    plugin: false,
                    cover: false,
                    block: (1, 1, 1, 1, false),
                    action: format!("↺ {}   ↻ {}", k.left.describe(), k.right.describe()),
                    preview: Some(plain(&k.label, k.color, &k.icon, k.icon_tint)),
                    styles: Vec::new(),
                    hint: Some((k.hint.clone(), crate::engine::knob_hint(k))),
                    letters: None,
                    two_states: None,
                })
            }
            Control::Wheel => {
                let w = &p.wheel;
                let edit = self.wheel_edit.filter(|i| *i < p.wheel_pages.len());
                let name_of = |i: usize| {
                    let n = &p.wheel_pages[i].name;
                    if n.trim().is_empty() { t!("Wheel page {p0}", p0 = i + 1) } else { n.clone() }
                };
                let wheel = WheelInfo {
                    pages: (0..p.wheel_pages.len()).map(name_of).collect(),
                    edit,
                    layouts: super::editors::LAYOUTS.iter().map(|(_, n)| crate::i18n::tr(n).to_string()).collect(),
                    layout: edit.and_then(|i| super::editors::LAYOUTS.iter().position(|(l, _)| *l == p.wheel_pages[i].layout)).unwrap_or(0),
                    colour: edit
                        .filter(|i| p.wheel_pages[*i].layout == crate::config::WheelLayout::Colour)
                        .map(|i| p.wheel_pages[i].colour_wheel.min(3) as usize),
                    ring: edit.map(|i| p.wheel_pages[i].ring).unwrap_or_default(),
                    tap_next: edit.is_some_and(|i| p.wheel_pages[i].tap_next),
                    place: match edit {
                        Some(i) if p.wheel_default == Some(i) => 0,
                        Some(i) if p.wheel_defaults.get(&self.page) == Some(&i) => 1,
                        _ => 2,
                    },
                    key_page: page.name.clone(),
                    others: edit.map(|i| p.wheel_defaults.iter().filter(|(pg, w)| **w == i && **pg != self.page).count()).unwrap_or(0),
                    default_page: if edit.is_none() { p.wheel_default.filter(|d| *d < p.wheel_pages.len()).map(name_of) } else { None },
                };
                let (name, act) = match edit {
                    Some(i) => (p.wheel_pages[i].name.clone(), self.wheel_page_info(&p.wheel_pages[i])),
                    None => (w.label.clone(), self.knob_info(w, false)),
                };
                let preview = self.engine.live.lk().wheel_canvas(r);
                Some(Shown {
                    act: Some(act),
                    wheel: Some(wheel),
                    standard: None,
                    problem: crate::plugins::face("wheel").and_then(|f| f.problem),
                    key: format!("{key}-{edit:?}"),
                    kind: Kind::Wheel,
                    title: c.name(),
                    subtitle: match edit {
                        Some(_) => t!("wheel page").to_string(),
                        None => shared,
                    },
                    name,
                    color: w.color,
                    page_color: false,
                    icon: w.icon.clone(),
                    tint: w.icon_tint,
                    style: KeyStyle::Dark,
                    accent: Default::default(),
                    plugin: false,
                    cover: false,
                    block: (1, 1, 1, 1, false),
                    // (not shown: `act` above says what the wheel does)
                    action: String::new(),
                    preview: Some(preview),
                    styles: Vec::new(),
                    hint: None,
                    letters: None,
                    two_states: None,
                })
            }
            _ => None,
        }
    }

    /// What the Action tab needs: the menu (groups, the installed plug-ins), the names of
    /// pages and profiles, the apps, the page's plug-in settings, the lists' state.
    fn action_info(&self, actions: Vec<(usize, String, Action)>) -> ActionInfo {
        use super::editors::{KIND_GROUPS, PLUGIN_KIND, kind_symbol};
        let plugins: Vec<(String, String)> =
            crate::plugins::list().into_iter().map(|i| (i.manifest.id.clone(), i.manifest.tr(&i.manifest.name).to_string())).collect();
        let mut menu = Vec::new();
        for (group, kinds) in KIND_GROUPS {
            menu.push((Pick::Header, crate::i18n::tr(group).to_string()));
            for &k in *kinds {
                if k == PLUGIN_KIND && !plugins.is_empty() {
                    for (id, name) in &plugins {
                        menu.push((Pick::Plugin(id.clone()), format!("{}  {name}", kind_symbol(PLUGIN_KIND))));
                    }
                } else {
                    menu.push((Pick::Kind(k), format!("{}  {}", kind_symbol(k), crate::i18n::tr(Action::KINDS[k]))));
                }
            }
        }
        let p = self.prof();
        let mut info = ActionInfo {
            actions,
            menu,
            pages: p.pages.iter().map(|x| x.name.clone()).collect(),
            knob_pages: p.knob_pages().iter().map(|x| x.name.clone()).collect(),
            wheel_pages: p.wheel_pages.iter().map(|x| x.name.clone()).collect(),
            profiles: self.cfg.profiles.iter().map(|x| x.name.clone()).collect(),
            apps: self.catalog.apps.iter().map(|x| (x.name.clone(), x.path.clone())).collect(),
            page_plugins: p.pages.get(self.page).map(|x| x.plugins.clone()).unwrap_or_default(),
            lists: String::new(),
            elsewhere: false,
            running: [crate::actions::FINAL_CUT_APP, crate::actions::RESOLVE_APP].into_iter().filter(|a| crate::actions::app_running(a)).collect(),
            rc_commands: self
                .catalog
                .rc_cmds
                .iter()
                .map(|c| {
                    let shown =
                        if c.silent { t!("{p0} · silent", p0 = format!("{} · {}", c.title, c.extension)) } else { format!("{} · {}", c.title, c.extension) };
                    (c.link.clone(), c.title.clone(), shown, c.args.clone())
                })
                .collect(),
            names: Default::default(),
            item_tools: Default::default(),
            add_item: None,
            lightroom: Vec::new(),
            rc_scripts: self.catalog.rc_scripts.iter().map(|c| (c.path.clone(), c.title.clone(), format!("{} · {}", c.title, c.package))).collect(),
            quick: super::editors::QUICK_KEYS.iter().map(|(l, k)| (crate::i18n::tr(l).to_string(), k.to_string())).collect(),
            not_a_key: !matches!(self.selected, Some(Control::Key(_))),
            knob: matches!(self.selected, Some(Control::Knob(_))),
        };
        info.lists = crate::inspector_mac::lists_state(&info);
        info
    }

    /// A key's or button's one action.
    fn press_info(&self, a: &Action) -> ActionInfo {
        self.action_info(vec![(0, t!("When I press:").to_string(), a.clone())])
    }

    /// A wheel page's actions: turning (clock, or no area picked); per area its name, tap
    /// and turns; per slider its name and turns (which: 1/2 the page's turn, 10 + 3·item +
    /// 0 tap, 1 left, 2 right).
    fn wheel_page_info(&self, wp: &crate::config::WheelPage) -> ActionInfo {
        use crate::config::WheelLayout;
        let mut actions = Vec::new();
        let mut names = std::collections::BTreeMap::new();
        let mut tools = std::collections::BTreeMap::new();
        let mut add_item = None;
        let item = |j: usize, k: usize| 10 + 3 * j + k;
        match wp.layout {
            WheelLayout::Clock | WheelLayout::Info | WheelLayout::Colour => {}
            WheelLayout::List => {
                for (j, it) in wp.items.iter().enumerate() {
                    names.insert(item(j, 1), (j, t!("Slider {p0}:", p0 = j + 1), it.label.clone()));
                    tools.insert(item(j, 1), (j, wp.items.len()));
                    actions.push((item(j, 1), t!("Turn left:").to_string(), it.left.clone()));
                    actions.push((item(j, 2), t!("Turn right:").to_string(), it.right.clone()));
                }
                add_item = Some(t!("+ Add slider").to_string());
            }
            layout => {
                let zones = super::editors::zone_names(layout);
                for (j, zone) in zones.iter().enumerate() {
                    let it = wp.items.get(j).cloned().unwrap_or_default();
                    names.insert(item(j, 0), (j, format!("{}:", crate::i18n::tr(zone)), it.label.clone()));
                    actions.push((item(j, 0), t!("When tapped:").to_string(), it.press.clone()));
                    actions.push((item(j, 1), t!("Picked, turn left:").to_string(), it.left.clone()));
                    actions.push((item(j, 2), t!("Picked, turn right:").to_string(), it.right.clone()));
                }
            }
        }
        // turning: the clock's, or with no area picked
        let turning = !matches!(wp.layout, WheelLayout::List);
        if turning {
            let (l, r) = if matches!(wp.layout, WheelLayout::Clock | WheelLayout::Info | WheelLayout::Colour) {
                (t!("Turn left:").to_string(), t!("Turn right:").to_string())
            } else {
                (t!("No area picked, turn left:").to_string(), t!("No area picked, turn right:").to_string())
            };
            actions.push((1, l, wp.turn.left.clone()));
            actions.push((2, r, wp.turn.right.clone()));
        }
        let mut info = self.action_info(actions);
        // in a profile for Lightroom: fill in a slider in one go
        if crate::lightroom::is_classic(&self.prof().app) && !matches!(wp.layout, WheelLayout::Clock | WheelLayout::Info) {
            info.lightroom = crate::lightroom::PARAMETERS.iter().map(|(p, l)| (p.to_string(), crate::i18n::tr(l).to_string())).collect();
        }
        info.names = names;
        info.item_tools = tools;
        info.add_item = add_item;
        info
    }

    /// A round or square button: its action, and what it does while Fn is held (the
    /// button that is Fn itself: none).
    fn button_info(&self, b: &KeyBinding) -> ActionInfo {
        let mut actions = vec![(0, t!("When I press:").to_string(), b.action.clone())];
        if b.action != Action::MacFn {
            actions.push((3, t!("With Fn held:").to_string(), b.fn_action.clone()));
        }
        self.action_info(actions)
    }

    /// A knob's three actions, or the wheel's two (it can't be pressed).
    fn knob_info(&self, k: &KnobBinding, pressable: bool) -> ActionInfo {
        let mut actions = vec![(1, t!("Turn left:").to_string(), k.left.clone()), (2, t!("Turn right:").to_string(), k.right.clone())];
        if pressable {
            actions.push((0, t!("Press:").to_string(), k.press.clone()));
        }
        self.action_info(actions)
    }

    /// The control chosen, to change.
    fn inspector_part(&mut self) -> Option<Part<'_>> {
        let c = self.selected?;
        let (pi, pg, bank) = (self.profile, self.page, self.knob_bank());
        let p = self.cfg.profiles.get_mut(pi)?;
        Some(match c {
            Control::Key(i) => Part::Key(p.pages.get_mut(pg)?.keys.get_mut(i as usize)?),
            Control::Round(i) => Part::Key(p.round.get_mut(i as usize)?),
            Control::Square(i) => Part::Key(p.square.get_mut(i as usize)?),
            Control::Knob(i) => Part::Knob(p.knob_pages_mut().get_mut(bank)?.knobs.get_mut(i as usize)?),
            Control::Wheel => Part::Knob(&mut p.wheel),
            _ => return None,
        })
    }

    /// Changes to the wheel's pages (true: done here). The plain wheel's own name, colour,
    /// icon and turns go the usual way.
    fn inspector_wheel_edit(&mut self, e: &Edit, now: f64) -> bool {
        use crate::config::WheelPage;
        if self.selected != Some(Control::Wheel) {
            return false;
        }
        let (pi, pg) = (self.profile, self.page);
        let edit = self.wheel_edit.filter(|i| *i < self.cfg.profiles[pi].wheel_pages.len());
        let mut show: Option<Option<usize>> = None;
        let mut changed = true;
        match e {
            Edit::WheelPick(w) => {
                self.wheel_edit = *w;
                show = Some(*w);
                changed = false;
            }
            Edit::WheelNew if self.cfg.profiles[pi].wheel_pages.len() >= crate::config::MAX_PAGES => {
                // (the menu item is grey then; this is for a click that was on its way)
                changed = false;
            }
            Edit::WheelNew => {
                let p = &mut self.cfg.profiles[pi];
                p.wheel_pages.push(WheelPage { name: t!("Wheel page {p0}", p0 = p.wheel_pages.len() + 1), ..Default::default() });
                self.wheel_edit = Some(p.wheel_pages.len() - 1);
                show = Some(self.wheel_edit);
            }
            Edit::WheelPlainDefault => {
                let p = &mut self.cfg.profiles[pi];
                p.wheel_default = None;
                show = Some(p.default_wheel(pg));
            }
            _ => {
                let Some(i) = edit else { return false };
                if let Edit::WheelDeleteAsk = e {
                    let name = self.cfg.profiles[pi].wheel_pages[i].name.clone();
                    if let Some(n) = &self.inspector.native {
                        n.ask_delete_wheel(&name);
                    }
                    return true;
                }
                if let Edit::Test(w) = e {
                    let wp = &self.cfg.profiles[pi].wheel_pages[i];
                    let a = match w {
                        1 => wp.turn.left.clone(),
                        2 => wp.turn.right.clone(),
                        w => wp
                            .items
                            // (3 to 9 is no part: nothing, not a number below 0)
                            .get(w.checked_sub(10).map_or(usize::MAX, |n| n / 3))
                            .map(|it| match (w - 10) % 3 {
                                0 => it.press.clone(),
                                1 => it.left.clone(),
                                _ => it.right.clone(),
                            })
                            .unwrap_or_default(),
                    };
                    self.try_action(a, now);
                    return true;
                }
                let p = &mut self.cfg.profiles[pi];
                match e {
                    Edit::Name(n) => p.wheel_pages[i].name = n.clone(),
                    Edit::WheelLayout(l) => {
                        if let Some((layout, _)) = super::editors::LAYOUTS.get(*l) {
                            let wp = &mut p.wheel_pages[i];
                            wp.layout = *layout;
                            if wp.items.len() < layout.zones() {
                                wp.items.resize_with(layout.zones(), KnobBinding::default);
                            }
                        }
                    }
                    Edit::WheelColour(which) => p.wheel_pages[i].colour_wheel = (*which).min(3) as u8,
                    Edit::WheelRing(c) => p.wheel_pages[i].ring = c.unwrap_or_default(),
                    Edit::WheelTapNext(on) => p.wheel_pages[i].tap_next = *on,
                    Edit::WheelPlace(n) => {
                        match n {
                            0 => p.wheel_default = Some(i),
                            1 => {
                                p.wheel_defaults.insert(pg, i);
                                if p.wheel_default == Some(i) {
                                    p.wheel_default = None;
                                }
                            }
                            _ => {
                                if p.wheel_defaults.get(&pg) == Some(&i) {
                                    p.wheel_defaults.remove(&pg);
                                }
                                if p.wheel_default == Some(i) {
                                    p.wheel_default = None;
                                }
                            }
                        }
                        show = Some(p.default_wheel(pg).or(Some(i)));
                    }
                    Edit::WheelCopy if p.wheel_pages.len() >= crate::config::MAX_PAGES => {}
                    Edit::WheelCopy => {
                        let mut copy = p.wheel_pages[i].clone();
                        copy.name = t!("{p0} (copy)", p0 = copy.name);
                        p.wheel_pages.push(copy);
                        self.wheel_edit = Some(p.wheel_pages.len() - 1);
                    }
                    Edit::WheelDelete => {
                        p.remove_wheel_page(i);
                        self.wheel_edit = None;
                        show = Some(p.default_wheel(pg));
                    }
                    Edit::ItemLightroom(j, param, name) => {
                        let wp = &mut p.wheel_pages[i];
                        let list = wp.layout == crate::config::WheelLayout::List;
                        if wp.items.len() <= *j {
                            wp.items.resize_with(j + 1, KnobBinding::default);
                        }
                        let lr = |d| Action::Lightroom { parameter: param.clone(), direction: d };
                        let it = &mut wp.items[*j];
                        it.left = lr(-1);
                        it.right = lr(1);
                        // a slider: pressing resets it (an area keeps what tapping does)
                        if list {
                            it.press = lr(0);
                        }
                        it.label = name.clone();
                    }
                    Edit::ItemName(j, n) => {
                        let wp = &mut p.wheel_pages[i];
                        if wp.items.len() <= *j {
                            wp.items.resize_with(j + 1, KnobBinding::default);
                        }
                        wp.items[*j].label = n.clone();
                    }
                    Edit::ItemOp(op) => {
                        let items = &mut p.wheel_pages[i].items;
                        match *op {
                            ItemOp::Up(j) if j > 0 && j < items.len() => items.swap(j - 1, j),
                            ItemOp::Down(j) if j + 1 < items.len() => items.swap(j, j + 1),
                            ItemOp::Remove(j) if j < items.len() => {
                                items.remove(j);
                            }
                            ItemOp::Add => {
                                let lr = |d| Action::Lightroom { parameter: "Exposure2012".into(), direction: d };
                                items.push(KnobBinding { label: t!("Exposure").into(), left: lr(-1), right: lr(1), press: lr(0), ..Default::default() });
                            }
                            _ => changed = false,
                        }
                    }
                    Edit::Action(w, a) => {
                        let wp = &mut p.wheel_pages[i];
                        match *w {
                            1 => wp.turn.left = a.clone(),
                            2 => wp.turn.right = a.clone(),
                            w if w >= 10 => {
                                let j = (w - 10) / 3;
                                if wp.items.len() <= j {
                                    wp.items.resize_with(j + 1, KnobBinding::default);
                                }
                                let it = &mut wp.items[j];
                                match (w - 10) % 3 {
                                    0 => it.press = a.clone(),
                                    1 => it.left = a.clone(),
                                    _ => it.right = a.clone(),
                                }
                            }
                            _ => changed = false,
                        }
                    }
                    _ => return false,
                }
            }
        }
        if changed {
            self.changed(now);
        }
        if let Some(sh) = show {
            // shown on the console right away
            self.push_settings();
            self.engine.live.lk().show_wheel_page(sh);
            self.engine.send(EngineIn::Redraw);
            self.preview_dirty = true;
        }
        true
    }

    fn inspector_edit(&mut self, e: Edit, now: f64) {
        if self.inspector_wheel_edit(&e, now) {
            return;
        }
        // a key with two states: which one is edited, and getting or losing the second
        match (&e, self.selected) {
            (Edit::ShowState(second), Some(c @ Control::Key(_))) => {
                self.inspector.second = second.then_some((self.profile, self.page, c));
                return;
            }
            (Edit::TwoStates(on), Some(c @ Control::Key(i))) => {
                let (pg, on) = (self.page, *on);
                let Some(k) = self.prof_mut().pages.get_mut(pg).and_then(|p| p.keys.get_mut(i as usize)) else { return };
                if on == k.second.is_some() {
                    return;
                }
                // the second starts as the first looks, doing nothing yet: shown to fill in
                k.second = on.then(|| crate::config::KeyState {
                    label: k.label.clone(),
                    icon: k.icon.clone(),
                    icon_tint: k.icon_tint,
                    action: Action::None,
                    look: None,
                });
                self.inspector.second = on.then_some((self.profile, pg, c));
                self.changed(now);
                return;
            }
            _ => {}
        }
        let second = self.editing_second();
        // a new icon: picked first (a sheet or a file dialog)
        let icon: Option<Result<(String, bool), String>> = match &e {
            Edit::Symbol(name) if name.is_empty() => {
                self.inspector.sheet_for = self.inspector_target();
                if let Some(n) = &self.inspector.native {
                    n.pick_symbol();
                }
                return;
            }
            Edit::Symbol(name) => Some(Ok((format!("tabler:{name}"), true))),
            Edit::AppIcon => {
                match rfd::FileDialog::new().set_title(t!("Choose an app")).set_directory("/Applications").add_filter(t!("App"), &["app"]).pick_file() {
                    Some(p) => Some(crate::icons::app_icon(&p.to_string_lossy()).map(|i| (i, false))),
                    None => return,
                }
            }
            Edit::Picture => match rfd::FileDialog::new()
                .set_title(t!("Choose a picture"))
                .add_filter(t!("Picture"), &["png", "jpg", "jpeg", "heic", "gif", "tiff", "bmp", "icns", "svg", "pdf"])
                .pick_file()
            {
                Some(p) => Some(crate::icons::image_file(&p.to_string_lossy()).map(|i| (i, false))),
                None => return,
            },
            Edit::NoIcon => Some(Ok((String::new(), false))),
            _ => None,
        };
        let icon = match icon {
            Some(Err(err)) => {
                self.log(err);
                return;
            }
            Some(Ok(i)) => Some(i),
            None => None,
        };
        if let Edit::Test(which) = e {
            let a = match self.inspector_part() {
                Some(Part::Key(k)) => {
                    if which == 3 {
                        k.fn_action.clone()
                    } else if second {
                        k.second.as_ref().map(|s| s.action.clone()).unwrap_or_default()
                    } else {
                        k.action.clone()
                    }
                }
                Some(Part::Knob(k)) => match which {
                    1 => k.left.clone(),
                    2 => k.right.clone(),
                    _ => k.press.clone(),
                },
                None => return,
            };
            self.try_action(a, now);
            return;
        }
        if let Edit::BlockKeep = e {
            if let Some(n) = &mut self.inspector.native {
                n.rebuild();
            }
            return;
        }
        // a bigger block that would hide keys in use: asked first
        if let (Edit::BlockW(_) | Edit::BlockH(_), Some(Control::Key(i))) = (&e, self.selected)
            && let Some(page) = self.prof().pages.get(self.page)
            && let Some(k) = page.keys.get(i as usize)
        {
            let (w, h) = match e {
                Edit::BlockW(w) => (w, k.block.h),
                Edit::BlockH(h) => (k.block.w, h),
                _ => (k.block.w, k.block.h),
            };
            let hidden = page.hidden_by_block(i as usize, w, h);
            if !hidden.is_empty() {
                let names: Vec<String> = hidden
                    .iter()
                    .map(|&j| {
                        let label = page.keys[j].label.replace('\n', " ");
                        if label.trim().is_empty() { t!("key {p0}", p0 = j + 1).to_string() } else { format!("\"{}\"", label.trim()) }
                    })
                    .collect();
                if let Some(n) = &self.inspector.native {
                    n.ask_cover(&names, w, h);
                }
                return;
            }
        }
        // a plug-in's choice names the key (a name that came from it follows along)
        let names = match &e {
            Edit::Action(0, new) => {
                let page_plugins = self.prof().pages.get(self.page).map(|x| x.plugins.clone()).unwrap_or_default();
                let ed = super::editors::Ed { page_plugins: &page_plugins };
                let old = match self.selected {
                    Some(Control::Key(i)) => self.prof().pages.get(self.page).and_then(|p| p.keys.get(i as usize)).map(|k| k.action.clone()),
                    Some(Control::Round(i)) => self.prof().round.get(i as usize).map(|k| k.action.clone()),
                    Some(Control::Square(i)) => self.prof().square.get(i as usize).map(|k| k.action.clone()),
                    _ => None,
                };
                (old.as_ref().and_then(|o| super::editors::plugin_key_name(o, &ed)), super::editors::plugin_key_name(new, &ed).unwrap_or_default())
            }
            _ => (None, String::new()),
        };
        // a round or square button: what it did originally
        let standard = match (&e, self.selected) {
            (Edit::RestoreStandard, Some(Control::Round(i))) => self.prof().standard_fixed(false, i as usize),
            (Edit::RestoreStandard, Some(Control::Square(i))) => self.prof().standard_fixed(true, i as usize),
            _ => None,
        };
        let Some(part) = self.inspector_part() else { return };
        let changed = match part {
            Part::Key(k) => {
                // the second state edited: it takes the first's place while the edit is made
                if second {
                    k.swap_state();
                }
                let tint_edit = matches!(e, Edit::Tint(_));
                let action_edit = matches!(e, Edit::Action(..) | Edit::RestoreStandard | Edit::Clear);
                let before = format!("{:?}{:?}{:?}{:?}{}{}{}", k.style, k.accent, k.block, k.color, k.label, k.icon, k.page_color);
                if let Some((i, tint)) = icon {
                    k.icon = i;
                    k.icon_tint = tint;
                }
                match e {
                    Edit::Name(n) => k.label = n,
                    Edit::Letters(l) => k.letters = l,
                    Edit::Style(s) => k.style = s,
                    Edit::Accent(a) => k.accent = a,
                    Edit::Color(c) => {
                        k.color = c;
                        k.page_color = false;
                    }
                    Edit::PageColor(on) => k.page_color = on,
                    Edit::Tint(on) => k.icon_tint = on,
                    Edit::BlockW(w) => k.block.w = w,
                    Edit::BlockH(h) => k.block.h = h,
                    Edit::BlockSure(w, h) => {
                        k.block.w = w;
                        k.block.h = h;
                    }
                    Edit::Fit(f) => k.block.fit = f,
                    Edit::Action(3, a) => k.fn_action = a,
                    Edit::RestoreStandard => {
                        if let Some(a) = standard.clone() {
                            k.action = a;
                        }
                    }
                    // (the second state edited: only it is emptied, the first stays)
                    Edit::Clear if second => {
                        k.label.clear();
                        k.icon.clear();
                        k.icon_tint = false;
                        k.action = Action::None;
                    }
                    Edit::Clear => *k = KeyBinding::default(),
                    Edit::Action(_, a) => {
                        let (before, after) = names;
                        let automatic = before.is_some_and(|b| !b.is_empty() && k.label == b);
                        let nameless = k.label.is_empty() && k.icon.is_empty();
                        if k.label != after && (automatic || (nameless && !after.is_empty())) {
                            k.label = after;
                        }
                        k.action = a;
                    }
                    _ => {}
                }
                let changed =
                    before != format!("{:?}{:?}{:?}{:?}{}{}{}", k.style, k.accent, k.block, k.color, k.label, k.icon, k.page_color) || tint_edit || action_edit;
                if second {
                    k.swap_state();
                }
                changed
            }
            Part::Knob(k) => {
                if let Some((i, tint)) = icon {
                    k.icon = i;
                    k.icon_tint = tint;
                }
                match e {
                    Edit::Name(n) => k.label = n,
                    Edit::Hint(h) => k.hint = h,
                    Edit::Color(c) => k.color = c,
                    Edit::Tint(on) => k.icon_tint = on,
                    Edit::Clear => *k = KnobBinding::default(),
                    Edit::Action(1, a) => k.left = a,
                    Edit::Action(2, a) => k.right = a,
                    Edit::Action(_, a) => k.press = a,
                    _ => {}
                }
                true
            }
        };
        if changed {
            self.changed(now);
        }
    }
}
