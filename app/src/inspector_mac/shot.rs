//! Pictures of the edit window for checking it, with the self-checks of what a picture cannot show (ctnext --inspector-shot).
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit)

use super::*;

/// Draws a window into a PNG (for checking it).
pub(super) fn save_window(window: &NSWindow, path: &str) -> Result<(), String> {
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
    let content = window.contentView().ok_or("no content")?;
    content.layoutSubtreeIfNeeded();
    // SAFETY: read on the main thread; the content view's superview is the window's frame view, kept by the window.
    let frame_view = unsafe { content.superview() }.unwrap_or(content);
    frame_view.layoutSubtreeIfNeeded();
    frame_view.displayIfNeeded();
    let bounds = frame_view.bounds();
    let rep: Retained<NSBitmapImageRep> = frame_view.bitmapImageRepForCachingDisplayInRect(bounds).ok_or("no picture")?;
    frame_view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
    // SAFETY: a bitmap rep we just made and a valid properties dictionary.
    let data = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &objc2_foundation::NSDictionary::new()) }.ok_or("no PNG")?;
    if data.writeToFile_atomically(&ns(path), true) { Ok(()) } else { Err("writing failed".into()) }
}

/// `ctnext --inspector-shot <prefix>`: the Inspector with a touch key, drawn into PNGs
/// (the Appearance tab, and the symbol sheet).
/// Its self-checks (what a picture cannot show) end the run with an error when one is
/// wrong, so `test.sh` can run it.
pub fn inspector_shot(prefix: &str) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    // the self-checks that came out wrong
    let mut wrong: Vec<&str> = Vec::new();
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Accessory);
    crate::tray::dark_looks(mtm);
    let r = crate::render::Renderer::new();
    let look = |style| crate::render::Look { style, accent: Accent::Stripe, level: Some(0.6), on: Some(true) };
    let key = |style| r.key_styled("Plak", [150, 90, 255], false, "tabler:clipboard", true, &look(style));
    let shown = Shown {
        act: None,
        wheel: None,
        standard: None,
        problem: None,
        key: "demo".into(),
        kind: Kind::TouchKey,
        title: "Schermtoets 2".into(),
        subtitle: "op pagina \"Algemeen\"".into(),
        name: "Plak".into(),
        color: [150, 90, 255],
        page_color: false,
        icon: "tabler:clipboard".into(),
        tint: true,
        style: KeyStyle::Dark,
        accent: Accent::Stripe,
        value: Some(super::ValueInfo {
            look: crate::config::ValueLook::Graph,
            span: Default::default(),
            warn: crate::config::Warn { above: Some(50.0), below: None },
            source: super::ValueSource::Plugin,
        }),
        plugin: true,
        cover: false,
        block: (1, 1, 3, 3, false),
        action: "Sneltoets ⌘V".into(),
        preview: Some(key(KeyStyle::Dark)),
        styles: KeyStyle::ALL.iter().map(|s| key(*s)).collect(),
        hint: None,
        letters: Some((String::new(), "PL".into())),
        states: None,
    };
    // the plug-ins that come with CTnext, for the picture of a plug-in action (nothing on
    // disk tidied, nothing started)
    crate::plugins::init_demo(Default::default());
    let mut w = Inspector::new(mtm, Arc::new(Mutex::new(Vec::new())), || {});
    w.refresh(Some(shown.clone()));
    w.window.setContentSize(NSSize::new(WIDTH, 760.0));
    // Every tab fits the panel's width: one wider makes macOS widen the panel, and the
    // panel is put back against the main window: it jumps between the tabs.
    let mut wide: Vec<String> = Vec::new();
    let fits = |w: &Inspector, what: &str, wide: &mut Vec<String>| {
        for (tab, p) in w.target.ivars().pages.borrow().iter().enumerate() {
            let need = p.fittingSize().width;
            if need > ROOM + 0.5 {
                wide.push(format!("{what} tab {tab}: {need} > {ROOM}"));
            }
        }
    };
    fits(&w, "touch key", &mut wide);
    w.window.orderFrontRegardless();
    match w.save_picture(&format!("{prefix}.png")) {
        Ok(()) => println!("{prefix}.png"),
        Err(e) => eprintln!("{e}"),
    }
    // its Appearance tab (a plug-in's value: how it shows, and when red)
    {
        w.target.ivars().tab.set(1);
        w.refresh(None);
        w.refresh(Some(shown.clone()));
        let path = format!("{prefix}-look.png");
        if w.save_picture(&path).is_ok() {
            println!("{path}");
        }
        // choosing "Value with a graph" in its menu reaches the app as that choice
        fn popups(v: &NSView, out: &mut Vec<Retained<NSPopUpButton>>) {
            for s in v.subviews().iter() {
                if let Some(p) = s.downcast_ref::<NSPopUpButton>() {
                    out.push(p.retain());
                }
                popups(&s, out);
            }
        }
        let mut found = Vec::new();
        if let Some(page) = w.target.ivars().pages.borrow().get(1) {
            popups(page, &mut found);
        }
        let graph = crate::config::ValueLook::Graph.name();
        let menu = found.into_iter().find(|p| p.itemTitles().iter().any(|t| t.to_string() == graph));
        w.take_edits();
        if let Some(p) = &menu {
            p.selectItemWithTitle(&ns(graph));
            let control: &NSControl = p;
            // SAFETY: changed: is a method of this window's Target taking one control, as the menu itself calls it; the menu is alive (held here).
            let _: () = unsafe { msg_send![&*w.target, changed: control] };
        }
        let got: Vec<String> = w.take_edits().iter().map(|e| format!("{e:?}")).collect();
        println!("choosing a graph: {got:?}");
        if got != [format!("{:?}", Edit::ValueLook(crate::config::ValueLook::Graph))] {
            wrong.push("choosing a graph reaches the app");
        }
        w.target.ivars().tab.set(0);
        w.refresh(None);
        w.refresh(Some(shown.clone()));
    }
    // a key with several states, its third edited; and with as many as it can have (the
    // row with the states fits the panel too)
    {
        let mut three = shown.clone();
        three.key = "demo-three".into();
        three.name = "Unmute".into();
        three.states = Some((2, 3));
        w.refresh(Some(three));
        fits(&w, "key with three states", &mut wide);
        let path = format!("{prefix}-states.png");
        if w.save_picture(&path).is_ok() {
            println!("{path}");
        }
        let mut most = shown.clone();
        most.key = "demo-most".into();
        most.states = Some((0, crate::config::MAX_STATES));
        w.refresh(Some(most));
        fits(&w, "key with the most states", &mut wide);
        if let Some(row) = &w.states_row {
            let need = row.fittingSize().width;
            if need > ROOM + 0.5 {
                wide.push(format!("row of {} states: {need} > {ROOM}", crate::config::MAX_STATES));
            }
        } else {
            wrong.push("a key with several states shows a row to pick them");
        }
        // (the pictures after this one start from the plain key again)
        w.refresh(Some(shown.clone()));
    }
    // the Action tab: a shortcut, and going to a page
    let menu = vec![
        (Pick::Header, "TOETSEN EN MUIS".to_string()),
        (Pick::Kind(1), "⌘  Sneltoets".into()),
        (Pick::Kind(2), "✏  Tekst typen".into()),
        (Pick::Header, "CONSOLE".to_string()),
        (Pick::Kind(11), "#  Naar pagina".into()),
        (Pick::Header, "ANDERE".to_string()),
        (Pick::Kind(19), "⛓  Meerdere acties".into()),
        (Pick::Kind(20), "⏱  Wachten".into()),
    ];
    // a knob: turning left, right, pressing
    {
        let info = ActionInfo {
            actions: vec![
                (1, "Naar links draaien:".into(), Action::Volume { step: -2 }),
                (2, "Naar rechts draaien:".into(), Action::Volume { step: 2 }),
                (0, "Indrukken:".into(), Action::Mute),
            ],
            menu: vec![(Pick::Header, "MEDIA EN GELUID".to_string()), (Pick::Kind(6), "🔉  Volume".into()), (Pick::Kind(7), "🔇  Geluid aan/uit".into())],
            ..Default::default()
        };
        w.target.ivars().tab.set(0);
        let Some(mut k) = w.shown.clone() else { return };
        k.act = Some(info);
        k.kind = Kind::Knob;
        k.title = "Draaiknop 1".into();
        k.key = "demo-knob".into();
        k.hint = Some((String::new(), "● Shift+Z".into()));
        w.refresh(Some(k));
        fits(&w, "knob", &mut wide);
        let path = format!("{prefix}-knob.png");
        if w.save_picture(&path).is_ok() {
            println!("{path}");
        }
        // its Appearance tab, with the text under its name
        w.target.ivars().tab.set(1);
        let Some(k) = w.shown.clone() else { return };
        w.refresh(None);
        w.refresh(Some(k));
        let path = format!("{prefix}-knob-look.png");
        if w.save_picture(&path).is_ok() {
            println!("{path}");
        }
    }
    // a wheel page with four areas: Appearance, then Action
    {
        let wheel = WheelInfo {
            pages: vec!["Lightroom".into(), "Thuis".into()],
            edit: Some(1),
            layouts: ["Lijst met schuiven", "2 vakken", "3 vakken", "4 vakken (raster)", "4 vakken (kruis)", "Klok", "Tijd, datum en maan"]
                .map(String::from)
                .to_vec(),
            layout: 3,
            colour: None,
            ring: [0, 0, 0],
            tap_next: false,
            place: 1,
            key_page: "Theatre".into(),
            others: 0,
            default_page: None,
            swipe: "Scherm 3 van 3: veeg zijwaarts over het wielscherm voor het volgende of vorige.".into(),
        };
        let mut names = BTreeMap::new();
        names.insert(10, (0, "Linksboven:".to_string(), "Solar".to_string()));
        let info = ActionInfo {
            actions: vec![
                (10, "Bij tikken:".into(), Action::None),
                (11, "Naar links:".into(), Action::None),
                (12, "Naar rechts:".into(), Action::None),
                (1, "Naar links draaien:".into(), Action::Scroll { dx: 0, dy: 3 }),
                (2, "Naar rechts draaien:".into(), Action::Scroll { dx: 0, dy: -3 }),
            ],
            menu: vec![(Pick::Header, "TOETSEN EN MUIS".to_string()), (Pick::Kind(0), "∅  Niets".into()), (Pick::Kind(8), "↕  Scrollen".into())],
            names,
            ..Default::default()
        };
        let mut wheel_canvas = Canvas::new(240, 240, [0, 0, 0]);
        wheel_canvas.disc(120.0, 120.0, 100.0, [40, 40, 60]);
        let Some(mut k) = w.shown.clone() else { return };
        k.act = Some(info);
        k.wheel = Some(wheel);
        k.kind = Kind::Wheel;
        k.title = "Wiel".into();
        k.name = "Thuis".into();
        k.preview = Some(wheel_canvas);
        for (tab, name) in [(1, "wheel"), (0, "wheel-action")] {
            w.target.ivars().tab.set(tab);
            k.key = format!("demo-{name}");
            w.refresh(Some(k.clone()));
            fits(&w, name, &mut wide);
            let path = format!("{prefix}-{name}.png");
            if w.save_picture(&path).is_ok() {
                println!("{path}");
            }
        }
        // a colour wheel page: the choice of which wheel under the layout
        if let Some(wheel) = k.wheel.as_mut() {
            wheel.layouts.push("Kleurwiel (Final Cut Pro)".into());
            wheel.layout = wheel.layouts.len() - 1;
            wheel.colour = Some(2);
        }
        w.target.ivars().tab.set(1);
        k.key = "demo-wheel-colour".into();
        w.refresh(Some(k.clone()));
        fits(&w, "colour wheel", &mut wide);
        let path = format!("{prefix}-wheel-colour.png");
        if w.save_picture(&path).is_ok() {
            println!("{path}");
        }
        // renaming the wheel page, letter by letter: the field stays (no rebuild while typing)
        w.target.ivars().tab.set(1);
        w.window.makeKeyAndOrderFront(None);
        if let Some(f) = w.name.clone() {
            w.window.makeFirstResponder(Some(&f));
        }
        let field_before = w.name.clone();
        for typed in ["T", "Th", "Thu"] {
            let mut r = k.clone();
            r.name = typed.into();
            if let Some(p) = r.wheel.as_mut().and_then(|wh| wh.pages.first_mut()) {
                *p = typed.into();
            }
            w.refresh(Some(r));
        }
        let kept = match (&field_before, &w.name) {
            (Some(a), Some(b)) => std::ptr::eq(&**a, &**b),
            _ => false,
        };
        w.window.makeFirstResponder(None);
        let mut r = k.clone();
        r.name = "Thu".into();
        if let Some(p) = r.wheel.as_mut().and_then(|wh| wh.pages.first_mut()) {
            *p = "Thu".into();
        }
        w.refresh(Some(r));
        let rebuilt = match (&field_before, &w.name) {
            (Some(a), Some(b)) => !std::ptr::eq(&**a, &**b),
            _ => false,
        };
        println!("renaming a wheel page: field kept while typing {kept}, lists rebuilt after typing {rebuilt}");
        if !(kept && rebuilt) {
            wrong.push("renaming a wheel page");
        }
    }
    // (its last step a macro of its own: shown with its button to unfold it)
    let inner = Action::Sequence { steps: vec![Action::Mute, Action::NextPage] };
    let mac = Action::Sequence { steps: vec![Action::Shortcut { keys: "cmd+c".into() }, Action::Wait { ms: 300 }, Action::GotoPage { page: 2 }, inner] };
    let final_cut = |control: &str, step: i32| Action::FinalCut { control: control.into(), step };
    let samples = [
        ("shortcut", Action::Shortcut { keys: "cmd+v".into() }),
        ("page", Action::GotoPage { page: 1 }),
        ("open-file", Action::OpenFile { path: "~/Virtual Machines.localized/Windows 11.vmwarevm".into() }),
        ("macro", mac),
        ("final-cut", final_cut("highlights_saturation", 1)),
        ("final-cut-add", final_cut("add_wheels", 0)),
        ("final-cut-effect", Action::FinalCutApply { what: "effect".into(), name: "Gaussian".into() }),
        // a built-in plug-in with actions that do and actions that show
        ("plugin", Action::Plugin { plugin: "home-assistant".into(), action: "state".into(), params: Default::default(), page: None }),
    ];
    for (name, action) in samples {
        let info = ActionInfo {
            actions: vec![(0, "Als ik druk:".into(), action)],
            menu: menu.clone(),
            pages: vec!["Algemeen".into(), "Theatre".into(), "Media".into()],
            ..Default::default()
        };
        w.target.ivars().tab.set(0);
        let Some(mut s2) = w.shown.clone() else { return };
        s2.act = Some(info);
        s2.key = format!("demo-{name}");
        w.refresh(Some(s2));
        fits(&w, name, &mut wide);
        let path = format!("{prefix}-{name}.png");
        match w.save_picture(&path) {
            Ok(()) => println!("{path}"),
            Err(e) => eprintln!("{e}"),
        }
    }
    // the search sheet of a long list (Home Assistant items), "p1_meter" typed
    {
        let labels: Vec<String> = (1..=40).map(|i| format!("Sensor {i}")).chain(["P1 Meter Power".to_string(), "P1 Meter Energy".to_string()]).collect();
        let values: Vec<String> =
            (1..=40).map(|i| format!("sensor.s{i}")).chain(["sensor.p1_meter_power".to_string(), "sensor.p1_meter_energy".to_string()]).collect();
        let sender = NSButton::new(mtm);
        if let Some(c) = w.window.contentView() {
            c.addSubview(&sender);
        }
        w.target.open_search(&sender, (0, None), Field::PluginParam("entity".into(), values, labels.clone()), labels);
        if let Some(s) = w.target.ivars().search.borrow().as_ref() {
            s.input.setStringValue(&ns("p1_meter"));
        }
        w.target.show_search_lines();
        let sheet = w.target.ivars().sheet.borrow().as_ref().map(|(_, s)| s.clone());
        if let Some(sheet) = sheet {
            let path = format!("{prefix}-search.png");
            match save_window(&sheet, &path) {
                Ok(()) => println!("{path}"),
                Err(e) => eprintln!("{e}"),
            }
        }
        // picking a line closes the sheet (this once crashed)
        let first = w.target.ivars().search.borrow().as_ref().and_then(|s| s.shown.first().copied());
        if let Some(i) = first {
            w.target.search_pick(i);
            let open = w.target.ivars().sheet.borrow().is_some();
            println!("picked line {i}; sheet open: {open}");
            if open {
                wrong.push("picking a line closes the sheet");
            }
        }
    }
    // typing a name, then choosing another control: the name stays with the first
    {
        let mut a = shown.clone();
        a.key = "round-4".into();
        a.name = "Kopieer".into();
        w.refresh(Some(a));
        w.window.makeKeyAndOrderFront(None);
        if let Some(f) = w.name.clone() {
            w.window.makeFirstResponder(Some(&f));
        }
        w.take_edits();
        w.take_late();
        let mut b = shown.clone();
        b.key = "key-2".into();
        b.name = String::new();
        w.refresh(Some(b));
        let names = |v: Vec<Edit>| v.into_iter().filter_map(|e| if let Edit::Name(n) = e { Some(n) } else { None }).collect::<Vec<_>>();
        let for_new = names(w.take_edits());
        let for_old = names(w.take_late());
        println!("switching while typing: for the new control {for_new:?}, for the old one {for_old:?}");
        if !for_new.is_empty() || for_old != ["Kopieer"] {
            wrong.push("a typed name stays with its own control");
        }
    }
    // the symbol sheet open, or a shortcut being recorded, then another control: both stop
    {
        let mut a = shown.clone();
        a.key = "sym-a".into();
        w.refresh(Some(a));
        w.pick_symbol();
        let open_before = w.target.ivars().sheet.borrow().is_some();
        let rec = NSButton::new(mtm);
        w.target.record(&rec, (0, None));
        let recording_before = w.target.ivars().recording.borrow().is_some();
        let mut b = shown.clone();
        b.key = "sym-b".into();
        w.refresh(Some(b));
        let (open_after, recording_after) = (w.target.ivars().sheet.borrow().is_some(), w.target.ivars().recording.borrow().is_some());
        println!(
            "switching with a sheet open ({open_before}) and recording ({recording_before}): sheet open after {open_after}, recording after {recording_after}"
        );
        if !open_before || !recording_before || open_after || recording_after {
            wrong.push("another control closes the sheet and stops recording");
        }
    }
    println!("tabs wider than the panel: {wide:?}");
    if !wide.is_empty() {
        wrong.push("every tab fits the panel's width");
    }
    if !wrong.is_empty() {
        eprintln!("SELF-CHECK FAILED: {}", wrong.join("; "));
        std::process::exit(1);
    }
}
