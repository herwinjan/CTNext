//! The parts around the drawing: top bar, profile and page list, editor panel and log.

use super::*;

// the rename field: Enter or clicking elsewhere keeps the name, Esc keeps the old one
fn rename_field(ui: &mut egui::Ui, text: &mut String, focus: &mut bool) -> Option<bool> {
    // (read before the field: it would take Esc as "done")
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let r = ui.add_sized([ui.available_width(), 28.0], egui::TextEdit::singleline(text));
    // focus once, when renaming starts (asking every frame never let go of it)
    if std::mem::take(focus) {
        r.request_focus();
        return None;
    }
    if escape {
        return Some(false);
    }
    (r.lost_focus() || !r.has_focus()).then_some(true)
}

/// How renaming ended in this frame: the new name (of a profile or a page, its number,
/// the text, the name it had), and whether it was cancelled.
type RenameEnd = (Option<(bool, usize, String, String)>, bool);

/// Gives profile `i` (or page `i` of profile `shown`) the new name, but only while it
/// still has the name it had when renaming began: removing, moving, pasting or undoing
/// in the same moment, or choosing another profile, shifts the numbers. True: renamed.
pub(super) fn apply_rename(profiles: &mut [Profile], shown: usize, profile: bool, i: usize, text: &str, was: &str) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    if profile {
        if !profiles.get(i).is_some_and(|p| p.name == was) {
            return false;
        }
        crate::config::rename_profile(profiles, i, text);
        return true;
    }
    match profiles.get_mut(shown).and_then(|p| p.pages.get_mut(i)) {
        Some(page) if page.name == was => {
            page.name = text.to_string();
            true
        }
        _ => false,
    }
}

/// The name of the profile just made (see `back_to_fresh`) after profile `was` got the
/// name `now`.
pub(super) fn fresh_after_rename(fresh: Option<String>, was: &str, now: &str) -> Option<String> {
    match fresh {
        Some(f) if f == was => Some(now.to_string()),
        other => other,
    }
}

/// A plug-in as `needs_attention` looks at it.
pub(super) struct PluginState {
    pub id: String,
    pub name: String,
    pub allowed: bool,
    pub changed: bool,
    pub problem: Option<String>,
}

/// The plug-ins the profiles use (`used`) that cannot do their work now, with why: one
/// that stopped with a problem, one whose files changed (to be allowed again), one that
/// is switched off. A plug-in no profile uses never asks for attention.
pub(super) fn needs_attention(plugins: &[PluginState], used: &std::collections::BTreeSet<String>) -> Vec<(String, String)> {
    plugins
        .iter()
        .filter(|p| used.contains(&p.id))
        .filter_map(|p| {
            let why = if p.changed {
                t!("its files changed: allow it again").to_string()
            } else if !p.allowed {
                t!("it is switched off").to_string()
            } else {
                p.problem.clone()?
            };
            Some((p.name.clone(), why))
        })
        .collect()
}

/// What the wheel list's buttons and menu do to a wheel page.
#[derive(Clone, Copy, PartialEq)]
enum WheelDo {
    New,
    Duplicate,
    Rename,
    Up,
    Down,
    Delete,
}

/// What a knob page's buttons and menu can ask for.
#[derive(Clone, Copy, PartialEq)]
enum KnobDo {
    New,
    Duplicate,
    Rename,
    Delete,
}

/// The profile shown after profile `removed` is deleted: the same one (a place up when
/// it was below it), or None when it was the one deleted.
pub(super) fn shown_after_removal(shown: usize, removed: usize) -> Option<usize> {
    match shown.cmp(&removed) {
        std::cmp::Ordering::Less => Some(shown),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(shown - 1),
    }
}

