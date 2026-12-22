#[macro_use]
mod i18n;
mod actions;
mod app;
mod audio_mac;
mod captureone;
mod catalog;
mod config;
mod controls_mac;
mod device;
mod engine;
mod finalcut;
mod finalcut_mac;
mod finalcut_set;
mod font;
mod history;
mod hush;
mod icons;
mod inspector_mac;
mod keyboard_mac;
mod lightroom;
mod lp5;
mod lrc_layout;
mod macros;
mod mcp;
mod menubar;
mod meters;
mod original_import;
mod pasteboard_mac;
mod plugins;
mod plugins_mac;
mod premiere;
mod premiere_link;
mod profile_reader;
mod protocol;
mod render;
mod resolve;
mod secrets;
mod settings_mac;
mod sleep_mac;
mod symbols;
mod templates;
mod tray;
mod update;
mod util;

use eframe::egui;

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned())
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // `ctnext --mcp`: the program an AI agent starts to set up the console (see the mcp
    // module). Before everything else: it must not stop the CTnext that runs, nor write
    // anything but its answers.
    if args.iter().any(|a| a == "--mcp") {
        mcp::stdio::run();
        return Ok(());
    }
    // the language first: everything after it speaks it
    // (CTNEXT_LANG=en overrides it, for trying a language out)
    i18n::init(&std::env::var("CTNEXT_LANG").unwrap_or_else(|_| config::Config::language_setting()));
    // `ctnext --led-test <file>`: shows lamp patterns on the square buttons; the
    // pattern number is read from <file> (written while the test runs), "stop" ends it.
    if let Some(file) = arg_value(&args, "--led-test") {
        led_test(&file);
        return Ok(());
    }
    // `ctnext --plugin-choices <plugin> <list> [setting=value…]`: asks a plug-in for a
    // list through the real way (its sandbox and all) and prints it.
    if let Some(pos) = args.iter().position(|a| a == "--plugin-choices") {
        plugin_choices(&args[pos + 1..]);
        return Ok(());
    }
    // `ctnext --import-check <file.lp5>`: what importing an original Loupedeck profile of
    // another app than Lightroom would make, in words; it changes nothing.
    if let Some(file) = arg_value(&args, "--import-check") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        print!("{}", original_import::check(std::path::Path::new(&file)));
        return Ok(());
    }
    // `ctnext --premiere-check <file.kys> [profile.lp5]`: how many shortcuts the file has,
    // and with an original Premiere profile how many of its amber commands it would link.
    // Only reads.
    if let Some(file) = arg_value(&args, "--premiere-check") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        let keys = match premiere::read(std::path::Path::new(&file)) {
            Ok(k) => k,
            Err(e) => {
                println!("{e}");
                return Ok(());
            }
        };
        println!("shortcuts in the file: {}", keys.len());
        let lp5 = args.iter().position(|a| a == "--premiere-check").and_then(|p| args.get(p + 2));
        if let Some(original) = lp5.and_then(|f| lp5::read(std::path::Path::new(f)).ok()) {
            let without = original_import::profile_from(&original, &|_, _| None);
            let with = original_import::profile_from(&original, &|raw, d| original_import::app_shortcut("PremierePro", &keys, raw, d));
            println!("amber without the file: {}, with it: {} (linked: {})", without.open, with.open, without.open.saturating_sub(with.open));
        }
        return Ok(());
    }
    // `ctnext --resolve-check`: what CTnext sees of the colour controls of the running
    // DaVinci Resolve (their numbers and where they stand). Only reads.
    if let Some(pos) = args.iter().position(|a| a == "--resolve-check") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        // with a control and a step: turn it once, as a dial does (Resolve must be in
        // front; the pointer goes to the number and back), then show what it is now
        if let (Some(control), Some(step)) = (args.get(pos + 1), args.get(pos + 2).and_then(|s| s.parse::<i32>().ok())) {
            match finalcut_mac::resolve_adjust(control, step) {
                Ok(()) => println!("turned {control} {step:+}"),
                Err(e) => println!("not turned: {e}"),
            }
            std::thread::sleep(std::time::Duration::from_millis(900));
        }
        print!("{}", finalcut_mac::resolve_check());
        return Ok(());
    }
    // `ctnext --import-original <file.lp5>`: takes that original profile over into the
    // settings (in place of the one of the same name for the same app). Stop CTnext first.
    if let Some(file) = arg_value(&args, "--import-original") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        print!("{}", original_import::import_into_settings(std::path::Path::new(&file)));
        return Ok(());
    }
    // `ctnext --final-cut-check [control step]`: what CTnext sees of the colour wheels of
    // the running Final Cut Pro; with a control and a step it turns that control once.
    if let Some(pos) = args.iter().position(|a| a == "--final-cut-check") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        let turn = args.get(pos + 1).zip(args.get(pos + 2).and_then(|s| s.parse::<i32>().ok()));
        print!("{}", finalcut_mac::check(turn.map(|(c, s)| (c.as_str(), s))));
        return Ok(());
    }
    // `ctnext --final-cut-shape`: how Final Cut's window is put together around its
    // browsers (kinds of parts only, no names or content). Only reads.
    if args.iter().any(|a| a == "--final-cut-shape") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        print!("{}", finalcut_mac::shape());
        return Ok(());
    }
    // `ctnext --final-cut-apply effect|transition <name>`: applies an effect or transition
    // by name in the running Final Cut Pro, as the action does.
    if let Some(pos) = args.iter().position(|a| a == "--final-cut-apply") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        match (args.get(pos + 1), args.get(pos + 2)) {
            (Some(what), Some(name)) => print!("{}", finalcut_mac::apply_check(what == "transition", name)),
            _ => println!("usage: ctnext --final-cut-apply effect|transition <name>"),
        }
        return Ok(());
    }
    // `ctnext --keyboard-check [keyboard]`: which keys CTnext presses for a few names on the
    // keyboard in use, or on one macOS knows by name (their numbers; "+shift" when Shift
    // goes with it). Only reads.
    if args.iter().any(|a| a == "--keyboard-check") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        keyboard_mac::refresh(0.0);
        let named = args.iter().position(|a| a == "--keyboard-check").and_then(|p| args.get(p + 1));
        print!("{}", actions::keyboard_check(named.map(String::as_str)));
        return Ok(());
    }
    // `ctnext --audio-check`: the Mac's sound outputs and the one used (only read), and
    // what the meter keys would show now.
    if args.iter().any(|a| a == "--audio-check") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        for n in audio_mac::output_names() {
            println!("output: {n}");
        }
        for what in ["cpu", "gpu", "memory", "battery"] {
            println!("{what}: {:?}", meters::reading(what));
        }
        println!("sounding now: {:?}", audio_mac::sounding_apps());
        println!("using a microphone now: {:?}", audio_mac::listening_apps());
        for a in actions::call_apps() {
            println!("in a call: {} ({}, {})", a.name, a.bundle, a.path);
        }
        return Ok(());
    }
    // `ctnext --sleep-check`: whether the Mac is locked and its screens asleep, as macOS
    // says it now (only read)
    if args.iter().any(|a| a == "--sleep-check") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        print!("{}", sleep_mac::check());
        return Ok(());
    }
    // `ctnext --update-check`: asks GitHub once for the newest version and says what
    // CTnext makes of the answer (changes nothing).
    if args.iter().any(|a| a == "--update-check") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        print!("{}", update::check());
        return Ok(());
    }
    // `ctnext --final-cut-set <out.commandset> [base.commandset]`: writes the shortcut set
    // for Final Cut Pro with keys for the commands that have none (to a folder of its
    // own beside the file, not to CTnext's settings).
    if let Some(out) = arg_value(&args, "--final-cut-set") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        let out = std::path::PathBuf::from(out);
        let base = args.iter().position(|a| a == "--final-cut-set").and_then(|p| args.get(p + 2)).map(std::path::PathBuf::from);
        let apps: Vec<String> = catalog::list_apps().into_iter().map(|a| a.path).collect();
        let made = match actions::app_path_for_bundle("com.apple.FinalCut", &apps) {
            Some(app) => {
                // (the keys Final Cut's menus show, when it runs: none of them is given out)
                let taken = finalcut_mac::menu_keys();
                println!(
                    "{}",
                    taken.as_ref().map_or("Final Cut Pro is not running: its menus were not read".to_string(), |t| format!(
                        "{} keys show in Final Cut Pro's menus",
                        t.len()
                    ))
                );
                println!("Set in use in Final Cut Pro: {}", finalcut_mac::set_in_use().unwrap_or_else(|| "not known".to_string()));
                let languages = finalcut_set::languages();
                let resources = std::path::Path::new(&app).join("Contents/Resources");
                println!("Standard set: {}", finalcut_set::standard(&resources, &languages).map_or("none".to_string(), |f| f.display().to_string()));
                finalcut_set::make(&resources, base.as_deref(), &out, &out.with_extension("own"), &languages, &taken.unwrap_or_default())
            }
            None => Err("Final Cut Pro was not found".to_string()),
        };
        match made {
            Ok(n) => println!("{n} commands got a key; written to {}", out.display()),
            Err(e) => println!("Not made: {e}"),
        }
        return Ok(());
    }
    if let Some(out) = arg_value(&args, "--final-cut-set-use") {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        println!("{}", final_cut_set_use(std::path::Path::new(&out)).unwrap_or_else(|e| format!("Not done: {e}")));
        return Ok(());
    }
    if args.iter().any(|a| a == "--probe") {
        probe(&args);
        return Ok(());
    }
    if let Some(prefix) = arg_value(&args, "--inspector-shot") {
        // (logs nothing: a check run must not write in the log of the CTnext you use)
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        inspector_mac::inspector_shot(&prefix);
        return Ok(());
    }
    if let Some(prefix) = arg_value(&args, "--plugins-shot") {
        plugins_mac::plugins_shot(&prefix);
        return Ok(());
    }
    if let Some(prefix) = arg_value(&args, "--settings-shot") {
        settings_mac::settings_shot(&prefix);
        return Ok(());
    }
    // used by bundle.sh to make the app icon
    if let Some(path) = arg_value(&args, "--write-app-icon") {
        let ok = std::fs::write(&path, tray::app_icon_png(1024)).is_ok();
        std::process::exit(if ok { 0 } else { 1 });
    }
    let screenshot = arg_value(&args, "--screenshot");
    if screenshot.is_some() {
        util::logfile::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    if screenshot.is_none() {
        util::logfile::catch_panics();
        util::logfile::write(&t!("CTnext {p0} started", p0 = env!("CARGO_PKG_VERSION")));
        // only one CTnext at a time: the newest one wins
        if actions::stop_previous_instances() > 0 {
            // it may have been holding Fn or Alt for the Mac
            actions::release_keys_of_stopped_copy();
        }
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("CTnext")
        .with_inner_size([1320.0, 860.0])
        .with_min_inner_size([960.0, 640.0])
        // one strip for title bar and toolbar, as Finder and Notes have
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false);
    // As a menu-bar app the window stays hidden until opened from the menu.
    let start_hidden = screenshot.is_none() && !config::Config::load().show_window_at_start;
    if start_hidden {
        viewport = viewport.with_visible(false);
    }
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            builder.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native("CTnext", options, Box::new(move |cc| Ok(Box::new(app::CtnextApp::new(cc, screenshot)))))
}

