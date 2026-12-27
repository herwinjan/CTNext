//! The settings window as a real macOS window: AppKit controls, a toolbar
//! with icon tabs, like the Settings windows of other Mac apps.
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

use crate::util::LockExt;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSButton, NSColor, NSControl, NSFont, NSGridCell, NSGridCellPlacement, NSGridView, NSImage, NSModalResponse,
    NSPopUpButton, NSSlider, NSStackView, NSTabViewController, NSTabViewControllerTabStyle, NSTabViewItem, NSTextField, NSUserInterfaceLayoutOrientation,
    NSView, NSViewController, NSWindow, NSWindowStyleMask, NSWindowToolbarStyle,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use std::sync::{Arc, Mutex};

/// Values and requests shared between this window and the app.
#[derive(Default, Clone)]
pub struct Model {
    pub panel_name: String,
    pub brightness: u8,
    pub start_at_login: bool,
    pub show_in_dock: bool,
    /// While on, the Dock icon is only shown while the main or this settings window is open.
    pub dock_settings_only: bool,
    pub show_window_at_start: bool,
    pub follow: bool,
    pub advanced: bool,
    pub auto_connect: bool,
    pub take_over: bool,
    pub combined: bool,
    /// The console chosen: 0 the one connected, 1 Loupedeck CT, 2 Loupedeck Live.
    pub console: u8,
    /// This console always has one screen (a Live): the choice above is not one.
    pub one_screen_only: bool,
    /// The console only knows the one large screen: that setting is on and greyed out.
    pub screens_fixed: bool,
    pub vibrate: bool,
    pub show_hints: bool,
    pub letter_tiles: bool,
    pub check_updates: bool,
    /// The chosen language ("" = the one of macOS).
    pub language: String,
    /// AI agents may set up the console.
    pub agent_access: bool,
    pub restart_now: bool,
    pub wheel_ring: u8,
    pub lamp_brightness: u8,
    pub ignore_helpers: bool,
    /// The helper apps, comma separated.
    pub helper_apps: String,
    pub port_index: Option<usize>,
    // shown only
    pub status: String,
    pub online: bool,
    pub ports: Vec<String>,
    pub product: String,
    pub serial: String,
    pub firmware: String,
    pub port: String,
    pub perm_ok: bool,
    // set by the window, cleared by the app
    pub changed: bool,
    pub connect_toggle: bool,
    pub refresh_ports: bool,
    pub take_over_now: bool,
    pub redraw: bool,
    pub open_perms: bool,
}

mod tag {
    pub const NAME: isize = 1;
    pub const BRIGHT: isize = 2;
    pub const LOGIN: isize = 3;
    pub const DOCK: isize = 4;
    pub const DOCK_ONLY: isize = 8;
    pub const SHOW_WIN: isize = 5;
    pub const FOLLOW: isize = 6;
    pub const ADVANCED: isize = 7;
    pub const PORT: isize = 10;
    pub const REFRESH: isize = 11;
    pub const CONNECT: isize = 12;
    pub const AUTO: isize = 13;
    pub const TAKE_OVER: isize = 14;
    pub const TAKE_NOW: isize = 15;
    pub const COMBINED: isize = 20;
    pub const REDRAW: isize = 21;
    pub const PERMS: isize = 22;
    pub const VIBRATE: isize = 23;
    pub const RING: isize = 24;
    pub const IGNORE: isize = 25;
    pub const HELPERS: isize = 26;
    pub const LAMPS: isize = 27;
    pub const HINTS: isize = 28;
    pub const TILES: isize = 29;
    pub const LANGUAGE: isize = 30;
    pub const RESTART: isize = 31;
    pub const AGENTS: isize = 32;
    pub const CONSOLE: isize = 33;
    pub const UPDATES: isize = 34;
}

pub struct Ivars {
    model: Arc<Mutex<Model>>,
    wake: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and Target has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CTnextSettingsTarget"]
    #[ivars = Ivars]
    pub struct Target;

