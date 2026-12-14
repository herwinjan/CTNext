//! The real macOS menu bar (at the top of the screen) while a CTnext window is open:
//! CTnext, Archief, Wijzig, Weergave, Help. The window reads the chosen commands.
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::{NSObjectProtocol, NSString};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

/// A command from the menu bar.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
pub enum Cmd {
    About = 0,
    Settings,
    Quit,
    Export,
    Import,
    Backups,
    Rescan,
    Undo,
    Redo,
    Copy,
    Paste,
    Brighter,
    Darker,
    Help,
    Lightroom,
    Log,
    LampsBrighter,
    LampsDarker,
    StopMacros,
    ImportOriginal,
    FinalCutSet,
    PremiereKeys,
    PremiereLink,
    AddBasics,
    Plugins,
    Inspector,
    KeepLogiClosed,
    Cut,
    SelectAll,
}

const ALL: [Cmd; 29] = [
    Cmd::About,
    Cmd::Settings,
    Cmd::Quit,
    Cmd::Export,
    Cmd::Import,
    Cmd::Backups,
    Cmd::Rescan,
    Cmd::Undo,
    Cmd::Redo,
    Cmd::Copy,
    Cmd::Paste,
    Cmd::Brighter,
    Cmd::Darker,
    Cmd::Help,
    Cmd::Lightroom,
    Cmd::Log,
    Cmd::LampsBrighter,
    Cmd::LampsDarker,
    Cmd::StopMacros,
    Cmd::ImportOriginal,
    Cmd::FinalCutSet,
    Cmd::PremiereKeys,
    Cmd::PremiereLink,
    Cmd::AddBasics,
    Cmd::Plugins,
    Cmd::Inspector,
    Cmd::KeepLogiClosed,
    Cmd::Cut,
    Cmd::SelectAll,
];

/// The standard text command an Edit item stands for in a native window (Inspector,
/// Settings, Plug-ins): there ⌘C copies the selected text, not the button.
fn text_action(c: Cmd) -> Option<objc2::runtime::Sel> {
    Some(match c {
        Cmd::Undo => sel!(undo:),
        Cmd::Redo => sel!(redo:),
        Cmd::Cut => sel!(cut:),
        Cmd::Copy => sel!(copy:),
        Cmd::Paste => sel!(paste:),
        Cmd::SelectAll => sel!(selectAll:),
        _ => return None,
    })
}

/// Whether the window in front for the keyboard is one of CTnext's native windows
/// (not the main window, which has its own undo and copy for buttons).
pub fn native_key_window() -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    NSApplication::sharedApplication(mtm).keyWindow().is_some_and(|w| !crate::app::is_main_window(&w))
}

/// Commands chosen since the last `take` (one bit each).
static PENDING: AtomicU64 = AtomicU64::new(0);

/// The menu commands chosen since the last call.
pub fn take() -> Vec<Cmd> {
    let bits = PENDING.swap(0, Ordering::SeqCst);
    ALL.into_iter().filter(|c| bits & (1 << *c as u8) != 0).collect()
}

pub struct Ivars {
    wake: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and MenuTarget has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CTnextMenuTarget"]
    #[ivars = Ivars]
    pub struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(pick:))]
        fn pick(&self, sender: &NSMenuItem) {
            let tag = sender.tag();
            // in a native window the Edit items act on its text fields, the usual way
            if let Some(action) = ALL.into_iter().find(|c| *c as isize == tag).and_then(text_action)
                && native_key_window()
            {
                let app = NSApplication::sharedApplication(MainThreadMarker::from(self));
                // SAFETY: a standard responder-chain selector (undo:, copy:…) that takes one sender; nil target means "the first responder that handles it".
                unsafe { app.sendAction_to_from(action, None, Some(sender)) };
                return;
            }
            if (0..64).contains(&tag) {
                PENDING.fetch_or(1 << tag, Ordering::SeqCst);
            }
            (self.ivars().wake)();
        }
    }

    unsafe impl NSObjectProtocol for MenuTarget {}
);

thread_local! {
    /// The items whose enabled state follows the window (undo, copy...).
    static ITEMS: RefCell<Vec<(Cmd, Retained<NSMenuItem>)>> = const { RefCell::new(Vec::new()) };
}

fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