fn plugin_choices(args: &[String]) {
    let (Some(plugin), Some(list)) = (args.first(), args.get(1)) else {
        println!("ctnext --plugin-choices <plugin> <list> [setting=value…]");
        return;
    };
    let page: std::collections::BTreeMap<String, String> =
        args[2..].iter().filter_map(|a| a.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    plugins::init(config::Config::load().plugins, |e| {
        if let plugins::Event::Log(t) = e {
            println!("! {t}")
        }
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while std::time::Instant::now() < until {
        match plugins::choices(plugin, list, &page) {
            plugins::Choices::Ready(items) => {
                for c in items {
                    println!("{}\t{}", c.value, c.label);
                }
                break;
            }
            plugins::Choices::Failed(e) => {
                println!("! {e}");
                break;
            }
            plugins::Choices::Loading => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
    plugins::stop_all();
    std::thread::sleep(std::time::Duration::from_millis(300));
}

/// `ctnext --final-cut-set-use <out.commandset>`: what File → Shortcut Set for Final Cut
/// Pro… → Make it again → Final Cut's standard set does, without the window: makes the
/// set from the standard one, keeps it where CTnext reads it, and lets the profiles
/// follow (see `original_import::follow_new_final_cut_set`). Only while CTnext.app is
/// stopped (both would write the settings) and Final Cut Pro runs another set than
/// CTnext's. The set still has to be imported in Final Cut Pro.
fn final_cut_set_use(out: &std::path::Path) -> Result<String, String> {
    if actions::other_instance_running() {
        return Err("CTnext.app is running: stop it first".into());
    }
    let apps: Vec<String> = catalog::list_apps().into_iter().map(|a| a.path).collect();
    let app = actions::app_path_for_bundle("com.apple.FinalCut", &apps).ok_or("Final Cut Pro was not found")?;
    let taken = finalcut_mac::menu_keys().ok_or("Final Cut Pro is not running: open it first")?;
    if finalcut_mac::set_in_use().is_some_and(|name| name.trim().to_lowercase().starts_with("ctnext")) {
        return Err("Final Cut Pro uses the set CTnext made before: choose another set there first".into());
    }
    let kept = finalcut_set::kept_here();
    let old = finalcut_set::read_plist(&kept).map(|v| original_import::command_set_keys(&v)).unwrap_or_default();
    let dir = kept.parent().map(std::path::Path::to_path_buf).ok_or("no settings folder")?;
    let resources = std::path::Path::new(&app).join("Contents/Resources");
    let n = finalcut_set::make(&resources, None, out, &dir, &finalcut_set::languages(), &taken)?;
    let new = original_import::app_keys("FinalCutPro", &apps);
    let mut cfg = config::Config::load();
    let (moved, linked) = original_import::follow_new_final_cut_set(&mut cfg.profiles, &old, &new);
    cfg.save().map_err(|e| e.to_string())?;
    Ok(format!("{n} commands got a key; written to {}. Keys that moved, followed: {moved}. Amber keys that got their key: {linked}.", out.display()))
}

/// `ctnext --probe [port] [seconds]`: connect, draw a test pattern and print
/// everything the console reports. Handy for checking the protocol by hand.
fn probe(args: &[String]) {
    use device::{Device, DeviceCmd, DeviceMsg};
    let Some(pos) = args.iter().position(|a| a == "--probe") else { return };
    let port = args
        .get(pos + 1)
        .filter(|a| a.starts_with('/') || a.starts_with("COM"))
        .cloned()
        .or_else(|| device::list_ports().into_iter().find(|p| p.is_console).map(|p| p.name));
    let secs: u64 = args.iter().filter_map(|a| a.parse().ok()).next().unwrap_or(10);
    let Some(port) = port else {
        println!("{}", t!("No console found. Ports:"));
        for p in device::list_ports() {
            println!("  {}", p.label);
        }
        return;
    };
    println!("{}", t!("Connecting to {port}…", port = port));
    let (tx, rx) = std::sync::mpsc::channel();
    let dev = Device::connect(port, move |m| {
        let _ = tx.send(m);
    });
    let r = render::Renderer::new();
    let start = std::time::Instant::now();
    let mut drawn = false;
    while start.elapsed().as_secs() < secs {
        match rx.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(DeviceMsg::Connected { port, .. }) => println!("{}", t!("Connected to {port}", port = port)),
            Ok(DeviceMsg::Disconnected { why, .. }) => {
                println!("{}", t!("Disconnected: {why}", why = why));
                return;
            }
            Ok(DeviceMsg::Log(l)) => println!("log: {l}"),
            Ok(DeviceMsg::Missed) => println!("{}", t!("picture not confirmed")),
            Ok(DeviceMsg::InputReady) => {
                let taken = dev.link().take_input(device::INPUT_CAP);
                if taken.lost {
                    println!("{}", t!("input left out"));
                }
                for ev in taken.events {
                    if let protocol::InputEvent::Reply { command, data, .. } = &ev
                        && *command == protocol::cmd::SERIAL
                    {
                        println!("{}", t!("serial number: {p0}", p0 = String::from_utf8_lossy(data).trim()));
                        continue;
                    }
                    println!("{ev:?}");
                }
            }
            Err(_) => {}
        }
        if !drawn && start.elapsed().as_millis() > 800 {
            drawn = true;
            dev.send(DeviceCmd::Brightness(8));
            for i in 0..8u8 {
                let c = render::hsv(i as f32 / 8.0, 0.9, 1.0);
                dev.send(DeviceCmd::SetColor(protocol::Control::Round(i), c));
            }
            // do the square buttons, knobs and wheel have a lamp too? (left squares red,
            // right squares green, knobs blue, wheel white)
            for i in 0..12u8 {
                let c = if i < 6 { [255, 0, 0] } else { [0, 255, 0] };
                dev.send(DeviceCmd::SetColor(protocol::Control::Square(i), c));
            }
            for i in 0..6u8 {
                dev.send(DeviceCmd::SetColor(protocol::Control::Knob(i), [0, 80, 255]));
            }
            dev.send(DeviceCmd::SetColor(protocol::Control::Wheel, [255, 255, 255]));
            println!("{}", t!("lamps set: squares left red, right green, knobs blue, wheel white"));
            for i in 0..12u16 {
                let k = r.key(&format!("Test {}", i + 1), config::PALETTE[(i % 8) as usize], false, "", false);
                let d = protocol::DISPLAY_CENTER;
                dev.send(DeviceCmd::Draw { display: d, x: (i % 4) * 90, y: (i / 4) * 90, w: 90, h: 90, rgba: k.rgba });
            }
            let s = r.strip([("L1", "", false, [0, 0, 0]), ("L2", "", false, [0, 0, 0]), ("L3", "", false, [0, 0, 0])], ["", "", ""], None);
            dev.send(DeviceCmd::Draw { display: protocol::DISPLAY_LEFT, x: 0, y: 0, w: 60, h: 270, rgba: s.rgba });
            let s = r.strip([("R1", "", false, [0, 0, 0]), ("R2", "", false, [0, 0, 0]), ("R3", "", false, [0, 0, 0])], ["", "", ""], None);
            dev.send(DeviceCmd::Draw { display: protocol::DISPLAY_RIGHT, x: 0, y: 0, w: 60, h: 270, rgba: s.rgba });
            let w = r.wheel("Test", t!("wheel"), 0.0, "", false);
            dev.send(DeviceCmd::Draw { display: protocol::DISPLAY_WHEEL, x: 0, y: 0, w: 240, h: 240, rgba: w.rgba });
            println!("{}", t!("Test picture sent"));
        }
    }
    drop(dev);
    std::thread::sleep(std::time::Duration::from_millis(300));
    println!("{}", t!("Done"));
}

/// Lamp patterns for the square buttons, chosen through a file (see `--led-test`).
fn led_test(file: &str) {
    use device::{Device, DeviceCmd, DeviceMsg};
    use protocol::Control;
    let Some(port) = device::list_ports().into_iter().find(|p| p.is_console).map(|p| p.name) else {
        println!("{}", t!("No console found"));
        return;
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let dev = Device::connect(port, move |m| {
        let _ = tx.send(m);
    });
    let scale = |c: [u8; 3], f: f32| c.map(|v| (v as f32 * f) as u8);
    // row of a square button: Home/Enter, Undo/Save, Toetsen/Fn | A/B, C/D, Fn/E
    let row = |i: u8| if i < 6 { i / 2 } else { (i - 6) / 2 };
    let mut shown = String::new();
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 900 {
        while let Ok(m) = rx.try_recv() {
            if let DeviceMsg::Disconnected { why, .. } = m {
                println!("{}", t!("Disconnected: {why}", why = why));
                return;
            }
        }
        let phase = std::fs::read_to_string(file).unwrap_or_default().trim().to_string();
        if phase == "stop" {
            break;
        }
        if phase != shown {
            shown = phase.clone();
            // "bright N": the console's own brightness (0..10)
            if let Some(n) = phase.strip_prefix("bright ").and_then(|n| n.trim().parse::<u8>().ok()) {
                dev.send(DeviceCmd::Brightness(n));
                println!("patroon {phase}");
                continue;
            }
            // "ids A B r,g,b": that colour to every button number from A to B (no others changed)
            if let Some(rest) = phase.strip_prefix("ids ") {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                let num = |s: &str| if let Some(h) = s.strip_prefix("0x") { u8::from_str_radix(h, 16).ok() } else { s.parse().ok() };
                if let (Some(a), Some(b), Some(rgb)) = (parts.first().and_then(|s| num(s)), parts.get(1).and_then(|s| num(s)), parts.get(2)) {
                    let c: Vec<u8> = rgb.split(',').filter_map(|v| v.parse().ok()).collect();
                    if c.len() == 3 {
                        for id in a..=b {
                            dev.send(DeviceCmd::SetColor(Control::Unknown(id), [c[0], c[1], c[2]]));
                        }
                    }
                }
                println!("patroon {phase}");
                continue;
            }
            for i in 0..8u8 {
                dev.send(DeviceCmd::SetColor(Control::Round(i), [0, 0, 0]));
            }
            for i in 0..12u8 {
                let by_row = |colors: [[u8; 3]; 3]| colors[row(i) as usize];
                let c = match phase.as_str() {
                    "1" => by_row([[255, 0, 0], [0, 255, 0], [0, 0, 255]]),
                    "2" => [255, 0, 0],
                    "3" => [0, 255, 0],
                    "4" => [0, 0, 255],
                    "5" => by_row([scale([255, 255, 255], 0.4), scale([255, 200, 160], 0.4), scale([255, 170, 120], 0.4)]),
                    "6" => by_row([scale([255, 200, 160], 1.0), scale([255, 200, 160], 0.4), scale([255, 200, 160], 0.15)]),
                    // "one 2 0,255,0": only square 2 lit, in that colour
                    p if p.starts_with("one ") => {
                        let mut parts = p.split_whitespace().skip(1);
                        let which: u8 = parts.next().and_then(|n| n.parse().ok()).unwrap_or(99);
                        let rgb: Vec<u8> = parts.next().unwrap_or("").split(',').filter_map(|v| v.parse().ok()).collect();
                        if i == which && rgb.len() == 3 { [rgb[0], rgb[1], rgb[2]] } else { [0, 0, 0] }
                    }
                    _ => [0, 0, 0],
                };
                dev.send(DeviceCmd::SetColor(Control::Square(i), c));
            }
            println!("patroon {phase}");
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    for i in 0..12u8 {
        dev.send(DeviceCmd::SetColor(Control::Square(i), [0, 0, 0]));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
}