    impl Target {
        #[unsafe(method(changed:))]
        fn changed(&self, sender: &NSControl) {
            let t = sender.tag();
            let on = || crate::controls_mac::is_on(sender);
            let mut ask_restart = false;
            {
                let mut m = self.ivars().model.lk();
                match t {
                    tag::NAME => m.panel_name = sender.stringValue().to_string(),
                    tag::BRIGHT => m.brightness = sender.intValue().clamp(0, 10) as u8,
                    tag::LOGIN => m.start_at_login = on(),
                    tag::DOCK => m.show_in_dock = on(),
                    tag::DOCK_ONLY => m.dock_settings_only = on(),
                    tag::SHOW_WIN => m.show_window_at_start = on(),
                    tag::FOLLOW => m.follow = on(),
                    tag::IGNORE => m.ignore_helpers = on(),
                    tag::HELPERS => m.helper_apps = sender.stringValue().to_string(),
                    tag::LAMPS => m.lamp_brightness = sender.intValue().clamp(0, 100) as u8,
                    tag::ADVANCED => m.advanced = on(),
                    tag::AUTO => m.auto_connect = on(),
                    tag::TAKE_OVER => m.take_over = on(),
                    tag::COMBINED => m.combined = on(),
                    tag::VIBRATE => m.vibrate = on(),
                    tag::HINTS => m.show_hints = on(),
                    tag::TILES => m.letter_tiles = on(),
                    tag::UPDATES => m.check_updates = on(),
                    tag::AGENTS => m.agent_access = on(),
                    tag::LANGUAGE => {
                        let i = crate::controls_mac::chosen(sender);
                        // item 0 is "the language of macOS", then the languages in order
                        m.language = if i <= 0 { String::new() } else {
                            crate::i18n::available().get(i as usize - 1).map(|(c, _)| c.clone()).unwrap_or_default()
                        };
                        // only a restart shows another language: offer it at once
                        ask_restart = crate::i18n::needs_restart(&m.language);
                    }
                    tag::RESTART => m.restart_now = true,
                    tag::CONSOLE => m.console = crate::controls_mac::chosen(sender).clamp(0, 2) as u8,
                    tag::RING => {
                        let i = crate::controls_mac::chosen(sender);
                        m.wheel_ring = i.clamp(0, 3) as u8;
                    }
                    tag::PORT => {
                        let i = crate::controls_mac::chosen(sender);
                        m.port_index = (i >= 0).then_some(i as usize);
                    }
                    tag::REFRESH => m.refresh_ports = true,
                    tag::CONNECT => m.connect_toggle = true,
                    tag::TAKE_NOW => m.take_over_now = true,
                    tag::REDRAW => m.redraw = true,
                    tag::PERMS => m.open_perms = true,
                    _ => {}
                }
                m.changed = true;
            }
            (self.ivars().wake)();
            if ask_restart && let Some(window) = sender.window() {
                self.ask_restart(&window);
            }
        }
    }

    unsafe impl NSObjectProtocol for Target {}
);

impl Target {
    /// "Restart CTnext now?", as a sheet on the settings window. "Later" leaves the
    /// choice saved for the next start (the button next to the language still restarts).
    fn ask_restart(&self, window: &NSWindow) {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&ns(t!("Restart CTnext now?")));
        alert.setInformativeText(&ns(t!("The new language shows after CTnext has restarted.")));
        alert.addButtonWithTitle(&ns(t!("Restart now")));
        alert.addButtonWithTitle(&ns(t!("Later")));
        let target = self.retain();
        let block = block2::RcBlock::new(move |r: NSModalResponse| {
            if r == NSAlertFirstButtonReturn {
                {
                    let mut m = target.ivars().model.lk();
                    m.restart_now = true;
                    m.changed = true;
                }
                (target.ivars().wake)();
            }
        });
        alert.beginSheetModalForWindow_completionHandler(window, Some(&block));
    }

    fn new(mtm: MainThreadMarker, ivars: Ivars) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: plain NSObject init of a freshly allocated instance of our own class, as define_class! expects.
        unsafe { msg_send![super(this), init] }
    }
}

trait AsView {
    fn as_view(&self) -> Retained<NSView>;
}

impl<T: AsRef<NSView> + objc2::Message> AsView for Retained<T> {
    fn as_view(&self) -> Retained<NSView> {
        AsRef::<NSView>::as_ref(&**self).retain()
    }
}

pub(crate) fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

