//! The window: a drawing of the console you can click on, plus editors.

mod agents;
mod clipboard;
mod console_view;
mod editors;
mod history;
mod inspector_view;
mod panels;
mod plugins_view;

use crate::actions;
use crate::catalog;
use crate::config::{Action, Config, KeyBinding, KnobBinding, PALETTE, Page, Profile};
use crate::device::{self, Device, DeviceMsg, PortInfo};
use crate::engine::{self, Engine, EngineIn, Live};
use crate::protocol::{self, Control};
use crate::render::{Canvas, Renderer};
use crate::tray;
use crate::util::LockExt;
use clipboard::clip_menu;
use editors::*;
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Vec2};
use history::History;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

/// The accent colour chosen in macOS (System Settings → Appearance), as in dark mode.
fn accent() -> Color32 {
    static ACCENT: std::sync::OnceLock<Color32> = std::sync::OnceLock::new();
    *ACCENT.get_or_init(|| {
        let n = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleAccentColor"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<i32>().ok());
        match n {
            Some(-1) => Color32::from_rgb(152, 152, 157), // graphite
            Some(0) => Color32::from_rgb(255, 69, 58),
            Some(1) => Color32::from_rgb(255, 159, 10),
            Some(2) => Color32::from_rgb(255, 214, 10),
            Some(3) => Color32::from_rgb(48, 209, 88),
            Some(5) => Color32::from_rgb(191, 90, 242),
            Some(6) => Color32::from_rgb(255, 55, 95),
            _ => Color32::from_rgb(10, 132, 255), // blue, macOS's default
        }
    })
}
/// Window, sidebar and inspector greys of macOS's dark mode.
const BG: Color32 = Color32::from_rgb(30, 30, 30);
const PANEL: Color32 = Color32::from_rgb(40, 40, 42);

#[derive(Clone, PartialEq)]
enum Conn {
    Offline(String),
    Connecting(String),
    Online(String),
}

pub struct CtnextApp {
    cfg: Config,
    catalog: Catalog,
    renderer: Renderer,
    device: Option<Device>,
    dev_rx: Receiver<DeviceMsg>,
    conn: Conn,
    port_busy: bool,
    /// Undo/redo: earlier versions of all profiles (see `changed`).
    history: History,
    /// Connections we closed ourselves; their "closed" message must not end the new one.
    /// Wall clock and app clock at the last frame, to notice that the Mac slept.
    clock_check: Option<(std::time::SystemTime, f64)>,
    /// When the console was last connected afresh after a sleep (see `check_wake`).
    woke_reconnect_at: f64,
    takeover_until: f64,
    ports: Vec<PortInfo>,
    port_sel: Option<String>,
    serial: Option<String>,
    version: Option<String>,
    profile: usize,
    page: usize,
    selected: Option<Control>,
    /// The last console use already taken up (see `Live::last_used`).
    seen_used: u64,
    /// Why the profile on the console is on (see `Live::why`).
    profile_why: String,
    log: VecDeque<String>,
    pressed: HashSet<Control>,
    flash: HashMap<Control, f64>,
    leds: [[u8; 3]; 8],
    engine: Engine,
    seen_gen: u64,
    knob_rot: [f32; 7],
    wheel_note: (String, String),
    textures: HashMap<&'static str, Vec<TextureHandle>>,
    preview_dirty: bool,
    front_app: Arc<Mutex<Option<actions::FrontApp>>>,
    /// The last app in front that was not CTnext itself: the one "Use the active app"
    /// means, since a click on that button brings CTnext to the front.
    other_app: Option<actions::FrontApp>,
    /// The profile just made in the window (its name) that has no app chosen yet. Going
    /// to that app to choose it makes the console follow to another profile; back in
    /// CTnext the window shows this one again, not the one the console went to (a
    /// tester gave the app to his general profile that way, twice).
    fresh: Option<String>,
    /// Whether CTnext was the app in front at the last look, and until when (the app's
    /// own clock) the window goes back to the fresh profile after it came to the front.
    was_front: bool,
    fresh_until: f64,
    perm_ok: bool,
    last_perm_check: f64,
    last_connect_try: f64,
    save_at: Option<f64>,
    screenshot: Option<String>,
    frame: u64,
    shot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    shot_requested: bool,
    tray: Option<tray::Tray>,
    /// Looks for a newer CTnext (not in a screenshot run).
    update: Option<crate::update::Watch>,
    /// The newer version already written in the log.
    update_logged: Option<String>,
    flags: Arc<tray::TrayFlags>,
    settings_open: bool,
    /// The wheel page being edited (None: the plain wheel).
    wheel_edit: Option<usize>,
    /// The help window (Help → Wat is CTnext?).
    help_shown: bool,
    /// CTnext → Over CTnext.
    about_shown: bool,
    plugins: plugins_view::PluginsWindow,
    inspector: inspector_view::InspectorWindow,
    /// A name being changed in the sidebar: (profile?, index, text, the name it had).
    /// The old name is checked when it is done: the list can change meanwhile.
    renaming: Option<(bool, usize, String, String)>,
    /// The new name of the knob page shown, while it is being changed.
    knob_renaming: Option<String>,
    /// A wheel page being renamed in the sidebar: (which, the new text).
    wheel_renaming: Option<(usize, String)>,
    /// A wheel page row being dragged to another place (where it was).
    wheel_dragging: Option<usize>,
    /// A workspace being renamed in the page list: (its name, the new text, the page
    /// whose heading was double-clicked: a workspace can have more than one heading).
    group_renaming: Option<(String, String, usize)>,
    /// The rename field still has to get the keyboard (once).
    rename_focus: bool,
    /// A row being dragged to another place: (a profile, else a page; where it was).
    dragging: Option<(bool, usize)>,
    /// A key, knob or button being moved in the drawing (held, then dragged).
    moving: Option<Control>,
    /// Moving onto one in use: asking swap or overwrite (from, to).
    /// A move waiting for "swap or overwrite?", with where it was asked (profile, page,
    /// knob page and all settings as they were: when they changed, it is not done).
    move_ask: Option<(Control, Control, clipboard::Dest)>,
    /// Icon files of the apps profiles are for (white = a symbol).
    app_icon_files: HashMap<String, Option<(String, bool)>>,
    /// The second the clock picture was last drawn for.
    clock_second: u64,
    /// The backups window, when open.
    backups: Option<Vec<crate::config::backup::Backup>>,
    /// Settings from a file or the clipboard that start programs: waiting for a yes.
    incoming: Option<clipboard::Incoming>,
    /// What this CTnext last put on the clipboard itself: pasted back unchanged, it does
    /// not come from outside and needs no question.
    own_clip: Option<String>,
    /// Why the last save failed (shown until a save works).
    save_failed: Option<String>,
    /// Stopping waits: the settings could not be saved (asks what to do).
    quit_question: bool,
    /// The Dock icon state as last applied; `None` until the first apply.
    dock_applied: Option<bool>,
    /// Our own clock: egui's stands still while the window is hidden.
    started: std::time::Instant,
    /// Counts passes until the start-up window is hidden again (0 = done).
    hide_at_start: u8,
    /// Whether the main CTnext window is on screen (last logic pass).
    main_visible: bool,
    /// When to put the Dock picture on once more after showing the icon.
    dock_icon_again: Option<f64>,
    /// When to make CTnext active again after handing focus to the Dock (menu bar fix).
    reactivate_at: Option<f64>,
    profile_overview_open: bool,
    profile_reader: crate::profile_reader::Reader,
    quitting: bool,
    native: Option<crate::settings_mac::NativeSettings>,
    smodel: Arc<Mutex<crate::settings_mac::Model>>,
    /// The door for AI agents, while it is switched on (see `agents.rs`).
    agents: Option<crate::mcp::server::Server>,
    /// Opening that door failed (said once).
    agents_failed: bool,
    /// When the settings were last kept aside before an agent's change.
    agent_backup_at: Option<f64>,
    /// When the owner last refused what an agent wanted to set (see `agents::may_ask`).
    agent_refused_at: Option<f64>,
    /// A Control-click is going on: its release is a right-click's too (see `ctrl_click_menus`).
    ctrl_click: bool,
    /// The plug-ins the profiles use that need the owner (name, why), and when that was
    /// last looked at (see `panels::needs_attention`).
    plugin_attention: (f64, Vec<(String, String)>),
}

/// CTnext's fixed name for macOS (set in `bundle.sh`).
const OWN_BUNDLE: &str = "app.ctnext";

/// The last app in front that is not CTnext itself: `front` when it is another app,
/// otherwise what it was. `own` is the path of this program, which lies inside the app.
fn other_app(last: Option<actions::FrontApp>, front: Option<actions::FrontApp>, own: &str) -> Option<actions::FrontApp> {
    match front {
        Some(f) if !is_self(&f, own) => Some(f),
        _ => last,
    }
}

/// Whether an app is CTnext itself (`own`: the path of this program, inside the app).
fn is_self(app: &actions::FrontApp, own: &str) -> bool {
    app.bundle == OWN_BUNDLE || (!app.path.is_empty() && std::path::Path::new(own).starts_with(&app.path))
}

/// Whether the console was connected afresh after a sleep a moment ago (`at`): a second
/// "the Mac slept" for the same wake-up would break off that connection while it starts.
fn reconnected_lately(at: f64, now: f64) -> bool {
    now - at < 5.0
}

/// The profile the window goes back to: the one just made (`fresh`, by name), when
/// CTnext just came to the front (`now`) and the window shows another. None otherwise,
/// and when that profile is gone.
fn back_to_fresh(fresh: Option<&str>, names: &[&str], shown: usize, now: bool) -> Option<usize> {
    let to = names.iter().position(|n| Some(*n) == fresh)?;
    (now && to != shown).then_some(to)
}

/// One look at the app in front, from reading to telling the worker, under one lock:
/// the macOS message and the regular look can never overtake each other (an older
/// reading can't arrive after a newer one). Returns whether it changed.
fn report_front(
    last: &Mutex<Option<actions::FrontApp>>,
    read: impl FnOnce() -> Option<actions::FrontApp>,
    send: impl FnOnce(Option<actions::FrontApp>, std::time::Instant),
) -> bool {
    let mut g = last.lk();
    let seen = std::time::Instant::now();
    let now = read();
    if *g == now {
        return false;
    }
    *g = now.clone();
    send(now, seen);
    true
}

/// Which profiles there are and their pages, by name and in order (for `push_settings`).
/// A plug-in's signal on the console: this many ticks, this far apart.
const SIGNAL_TICKS: u32 = 3;
const SIGNAL_GAP: std::time::Duration = std::time::Duration::from_millis(200);