impl CtnextApp {
    /// The window's title strip (the title bar and the toolbar are one, as in Finder):
    /// room for the window buttons, the name, the status; drag it to move the window.
    pub(super) fn top_bar(&mut self, ui: &mut egui::Ui, now: f64) {
        let strip = ui.max_rect();
        let drag = ui.interact(strip, ui.scope_id().with("title-drag"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
        ui.horizontal_centered(|ui| {
            // the red, yellow and green window buttons sit here
            ui.add_space(72.0);
            ui.label(egui::RichText::new("CTnext").size(13.5).strong().color(Color32::from_gray(200)));
            // which profile the console shows, and why (quietly, beside the name)
            if let Some(p) = self.cfg.profiles.get(self.profile) {
                ui.add_space(14.0);
                ui.label(egui::RichText::new(&p.name).size(12.5).color(Color32::from_gray(175)));
                if !self.profile_why.is_empty() {
                    ui.label(egui::RichText::new(format!("·  {}", self.profile_why)).size(12.0).color(Color32::from_gray(120)));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                let (dot, text) = self.status_short();
                ui.label(egui::RichText::new(text).color(Color32::from_gray(200)));
                let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.5, dot);
                // a plug-in the profiles use that can't do its work now: said here, with the way to it
                if now - self.plugin_attention.0 >= 1.0 {
                    let used: std::collections::BTreeSet<String> = self.cfg.profiles.iter().flat_map(|p| p.plugins_used()).collect();
                    let infos: Vec<PluginState> = crate::plugins::list()
                        .iter()
                        .map(|i| PluginState {
                            id: i.manifest.id.clone(),
                            name: i.manifest.tr(&i.manifest.name).to_string(),
                            allowed: i.allowed,
                            changed: i.changed,
                            problem: i.problem.clone(),
                        })
                        .collect();
                    self.plugin_attention = (now, needs_attention(&infos, &used));
                }
                if let Some((name, _)) = self.plugin_attention.1.first() {
                    ui.add_space(12.0);
                    let n = self.plugin_attention.1.len();
                    let text =
                        if n == 1 { t!("⚠ {p0} needs attention…", p0 = name) } else { t!("⚠ {p0} plug-ins need attention…", p0 = n.to_string()) };
                    let tip = self.plugin_attention.1.iter().map(|(n, w)| format!("{n}: {w}")).collect::<Vec<_>>().join("\n");
                    if ui.small_button(egui::RichText::new(text).color(Color32::from_rgb(240, 170, 60))).on_hover_text(tip).clicked() {
                        self.plugins.open = true;
                    }
                }
                // a newer CTnext is out: said here, with the way to it
                if let Some(v) = self.newer_version() {
                    ui.add_space(12.0);
                    if ui.small_button(t!("Version {p0} is available…", p0 = v)).on_hover_text(t!("Opens the page to download it from")).clicked() {
                        crate::update::open_page();
                    }
                }
                if self.cfg.advanced {
                    ui.add_space(12.0);
                    if self.device.is_some() {
                        if ui.small_button(t!("Disconnect")).clicked() {
                            self.disconnect();
                        }
                    } else if ui.add_enabled(self.port_sel.is_some(), egui::Button::new(t!("Connect")).small()).clicked()
                        && let Some(p) = self.port_sel.clone()
                    {
                        self.connect(p, now);
                    }
                }
            });
        });
    }

    /// Something needs you: shown under the title strip only while it lasts.
    pub(super) fn has_warning(&self) -> bool {
        self.port_busy || !self.perm_ok || self.save_failed.is_some() || self.cfg.load_problem.is_some() || self.no_profile_for_all_apps()
    }

    /// Switching along with the app in front, but no profile is for "all apps": in an app
    /// without a profile of its own the console keeps the last one (GitHub #3).
    fn no_profile_for_all_apps(&self) -> bool {
        self.cfg.follow_front_app && !self.cfg.profiles.iter().any(|p| p.app.trim().is_empty())
    }

    pub(super) fn warning_bar(&mut self, ui: &mut egui::Ui, now: f64) {
        let text = Color32::from_rgb(40, 28, 8);
        if self.port_busy {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t!("⚠  The console is still held by the Logi service.")).color(text).strong());
                if ui.button(t!("Take over the console")).clicked() {
                    self.take_over(now);
                }
            });
        }
        if !self.perm_ok {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("⚠  {}", crate::i18n::tr(actions::PERMISSION_HELP))).color(text).strong());
                if ui.button(t!("Open Settings")).clicked() {
                    actions::open_permission_settings();
                }
            });
        }
        if let Some(e) = &self.save_failed {
            ui.label(egui::RichText::new(t!("⚠  Changes not saved yet ({e}). CTnext tries again every 10 seconds.", e = e)).color(text).strong());
        }
        if self.no_profile_for_all_apps() {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(t!("⚠  No profile is for all apps: in an app without its own profile the console keeps the last profile."))
                        .color(text)
                        .strong(),
                );
                let main = self.cfg.profiles.first().map(|p| p.name.clone()).unwrap_or_default();
                if ui.button(t!("Make \"{p0}\" the profile for all apps", p0 = main)).clicked()
                    && let Some(p) = self.cfg.profiles.first_mut()
                {
                    p.app = String::new();
                    self.changed(now);
                }
            });
        }
        if let Some(problem) = self.cfg.load_problem.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(format!("⚠  {problem}")).color(text).strong());
                if ui.button(t!("Understood")).clicked() {
                    self.cfg.load_problem = None;
                }
            });
        }
    }

    pub(super) fn left_panel(&mut self, ui: &mut egui::Ui, now: f64) {
        let rename = self.profile_list(ui, now);
        self.profile_settings(ui, now);
        self.page_list(ui, now, rename);
        self.page_plugin_settings(ui, now);
        self.knob_page_choice(ui, now);
        self.wheel_list(ui, now);
    }

    /// The screens of the big wheel in their order (the order a swipe goes through
    /// them): the plain wheel first, then the wheel pages. Click one to see and edit
    /// it, drag it or use the arrows to move it; new, duplicate and delete below.
    fn wheel_list(&mut self, ui: &mut egui::Ui, now: f64) {
        ui.add_space(10.0);
        section(ui, t!("WHEEL"));
        let n = self.prof().wheel_pages.len();
        let shown = self.engine.live.lk().wheel_page.filter(|i| *i < n);
        let groups = self.prof().wheel_pages.iter().any(|w| !w.group.is_empty());
        let mut pick: Option<Option<usize>> = None;
        let mut asked: Option<(WheelDo, usize)> = None;
        let mut rows: Vec<(usize, Rect)> = Vec::new();
        let mut rename_end: Option<Option<(usize, String)>> = None;
        egui::ScrollArea::vertical().id_salt("wheel-pages").max_height(220.0).show(ui, |ui| {
            if sidebar_row(ui, shown.is_none(), None, None, t!("Plain wheel")).on_hover_text(t!("What the wheel does without a wheel page")).clicked() {
                pick = Some(None);
            }
            for i in 0..n {
                let w = &self.cfg.profiles[self.profile].wheel_pages[i];
                let (name, group, ring) = (w.name.clone(), w.group.clone(), w.ring);
                if groups && (i == 0 || self.cfg.profiles[self.profile].wheel_pages[i - 1].group != group) {
                    let title = if group.is_empty() { t!("No workspace").to_string() } else { group };
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(title).small().strong().color(Color32::from_gray(140)));
                }
                if let Some((j, text)) = &mut self.wheel_renaming
                    && *j == i
                {
                    match rename_field(ui, text, &mut self.rename_focus) {
                        Some(true) => rename_end = Some(Some((i, text.clone()))),
                        Some(false) => rename_end = Some(None),
                        None => {}
                    }
                    continue;
                }
                let dot = (ring != [0, 0, 0]).then(|| c32(ring));
                let r = sidebar_row(ui, shown == Some(i), None, dot, &name);
                rows.push((i, r.rect));
                if r.drag_started() {
                    self.wheel_dragging = Some(i);
                }
                if r.double_clicked() {
                    asked = Some((WheelDo::Rename, i));
                } else if r.clicked() {
                    pick = Some(Some(i));
                }
                r.context_menu(|ui| {
                    let room = n < crate::config::MAX_PAGES;
                    let full = t!("At most {p0} wheel pages", p0 = crate::config::MAX_PAGES);
                    for (what, label, on) in [
                        (WheelDo::Rename, t!("Rename"), true),
                        (WheelDo::Duplicate, t!("Duplicate"), room),
                        (WheelDo::New, t!("New wheel page after this one"), room),
                        (WheelDo::Up, t!("Move up"), i > 0),
                        (WheelDo::Down, t!("Move down"), i + 1 < n),
                        (WheelDo::Delete, t!("Delete"), true),
                    ] {
                        if what == WheelDo::Delete {
                            ui.separator();
                        }
                        let why = match what {
                            WheelDo::Up => t!("Already the first wheel page"),
                            WheelDo::Down => t!("Already the last wheel page"),
                            _ => full.as_str(),
                        };
                        if ui.add_enabled(on, egui::Button::new(label)).on_disabled_hover_text(why).clicked() {
                            asked = Some((what, i));
                            ui.close();
                        }
                    }
                });
            }
        });
        if let Some(from) = self.wheel_dragging
            && let Some((from, to)) = drag_rows(ui, from, &rows)
        {
            self.wheel_dragging = None;
            if self.prof_mut().move_wheel_page(from, to) {
                self.wheel_moved(shown.map(|s| crate::config::moved_index(s, from, to)), now);
            }
        }
        // let go somewhere else (outside the window, say): nothing moves
        if self.wheel_dragging.is_some() && ui.input(|i| !i.pointer.any_down() && !i.pointer.any_released()) {
            self.wheel_dragging = None;
        }
        // the buttons below act on the wheel page shown (not on the plain wheel)
        let room = n < crate::config::MAX_PAGES;
        let full = t!("At most {p0} wheel pages", p0 = crate::config::MAX_PAGES);
        let plain = t!("The plain wheel stays first; choose a wheel page");
        ui.horizontal(|ui| {
            let button = |ui: &mut egui::Ui, on: bool, text: &str, size: f32, tip: &str, why: &str| {
                ui.add_enabled(on, egui::Button::new(egui::RichText::new(text).size(size))).on_hover_text(tip).on_disabled_hover_text(why).clicked()
            };
            if button(ui, room, "+", 16.0, t!("New wheel page after the one shown"), &full) {
                asked = Some((WheelDo::New, shown.unwrap_or(n)));
            }
            let on = shown.is_some();
            if let Some(i) = shown.or(Some(0)) {
                if button(ui, on && room, "⧉", 15.0, t!("Duplicate this wheel page"), if on { &full } else { plain }) {
                    asked = Some((WheelDo::Duplicate, i));
                }
                if button(ui, on && i > 0, "↑", 15.0, t!("Move this wheel page up"), if on { t!("Already the first wheel page") } else { plain }) {
                    asked = Some((WheelDo::Up, i));
                }
                if button(ui, on && i + 1 < n, "↓", 15.0, t!("Move this wheel page down"), if on { t!("Already the last wheel page") } else { plain }) {
                    asked = Some((WheelDo::Down, i));
                }
                if button(ui, on, "−", 16.0, t!("Delete this wheel page (⌘Z undoes it)"), plain) {
                    asked = Some((WheelDo::Delete, i));
                }
            }
        });
        ui.label(egui::RichText::new(t!("Swipe over the wheel's screen to go from one to the next, in this order.")).small().color(Color32::from_gray(120)));
        match rename_end {
            Some(Some((i, text))) => {
                self.wheel_renaming = None;
                let text = text.trim().to_string();
                if !text.is_empty()
                    && let Some(w) = self.prof_mut().wheel_pages.get_mut(i)
                {
                    w.name = text;
                    self.changed(now);
                }
            }
            Some(None) => self.wheel_renaming = None,
            None => {}
        }
        if let Some(to) = pick {
            self.show_wheel_screen(to);
        }
        if let Some((what, i)) = asked {
            self.wheel_do(what, i, now);
        }
    }

    /// Shows wheel screen `to` (None: the plain wheel) on the console and in the
    /// Inspector.
    fn show_wheel_screen(&mut self, to: Option<usize>) {
        self.wheel_renaming = None;
        self.selected = Some(Control::Wheel);
        self.wheel_edit = to;
        self.push_settings();
        self.engine.live.lk().show_wheel_page(to);
        self.engine.send(EngineIn::Redraw);
        self.preview_dirty = true;
    }

    /// After wheel pages changed places: saved, and `shown` on the console.
    fn wheel_moved(&mut self, shown: Option<usize>, now: f64) {
        self.changed(now);
        self.show_wheel_screen(shown);
    }

    /// Does to wheel page `i` what the list's buttons or menu asked (`New` with `i` past
    /// the end: a new one at the end).
    fn wheel_do(&mut self, what: WheelDo, i: usize, now: f64) {
        let n = self.prof().wheel_pages.len();
        match what {
            WheelDo::New if n < crate::config::MAX_PAGES => {
                let at = (i + 1).min(n);
                let group = self.prof().wheel_pages.get(i).map(|w| w.group.clone()).unwrap_or_default();
                let page = crate::config::WheelPage { name: t!("Wheel page {p0}", p0 = n + 1), group, ..Default::default() };
                // (put in at the end, then moved: links follow the move)
                self.prof_mut().wheel_pages.push(page);
                self.prof_mut().move_wheel_page(n, at);
                self.wheel_moved(Some(at), now);
            }
            WheelDo::Duplicate => {
                if let Some(at) = self.prof_mut().duplicate_wheel_page(i) {
                    self.wheel_moved(Some(at), now);
                }
            }
            WheelDo::Up if i > 0 && i < n => {
                self.prof_mut().move_wheel_page(i, i - 1);
                self.wheel_moved(Some(i - 1), now);
            }
            WheelDo::Down if i + 1 < n => {
                self.prof_mut().move_wheel_page(i, i + 1);
                self.wheel_moved(Some(i + 1), now);
            }
            WheelDo::Delete if i < n => {
                self.prof_mut().remove_wheel_page(i);
                let home = self.prof().default_wheel(self.page);
                self.wheel_moved(home, now);
            }
            WheelDo::Rename if i < n => {
                self.wheel_renaming = Some((i, self.prof().wheel_pages[i].name.clone()));
                self.rename_focus = true;
            }
            _ => {}
        }
    }

    /// The profiles, with the buttons to add and remove one. Gives back a rename that
    /// ended in this frame; the page list carries it out, with its own.
    fn profile_list(&mut self, ui: &mut egui::Ui, now: f64) -> RenameEnd {
        // ---------- profiles ----------
        section(ui, t!("PROFILES"));
        let mut pick = None;
        let mut rename_done = None;
        let mut profile_rows: Vec<(usize, Rect)> = Vec::new();
        let mut rename_cancel = false;
        let mut new_profile = None;
        let mut remove_profile: Option<usize> = None;
        let mut export_profile = None;
        let several = self.cfg.profiles.len() > 1;
        for i in 0..self.cfg.profiles.len() {
            let (name, app) = (self.cfg.profiles[i].name.clone(), self.cfg.profiles[i].app.clone());
            if let Some((true, j, text, was)) = &mut self.renaming
                && *j == i
            {
                match rename_field(ui, text, &mut self.rename_focus) {
                    Some(true) => rename_done = Some((true, i, text.clone(), was.clone())),
                    Some(false) => rename_cancel = true,
                    None => {}
                }
                continue;
            }
            let icon = self.app_icon_texture(ui, &app);
            let r = sidebar_row(ui, i == self.profile, icon.as_ref(), None, &name).on_hover_text(if app.trim().is_empty() {
                t!("For all apps").to_string()
            } else {
                t!("For {p0}", p0 = catalog::app_display(&app))
            });
            profile_rows.push((i, r.rect));
            if r.drag_started() {
                self.dragging = Some((true, i));
            }
            if r.double_clicked() {
                self.renaming = Some((true, i, name.clone(), name.clone()));
                self.rename_focus = true;
            } else if r.clicked() {
                pick = Some(i);
            }
            // (a double-click is not something people find: the same as a menu item)
            // (and what the + and − buttons do, for this profile)
            r.context_menu(|ui| {
                if ui.button(t!("Rename")).clicked() {
                    self.renaming = Some((true, i, name.clone(), name.clone()));
                    self.rename_focus = true;
                    ui.close();
                }
                if ui.button(t!("Duplicate")).clicked() {
                    let mut p = self.cfg.profiles[i].clone();
                    p.name = t!("{p0} (copy)", p0 = p.name);
                    new_profile = Some(p);
                    ui.close();
                }
                if ui.button(t!("Export…")).clicked() {
                    export_profile = Some(i);
                    ui.close();
                }
                ui.separator();
                if ui.button(t!("New Empty Profile")).clicked() {
                    new_profile = Some(self.empty_profile());
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(several, egui::Button::new(t!("Delete")))
                    .on_disabled_hover_text(t!("The only profile cannot be deleted"))
                    .on_hover_text(t!("⌘Z undoes it"))
                    .clicked()
                {
                    remove_profile = Some(i);
                    ui.close();
                }
            });
        }
        if let Some((true, from)) = self.dragging
            && let Some((from, to)) = drag_rows(ui, from, &profile_rows)
        {
            self.dragging = None;
            self.move_profile(from, to, now);
        }
        if let Some(i) = pick {
            // (choosing a profile by hand: that is the one meant from now on)
            self.fresh = None;
            self.set_profile(i);
        }
        ui.horizontal(|ui| {
            ui.menu_button(egui::RichText::new("+").size(16.0), |ui| {
                if ui.button(t!("Empty profile")).clicked() {
                    new_profile = Some(self.empty_profile());
                    ui.close();
                }
                if ui.button(t!("Copy of this profile")).clicked() {
                    let mut p = self.prof().clone();
                    p.name = t!("{p0} (copy)", p0 = p.name);
                    new_profile = Some(p);
                    ui.close();
                }
                ui.separator();
                ui.label(egui::RichText::new(t!("Ready-made for")).small().color(Color32::GRAY));
                for t in crate::templates::all() {
                    if ui.button(&t.name).clicked() {
                        new_profile = Some(t);
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(t!("New profile"));
            if ui
                .add_enabled(self.cfg.profiles.len() > 1, egui::Button::new(egui::RichText::new("−").size(16.0)))
                .on_hover_text(t!("Delete this profile (⌘Z undoes it)"))
                .on_disabled_hover_text(t!("The only profile cannot be deleted"))
                .clicked()
            {
                remove_profile = Some(self.profile);
            }
        });
        if let Some(mut p) = new_profile {
            p.name = crate::config::unique_name(&self.cfg.profiles, &p.name, None);
            // a Lightroom profile needs its link in Lightroom now, not at the next start
            if crate::lightroom::is_classic(&p.app)
                && let Err(e) = crate::lightroom::install()
            {
                self.log(e);
            }
            self.fresh = Some(p.name.clone());
            self.cfg.profiles.push(p);
            let n = self.cfg.profiles.len().saturating_sub(1);
            self.set_profile(n);
            self.changed(now);
        }
        // (never the only one: the console always needs a profile)
        if let Some(i) = remove_profile.filter(|&i| i < self.cfg.profiles.len() && self.cfg.profiles.len() > 1) {
            self.cfg.profiles.remove(i);
            let shown = shown_after_removal(self.profile, i);
            if shown != Some(self.profile) {
                self.page = if shown.is_none() { 0 } else { self.page };
                self.profile = shown.unwrap_or(0);
            }
            self.changed(now);
        }
        if let Some(i) = export_profile.filter(|&i| i < self.cfg.profiles.len()) {
            // (export works on the profile shown: show that one first)
            self.set_profile(i);
            self.export_profile();
        }
        (rename_done, rename_cancel)
    }

    /// A new profile with nothing on it, for all apps.
    fn empty_profile(&self) -> Profile {
        let mut p = Profile::empty();
        p.name = t!("Profile {p0}", p0 = self.cfg.profiles.len() + 1);
        p
    }

    /// What this profile is for (its app, its Lightroom link, its overview).
    fn profile_settings(&mut self, ui: &mut egui::Ui, now: f64) {
        // what this profile is for
        ui.add_space(4.0);
        let mut changed = false;
        let pi = self.profile;
        egui::CollapsingHeader::new(egui::RichText::new(t!("Profile settings")).color(Color32::from_gray(200)))
            .id_salt("profile-settings")
            .default_open(false)
            .show(ui, |ui| {
                ui.label(t!("For app"));
                let previous_app = self.cfg.profiles[pi].app.clone();
                changed |= app_picker(ui, "profile-app", &mut self.cfg.profiles[pi].app, &self.catalog, Some(t!("All apps")));
                // (not the app in front now: that is CTnext itself as soon as you click)
                let front = self.other_app.clone();
                match &front {
                    Some(f) => {
                        if ui.button(t!("Use the active app ({p0})", p0 = f.name)).clicked() {
                            self.cfg.profiles[pi].app = if f.path.is_empty() { f.name.clone() } else { f.path.clone() };
                            changed = true;
                        }
                    }
                    // (none seen yet: grey, and why)
                    None => {
                        ui.add_enabled(false, egui::Button::new(t!("Use the active app")))
                            .on_disabled_hover_text(t!("Click in another app first: CTnext then knows which one was active"));
                    }
                }
                // Another profile for the same app: only the higher one in the list is ever
                // chosen by itself, so say so (one click on "Use the active app" while
                // coming from another app gives a profile that app without it being seen).
                let mine = self.cfg.profiles[pi].app.clone();
                let bundle_at = |p: &str| actions::bundle_id_of(p);
                if let Some(other) =
                    self.cfg.profiles.iter().enumerate().find(|(j, p)| *j != pi && actions::same_app(&mine, &p.app, &bundle_at)).map(|(_, p)| p.name.clone())
                {
                    ui.label(
                        egui::RichText::new(t!(
                            "Profile “{p0}” is also for this app. With that app in front, CTnext picks the one higher in the list.",
                            p0 = other
                        ))
                        .small()
                        .color(Color32::from_rgb(230, 170, 60)),
                    );
                }
                // (its app is chosen: the profile just made needs no coming back to)
                if previous_app != self.cfg.profiles[pi].app {
                    self.fresh = None;
                }
                let linked = crate::lightroom::is_classic(&self.cfg.profiles[pi].app);
                if linked && previous_app != self.cfg.profiles[pi].app {
                    if let Some(page) = crate::lightroom::prepare(&mut self.cfg.profiles[pi]) {
                        self.page = page;
                    }
                    self.cfg.follow_front_app = true;
                    if let Err(e) = crate::lightroom::install() {
                        self.log(e);
                    }
                    changed = true;
                }
                changed |= ui.checkbox(&mut self.cfg.follow_front_app, t!("Switch along with the active app")).changed();
                // a call's profile first: only for a profile of an app, while switching
                // along, and with a macOS that says which apps use a microphone
                let for_app = !self.cfg.profiles[pi].app.trim().is_empty();
                let can = for_app && self.cfg.follow_front_app && actions::calls_known();
                let why_not = if !actions::calls_known() {
                    t!("Needs macOS 14 or later: before that macOS does not say which apps use a microphone")
                } else if !for_app {
                    t!("Choose the app of this profile first")
                } else {
                    t!("Switch along with the active app is off")
                };
                changed |= ui
                    .add_enabled(can, egui::Checkbox::new(&mut self.cfg.profiles[pi].in_call_first, t!("Stay on during a call")))
                    .on_hover_text(t!("While this app uses a microphone (a call or meeting), this profile stays on the console, whichever app is in front."))
                    .on_disabled_hover_text(why_not)
                    .changed();
                if ui.button(t!("Overview of all assignments")).clicked() {
                    self.profile_overview_open = true;
                }
                if linked {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(crate::lightroom::status()).small().color(Color32::GRAY));
                    if ui.button(t!("Your original Loupedeck profile")).clicked() {
                        self.profile_reader.open = true;
                    }
                    // (only needed while the link does not work: grey when it does)
                    let broken = !crate::lightroom::ready();
                    let works = t!("The link with Lightroom works");
                    if ui.add_enabled(broken, egui::Button::new(t!("Show plug-in in Lightroom"))).on_disabled_hover_text(works).clicked()
                        && let Err(e) = crate::lightroom::show_plugin()
                    {
                        self.log(e);
                    }
                    if ui.add_enabled(broken, egui::Button::new(t!("Prepare the link again"))).on_disabled_hover_text(works).clicked()
                        && let Err(e) = crate::lightroom::install()
                    {
                        self.log(e);
                    }
                }
            });
        if changed {
            self.changed(now);
        }
        let mut overview_open = self.profile_overview_open;
        egui::Window::new(t!("Profile assignments")).open(&mut overview_open).default_size([620.0, 540.0]).show(ui.ctx(), |ui| {
            let overview = self.prof().assignment_summary();
            if ui.button(t!("Copy overview")).clicked() {
                ui.ctx().copy_text(overview.clone());
            }
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.label(egui::RichText::new(overview).monospace());
            });
        });
        self.profile_overview_open = overview_open;
    }

    /// The pages of the profile: choose, drag to reorder, rename, add, duplicate, remove.
    fn page_list(&mut self, ui: &mut egui::Ui, now: f64, rename: RenameEnd) {
        let (mut rename_done, mut rename_cancel) = rename;
        // ---------- pages ----------
        ui.add_space(10.0);
        section(ui, t!("PAGES"));
        let mut goto = None;
        let mut page_clip: Option<(usize, bool)> = None;
        let mut duplicate: Option<usize> = None;
        let n_pages = self.prof().pages.len();
        let mut page_rows: Vec<(usize, Rect)> = Vec::new();
        // the workspaces: a heading where one starts (only when the profile has any)
        let workspaces = self.prof().workspaces();
        let mut set_group: Option<(usize, String)> = None;
        let mut group_done: Option<(String, String)> = None;
        // a new page after this one (in its workspace), or this one deleted
        let mut new_after: Option<usize> = None;
        let mut delete_page: Option<usize> = None;
        let mut new_in_group: Option<String> = None;
        let room = n_pages < crate::config::MAX_PAGES;
        egui::ScrollArea::vertical().id_salt("touch-pages").max_height(320.0).show(ui, |ui| {
            for i in 0..n_pages {
                let p = &self.cfg.profiles[self.profile].pages[i];
                let (name, color) = (p.name.clone(), p.keys.first().map(|k| k.color).unwrap_or(PALETTE[0]));
                let group = p.group.clone();
                let starts = i == 0 || self.cfg.profiles[self.profile].pages[i - 1].group != group;
                if !workspaces.is_empty() && starts {
                    group_done = group_done.take().or_else(|| self.workspace_heading(ui, &group, i, room, &mut new_in_group));
                }
                if let Some((false, j, text, was)) = &mut self.renaming
                    && *j == i
                {
                    match rename_field(ui, text, &mut self.rename_focus) {
                        Some(true) => rename_done = Some((false, i, text.clone(), was.clone())),
                        Some(false) => rename_cancel = true,
                        None => {}
                    }
                    continue;
                }
                let r = sidebar_row(ui, i == self.page, None, Some(c32(color)), &name);
                page_rows.push((i, r.rect));
                if r.drag_started() {
                    self.dragging = Some((false, i));
                }
                if r.double_clicked() {
                    self.renaming = Some((false, i, name.clone(), name.clone()));
                    self.rename_focus = true;
                } else if r.clicked() {
                    goto = Some(i);
                }
                r.context_menu(|ui| {
                    if ui.button(t!("Copy page")).clicked() {
                        page_clip = Some((i, true));
                        ui.close();
                    }
                    if ui.button(t!("Paste as a new page after this one")).clicked() {
                        page_clip = Some((i, false));
                        ui.close();
                    }
                    if ui.button(t!("Duplicate page")).clicked() {
                        duplicate = Some(i);
                        ui.close();
                    }
                    if ui.button(t!("Rename")).clicked() {
                        self.renaming = Some((false, i, name.clone(), name.clone()));
                        self.rename_focus = true;
                        ui.close();
                    }
                    ui.menu_button(t!("Workspace"), |ui| {
                        for w in &workspaces {
                            if ui.radio(group == *w, w).clicked() {
                                set_group = Some((i, w.clone()));
                                ui.close();
                            }
                        }
                        if ui.radio(group.is_empty(), t!("No workspace")).clicked() {
                            set_group = Some((i, String::new()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button(t!("New workspace")).clicked() {
                            let mut n = workspaces.len() + 1;
                            let mut name = t!("Workspace {p0}", p0 = n);
                            while workspaces.contains(&name) {
                                n += 1;
                                name = t!("Workspace {p0}", p0 = n);
                            }
                            set_group = Some((i, name));
                            ui.close();
                        }
                        ui.label(egui::RichText::new(t!("Swiping and next/previous page stay within a workspace.")).small().color(Color32::GRAY));
                    });
                    ui.separator();
                    if ui
                        .add_enabled(room, egui::Button::new(t!("New page after this one")))
                        .on_disabled_hover_text(t!("At most {p0} pages", p0 = crate::config::MAX_PAGES))
                        .clicked()
                    {
                        new_after = Some(i);
                        ui.close();
                    }
                    if ui
                        .add_enabled(n_pages > 1, egui::Button::new(t!("Delete")))
                        .on_hover_text(t!("⌘Z undoes it"))
                        .on_disabled_hover_text(t!("A profile keeps at least one page"))
                        .clicked()
                    {
                        delete_page = Some(i);
                        ui.close();
                    }
                });
            }
        });
        if let Some((false, from)) = self.dragging
            && let Some((from, to)) = drag_rows(ui, from, &page_rows)
        {
            self.dragging = None;
            self.move_page(from, to, now);
        }
        if let Some(i) = goto {
            self.set_page(i);
        }
        if let Some((i, g)) = set_group
            && let Some(page) = self.prof_mut().pages.get_mut(i)
        {
            page.group = g;
            self.changed(now);
        }
        if let Some((old, new)) = group_done
            && old != new.trim()
        {
            self.prof_mut().rename_workspace(&old, &new);
            self.changed(now);
        }
        // let go somewhere else (outside the window, say): nothing moves
        if self.dragging.is_some() && ui.input(|i| !i.pointer.any_down() && !i.pointer.any_released()) {
            self.dragging = None;
        }
        match page_clip {
            Some((i, true)) => self.copy_page(i),
            Some((i, false)) => self.paste_page(i, now),
            None => {}
        }
        // a new page in a workspace goes after its last page (so swiping reaches it)
        if let Some(g) = new_in_group {
            new_after = self.prof().pages.iter().rposition(|p| p.group == g);
        }
        if let Some(i) = new_after.filter(|&i| room && i < n_pages) {
            let mut p = Page::empty(&t!("Page {p0}", p0 = n_pages + 1), PALETTE[n_pages % PALETTE.len()]);
            p.group = self.prof().pages[i].group.clone();
            self.prof_mut().insert_page(i + 1, p);
            self.set_page(i + 1);
            self.changed(now);
        }
        if let Some(i) = delete_page.filter(|&i| i < n_pages && n_pages > 1) {
            self.prof_mut().remove_page(i);
            // (the page shown stays shown; deleted, the one before it)
            self.page = shown_after_removal(self.page, i).unwrap_or(i.saturating_sub(1));
            self.changed(now);
        }
        ui.horizontal(|ui| {
            // (at most MAX_PAGES: a profile with more could be exported but not imported again)
            if ui
                .add_enabled(room, egui::Button::new(egui::RichText::new("+").size(16.0)))
                .on_hover_text(t!("New page"))
                .on_disabled_hover_text(t!("At most {p0} pages", p0 = crate::config::MAX_PAGES))
                .clicked()
            {
                let color = PALETTE[n_pages % PALETTE.len()];
                let mut p = Page::empty(&t!("Page {p0}", p0 = n_pages + 1), color);
                // (in the group of the page you are on, so swiping reaches it)
                p.group = self.prof().pages.get(self.page).map(|current| current.group.clone()).unwrap_or_default();
                self.prof_mut().pages.push(p);
                self.set_page(n_pages);
                self.changed(now);
            }
            if ui
                .add_enabled(room, egui::Button::new(egui::RichText::new("⧉").size(15.0)))
                .on_hover_text(t!("Duplicate this page"))
                .on_disabled_hover_text(t!("At most {p0} pages", p0 = crate::config::MAX_PAGES))
                .clicked()
            {
                duplicate = Some(self.page);
            }
            if ui
                .add_enabled(n_pages > 1, egui::Button::new(egui::RichText::new("−").size(16.0)))
                .on_hover_text(t!("Delete this page (⌘Z undoes it)"))
                .on_disabled_hover_text(t!("The only page cannot be deleted"))
                .clicked()
            {
                let pg = self.page;
                self.prof_mut().remove_page(pg);
                self.page = pg.saturating_sub(1);
                self.changed(now);
            }
        });
        if let Some(i) = duplicate {
            match self.prof_mut().duplicate_page(i) {
                Some(at) => {
                    self.set_page(at);
                    self.changed(now);
                    self.log(t!("Page duplicated"));
                }
                None => self.log(t!("Not duplicated: at most {p0} pages", p0 = crate::config::MAX_PAGES)),
            }
        }
        if rename_cancel {
            self.renaming = None;
        }
        if let Some((profile, i, text, was)) = rename_done {
            if apply_rename(&mut self.cfg.profiles, self.profile, profile, i, &text, &was) {
                // the profile just made keeps being the one the window comes back to under
                // its new name (#3: renamed before its app was chosen, it was lost)
                if profile && let Some(p) = self.cfg.profiles.get(i) {
                    self.fresh = fresh_after_rename(self.fresh.take(), &was, &p.name);
                }
                self.changed(now);
            }
            self.renaming = None;
        }
        ui.label(egui::RichText::new(t!("Double-click a name to change it.")).small().color(Color32::from_gray(120)));
    }

    /// The heading above the pages of a workspace (the first page `at`); double-click it
    /// to give the workspace another name. Gives back (old, new) when that is done.
    /// Its right-click menu renames it too, or asks for a new page in it (`new_in`).
    fn workspace_heading(&mut self, ui: &mut egui::Ui, group: &str, at: usize, room: bool, new_in: &mut Option<String>) -> Option<(String, String)> {
        if let Some((old, text, i)) = &mut self.group_renaming
            && old == group
            && *i == at
        {
            return match rename_field(ui, text, &mut self.rename_focus) {
                Some(true) => self.group_renaming.take().map(|(old, new, _)| (old, new)),
                Some(false) => {
                    self.group_renaming = None;
                    None
                }
                None => None,
            };
        }
        ui.add_space(4.0);
        let title = if group.is_empty() { t!("No workspace").to_string() } else { group.to_string() };
        let r = ui.add(egui::Label::new(egui::RichText::new(title).small().strong().color(Color32::from_gray(140))).sense(Sense::click()));
        // (pages without a workspace have no name to change)
        if !group.is_empty() {
            let r = r.on_hover_text(t!("Workspace: double-click to rename it"));
            if r.double_clicked() {
                self.group_renaming = Some((group.to_string(), group.to_string(), at));
                self.rename_focus = true;
            }
            r.context_menu(|ui| {
                if ui.button(t!("Rename")).clicked() {
                    self.group_renaming = Some((group.to_string(), group.to_string(), at));
                    self.rename_focus = true;
                    ui.close();
                }
                if ui
                    .add_enabled(room, egui::Button::new(t!("New page in this workspace")))
                    .on_disabled_hover_text(t!("At most {p0} pages", p0 = crate::config::MAX_PAGES))
                    .clicked()
                {
                    *new_in = Some(group.to_string());
                    ui.close();
                }
            });
        }
        None
    }

    /// Which knob settings the knobs have now.
    fn knob_page_choice(&mut self, ui: &mut egui::Ui, now: f64) {
        ui.add_space(10.0);
        section(ui, t!("KNOBS"));
        let separate = !self.prof().knob_pages.is_empty();
        // (CTnext's Lightroom layouts are built around their knob pages: buttons and
        // workspaces go to them, so putting them back with the key pages would break those)
        let layout = self.prof().original_layout || self.prof().own_layout;
        let mut choice = separate;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!layout || !separate, |ui| {
                ui.radio_value(&mut choice, false, t!("With the key page"))
                    .on_hover_text(t!("Every key page brings its own six knobs; knob pages that no key page starts with are removed (⌘Z undoes it)"))
                    .on_disabled_hover_text(t!("A Lightroom layout keeps its own knob pages"));
            });
            ui.radio_value(&mut choice, true, t!("Own pages")).on_hover_text(t!("The knobs have pages of their own, switched apart from the keys"));
        });
        if choice != separate {
            let done = if choice { self.prof_mut().separate_knob_pages() } else { self.prof_mut().join_knob_pages() };
            if done {
                self.knob_renaming = None;
                self.changed(now);
                let page = if choice { self.prof().default_knobs(self.page) } else { self.page };
                self.run_action(Action::GotoKnobPage { page }, now);
            }
        }
        if self.prof().knob_pages.is_empty() {
            // (no own knob pages: nothing to choose or add; said, not hidden)
            ui.label(
                egui::RichText::new(t!("In this profile the knobs go with the key page: a new page brings its own.")).small().color(Color32::from_gray(120)),
            );
        } else {
            let mut bank = self.knob_bank();
            let before = bank;
            let chooser = egui::ComboBox::from_id_salt("encoder-page-select")
                .width(ui.available_width())
                .selected_text(&self.prof().knob_pages()[bank].name)
                .show_ui(ui, |ui| {
                    for (i, page) in self.prof().knob_pages().iter().enumerate() {
                        ui.selectable_value(&mut bank, i, &page.name);
                    }
                });
            // right-click on it: what the buttons below do, for the knob page shown
            let mut asked = None;
            let n = self.prof().knob_pages.len();
            chooser.response.context_menu(|ui| {
                let room = n < crate::config::MAX_PAGES;
                let full = t!("At most {p0} knob pages", p0 = crate::config::MAX_PAGES);
                for (what, label, on) in [
                    (KnobDo::Rename, t!("Rename"), true),
                    (KnobDo::Duplicate, t!("Duplicate"), room),
                    (KnobDo::New, t!("New knob page after this one"), room),
                    (KnobDo::Delete, t!("Delete"), n > 1),
                ] {
                    if what == KnobDo::Delete {
                        ui.separator();
                    }
                    let why = if what == KnobDo::Delete { t!("A profile keeps at least one knob page") } else { full.as_str() };
                    if ui.add_enabled(on, egui::Button::new(label)).on_disabled_hover_text(why).clicked() {
                        asked = Some(what);
                        ui.close();
                    }
                }
            });
            if let Some(what) = asked {
                self.knob_do(before, what, now);
            }
            if bank != before {
                self.knob_renaming = None;
                self.run_action(Action::GotoKnobPage { page: bank }, now);
            }
            self.knob_page_buttons(ui, bank, now);
        }
    }

    /// New, copy, rename and remove for the profile's own knob pages (an imported
    /// profile has them; in another one a key page brings its own knobs).
    fn knob_page_buttons(&mut self, ui: &mut egui::Ui, bank: usize, now: f64) {
        if let Some(text) = &mut self.knob_renaming {
            match rename_field(ui, text, &mut self.rename_focus) {
                Some(true) => {
                    let text = text.trim().to_string();
                    self.knob_renaming = None;
                    if !text.is_empty()
                        && let Some(page) = self.prof_mut().knob_pages.get_mut(bank)
                    {
                        page.name = text;
                        self.changed(now);
                    }
                }
                Some(false) => self.knob_renaming = None,
                None => {}
            }
        }
        let n = self.prof().knob_pages.len();
        // (at most MAX_PAGES: a profile with more could be exported but not imported again)
        let room = n < crate::config::MAX_PAGES;
        let full = t!("At most {p0} knob pages", p0 = crate::config::MAX_PAGES);
        let mut asked = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(room, egui::Button::new(egui::RichText::new("+").size(16.0)))
                .on_hover_text(t!("New knob page"))
                .on_disabled_hover_text(&full)
                .clicked()
            {
                asked = Some(KnobDo::New);
            }
            if ui
                .add_enabled(room, egui::Button::new(egui::RichText::new("⧉").size(15.0)))
                .on_hover_text(t!("Duplicate this knob page"))
                .on_disabled_hover_text(&full)
                .clicked()
            {
                asked = Some(KnobDo::Duplicate);
            }
            // (in words: the window's font has no pencil sign)
            if ui.button(t!("Rename")).on_hover_text(t!("Rename this knob page")).clicked() {
                asked = Some(KnobDo::Rename);
            }
            if ui
                .add_enabled(n > 1, egui::Button::new(egui::RichText::new("−").size(16.0)))
                .on_hover_text(t!("Delete this knob page (⌘Z undoes it)"))
                .on_disabled_hover_text(t!("A profile keeps at least one knob page"))
                .clicked()
            {
                asked = Some(KnobDo::Delete);
            }
        });
        if let Some(what) = asked {
            self.knob_do(bank, what, now);
        }
    }

    /// Does to knob page `bank` what its buttons or its menu asked.
    fn knob_do(&mut self, bank: usize, what: KnobDo, now: f64) {
        let n = self.prof().knob_pages.len();
        let made = match what {
            KnobDo::New => {
                let mut page = Page::empty(&t!("Knobs {p0}", p0 = n + 1), PALETTE[0]);
                // (in the group of the knob page you are on, so swiping reaches it)
                page.group = self.prof().knob_pages.get(bank).map(|p| p.group.clone()).unwrap_or_default();
                self.prof_mut().insert_knob_page(bank + 1, page)
            }
            KnobDo::Duplicate => self.prof_mut().duplicate_knob_page(bank),
            KnobDo::Rename => {
                self.knob_renaming = self.prof().knob_pages.get(bank).map(|p| p.name.clone());
                self.rename_focus = true;
                None
            }
            KnobDo::Delete => {
                // (never the last one: remove_knob_page keeps it too)
                if n > 1 {
                    self.prof_mut().remove_knob_page(bank);
                    self.knob_renaming = None;
                    self.changed(now);
                    self.run_action(Action::GotoKnobPage { page: bank.saturating_sub(1) }, now);
                }
                None
            }
        };
        if let Some(at) = made {
            self.knob_renaming = None;
            self.changed(now);
            self.run_action(Action::GotoKnobPage { page: at }, now);
        }
    }

    /// The icon of the app a profile is for (a grid for "all apps"), cached.
    pub(super) fn app_icon_texture(&mut self, ui: &egui::Ui, app: &str) -> Option<egui::TextureHandle> {
        let file = self
            .app_icon_files
            .entry(app.to_string())
            .or_insert_with(|| {
                if app.trim().is_empty() {
                    return Some(("tabler:layout-grid".to_string(), true));
                }
                let path = if let Some(id) = actions::bundle_of(app) {
                    let paths: Vec<String> = self.catalog.apps.iter().map(|a| a.path.clone()).collect();
                    actions::app_path_for_bundle(id, &paths)
                } else if app.starts_with('/') {
                    Some(app.to_string())
                } else {
                    self.catalog
                        .apps
                        .iter()
                        .find(|a| a.name.eq_ignore_ascii_case(app) || catalog::app_display(&a.path).eq_ignore_ascii_case(app))
                        .map(|a| a.path.clone())
                };
                path.and_then(|p| crate::icons::app_icon(&p).ok()).map(|p| (p, false))
            })
            .clone()?;
        icon_texture(ui, &file.0, file.1)
    }

    pub(super) fn log_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(t!("Events")).strong());
            ui.label(egui::RichText::new(t!("what the console reports and what CTnext does")).small().color(Color32::GRAY));
        });
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            for l in &self.log {
                ui.label(egui::RichText::new(l).monospace().size(12.0));
            }
        });
    }

    /// Saves the current profile as a file.
    pub(super) fn export_profile(&mut self) {
        let p = self.prof().clone();
        let name = format!("{}.ctnext.json", p.name.replace(['/', ':'], "-"));
        let Some(path) = rfd::FileDialog::new().set_file_name(name).add_filter(t!("CTnext profile"), &["json"]).save_file() else { return };
        // with its own pictures and app icons in it: on another Mac they are not there
        let result = crate::config::export_text(&p).and_then(|j| std::fs::write(&path, j).map_err(|e| e.to_string()));
        match result {
            Ok(()) => self.log(t!("Profile \"{p0}\" exported to {p1}", p0 = p.name, p1 = path.display())),
            Err(e) => self.log(t!("Exporting failed: {e}", e = e)),
        }
    }

    /// Adds profiles from a file: one exported profile, or a whole settings file.
    pub(super) fn import_profile(&mut self, now: f64) {
        // (an original Loupedeck profile can be chosen here too: the two menu items are
        // easy to take for each other, and in the other one it could not be picked)
        let Some(path) = rfd::FileDialog::new().add_filter(t!("CTnext profile"), &["json", "lp5", "lp4"]).pick_file() else { return };
        if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lp5") || x.eq_ignore_ascii_case("lp4")) {
            return self.import_original_file(&path, now);
        }
        // look at the size before reading it all
        // the same limit export keeps to: CTnext always takes back its own export
        const MAX_FILE: u64 = crate::config::MAX_PROFILE_FILE;
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_FILE) {
            return self.log(t!("Importing failed: the file is too large for a CTnext profile"));
        }
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => return self.log(t!("Importing failed: {e}", e = e)),
        };
        // an original Loupedeck profile under another name (a zip, as .lp5 is): taken
        // over as one, instead of failing on it as text
        if bytes.starts_with(b"PK\x03\x04") {
            return self.import_original_file(&path, now);
        }
        let Ok(text) = String::from_utf8(bytes) else {
            return self
                .log(t!("Importing failed: this is no CTnext profile (that is a .json file made with Export) and no original Loupedeck profile (.lp5)"));
        };
        let found = match crate::config::profiles_from_file(&text) {
            Ok(found) => found,
            Err(why) => return self.log(why),
        };
        let from = path.display().to_string();
        self.receive(super::clipboard::Incoming::Profiles(found.profiles, from, found.pictures), now);
    }

    /// File → Import Original Loupedeck Profile: makes a Lightroom Classic profile from
    /// a profile exported from the original software (.lp5), as the person's own
    /// layout; the file itself is kept so the layout can be read back.
    pub(super) fn import_original(&mut self, now: f64) {
        let Some(path) = rfd::FileDialog::new().add_filter(t!("Loupedeck profile"), &["lp5", "lp4"]).pick_file() else { return };
        self.import_original_file(&path, now);
    }

    /// Takes over the original profile in this file (see `import_original`).
    fn import_original_file(&mut self, path: &std::path::Path, now: f64) {
        let original = match crate::lp5::read(path) {
            Ok(o) => o,
            Err(e) => return self.not_imported(t!("Importing failed: {e}", e = e), e),
        };
        if !original.plugin.eq_ignore_ascii_case("Lightroom") {
            return self.import_other_original(&original, path, now);
        }
        if let Err(e) = crate::lrc_layout::set_original(&original) {
            return self.not_imported(t!("Importing failed: {e}", e = e), e);
        }
        let mut p = Profile::general();
        p.name = original.name.clone();
        p.app = "Lightroom Classic".into();
        p.pages.clear();
        crate::lightroom::prepare(&mut p);
        p.normalise();
        // (the import keeps within these; checked as for any profile from outside)
        if let Some(why) = p.too_big() {
            return self.not_imported(t!("Importing failed: {e}", e = why.clone()), why);
        }
        if let Err(e) = crate::lightroom::install() {
            self.log(e);
        }
        self.profile_reader.reload();
        let name = p.name.clone();
        crate::config::add_profiles(&mut self.cfg.profiles, vec![p]);
        let last = self.cfg.profiles.len().saturating_sub(1);
        self.set_profile(last);
        self.changed(now);
        self.log(t!("Profile \"{name}\" made from your original Loupedeck profile", name = name));
    }

    /// An original profile of another app than Lightroom Classic: its pages, its own
    /// shortcuts and macros work; the commands of the app's plug-in come in by name.
    fn import_other_original(&mut self, original: &crate::lp5::Original, path: &std::path::Path, now: f64) {
        let final_cut = original.plugin == "FinalCutPro";
        let paths: Vec<String> = self.catalog.apps.iter().map(|a| a.path.clone()).collect();
        let keys = crate::original_import::app_keys(&original.plugin, &paths);
        let mut made =
            crate::original_import::profile_from(original, &|raw, direction| crate::original_import::app_shortcut(&original.plugin, &keys, raw, direction));
        // A profile file can come from anyone: its macros may type text and press keys
        // (a command typed into Terminal). Judged as any profile from outside is.
        let found = crate::config::review(&mut |f| made.profile.for_each_top(&format!("{}: ", made.profile.name), f));
        if !found.is_empty() {
            let dest = t!("{p0} profile(s) from {from}", p0 = 1, from = path.display().to_string());
            match super::clipboard::ask_outside(t!("This profile"), &dest, &found) {
                Some(true) => {}
                Some(false) => crate::config::drop_reviewed(&mut |f| made.profile.for_each_top("", f)),
                None => return self.log(t!("Nothing taken over")),
            }
        }
        // the pictures the person put on keys in the original: kept in CTnext's folder
        crate::original_import::store_pictures(&mut made.profile, &original.pictures, crate::icons::store_picture);
        let (pages, knobs, wheels) = (made.profile.pages.len(), made.profile.knob_pages.len(), made.profile.wheel_pages.len());
        // Importing the same original again (after an update of CTnext, say): the earlier
        // one can make way, so the list does not fill with profiles of one name.
        let earlier = self.cfg.profiles.iter().position(|p| p.name == made.profile.name && p.app == made.profile.app);
        let replace = earlier.filter(|_| {
            let answer = rfd::MessageDialog::new()
                .set_title(t!("Profile taken over"))
                .set_description(t!("There is a profile \"{name}\" for this app already. Replace it with this import? Changes you made to that profile yourself are lost. Choose No to keep both.", name = made.profile.name.clone()))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show();
            answer == rfd::MessageDialogResult::Yes
        });
        let last = match replace {
            Some(at) => {
                self.cfg.profiles[at] = made.profile;
                at
            }
            None => {
                crate::config::add_profiles(&mut self.cfg.profiles, vec![made.profile]);
                self.cfg.profiles.len().saturating_sub(1)
            }
        };
        let name = self.cfg.profiles[last].name.clone();
        self.set_profile(last);
        self.changed(now);
        self.log(t!("Profile \"{name}\" made from your original Loupedeck profile", name = name));
        let mut text = t!(
            "\"{name}\" was made from your Loupedeck profile: {pages} key page(s), {knobs} knob page(s) and {wheels} wheel page(s).\n\n{working} actions work as they are. {open} are shown in amber: the profile only holds the name of those commands, not what they did. Select such a control and give it a shortcut of your own.",
            name = name,
            pages = pages,
            knobs = knobs,
            wheels = wheels,
            working = made.working,
            open = made.open
        );
        if final_cut && keys.is_empty() {
            text.push_str("\n\n");
            text.push_str(t!("Final Cut Pro was not found on this Mac, so the keys of its commands could not be looked up."));
        }
        if original.plugin == "CaptureOne" {
            text.push_str("\n\n");
            text.push_str(if keys.is_empty() { t!("The shortcut set the original Loupedeck software made for Capture One was not found on this Mac, so the keys of Capture One's commands could not be looked up.") } else { t!("The commands of Capture One are pressed with the keys of the shortcut set the original Loupedeck software made (LogiPlugin_Default). They work as long as that set is the one chosen in Capture One. This was not tried with Capture One yet.") });
        }
        text.push_str("\n\n");
        text.push_str(t!("Check under Profile settings → For app that the right app is chosen."));
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Info).set_title(t!("Profile taken over")).set_description(text).show();
    }

    /// An original profile that was not taken over: in the log, and in a dialog, because
    /// a line in the log goes unseen and it then looks as if nothing happened.
    fn not_imported(&mut self, line: String, why: String) {
        self.log(line);
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title(t!("This profile was not taken over")).set_description(why).show();
    }

    /// File → Shortcut Set for Final Cut Pro: makes a file Final Cut can import, in which
    /// the commands without a key have one, and keeps a copy so CTnext knows those keys.
    /// With a copy kept already, it can also be given up.
    /// "Use a Premiere Pro Shortcut File…": the amber Premiere commands of every profile
    /// get the keys that file gives them (Premiere's own shortcuts), and it says how many.
    pub(super) fn premiere_keys(&mut self, now: f64) {
        use rfd::{MessageDialog, MessageLevel};
        let mut dialog = rfd::FileDialog::new().add_filter(t!("Premiere Pro shortcuts"), &["kys"]);
        if let Some(dir) = crate::premiere::file_here().and_then(|f| f.parent().map(std::path::Path::to_path_buf)) {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.pick_file() else { return };
        let keys = match crate::premiere::read(&path) {
            Ok(k) => k,
            Err(e) => {
                MessageDialog::new().set_level(MessageLevel::Warning).set_title(t!("Premiere Pro shortcuts")).set_description(e).show();
                return;
            }
        };
        let linked: usize = self.cfg.profiles.iter_mut().map(|p| crate::original_import::relink(p, "PremierePro", &keys)).sum();
        if linked > 0 {
            self.changed(now);
        }
        let text = t!(
            "{p0} Premiere Pro command(s) on keys and knobs now press the shortcut this file gives them. Commands that are still amber have no shortcut in this file: give them one in Premiere Pro (Keyboard Shortcuts), then choose this again.",
            p0 = linked.to_string()
        );
        self.log(text.clone());
        MessageDialog::new().set_level(MessageLevel::Info).set_title(t!("Premiere Pro shortcuts")).set_description(text).show();
    }

    /// "Connect Premiere Pro…": CTnext's plug-in for Premiere goes to Creative Cloud to be
    /// installed, and the amber Premiere dials of every profile that it can turn get
    /// their action. Says what to do in Premiere then.
    pub(super) fn premiere_link(&mut self, now: f64) {
        use rfd::{MessageDialog, MessageLevel};
        let title = t!("Connect Premiere Pro");
        let mut linked: usize = self.cfg.profiles.iter_mut().map(crate::premiere_link::relink).sum();
        // the original's dials for going through the film (jog, steps, shuttle): with
        // Premiere's own keys
        let keys = crate::premiere::keys_here();
        let mut jog = |raw: &str, d: Option<i32>| {
            crate::premiere::is_dial(raw).then(|| crate::premiere::shortcut(&keys, raw, d).map(|keys| Action::Shortcut { keys })).flatten()
        };
        linked += self.cfg.profiles.iter_mut().map(|p| crate::original_import::relink_with(p, &mut jog)).sum::<usize>();
        // a Premiere profile taken over by an earlier version: symbols for the names known since
        let premiere = |p: &&mut Profile| p.app.contains("com.adobe.PremierePro");
        let pictured: usize = self.cfg.profiles.iter_mut().filter(premiere).map(crate::original_import::fill_symbols).sum();
        if pictured > 0 {
            self.log(t!("{p0} key(s) of your Premiere Pro profile got a symbol", p0 = pictured.to_string()));
        }
        if linked + pictured > 0 {
            self.changed(now);
        }
        let installed = crate::premiere_link::install();
        let text = match &installed {
            Ok(_) => t!(
                "Creative Cloud now asks whether to install CTnext's plug-in in Premiere Pro: click Install. Then, in Premiere Pro, choose Window → UXP Plugins → CTnext, and dock that panel where it can stay open: while it is open, CTnext's Premiere actions change the clips you select. {p0} dial(s) and key(s) of your profiles now use it.",
                p0 = linked.to_string()
            ),
            Err(e) => t!("CTnext's plug-in for Premiere Pro could not be handed to Creative Cloud: {e}", e = e),
        };
        self.log(text.clone());
        let level = if installed.is_ok() { MessageLevel::Info } else { MessageLevel::Warning };
        MessageDialog::new().set_level(level).set_title(title).set_description(text).show();
    }

    pub(super) fn final_cut_set(&mut self, now: f64) {
        use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
        let title = t!("Shortcut set for Final Cut Pro");
        let paths: Vec<String> = self.catalog.apps.iter().map(|a| a.path.clone()).collect();
        let Some(app) = crate::actions::app_path_for_bundle("com.apple.FinalCut", &paths) else {
            MessageDialog::new().set_level(MessageLevel::Warning).set_title(title).set_description(t!("Final Cut Pro was not found on this Mac.")).show();
            return;
        };
        let kept = crate::finalcut_set::kept_here();
        let (standard, exported, stop, cancel) = (t!("Final Cut's standard set"), t!("A set I exported…"), t!("Stop using it"), t!("Cancel"));
        if kept.is_file() {
            let answer = MessageDialog::new()
                .set_title(title)
                .set_description(t!(
                    "CTnext uses the keys of the shortcut set it made for Final Cut Pro. You can make it again (after an update of Final Cut Pro, say), or stop using it: CTnext then goes by Final Cut's standard keys again. The set stays in Final Cut Pro until you remove it there."
                ))
                .set_buttons(MessageButtons::YesNoCancelCustom(t!("Make it again").into(), stop.into(), cancel.into()))
                .show();
            match answer {
                MessageDialogResult::Custom(chosen) if chosen == stop => {
                    match std::fs::remove_file(&kept) {
                        Ok(()) => self.log(t!("The shortcut set for Final Cut Pro is no longer used")),
                        Err(e) => self.log(t!("The shortcut set could not be removed: {e}", e = e.to_string())),
                    }
                    return;
                }
                MessageDialogResult::Custom(chosen) if chosen == t!("Make it again") => {}
                _ => return,
            }
        }
        // The keys Final Cut's menus show are in use: its own, and the ones the person
        // gave to a menu item or a workspace, which no file says.
        let Some(taken) = crate::finalcut_mac::menu_keys() else {
            MessageDialog::new()
                .set_level(MessageLevel::Warning)
                .set_title(title)
                .set_description(t!("Open Final Cut Pro first. CTnext looks in its menus which keys are in use there, so that it gives out none of them."))
                .show();
            return;
        };
        // With the set made here earlier in use in Final Cut, its menus show the keys
        // that set gave: they would all count as taken, and few would be left. Known by
        // the name of the set its menu has checked (0.41.18 guessed it from the keys, and
        // took a person's own set with many such keys for ours).
        if crate::finalcut_mac::set_in_use().is_some_and(|name| name.trim().to_lowercase().starts_with("ctnext")) {
            MessageDialog::new()
                .set_level(MessageLevel::Warning)
                .set_title(title)
                .set_description(t!(
                    "Final Cut Pro uses the set CTnext made before. Choose another set there first (Final Cut Pro → Command Sets), then make it again."
                ))
                .show();
            return;
        }
        let answer = MessageDialog::new()
            .set_title(title)
            .set_description(t!(
                "Many commands of Final Cut Pro have no key, so a key of the console cannot do them. CTnext can make a shortcut set in which they have one: your keys stay as they are, the commands without a key get a combination with Control that is still free. You import that set in Final Cut Pro yourself; nothing changes there until you do.\n\nStart from which set?"
            ))
            .set_buttons(MessageButtons::YesNoCancelCustom(standard.into(), exported.into(), cancel.into()))
            .show();
        let base = match answer {
            MessageDialogResult::Custom(chosen) if chosen == standard => None,
            MessageDialogResult::Custom(chosen) if chosen == exported => {
                let Some(file) = rfd::FileDialog::new()
                    .set_title(t!("Choose the set you exported from Final Cut Pro"))
                    .add_filter(t!("Shortcut set"), &["commandset"])
                    .pick_file()
                else {
                    return;
                };
                Some(file)
            }
            _ => return,
        };
        let mut save = rfd::FileDialog::new().set_title(t!("Save the shortcut set")).set_file_name("CTnext.commandset");
        if let Some(downloads) = dirs::download_dir() {
            save = save.set_directory(downloads);
        }
        let Some(out) = save.save_file() else { return };
        let resources = std::path::Path::new(&app).join("Contents/Resources");
        let dir = kept.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
        // the keys of the set made before: a key a profile took from it may move in the new one
        let old_keys =
            crate::finalcut_set::read_plist(&crate::finalcut_set::kept_here()).map(|v| crate::original_import::command_set_keys(&v)).unwrap_or_default();
        match crate::finalcut_set::make(&resources, base.as_deref(), &out, &dir, &crate::finalcut_set::languages(), &taken) {
            Ok(n) => {
                self.log(t!("Shortcut set for Final Cut Pro made: {n} commands got a key", n = n));
                // the amber keys of the profiles that are a Final Cut command get their key
                // now, without importing the original again (that would undo own changes)
                let paths: Vec<String> = self.catalog.apps.iter().map(|a| a.path.clone()).collect();
                let keys = crate::original_import::app_keys("FinalCutPro", &paths);
                let (moved, linked) = crate::original_import::follow_new_final_cut_set(&mut self.cfg.profiles, &old_keys, &keys);
                if moved > 0 {
                    self.changed(now);
                    self.log(t!("Final Cut keys that moved in the new set were followed: {moved}", moved = moved));
                }
                if linked > 0 {
                    self.changed(now);
                    self.log(t!("Amber keys that are a Final Cut command got their key: {linked}", linked = linked));
                }
                MessageDialog::new()
                    .set_title(title)
                    .set_description(t!(
                        "{n} commands got a key, and {linked} amber keys of your profiles that are a Final Cut command now have theirs. Now in Final Cut Pro:\n\n1. Choose Final Cut Pro → Command Sets → Import… and pick the file you just saved.\n2. Choose Final Cut Pro → Command Sets → CTnext.\n\nFrom then on these keys work.",
                        n = n,
                        linked = linked
                    ))
                    .show();
            }
            Err(e) => {
                self.log(t!("The shortcut set for Final Cut Pro was not made: {e}", e = e.clone()));
                MessageDialog::new().set_level(MessageLevel::Warning).set_title(title).set_description(e).show();
            }
        }
    }

    /// File → Add Basic Profiles: the general profile and the ready-made ones that are
    /// missing (none of yours is changed).
    pub(super) fn add_basics(&mut self, now: f64) {
        let mut new = vec![Profile::general()];
        for t in crate::templates::all() {
            if !self.cfg.profiles.iter().any(|p| p.app == t.app || p.name == t.name) {
                new.push(t);
            }
        }
        let n = new.len();
        crate::config::add_profiles(&mut self.cfg.profiles, new);
        self.changed(now);
        self.log(t!("{n} basic profile(s) added", n = n));
    }

    /// Adds imported profiles (already checked) and shows the last one.
    pub(super) fn add_profiles(&mut self, found: Vec<Profile>, from: &str, now: f64) {
        let n = found.len();
        crate::config::add_profiles(&mut self.cfg.profiles, found);
        let last = self.cfg.profiles.len().saturating_sub(1);
        self.set_profile(last);
        self.changed(now);
        self.log(t!("{n} profile(s) imported from {from}", n = n, from = from));
    }

    /// The list of automatic backups, with a button to put one back.
    pub(super) fn backups_window(&mut self, ctx: &egui::Context, now: f64) {
        let Some(list) = self.backups.clone() else { return };
        let mut open = true;
        let mut chosen = None;
        egui::Window::new(t!("Backups")).open(&mut open).collapsible(false).default_width(380.0).show(ctx, |ui| {
            ui.label(t!("Every hour in which you change something, CTnext keeps a copy of all your settings. Choose a moment to put your profiles back. You can still undo it afterwards (⌘Z)."));
            ui.add_space(6.0);
            if list.is_empty() {
                ui.label(egui::RichText::new(t!("No backups yet: they appear by themselves as soon as you change something.")).color(Color32::GRAY));
            }
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for b in &list {
                    ui.horizontal(|ui| {
                        ui.label(&b.when);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(t!("Restore")).clicked() {
                                chosen = Some(b.clone());
                            }
                        });
                    });
                }
            });
            ui.add_space(6.0);
            if ui.button(t!("Open folder")).clicked() {
                let _ = std::fs::create_dir_all(crate::config::backup::dir());
                let _ = std::process::Command::new("open").arg(crate::config::backup::dir()).spawn();
            }
        });
        if let Some(b) = chosen {
            match crate::config::backup::read(&b) {
                Ok(c) => {
                    // keep the present state too, whatever happens
                    self.save_settings(now);
                    if let Err(e) = crate::config::backup::make(&crate::config::Config::path()) {
                        self.log(t!("Note: making a copy of the present settings did not work ({e})", e = e));
                    }
                    // an undo step, like any other change
                    self.history.edited(now);
                    self.restore_profiles(c.profiles, now, &t!("Backup of {p0} restored", p0 = b.when));
                    open = false;
                }
                Err(e) => self.log(e),
            }
        }
        if !open {
            self.backups = None;
        }
    }

    /// Help → "Wat is CTnext?": what it does and how to start.
    pub(super) fn help_window(&mut self, ctx: &egui::Context, now: f64) {
        let mut open = self.help_shown;
        egui::Window::new(t!("What is CTnext?")).open(&mut open).collapsible(false).default_width(460.0).show(ctx, |ui| {
            ui.label(t!("With CTnext you set what the buttons and knobs of your Loupedeck do, without Logitech's software."));
            ui.add_space(6.0);
            ui.label(egui::RichText::new(t!("Setting up a button")).strong());
            ui.label(t!("1. Choose a profile on the left: the settings for an app. The profile switches by itself with the app in front."));
            ui.label(t!("2. Click a button, knob or the wheel in the drawing."));
            ui.label(t!("3. Choose on the right what it does. Everything is saved right away; ⌘Z undoes a change."));
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Lightroom Classic").strong());
            ui.label(t!(
                "The profile for Lightroom Classic has the layout of your old Loupedeck profile: touch keys, knobs, wheel pages, macros and Fn actions."
            ));
        });
        if open != self.help_shown {
            self.help_shown = open;
            if !open && self.cfg.help_open {
                // shown once at the start; after closing only via the Help menu
                self.cfg.help_open = false;
                self.save_at = Some(now + 0.8);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deleting another profile from its menu keeps the window on the profile shown,
    /// also when that one moves up a place; only deleting the one shown leaves it.
    /// Only a plug-in a profile uses asks for attention, and only when it can't work now
    /// (a problem, files changed, switched off); a working one, or one nobody uses, not.
    #[test]
    fn a_used_plugin_that_cannot_work_asks_for_attention() {
        let p = |id: &str, allowed: bool, changed: bool, problem: Option<&str>| PluginState {
            id: id.into(),
            name: id.to_uppercase(),
            allowed,
            changed,
            problem: problem.map(String::from),
        };
        let plugins = [
            p("works", true, false, None),
            p("broken", true, false, Some("it stopped taking messages")),
            p("updated", false, true, None),
            p("off", false, false, None),
            p("unused", true, false, Some("no answer")),
        ];
        let used: std::collections::BTreeSet<String> = ["works", "broken", "updated", "off"].map(String::from).into();
        let names: Vec<String> = needs_attention(&plugins, &used).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["BROKEN", "UPDATED", "OFF"]);
    }

    #[test]
    fn deleting_another_profile_keeps_the_one_shown() {
        assert_eq!(shown_after_removal(2, 0), Some(1));
        assert_eq!(shown_after_removal(0, 2), Some(0));
        assert_eq!(shown_after_removal(1, 1), None);
    }

    #[test]
    fn a_rename_lands_only_on_what_was_being_renamed() {
        let mut profiles = crate::config::Config::default().profiles;
        let mut second = Profile::general();
        second.name = "Second".into();
        profiles.push(second);
        let first = profiles[0].name.clone();
        // the page being renamed was removed meanwhile: nothing changes, nothing breaks
        let pages = profiles[0].pages.len();
        assert!(!apply_rename(&mut profiles, 0, false, pages + 3, "New", "Gone"));
        // another page now stands at that number: it keeps its name
        let other = profiles[0].pages[0].name.clone();
        assert!(!apply_rename(&mut profiles, 0, false, 0, "New", "Not this one"));
        assert_eq!(profiles[0].pages[0].name, other);
        assert!(apply_rename(&mut profiles, 0, false, 0, "New", &other));
        assert_eq!(profiles[0].pages[0].name, "New");
        // a profile: the same
        assert!(!apply_rename(&mut profiles, 0, true, 1, "Renamed", &first));
        assert_eq!(profiles[1].name, "Second");
        assert!(apply_rename(&mut profiles, 0, true, 1, "Renamed", "Second"));
        assert_eq!(profiles[1].name, "Renamed");
    }

    /// The profile just made is still the one the window comes back to after it was
    /// renamed (issue #3: rename it, open its app, back in CTnext it was the general
    /// profile that showed); renaming another profile changes nothing.
    #[test]
    fn the_profile_just_made_is_followed_through_a_rename() {
        assert_eq!(fresh_after_rename(Some("Empty profile".into()), "Empty profile", "Ninox").as_deref(), Some("Ninox"));
        assert_eq!(fresh_after_rename(Some("Empty profile".into()), "Safari", "Web").as_deref(), Some("Empty profile"));
        assert_eq!(fresh_after_rename(None, "Safari", "Web"), None);
    }
}