pub struct NativeSettings {
    mtm: MainThreadMarker,
    window: Retained<NSWindow>,
    tabs: Retained<NSTabViewController>,
    target: Retained<Target>,
    name: Retained<NSTextField>,
    bright: Retained<NSSlider>,
    checks: Vec<(isize, Retained<NSButton>)>,
    status: Retained<NSTextField>,
    ports: Retained<NSPopUpButton>,
    connect: Retained<NSButton>,
    product: Retained<NSTextField>,
    serial: Retained<NSTextField>,
    firmware: Retained<NSTextField>,
    port: Retained<NSTextField>,
    perm: Retained<NSTextField>,
    perm_btn: Retained<NSButton>,
    /// The ring around the wheel: greyed out for a console without a wheel.
    ring: Retained<NSPopUpButton>,
    shown: Model,
}

impl NativeSettings {
    pub fn new(mtm: MainThreadMarker, model: Arc<Mutex<Model>>, wake: impl Fn() + 'static) -> NativeSettings {
        let target = Target::new(mtm, Ivars { model: model.clone(), wake: Box::new(wake) });
        let m = model.lk().clone();
        let tgt: &AnyObject = &target;

        let label = |s: &str| -> Retained<NSTextField> { NSTextField::labelWithString(&ns(s), mtm) };
        let info = |s: &str| -> Retained<NSTextField> {
            let l = NSTextField::labelWithString(&ns(s), mtm);
            l.setSelectable(true);
            l
        };
        let note = |s: &str| -> Retained<NSTextField> {
            let l = NSTextField::wrappingLabelWithString(&ns(s), mtm);
            l.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
            l.setTextColor(Some(&NSColor::secondaryLabelColor()));
            l.setPreferredMaxLayoutWidth(320.0);
            l
        };
        let mut checks = Vec::new();
        let mut check = |title: &str, t: isize, value: bool| -> Retained<NSButton> {
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(title), Some(tgt), Some(sel!(changed:)), mtm) };
            b.setTag(t);
            b.setState(if value { 1 } else { 0 });
            checks.push((t, b.clone()));
            b
        };
        let button = |title: &str, t: isize| -> Retained<NSButton> {
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(tgt), Some(sel!(changed:)), mtm) };
            b.setTag(t);
            b
        };

        // --- Algemeen ---
        let helpers = NSTextField::textFieldWithString(&ns(&m.helper_apps), mtm);
        helpers.setTag(tag::HELPERS);
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            helpers.setTarget(Some(tgt));
            helpers.setAction(Some(sel!(changed:)));
        }
        if let Some(cell) = helpers.cell() {
            cell.setSendsActionOnEndEditing(true);
        }
        helpers.widthAnchor().constraintEqualToConstant(320.0).setActive(true);
        let name = NSTextField::textFieldWithString(&ns(&m.panel_name), mtm);
        name.setTag(tag::NAME);
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            name.setTarget(Some(tgt));
            name.setAction(Some(sel!(changed:)));
        }
        if let Some(cell) = name.cell() {
            cell.setSendsActionOnEndEditing(true);
        }
        name.widthAnchor().constraintEqualToConstant(220.0).setActive(true);
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        let bright = unsafe { NSSlider::sliderWithValue_minValue_maxValue_target_action(m.brightness as f64, 0.0, 10.0, Some(tgt), Some(sel!(changed:)), mtm) };
        bright.setTag(tag::BRIGHT);
        bright.setNumberOfTickMarks(11);
        bright.setAllowsTickMarkValuesOnly(true);
        bright.widthAnchor().constraintEqualToConstant(220.0).setActive(true);
        let language = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(220.0, 26.0)), false);
        language.addItemWithTitle(&ns(t!("Language of macOS")));
        let langs = crate::i18n::available();
        for (_, name) in &langs {
            language.addItemWithTitle(&ns(name));
        }
        let chosen = langs.iter().position(|(c, _)| *c == m.language).map(|i| i as isize + 1).unwrap_or(0);
        language.selectItemAtIndex(chosen);
        language.setTag(tag::LANGUAGE);
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            language.setTarget(Some(tgt));
            language.setAction(Some(sel!(changed:)));
        }
        let general = grid(
            mtm,
            vec![
                vec![label(t!("Language:")).as_view(), language.as_view()],
                vec![
                    empty(mtm),
                    hstack(mtm, &[note(t!("Takes effect after restarting CTnext.")).as_view(), button(t!("Restart now"), tag::RESTART).as_view()]),
                ],
                vec![label(t!("Name of your console:")).as_view(), name.as_view()],
                vec![label(t!("Start-up:")).as_view(), check(t!("Start CTnext when I log in"), tag::LOGIN, m.start_at_login).as_view()],
                vec![empty(mtm), check(t!("Open the window at start"), tag::SHOW_WIN, m.show_window_at_start).as_view()],
                vec![label(t!("Appearance:")).as_view(), check(t!("Show icon in the Dock"), tag::DOCK, m.show_in_dock).as_view()],
                vec![empty(mtm), check(t!("Only while a CTnext window is open"), tag::DOCK_ONLY, m.dock_settings_only).as_view()],
                vec![empty(mtm), check(t!("Advanced view"), tag::ADVANCED, m.advanced).as_view()],
                vec![empty(mtm), note(t!("Shows the port choice and the event log in the main window.")).as_view()],
                vec![label(t!("New versions:")).as_view(), check(t!("Look for a new version of CTnext once a day"), tag::UPDATES, m.check_updates).as_view()],
                vec![
                    empty(mtm),
                    note(t!("Asks GitHub for the number of the newest version. Nothing about you or your settings is sent, and nothing is installed."))
                        .as_view(),
                ],
                vec![label(t!("Profiles:")).as_view(), check(t!("Switch along with the active app"), tag::FOLLOW, m.follow).as_view()],
                vec![empty(mtm), check(t!("Ignore helper apps that pop up briefly"), tag::IGNORE, m.ignore_helpers).as_view()],
                vec![empty(mtm), helpers.as_view()],
                vec![empty(mtm), note(t!("With these apps the profile stays as it is. Separate names with a comma.")).as_view()],
                vec![label(t!("AI agents:")).as_view(), check(t!("Let AI agents on this Mac set up the console"), tag::AGENTS, m.agent_access).as_view()],
                vec![
                    empty(mtm),
                    note(t!(
                        "An agent can then read your pages and change keys, knobs and buttons. It cannot press anything. Actions that start something are shown to you first. Undo with ⌘Z."
                    ))
                    .as_view(),
                ],
                vec![empty(mtm), note(t!("Give your agent this command as an MCP server:")).as_view()],
                vec![empty(mtm), info(&agent_command()).as_view()],
            ],
        );

        // --- Verbinding ---
        let status = info(&m.status);
        let ports = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(280.0, 26.0)), false);
        ports.setTag(tag::PORT);
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            ports.setTarget(Some(tgt));
            ports.setAction(Some(sel!(changed:)));
        }
        ports.widthAnchor().constraintGreaterThanOrEqualToConstant(280.0).setActive(true);
        let connect = button(if m.online { t!("Disconnect") } else { t!("Connect") }, tag::CONNECT);
        let port_buttons = hstack(mtm, &[button(t!("Search again"), tag::REFRESH).as_view(), connect.as_view()]);
        let connection = grid(
            mtm,
            vec![
                vec![label(t!("Status:")).as_view(), status.as_view()],
                vec![label(t!("Port:")).as_view(), ports.as_view()],
                vec![empty(mtm), port_buttons],
                vec![label(t!("Connecting:")).as_view(), check(t!("Connect automatically"), tag::AUTO, m.auto_connect).as_view()],
                vec![empty(mtm), check(t!("Take the console over from Logi automatically"), tag::TAKE_OVER, m.take_over).as_view()],
                vec![empty(mtm), note(t!("Stops the Logi background service when it holds the console.")).as_view()],
                vec![empty(mtm), button(t!("Take over the console now"), tag::TAKE_NOW).as_view()],
            ],
        );

        // --- Apparaat ---
        let product = info(&m.product);
        let serial = info(&m.serial);
        let firmware = info(&m.firmware);
        let port = info(&m.port);
        let perm = info("");
        let perm_btn = button(t!("Arrange access…"), tag::PERMS);
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        let lamps =
            unsafe { NSSlider::sliderWithValue_minValue_maxValue_target_action(m.lamp_brightness as f64, 0.0, 100.0, Some(tgt), Some(sel!(changed:)), mtm) };
        lamps.setTag(tag::LAMPS);
        lamps.widthAnchor().constraintEqualToConstant(220.0).setActive(true);
        let ring = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(220.0, 26.0)), false);
        for item in [t!("Rainbow"), t!("Color of the page"), t!("Thin grey line"), t!("No ring")] {
            ring.addItemWithTitle(&ns(item));
        }
        ring.selectItemAtIndex(m.wheel_ring.min(3) as isize);
        ring.setTag(tag::RING);
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            ring.setTarget(Some(tgt));
            ring.setAction(Some(sel!(changed:)));
        }
        let console = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(220.0, 26.0)), false);
        for item in [t!("The one that is connected"), "Loupedeck CT", "Loupedeck Live"] {
            console.addItemWithTitle(&ns(item));
        }
        console.selectItemAtIndex(m.console.min(2) as isize);
        console.setTag(tag::CONSOLE);
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        unsafe {
            console.setTarget(Some(tgt));
            console.setAction(Some(sel!(changed:)));
        }
        let perm_row = hstack(mtm, &[perm.as_view(), perm_btn.as_view()]);
        let device = grid(
            mtm,
            vec![
                vec![label(t!("Device:")).as_view(), product.as_view()],
                vec![label(t!("Console:")).as_view(), console.as_view()],
                vec![
                    empty(mtm),
                    note(t!("A Loupedeck Live or Razer Stream Controller is the CT without wheel and square buttons. New and not tried on one yet: tell us how it goes."))
                        .as_view(),
                ],
                vec![label(t!("Serial number:")).as_view(), serial.as_view()],
                vec![label(t!("Firmware:")).as_view(), firmware.as_view()],
                vec![label(t!("Port:")).as_view(), port.as_view()],
                vec![label(t!("Keyboard access:")).as_view(), perm_row],
                vec![label(t!("Screens:")).as_view(), check(t!("One large screen (newer firmware)"), tag::COMBINED, m.combined).as_view()],
                vec![empty(mtm), note(t!("Turn on when the touch keys appear wrong or not at all on the console.")).as_view()],
                vec![label(t!("Buzz:")).as_view(), check(t!("A short buzz when the screen is touched"), tag::VIBRATE, m.vibrate).as_view()],
                vec![
                    label(t!("On the console:")).as_view(),
                    check(t!("Hints under knobs and wheel (what turning and pressing do)"), tag::HINTS, m.show_hints).as_view(),
                ],
                vec![empty(mtm), check(t!("Letter tile on keys without a picture"), tag::TILES, m.letter_tiles).as_view()],
                vec![label(t!("Screen brightness:")).as_view(), bright.as_view()],
                vec![label(t!("Lamp brightness:")).as_view(), lamps.as_view()],
                vec![empty(mtm), note(t!("The lamps of the round and square buttons. Standard 15%.")).as_view()],
                vec![label(t!("Ring around the wheel:")).as_view(), ring.as_view()],
                vec![empty(mtm), button(t!("Send everything to the console again"), tag::REDRAW).as_view()],
            ],
        );

        let tabs = NSTabViewController::new(mtm);
        tabs.setTabStyle(NSTabViewControllerTabStyle::Toolbar);
        for (title, symbol, view) in
            [(t!("General"), "gearshape", general), (t!("Connection"), "cable.connector", connection), (t!("Device"), "dial.medium", device)]
        {
            let vc = NSViewController::new(mtm);
            let page = padded(mtm, &view);
            page.layoutSubtreeIfNeeded();
            vc.setPreferredContentSize(page.fittingSize());
            vc.setView(&page);
            vc.setTitle(Some(&ns(title)));
            let item = NSTabViewItem::tabViewItemWithViewController(&vc);
            item.setLabel(&ns(title));
            let img = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(symbol), Some(&ns(title)))
                .or_else(|| NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns("gearshape"), None));
            item.setImage(img.as_deref());
            tabs.addTabViewItem(&item);
        }
        let window = NSWindow::windowWithContentViewController(&tabs);
        window.setStyleMask(NSWindowStyleMask::Titled | NSWindowStyleMask::Closable);
        window.setToolbarStyle(NSWindowToolbarStyle::Preference);
        // SAFETY: the window is owned by a Retained we keep, so AppKit must not release it when it closes; false asks exactly that.
        unsafe { window.setReleasedWhenClosed(false) };

        let mut s = NativeSettings {
            mtm,
            window,
            tabs,
            target,
            name,
            bright,
            checks,
            status,
            ports,
            connect,
            product,
            serial,
            firmware,
            port,
            perm,
            perm_btn,
            ring,
            shown: Model::default(),
        };
        s.refresh(&m);
        s.window.center();
        s
    }

    pub fn show(&self) {
        let _ = &self.target;
        self.window.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        objc2_app_kit::NSApplication::sharedApplication(self.mtm).activateIgnoringOtherApps(true);
    }

    pub fn is_visible(&self) -> bool {
        self.window.isVisible()
    }

    pub fn select_tab(&self, i: usize) {
        self.tabs.setSelectedTabViewItemIndex(i as isize);
    }

    /// Shows what the app knows now; only touches controls whose value changed.
    pub fn refresh(&mut self, m: &Model) {
        let old = &self.shown;
        if old.status != m.status {
            self.status.setStringValue(&ns(&m.status));
        }
        if old.online != m.online || self.shown.status.is_empty() {
            self.connect.setTitle(&ns(if m.online { t!("Disconnect") } else { t!("Connect") }));
        }
        if old.ports != m.ports || old.port_index != m.port_index {
            self.ports.removeAllItems();
            if m.ports.is_empty() {
                self.ports.addItemWithTitle(&ns(t!("No console found")));
            }
            for p in &m.ports {
                self.ports.addItemWithTitle(&ns(p));
            }
            if let Some(i) = m.port_index {
                self.ports.selectItemAtIndex(i as isize);
            }
        }
        for (field, old_v, new_v) in [
            (&self.product, &old.product, &m.product),
            (&self.serial, &old.serial, &m.serial),
            (&self.firmware, &old.firmware, &m.firmware),
            (&self.port, &old.port, &m.port),
        ] {
            if old_v != new_v || new_v.is_empty() {
                field.setStringValue(&ns(if new_v.is_empty() { "—" } else { new_v }));
            }
        }
        self.perm.setStringValue(&ns(if m.perm_ok { t!("Allowed") } else { t!("Not allowed yet") }));
        self.perm_btn.setHidden(m.perm_ok);
        self.ring.setEnabled(!m.one_screen_only);
        if old.brightness != m.brightness {
            self.bright.setIntValue(m.brightness as i32);
        }
        if old.panel_name != m.panel_name
            && self.window.firstResponder().is_none_or(|r| !std::ptr::eq(&*r as *const _ as *const u8, &*self.name as *const _ as *const u8))
        {
            self.name.setStringValue(&ns(&m.panel_name));
        }
        for (t, b) in &self.checks {
            let v = match *t {
                tag::LOGIN => m.start_at_login,
                tag::DOCK => m.show_in_dock,
                tag::DOCK_ONLY => m.dock_settings_only,
                tag::SHOW_WIN => m.show_window_at_start,
                tag::FOLLOW => m.follow,
                tag::IGNORE => m.ignore_helpers,
                tag::ADVANCED => m.advanced,
                tag::AUTO => m.auto_connect,
                tag::TAKE_OVER => m.take_over,
                // (a Live and the later CT have one screen anyway: shown on, and not to be changed)
                tag::COMBINED => {
                    b.setEnabled(!m.screens_fixed);
                    m.combined || m.screens_fixed
                }
                tag::VIBRATE => m.vibrate,
                tag::HINTS => m.show_hints,
                tag::TILES => m.letter_tiles,
                tag::UPDATES => m.check_updates,
                tag::AGENTS => m.agent_access,
                _ => continue,
            };
            if (b.state() != 0) != v {
                b.setState(if v { 1 } else { 0 });
            }
        }
        self.shown = m.clone();
    }
}