/// Tells the plug-ins which of them the profiles use: one that works in the background
/// keeps running. Also the ones not installed now, so one added later starts at once.
fn keep_plugins(profiles: &[crate::config::Profile]) {
    crate::plugins::keep(profiles.iter().flat_map(|p| p.plugins_used()).collect());
}

fn layout(profiles: &[crate::config::Profile]) -> Vec<(&str, Vec<&str>, usize)> {
    profiles.iter().map(|p| (p.name.as_str(), p.pages.iter().map(|pg| pg.name.as_str()).collect(), p.knob_pages.len())).collect()
}

/// What a save leaves behind: when to try again, the error to show, a log line.
fn after_save(result: Result<(), String>, failed_before: Option<String>, now: f64) -> (Option<f64>, Option<String>, Option<String>) {
    match result {
        Ok(()) => (None, None, failed_before.map(|_| t!("Changes saved after all").to_string())),
        // keep trying: the changes are only in memory now
        Err(e) => {
            let line = failed_before.is_none().then(|| t!("Saving failed: {e}", e = e));
            (Some(now + SAVE_RETRY), Some(e), line)
        }
    }
}

/// What stopping does after the save.
#[derive(Debug, PartialEq)]
enum QuitStep {
    Stop,
    /// not saved: CTnext stays and asks
    Ask,
}

fn quit_step(saved: bool) -> QuitStep {
    if saved { QuitStep::Stop } else { QuitStep::Ask }
}

/// Seconds between attempts after a failed save.
const SAVE_RETRY: f64 = 10.0;

