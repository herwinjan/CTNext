//! The drawing of the console in the middle of the window, which you click to edit.

use super::*;

// egui's drag_delta is per-frame and becomes zero on release.
pub(super) fn completed_swipe(response: &egui::Response) -> Option<Vec2> {
    let id = response.id.with("swipe-distance");
    if response.drag_started() {
        response.ctx.data_mut(|d| d.insert_temp(id, Vec2::ZERO));
    }
    if let Some(delta) = response.total_drag_delta() {
        response.ctx.data_mut(|d| d.insert_temp(id, delta));
    }
    if response.drag_stopped() {
        return response.ctx.data_mut(|d| d.remove_temp::<Vec2>(id));
    }
    None
}

/// Keys go to keys, knobs to knobs, buttons to buttons of their row.
fn same_kind(a: Control, b: Control) -> bool {
    matches!(
        (a, b),
        (Control::Key(_), Control::Key(_))
            | (Control::Knob(_), Control::Knob(_))
            | (Control::Round(_), Control::Round(_))
            | (Control::Square(_), Control::Square(_))
    )
}

/// The drawing of the console in the window: where it is, and what was done in it in
/// this frame (carried out after everything is drawn).
struct Drawing {
    painter: egui::Painter,
    origin: Pos2,
    /// Window points per unit of the drawing (it is 1000 units wide).
    s: f32,
    now: f64,
    clicked: Option<Control>,
    /// Double-clicked: a button that goes to a page or profile goes there (as on the console).
    jump: Option<Control>,
    /// Every key, knob and button with its place, for holding and dragging it elsewhere.
    spots: Vec<(Control, Rect, bool)>,
    clip: Option<(Control, clipboard::MenuDo)>,
    /// A round button linked from its right-click menu: (button, action, label).
    link: Option<(usize, Action, String)>,
}

impl CtnextApp {
    pub(super) fn swipe_preview(&mut self, dx: f32, dy: f32) {
        let changed = self.engine.live.lk().swipe(dx, dy);
        self.after_step(changed);
    }

    /// The window's arrows: one page on or back among all pages of the profile (see `Live::step`).
    fn step_preview(&mut self, knobs: bool, delta: isize) {
        let changed = self.engine.live.lk().step(knobs, delta, true);
        self.after_step(changed);
    }

    fn after_step(&mut self, changed: bool) {
        if changed {
            self.page = self.engine.live.lk().page;
            self.preview_dirty = true;
            self.engine.send(EngineIn::Redraw);
        }
    }

    pub(super) fn device_view(&mut self, ui: &mut egui::Ui, now: f64) {
        let avail = ui.available_rect_before_wrap();
        const W: f32 = 1000.0;
        // a Live is the CT's upper half: it ends under the round buttons
        let lower_half = self.model().has_lower_half();
        #[allow(non_snake_case)]
        let H: f32 = if lower_half { 1076.0 } else { 640.0 };
        // a control this console does not have cannot be the one being edited
        if self.selected.is_some_and(|c| !self.model().has(c)) {
            self.selected = None;
        }
        let s = ((avail.width() - 20.0) / W).min((avail.height() - 20.0) / H).max(0.1);
        let origin = Pos2::new(avail.center().x - W * s / 2.0, avail.center().y - H * s / 2.0);
        let p = |x: f32, y: f32| origin + Vec2::new(x * s, y * s);
        let rr = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(p(x0, y0), p(x1, y1));
        let mut d = Drawing { painter: ui.painter_at(avail), origin, s, now, clicked: None, jump: None, spots: Vec::new(), clip: None, link: None };

        // body
        d.painter.rect(
            rr(0.0, 0.0, W, H),
            CornerRadius::same((60.0 * s) as u8),
            Color32::from_rgb(20, 20, 22),
            Stroke::new(2.0, Color32::from_rgb(48, 48, 54)),
            StrokeKind::Inside,
        );
        d.painter.text(
            p(500.0, 38.0),
            egui::Align2::CENTER_CENTER,
            spaced(&self.cfg.panel_name),
            FontId::proportional(26.0 * s),
            Color32::from_rgb(200, 200, 205),
        );

        self.draw_screens(ui, &mut d);
        self.draw_knobs(ui, &mut d);
        self.draw_round_buttons(ui, &mut d);
        if lower_half {
            self.draw_square_buttons(ui, &mut d);
            self.draw_wheel(ui, &mut d);
        }
        self.hold_and_move(ui, &d.painter, &d.spots, now);
        if let Some(c) = d.clicked
            && self.moving.is_none()
        {
            self.selected = Some(c);
            // edited in the Inspector: it comes up when it isn't there
            self.inspector.open = true;
        }
        if let Some(a) = d.jump.and_then(|c| self.navigation_of(c)) {
            self.engine.send(EngineIn::Run(a));
        }
        if let Some((i, action, label)) = d.link {
            let pi = self.profile;
            let k = &mut self.cfg.profiles[pi].round[i];
            k.action = action;
            k.label = label;
            self.selected = Some(Control::Round(i as u8));
            self.changed(now);
        }
        if let Some((c, what)) = d.clip {
            self.selected = Some(c);
            match what {
                clipboard::MenuDo::Copy => self.copy_control(c),
                clipboard::MenuDo::Paste => self.paste_control(c, now),
                clipboard::MenuDo::Delete => self.clear_control(c, now),
            }
        }
        ui.allocate_rect(avail, Sense::hover());
    }