/// The command an agent starts to reach this CTnext.
fn agent_command() -> String {
    let program = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "/Applications/CTnext.app/Contents/MacOS/ctnext".into());
    format!("\"{program}\" --mcp")
}

pub(crate) fn empty(mtm: MainThreadMarker) -> Retained<NSView> {
    NSGridCell::emptyContentView(mtm)
}

pub(crate) fn hstack(mtm: MainThreadMarker, views: &[Retained<NSView>]) -> Retained<NSView> {
    let refs: Vec<&NSView> = views.iter().map(|v| &**v).collect();
    let s = NSStackView::stackViewWithViews(&NSArray::from_slice(&refs), mtm);
    s.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    s.setSpacing(8.0);
    s.into_super()
}

/// Two-column form: right-aligned labels, controls on the left edge.
pub(crate) fn grid(mtm: MainThreadMarker, rows: Vec<Vec<Retained<NSView>>>) -> Retained<NSView> {
    let row_arrays: Vec<Retained<NSArray<NSView>>> = rows
        .iter()
        .map(|r| {
            let refs: Vec<&NSView> = r.iter().map(|v| &**v).collect();
            NSArray::from_slice(&refs)
        })
        .collect();
    let refs: Vec<&NSArray<NSView>> = row_arrays.iter().map(|a| &**a).collect();
    let g = NSGridView::gridViewWithViews(&NSArray::from_slice(&refs), mtm);
    g.setRowSpacing(10.0);
    g.setColumnSpacing(10.0);
    g.columnAtIndex(0).setXPlacement(NSGridCellPlacement::Trailing);
    g.setRowAlignment(objc2_app_kit::NSGridRowAlignment::FirstBaseline);
    g.setContentHuggingPriority_forOrientation(750.0, objc2_app_kit::NSLayoutConstraintOrientation::Vertical);
    g.into_super()
}