fn c32(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

impl CtnextApp {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<String>) -> CtnextApp {
        let ctx = &cc.egui_ctx;
        ctx.set_theme(egui::Theme::Dark);
        mac_look(ctx);
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            crate::tray::dark_looks(mtm);
        }

        // (CTNEXT_SHOT_REAL=1: a screenshot with your own settings; it never saves)
        let real = screenshot.is_none() || std::env::var("CTNEXT_SHOT_REAL").is_ok();
        let slow = crate::util::logfile::slow;
        let t = std::time::Instant::now();
        let mut cfg = if real { Config::load() } else { Config::default() };
        slow(t!("settings"), t);
        let t = std::time::Instant::now();
        if !real {
            cfg.profiles[0].app = "Lightroom Classic".into();
            cfg.profiles[0].name = "Lightroom Classic".into();
            crate::lightroom::prepare(&mut cfg.profiles[0]);
        }
        if screenshot.is_none() {
            let mut prepared = false;
            for profile in &mut cfg.profiles {
                if crate::lightroom::is_classic(&profile.app) {
                    prepared |= crate::lightroom::prepare(profile).is_some();
                    // The connection panel offers a retry if installation is unavailable.
                    if let Err(e) = crate::lightroom::install() {
                        eprintln!("{e}");
                    }
                }
            }
            if prepared {
                let _ = cfg.save();
            }
        }
        slow(t!("Lightroom"), t);
        let t = std::time::Instant::now();
        // (CTNEXT_SHOT_MODEL=live: a screenshot of the window for a Loupedeck Live)
        if screenshot.is_some() && std::env::var("CTNEXT_SHOT_MODEL").is_ok_and(|m| m == "live") {
            cfg.model_choice = Some(protocol::Model::Live);
        }
        let (dev_tx, dev_rx) = mpsc::channel();
        let live = Arc::new(Mutex::new(Live::new(cfg.profiles.clone(), cfg.brightness, cfg.combined_screen, cfg.follow_front_app)));
        let wake_ctx = ctx.clone();
        settings_into(&mut live.lk(), &cfg);
        let engine = Engine::start(live, dev_tx.clone(), move || wake_ctx.request_repaint());
        slow(t!("engine"), t);
        let t = std::time::Instant::now();
        if screenshot.is_none() {
            // plug-ins tell the console about new values, the log about problems
            let (etx, plive, pctx) = (engine.tx.clone(), engine.live.clone(), ctx.clone());
            crate::plugins::init(cfg.plugins.clone(), move |e| match e {
                crate::plugins::Event::Faces => {
                    let _ = etx.send(EngineIn::PluginFaces);
                }
                crate::plugins::Event::Log(text) => {
                    plive.lk().add_log(text);
                    pctx.request_repaint();
                }
                crate::plugins::Event::Changed => pctx.request_repaint(),
                crate::plugins::Event::Buzz => {
                    // a few ticks in a row: a single one is easy to miss with no hand on the
                    // console (the plug-ins host lets a plug-in signal once per 2 seconds)
                    let etx = etx.clone();
                    std::thread::spawn(move || {
                        for tick in 0..SIGNAL_TICKS {
                            if tick > 0 {
                                std::thread::sleep(SIGNAL_GAP);
                            }
                            let _ = etx.send(EngineIn::PluginBuzz);
                        }
                    });
                }
            });
            keep_plugins(&cfg.profiles);
        }
        if screenshot.is_none() {
            // Premiere Pro's plug-in connects to CTnext: listened for while a profile has
            // a Premiere action (and from "Connect Premiere Pro…" or a first such action on)
            let premiere = cfg.profiles.iter().any(|p| {
                let (mut p, mut found) = (p.clone(), false);
                p.for_each_action_mut(&mut |a| found |= matches!(a, Action::Premiere { .. }));
                found
            });
            if premiere {
                crate::premiere_link::start();
            }
            // Follow Lightroom's tool (crop mode of the wheel) off the window's thread.
            let etx = engine.tx.clone();
            let live = engine.live.clone();
            std::thread::spawn(move || {
                let mut last = None;
                let mut quiet = 0;
                let mut last_reconnect: Option<std::time::Instant> = None;
                loop {
                    // Lightroom still runs an older bridge: start the new one through its menu.
                    // Its full menus only exist while Lightroom is the active app.
                    let lightroom_front =
                        || actions::front_app().is_some_and(|f| crate::lightroom::is_classic(&f.name) || crate::lightroom::is_classic(&f.path));
                    if last_reconnect.is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(60)) && crate::lightroom::outdated() && lightroom_front() {
                        last_reconnect = Some(std::time::Instant::now());
                        let done = crate::lightroom::reconnect();
                        eprintln!("{}", t!("Renewing the Lightroom link through its menu: {p0}", p0 = if done { t!("done") } else { t!("not found") }));
                    }
                    if let Some(e) = crate::lightroom::new_error()
                        && etx.send(EngineIn::LightroomError(e)).is_err()
                    {
                        break;
                    }
                    // what CTnext's plug-in in Premiere Pro said
                    if crate::premiere_link::take_notes().into_iter().any(|n| etx.send(EngineIn::Premiere(n)).is_err()) {
                        break;
                    }
                    // the slider the wheel changes: Lightroom says where it stands
                    let slider = live.lk().wheel_slider();
                    crate::lightroom::watch(slider.as_deref().unwrap_or(""));
                    let now = crate::lightroom::state();
                    quiet += 1;
                    if now != last || quiet >= 20 {
                        quiet = 0;
                        if etx.send(EngineIn::Lightroom(now.clone().unwrap_or_default())).is_err() {
                            break;
                        }
                        last = now;
                    }
                    // (often: the dot on the wheel follows a slider being turned)
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            });
        }
        slow(t!("plug-ins"), t);
        let front_app = Arc::new(Mutex::new(None));
        if screenshot.is_none() {
            engine::keep_awake();
            let fa = front_app.clone();
            let c = ctx.clone();
            let etx = engine.tx.clone();
            // Tells the worker when another app came to the front, with the moment it was
            // seen. A console press made before that moment still counts for the profile
            // on the console then: the keys you saw are the ones you meant (also in the
            // few milliseconds between the switch and macOS reporting it).
            let report: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                let changed = report_front(&fa, actions::front_app, |now, seen| {
                    // "not known" goes along too: new macros then have no app to type into
                    let _ = etx.send(EngineIn::FrontApp(now, seen));
                });
                if changed {
                    c.request_repaint();
                }
            });
            // right away from macOS; looking every 0.1 s stays as a safety net
            let r = report.clone();
            actions::watch_front_app(move || r());
            // which apps are in a call: looked at once a second, told when it changes
            let calls_tx = engine.tx.clone();
            std::thread::Builder::new()
                .name("calls".into())
                .spawn(move || {
                    let mut last: Vec<String> = Vec::new();
                    loop {
                        let now = actions::call_apps();
                        let ids: Vec<String> = now.iter().map(|a| a.bundle.clone()).collect();
                        if ids != last {
                            last = ids;
                            if calls_tx.send(EngineIn::Calls(now)).is_err() {
                                return;
                            }
                        }
                        std::thread::sleep(std::time::Duration::from_secs(1));
                    }
                })
                .ok();
            // the Mac locked or asleep: the console goes dark with it
            let stx = engine.tx.clone();
            let slive = engine.live.clone();
            crate::sleep_mac::watch(move |dark, what| {
                // (each step in the log: when the console stays dark, it says why)
                let state = if dark { t!("console dark") } else { t!("console on") };
                slive.lk().add_log(t!("Mac: {p0} ({p1})", p0 = crate::i18n::tr(what), p1 = state));
                let _ = stx.send(EngineIn::Asleep(dark));
            });
            // a missed "unlocked" or "woke" kept the console dark: looked at every 3 s while
            // it is dark (one quick question to macOS; while the Mac sleeps nothing runs)
            let rtx = engine.tx.clone();
            let rlive = engine.live.clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    if let Some((dropped, light)) = crate::sleep_mac::recheck() {
                        let dropped = dropped.into_iter().map(crate::i18n::tr).collect::<Vec<_>>().join(", ");
                        rlive.lk().add_log(t!("The console was dark for a reason macOS no longer has ({p0}): put right", p0 = dropped));
                        if light {
                            let _ = rtx.send(EngineIn::Asleep(false));
                        }
                    }
                }
            });
            std::thread::spawn(move || {
                loop {
                    report();
                    // asking macOS is cheap: look often, so a switch shows within 0.1 s
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            });
        }
        let t = std::time::Instant::now();
        let ports = device::list_ports();
        slow(t!("ports"), t);
        let t = std::time::Instant::now();
        let catalog = Catalog::load();
        slow(t!("apps and Raycast"), t);
        let port_sel =
            cfg.last_port.clone().filter(|p| ports.iter().any(|q| &q.name == p)).or_else(|| ports.iter().find(|p| p.is_console).map(|p| p.name.clone()));
        let mut app = CtnextApp {
            cfg,
            catalog,
            renderer: Renderer::new(),
            device: None,
            dev_rx,
            conn: Conn::Offline(t!("Not connected").into()),
            port_busy: false,
            history: History::default(),
            clock_check: None,
            woke_reconnect_at: f64::NEG_INFINITY,
            takeover_until: 0.0,
            ports,
            port_sel,
            serial: None,
            version: None,
            profile: 0,
            page: 0,
            selected: Some(Control::Key(0)),
            seen_used: 0,
            profile_why: String::new(),
            log: VecDeque::new(),
            pressed: HashSet::new(),
            flash: HashMap::new(),
            leds: [[0; 3]; 8],
            engine,
            seen_gen: 0,
            knob_rot: [0.0; 7],
            wheel_note: (String::new(), String::new()),
            textures: HashMap::new(),
            preview_dirty: true,
            front_app,
            other_app: None,
            fresh: None,
            was_front: false,
            fresh_until: 0.0,
            perm_ok: screenshot.is_some() || actions::has_input_permission(),
            last_perm_check: 0.0,
            last_connect_try: -10.0,
            save_at: None,
            screenshot,
            frame: 0,
            shot: Arc::new(Mutex::new(None)),
            shot_requested: false,
            tray: None,
            update: None,
            update_logged: None,
            flags: Arc::new(tray::TrayFlags::default()),
            settings_open: false,
            backups: None,
            incoming: None,
            own_clip: None,
            save_failed: None,
            quit_question: false,
            wheel_edit: None,
            help_shown: false,
            about_shown: false,
            plugins: Default::default(),
            inspector: Default::default(),
            renaming: None,
            knob_renaming: None,
            wheel_renaming: None,
            wheel_dragging: None,
            group_renaming: None,
            rename_focus: false,
            dragging: None,
            moving: None,
            move_ask: None,
            app_icon_files: HashMap::new(),
            clock_second: 0,
            dock_applied: None,
            started: std::time::Instant::now(),
            hide_at_start: 0,
            main_visible: false,
            dock_icon_again: None,
            reactivate_at: None,
            profile_overview_open: false,
            profile_reader: crate::profile_reader::Reader::new(),
            quitting: false,
            native: None,
            smodel: Arc::new(Mutex::new(Default::default())),
            agents: None,
            agents_failed: false,
            agent_backup_at: None,
            agent_refused_at: None,
            ctrl_click: false,
            plugin_attention: (f64::NEG_INFINITY, Vec::new()),
        };
        app.log(t!("CTnext started"));
        if app.screenshot.is_none() {
            app.tray = tray::Tray::create(ctx.clone(), app.flags.clone());
            let wake = ctx.clone();
            app.update = Some(crate::update::Watch::start(app.cfg.check_updates, move || wake.request_repaint()));
            actions::KEEP_VENDOR_CLOSED.store(app.cfg.keep_logi_closed, std::sync::atomic::Ordering::Relaxed);
            actions::watch_vendor_service();
            if app.tray.is_none() {
                app.log(t!("The menu bar icon could not be made"));
            }
            if app.tray.is_some() && !app.cfg.show_window_at_start {
                // eframe shows the window after its first frame no matter what;
                // keep it invisible until it is put away again
                app.hide_at_start = 1;
                set_main_alpha(0.0);
            }
            app.apply_dock();
            // keep the login item pointing at this copy of the program
            if app.cfg.start_at_login {
                let _ = actions::set_start_at_login(true);
            }
            app.cfg.start_at_login = actions::starts_at_login();
        }
        // the first time: show what CTnext is
        app.help_shown = app.cfg.help_open && app.screenshot.is_none();
        if app.screenshot.is_none() {
            let c = cc.egui_ctx.clone();
            crate::menubar::install(move || c.request_repaint());
        }
        if app.screenshot.is_some() {
            app.log(t!("Demo view: no device used"));
            // CTNEXT_SHOT_WHEEL=1: show the wheel editor (for checking it)
            // (CTNEXT_SHOT_WHEEL=plain: the plain wheel)
            // CTNEXT_SHOT_BLOCK=1: key 2 of this page as a block of 2 × 2, selected
            if std::env::var("CTNEXT_SHOT_BLOCK").is_ok() {
                let (pi, pg) = (app.profile, app.page);
                if let Some(k) = app.cfg.profiles[pi].pages.get_mut(pg).and_then(|p| p.keys.get_mut(1)) {
                    k.block = crate::config::Block { w: 2, h: 2, fit: false };
                    // =plugin: with a plug-in action (its picture settings show)
                    if std::env::var("CTNEXT_SHOT_BLOCK").as_deref() == Ok("plugin") {
                        k.action = Action::Plugin { plugin: "music-assistant".into(), action: "cover".into(), params: Default::default(), page: None };
                    }
                }
                app.selected = Some(Control::Key(1));
                app.push_settings();
                app.preview_dirty = true;
            }
            if let Ok(how) = std::env::var("CTNEXT_SHOT_WHEEL") {
                app.selected = Some(Control::Wheel);
                app.wheel_edit = if how == "plain" { None } else { app.engine.live.lk().wheel_page.or((!app.prof().wheel_pages.is_empty()).then_some(0)) };
            }
        }
        app
    }

    fn log(&mut self, s: impl Into<String>) {
        let s = s.into();
        if self.log.back() == Some(&s) {
            return;
        }
        crate::util::logfile::write(&s);
        self.log.push_back(s);
        while self.log.len() > 300 {
            self.log.pop_front();
        }
    }

    /// The console CTnext is for now: the one chosen in Settings, else the one that is
    /// (or was last) connected.
    pub(super) fn model(&self) -> protocol::Model {
        self.cfg.model_choice.unwrap_or(self.cfg.last_model)
    }

    fn prof(&self) -> &Profile {
        &self.cfg.profiles[self.profile]
    }

    /// Commands from the macOS menu bar, and which of its items can be used now.
    fn menu_bar(&mut self, ctx: &egui::Context, now: f64) {
        use crate::menubar::{Cmd, set_enabled, set_title, take};
        // while you type in the main window, undo/copy/paste belong to the text field;
        // in a native window (Inspector, Settings, Plug-ins) the items act on its text
        let typing = ctx.egui_wants_keyboard_input();
        let native = crate::menubar::native_key_window();
        set_enabled(Cmd::Undo, native || (self.history.can_undo() && !typing));
        set_enabled(Cmd::Redo, native || (self.history.can_redo() && !typing));
        set_enabled(Cmd::Copy, native || (self.selected.is_some() && !typing));
        set_enabled(Cmd::Paste, native || (self.selected.is_some() && !typing));
        set_enabled(Cmd::Cut, native);
        set_enabled(Cmd::SelectAll, native);
        set_title(Cmd::Copy, if native { t!("Copy") } else { t!("Copy Button") });
        set_title(Cmd::Paste, if native { t!("Paste") } else { t!("Paste Button") });
        set_enabled(Cmd::Lightroom, self.prof().app.contains("Lightroom"));
        // (no Final Cut Pro on this Mac: no set to make for it)
        set_enabled(Cmd::FinalCutSet, self.catalog.apps.iter().any(|a| a.path.contains("Final Cut Pro")));
        for cmd in take() {
            match cmd {
                Cmd::About => self.about_shown = true,
                Cmd::Settings => self.settings_open = true,
                Cmd::Quit => self.flags.quit.store(true, std::sync::atomic::Ordering::SeqCst),
                Cmd::Export => self.export_profile(),
                Cmd::Import => self.import_profile(now),
                Cmd::ImportOriginal => self.import_original(now),
                Cmd::AddBasics => self.add_basics(now),
                Cmd::FinalCutSet => self.final_cut_set(now),
                Cmd::PremiereKeys => self.premiere_keys(now),
                Cmd::PremiereLink => self.premiere_link(now),
                Cmd::Backups => self.backups = Some(crate::config::backup::list()),
                Cmd::Rescan => {
                    self.catalog = Catalog::load();
                    let (a, r, sc) = (self.catalog.apps.len(), self.catalog.rc_cmds.len(), self.catalog.rc_scripts.len());
                    self.log(t!("Found {a} apps, {r} Raycast commands and {sc} scripts", a = a, r = r, sc = sc));
                }
                Cmd::Undo => self.undo(now),
                Cmd::StopMacros => self.stop_macros(),
                Cmd::Redo => self.redo(now),
                Cmd::Copy => {
                    if let Some(c) = self.selected {
                        self.copy_control(c)
                    }
                }
                // only in native windows, where the menu bar sends them on itself
                Cmd::Cut | Cmd::SelectAll => {}
                Cmd::Paste => {
                    if let Some(c) = self.selected {
                        self.paste_control(c, now)
                    }
                }
                Cmd::Brighter | Cmd::Darker => {
                    let step: i32 = if cmd == Cmd::Brighter { 1 } else { -1 };
                    self.cfg.brightness = (self.cfg.brightness as i32 + step).clamp(0, 10) as u8;
                    self.engine.send(EngineIn::Brightness(self.cfg.brightness));
                    self.save_at = Some(now + 1.0);
                }
                Cmd::LampsBrighter | Cmd::LampsDarker => {
                    let step: i32 = if cmd == Cmd::LampsBrighter { 5 } else { -5 };
                    self.cfg.lamp_brightness = (self.cfg.lamp_brightness as i32 + step).clamp(0, 100) as u8;
                    self.push_settings();
                    self.engine.send(EngineIn::Redraw);
                    self.save_at = Some(now + 1.0);
                }
                Cmd::Help => self.help_shown = true,
                Cmd::Plugins => self.plugins.open = true,
                Cmd::KeepLogiClosed => self.flags.keep_logi.store(true, std::sync::atomic::Ordering::SeqCst),
                Cmd::Inspector => self.inspector.toggle = true,
                Cmd::Lightroom => self.profile_reader.open = true,
                Cmd::Log => {
                    let _ = std::process::Command::new("open").arg(crate::util::logfile::path()).spawn();
                }
            }
            ctx.request_repaint();
        }
    }

    /// The knob page the console shows, as an index into this window's profile. The
    /// console can switch profiles (following the app in front) while the window draws.
    /// The newer CTnext that is out, when looking for one is on and one was found.
    fn newer_version(&self) -> Option<String> {
        // (CTNEXT_SHOT_NEWER=0.99.0: a screenshot of how the window says it; a screenshot
        // run never asks the network)
        if self.screenshot.is_some() {
            return std::env::var("CTNEXT_SHOT_NEWER").ok().filter(|v| v.len() <= 20);
        }
        self.update.as_ref().and_then(|u| u.found())
    }

    fn knob_bank(&self) -> usize {
        let n = self.prof().knob_pages().len();
        self.engine.live.lk().knob_page.min(n.saturating_sub(1))
    }

    fn prof_mut(&mut self) -> &mut Profile {
        &mut self.cfg.profiles[self.profile]
    }

    /// Something in the settings changed: hand it to the console worker.
    /// Saves the settings now: the one way to save (autosave, closing the window,
    /// stopping). A failure stays shown and is tried again in 10 seconds.
    fn save_settings(&mut self, now: f64) -> bool {
        let result = self.cfg.save();
        let ok = result.is_ok();
        let (at, failed, line) = after_save(result, self.save_failed.take(), now);
        self.save_at = at;
        self.save_failed = failed;
        if let Some(line) = line {
            self.log(line);
        }
        ok
    }

    /// Stop CTnext: only once the settings are safely saved. If saving fails, CTnext
    /// keeps running and asks (see `quit_window`).
    fn try_quit(&mut self, ctx: &egui::Context, now: f64) {
        match quit_step(self.save_settings(now)) {
            QuitStep::Stop => self.quit_now(),
            QuitStep::Ask => {
                crate::util::logfile::write(&t!("Quitting postponed: not saved ({p0})", p0 = self.save_failed.clone().unwrap_or_default()));
                self.quit_question = true;
                tray::show_window(ctx);
            }
        }
    }

    /// Starts CTnext afresh (e.g. for another language): saves, stops this copy
    /// properly, and only then a small helper opens CTnext again (it waits until this
    /// process is gone, so nothing is stopped by force).
    fn restart(&mut self, now: f64) {
        let app = std::env::current_exe().ok().and_then(|exe| exe.ancestors().find(|p| p.extension().is_some_and(|x| x == "app")).map(|p| p.to_path_buf()));
        let Some(app) = app else {
            return self.log(t!("Restart CTnext yourself to use the new language"));
        };
        if !self.save_settings(now) {
            return self.log(t!("Not restarted: the settings could not be saved"));
        }
        let pid = std::process::id();
        let helper = std::process::Command::new("/bin/sh")
            .args(["-c", "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; open \"$2\"", "ctnext-restart"])
            .arg(pid.to_string())
            .arg(&app)
            .spawn();
        match helper {
            Ok(_) => self.quit_now(),
            Err(e) => self.log(t!("Not restarted: {e}", e = e)),
        }
    }

    fn quit_now(&mut self) -> ! {
        self.quitting = true;
        crate::plugins::stop_all();
        actions::release_all();
        // release the console (sends its "goodbye") and stop for real
        self.device = None;
        // (and the door for agents: its socket goes with it)
        self.agents = None;
        std::thread::sleep(std::time::Duration::from_millis(200));
        std::process::exit(0);
    }

    /// "Niet opgeslagen": try again, stop anyway, or keep CTnext running.
    fn quit_window(&mut self, ctx: &egui::Context, now: f64) {
        if !self.quit_question {
            return;
        }
        let why = self.save_failed.clone().unwrap_or_default();
        let mut choice = 0;
        egui::Modal::new(egui::Id::unique("ctnext-quit")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(egui::RichText::new(t!("Your changes are not saved")).size(15.0).strong());
            ui.add_space(4.0);
            ui.label(t!("Saving did not work ({why}). If you quit now, you lose the changes since the last save.", why = why));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(t!("Try again")).clicked() {
                    choice = 1;
                }
                if ui.button(t!("Don't quit")).clicked() {
                    choice = 2;
                }
                if ui.button(t!("Quit without saving")).clicked() {
                    choice = 3;
                }
            });
        });
        match choice {
            1 => {
                self.quit_question = false;
                self.try_quit(ctx, now);
            }
            2 => self.quit_question = false,
            3 => {
                crate::util::logfile::write(t!("Quit without saving (chosen)"));
                self.quit_now();
            }
            _ => {}
        }
    }

    /// "Stop alle macro's": every runner sees it at once.
    fn stop_macros(&mut self) {
        crate::macros::stop_all();
        self.log(t!("All running macros stopped"));
    }

    fn changed(&mut self, now: f64) {
        self.history.edited(now);
        self.settings_changed(now);
    }

    /// A change of the settings (not of the profiles): sent on and saved, without an
    /// Undo step.
    fn settings_changed(&mut self, now: f64) {
        self.push_settings();
        self.engine.send(EngineIn::Redraw);
        self.preview_dirty = true;
        if self.screenshot.is_none() {
            self.save_at = Some(now + 0.8);
        }
    }

    fn push_settings(&mut self) {
        let mut l = self.engine.live.lk();
        // "Terug" remembers profile and page numbers: after profiles or pages were added,
        // removed or moved, those may point elsewhere, so it starts afresh
        if layout(&l.profiles) != layout(&self.cfg.profiles) {
            l.back.clear();
        }
        l.take_profiles(self.cfg.profiles.clone(), self.profile, self.page);
        keep_plugins(&self.cfg.profiles);
        settings_into(&mut l, &self.cfg);
        l.generation += 1;
    }

    /// A page dragged to another place (⌘Z puts it back).
    fn move_page(&mut self, from: usize, to: usize, now: f64) {
        if !self.prof_mut().move_page(from, to) {
            return;
        }
        self.page = crate::config::moved_index(self.page, from, to);
        self.engine.live.lk().back.clear();
        self.changed(now);
    }

    /// A profile dragged to another place (the top one is the main profile).
    fn move_profile(&mut self, from: usize, to: usize, now: f64) {
        let n = self.cfg.profiles.len();
        if from >= n || to >= n || from == to {
            return;
        }
        let p = self.cfg.profiles.remove(from);
        self.cfg.profiles.insert(to, p);
        self.profile = crate::config::moved_index(self.profile, from, to);
        self.engine.live.lk().back.clear();
        self.changed(now);
    }

    fn set_page(&mut self, p: usize) {
        self.push_settings();
        let changed = self.engine.live.lk().set_page(p);
        self.page = self.engine.live.lk().page;
        self.preview_dirty = true;
        if changed {
            self.engine.send(EngineIn::Redraw);
        }
    }

    /// ⌘Z: back to the profiles as they were before the last change.
    fn undo(&mut self, now: f64) {
        if let Some(p) = self.history.undo(&self.cfg.profiles) {
            self.restore_profiles(p, now, t!("Undone"));
        }
    }

    /// ⇧⌘Z: the change that was just undone, again.
    fn redo(&mut self, now: f64) {
        if let Some(p) = self.history.redo(&self.cfg.profiles) {
            self.restore_profiles(p, now, t!("Redone"));
        }
    }

    fn restore_profiles(&mut self, profiles: Vec<Profile>, now: f64, what: &str) {
        // the profile shown stays the one shown, wherever it is in the list now (undoing a
        // drag moves it); names are unique (see `unique_name`)
        let shown = self.prof().name.clone();
        self.cfg.profiles = profiles;
        // undo, redo or a backup can put back any arrangement: "Terug" starts afresh
        self.engine.live.lk().back.clear();
        self.profile = self.cfg.profiles.iter().position(|p| p.name == shown).unwrap_or(self.profile).min(self.cfg.profiles.len().saturating_sub(1));
        self.page = self.page.min(self.prof().pages.len().saturating_sub(1));
        self.push_settings();
        self.engine.send(EngineIn::Redraw);
        self.preview_dirty = true;
        if self.screenshot.is_none() {
            self.save_at = Some(now + 0.8);
        }
        self.log(what);
    }

    fn set_profile(&mut self, i: usize) {
        self.push_settings();
        let changed = {
            let mut l = self.engine.live.lk();
            let changed = l.set_profile(i);
            if changed {
                l.why = t!("chosen in the window").into();
                l.generation += 1;
            }
            changed
        };
        {
            let l = self.engine.live.lk();
            self.profile = l.profile;
            self.page = l.page;
        }
        self.preview_dirty = true;
        if changed {
            self.engine.send(EngineIn::Redraw);
        }
    }

    /// Copies what the worker did (page, pressed buttons, log...) into the window.
    fn sync_from_live(&mut self, now: f64) {
        let mut logs = Vec::new();
        {
            let mut l = self.engine.live.lk();
            if l.generation == self.seen_gen {
                return;
            }
            self.seen_gen = l.generation;
            self.page = l.page;
            self.profile = l.profile.min(self.cfg.profiles.len().saturating_sub(1));
            self.pressed = l.pressed.clone();
            self.profile_why = l.why.clone();
            // a control used on the console is the one to edit (Fn and keyboard mode aside)
            if let Some((c, n)) = l.last_used
                && n != self.seen_used
            {
                self.seen_used = n;
                if !matches!(c, Control::Unknown(_)) && l.fn_held_by.is_none() && l.mac_fn_by.is_none() && !l.keyboard_mode() {
                    self.selected = Some(c);
                }
            }
            self.flash = l.flash.iter().map(|(c, t)| (*c, now - t.elapsed().as_secs_f64())).collect();
            self.knob_rot = l.knob_rot;
            self.wheel_note = l.wheel_note.clone();
            self.serial = l.serial.clone();
            self.version = l.version.clone();
            for (i, led) in self.leds.iter_mut().enumerate() {
                *led = l.led_color(i);
            }
            if l.settings_changed {
                l.settings_changed = false;
                self.cfg.brightness = l.brightness;
                if self.screenshot.is_none() {
                    self.save_at = Some(now + 1.0);
                }
            }
            logs.append(&mut l.logs);
        }
        for s in logs {
            self.log(s);
        }
        self.preview_dirty = true;
    }

    // ---------- device ----------

    /// For the log: the console in use, its USB numbers and how its screens are addressed.
    fn screens_line(&self, usb: Option<(u16, u16)>) -> String {
        let model = self.model();
        let usb = usb.map(|(v, p)| format!("{v:04x}:{p:04x}")).unwrap_or_else(|| "?".into());
        let screens = if one_screen(&self.cfg, model) { t!("one large screen") } else { t!("three separate screens") };
        t!("Console: {name} (USB {usb}), screens: {screens}", name = model.name(), usb = usb, screens = screens)
    }

    fn connect(&mut self, port: String, now: f64) {
        self.last_connect_try = now;
        self.conn = Conn::Connecting(port.clone());
        self.cfg.last_port = Some(port.clone());
        // which console it is: the window draws that one from now on
        if let Some(m) = self.ports.iter().find(|p| p.name == port).and_then(|p| p.model)
            && m != self.cfg.last_model
        {
            self.cfg.last_model = m;
            self.log(t!("Console: {name}", name = m.name()));
            self.settings_changed(now);
        }
        // and whether it only knows the one large screen (the later CT)
        if let Some((vendor, product)) = self.ports.iter().find(|p| p.name == port).and_then(|p| p.usb)
            && protocol::one_screen_only(vendor, product) != self.cfg.last_one_screen
        {
            self.cfg.last_one_screen = !self.cfg.last_one_screen;
            self.settings_changed(now);
        }
        let etx = self.engine.tx.clone();
        let dev = Device::connect(port, move |m| {
            let _ = etx.send(EngineIn::Dev(m));
        });
        self.engine.send(EngineIn::Attach(dev.link()));
        self.device = Some(dev);
    }

    /// Closes the connection on purpose (not because the console went away).
    fn drop_device(&mut self) {
        // its "connection closed" comes later and is then not about any device we have
        self.device = None;
    }

    fn disconnect(&mut self) {
        self.drop_device();
        self.conn = Conn::Offline(t!("Connection lost").into());
    }

    /// Stops the vendor service and grabs the port before it restarts.
    fn take_over(&mut self, now: f64) {
        match actions::stop_vendor_service() {
            Ok(()) => self.log(t!("Logi service stopped; taking over the console")),
            Err(e) => self.log(e),
        }
        self.port_busy = false;
        self.drop_device();
        self.takeover_until = now + 6.0;
        self.last_connect_try = now - 10.0;
    }

    /// After the Mac slept the console is often reset while the old connection
    /// still looks open, so start a fresh one. The app clock stands still during
    /// sleep and the wall clock doesn't: a gap between them means we slept.
    fn check_wake(&mut self, now: f64) {
        let wall = std::time::SystemTime::now();
        if let Some((wall0, now0)) = self.clock_check {
            let slept = wall.duration_since(wall0).map(|d| d.as_secs_f64()).unwrap_or(0.0) - (now - now0);
            // (also after a short sleep, as soon as macOS says the Mac woke: see sleep_mac;
            // not twice for one wake-up, when the gap in the clock was seen first)
            let woke = crate::sleep_mac::take_reconnect() && !reconnected_lately(self.woke_reconnect_at, now);
            if slept > 10.0 || woke {
                self.woke_reconnect_at = now;
                // a closed Mac wakes every few minutes all night: in the window only with
                // "Advanced view", in the log file always
                let line = if slept > 10.0 {
                    t!("The Mac slept {p0} s; reconnecting the console", p0 = format!("{:.0}", slept))
                } else {
                    t!("The Mac slept; reconnecting the console").to_string()
                };
                if self.cfg.advanced {
                    self.log(line);
                } else {
                    crate::util::logfile::write(&line);
                }
                self.drop_device();
                self.conn = Conn::Offline(t!("Reconnecting after sleep").into());
                self.port_busy = false;
                // give the console a moment to wake up too
                self.last_connect_try = now - 1.0;
            }
        }
        self.clock_check = Some((wall, now));
    }

    fn led_color(&self, i: usize) -> [u8; 3] {
        self.leds[i]
    }

    fn poll_device(&mut self, now: f64) {
        while let Ok(msg) = self.dev_rx.try_recv() {
            match msg {
                DeviceMsg::Connected { port, .. } => {
                    self.log(t!("Connected to {port}", port = port));
                    // which console and which way of addressing its screens: a console
                    // confirms pictures for screens it does not have, so only this line
                    // shows a setting that does not fit it
                    let usb = self.ports.iter().find(|p| p.name == port).and_then(|p| p.usb);
                    self.log(self.screens_line(usb));
                    self.conn = Conn::Online(port);
                    self.port_busy = false;
                }
                // news of a connection that is no longer ours (closed on purpose, or replaced)
                DeviceMsg::Disconnected { link, .. } if self.device.as_ref().is_none_or(|d| d.link().id() != link) => {}
                DeviceMsg::Disconnected { why, busy, .. } => {
                    if !why.is_empty() {
                        self.log(why.clone());
                    }
                    self.port_busy = busy && now > self.takeover_until;
                    // the first time right away (at start the Logi service often has the
                    // console), after that at most every 20 s
                    if busy && self.cfg.take_over && (self.takeover_until == 0.0 || now > self.takeover_until + 20.0) {
                        self.take_over(now);
                    }
                    self.conn = Conn::Offline(why);
                    self.device = None;
                }
                DeviceMsg::Log(l) => self.log(l),
                DeviceMsg::InputReady | DeviceMsg::Missed => {}
            }
        }
    }

    /// Runs an action from the window (the "Probeer" buttons).
    fn run_action(&mut self, action: Action, _now: f64) {
        self.engine.send(EngineIn::Run(action));
    }

    // ---------- preview textures ----------

    fn refresh_textures(&mut self, ctx: &egui::Context) {
        if !self.preview_dirty && !self.textures.is_empty() {
            return;
        }
        // Not while the window is closed or in the Dock: without a frame to draw on, the
        // drawing library takes the new pictures in but never lets go of the old ones
        // (hundreds of MB a minute with a clock on the console, and a window that then
        // took long to open). They stay marked as changed, so they are made when it shows.
        if self.screenshot.is_none() && !self.main_visible && !self.textures.is_empty() {
            return;
        }
        let to_tex =
            |name: &str, c: &Canvas| ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied([c.w, c.h], &c.rgba), egui::TextureOptions::LINEAR);
        let (keys, strips, wheel) = {
            let l = self.engine.live.lk();
            let keys: Vec<Canvas> = (0..12).map(|i| l.key_canvas(&self.renderer, i)).collect();
            let strips = [l.strip_canvas(&self.renderer, false), l.strip_canvas(&self.renderer, true)];
            (keys, strips, l.wheel_canvas(&self.renderer))
        };
        let keys = keys.iter().enumerate().map(|(i, c)| to_tex(&format!("key{i}"), c)).collect();
        let strips = vec![to_tex("stripL", &strips[0]), to_tex("stripR", &strips[1])];
        // the screen is round: no square corners around it in the drawing
        let wheel = vec![to_tex("wheel", &crate::render::round_screen(&wheel))];
        self.textures.insert("keys", keys);
        self.textures.insert("strips", strips);
        self.textures.insert("wheel", wheel);
        self.preview_dirty = false;
    }

    // ---------- UI ----------

    fn status(&self) -> (Color32, String) {
        match &self.conn {
            Conn::Online(p) => (Color32::from_rgb(60, 210, 120), t!("Connected · {p0}", p0 = short_port(p))),
            Conn::Connecting(_) => (Color32::from_rgb(240, 190, 60), t!("Connecting…").to_string()),
            Conn::Offline(_) => (Color32::from_rgb(200, 70, 70), t!("Not connected").to_string()),
        }
    }

    /// Status without technical details, for the main view and the menu.
    fn status_short(&self) -> (Color32, String) {
        let (c, t) = self.status();
        if self.cfg.advanced { (c, t) } else { (c, t.split(" · ").next().unwrap_or("").to_string()) }
    }

    /// Keeps the macOS settings window and the app in step.
    fn sync_native(&mut self, ctx: &egui::Context, now: f64) {
        let req = {
            let mut m = self.smodel.lk();
            let req = m.changed.then(|| m.clone());
            m.changed = false;
            m.refresh_ports = false;
            m.connect_toggle = false;
            m.take_over_now = false;
            m.redraw = false;
            m.open_perms = false;
            m.restart_now = false;
            req
        };
        if let Some(r) = req {
            if r.brightness != self.cfg.brightness {
                self.cfg.brightness = r.brightness;
                self.engine.send(EngineIn::Brightness(r.brightness));
            }
            if r.start_at_login != self.cfg.start_at_login {
                self.cfg.start_at_login = r.start_at_login;
                if let Err(e) = actions::set_start_at_login(r.start_at_login) {
                    self.log(t!("Starting at login failed: {e}", e = e));
                }
            }
            if r.show_in_dock != self.cfg.show_in_dock {
                self.cfg.show_in_dock = r.show_in_dock;
                if let Some(n) = &self.native {
                    n.show();
                }
            }
            self.cfg.panel_name = r.panel_name.clone();
            if r.dock_settings_only && !self.cfg.dock_settings_only {
                // ticking "alleen als een CTnext-venster open is" implies showing the icon
                self.cfg.show_in_dock = true;
            }
            self.cfg.dock_settings_only = r.dock_settings_only;
            self.cfg.show_window_at_start = r.show_window_at_start;
            self.cfg.follow_front_app = r.follow;
            if self.cfg.advanced != r.advanced {
                self.cfg.advanced = r.advanced;
                // the console worker writes its traces only with the advanced view
                self.push_settings();
            }
            self.cfg.auto_connect = r.auto_connect;
            self.cfg.take_over = r.take_over;
            if self.cfg.combined_screen != r.combined {
                self.cfg.combined_screen = r.combined;
                let usb = self.cfg.last_port.as_ref().and_then(|port| self.ports.iter().find(|p| &p.name == port)).and_then(|p| p.usb);
                self.log(self.screens_line(usb));
            }
            let choice = match r.console {
                1 => Some(protocol::Model::Ct),
                2 => Some(protocol::Model::Live),
                _ => None,
            };
            if choice != self.cfg.model_choice {
                self.cfg.model_choice = choice;
                self.engine.send(EngineIn::Redraw);
            }
            self.cfg.vibrate = r.vibrate;
            if self.cfg.check_updates != r.check_updates {
                self.cfg.check_updates = r.check_updates;
                if let Some(u) = &self.update {
                    u.set_on(r.check_updates);
                }
            }
            if (self.cfg.show_hints, self.cfg.letter_tiles) != (r.show_hints, r.letter_tiles) {
                self.cfg.show_hints = r.show_hints;
                self.cfg.letter_tiles = r.letter_tiles;
                self.push_settings();
                self.engine.send(EngineIn::Redraw);
            }
            self.cfg.wheel_ring = r.wheel_ring;
            if self.cfg.lamp_brightness != r.lamp_brightness {
                self.cfg.lamp_brightness = r.lamp_brightness;
                self.push_settings();
                self.engine.send(EngineIn::Redraw);
            }
            if self.cfg.ignore_helpers != r.ignore_helpers || self.cfg.helper_apps.join(", ") != r.helper_apps {
                self.cfg.ignore_helpers = r.ignore_helpers;
                self.cfg.helper_apps = r.helper_apps.split(',').map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
                self.push_settings();
            }
            if let Some(p) = r.port_index.and_then(|i| self.ports.get(i)) {
                self.port_sel = Some(p.name.clone());
            }
            if r.refresh_ports {
                self.ports = device::list_ports();
            }
            if r.connect_toggle {
                if self.device.is_some() {
                    self.disconnect();
                } else if let Some(p) = self.port_sel.clone() {
                    self.connect(p, now);
                }
            }
            if r.take_over_now {
                self.take_over(now);
            }
            if r.redraw {
                self.engine.send(EngineIn::Redraw);
            }
            if r.open_perms {
                actions::open_permission_settings();
            }
            self.cfg.language = r.language.clone();
            if self.cfg.agent_access != r.agent_access {
                self.cfg.agent_access = r.agent_access;
                // switched on again: a failed try is tried once more
                self.agents_failed = false;
            }
            // settings, not profiles: nothing for Undo (an empty step would undo nothing)
            self.settings_changed(now);
            if r.restart_now {
                self.restart(now);
            }
        }
        // what the window should show now
        let (_, status) = self.status();
        let product = self
            .port_sel
            .as_ref()
            .and_then(|p| self.ports.iter().find(|q| &q.name == p))
            .map(|q| q.label.split(" (").next().unwrap_or("").to_string())
            .unwrap_or_default();
        let snapshot = {
            let mut m = self.smodel.lk();
            m.panel_name = self.cfg.panel_name.clone();
            m.brightness = self.cfg.brightness;
            m.start_at_login = self.cfg.start_at_login;
            m.show_in_dock = self.cfg.show_in_dock;
            m.dock_settings_only = self.cfg.dock_settings_only;
            m.show_window_at_start = self.cfg.show_window_at_start;
            m.follow = self.cfg.follow_front_app;
            m.advanced = self.cfg.advanced;
            m.auto_connect = self.cfg.auto_connect;
            m.take_over = self.cfg.take_over;
            m.combined = self.cfg.combined_screen;
            m.console = match self.cfg.model_choice {
                None => 0,
                Some(protocol::Model::Ct) => 1,
                Some(protocol::Model::Live) => 2,
            };
            m.one_screen_only = !self.model().has_lower_half();
            m.screens_fixed = screens_fixed(&self.cfg, self.model());
            m.vibrate = self.cfg.vibrate;
            m.show_hints = self.cfg.show_hints;
            m.language = self.cfg.language.clone();
            m.agent_access = self.cfg.agent_access;
            m.letter_tiles = self.cfg.letter_tiles;
            m.check_updates = self.cfg.check_updates;
            m.wheel_ring = self.cfg.wheel_ring;
            m.lamp_brightness = self.cfg.lamp_brightness;
            m.ignore_helpers = self.cfg.ignore_helpers;
            m.helper_apps = self.cfg.helper_apps.join(", ");
            m.ports = self.ports.iter().map(|p| p.label.clone()).collect();
            m.port_index = self.port_sel.as_ref().and_then(|s| self.ports.iter().position(|p| &p.name == s));
            m.status = status;
            m.online = self.device.is_some();
            m.product = product;
            m.serial = self.serial.clone().unwrap_or_default();
            m.firmware = self.version.clone().unwrap_or_default();
            m.port = self.port_sel.clone().unwrap_or_default();
            m.perm_ok = self.perm_ok;
            m.clone()
        };
        if self.settings_open
            && self.screenshot.is_none()
            && let Some(mtm) = objc2::MainThreadMarker::new()
        {
            self.settings_open = false;
            if self.native.is_none() {
                let c = ctx.clone();
                self.native = Some(crate::settings_mac::NativeSettings::new(mtm, self.smodel.clone(), move || c.request_repaint()));
            }
            if let Some(n) = &self.native {
                n.show();
            }
        }
        if let Some(n) = &mut self.native
            && n.is_visible()
        {
            n.refresh(&snapshot);
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// Show the Dock icon based on the two settings. While "Alleen als een CTnext-venster
    /// open is" is on, the icon only shows while the main or settings window is open;
    /// otherwise it follows "Toon icoon in het Dock". Only talks to macOS when the
    /// state actually changes.
    fn apply_dock(&mut self) {
        // the demo/screenshot run never touched the Dock before; keep it that way
        if self.screenshot.is_some() {
            return;
        }
        // the Plug-ins window counts as a settings window too
        let settings_open = self.native.as_ref().is_some_and(|n| n.is_visible()) || self.plugins_visible();
        // "Alleen als een CTnext-venster open is" works on its own: with it on, the icon
        // follows the settings window, whatever "Toon icoon in het Dock" says.
        // A Mac app with a window open has its menu bar (and Dock icon); without a
        // window CTnext lives in the menu-bar icon, unless the Dock icon is wanted always.
        // a minimised main window counts as open: its Dock thumbnail is how you get it back
        let minimised = main_window_minimised();
        let dock = settings_open || self.main_visible || minimised || (self.cfg.show_in_dock && !self.cfg.dock_settings_only);
        if self.dock_applied != Some(dock) {
            self.dock_applied = Some(dock);
            tray::set_dock_visible(dock || self.tray.is_none());
            // (only when a window of ours opens: never take the focus at start-up)
            if dock && self.tray.is_some() && (settings_open || self.main_visible) {
                // macOS only gives the menu bar to an app that becomes active after this
                // switch: let go for a moment and take it again (see `hand_focus_to_dock`)
                tray::hand_focus_to_dock();
                self.reactivate_at = Some(self.started.elapsed().as_secs_f64() + 0.15);
            }
            // the Dock builds its tile a moment later; set the picture once more then
            self.dock_icon_again = dock.then(|| self.started.elapsed().as_secs_f64() + 0.6);
        }
        if let Some(t) = self.reactivate_at
            && self.started.elapsed().as_secs_f64() >= t
        {
            self.reactivate_at = None;
            tray::activate_app();
        }
        if let Some(t) = self.dock_icon_again
            && self.started.elapsed().as_secs_f64() >= t
        {
            self.dock_icon_again = None;
            tray::refresh_dock_icon();
        }
    }
}

/// "CTnext" -> "c t n e x t", like letters printed on the console.
fn spaced(name: &str) -> String {
    let n = if name.trim().is_empty() { "CTnext" } else { name.trim() };
    n.to_lowercase().chars().map(String::from).collect::<Vec<_>>().join(" ")
}

fn short_port(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

/// One row of a Mac-style sidebar list: icon or colour dot, name, rounded highlight.
fn sidebar_row(ui: &mut egui::Ui, selected: bool, icon: Option<&egui::TextureHandle>, dot: Option<Color32>, text: &str) -> egui::Response {
    // click to choose, hold and drag to move
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(rect, 6.0, accent().linear_multiply(0.8));
    } else if resp.hovered() {
        painter.rect_filled(rect, 6.0, Color32::from_white_alpha(12));
    }
    let mut x = rect.left() + 8.0;
    if let Some(t) = icon {
        let r = Rect::from_center_size(Pos2::new(x + 9.0, rect.center().y), Vec2::splat(18.0));
        painter.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        x += 26.0;
    }
    if let Some(c) = dot {
        painter.circle_filled(Pos2::new(x + 5.0, rect.center().y), 5.0, c);
        x += 18.0;
    }
    painter.text(
        Pos2::new(x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        FontId::proportional(13.5),
        if selected { Color32::WHITE } else { Color32::from_gray(225) },
    );
    resp
}

/// While a row is dragged: where it would land (shown as a line), and on release
/// the move (from, to). `rows`: the rows' index and place on screen.
fn drag_rows(ui: &egui::Ui, from: usize, rows: &[(usize, Rect)]) -> Option<(usize, usize)> {
    let pointer = ui.ctx().pointer_interact_pos()?;
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    // the gap it would go in: before the first row whose middle is below the pointer
    let slot = rows.iter().position(|(_, r)| pointer.y < r.center().y).unwrap_or(rows.len());
    let y = match rows.get(slot) {
        Some((_, r)) => r.top() - 1.0,
        None => rows.last().map(|(_, r)| r.bottom() + 1.0)?,
    };
    let (left, right) = rows.first().map(|(_, r)| (r.left(), r.right()))?;
    ui.ctx()
        .layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("drag-line")))
        .line_segment([Pos2::new(left, y), Pos2::new(right, y)], Stroke::new(2.0, accent()));
    if !ui.input(|i| i.pointer.any_released()) {
        return None;
    }
    let slot_index = rows.get(slot).map(|(i, _)| *i).unwrap_or_else(|| rows.last().map(|(i, _)| i + 1).unwrap_or(0));
    let to = if slot_index > from { slot_index - 1 } else { slot_index };
    Some((from, to))
}

