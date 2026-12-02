//! The icon in the top menu bar, its menu, and Dock visibility.
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// What the menu asked for; read by the window on its next pass.
#[derive(Default)]
pub struct TrayFlags {
    pub show: AtomicBool,
    pub settings: AtomicBool,
    pub quit: AtomicBool,
    pub stop_macros: AtomicBool,
    /// "Keep Logi Plugin Service closed" was clicked.
    pub keep_logi: AtomicBool,
}

impl TrayFlags {
    pub fn take(flag: &AtomicBool) -> bool {
        flag.swap(false, Ordering::SeqCst)
    }
}

pub struct Tray {
    _icon: TrayIcon,
    status: MenuItem,
    profile: MenuItem,
    keep_logi: CheckMenuItem,
    version: MenuItem,
    last: (String, String),
    /// The newer version the menu names now.
    newer: Option<String>,
}

impl Tray {
    pub fn create(ctx: egui::Context, flags: Arc<TrayFlags>) -> Option<Tray> {
        let menu = Menu::new();
        let status = MenuItem::new(t!("Not connected"), false, None);
        let profile = MenuItem::new(t!("Profile: —"), false, None);
        let open = MenuItem::new(t!("Open CTnext"), true, None);
        #[allow(deprecated)]
        let settings = MenuItem::new(
            t!("Settings…"),
            true,
            Some(tray_icon::menu::accelerator::Accelerator::new(tray_icon::menu::accelerator::Modifiers::SUPER, tray_icon::menu::accelerator::Code::Comma)),
        );
        let quit = MenuItem::new(t!("Quit CTnext"), true, None);
        let stop_macros = MenuItem::new(t!("Stop all macros"), true, None);
        let keep_logi = CheckMenuItem::new(t!("Keep Logi Plugin Service closed"), true, false, None);
        // this version, in grey; when a newer one is out: that one, to click on
        let version = MenuItem::new(format!("CTnext {}", env!("CARGO_PKG_VERSION")), false, None);
        menu.append_items(&[
            &open,
            &settings,
            &PredefinedMenuItem::separator(),
            &status,
            &profile,
            &PredefinedMenuItem::separator(),
            &stop_macros,
            &keep_logi,
            &PredefinedMenuItem::separator(),
            &version,
            &quit,
        ])
        .ok()?;
        let (open_id, settings_id, quit_id) = (open.id().clone(), settings.id().clone(), quit.id().clone());
        let stop_id = stop_macros.id().clone();
        let logi_id = keep_logi.id().clone();
        let version_id = version.id().clone();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            if e.id == open_id {
                flags.show.store(true, Ordering::SeqCst);
                show_window(&ctx);
            } else if e.id == settings_id {
                flags.settings.store(true, Ordering::SeqCst);
                ctx.request_repaint();
                activate_app();
            } else if e.id == logi_id {
                flags.keep_logi.store(true, Ordering::SeqCst);
                ctx.request_repaint();
            } else if e.id == version_id {
                crate::update::open_page();
            } else if e.id == stop_id {
                flags.stop_macros.store(true, Ordering::SeqCst);
                ctx.request_repaint();
            } else if e.id == quit_id {
                // Only the window stops CTnext, after saving (or asking): nothing here
                // stops it behind its back, however slow the window is.
                flags.quit.store(true, Ordering::SeqCst);
                ctx.request_repaint();
            }
        }));
        let icon = Icon::from_rgba(icon_rgba(36), 36, 36).ok()?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon_templated(icon)
            .with_tooltip("CTnext")
            // a fixed name: macOS keeps the icon's place under it, not under "the first icon"
            .with_autosave_name("CTnext")
            .build()
            .ok()?;
        name_for_menu_bar_tools(&tray);
        Some(Tray { _icon: tray, status, profile, keep_logi, version, last: (String::new(), String::new()), newer: None })
    }

    pub fn update(&mut self, status: &str, profile: &str, keep_logi: bool, newer: Option<&str>) {
        if self.newer.as_deref() != newer {
            match newer {
                Some(v) => self.version.set_text(t!("Version {p0} is available…", p0 = v)),
                None => self.version.set_text(format!("CTnext {}", env!("CARGO_PKG_VERSION"))),
            }
            self.version.set_enabled(newer.is_some());
            self.newer = newer.map(str::to_string);
        }
        if self.keep_logi.is_checked() != keep_logi {
            self.keep_logi.set_checked(keep_logi);
        }
        if self.last.0 != status {
            self.status.set_text(status);
            self.last.0 = status.to_string();
        }
        if self.last.1 != profile {
            self.profile.set_text(t!("Profile: {profile}", profile = profile));
            self.last.1 = profile.to_string();
        }
    }
}

/// Gives the menu bar icon a name that other apps can read (Accessibility). Tools
/// like Thaw recognise icons by it and keep their place across restarts; without
/// one, CTnext's icon is just "Item-0".
fn name_for_menu_bar_tools(tray: &TrayIcon) {
    if let Some(item) = tray.ns_status_item() {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        let name = objc2_foundation::NSString::from_str("CTnext");
        // SAFETY: NSStatusItem has a `button` property returning an NSStatusBarButton or nil (checked); setAccessibilityIdentifier:/setAccessibilityLabel: take an NSString.
        unsafe {
            let button: *mut AnyObject = msg_send![&*item, button];
            if let Some(button) = button.as_ref() {
                let _: () = msg_send![button, setAccessibilityIdentifier: &*name];
                let _: () = msg_send![button, setAccessibilityLabel: &*name];
            }
        }
    }
}