    /// The screens: the touch keys with their blocks, the two side strips, and the arrows and counters around them.
    fn draw_screens(&mut self, ui: &mut egui::Ui, d: &mut Drawing) {
        let (s, origin, now) = (d.s, d.origin, d.now);
        let p = |x: f32, y: f32| origin + Vec2::new(x * s, y * s);
        let rr = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(p(x0, y0), p(x1, y1));
        let hot = |c: Control, me: &CtnextApp| -> bool { me.pressed.contains(&c) || me.flash.get(&c).is_some_and(|t| now - t < 0.18) };
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        // screen bezel + screen
        d.painter.rect_filled(rr(170.0, 72.0, 830.0, 456.0), CornerRadius::same((14.0 * s) as u8), Color32::from_rgb(10, 10, 12));
        let ss = 1.27;
        let sx = 195.0;
        let sy = 92.0;
        let screen_rect = |x: f32, y: f32, w: f32, h: f32| rr(sx + x * ss, sy + y * ss, sx + (x + w) * ss, sy + (y + h) * ss);
        d.painter.rect_filled(screen_rect(0.0, 0.0, 480.0, 270.0), 0.0, Color32::BLACK);
        if let Some(strips) = self.textures.get("strips") {
            d.painter.image(strips[0].id(), screen_rect(0.0, 0.0, 60.0, 270.0), uv, Color32::WHITE);
            d.painter.image(strips[1].id(), screen_rect(420.0, 0.0, 60.0, 270.0), uv, Color32::WHITE);
        }
        let owners = self.prof().pages.get(self.page).map(|p| p.key_owners()).unwrap_or(std::array::from_fn(|i| i));
        // outlines after all keys: a block's covers the keys drawn after it
        let mut outlines = Vec::new();
        for i in 0..12usize {
            let r = screen_rect(60.0 + (i % 4) as f32 * 90.0, (i / 4) as f32 * 90.0, 90.0, 90.0);
            if let Some(keys) = self.textures.get("keys") {
                d.painter.image(keys[i].id(), r, uv, Color32::WHITE);
            }
            // a key under a block is the block
            let c = Control::Key(owners[i] as u8);
            let resp = ui.interact(r, ui.scope_id().with(("key", i)), Sense::click_and_drag());
            d.spots.push((c, r, resp.is_pointer_button_down_on()));
            // (dragging a key moves it; pages change with the arrows and the side screens)
            // one outline around a whole block
            if owners[i] == i {
                let (cols, rows) = self.prof().pages.get(self.page).map(|p| p.block_size(i)).unwrap_or((1, 1));
                let whole = screen_rect(60.0 + (i % 4) as f32 * 90.0, (i / 4) as f32 * 90.0, 90.0 * cols as f32, 90.0 * rows as f32);
                outlines.push((whole, c, ui.rect_contains_pointer(whole)));
            }
            if resp.clicked() {
                d.clicked = Some(c);
            }
            if resp.double_clicked() {
                d.jump = Some(c);
            }
            clip_menu(&resp, c, &mut d.clip);
        }
        for (whole, c, hovered) in outlines {
            self.outline(&d.painter, whole.shrink(3.0 * s), 10.0 * s, c, hovered, hot(c, self));
        }

        for (side, x) in [(0, 0.0), (1, 420.0)] {
            let resp = ui.interact(screen_rect(x, 0.0, 60.0, 270.0), ui.scope_id().with(("strip-swipe", side)), Sense::drag());
            if let Some(delta) = completed_swipe(&resp) {
                let d = delta / (s * ss);
                self.swipe_preview(d.x, d.y);
            }
            resp.on_hover_text(t!("Swipe up or down for other knob settings"));
        }
        let bank = self.knob_bank();
        let count = self.prof().pages.len();
        let knob_pages = self.prof().knob_pages().len();
        for (label, x, y, knobs, delta) in
            [("‹", 340.0, 477.0, false, -1), ("›", 660.0, 477.0, false, 1), ("↑", 850.0, 213.0, true, -1), ("↓", 850.0, 313.0, true, 1)]
        {
            let r = rr(x - 18.0, y - 18.0, x + 18.0, y + 18.0);
            // an arrow at the end of the list is grey: there is no page further that way
            let (at, of) = if knobs { (bank, knob_pages) } else { (self.page, count) };
            let can = if delta < 0 { at > 0 } else { at + 1 < of };
            let colour = if can { Color32::WHITE } else { Color32::from_gray(80) };
            d.painter.text(r.center(), egui::Align2::CENTER_CENTER, label, FontId::proportional(25.0 * s), colour);
            let sense = if can { Sense::click() } else { Sense::hover() };
            if ui.interact(r, ui.scope_id().with(label), sense).clicked() {
                self.step_preview(knobs, delta);
            }
        }
        d.painter.text(
            p(500.0, 477.0),
            egui::Align2::CENTER_CENTER,
            t!("Keys {p0} / {p1}", p0 = self.page + 1, p1 = count),
            FontId::proportional(20.0 * s),
            Color32::WHITE,
        );
        // no spaces, a small letter and against the knob: "12/35" has to fit between the screen and the knob
        d.painter.text(p(865.0, 263.0), egui::Align2::RIGHT_CENTER, format!("{}/{}", bank + 1, knob_pages), FontId::proportional(13.0 * s), Color32::WHITE);
        ui.interact(rr(832.0, 250.0, 868.0, 276.0), ui.scope_id().with("knob-count"), Sense::hover()).on_hover_text(t!(
            "Knob settings {p0} of {p1}",
            p0 = bank + 1,
            p1 = knob_pages
        ));
    }

