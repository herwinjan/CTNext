//! What the edit window shows: the top with the picture and the name, and the tabs Action, Appearance and More with their fields.
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit)

use super::*;

// ---- what the window shows ----
impl Inspector {
    pub(super) fn build(&mut self, s: Option<&Shown>) {
        let mtm = self.mtm;
        self.target.ivars().slots.borrow_mut().clear();
        self.style_buttons.clear();
        self.swatches.clear();
        self.preview = None;
        self.name = None;
        self.states_row = None;
        let selected_tab = self.target.ivars().tab.get().min(2);
        let Some(s) = s else {
            let v = vstack(mtm, &[note(mtm, t!("Choose a key, knob or button in the drawing."), 320.0).v()], 8.0);
            self.window.setContentView(Some(&pad(mtm, &v)));
            return;
        };

        let (top, preview, name) = self.top_part(s);

        let appearance = self.appearance_page(s);

        // Action: a sentence, "When I press: …", then what it needs
        let action = match &s.act {
            Some(info) => {
                *self.target.ivars().action.borrow_mut() = info.actions.iter().map(|(w, _, a)| (*w, a.clone())).collect();
                self.action_page(info)
            }
            None => label(mtm, &s.action).v(),
        };

        let page_edited = s.wheel.as_ref().is_some_and(|wi| wi.edit.is_some());
        let more = self.more_page(s, page_edited);
        let tgt: &AnyObject = &self.target;

        // the bar on top switches between them, as in Pages and Keynote
        // what it does first: that is what you come to set most
        let labels = [t!("Action"), t!("Appearance"), t!("More")].map(ns);
        let refs: Vec<&objc2_foundation::NSString> = labels.iter().map(|l| &**l).collect();
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        let bar = unsafe {
            NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
                &objc2_foundation::NSArray::from_slice(&refs),
                objc2_app_kit::NSSegmentSwitchTracking::SelectOne,
                Some(tgt),
                Some(sel!(changed:)),
                mtm,
            )
        };
        bar.setTag(self.target.slot(Slot::Tabs));
        bar.setSelectedSegment(selected_tab as isize);
        let holder = NSView::new(mtm);
        let pages = vec![action, appearance, more];
        hold(&holder, &pages[selected_tab]);
        *self.target.ivars().pages.borrow_mut() = pages;
        *self.target.ivars().holder.borrow_mut() = Some(holder.clone());
        bar.setSegmentDistribution(objc2_app_kit::NSSegmentDistribution::FillEqually);
        let mut parts = vec![top];
        // a key with several states: which one the tabs below are about, and one more or
        // one less
        if let Some((shown, count)) = s.states {
            let labels: Vec<_> = (1..=count).map(|n| ns(&n.to_string())).collect();
            let refs: Vec<&objc2_foundation::NSString> = labels.iter().map(|l| &**l).collect();
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            let states = unsafe {
                NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
                    &objc2_foundation::NSArray::from_slice(&refs),
                    objc2_app_kit::NSSegmentSwitchTracking::SelectOne,
                    Some(tgt),
                    Some(sel!(changed:)),
                    mtm,
                )
            };
            states.setTag(self.target.slot(Slot::State));
            states.setSelectedSegment(shown.min(count.saturating_sub(1)) as isize);
            let add = self.button("+", Edit::AddState);
            let full = count >= crate::config::MAX_STATES;
            add.setEnabled(!full);
            let most = t!("A key has at most {max} states.", max = crate::config::MAX_STATES);
            add.setToolTip(Some(&ns(if full { &most } else { t!("Add a state after the last") })));
            let remove = self.button("−", Edit::RemoveState);
            remove.setToolTip(Some(&ns(t!("Remove the state shown"))));
            let row = hstack(mtm, &[label(mtm, t!("State:")).v(), states.v(), add.v(), remove.v()]);
            let next = t!("Each press does what the state shown does, then goes to the next.");
            let why = if full { format!("{next} {most}") } else { next.to_string() };
            parts.push(vstack(mtm, &[row.clone(), note(mtm, &why, 320.0).v()], 6.0));
            self.states_row = Some(row);
        }
        parts.push(bar.v());
        parts.push(holder.v());
        let all = vstack(mtm, &parts, 16.0);
        bar.leadingAnchor().constraintEqualToAnchor(&all.leadingAnchor()).setActive(true);
        bar.trailingAnchor().constraintEqualToAnchor(&all.trailingAnchor()).setActive(true);
        self.window.setContentView(Some(&scrolling(mtm, &pad_full(mtm, &all))));
        self.preview = Some(preview);
        self.name = Some(name);
    }

    /// On top: the control as it looks, and its name (with the picture and the name field,
    /// which the window keeps to update them).
    pub(super) fn top_part(&mut self, s: &Shown) -> (Retained<NSView>, Retained<NSImageView>, Retained<NSTextField>) {
        let mtm = self.mtm;
        let tgt: &AnyObject = &self.target;
        // on top: the control as it looks, and its name
        let preview = NSImageView::new(mtm);
        if let Some(p) = &s.preview {
            let shaped = if s.kind == Kind::Wheel { crate::render::round_screen(p) } else { clear_corners(p) };
            preview.setImage(image(&shaped, 120.0).as_deref());
        }
        preview.widthAnchor().constraintEqualToConstant(120.0).setActive(true);
        preview.heightAnchor().constraintEqualToConstant(120.0).setActive(true);
        let title = label(mtm, &s.title);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(NSFont::systemFontSize() + 2.0)));
        let name = NSTextField::textFieldWithString(&ns(&s.name), mtm);
        name.setPlaceholderString(Some(&ns(t!("Name"))));
        name.setTag(self.target.slot(Slot::Name));
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            name.setTarget(Some(tgt));
            name.setAction(Some(sel!(changed:)));
        }
        // each letter typed: see text_changed
        // SAFETY: the delegate is this window's Target, which implements controlTextDidChange: and outlives the field (delegates are not retained).
        unsafe {
            let _: () = msg_send![&name, setDelegate: &*self.target];
        }
        name.widthAnchor().constraintGreaterThanOrEqualToConstant(200.0).setActive(true);
        let mut side_views = vec![title.v(), note(mtm, &s.subtitle, 240.0).v(), name.v()];
        if let Some(why) = &s.problem {
            let warn = note(mtm, &format!("⚠ {why}"), 240.0);
            warn.setTextColor(Some(&NSColor::systemOrangeColor()));
            side_views.push(warn.v());
        }
        if s.kind == Kind::TouchKey {
            side_views.push(note(mtm, t!("Two lines: ⌥↩ starts the second."), 240.0).v());
        }
        let side = vstack(mtm, &side_views, 6.0);
        (hstack(mtm, &[preview.v(), side]), preview, name)
    }

    /// The Appearance tab: style, the wheel's pages, colour, icon and what else shows.
    pub(super) fn appearance_page(&mut self, s: &Shown) -> Retained<NSView> {
        let mtm = self.mtm;
        let tgt: &AnyObject = &self.target;
        // Appearance
        let mut rows: Vec<Vec<Retained<NSView>>> = Vec::new();
        let mut tall = Vec::new();
        let mut style_block: Option<Retained<NSView>> = None;
        if s.kind == Kind::TouchKey {
            let mut buttons = Vec::new();
            for (i, style) in KeyStyle::ALL.iter().enumerate() {
                // as the Appearance choice in System Settings: the picture, its name under
                // it, a ring around the one chosen; no button frame
                let b = self.button(style.name(), Edit::Style(*style));
                b.setBordered(false);
                b.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageAbove);
                b.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
                if let Some(c) = s.styles.get(i) {
                    b.setImage(image(&style_picture(c, *style == s.style, accent_color()), 60.0).as_deref());
                }
                b.widthAnchor().constraintEqualToConstant(68.0).setActive(true);
                buttons.push(b);
            }
            let row = hstack(mtm, &buttons.iter().map(|b| b.v()).collect::<Vec<_>>());
            self.style_buttons = buttons;
            // above the form, the whole width for the five
            let heading = label(mtm, t!("Style"));
            heading.setFont(Some(&NSFont::boldSystemFontOfSize(NSFont::systemFontSize())));
            // a black key: its styles and accents show in grey (see render::seen_color)
            style_block = Some(if s.color == [0, 0, 0] && !s.page_color {
                let why = note(mtm, t!("This key is black: the styles and accents show it in grey. Choose a colour below for your own."), 420.0);
                vstack(mtm, &[heading.v(), row, why.v()], 8.0)
            } else {
                vstack(mtm, &[heading.v(), row], 8.0)
            });
            // all of them; one that needs a plug-in is grey on a key without one
            let accents: Vec<Accent> = Accent::ALL.to_vec();
            let names: Vec<String> = accents.iter().map(|a| a.name().to_string()).collect();
            let chosen = accents.iter().position(|a| *a == s.accent).unwrap_or(0);
            let menu = self.popup(&names, chosen, Slot::Accent(accents.clone()), 220.0);
            if let Some(m) = menu.menu() {
                m.setAutoenablesItems(false);
            }
            for (i, a) in accents.iter().enumerate() {
                if a.needs_plugin()
                    && !s.plugin
                    && let Some(item) = menu.itemAtIndex(i as isize)
                {
                    item.setEnabled(false);
                }
            }
            rows.push(vec![label(mtm, t!("Accent:")).v(), menu.v()]);
            if !s.plugin {
                rows.push(vec![empty(mtm), note(mtm, t!("A plug-in's value as a bar, or lighting up when on: for a key with a plug-in action."), 300.0).v()]);
            }
            // a plug-in's value or a meter of the Mac: how it shows, its graph, and when
            // the key turns red (grey on a key that shows no number)
            if let Some(v) = s.value {
                let shows = v.source != ValueSource::None;
                let looks: Vec<ValueLook> = ValueLook::ALL.to_vec();
                let names: Vec<String> = looks.iter().map(|l| l.name().to_string()).collect();
                let chosen = looks.iter().position(|l| *l == v.look).unwrap_or(0);
                let menu = self.popup(&names, chosen, Slot::ValueLook(looks.clone()), 260.0);
                menu.setEnabled(shows);
                // a meter draws itself (bar, detail): only with or without a graph
                if v.source == ValueSource::Meter
                    && let Some(m) = menu.menu()
                {
                    m.setAutoenablesItems(false);
                    for (i, l) in looks.iter().enumerate() {
                        if !matches!(l, ValueLook::Auto | ValueLook::Graph)
                            && let Some(item) = m.itemAtIndex(i as isize)
                        {
                            item.setEnabled(false);
                        }
                    }
                }
                rows.push(vec![label(mtm, t!("Value:")).v(), menu.v()]);
                let spans: Vec<GraphSpan> = GraphSpan::ALL.to_vec();
                let span_names: Vec<String> = spans.iter().map(|g| g.name().to_string()).collect();
                let span_chosen = spans.iter().position(|g| *g == v.span).unwrap_or(0);
                let span = self.popup(&span_names, span_chosen, Slot::GraphSpan(spans), 260.0);
                span.setEnabled(shows && v.look == ValueLook::Graph);
                rows.push(vec![label(mtm, t!("Graph of:")).v(), span.v()]);
                let target = &self.target;
                let limit = |value: Option<f64>, above: bool| {
                    let field = NSTextField::textFieldWithString(&ns(&value.map(limit_text).unwrap_or_default()), mtm);
                    field.setTag(target.slot(Slot::Warn(above)));
                    // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                    unsafe {
                        field.setTarget(Some(tgt));
                        field.setAction(Some(sel!(changed:)));
                    }
                    if let Some(cell) = field.cell() {
                        cell.setSendsActionOnEndEditing(true);
                    }
                    field.setPlaceholderString(Some(&ns(t!("none"))));
                    field.setEnabled(shows);
                    field.widthAnchor().constraintEqualToConstant(80.0).setActive(true);
                    field
                };
                let above = limit(v.warn.above, true);
                let below = limit(v.warn.below, false);
                rows.push(vec![label(mtm, t!("Red above:")).v(), hstack(mtm, &[above.v(), label(mtm, t!("below:")).v(), below.v()])]);
                tall.push(rows.len());
                let why = match v.source {
                    ValueSource::None => t!("For a key with a plug-in action that shows a value, or a meter of the Mac."),
                    ValueSource::Meter => t!("The key turns red while the meter is above or below this (in %, the processor above 90, say). Empty: never."),
                    ValueSource::Plugin => {
                        t!("The key turns red while the plug-in's number is above or below this (carbon monoxide above 50, a battery below 20). Empty: never.")
                    }
                };
                rows.push(vec![empty(mtm), note(mtm, why, 300.0).v()]);
            }
        }
        // the wheel: which of its pages, and that page's settings
        let page_edited = s.wheel.as_ref().is_some_and(|wi| wi.edit.is_some());
        if let Some(wi) = &s.wheel {
            let mut lines = vec![t!("Plain wheel").to_string()];
            lines.extend(wi.pages.iter().cloned());
            lines.push(t!("New wheel page…").to_string());
            let chosen = wi.edit.map(|i| i + 1).unwrap_or(0);
            let pick = self.popup(&lines, chosen, Slot::WheelPick(wi.pages.len()), 260.0);
            // at the most wheel pages there can be: no new one (a profile with more could
            // be exported but not imported again)
            let full = wi.pages.len() >= crate::config::MAX_PAGES;
            if full
                && let Some(m) = pick.menu()
                && let Some(item) = m.itemAtIndex(lines.len() as isize - 1)
            {
                m.setAutoenablesItems(false);
                item.setEnabled(false);
            }
            rows.push(vec![label(mtm, t!("Wheel:")).v(), pick.v()]);
            if !wi.swipe.is_empty() {
                tall.push(rows.len());
                rows.push(vec![empty(mtm), note(mtm, &wi.swipe, 300.0).v()]);
            }
            if let Some(name) = &wi.default_page {
                tall.push(rows.len());
                rows.push(vec![empty(mtm), note(mtm, &t!("By default \"{p0}\" is on the wheel.", p0 = name), 300.0).v()]);
                rows.push(vec![empty(mtm), self.button(t!("Make the plain wheel the default again"), Edit::WheelPlainDefault).v()]);
            }
            if page_edited {
                rows.push(vec![label(mtm, t!("Layout:")).v(), self.popup(&wi.layouts, wi.layout, Slot::WheelLayout, 260.0).v()]);
                if let Some(which) = wi.colour {
                    let wheels = [t!("Global"), t!("Shadows"), t!("Midtones"), t!("Highlights")].map(str::to_string);
                    rows.push(vec![label(mtm, t!("Colour wheel:")).v(), self.popup(&wheels, which, Slot::WheelColour, 260.0).v()]);
                    tall.push(rows.len());
                    rows.push(vec![
                        empty(mtm),
                        note(mtm, t!("Slide a finger over the wheel's screen and this colour wheel of Final Cut Pro is pushed the same way. Turning and pressing the wheel do what you set below."), 300.0).v(),
                    ]);
                }
                let mut ring: Vec<Retained<NSView>> = Vec::new();
                for c in PALETTE {
                    let b = self.button("", Edit::WheelRing(Some(c)));
                    b.setBordered(false);
                    b.setImage(image(&dot(c, c == wi.ring), 22.0).as_deref());
                    b.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageOnly);
                    ring.push(b.v());
                }
                tall.push(rows.len());
                rows.push(vec![label(mtm, t!("Ring:")).v(), hstack(mtm, &ring)]);
                rows.push(vec![
                    empty(mtm),
                    self.check(t!("As set in Settings"), wi.ring == [0, 0, 0], |on| Edit::WheelRing(if on { None } else { Some(PALETTE[0]) })).v(),
                ]);
                rows.push(vec![
                    label(mtm, t!("Tapping:")).v(),
                    self.check(t!("Tap the wheel: go to the next wheel page"), wi.tap_next, Edit::WheelTapNext).v(),
                ]);
                tall.push(rows.len());
                let why = if wi.swipe.is_empty() {
                    t!("A tap then no longer picks anything on this page.")
                } else {
                    t!("A tap then no longer picks anything on this page. Swiping does not need it.")
                };
                rows.push(vec![empty(mtm), note(mtm, why, 300.0).v()]);
                let tgt: &AnyObject = &self.target;
                let places = [
                    t!("Always: default for this profile").to_string(),
                    t!("With page \"{page_name}\"", page_name = wi.key_page),
                    t!("Only through a button (action \"Go to wheel page\")").to_string(),
                ];
                let mut radios: Vec<Retained<NSView>> = Vec::new();
                for (n, title) in places.iter().enumerate() {
                    // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                    let r = unsafe { NSButton::radioButtonWithTitle_target_action(&ns(title), Some(tgt), Some(sel!(changed:)), mtm) };
                    r.setTag(self.target.slot(Slot::WheelPlace(n)));
                    r.setState(if n == wi.place { 1 } else { 0 });
                    radios.push(r.v());
                }
                if wi.others > 0 {
                    radios.push(note(mtm, &t!("Also with {others} other page(s).", others = wi.others), 300.0).v());
                }
                tall.push(rows.len());
                rows.push(vec![label(mtm, t!("On the wheel:")).v(), vstack(mtm, &radios, 6.0)]);
                let copy = self.button(t!("Copy"), Edit::WheelCopy);
                copy.setEnabled(!full);
                rows.push(vec![empty(mtm), hstack(mtm, &[copy.v(), self.button(t!("Delete…"), Edit::WheelDeleteAsk).v()])]);
                if full {
                    rows.push(vec![empty(mtm), note(mtm, &t!("At most {p0} wheel pages.", p0 = crate::config::MAX_PAGES), 300.0).v()]);
                }
            }
        }
        // colour: the swatches, your own, or the page's
        let mut swatches: Vec<Retained<NSView>> = Vec::new();
        for c in PALETTE {
            let dot = dot(c, c == s.color && !s.page_color);
            let b = self.button("", Edit::Color(c));
            b.setBordered(false);
            b.setImage(image(&dot, 22.0).as_deref());
            b.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageOnly);
            swatches.push(b.v());
            self.swatches.push((b, c));
        }
        let well = NSColorWell::new(mtm);
        let ns_color = NSColor::colorWithSRGBRed_green_blue_alpha(s.color[0] as f64 / 255.0, s.color[1] as f64 / 255.0, s.color[2] as f64 / 255.0, 1.0);
        well.setColor(&ns_color);
        well.setTag(self.target.slot(Slot::Well));
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            well.setTarget(Some(tgt));
            well.setAction(Some(sel!(changed:)));
        }
        well.widthAnchor().constraintEqualToConstant(44.0).setActive(true);
        swatches.push(well.v());
        let color_label = if s.kind == Kind::Button { t!("Lamp:") } else { t!("Colour:") };
        if !page_edited {
            tall.push(rows.len());
            rows.push(vec![label(mtm, color_label).v(), hstack(mtm, &swatches)]);
        }
        if s.kind == Kind::TouchKey {
            rows.push(vec![empty(mtm), self.check(t!("In the page's colour"), s.page_color, Edit::PageColor).v()]);
        }
        if s.kind != Kind::Button && !page_edited {
            let mut icon_row: Vec<Retained<NSView>> = Vec::new();
            if let Some(img) = crate::icons::load(&s.icon) {
                let c = Canvas { w: img.w, h: img.h, rgba: img.px.clone() };
                let v = NSImageView::new(mtm);
                v.setImage(image(&c, 28.0).as_deref());
                v.widthAnchor().constraintEqualToConstant(28.0).setActive(true);
                icon_row.push(v.v());
            }
            // one menu: a symbol, an app's icon, a picture of your own, or none
            let menu = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(130.0, 26.0)), true);
            for item in [t!("Choose"), t!("Symbol…"), t!("App…"), t!("Picture…"), t!("None")] {
                menu.addItemWithTitle(&ns(item));
            }
            if s.icon.is_empty()
                && let Some(none) = menu.itemAtIndex(4)
            {
                none.setEnabled(false);
            }
            if let Some(m) = menu.menu() {
                m.setAutoenablesItems(false);
            }
            menu.setTag(self.target.slot(Slot::IconMenu));
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            unsafe {
                menu.setTarget(Some(tgt));
                menu.setAction(Some(sel!(changed:)));
            }
            // a cover takes the icon's place: nothing to choose then
            menu.setEnabled(!s.cover);
            icon_row.push(menu.v());
            tall.push(rows.len());
            rows.push(vec![label(mtm, t!("Icon:")).v(), hstack(mtm, &icon_row)]);
            if s.cover {
                rows.push(vec![empty(mtm), note(mtm, t!("The cover takes the icon's place."), 300.0).v()]);
            }
        }
        if let Some((own, automatic)) = &s.hint {
            let field = NSTextField::textFieldWithString(&ns(own), mtm);
            field.setTag(self.target.slot(Slot::Hint));
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            unsafe {
                field.setTarget(Some(tgt));
                field.setAction(Some(sel!(changed:)));
            }
            if let Some(cell) = field.cell() {
                cell.setSendsActionOnEndEditing(true);
            }
            // the automatic text is shown grey while the field is empty; said to be
            // automatic, since grey text looks typed but can't be edited (GitHub #5)
            let automatic = automatic.replace('\n', "  ");
            if !automatic.is_empty() {
                field.setPlaceholderString(Some(&ns(&t!("Automatic: {p0}", p0 = automatic))));
            }
            field.widthAnchor().constraintEqualToConstant(220.0).setActive(true);
            // puts the automatic text in for real, to change from there (it then no
            // longer follows the knob's actions); nothing to take with own text or none
            let take = self.button(t!("Use"), Edit::Hint(automatic.clone()));
            take.setEnabled(own.trim().is_empty() && !automatic.is_empty());
            take.setToolTip(Some(&ns(t!("Puts the automatic text in the field, to change it"))));
            rows.push(vec![label(mtm, t!("Small text:")).v(), hstack(mtm, &[field.v(), take.v()])]);
            tall.push(rows.len());
            rows.push(vec![
                empty(mtm),
                note(mtm, t!("Under the name on the console. Empty: CTnext shows what the knob does (when that is switched on in Settings)."), 300.0).v(),
            ]);
        }
        // a touch key's letters on its tile (GitHub #7: "Schwarz/Weiß" should be SW)
        if let Some((own, automatic)) = &s.letters {
            let field = NSTextField::textFieldWithString(&ns(own), mtm);
            field.setTag(self.target.slot(Slot::Letters));
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            unsafe {
                field.setTarget(Some(tgt));
                field.setAction(Some(sel!(changed:)));
            }
            if let Some(cell) = field.cell() {
                cell.setSendsActionOnEndEditing(true);
            }
            if !automatic.is_empty() {
                field.setPlaceholderString(Some(&ns(&t!("Automatic: {p0}", p0 = automatic))));
            }
            field.widthAnchor().constraintEqualToConstant(150.0).setActive(true);
            rows.push(vec![label(mtm, t!("Letters:")).v(), field.v()]);
            tall.push(rows.len());
            rows.push(vec![
                empty(mtm),
                note(mtm, t!("Up to three letters on a tile above the name, for a key without a picture. Empty: from the name (when letter tiles are on in Settings)."), 300.0).v(),
            ]);
        }
        if s.kind == Kind::TouchKey {
            let (w, h, maxw, maxh, fit) = s.block;
            let n = |max: u8| (1..=max.max(1)).map(|i| i.to_string()).collect::<Vec<_>>();
            let size = hstack(
                mtm,
                &[
                    self.popup(&n(maxw), (w.clamp(1, maxw.max(1)) - 1) as usize, Slot::Size(true), 60.0).v(),
                    label(mtm, t!("wide ×")).v(),
                    self.popup(&n(maxh), (h.clamp(1, maxh.max(1)) - 1) as usize, Slot::Size(false), 60.0).v(),
                    label(mtm, t!("high")).v(),
                ],
            );
            rows.push(vec![label(mtm, t!("Size in keys:")).v(), size]);
            // only a plug-in brings a picture (a cover) to fit: grey without one
            let whole = self.check(t!("Picture whole (black edges)"), fit, Edit::Fit);
            whole.setEnabled(s.plugin);
            rows.push(vec![empty(mtm), whole.v()]);
        }
        match style_block {
            Some(styles) => vstack(mtm, &[styles, form(mtm, rows, &tall)], 16.0),
            None => form(mtm, rows, &tall),
        }
    }

    /// The More tab: what is seldom needed.
    pub(super) fn more_page(&mut self, s: &Shown, page_edited: bool) -> Retained<NSView> {
        let mtm = self.mtm;
        // More: what is seldom needed
        let mut more_rows = Vec::new();
        let mut more_tall = Vec::new();
        if matches!(s.kind, Kind::TouchKey | Kind::Knob) || (s.kind == Kind::Wheel && !page_edited) {
            more_rows.push(vec![label(mtm, t!("Icon:")).v(), self.check(t!("Draw a symbol in the text's colour"), s.tint, Edit::Tint).v()]);
        }
        if let Some(standard) = &s.standard {
            more_tall.push(more_rows.len());
            more_rows.push(vec![
                label(mtm, t!("Standard:")).v(),
                vstack(
                    mtm,
                    &[
                        self.button(&t!("↺ Restore standard ({p0})", p0 = standard), Edit::RestoreStandard).v(),
                        note(mtm, t!("Sets this button back to what it did originally. Its text and color stay as they are."), 300.0).v(),
                    ],
                    6.0,
                ),
            ]);
        }
        if matches!(s.kind, Kind::TouchKey | Kind::Button) && s.act.is_some() {
            // (a round or square button shows no picture to tell its state by: grey)
            let key = s.kind == Kind::TouchKey;
            let two = self.check(t!("Several states"), s.states.is_some(), Edit::SeveralStates);
            two.setEnabled(key);
            let why = if key {
                t!("Each state has its own name, picture and action; a press goes to the next. Add or remove states with + and − at the top.")
            } else {
                t!("Only for touch keys: they show which state they are in.")
            };
            more_tall.push(more_rows.len());
            more_rows.push(vec![label(mtm, t!("States:")).v(), vstack(mtm, &[two.v(), note(mtm, why, 300.0).v()], 6.0)]);
        }
        if s.kind != Kind::Wheel {
            more_tall.push(more_rows.len());
            more_rows.push(vec![
                label(mtm, t!("Reset:")).v(),
                vstack(
                    mtm,
                    &[
                        self.button(t!("Clear everything"), Edit::Clear).v(),
                        note(mtm, t!("No text, picture or action any more, and black. Undo (⌘Z) brings it back."), 300.0).v(),
                    ],
                    6.0,
                ),
            ]);
        }
        if more_rows.is_empty() {
            more_rows.push(vec![empty(mtm), note(mtm, t!("Nothing more to set here."), 300.0).v()]);
        }
        form(mtm, more_rows, &more_tall)
    }

    pub(super) fn field(&self, f: Field) -> isize {
        self.target.slot(Slot::Field(self.path.get(), f))
    }

    /// A text field for a setting (sent when done typing: Return or leaving it).
    pub(super) fn text_field(&self, value: &str, f: Field, width: f64, hint: &str) -> Retained<NSTextField> {
        let tgt: &AnyObject = &self.target;
        let t = NSTextField::textFieldWithString(&ns(value), self.mtm);
        t.setTag(self.field(f));
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            t.setTarget(Some(tgt));
            t.setAction(Some(sel!(changed:)));
        }
        if let Some(cell) = t.cell() {
            cell.setSendsActionOnEndEditing(true);
        }
        if !hint.is_empty() {
            t.setPlaceholderString(Some(&ns(hint)));
        }
        t.widthAnchor().constraintEqualToConstant(width).setActive(true);
        t
    }

    /// A list for a setting: a pop-up, or for a long list a field to type in with the list
    /// under it (`labels` shown, the field's values kept in it).
    pub(super) fn list_field(&self, labels: &[String], chosen: Option<usize>, f: Field, width: f64) -> Retained<NSView> {
        let tgt: &AnyObject = &self.target;
        if labels.len() > 15 {
            // long: a button with the choice; it opens a sheet to search in
            let title = chosen.and_then(|i| labels.get(i)).cloned().unwrap_or_else(|| t!("Choose…").to_string());
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(&format!("{title}  🔍")), Some(tgt), Some(sel!(changed:)), self.mtm) };
            b.setTag(self.target.slot(Slot::Search(self.path.get(), f, labels.to_vec())));
            b.setAlignment(objc2_app_kit::NSTextAlignment::Left);
            if let Some(cell) = b.cell() {
                cell.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
            }
            b.setToolTip(Some(&ns(t!("Click to search"))));
            b.widthAnchor().constraintEqualToConstant(width).setActive(true);
            return b.v();
        }
        let p = self.popup(labels, chosen.unwrap_or(0), Slot::Field(self.path.get(), f), width);
        if chosen.is_none() {
            p.selectItemAtIndex(-1);
        }
        p.v()
    }

    /// The Action tab: what it does, as a sentence with what it needs under it. A macro:
    /// its steps, each the same way, one after the other.
    pub(super) fn action_page(&self, info: &ActionInfo) -> Retained<NSView> {
        let mtm = self.mtm;
        let w = 235.0;
        let mut rows: Vec<Vec<Retained<NSView>>> = Vec::new();
        let mut tall = Vec::new();
        for (n, (which, heading, a)) in info.actions.iter().enumerate() {
            let which = *which;
            // an area's or slider's actions (which 10 and up) sit under its heading;
            // a little room before a knob's action, or before an area
            let in_item = which >= 10;
            if n > 0 && (!in_item || info.names.contains_key(&which)) {
                rows.push(vec![empty(mtm), label(mtm, "").v()]);
            }
            self.path.set((which, None));
            // an area or slider: its heading with its name, and moving it
            let item = info.names.get(&which);
            if let Some((j, title, name)) = item {
                let tgt: &AnyObject = &self.target;
                let t = NSTextField::textFieldWithString(&ns(name), mtm);
                t.setTag(self.target.slot(Slot::ItemName(*j)));
                // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                unsafe {
                    t.setTarget(Some(tgt));
                    t.setAction(Some(sel!(changed:)));
                }
                if let Some(cell) = t.cell() {
                    cell.setSendsActionOnEndEditing(true);
                }
                t.widthAnchor().constraintEqualToConstant(w).setActive(true);
                let mut line = vec![t.v()];
                if !info.lightroom.is_empty() {
                    let lr =
                        NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(150.0, 26.0)), true);
                    lr.addItemWithTitle(&ns(t!("Lightroom…")));
                    for (_, name) in &info.lightroom {
                        lr.addItemWithTitle(&ns(name));
                    }
                    lr.setTag(self.target.slot(Slot::ItemLightroom(*j, info.lightroom.clone())));
                    // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                    unsafe {
                        lr.setTarget(Some(tgt));
                        lr.setAction(Some(sel!(changed:)));
                    }
                    lr.setToolTip(Some(&ns(t!("Fill in a Lightroom slider: turning changes it, its name too"))));
                    line.push(lr.v());
                }
                if let Some((j, n)) = info.item_tools.get(&which) {
                    let (j, n) = (*j, *n);
                    for (title, op, on) in [("↑", ItemOp::Up(j), j > 0), ("↓", ItemOp::Down(j), j + 1 < n), ("✕", ItemOp::Remove(j), true)] {
                        let b = self.button(title, Edit::ItemOp(op));
                        b.setEnabled(on);
                        line.push(b.v());
                    }
                }
                let name_label = label(mtm, title);
                name_label.setFont(Some(&NSFont::boldSystemFontOfSize(NSFont::systemFontSize())));
                rows.push(vec![name_label.v(), hstack(mtm, &line)]);
            }
            let heading_label = label(mtm, heading);
            // bold: a knob's own actions, not those under an area's heading
            if info.actions.len() > 1 && !in_item {
                heading_label.setFont(Some(&NSFont::boldSystemFontOfSize(NSFont::systemFontSize())));
            }
            let fn_note = |rows: &mut Vec<Vec<Retained<NSView>>>, tall: &mut Vec<usize>| {
                if which == 3 {
                    tall.push(rows.len());
                    rows.push(vec![
                        empty(mtm),
                        note(
                            mtm,
                            t!(
                                "What this button does while you hold an Fn button of the console. \"Nothing\": the Mac's Fn combination, like Fn+arrow = Home."
                            ),
                            w,
                        )
                        .v(),
                    ]);
                }
            };
            match a {
                Action::Sequence { steps } => {
                    rows.push(vec![heading_label.v(), self.kind_menu(info, a, w).v()]);
                    fn_note(&mut rows, &mut tall);
                    tall.push(rows.len());
                    rows.push(vec![empty(mtm), note(mtm, t!("These actions run one after the other."), w).v()]);
                    for (i, step) in steps.iter().enumerate() {
                        self.path.set((which, Some(i)));
                        let mut tools = vec![self.kind_menu(info, step, 150.0).v()];
                        let small = |title: &str, op: StepOp, on: bool| {
                            let b = self.step_button(title, op);
                            b.setEnabled(on);
                            b.v()
                        };
                        tools.push(small("↑", StepOp::Up(i), i > 0));
                        tools.push(small("↓", StepOp::Down(i), i + 1 < steps.len()));
                        tools.push(small("✕", StepOp::Remove(i), true));
                        rows.push(vec![label(mtm, &t!("Step {p0}:", p0 = i + 1)).v(), hstack(mtm, &tools)]);
                        self.fields(info, step, &mut rows, &mut tall, w);
                    }
                    self.path.set((which, None));
                    rows.push(vec![empty(mtm), self.step_button(t!("+ Another step"), StepOp::Add).v()]);
                }
                _ => {
                    rows.push(vec![heading_label.v(), self.kind_menu(info, a, w).v()]);
                    fn_note(&mut rows, &mut tall);
                    self.fields(info, a, &mut rows, &mut tall, w);
                }
            }
            // try it, and (not a macro yet) make it one
            if *a != Action::None {
                // Final Cut Pro and DaVinci Resolve take it only while they are in front, and
                // from this window CTnext is: Try brings the app there first; while it does
                // not run, Try can do nothing (rule 13a)
                let app = crate::actions::front_needed(a);
                // (Premiere Pro's: only through its plug-in, so only while that is connected;
                // those of its Color mode go by key and pointer, with Premiere in front)
                let not_running = app.is_some_and(|app| !info.running.contains(&app))
                    || matches!(a, Action::Premiere { .. }) && app.is_none() && crate::premiere_link::connected().is_none();
                let try_it = self.button(t!("▶ Try"), Edit::Test(which));
                try_it.setEnabled(!not_running);
                let mut buttons = vec![try_it.v()];
                if !matches!(a, Action::Sequence { .. }) {
                    buttons.push(self.step_button(t!("+ Then do something else"), StepOp::Then).v());
                }
                rows.push(vec![empty(mtm), hstack(mtm, &buttons)]);
                // (for Premiere Pro the link's state is said above)
                if not_running && app.is_some() {
                    rows.push(vec![empty(mtm), note(mtm, t!("Try needs that app to be running: open it first."), w).v()]);
                } else if app.is_some() {
                    rows.push(vec![empty(mtm), note(mtm, t!("Try brings that app to the front first."), w).v()]);
                }
            }
        }
        if let Some(add) = &info.add_item {
            rows.push(vec![empty(mtm), self.button(add, Edit::ItemOp(ItemOp::Add)).v()]);
        }
        form(mtm, rows, &tall)
    }

    pub(super) fn step_button(&self, title: &str, op: StepOp) -> Retained<NSButton> {
        let tgt: &AnyObject = &self.target;
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(tgt), Some(sel!(changed:)), self.mtm) };
        b.setTag(self.target.slot(Slot::Step(self.path.get().0, op)));
        b
    }

    /// The menu of actions, with the groups' names as headers (in a step: no macro in it).
    pub(super) fn kind_menu(&self, info: &ActionInfo, a: &Action, w: f64) -> Retained<NSPopUpButton> {
        let in_step = self.path.get().1.is_some();
        // (an action done with Fn held is no key's own: nothing of it shows on the key)
        let with_fn = matches!(self.path.get().0, 3..=6);
        // (no new macro in a step; a step that is one says so, greyed: see below)
        let nested = in_step && matches!(a, Action::Sequence { .. });
        let lines: Vec<&(Pick, String)> = info.menu.iter().filter(|(p, _)| !(in_step && !nested && *p == Pick::Kind(19))).collect();
        let picks: Vec<Pick> = lines.iter().map(|(p, _)| p.clone()).collect();
        let labels: Vec<String> = lines.iter().map(|(_, l)| l.clone()).collect();
        let current = lines
            .iter()
            .position(|(p, _)| match (p, a) {
                (Pick::Plugin(id), Action::Plugin { plugin, .. }) => id == plugin,
                (Pick::Kind(k), _) => *k == a.kind_index() && !(matches!(a, Action::Plugin { plugin, .. } if !plugin.is_empty())),
                _ => false,
            })
            .unwrap_or(0);
        let menu = self.popup(&labels, current, Slot::Kind(self.path.get(), picks), w);
        if let Some(m) = menu.menu() {
            m.setAutoenablesItems(false);
        }
        for (i, (p, _)) in lines.iter().enumerate() {
            let Some(item) = menu.itemAtIndex(i as isize) else { continue };
            if *p == Pick::Header || (in_step && *p == Pick::Kind(19)) {
                item.setEnabled(false);
            }
            // (shows on a touch key's screen: nothing to see on a knob, a button or in a macro)
            // (a knob shows the clock or a meter beside it, on the side screen)
            let beside_knob = info.knob && !in_step && *p == Pick::Kind(Action::Info { what: String::new() }.kind_index());
            if (info.not_a_key || in_step || with_fn) && !(beside_knob && !with_fn) && matches!(p, Pick::Kind(k) if crate::config::TOUCH_KEY_ONLY.contains(k)) {
                item.setEnabled(false);
                item.setToolTip(Some(&ns(t!("Only on a touch key: it shows on the key's screen"))));
            }
            // (lasts as long as the button is held: a touch key, a knob or a macro has no "held")
            if (!info.button || in_step || with_fn) && matches!(p, Pick::Kind(k) if crate::config::BUTTON_ONLY.contains(k)) {
                item.setEnabled(false);
                item.setToolTip(Some(&ns(t!("Only on a round or square button: it lasts as long as you hold it"))));
            }
        }
        menu
    }

    /// What an action needs, as rows (for the action, or a step: see `path`).
    pub(super) fn fields(&self, info: &ActionInfo, a: &Action, rows: &mut Vec<Vec<Retained<NSView>>>, tall: &mut Vec<usize>, w: f64) {
        let mtm = self.mtm;
        macro_rules! add {
            ($name:expr, $v:expr) => {{
                let v = $v;
                rows.push(vec![label(mtm, $name).v(), v])
            }};
        }
        let numbers = |which, v: i64, hint: &str| self.text_field(&v.to_string(), Field::Int(which), 70.0, hint).v();
        // a word of explanation where it helps
        let explain = match a {
            Action::HoldKey { .. } => {
                Some(t!("As long as you hold the button, this key is held down: also for your keyboard and mouse (Alt+click, for example)."))
            }
            Action::Mouse { .. } => {
                Some(t!("With dragging you move a healing spot, for example: turn the wheel and the mouse button stays held until you stop."))
            }
            Action::Info { .. } => Some(t!("The key keeps showing this up to date (touch keys only).")),
            Action::PlaySound { .. } => Some(t!("A sound file (as .mp3, .m4a, .wav or .aiff). Pressed again while it plays, it stops.")),
            Action::Timer => Some(t!("A tap starts or pauses it; holding the key a moment sets it back to zero (touch keys only).")),
            Action::HoldPage { .. } => {
                Some(t!("While you hold the button, the console shows this page and its keys and knobs work; let go, and you are back."))
            }
            Action::MacFn { to: crate::config::FnTo::Mac, .. } if info.button && self.path.get().1.is_none() => {
                Some(t!("Only the Mac sees Fn held: the console shows no page, and keys and knobs do what they always do."))
            }
            Action::MacFn { to: crate::config::FnTo::Console, .. } if info.button && self.path.get().1.is_none() => {
                Some(t!("Only the console's Fn: its page and the Fn actions of keys and knobs; the Mac does not see Fn."))
            }
            Action::MacFn { .. } if info.button && self.path.get().1.is_none() => {
                Some(t!("While you hold Fn, the console can show a page of this profile: your meters, say. Let go, and you are back."))
            }
            Action::Lightroom { parameter, .. } if parameter.starts_with("QuickDevelop~") => {
                Some(t!("Quick Develop in the Library: it changes every selected photo, as Lightroom's own buttons do."))
            }
            Action::Clipboard => {
                Some(t!("A touch key shows the start of what you copied (not what an app marks as secret, such as a password); pressing pastes it."))
            }
            Action::SetVolume { .. } => Some(t!("Sets the Mac's volume to this level, for example when the volume knob is pressed.")),
            Action::GotoProfile { .. } => {
                Some(t!("Switches the console to that profile. With \"Follow the app in front\" on, it switches back as soon as you choose another app."))
            }
            Action::Back => Some(t!("Back to the profile and page from before the last switch on the console.")),
            Action::Media { command } if command == "pause" => Some(t!("Pauses what is playing, and Music, Spotify and Podcasts when they are open.")),
            Action::Media { command } if command == "hush" => Some(t!(
                "Pauses what plays (on the Mac and on the devices of plug-ins such as Bang & Olufsen) and lights the button; pressed again, exactly that plays again."
            )),
            Action::Unavailable { .. } => Some(t!("This original command is not available in CTnext yet.")),
            Action::FinalCutApply { .. } => Some(t!(
                "Applies an effect or a transition of Final Cut Pro to what is selected there, while Final Cut Pro is in front. Type its name as Final Cut's browser shows it. CTnext looks it up in the browser and double-clicks it, so the pointer jumps there and back."
            )),
            Action::Premiere { .. } => Some(t!(
                "Turns this setting of the clips selected in Premiere Pro's timeline, through CTnext's panel in Premiere (File → Connect Premiere Pro… installs it). Lumetri settings need Lumetri Color on the clip. A setting with keyframes is left alone for now. Step 0 puts the setting back."
            )),
            Action::Resolve { .. } => Some(t!(
                "Turns this colour control on DaVinci Resolve's Color page, while Resolve is in front and shows its colour wheels (Primaries). CTnext drags over the control's number as you would with the mouse: the pointer goes there while you turn and comes back afterwards. Step 0 puts the control back."
            )),
            Action::FinalCut { .. } => Some(t!(
                "Turns this control in Final Cut Pro's inspector, while Final Cut Pro is in front. For a colour control CTnext opens the Color inspector and chooses the clip's colour wheels or colour board itself, and adds them when the clip has none. Opacity, scale, rotation and position need the Video inspector to show. Step 0 puts the control back."
            )),
            _ => None,
        };
        if let Some(text) = explain {
            tall.push(rows.len());
            rows.push(vec![empty(mtm), note(mtm, text, w).v()]);
        }
        match a {
            Action::Shortcut { keys } => {
                let tgt: &AnyObject = &self.target;
                // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                let rec = unsafe { NSButton::buttonWithTitle_target_action(&ns(t!("Record")), Some(tgt), Some(sel!(changed:)), mtm) };
                rec.setTag(self.target.slot(Slot::Record(self.path.get())));
                // the keys used everywhere, one pick each
                let quick = &info.quick;
                let mut names = vec![t!("Common").to_string()];
                names.extend(quick.iter().map(|(l, _)| l.clone()));
                let mut keys_list = vec![String::new()];
                keys_list.extend(quick.iter().map(|(_, k)| k.clone()));
                let common =
                    NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(110.0, 26.0)), true);
                for n in &names {
                    common.addItemWithTitle(&ns(n));
                }
                common.setTag(self.field(Field::QuickKeys(keys_list)));
                // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                unsafe {
                    common.setTarget(Some(tgt));
                    common.setAction(Some(sel!(changed:)));
                }
                // (narrow enough to fit the panel: a wider row widens the tab, and the panel
                // jumps when switching tabs; the menu itself shows its lines in full)
                common.widthAnchor().constraintEqualToConstant(112.0).setActive(true);
                add!(t!("Keys:"), hstack(mtm, &[self.text_field(&crate::config::shortcut_signs(keys), Field::Keys, 104.0, "⇧⌘Z").v(), rec.v(), common.v()]));
            }
            Action::Text { text } => add!(t!("Text:"), self.text_field(text, Field::Text, w, "").v()),
            Action::OpenUrl { url } => add!(t!("Address:"), self.text_field(url, Field::Url, w, "https://…").v()),
            Action::AudioOutput { device } => {
                // "next" first, then the outputs there are now (and the chosen one, also when
                // it is not connected now)
                let mut values = vec![String::new()];
                let mut labels = vec![t!("The next one (round)").to_string()];
                for n in crate::audio_mac::output_names() {
                    values.push(n.clone());
                    labels.push(n);
                }
                if !values.contains(device) {
                    values.push(device.clone());
                    labels.push(t!("{p0} (not connected)", p0 = device));
                }
                let chosen = values.iter().position(|v| v == device);
                add!(t!("Output:"), self.list_field(&labels, chosen, Field::Choose(ChooseField::Output, values), w));
            }
            Action::PlaySound { path } => {
                let tgt: &AnyObject = &self.target;
                // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                let choose = unsafe { NSButton::buttonWithTitle_target_action(&ns(t!("Choose…")), Some(tgt), Some(sel!(changed:)), mtm) };
                choose.setTag(self.target.slot(Slot::ChooseFile(self.path.get())));
                add!(t!("Sound:"), hstack(mtm, &[self.text_field(path, Field::Path, 180.0, "~/…").v(), choose.v()]));
            }
            Action::OpenFile { path } => {
                let tgt: &AnyObject = &self.target;
                // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                let choose = unsafe { NSButton::buttonWithTitle_target_action(&ns(t!("Choose…")), Some(tgt), Some(sel!(changed:)), mtm) };
                choose.setTag(self.target.slot(Slot::ChooseFile(self.path.get())));
                add!(t!("File:"), hstack(mtm, &[self.text_field(path, Field::Path, 180.0, "~/…").v(), choose.v()]));
            }
            Action::Shell { command } => add!(t!("Command:"), self.text_field(command, Field::Command, w, "").v()),
            Action::OpenApp { name, front_only } => {
                let names: Vec<String> = info.apps.iter().map(|(n, _)| n.clone()).collect();
                let paths: Vec<String> = info.apps.iter().map(|(_, p)| p.clone()).collect();
                let chosen = paths.iter().position(|p| p == name).or_else(|| names.iter().position(|n| n == name));
                add!(t!("App:"), self.list_field(&names, chosen, Field::App(paths), w));
                let tgt: &AnyObject = &self.target;
                // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(t!("Only bring it to the front")), Some(tgt), Some(sel!(changed:)), mtm) };
                b.setTag(self.field(Field::FrontOnly));
                b.setState(if *front_only { 1 } else { 0 });
                b.setToolTip(Some(&ns(t!("When the app runs: no new window (as Finder opens one when it has none). When it does not run, it is opened."))));
                rows.push(vec![empty(mtm), b.v()]);
            }
            Action::Volume { step } | Action::Brightness { step } => add!(t!("Step:"), numbers(IntField::Step, *step as i64, "")),
            Action::SetVolume { level } => add!(t!("Level (0–100):"), numbers(IntField::Level, *level as i64, "")),
            Action::Wait { ms } => add!(t!("Seconds:"), self.text_field(&crate::config::seconds_text(*ms), Field::Int(IntField::Ms), 70.0, "").v()),
            Action::Scroll { dx, dy } => {
                add!(t!("Up/down:"), numbers(IntField::Dy, *dy as i64, ""));
                add!(t!("Sideways:"), numbers(IntField::Dx, *dx as i64, ""));
            }
            Action::Mouse { dx, dy, drag } => {
                add!(t!("Sideways:"), numbers(IntField::Dx, *dx as i64, ""));
                add!(t!("Down:"), numbers(IntField::Dy, *dy as i64, ""));
                let tgt: &AnyObject = &self.target;
                // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(t!("Drag (hold the mouse button)")), Some(tgt), Some(sel!(changed:)), mtm) };
                b.setTag(self.field(Field::Drag));
                b.setState(if *drag { 1 } else { 0 });
                rows.push(vec![empty(mtm), b.v()]);
            }
            // the Fn button: a page while it is held (not in a macro: there it is only tapped)
            Action::MacFn { page, to } if info.button && self.path.get().1.is_none() => {
                let names: Vec<String> = crate::config::FnTo::ALL.iter().map(|f| f.name().to_string()).collect();
                let values: Vec<String> = (0..crate::config::FnTo::ALL.len()).map(|i| i.to_string()).collect();
                let chosen = crate::config::FnTo::ALL.iter().position(|f| f == to);
                add!(t!("Works for:"), self.list_field(&names, chosen, Field::Choose(ChooseField::FnTo, values), w));
                let mut names = vec![t!("None").to_string()];
                names.extend(info.pages.iter().cloned());
                let mut values = vec![String::new()];
                values.extend((0..info.pages.len()).map(|i| i.to_string()));
                let chosen = page.filter(|p| *p < info.pages.len()).map_or(0, |p| p + 1);
                if to.console() {
                    add!(t!("Page meanwhile:"), self.list_field(&names, Some(chosen), Field::Choose(ChooseField::FnPage, values), w));
                } else {
                    // only the Mac's Fn: the console shows no page (rule 13a: greyed out)
                    let p = self.popup(&names, chosen, Slot::Tabs, w);
                    p.setEnabled(false);
                    add!(t!("Page meanwhile:"), p.v());
                }
            }
            Action::GotoPage { page } | Action::HoldPage { page } | Action::GotoKnobPage { page } | Action::GotoWheelPage { page } => {
                let (names, which) = match a {
                    Action::GotoPage { .. } | Action::HoldPage { .. } => (&info.pages, ChooseField::Page),
                    Action::GotoKnobPage { .. } => (&info.knob_pages, ChooseField::KnobPage),
                    _ => (&info.wheel_pages, ChooseField::WheelPage),
                };
                let values: Vec<String> = (0..names.len()).map(|i| i.to_string()).collect();
                let chosen = (*page < names.len()).then_some(*page);
                add!(t!("Page:"), self.list_field(names, chosen, Field::Choose(which, values), w));
            }
            Action::GotoProfile { name } => {
                let chosen = info.profiles.iter().position(|p| p == name);
                add!(t!("Profile:"), self.list_field(&info.profiles, chosen, Field::Choose(ChooseField::Profile, info.profiles.clone()), w));
            }
            Action::Media { command } | Action::System { function: command } | Action::HoldKey { key: command } | Action::Info { what: command } => {
                let (list, which): (Vec<(String, String)>, ChooseField) = match a {
                    Action::Media { .. } => {
                        (crate::config::MEDIA.iter().map(|(v, l)| (v.to_string(), crate::i18n::tr(l).to_string())).collect(), ChooseField::Media)
                    }
                    Action::System { .. } => {
                        (crate::config::SYSTEM.iter().map(|(v, l)| (v.to_string(), crate::i18n::tr(l).to_string())).collect(), ChooseField::System)
                    }
                    Action::HoldKey { .. } => (crate::actions::HOLD_KEYS.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect(), ChooseField::Hold),
                    // (processor and graphics together is the processor with its checkbox below)
                    _ => (
                        crate::config::INFO.iter().filter(|(v, _)| *v != "cpu_gpu").map(|(v, l)| (v.to_string(), crate::i18n::tr(l).to_string())).collect(),
                        ChooseField::Info,
                    ),
                };
                let values: Vec<String> = list.iter().map(|(v, _)| v.clone()).collect();
                let labels: Vec<String> = list.iter().map(|(_, l)| l.clone()).collect();
                let shown = if command == "cpu_gpu" { "cpu" } else { command.as_str() };
                let chosen = values.iter().position(|v| v == shown);
                add!(t!("Which:"), self.list_field(&labels, chosen, Field::Choose(which, values), w));
                if matches!(a, Action::Info { what } if what == "cpu" || what == "cpu_gpu") {
                    let tgt: &AnyObject = &self.target;
                    // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                    let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(t!("Also the graphics load (GPU)")), Some(tgt), Some(sel!(changed:)), mtm) };
                    b.setTag(self.field(Field::WithGpu));
                    b.setState(if command == "cpu_gpu" { 1 } else { 0 });
                    rows.push(vec![empty(mtm), b.v()]);
                }
            }
            Action::Click { button, with } => {
                let values: Vec<String> = crate::config::CLICKS.iter().map(|(v, _)| v.to_string()).collect();
                let labels: Vec<String> = crate::config::CLICKS.iter().map(|(_, l)| crate::i18n::tr(l).to_string()).collect();
                let chosen = values.iter().position(|v| v == button);
                add!(t!("Which:"), self.list_field(&labels, chosen, Field::Choose(ChooseField::Click, values), w));
                // nothing held, or one of the keys a button can hold
                let mut values = vec![String::new()];
                let mut labels = vec![t!("Nothing").to_string()];
                for (v, l) in crate::actions::HOLD_KEYS {
                    values.push(v.to_string());
                    labels.push(l.to_string());
                }
                let chosen = values.iter().position(|v| v == with);
                add!(t!("Holding:"), self.list_field(&labels, chosen, Field::Choose(ChooseField::ClickWith, values), w));
            }
            Action::FinalCutApply { what, name } => {
                let values = ["effect".to_string(), "transition".to_string()];
                let labels = [t!("Effect").to_string(), t!("Transition").to_string()];
                let chosen = values.iter().position(|v| v == what);
                add!(t!("Which:"), self.list_field(&labels, chosen, Field::Choose(ChooseField::FinalCutApply, values.to_vec()), w));
                add!(t!("Name:"), self.text_field(name, Field::Text, w, "Gaussian").v());
            }
            Action::FinalCut { control, step } => {
                let values: Vec<String> = crate::finalcut::CONTROLS.iter().map(|(v, _)| v.to_string()).collect();
                let labels: Vec<String> = crate::finalcut::CONTROLS.iter().map(|(_, l)| crate::i18n::tr(l).to_string()).collect();
                let chosen = values.iter().position(|v| v == control);
                add!(t!("Which:"), self.list_field(&labels, chosen, Field::Choose(ChooseField::FinalCut, values), w));
                // (adding a correction has no step)
                if !crate::finalcut::is_command(control) {
                    add!(t!("Step:"), numbers(IntField::Step, *step as i64, ""));
                }
                if control.starts_with("volume") {
                    tall.push(rows.len());
                    rows.push(vec![
                        empty(mtm),
                        note(mtm, t!("The volume of the selected clips, with Final Cut's own commands (Modify → Adjust Volume). \"Volume\" is for turning: 1 dB a step, step 0 back to 0 dB. The others are for a button."), w).v(),
                    ]);
                }
            }
            Action::Resolve { control, step } => {
                let values: Vec<String> = crate::resolve::CONTROLS.iter().map(|(v, _)| v.to_string()).collect();
                let labels: Vec<String> = crate::resolve::CONTROLS.iter().map(|(_, l)| crate::i18n::tr(l).to_string()).collect();
                let chosen = values.iter().position(|v| v == control);
                add!(t!("Which:"), self.list_field(&labels, chosen, Field::Choose(ChooseField::Resolve, values), w));
                add!(t!("Step:"), numbers(IntField::Step, *step as i64, ""));
            }
            Action::Premiere { control, step } => {
                let choices = crate::premiere_link::choices();
                let values: Vec<String> = choices.iter().map(|(v, _)| v.to_string()).collect();
                let labels: Vec<String> = choices.iter().map(|(_, l)| crate::i18n::tr(l).to_string()).collect();
                let chosen = values.iter().position(|v| v == control);
                add!(t!("Which:"), self.list_field(&labels, chosen, Field::Choose(ChooseField::Premiere, values), w));
                add!(t!("Step:"), numbers(IntField::Step, *step as i64, ""));
                if crate::premiere_link::colour_mode_key(control).is_some() {
                    // (these go by key and pointer, without the plug-in)
                    tall.push(rows.len());
                    rows.push(vec![
                        empty(mtm),
                        note(mtm, t!("A trial. Works only while Premiere Pro is in front and in its Color mode: CTnext holds the key Premiere has for this control and moves the pointer, as you would by hand. In Premiere's other modes the same key does something else (it can trim a clip): use these dials in Color mode only. Step 0 puts the control back."), w).v(),
                    ]);
                } else if crate::premiere_link::connected().is_none() {
                    // (without the plug-in in Premiere the action can do nothing: say what is missing)
                    tall.push(rows.len());
                    rows.push(vec![empty(mtm), note(mtm, &crate::premiere_link::status(), w).v()]);
                }
            }
            Action::Lightroom { parameter, direction } => {
                // the sliders and commands, and exporting with one of your presets
                let mut values: Vec<String> = Vec::new();
                let mut labels: Vec<String> = Vec::new();
                for (p, l) in crate::lightroom::PARAMETERS.iter().chain(crate::lightroom::COMMANDS.iter()) {
                    values.push(p.to_string());
                    labels.push(crate::i18n::tr(l).to_string());
                }
                for e in crate::lightroom::export_presets() {
                    values.push(format!("Export~{}", e.id));
                    labels.push(format!("📤 {} · {}", e.folder, e.title));
                }
                let presets = crate::lightroom::develop_presets();
                let no_presets = presets.is_empty();
                for p in presets {
                    values.push(format!("Preset~{}", p.id));
                    labels.push(format!("🎨 {} · {}", p.folder, p.name));
                }
                // a preset, export or filter from an imported profile that is not in the
                // list here still shows what it is, instead of an empty choice
                if !values.contains(parameter)
                    && let Some(label) = crate::lightroom::argument_label(parameter)
                {
                    values.push(parameter.clone());
                    labels.push(label);
                }
                let chosen = values.iter().position(|v| v == parameter);
                add!(t!("Slider or command:"), self.list_field(&labels, chosen, Field::LrParam(values), w));
                if !crate::lightroom::is_command(parameter) && !parameter.starts_with("Export~") {
                    let dirs = [t!("Decrease"), t!("Reset"), t!("Increase")].map(str::to_string);
                    add!(t!("What:"), self.list_field(&dirs, Some((direction.clamp(&-1, &1) + 1) as usize), Field::LrDirection, 160.0));
                }
                tall.push(rows.len());
                rows.push(vec![empty(mtm), note(mtm, t!("Only works in a profile for Lightroom Classic, while Lightroom is active."), w).v()]);
                if no_presets {
                    tall.push(rows.len());
                    rows.push(vec![
                        empty(mtm),
                        note(mtm, t!("Your develop presets appear in this list once Lightroom Classic has been running with CTnext's link."), w).v(),
                    ]);
                }
            }
            Action::Raycast { link, title, args } => {
                let list: Vec<(String, String, Vec<String>)> = info.rc_commands.iter().map(|(l, t, _, a)| (l.clone(), t.clone(), a.clone())).collect();
                let labels: Vec<String> = info.rc_commands.iter().map(|(_, _, shown, _)| shown.clone()).collect();
                let chosen = info.rc_commands.iter().position(|(l, _, _, _)| l == link);
                if labels.is_empty() {
                    add!(t!("Command:"), note(mtm, t!("No Raycast commands found."), w).v());
                } else {
                    add!(t!("Command:"), self.list_field(&labels, chosen, Field::RcCommand(list), w));
                }
                if chosen.is_none() && !title.is_empty() {
                    rows.push(vec![empty(mtm), note(mtm, title, w).v()]);
                }
                for (name, value) in args {
                    add!(&format!("{name}:"), self.text_field(value, Field::RcArg(name.clone()), w, "").v());
                }
            }
            Action::RaycastScript { path, title } => {
                let list: Vec<(String, String)> = info.rc_scripts.iter().map(|(p, t, _)| (p.clone(), t.clone())).collect();
                let labels: Vec<String> = info.rc_scripts.iter().map(|(_, _, shown)| shown.clone()).collect();
                let chosen = info.rc_scripts.iter().position(|(p, _, _)| p == path);
                if labels.is_empty() {
                    add!(t!("Script:"), note(mtm, t!("No Raycast scripts found."), w).v());
                } else {
                    add!(t!("Script:"), self.list_field(&labels, chosen, Field::RcScript(list), w));
                }
                if chosen.is_none() && !title.is_empty() {
                    rows.push(vec![empty(mtm), note(mtm, title, w).v()]);
                }
            }
            Action::Plugin { plugin, action, params, .. } => self.plugin_rows(info, plugin, action, params, rows, tall, w),
            Action::Sequence { steps } => {
                tall.push(rows.len());
                rows.push(vec![
                    empty(mtm),
                    note(
                        mtm,
                        &t!(
                            "A macro of {p0} steps. Unfold it to change them here: its steps take its place in this macro, which then does the same.",
                            p0 = steps.len()
                        ),
                        w,
                    )
                    .v(),
                ]);
                if let (_, Some(i)) = self.path.get() {
                    rows.push(vec![empty(mtm), self.step_button(t!("Unfold into this macro"), StepOp::Unfold(i)).v()]);
                }
            }
            _ => {}
        }
    }

    /// A plug-in's action and its settings.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn plugin_rows(
        &self,
        info: &ActionInfo,
        plugin: &str,
        action: &str,
        params: &BTreeMap<String, String>,
        rows: &mut Vec<Vec<Retained<NSView>>>,
        tall: &mut Vec<usize>,
        w: f64,
    ) {
        let mtm = self.mtm;
        let Some(m) = crate::plugins::manifest(plugin) else {
            tall.push(rows.len());
            rows.push(vec![empty(mtm), note(mtm, t!("This plug-in is not installed."), w).v()]);
            return;
        };
        // what it does first, then what shows something live on its key (said behind it)
        let ordered: Vec<&crate::plugins::ActionSpec> = m.actions.iter().filter(|a| !a.shows).chain(m.actions.iter().filter(|a| a.shows)).collect();
        let ids: Vec<String> = ordered.iter().map(|a| a.id.clone()).collect();
        let names: Vec<String> =
            ordered.iter().map(|a| if a.shows { format!("{}  ·  {}", m.tr(&a.name), t!("shows live")) } else { m.tr(&a.name).to_string() }).collect();
        let chosen = ids.iter().position(|i| i == action);
        rows.push(vec![label(mtm, t!("Does:")).v(), self.list_field(&names, chosen, Field::PluginAction(ids), w)]);
        let Some(spec) = m.action(action) else { return };
        if !spec.description.is_empty() {
            tall.push(rows.len());
            rows.push(vec![empty(mtm), note(mtm, m.tr(&spec.description), w).v()]);
        }
        if spec.shows {
            let what = if spec.picture {
                t!("This key shows it live: the plug-in keeps its value up to date, and a picture (a cover) takes the icon's place.")
            } else {
                t!("This key shows it live: the plug-in keeps its value up to date on the key.")
            };
            tall.push(rows.len());
            rows.push(vec![empty(mtm), note(mtm, what, w).v()]);
        }
        // what its lists depend on: the page's settings, the action's own, the settings above
        let mut context = info.page_plugins.get(plugin).cloned().unwrap_or_default();
        for s in &m.page_settings {
            if let Some(v) = params.get(&s.id).filter(|v| !v.is_empty()) {
                context.insert(s.id.clone(), v.clone());
            }
        }
        let setting = |p: &crate::plugins::Param, context: &BTreeMap<String, String>, page_default: bool, rows: &mut Vec<Vec<Retained<NSView>>>| {
            let value = params.get(&p.id).cloned().unwrap_or_default();
            let title = format!("{}:", m.tr(&p.name));
            let view: Retained<NSView> = match p.kind.as_str() {
                "number" | "text" => {
                    self.text_field(&value, Field::PluginParam(p.id.clone(), Vec::new(), Vec::new()), if p.kind == "number" { 70.0 } else { w }, "").v()
                }
                _ => {
                    let (mut values, mut labels): (Vec<String>, Vec<String>) = if p.choices.is_empty() {
                        p.options.iter().map(|o| (o.value.clone(), m.tr(&o.label).to_string())).unzip()
                    } else {
                        match crate::plugins::choices(plugin, &p.choices, context) {
                            crate::plugins::Choices::Ready(items) => items.into_iter().map(|c| (c.value, c.label)).unzip(),
                            crate::plugins::Choices::Loading => (Vec::new(), vec![t!("Loading…").to_string()]),
                            crate::plugins::Choices::Failed(e) => (Vec::new(), vec![e]),
                        }
                    };
                    if page_default {
                        values.insert(0, String::new());
                        labels.insert(0, t!("As set for the page").to_string());
                    }
                    if values.is_empty() {
                        // loading, or a problem: shown, nothing to pick
                        let p = self.popup(&labels, 0, Slot::Tabs, w);
                        p.setEnabled(false);
                        p.v()
                    } else {
                        let chosen = values.iter().position(|v| *v == value).or(page_default.then_some(0));
                        self.list_field(&labels.clone(), chosen, Field::PluginParam(p.id.clone(), values, labels), w)
                    }
                }
            };
            rows.push(vec![label(mtm, &title).v(), view]);
        };
        let mut above = context.clone();
        for p in &spec.params {
            setting(p, &above, false, rows);
            if let Some(v) = params.get(&p.id).filter(|v| !v.is_empty()) {
                above.insert(p.id.clone(), v.clone());
            }
        }
        let page = info.page_plugins.get(plugin).cloned().unwrap_or_default();
        for s in &m.page_settings {
            setting(s, &page, true, rows);
        }
    }
}

/// A limit as typed: whole numbers without ".0".
fn limit_text(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{}", v as i64) } else { format!("{v}") }
}