/// Puts a view inside a container with the usual 20 pt margins.
pub(crate) fn padded(mtm: MainThreadMarker, inner: &NSView) -> Retained<NSView> {
    let outer = NSView::new(mtm);
    inner.setTranslatesAutoresizingMaskIntoConstraints(false);
    outer.addSubview(inner);
    inner.leadingAnchor().constraintEqualToAnchor_constant(&outer.leadingAnchor(), 24.0).setActive(true);
    inner.trailingAnchor().constraintLessThanOrEqualToAnchor_constant(&outer.trailingAnchor(), -24.0).setActive(true);
    inner.topAnchor().constraintEqualToAnchor_constant(&outer.topAnchor(), 20.0).setActive(true);
    // the form keeps its natural height; the rest stays empty below it
    outer.bottomAnchor().constraintGreaterThanOrEqualToAnchor_constant(&inner.bottomAnchor(), 20.0).setActive(true);
    let fit = outer.bottomAnchor().constraintEqualToAnchor_constant(&inner.bottomAnchor(), 20.0);
    fit.setPriority(250.0);
    fit.setActive(true);
    outer.widthAnchor().constraintGreaterThanOrEqualToConstant(500.0).setActive(true);
    outer
}

impl NativeSettings {
    /// Draws the whole window (title bar and toolbar included) into a PNG.
    /// Used to check the layout without anyone looking at the screen.
    pub fn save_picture(&self, tab: usize, path: &str) -> Result<(), String> {
        use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
        use objc2_foundation::NSDictionary;
        self.select_tab(tab);
        let content = self.window.contentView().ok_or(t!("no content"))?;
        content.layoutSubtreeIfNeeded();
        // SAFETY: read on the main thread; the content view's superview is the window's frame view, kept by the window.
        let frame_view = unsafe { content.superview() }.unwrap_or(content);
        frame_view.layoutSubtreeIfNeeded();
        frame_view.displayIfNeeded();
        let bounds = frame_view.bounds();
        let rep: Retained<NSBitmapImageRep> = frame_view.bitmapImageRepForCachingDisplayInRect(bounds).ok_or(t!("no picture"))?;
        frame_view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
        let props = NSDictionary::new();
        // SAFETY: a bitmap rep we just made and a valid properties dictionary.
        let data = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) }.ok_or(t!("Making the PNG failed"))?;
        if data.writeToFile_atomically(&ns(path), true) { Ok(()) } else { Err(t!("writing failed").into()) }
    }
}

/// `ctnext --settings-shot <prefix>`: opens the settings window and saves
/// a picture of each tab as <prefix>-0.png, -1.png, -2.png.
pub fn settings_shot(prefix: &str) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Accessory);
    crate::tray::dark_looks(mtm);
    let model = Arc::new(Mutex::new(Model {
        panel_name: "CTnext".into(),
        brightness: 8,
        follow: true,
        auto_connect: true,
        take_over: true,
        status: t!("Connected · cu.usbmodem111201").into(),
        online: true,
        ports: vec!["Loupedeck CT (/dev/cu.usbmodem111201)".into()],
        port_index: Some(0),
        product: "Loupedeck CT".into(),
        serial: "12345678".into(),
        firmware: "0.2.5 / 0.9.0 / 1.0.10".into(),
        port: "/dev/cu.usbmodem111201".into(),
        perm_ok: true,
        ..Default::default()
    }));
    let s = NativeSettings::new(mtm, model, || {});
    s.window.orderFrontRegardless();
    for tab in 0..3 {
        let path = format!("{prefix}-{tab}.png");
        match s.save_picture(tab, &path) {
            Ok(()) => println!("{path}"),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
}