/// Builds the menu bar once; `wake` makes the window look at the chosen command.
pub fn install(wake: impl Fn() + 'static) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let target: Retained<MenuTarget> = {
        let this = MenuTarget::alloc(mtm).set_ivars(Ivars { wake: Box::new(wake) });
        // SAFETY: plain NSObject init of a freshly allocated instance of our own class, as define_class! expects.
        unsafe { msg_send![super(this), init] }
    };
    let item = |title: &str, cmd: Option<Cmd>, key: &str| -> Retained<NSMenuItem> {
        let action = if cmd.is_some() { Some(sel!(pick:)) } else { None };
        // SAFETY: NSMenuItem's designated initializer on a fresh allocation, with valid strings and an action the menu target implements.
        let it = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(title), action, &ns(key)) };
        if let Some(c) = cmd {
            // SAFETY: the target is the menu bar's Target, kept for the app's whole life, so it outlives the item.
            unsafe { it.setTarget(Some(&target)) };
            it.setTag(c as isize);
            ITEMS.with(|v| v.borrow_mut().push((c, it.clone())));
        }
        it
    };
    // standard AppKit commands (sent to the application)
    let system = |title: &str, action: objc2::runtime::Sel, key: &str| -> Retained<NSMenuItem> {
        // SAFETY: NSMenuItem's designated initializer on a fresh allocation, with valid strings and a standard responder-chain action.
        unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(title), Some(action), &ns(key)) }
    };
    let menu = |title: &str, items: Vec<Retained<NSMenuItem>>| -> Retained<NSMenuItem> {
        let m = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns(title));
        m.setAutoenablesItems(false);
        for i in items {
            m.addItem(&i);
        }
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(&m));
        holder
    };
    let sep = || NSMenuItem::separatorItem(mtm);

    let bar = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns(""));
    bar.addItem(&menu(
        "CTnext",
        vec![
            item(t!("About CTnext"), Some(Cmd::About), ""),
            sep(),
            item(t!("Settings…"), Some(Cmd::Settings), ","),
            item(t!("Plug-ins…"), Some(Cmd::Plugins), ""),
            item(t!("Keep Logi Plugin Service closed"), Some(Cmd::KeepLogiClosed), ""),
            sep(),
            system(t!("Hide CTnext"), sel!(hide:), "h"),
            system(t!("Show All"), sel!(unhideAllApplications:), ""),
            sep(),
            item(t!("Quit CTnext"), Some(Cmd::Quit), "q"),
        ],
    ));
    bar.addItem(&menu(
        t!("File"),
        vec![
            item(t!("Export This Profile…"), Some(Cmd::Export), ""),
            item(t!("Import Profile…"), Some(Cmd::Import), ""),
            item(t!("Import Original Loupedeck Profile (.lp5)…"), Some(Cmd::ImportOriginal), ""),
            item(t!("Add Basic Profiles"), Some(Cmd::AddBasics), ""),
            sep(),
            item(t!("Shortcut Set for Final Cut Pro…"), Some(Cmd::FinalCutSet), ""),
            item(t!("Use a Premiere Pro Shortcut File…"), Some(Cmd::PremiereKeys), ""),
            item(t!("Connect Premiere Pro…"), Some(Cmd::PremiereLink), ""),
            sep(),
            item(t!("Backups…"), Some(Cmd::Backups), ""),
            item(t!("Reload Apps and Raycast"), Some(Cmd::Rescan), ""),
        ],
    ));
    bar.addItem(&menu(
        t!("Edit"),
        vec![
            item(t!("Undo"), Some(Cmd::Undo), "z"),
            item(t!("Redo"), Some(Cmd::Redo), "Z"),
            sep(),
            item(t!("Cut"), Some(Cmd::Cut), "x"),
            item(t!("Copy Button"), Some(Cmd::Copy), "c"),
            item(t!("Paste Button"), Some(Cmd::Paste), "v"),
            item(t!("Select All"), Some(Cmd::SelectAll), "a"),
            sep(),
            item(t!("Stop All Macros"), Some(Cmd::StopMacros), ""),
        ],
    ));
    bar.addItem(&menu(
        t!("View"),
        vec![
            item(t!("Inspector"), Some(Cmd::Inspector), "i"),
            sep(),
            item(t!("Screens Brighter"), Some(Cmd::Brighter), ""),
            item(t!("Screens Darker"), Some(Cmd::Darker), ""),
            sep(),
            item(t!("Lamps Brighter"), Some(Cmd::LampsBrighter), ""),
            item(t!("Lamps Darker"), Some(Cmd::LampsDarker), ""),
        ],
    ));
    bar.addItem(&menu(
        t!("Help"),
        vec![
            item(t!("What Is CTnext?"), Some(Cmd::Help), ""),
            item(t!("Your Original Loupedeck Profile"), Some(Cmd::Lightroom), ""),
            item(t!("Open Log"), Some(Cmd::Log), ""),
        ],
    ));
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar));
    // the target lives as long as the menu bar
    std::mem::forget(target);
}

/// Puts a check mark at a menu item (or takes it away).
pub fn set_checked(cmd: Cmd, on: bool) {
    ITEMS.with(|v| {
        for (c, it) in v.borrow().iter() {
            let state = if on { 1 } else { 0 };
            if *c == cmd && it.state() != state {
                it.setState(state);
            }
        }
    });
}

/// Gives a menu item another title (only when it changed).
pub fn set_title(cmd: Cmd, title: &str) {
    ITEMS.with(|v| {
        for (c, it) in v.borrow().iter() {
            if *c == cmd && it.title().to_string() != title {
                it.setTitle(&ns(title));
            }
        }
    });
}

/// Greys out a menu item. While you type in a text field, undo/copy/paste are left to
/// the text field: a disabled item lets ⌘Z/⌘C/⌘V through to it.
pub fn set_enabled(cmd: Cmd, on: bool) {
    ITEMS.with(|v| {
        for (c, it) in v.borrow().iter() {
            if *c == cmd && it.isEnabled() != on {
                it.setEnabled(on);
            }
        }
    });
}