/// Brings the window to the front, even when CTnext has no Dock icon.
pub fn show_window(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
    activate_app();
}

pub fn activate_app() {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        #[allow(deprecated)]
        objc2_app_kit::NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    }
}

/// Shows or hides the Dock icon (macOS).
pub fn set_dock_visible(show: bool) {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
        let app = NSApplication::sharedApplication(mtm);
        if show {
            // A directly launched executable has no bundle icon. Install ours
            // before and again after the switch: macOS may drop a picture that
            // was set while the app had no Dock tile.
            set_dock_icon(&app);
        }
        let policy = if show { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
        app.setActivationPolicy(policy);
        if show {
            refresh_dock_icon();
        }
    }
}

/// After becoming an app with a Dock icon while already active, macOS leaves the menu
/// bar of the app before it (CTnext's menus can't be clicked) until CTnext becomes
/// active anew. So: the Dock active for a moment; `activate_app` a moment later.
pub fn hand_focus_to_dock() {
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
    let dock = NSRunningApplication::runningApplicationsWithBundleIdentifier(&objc2_foundation::NSString::from_str("com.apple.dock"));
    if let Some(d) = dock.firstObject() {
        d.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

/// Puts our picture on the Dock tile again and redraws the tile (macOS).
pub fn refresh_dock_icon() {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
        set_dock_icon(&app);
        app.dockTile().display();
    }
}

fn set_dock_icon(app: &objc2_app_kit::NSApplication) {
    use objc2::AnyThread;
    use objc2_app_kit::NSImage;
    use objc2_foundation::NSData;

    let bytes = app_icon_png(512);
    if !bytes.is_empty()
        && let Some(image) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&bytes))
    {
        // Called only from the main-thread Dock visibility handler.
        // SAFETY: an NSImage we just made, set on the main thread.
        unsafe {
            app.setApplicationIconImage(Some(&image));
        }
    }
}

/// The app icon as PNG bytes: the menu-bar console mark on an opaque rounded
/// tile, so it stays recognizable on light and dark desktops. Empty on failure.
pub fn app_icon_png(size: u32) -> Vec<u8> {
    let k = size as f32 / 512.0;
    let (mark_n, off) = ((360.0 * k) as u32, (76.0 * k) as u32);
    let mark = icon_rgba(mark_n);
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let c = size as f32 / 2.0;
    for y in 0..size {
        for x in 0..size {
            let alpha = (0.5 - round_box(x as f32 + 0.5, y as f32 + 0.5, c, c, 230.0 * k, 230.0 * k, 96.0 * k)).clamp(0.0, 1.0);
            let ink = if (off..off + mark_n).contains(&x) && (off..off + mark_n).contains(&y) {
                mark[(((y - off) * mark_n + x - off) * 4 + 3) as usize] as f32 / 255.0
            } else {
                0.0
            };
            let i = ((y * size + x) * 4) as usize;
            for (channel, base) in [28.0, 43.0, 61.0].iter().enumerate() {
                rgba[i + channel] = (base + (245.0 - base) * ink) as u8;
            }
            rgba[i + 3] = (alpha * 255.0) as u8;
        }
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    if encoder.write_header().and_then(|mut writer| writer.write_image_data(&rgba)).is_err() {
        return Vec::new();
    }
    bytes
}

/// Signed distance to a rounded box (negative inside).
fn round_box(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - hw + r;
    let qy = (py - cy).abs() - hh + r;
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// A small console drawing (outline, screen, wheel) as a menu-bar template image.
fn icon_rgba(n: u32) -> Vec<u8> {
    let s = n as f32 / 36.0;
    let mut out = vec![0u8; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let px = (x as f32 + 0.5) / s;
            let py = (y as f32 + 0.5) / s;
            let body = round_box(px, py, 18.0, 18.0, 14.0, 16.0, 5.0).abs() - 1.4;
            let screen = round_box(px, py, 18.0, 11.0, 9.0, 5.0, 1.5);
            let d = ((px - 18.0).powi(2) + (py - 25.5).powi(2)).sqrt();
            let wheel = (d - 4.6).abs() - 1.4;
            let sdf = body.min(screen).min(wheel);
            let a = (0.5 - sdf * s).clamp(0.0, 1.0);
            out[((y * n + x) * 4 + 3) as usize] = (a * 255.0) as u8;
        }
    }
    out
}

/// Gives every native window of this app the dark look, whatever the Mac is set to.
/// CTnext draws its main window and the Inspector on a dark background of its own, so
/// with the Mac in the light look their labels came out black on dark and the white
/// symbols of the symbol sheet white on white. Call it once, before a window is made.
pub fn dark_looks(mtm: objc2::MainThreadMarker) {
    // (CTNEXT_TEST_LOOKS=light: to see in a picture what the light look would give)
    let name = if std::env::var("CTNEXT_TEST_LOOKS").is_ok_and(|v| v == "light") {
        // SAFETY: a constant string of AppKit, valid for the life of the program.
        unsafe { objc2_app_kit::NSAppearanceNameAqua }
    } else {
        // SAFETY: a constant string of AppKit, valid for the life of the program.
        unsafe { objc2_app_kit::NSAppearanceNameDarkAqua }
    };
    let looks = objc2_app_kit::NSAppearance::appearanceNamed(name);
    objc2_app_kit::NSApplication::sharedApplication(mtm).setAppearance(looks.as_deref());
}