/// A heading like macOS sidebars and inspectors: small, bold, grey.
fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(title).size(11.5).strong().color(Color32::from_gray(150)));
    ui.add_space(2.0);
}

/// The look of a Mac app: the system font (SF Pro) at Mac sizes, the macOS
/// accent colour, macOS dark greys, rounded controls and buttons big enough to hit.
fn mac_look(ctx: &egui::Context) {
    use egui::{FontFamily, FontId, TextStyle};
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read("/System/Library/Fonts/SFNS.ttf") {
        fonts.font_data.insert("sf".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "sf".into());
    }
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = egui::Visuals::dark();
    let v = &mut style.visuals;
    v.panel_fill = PANEL;
    v.window_fill = Color32::from_rgb(44, 44, 46);
    v.extreme_bg_color = Color32::from_rgb(28, 28, 30);
    v.faint_bg_color = Color32::from_rgb(48, 48, 50);
    v.selection.bg_fill = accent().linear_multiply(0.75);
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = accent();
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    for (w, fill) in [
        (&mut v.widgets.inactive, Color32::from_rgb(70, 70, 73)),
        (&mut v.widgets.hovered, Color32::from_rgb(84, 84, 88)),
        (&mut v.widgets.active, Color32::from_rgb(98, 98, 102)),
        (&mut v.widgets.open, Color32::from_rgb(84, 84, 88)),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.corner_radius = CornerRadius::same(6);
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke.color = Color32::from_gray(235);
    }
    v.widgets.noninteractive.fg_stroke.color = Color32::from_gray(225);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(56, 56, 58));
    // as in Mac apps: labels and headings are not text you can select
    style.interaction.selectable_labels = false;
    let sp = &mut style.spacing;
    sp.item_spacing = Vec2::new(8.0, 8.0);
    sp.button_padding = Vec2::new(12.0, 5.0);
    sp.interact_size = Vec2::new(40.0, 28.0);
    sp.combo_height = 400.0;
    sp.window_margin = egui::Margin::same(14);
    style.text_styles = [
        (TextStyle::Heading, FontId::new(17.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(11.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
    ]
    .into();
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// Turns a Control-click (Control alone, as macOS has it) into a right-click: the press,
/// and its release also when Control was let go first. `held`: one is going on.
fn ctrl_click_menus(events: &mut [egui::Event], held: &mut bool) {
    for e in events.iter_mut() {
        if let egui::Event::PointerButton { button, pressed, modifiers, .. } = e
            && *button == egui::PointerButton::Primary
        {
            if *pressed {
                *held = modifiers.ctrl && !modifiers.mac_cmd && !modifiers.alt && !modifiers.shift;
            }
            if *held {
                *button = egui::PointerButton::Secondary;
                if !*pressed {
                    *held = false;
                }
            }
        }
    }
}

impl eframe::App for CtnextApp {
    /// On a Mac a Control-click is a right-click: the window's menus open with it too.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        ctrl_click_menus(&mut raw_input.events, &mut self.ctrl_click);
    }

    /// Quitting another way than through CTnext's own Quit (the Dock's menu, logging out,
    /// shutting down): what waits to be saved is saved, nothing stays held for the Mac
    /// and the plug-ins and the console are let go of, as `quit_now` does.
    fn on_exit(&mut self) {
        if self.quitting || self.screenshot.is_some() {
            return;
        }
        self.quitting = true;
        if self.save_at.is_some() || self.save_failed.is_some() {
            let now = self.started.elapsed().as_secs_f64();
            if !self.save_settings(now) {
                crate::util::logfile::write(&t!("Quit without saving: {p0}", p0 = self.save_failed.clone().unwrap_or_default()));
            }
        }
        crate::plugins::stop_all();
        actions::release_all();
        self.device = None;
        self.agents = None;
    }

    /// Runs every pass, also while the main window is hidden (eframe then skips
    /// `ui`). Everything that must keep working from the menu bar lives here:
    /// menu requests, the console, saving, the settings window and the Dock icon.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let ctx = ctx.clone();
        // egui's clock stands still while the window is hidden; use our own
        let now = self.started.elapsed().as_secs_f64();
        self.menu_bar(&ctx, now);
        if crate::actions::SHOW_WINDOW.swap(false, std::sync::atomic::Ordering::SeqCst) {
            tray::show_window(&ctx);
        }
        // which key makes which character: asked here, on the main thread
        crate::keyboard_mac::refresh(now);
        let front = self.front_app.lk().clone();
        let own = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let is_front = front.as_ref().is_some_and(|f| is_self(f, &own));
        self.other_app = other_app(self.other_app.take(), front, &own);
        // back in CTnext: the profile just made, for a moment (the console's worker may
        // still be switching to the profile of CTnext itself)
        if is_front && !self.was_front {
            self.fresh_until = now + 2.0;
        }
        self.was_front = is_front;
        let names: Vec<&str> = self.cfg.profiles.iter().map(|p| p.name.as_str()).collect();
        if let Some(to) = back_to_fresh(self.fresh.as_deref(), &names, self.profile, is_front && now < self.fresh_until) {
            self.set_profile(to);
        }
        // a native window of its own: it must answer also while the main window is closed
        self.plugins_window(&ctx, now);
        self.agent_calls(&ctx, now);
        // (here, not in ui(): an agent can change the profiles while the window is hidden,
        // and ui() does not run then; that change could not be undone otherwise)
        self.history.settle(&self.cfg.profiles, now);

        if self.screenshot.is_none() && self.hide_at_start > 0 {
            // eframe always shows the window after its first frame; put it away
            // again when "Open dit venster bij het starten" is off
            self.hide_at_start += 1;
            if self.hide_at_start >= 3 {
                self.hide_at_start = 0;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                restore_main_alpha();
            } else {
                ctx.request_repaint();
            }
        }
        if tray::TrayFlags::take(&self.flags.settings) {
            self.settings_open = true;
        }
        if tray::TrayFlags::take(&self.flags.keep_logi) {
            self.cfg.keep_logi_closed = !self.cfg.keep_logi_closed;
            self.save_at = Some(now + 1.0);
            self.log(if self.cfg.keep_logi_closed {
                t!("Logi Plugin Service is kept closed (Logi Options+ and your mouse are left alone)")
            } else {
                t!("Logi Plugin Service is left alone: you can try it now")
            });
        }
        actions::KEEP_VENDOR_CLOSED.store(self.cfg.keep_logi_closed, std::sync::atomic::Ordering::Relaxed);
        crate::menubar::set_checked(crate::menubar::Cmd::KeepLogiClosed, self.cfg.keep_logi_closed);
        if tray::TrayFlags::take(&self.flags.stop_macros) {
            self.stop_macros();
        }
        if tray::TrayFlags::take(&self.flags.show) {
            self.hide_at_start = 0;
            restore_main_alpha();
        }
        if tray::TrayFlags::take(&self.flags.quit) {
            self.try_quit(&ctx, now);
        }
        // The red close button only hides the window; CTnext keeps running in the menu bar.
        if self.tray.is_some() && !self.quitting && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            if self.save_at.is_some() {
                self.save_settings(now);
            }
        }
        let newer = self.newer_version();
        if newer.is_some() && newer != self.update_logged {
            self.log(t!("Version {p0} of CTnext is available", p0 = newer.clone().unwrap_or_default()));
            self.update_logged = newer.clone();
        }
        if self.tray.is_some() {
            let (_, status) = self.status_short();
            let profile = self.cfg.profiles.get(self.profile).map(|p| p.name.clone()).unwrap_or_default();
            if let Some(t) = &mut self.tray {
                t.update(&status, &profile, self.cfg.keep_logi_closed, newer.as_deref());
            }
        }
        self.poll_device(now);
        self.sync_from_live(now);

        if self.screenshot.is_none() {
            // auto connect
            self.check_wake(now);
            let taking_over = now < self.takeover_until;
            // a busy port (the Logi service has it) is tried again now and then
            let retry = if taking_over {
                0.25
            } else if self.port_busy {
                15.0
            } else {
                3.0
            };
            if (self.cfg.auto_connect || taking_over) && self.device.is_none() && now - self.last_connect_try > retry {
                self.last_connect_try = now;
                self.ports = device::list_ports();
                if let Some(p) = self.ports.iter().find(|p| p.is_console).map(|p| p.name.clone()) {
                    self.port_sel = Some(p.clone());
                    self.connect(p, now);
                }
            }
            if now - self.last_perm_check > 3.0 {
                self.last_perm_check = now;
                self.perm_ok = actions::has_input_permission();
            }
            if let Some(t) = self.save_at
                && now >= t
            {
                self.save_settings(now);
            }
        }
        self.sync_native(&ctx, now);
        // the main window counts as open once the start-up hiding is done
        // (ask macOS whether it is on screen: egui calls a covered window "not visible",
        // which made the Dock icon go and macOS put the window away with it)
        self.main_visible = self.hide_at_start == 0 && main_window_shown();
        self.apply_dock();
        // the drawing on screen: plug-ins keep its values up to date (also without a console)
        let shown = self.main_visible && self.screenshot.is_none();
        if self.engine.live.lk().drawing_shown != shown {
            self.engine.live.lk().drawing_shown = shown;
            self.engine.send(EngineIn::Redraw);
        }

        // keep the console poll alive, also while the window is hidden
        let animating = self.flash.values().any(|t| now - t < 0.2) || now < self.takeover_until;
        if animating || self.screenshot.is_some() {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = self.started.elapsed().as_secs_f64();
        self.frame += 1;

        capture_recording(&ctx);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
            self.settings_open = true;
        }
        // ⌘C / ⌘V on the chosen control, unless a text field is busy
        if !ctx.egui_wants_keyboard_input()
            && let Some(c) = self.selected
        {
            let (copy, paste) =
                ctx.input(|i| (i.events.iter().any(|e| matches!(e, egui::Event::Copy)), i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))));
            if copy {
                self.copy_control(c);
            }
            if paste {
                self.paste_control(c, now);
            }
            // ⌫ or ⌦ empties it, as Delete in its right-click menu
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace) || i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)) {
                self.clear_control(c, now);
            }
        }
        // ⌘Z / ⇧⌘Z, unless a text field is busy (it has its own undo)
        if !ctx.egui_wants_keyboard_input() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z)) {
                self.redo(now);
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
                self.undo(now);
            }
        }
        // a clock on the console: keep the picture in the window current too
        let tick = self.engine.live.lk().clock_tick();
        if let Some(every) = tick {
            let second = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            if second != self.clock_second {
                self.clock_second = second;
                self.preview_dirty = true;
            }
            ctx.request_repaint_after(every.min(std::time::Duration::from_secs(1)));
        }
        // light up the LEDs of round buttons after a page change
        let slow = crate::util::logfile::slow;
        let whole = std::time::Instant::now();
        let t = std::time::Instant::now();
        self.refresh_textures(&ctx);
        slow(t!("pictures for the window"), t);

        // the Inspector's room at the right, over the full height (it lies there, a panel
        // of its own against the window's side)
        if let Some(w) = self.inspector_room() {
            egui::Panel::right("inspector-room").resizable(false).exact_size(w).frame(egui::Frame::new().fill(PANEL)).show(ui, |_| {});
        }
        egui::Panel::top("top")
            .exact_size(30.0)
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(10, 0)))
            .show(ui, |ui| self.top_bar(ui, now));
        if self.has_warning() {
            egui::Panel::top("warning")
                .frame(egui::Frame::new().fill(Color32::from_rgb(255, 196, 70)).inner_margin(egui::Margin::symmetric(14, 6)))
                .show(ui, |ui| self.warning_bar(ui, now));
        }
        if self.cfg.advanced {
            egui::Panel::bottom("log")
                .resizable(true)
                .default_size(130.0)
                .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(10, 6)))
                .show(ui, |ui| self.log_panel(ui));
        }
        egui::Panel::left("left").resizable(false).exact_size(250.0).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::same(10))).show(
            ui,
            |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.left_panel(ui, now));
            },
        );
        // (what is chosen in the drawing is edited in the Inspector, a window of its own)
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ui, |ui| {
            let t = std::time::Instant::now();
            self.device_view(ui, now);
            slow(t!("drawing of the console"), t);
        });
        self.sync_native(&ctx, now);
        self.backups_window(&ctx, now);
        self.incoming_window(now);
        self.quit_window(&ctx, now);
        self.help_window(&ctx, now);
        let t = std::time::Instant::now();
        self.inspector_window(&ctx, now);
        slow(t!("Inspector"), t);
        self.move_question(&ctx, now);
        let mut about = self.about_shown;
        egui::Window::new(t!("About CTnext")).open(&mut about).collapsible(false).resizable(false).show(&ctx, |ui| {
            ui.label(egui::RichText::new(format!("CTnext {}", env!("CARGO_PKG_VERSION"))).size(17.0).strong());
            ui.label(t!("Control for the Loupedeck CT, without Logitech's software."));
            ui.label(egui::RichText::new(t!("What is new is in CHANGELOG.md.")).small().color(Color32::GRAY));
        });
        self.about_shown = about;
        self.profile_reader.show(&ctx);
        slow(t!("a frame of the window"), whole);
        if self.frame == 1 {
            slow(t!("from making the window to its first frame"), self.started);
        }

        if let Some(path) = self.screenshot.clone() {
            if self.frame >= 120 && !self.shot_requested {
                self.shot_requested = true;
                let slot = self.shot.clone();
                let c2 = ctx.clone();
                ctx.request_screenshot(move |img| {
                    *slot.lk() = Some(img);
                    c2.request_repaint();
                });
            }
            let img = self.shot.lk().take();
            if let Some(img) = img {
                if let Err(e) = save_png(&path, &img) {
                    eprintln!("{}", t!("Saving the screenshot failed: {e}", e = e));
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

fn save_png(path: &str, img: &egui::ColorImage) -> Result<(), String> {
    if let Some(dir) = std::path::Path::new(path).parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let [w, h] = img.size;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    let data: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
    writer.write_image_data(&data).map_err(|e| e.to_string())?;
    Ok(())
}

/// Whether this is the main CTnext window. Its title alone is not enough: the
/// menu bar icon lives in a window of its own that may carry the same name.
pub(crate) fn is_main_window(w: &objc2_app_kit::NSWindow) -> bool {
    w.title().to_string() == "CTnext" && w.level() == objc2_app_kit::NSNormalWindowLevel
}

/// Sets the see-through level of the main CTnext window (macOS).
fn set_main_alpha(alpha: f64) {
    let Some(mtm) = objc2::MainThreadMarker::new() else { return };
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    for w in app.windows().iter() {
        if is_main_window(&w) {
            w.setAlphaValue(alpha);
        }
    }
}

/// Whether the main CTnext window is open (ordered in and not minimised),
/// even when other apps cover it.
fn main_window_shown() -> bool {
    let Some(mtm) = objc2::MainThreadMarker::new() else { return false };
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    app.windows().iter().any(|w| is_main_window(&w) && w.isVisible() && !w.isMiniaturized())
}

/// Whether the main CTnext window is minimised to the Dock.
fn main_window_minimised() -> bool {
    let Some(mtm) = objc2::MainThreadMarker::new() else { return false };
    objc2_app_kit::NSApplication::sharedApplication(mtm).windows().iter().any(|w| is_main_window(&w) && w.isMiniaturized())
}

fn restore_main_alpha() {
    set_main_alpha(1.0);
}

/// The settings the console's engine works with, at the start and after every change
/// (one list: "Advanced view" was once left out at the start, so its traces only
/// came after the setting was changed again).
/// Are the keys and strips one screen? By the setting, and always on a Live and on a
/// console that only knows that one (the setting is then shown on, and greyed out).
fn one_screen(cfg: &Config, model: protocol::Model) -> bool {
    cfg.combined_screen || screens_fixed(cfg, model)
}

/// The console leaves no choice between one large screen and three separate ones.
fn screens_fixed(cfg: &Config, model: protocol::Model) -> bool {
    // (a console chosen by hand as a CT while another one was last connected: its own
    // setting counts again)
    !model.has_lower_half() || (cfg.last_one_screen && cfg.model_choice.is_none())
}

fn settings_into(l: &mut Live, cfg: &Config) {
    l.model = cfg.model_choice.unwrap_or(cfg.last_model);
    l.combined = one_screen(cfg, l.model);
    l.follow = cfg.follow_front_app;
    l.trace = cfg.advanced;
    l.vibrate = cfg.vibrate;
    // (a damaged or hand-typed number stays inside what a rim can be)
    l.ghost_rim = cfg.ghost_rim.clamp(*crate::config::GHOST_RIM_RANGE.start(), *crate::config::GHOST_RIM_RANGE.end());
    l.show_hints = cfg.show_hints;
    l.letter_tiles = cfg.letter_tiles;
    l.wheel_ring = cfg.wheel_ring;
    l.lamp_brightness = cfg.lamp_brightness;
    l.ignored_apps = if cfg.ignore_helpers { cfg.helper_apps.clone() } else { Vec::new() };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The later CT confirms pictures for three separate screens and shows none (a
    /// user's keys stayed on the picture of the software that ran before): it gets
    /// the one large screen whatever the setting says. The earlier CT follows the
    /// setting, and so does a CT chosen by hand.
    #[test]
    fn the_later_ct_gets_one_large_screen_whatever_the_setting_says() {
        let (earlier, later) = (protocol::one_screen_only(0x2ec2, 0x0003), protocol::one_screen_only(0x2ec2, 0x0007));
        assert!(!earlier && later);
        let screens = |last_one_screen: bool, combined_screen: bool, model_choice| {
            one_screen(&Config { last_one_screen, combined_screen, model_choice, ..Config::default() }, protocol::Model::Ct)
        };
        assert!(screens(later, false, None));
        assert!(!screens(earlier, false, None));
        assert!(screens(earlier, true, None));
        assert!(!screens(later, false, Some(protocol::Model::Ct)));
    }

    /// A Control-click opens the menus as a right-click does (a Mac without a right
    /// button): press and release both, also when Control is let go before the button;
    /// a plain click and ⌘-click stay clicks.
    #[test]
    fn a_control_click_is_a_right_click() {
        let at = egui::pos2(10.0, 10.0);
        let ev = |pressed: bool, modifiers: egui::Modifiers| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers };
        let buttons = |events: &[egui::Event]| -> Vec<egui::PointerButton> {
            events.iter().filter_map(|e| if let egui::Event::PointerButton { button, .. } = e { Some(*button) } else { None }).collect()
        };
        let mut held = false;
        let mut ctrl_click = [ev(true, egui::Modifiers::CTRL), ev(false, egui::Modifiers::NONE)];
        ctrl_click_menus(&mut ctrl_click, &mut held);
        assert_eq!(buttons(&ctrl_click), [egui::PointerButton::Secondary; 2]);
        for m in [egui::Modifiers::NONE, egui::Modifiers::MAC_CMD | egui::Modifiers::CTRL] {
            let mut click = [ev(true, m), ev(false, m)];
            ctrl_click_menus(&mut click, &mut held);
            assert_eq!(buttons(&click), [egui::PointerButton::Primary; 2], "{m:?}");
        }
    }

    #[test]
    fn a_failed_save_keeps_being_tried_after_any_save_path() {
        // autosave fails: shown, tried again in 10 s
        let (at, failed, line) = after_save(Err("schijf vol".into()), None, 100.0);
        assert_eq!(at, Some(110.0));
        assert_eq!(failed.as_deref(), Some("schijf vol"));
        assert!(line.is_some());
        // closing the window saves the same way: failing again keeps the retry (no second log line)
        let (at, failed, line) = after_save(Err("schijf vol".into()), failed, 105.0);
        assert_eq!(at, Some(115.0));
        assert!(failed.is_some() && line.is_none());
        // and when it works, the warning goes
        let (at, failed, line) = after_save(Ok(()), failed, 115.0);
        assert_eq!((at, failed), (None, None));
        assert_eq!(line.as_deref(), Some("Changes saved after all"));
    }

    /// One wake-up connects the console afresh once, also when both the gap in the clock
    /// and macOS's "woke" say it; a later sleep does so again.
    #[test]
    fn one_wake_up_reconnects_the_console_once() {
        assert!(!reconnected_lately(f64::NEG_INFINITY, 0.0));
        assert!(reconnected_lately(100.0, 101.0));
        assert!(!reconnected_lately(100.0, 160.0));
    }

    #[test]
    fn back_in_ctnext_the_window_shows_the_profile_just_made() {
        let names = ["General", "Photos", "New"];
        // the console followed the other app to General; back in CTnext: the new one
        assert_eq!(back_to_fresh(Some("New"), &names, 0, true), Some(2));
        // not while another app is in front, not when it shows already, not without one
        // just made, and not when it was removed meanwhile
        assert_eq!(back_to_fresh(Some("New"), &names, 0, false), None);
        assert_eq!(back_to_fresh(Some("New"), &names, 2, true), None);
        assert_eq!(back_to_fresh(None, &names, 0, true), None);
        assert_eq!(back_to_fresh(Some("Gone"), &names, 0, true), None);
    }

    #[test]
    fn the_active_app_to_use_is_the_last_one_that_is_not_ctnext_itself() {
        let app = |name: &str, path: &str, bundle: &str| Some(actions::FrontApp { name: name.into(), path: path.into(), bundle: bundle.into() });
        let own = "/Applications/CTnext.app/Contents/MacOS/ctnext";
        let safari = app("Safari", "/Applications/Safari.app", "com.apple.Safari");
        assert_eq!(other_app(None, safari.clone(), own), safari);
        // a click in CTnext's window brings CTnext to the front: Safari stays the one
        for me in [app("CTnext", "/Applications/CTnext.app", OWN_BUNDLE), app("ctnext", "/Applications/CTnext.app", ""), app("CTnext", "", OWN_BUNDLE)] {
            assert_eq!(other_app(safari.clone(), me, own), safari);
        }
        // nothing known in front changes nothing, and another app takes over
        assert_eq!(other_app(safari.clone(), None, own), safari);
        let mail = app("Mail", "/Applications/Mail.app", "com.apple.mail");
        assert_eq!(other_app(safari, mail.clone(), own), mail);
    }

    #[test]
    fn a_slow_look_at_the_front_app_cannot_overtake_a_newer_one() {
        let app = |n: &str| Some(actions::FrontApp { name: n.into(), path: String::new(), ..Default::default() });
        let last = Arc::new(Mutex::new(None));
        let mut heard = Vec::new();
        // the look happens while the last answer is locked: another look (on another
        // thread) waits for it, so it cannot be sent in between, however slow this one is
        report_front(
            &last,
            || {
                assert!(last.try_lock().is_err(), "the front app is read under the lock");
                app("A")
            },
            |a, _| heard.push(a.map(|a| a.name)),
        );
        report_front(&last, || app("B"), |a, _| heard.push(a.map(|a| a.name)));
        // the same answer again is not sent twice
        report_front(&last, || app("B"), |a, _| heard.push(a.map(|a| a.name)));
        assert_eq!(heard, vec![Some("A".to_string()), Some("B".to_string())]);
        assert_eq!(last.lock().unwrap().as_ref().map(|a| a.name.clone()), Some("B".into()));
        // "not known" goes along too: macros then have no app to type into
        let mut none_heard = Vec::new();
        report_front(&last, || None, |a, _| none_heard.push(a.map(|a| a.name)));
        assert_eq!(none_heard, vec![None]);
    }

    #[test]
    fn back_starts_afresh_when_profiles_change() {
        let a = crate::config::Profile::general();
        let mut b = a.clone();
        b.name = "B".into();
        let before = vec![a.clone(), b.clone()];
        // the first profile removed: profile number 1 would now be another one
        assert_ne!(layout(&before), layout(&[b.clone()]));
        // a page added
        let mut more = a.clone();
        more.pages.push(crate::config::Page::empty("x", [0, 0, 0]));
        assert_ne!(layout(&before), layout(&[more, b.clone()]));
        // two pages swapped (same names and numbers of pages per profile otherwise)
        let mut swapped = a.clone();
        swapped.pages.swap(0, 1);
        assert_ne!(layout(&before), layout(&[swapped, b.clone()]));
        // only a key changed: the history stays
        let mut key = a.clone();
        key.pages[0].keys[0].label = "y".into();
        assert_eq!(layout(&before), layout(&[key, b]));
    }

    #[test]
    fn stopping_never_drops_unsaved_changes_by_itself() {
        assert_eq!(quit_step(false), QuitStep::Ask);
        assert_eq!(quit_step(true), QuitStep::Stop);
    }
}