    /// The six knobs.
    fn draw_knobs(&mut self, ui: &mut egui::Ui, d: &mut Drawing) {
        let (s, origin, now) = (d.s, d.origin, d.now);
        let p = |x: f32, y: f32| origin + Vec2::new(x * s, y * s);
        let rr = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(p(x0, y0), p(x1, y1));
        let hot = |c: Control, me: &CtnextApp| -> bool { me.pressed.contains(&c) || me.flash.get(&c).is_some_and(|t| now - t < 0.18) };
        // knobs
        let knob_pos = |i: usize| -> (f32, f32) {
            let x = if i < 3 { 83.0 } else { 917.0 };
            (x, [97.0, 260.0, 418.0][i % 3])
        };
        for i in 0..6usize {
            let (x, y) = knob_pos(i);
            let c = Control::Knob(i as u8);
            let r = rr(x - 52.0, y - 52.0, x + 52.0, y + 52.0);
            // (drag too, not only click: a click-only area stops counting as held once the
            // pointer moves, so `hold_and_move` never saw a knob or button being dragged)
            let resp = ui.interact(r, ui.scope_id().with(("knob", i)), Sense::click_and_drag());
            d.spots.push((c, r, resp.is_pointer_button_down_on()));
            self.draw_knob(&d.painter, p(x, y), 49.0 * s, self.knob_rot[i], c, resp.hovered(), hot(c, self));
            if resp.clicked() {
                d.clicked = Some(c);
            }
            clip_menu(&resp, c, &mut d.clip);
        }
    }

    /// The eight round buttons, with their right-click menu.
    fn draw_round_buttons(&mut self, ui: &mut egui::Ui, d: &mut Drawing) {
        let (s, origin, now) = (d.s, d.origin, d.now);
        let p = |x: f32, y: f32| origin + Vec2::new(x * s, y * s);
        let rr = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(p(x0, y0), p(x1, y1));
        let hot = |c: Control, me: &CtnextApp| -> bool { me.pressed.contains(&c) || me.flash.get(&c).is_some_and(|t| now - t < 0.18) };
        // round buttons
        let round_sub = ["Tab", "⇧", "Ctrl", "Alt", "⌘", "␣", "Del", "⌫"];
        for (i, sub) in round_sub.iter().enumerate() {
            let x = 82.0 + i as f32 * 119.0;
            let y = 546.0;
            let c = Control::Round(i as u8);
            let r = rr(x - 40.0, y - 40.0, x + 40.0, y + 40.0);
            let resp = ui.interact(r, ui.scope_id().with(("round", i)), Sense::click_and_drag());
            d.spots.push((c, r, resp.is_pointer_button_down_on()));
            let led = c32(self.led_color(i));
            let fill = if hot(c, self) { led.linear_multiply(0.55) } else { Color32::from_rgb(16, 16, 18) };
            d.painter.circle(p(x, y), 38.0 * s, fill, Stroke::new(2.0 * s, Color32::from_rgb(52, 52, 58)));
            d.painter.text(
                p(x, y),
                egui::Align2::CENTER_CENTER,
                format!("{}", i + 1),
                FontId::proportional(26.0 * s),
                if led == Color32::BLACK { Color32::GRAY } else { led },
            );
            if self.model().has_lower_half() {
                // (the keys they are in keyboard mode, which the Keyboard button turns on)
                d.painter.text(p(x, 611.0), egui::Align2::CENTER_CENTER, *sub, FontId::proportional(22.0 * s), Color32::from_rgb(210, 210, 215));
            }
            self.outline(&d.painter, r, 40.0 * s, c, resp.hovered(), false);
            if resp.clicked() {
                d.clicked = Some(c);
            }
            if resp.double_clicked() {
                d.jump = Some(c);
            }
            // right-click: link a page straight away (as the original), or copy/paste
            let pages: Vec<String> = self.prof().pages.iter().map(|p| p.name.clone()).collect();
            let profiles: Vec<String> = self.cfg.profiles.iter().map(|p| p.name.clone()).collect();
            let knobs: Vec<String> =
                if self.prof().knob_pages.is_empty() { Vec::new() } else { self.prof().knob_pages().iter().map(|p| p.name.clone()).collect() };
            resp.context_menu(|ui| {
                ui.menu_button(t!("Link page"), |ui| {
                    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        for (n, name) in pages.iter().enumerate() {
                            if ui.button(format!("{}  {name}", n + 1)).clicked() {
                                d.link = Some((i, Action::GotoPage { page: n }, name.clone()));
                                ui.close();
                            }
                        }
                    });
                });
                // (no own knob pages: the knobs go with the key page, nothing to link; grey)
                ui.add_enabled_ui(!knobs.is_empty(), |ui| {
                    ui.menu_button(t!("Link knob page"), |ui| {
                        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                            for (n, name) in knobs.iter().enumerate() {
                                if ui.button(name).clicked() {
                                    d.link = Some((i, Action::GotoKnobPage { page: n }, name.clone()));
                                    ui.close();
                                }
                            }
                        });
                    })
                    .response
                    .on_disabled_hover_text(t!("In this profile the knobs go with the key page: there are no knob pages of their own"));
                });
                ui.menu_button(t!("Link profile"), |ui| {
                    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        for name in &profiles {
                            if ui.button(name).clicked() {
                                d.link = Some((i, Action::GotoProfile { name: name.clone() }, name.clone()));
                                ui.close();
                            }
                        }
                    });
                });
                if ui.button(t!("Link \"Back\"")).clicked() {
                    d.link = Some((i, Action::Back, t!("Back").into()));
                    ui.close();
                }
                if ui.button(t!("Unlink (lamp off)")).clicked() {
                    d.link = Some((i, Action::None, String::new()));
                    ui.close();
                }
                ui.separator();
                clipboard::menu_items(ui, c, &mut d.clip);
            });
        }
    }

    /// The twelve square buttons.
    fn draw_square_buttons(&mut self, ui: &mut egui::Ui, d: &mut Drawing) {
        let (s, origin, now) = (d.s, d.origin, d.now);
        let p = |x: f32, y: f32| origin + Vec2::new(x * s, y * s);
        let rr = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(p(x0, y0), p(x1, y1));
        let hot = |c: Control, me: &CtnextApp| -> bool { me.pressed.contains(&c) || me.flash.get(&c).is_some_and(|t| now - t < 0.18) };
        // square buttons: left block then right block, row by row
        let cols_l = [(36.0, 142.0), (158.0, 265.0)];
        let cols_r = [(735.0, 841.0), (857.0, 964.0)];
        let rows = [(644.0, 750.0), (765.0, 871.0), (888.0, 994.0)];
        for i in 0..12usize {
            let block = if i < 6 { cols_l } else { cols_r };
            let j = i % 6;
            let (x0, x1) = block[j % 2];
            let (y0, y1) = rows[j / 2];
            let c = Control::Square(i as u8);
            let r = rr(x0, y0, x1, y1);
            let resp = ui.interact(r, ui.scope_id().with(("sq", i)), Sense::click_and_drag());
            d.spots.push((c, r, resp.is_pointer_button_down_on()));
            let fill = if hot(c, self) { accent().linear_multiply(0.5) } else { Color32::from_rgb(17, 17, 19) };
            d.painter.rect(r, CornerRadius::same((10.0 * s) as u8), fill, Stroke::new(2.0 * s, Color32::from_rgb(44, 44, 50)), StrokeKind::Inside);
            let label = &self.prof().square[i].label;
            let label =
                if label.is_empty() { crate::i18n::tr(protocol::SQUARE_NAMES[i]).to_string() } else { label.replace('◀', "←").replace('▶', "→") };
            let color = if i >= 6 && i != 10 { Color32::from_rgb(200, 160, 255) } else { Color32::from_rgb(225, 225, 230) };
            d.painter.text(r.center(), egui::Align2::CENTER_CENTER, label, FontId::proportional(24.0 * s), color);
            self.outline(&d.painter, r, 10.0 * s, c, resp.hovered(), false);
            if resp.clicked() {
                d.clicked = Some(c);
            }
            if resp.double_clicked() {
                d.jump = Some(c);
            }
            clip_menu(&resp, c, &mut d.clip);
        }
    }

    /// The wheel with its screen.
    fn draw_wheel(&mut self, ui: &mut egui::Ui, d: &mut Drawing) {
        let (s, origin, now) = (d.s, d.origin, d.now);
        let p = |x: f32, y: f32| origin + Vec2::new(x * s, y * s);
        let rr = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(p(x0, y0), p(x1, y1));
        let hot = |c: Control, me: &CtnextApp| -> bool { me.pressed.contains(&c) || me.flash.get(&c).is_some_and(|t| now - t < 0.18) };
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        // wheel
        let wc = (500.0, 822.0);
        let wr = rr(wc.0 - 176.0, wc.1 - 176.0, wc.0 + 176.0, wc.1 + 176.0);
        let resp = ui.interact(wr, ui.scope_id().with("wheel"), Sense::click());
        let c = Control::Wheel;
        d.painter.circle(p(wc.0, wc.1), 174.0 * s, Color32::from_rgb(12, 12, 14), Stroke::new(3.0 * s, Color32::from_rgb(60, 60, 66)));
        // ridges that turn with the wheel
        for k in 0..72 {
            let a = k as f32 / 72.0 * std::f32::consts::TAU + self.knob_rot[6] * 0.05;
            let dir = Vec2::new(a.cos(), a.sin());
            let c0 = p(wc.0, wc.1);
            d.painter.line_segment([c0 + dir * 150.0 * s, c0 + dir * 168.0 * s], Stroke::new(1.5 * s, Color32::from_rgb(40, 40, 46)));
        }
        d.painter.circle_filled(p(wc.0, wc.1), 122.0 * s, Color32::BLACK);
        if let Some(w) = self.textures.get("wheel") {
            d.painter.image(w[0].id(), rr(wc.0 - 112.0, wc.1 - 112.0, wc.0 + 112.0, wc.1 + 112.0), uv, Color32::WHITE);
        }
        d.painter.circle_stroke(p(wc.0, wc.1), 122.0 * s, Stroke::new(2.0 * s, Color32::from_rgb(34, 34, 40)));
        if hot(c, self) || resp.hovered() || self.selected == Some(c) {
            let col = if self.selected == Some(c) { accent() } else { Color32::from_white_alpha(90) };
            d.painter.circle_stroke(p(wc.0, wc.1), 176.0 * s, Stroke::new(3.0, col));
        }
        if resp.clicked() {
            d.clicked = Some(c);
            // edit what the wheel shows now: its wheel page, or the plain wheel
            self.wheel_edit = self.engine.live.lk().wheel_page;
        }

        clip_menu(&resp, c, &mut d.clip);
    }

    /// Drag a key, knob or button onto another of its kind. On an empty one it
    /// moves; on one in use CTnext asks: swap or overwrite.
    fn hold_and_move(&mut self, ui: &egui::Ui, painter: &egui::Painter, spots: &[(Control, Rect, bool)], now: f64) {
        let pointer = ui.ctx().pointer_interact_pos();
        if self.moving.is_none() {
            let Some((c, _, _)) = spots.iter().find(|(_, _, down)| *down) else { return };
            // pressed on it and moved a little: that is dragging it
            let origin = ui.input(|i| i.pointer.press_origin());
            let moved = origin.zip(pointer).is_some_and(|(o, p)| o.distance(p) >= 8.0);
            if moved && !self.control_is_empty(*c) {
                self.moving = Some(*c);
                self.selected = Some(*c);
            }
            return;
        }
        let Some(from) = self.moving else { return };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let target = pointer.and_then(|p| spots.iter().find(|(c, r, _)| r.contains(p) && same_kind(*c, from) && *c != from)).map(|(c, r, _)| (*c, *r));
        // where it comes from, where it would go, and what is being carried
        if let Some((_, r)) = spots.iter().find(|(c, _, _)| *c == from).map(|(c, r, _)| (*c, *r)) {
            painter.rect_stroke(r, CornerRadius::same(10), Stroke::new(2.0, Color32::from_white_alpha(120)), StrokeKind::Outside);
            if let Some(p) = pointer {
                painter.rect_filled(Rect::from_center_size(p, r.size() * 0.8), CornerRadius::same(10), accent().linear_multiply(0.35));
            }
        }
        if let Some((_, r)) = target {
            painter.rect_stroke(r, CornerRadius::same(10), Stroke::new(3.0, accent()), StrokeKind::Outside);
        }
        if ui.input(|i| i.pointer.any_released()) || !ui.input(|i| i.pointer.any_down()) {
            self.moving = None;
            if let Some((to, _)) = target {
                let here = self.dest();
                if self.control_is_empty(to) {
                    self.move_control(&here, from, to, false, now);
                } else {
                    self.move_ask = Some((from, to, here));
                }
            }
        } else {
            ui.ctx().request_repaint();
        }
    }

    /// What a button does when that is going somewhere (a page, a profile, back), so a
    /// double-click in the drawing can go there too; nothing for other actions.
    fn navigation_of(&self, c: Control) -> Option<Action> {
        let p = self.prof();
        let a = match c {
            Control::Key(i) => p.pages.get(self.page)?.keys.get(i as usize)?.action.clone(),
            Control::Round(i) => p.round.get(i as usize)?.action.clone(),
            Control::Square(i) => p.square.get(i as usize)?.action.clone(),
            _ => return None,
        };
        navigation_in(&a)
    }

    /// Nothing set on it: no name, no picture, no action (also no Fn action).
    /// Empties a key, knob or button: no name, picture or action, black (as the
    /// Inspector's "Clear everything"); a block becomes one key again. ⌘Z undoes it.
    pub(super) fn clear_control(&mut self, c: Control, now: f64) {
        let (pi, pg, bank) = (self.profile, self.page, self.knob_bank());
        let p = &mut self.cfg.profiles[pi];
        let done = match c {
            Control::Key(i) => p.pages.get_mut(pg).and_then(|x| x.keys.get_mut(i as usize)).map(|k| *k = KeyBinding::default()).is_some(),
            Control::Round(i) => p.round.get_mut(i as usize).map(|k| *k = KeyBinding::default()).is_some(),
            Control::Square(i) => p.square.get_mut(i as usize).map(|k| *k = KeyBinding::default()).is_some(),
            Control::Knob(i) => p.knob_pages_mut().get_mut(bank).and_then(|x| x.knobs.get_mut(i as usize)).map(|k| *k = KnobBinding::default()).is_some(),
            // the wheel holds its pages too: emptied in the Inspector
            Control::Wheel | Control::Unknown(_) => false,
        };
        if done {
            self.changed(now);
            self.log(t!("{p0} deleted (⌘Z brings it back)", p0 = c.name()));
        }
    }

    fn control_is_empty(&self, c: Control) -> bool {
        let p = self.prof();
        let key = binding_is_empty;
        match c {
            Control::Key(i) => p.pages.get(self.page).and_then(|pg| pg.keys.get(i as usize)).is_none_or(key),
            Control::Round(i) => p.round.get(i as usize).is_none_or(key),
            Control::Square(i) => p.square.get(i as usize).is_none_or(key),
            Control::Knob(i) => p
                .knob_pages()
                .get(self.knob_bank())
                .and_then(|pg| pg.knobs.get(i as usize))
                .is_none_or(|k| k.label.is_empty() && k.icon.is_empty() && k.left == Action::None && k.right == Action::None && k.press == Action::None),
            _ => false,
        }
    }

    /// Moves what is on `from` to `to` in the place `d`: swapping them, or overwriting `to`
    /// (then `from` is left empty). Not done when the settings changed since `d`.
    pub(super) fn move_control(&mut self, d: &clipboard::Dest, from: Control, to: Control, swap: bool, now: f64) {
        if !self.dest_ok(d) {
            return self.log(t!("Not moved: the profiles or pages changed meanwhile; drag it again"));
        }
        let (pi, pg, bank) = (d.profile, d.page, d.bank);
        fn shift<T: Clone + Default>(v: &mut [T], a: usize, b: usize, swap: bool, empty: T) {
            if a >= v.len() || b >= v.len() {
                return;
            }
            if swap {
                v.swap(a, b);
            } else {
                v[b] = v[a].clone();
                v[a] = empty;
            }
        }
        let p = &mut self.cfg.profiles[pi];
        match (from, to) {
            (Control::Key(a), Control::Key(b)) => {
                let Some(page) = p.pages.get_mut(pg) else { return };
                // an empty key keeps the page's colour
                let empty = KeyBinding { color: page.keys[a as usize].color, ..Default::default() };
                shift(&mut page.keys, a as usize, b as usize, swap, empty);
            }
            (Control::Knob(a), Control::Knob(b)) => {
                let Some(page) = p.knob_pages_mut().get_mut(bank) else { return };
                shift(&mut page.knobs, a as usize, b as usize, swap, KnobBinding::default());
            }
            (Control::Round(a), Control::Round(b)) => shift(&mut p.round, a as usize, b as usize, swap, KeyBinding::default()),
            (Control::Square(a), Control::Square(b)) => shift(&mut p.square, a as usize, b as usize, swap, KeyBinding::default()),
            _ => return,
        }
        self.selected = Some(to);
        self.changed(now);
    }

    /// "There is something there already": swap, overwrite or leave it.
    pub(super) fn move_question(&mut self, ctx: &egui::Context, now: f64) {
        let Some((from, to, here)) = self.move_ask.clone() else { return };
        // another page or profile on screen (or anything changed): the question is off
        if !clipboard::still_here(&here, &self.dest()) {
            self.move_ask = None;
            return self.log(t!("Not moved: the page, profile or settings changed meanwhile; drag it again"));
        }
        let mut answer: Option<Option<bool>> = None;
        egui::Window::new(t!("There is already something there")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(
            ctx,
            |ui| {
                ui.label(t!("{p0} is in use. Swap the two, or put {p1} there (and leave its old place empty)?", p0 = to.name(), p1 = from.name()));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(t!("Swap")).clicked() {
                        answer = Some(Some(true));
                    }
                    if ui.button(t!("Overwrite")).clicked() {
                        answer = Some(Some(false));
                    }
                    if ui.button(t!("Cancel")).clicked() {
                        answer = Some(None);
                    }
                });
            },
        );
        if let Some(a) = answer {
            self.move_ask = None;
            if let Some(swap) = a {
                self.move_control(&here, from, to, swap, now);
            }
        }
    }

    pub(super) fn outline(&self, painter: &egui::Painter, r: Rect, radius: f32, c: Control, hovered: bool, hot: bool) {
        let radius = CornerRadius::same(radius.min(120.0) as u8);
        if self.selected == Some(c) {
            painter.rect_stroke(r, radius, Stroke::new(3.0, accent()), StrokeKind::Outside);
        } else if hot {
            painter.rect_stroke(r, radius, Stroke::new(3.0, Color32::WHITE), StrokeKind::Outside);
        } else if hovered {
            painter.rect_stroke(r, radius, Stroke::new(1.5, Color32::from_white_alpha(110)), StrokeKind::Outside);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_knob(&self, painter: &egui::Painter, c: Pos2, r: f32, rot: f32, ctl: Control, hovered: bool, hot: bool) {
        painter.circle(c, r, Color32::from_rgb(14, 14, 16), Stroke::new(2.0, Color32::from_rgb(56, 56, 62)));
        painter.circle_filled(c, r * 0.82, Color32::from_rgb(24, 24, 27));
        let a = rot * 0.25 - std::f32::consts::FRAC_PI_2;
        let d = Vec2::new(a.cos(), a.sin());
        painter.line_segment([c + d * r * 0.45, c + d * r * 0.75], Stroke::new(3.0, Color32::from_rgb(170, 170, 178)));
        if self.selected == Some(ctl) {
            painter.circle_stroke(c, r + 3.0, Stroke::new(3.0, accent()));
        } else if hot {
            painter.circle_stroke(c, r + 3.0, Stroke::new(3.0, Color32::WHITE));
        } else if hovered {
            painter.circle_stroke(c, r + 3.0, Stroke::new(1.5, Color32::from_white_alpha(110)));
        }
    }
}

/// Going to a page, a profile or back: safe to do from the drawing (nothing reaches the Mac).
/// Where an action goes on the console, for a double-click: the action itself, or the
/// last place a macro goes (a Lightroom workspace button switches Lightroom's module,
/// then goes to its page: only the page). None when it goes nowhere.
pub(super) fn navigation_in(a: &Action) -> Option<Action> {
    match a {
        Action::Sequence { steps } => steps.iter().rev().find(|s| is_navigation(s)).cloned(),
        // a page shown while held (the Fn page): to that page, to fill it in
        Action::HoldPage { page } => Some(Action::GotoPage { page: *page }),
        // (for the Mac only it shows no page)
        Action::MacFn { page: Some(page), to } if to.console() => Some(Action::GotoPage { page: *page }),
        a => is_navigation(a).then(|| a.clone()),
    }
}

pub(super) fn is_navigation(a: &Action) -> bool {
    matches!(
        a,
        Action::GotoPage { .. }
            | Action::NextPage
            | Action::PrevPage
            | Action::GotoKnobPage { .. }
            | Action::GotoWheelPage { .. }
            | Action::WheelHome
            | Action::GotoProfile { .. }
            | Action::MainProfile
            | Action::Back
    )
}

/// A key or button with nothing on it: no name, no picture, no action, no Fn action.
pub(super) fn binding_is_empty(k: &KeyBinding) -> bool {
    k.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A double-click only goes somewhere: never a shortcut or text to the Mac.
    #[test]
    fn a_double_click_only_goes_to_pages() {
        assert!(is_navigation(&Action::GotoPage { page: 2 }));
        assert!(is_navigation(&Action::GotoProfile { name: "Foto".into() }));
        assert!(!is_navigation(&Action::Shortcut { keys: "cmd+q".into() }));
        assert!(!is_navigation(&Action::Text { text: "x".into() }));
        // a workspace button of an imported Lightroom profile: its page, not Lightroom
        let workspace = Action::Sequence { steps: vec![Action::Lightroom { parameter: "LibraryGrid".into(), direction: 0 }, Action::GotoPage { page: 5 }] };
        assert_eq!(navigation_in(&workspace), Some(Action::GotoPage { page: 5 }));
        assert_eq!(navigation_in(&Action::MacFn { page: Some(4), to: crate::config::FnTo::Both }), Some(Action::GotoPage { page: 4 }), "the Fn page");
        assert_eq!(navigation_in(&Action::MacFn { page: None, to: crate::config::FnTo::Both }), None);
        let keys = Action::Sequence { steps: vec![Action::Shortcut { keys: "cmd+q".into() }] };
        assert_eq!(navigation_in(&keys), None);
    }

    /// A button with only an Fn action is in use: dragging onto it asks first.
    #[test]
    fn an_fn_action_alone_is_not_empty() {
        assert!(binding_is_empty(&KeyBinding::default()));
        let fn_only = KeyBinding { fn_action: Action::Mute, ..Default::default() };
        assert!(!binding_is_empty(&fn_only));
    }
}
