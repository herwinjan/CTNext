//! The Plug-ins window as a real macOS window, like Settings: a toolbar tab per plug-in,
//! AppKit forms, and sheets to allow, remove and set up a server.
//!
//! The window only shows and asks; what the person chose goes to the app as a `Req`
//! (the app owns the settings and does the work).
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

use crate::plugins::{self, Choices, Info, Manifest, Setup};
use crate::settings_mac::{empty, hstack, ns, padded};
use crate::util::LockExt;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSButton, NSColor, NSComboBox, NSControl, NSFont, NSImage, NSModalResponse, NSPopUpButton, NSScrollView,
    NSSecureTextField, NSStackView, NSTabViewController, NSTabViewControllerTabStyle, NSTabViewItem, NSTextField, NSTextView, NSUserInterfaceLayoutOrientation,
    NSView, NSViewController, NSWindow, NSWindowStyleMask, NSWindowToolbarStyle,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// What the person chose in the window.
#[derive(Clone, Debug)]
pub enum Req {
    On(String, bool),
    /// Asked to allow: the app reads the files and the window asks.
    Allow(String),
    /// The answer to "Allow this plug-in?".
    AllowAnswer(bool),
    Default(String, String, String),
    /// Its buzzes on or off (plug-in, on).
    Buzz(String, bool),
    Restart(String),
    /// "Remove this plug-in?" (id, name): the window asks.
    AskRemove(String, String),
    /// Removing a plug-in, after asking (id).
    Remove(String),
    Add,
    OpenFolder,
    ShowInFinder(PathBuf),
    /// Add (None) or change a connection: the app gives the window what to show.
    ConnEdit(String, Option<String>),
    ConnDefault(String, String),
    /// "Remove this connection?" (plug-in, id, name): the window asks.
    AskConnRemove(String, String, String),
    /// Removing a connection, after asking (plug-in, id).
    ConnRemove(String, String),
    ConnSave {
        plugin: String,
        id: Option<String>,
        name: String,
        values: BTreeMap<String, String>,
        secrets: BTreeMap<String, String>,
    },
}

/// One plug-in as the window shows it.
#[derive(Clone)]
pub struct Card {
    pub info: Info,
    pub setup: Option<Setup>,
}

/// A connection to edit.
pub struct ConnForm {
    pub plugin: String,
    pub id: Option<String>,
    pub name: String,
    pub values: BTreeMap<String, String>,
    /// Secret fields with one saved already.
    pub saved: BTreeSet<String>,
}

/// The most slots kept before all tabs are drawn anew (a tab has a few dozen).
const MAX_SLOTS: usize = 2000;

/// What a control does when used.
enum Slot {
    Do(Req),
    /// The "On" checkbox of a plug-in that comes with CTnext.
    Check(String),
    /// The "Buzz" checkbox of a plug-in that may buzz the console.
    Buzz(String),
    /// A default for all pages: (plug-in, setting, the values in the menu's order).
    Popup(String, String, Vec<String>),
}

pub struct Ivars {
    slots: RefCell<Vec<Slot>>,
    reqs: Arc<Mutex<Vec<Req>>>,
    wake: Rc<dyn Fn()>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and Target has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CTnextPluginsTarget"]
    #[ivars = Ivars]
    pub struct Target;

    impl Target {
        #[unsafe(method(changed:))]
        fn changed(&self, sender: &NSControl) {
            let req = {
                let slots = self.ivars().slots.borrow();
                match slots.get(sender.tag().max(0) as usize) {
                    Some(Slot::Do(r)) => Some(r.clone()),
                    Some(Slot::Check(id)) => {
                        Some(Req::On(id.clone(), crate::controls_mac::is_on(sender)))
                    }
                    Some(Slot::Buzz(id)) => {
                        Some(Req::Buzz(id.clone(), crate::controls_mac::is_on(sender)))
                    }
                    Some(Slot::Popup(id, key, values)) => {
                        let i = crate::controls_mac::chosen(sender);
                        values.get(i.max(0) as usize).map(|v| Req::Default(id.clone(), key.clone(), v.clone()))
                    }
                    None => None,
                }
            };
            if let Some(r) = req {
                self.ivars().reqs.lk().push(r);
                (self.ivars().wake)();
            }
        }
    }

    unsafe impl NSObjectProtocol for Target {}
);

impl Target {
    fn new(mtm: MainThreadMarker, ivars: Ivars) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: plain NSObject init of a freshly allocated instance of our own class, as define_class! expects.
        unsafe { msg_send![super(this), init] }
    }

    fn slot(&self, s: Slot) -> isize {
        let mut slots = self.ivars().slots.borrow_mut();
        slots.push(s);
        slots.len() as isize - 1
    }
}

/// A tab: its plug-in, what it showed (to see when to draw it again), and its messages.
struct Tab {
    id: String,
    sig: String,
    vc: Retained<NSViewController>,
    /// The tab's own view: its content is swapped inside it (a tab shown keeps its view;
    /// a new one would only show after choosing another tab and back).
    holder: Retained<NSView>,
    log: Option<Retained<NSTextView>>,
    log_shown: usize,
}

pub struct NativePlugins {
    mtm: MainThreadMarker,
    window: Retained<NSWindow>,
    tabs: Retained<NSTabViewController>,
    target: Retained<Target>,
    pages: Vec<Tab>,
    reqs: Arc<Mutex<Vec<Req>>>,
    wake: Rc<dyn Fn()>,
    /// An address field in an open sheet, waiting for the servers the plug-in finds.
    found: Option<(Retained<NSComboBox>, String, String)>,
}

pub(crate) fn label(mtm: MainThreadMarker, s: &str) -> Retained<NSTextField> {
    NSTextField::labelWithString(&ns(s), mtm)
}

pub(crate) fn note(mtm: MainThreadMarker, s: &str, width: f64) -> Retained<NSTextField> {
    let l = NSTextField::wrappingLabelWithString(&ns(s), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
    l.setTextColor(Some(&NSColor::secondaryLabelColor()));
    l.setPreferredMaxLayoutWidth(width);
    l
}

pub(crate) fn text(mtm: MainThreadMarker, s: &str, width: f64) -> Retained<NSTextField> {
    let l = NSTextField::wrappingLabelWithString(&ns(s), mtm);
    l.setPreferredMaxLayoutWidth(width);
    l
}

pub(crate) fn vstack(mtm: MainThreadMarker, views: &[Retained<NSView>], spacing: f64) -> Retained<NSView> {
    let refs: Vec<&NSView> = views.iter().map(|v| &**v).collect();
    let s = NSStackView::stackViewWithViews(&NSArray::from_slice(&refs), mtm);
    s.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    s.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    s.setSpacing(spacing);
    s.into_super()
}

pub(crate) trait V {
    fn v(&self) -> Retained<NSView>;
}

impl<T: AsRef<NSView> + objc2::Message> V for Retained<T> {
    fn v(&self) -> Retained<NSView> {
        use objc2::Message;
        AsRef::<NSView>::as_ref(&**self).retain()
    }
}

/// A two-column form like Settings, but rows with text of several lines align at the
/// top (lined up on the first line, they would be cut off after it).
pub(crate) fn form(mtm: MainThreadMarker, rows: Vec<Vec<Retained<NSView>>>, tall: &[usize]) -> Retained<NSView> {
    use objc2_app_kit::{NSGridCellPlacement, NSGridRowAlignment, NSGridView};
    let row_arrays: Vec<Retained<NSArray<NSView>>> = rows
        .iter()
        .map(|r| {
            let refs: Vec<&NSView> = r.iter().map(|v| &**v).collect();
            NSArray::from_slice(&refs)
        })
        .collect();
    let refs: Vec<&NSArray<NSView>> = row_arrays.iter().map(|a| &**a).collect();
    // the labels on the left: at most so wide, over two lines when longer
    for r in &rows {
        if let Some(l) = r.first().and_then(|v| v.downcast_ref::<NSTextField>()) {
            l.setPreferredMaxLayoutWidth(LABEL_WIDTH);
            l.setMaximumNumberOfLines(2);
            l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
            l.setAlignment(objc2_app_kit::NSTextAlignment::Right);
            if let Some(cell) = l.cell() {
                cell.setWraps(true);
            }
        }
    }
    let g = NSGridView::gridViewWithViews(&NSArray::from_slice(&refs), mtm);
    // the labels' column: always this wide, so no label is cut off
    g.columnAtIndex(0).setWidth(LABEL_WIDTH);
    g.setRowSpacing(10.0);
    g.setColumnSpacing(10.0);
    g.columnAtIndex(0).setXPlacement(NSGridCellPlacement::Trailing);
    g.setRowAlignment(NSGridRowAlignment::FirstBaseline);
    for &i in tall {
        if i < rows.len() {
            let row = g.rowAtIndex(i as isize);
            row.setRowAlignment(NSGridRowAlignment::None);
            row.setYPlacement(NSGridCellPlacement::Top);
        }
    }
    g.into_super()
}

/// The widest a label on the left of a form gets (longer: two lines).
const LABEL_WIDTH: f64 = 105.0;

/// The symbol of a plug-in's tab.
fn symbol(id: &str) -> &'static str {
    match id {
        "bang-olufsen" => "hifispeaker.2",
        "home-assistant" => "house",
        "music-assistant" => "music.note",
        "ai-agents" => "sparkles",
        "obs" => "record.circle",
        _ => "puzzlepiece.extension",
    }
}

/// What a plug-in may do, in words.
fn may_do(m: &Manifest) -> String {
    let mut out = if m.network() {
        t!("May use the network: to reach devices in your home. (macOS cannot limit a program to the home network: it could also reach the internet and services running on this Mac, but it has none of your files to send.)").to_string()
    } else {
        t!("No network.").to_string()
    };
    if gets_keys(m) {
        out.push(' ');
        out.push_str(&keys_note(m));
    }
    if m.buzz() {
        out.push(' ');
        out.push_str(t!("May give the console a short buzz as a signal."));
    }
    if m.background() {
        out.push(' ');
        out.push_str(t!("Keeps running while one of your profiles uses it, also when none of its keys is in view."));
    }
    out
}

/// It has connections with a key or token (kept in the keychain, given to the plug-in).
fn gets_keys(m: &Manifest) -> bool {
    m.connections.as_ref().is_some_and(|c| c.fields.iter().any(|f| f.kind == "secret"))
}

/// What happens with a key you type for it.
fn keys_note(m: &Manifest) -> String {
    if m.network() {
        t!("It gets the keys (tokens) you enter for its servers, to log in with: it could also send them elsewhere.").to_string()
    } else {
        t!("It gets the keys (tokens) you enter for its servers.").to_string()
    }
}

/// An address the key goes to unencrypted (http, or no https).
fn unencrypted(address: &str) -> bool {
    let a = address.trim();
    !a.is_empty() && !a.to_ascii_lowercase().starts_with("https://")
}

fn cannot() -> &'static str {
    t!("Cannot: read your files, start other programs, press keys, move the mouse or control other apps. It only writes in its own folder.")
}

/// The settings for all pages a plug-in has (the connection's default is chosen in its list).
fn own_defaults(m: &Manifest) -> Vec<&plugins::Param> {
    m.page_settings.iter().filter(|s| s.choices != plugins::CONNECTIONS_LIST).collect()
}

/// A list's state in short, to see when it changed.
fn choices_sig(c: &Choices) -> String {
    match c {
        Choices::Loading => "loading".into(),
        Choices::Failed(e) => format!("failed {e}"),
        Choices::Ready(items) => items.iter().map(|i| format!("{}={}", i.value, i.label)).collect::<Vec<_>>().join("|"),
    }
}

impl NativePlugins {
    pub fn new(mtm: MainThreadMarker, reqs: Arc<Mutex<Vec<Req>>>, wake: impl Fn() + 'static) -> NativePlugins {
        let wake: Rc<dyn Fn()> = Rc::new(wake);
        let target = Target::new(mtm, Ivars { slots: RefCell::new(Vec::new()), reqs: reqs.clone(), wake: wake.clone() });
        let tabs = NSTabViewController::new(mtm);
        tabs.setTabStyle(NSTabViewControllerTabStyle::Toolbar);
        // a first, empty tab: a window needs content
        let vc = NSViewController::new(mtm);
        vc.setView(&padded(mtm, &label(mtm, "")));
        tabs.addTabViewItem(&NSTabViewItem::tabViewItemWithViewController(&vc));
        let window = NSWindow::windowWithContentViewController(&tabs);
        window.setStyleMask(NSWindowStyleMask::Titled | NSWindowStyleMask::Closable);
        window.setToolbarStyle(NSWindowToolbarStyle::Preference);
        // SAFETY: the window is owned by a Retained we keep, so AppKit must not release it when it closes; false asks exactly that.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&ns(t!("Plug-ins")));
        NativePlugins { mtm, window, tabs, target, pages: Vec::new(), reqs, wake, found: None }
    }

    pub fn show(&self) {
        self.window.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        objc2_app_kit::NSApplication::sharedApplication(self.mtm).activateIgnoringOtherApps(true);
    }

    pub fn is_visible(&self) -> bool {
        self.window.isVisible()
    }

    /// Shows the plug-ins as they are now; draws a tab again only when what it shows changed.
    pub fn refresh(&mut self, cards: &[Card]) {
        let ids: Vec<&str> = cards.iter().map(|c| c.info.manifest.id.as_str()).collect();
        // A tab drawn again adds its controls' slots; the old ones stay, as the other tabs'
        // controls point into the same list. A plug-in whose status changes all day would
        // grow it without end: past MAX_SLOTS all tabs are drawn anew from an empty list.
        if ids != self.pages.iter().map(|t| t.id.as_str()).collect::<Vec<_>>() || self.target.ivars().slots.borrow().len() > MAX_SLOTS {
            self.rebuild_all(cards);
        }
        for (i, card) in cards.iter().enumerate() {
            let sig = signature(card);
            if self.pages[i].sig != sig {
                let (page, log) = self.page(card);
                let tab = &mut self.pages[i];
                hold(&tab.holder, &page);
                tab.holder.layoutSubtreeIfNeeded();
                tab.vc.setPreferredContentSize(page.fittingSize());
                tab.sig = sig;
                tab.log = log;
                tab.log_shown = usize::MAX;
                if self.tabs.selectedTabViewItemIndex() == i as isize {
                    self.fit_window(page.fittingSize());
                }
            }
            // the messages: only when there are new ones
            let tab = &mut self.pages[i];
            if let Some(view) = &tab.log
                && tab.log_shown != card.info.log.len()
            {
                tab.log_shown = card.info.log.len();
                view.setString(&ns(&card.info.log.join("\n")));
                let end = view.string().length();
                view.scrollRangeToVisible(NSRange::new(end, 0));
            }
        }
        // servers found while a sheet is open
        if let Some((combo, plugin, list)) = &self.found
            && let Choices::Ready(items) = plugins::choices(plugin, list, &BTreeMap::new())
        {
            for c in items {
                // SAFETY: the value is an NSString, a valid object value for a combo box.
                unsafe { combo.addItemWithObjectValue(&ns(&c.value)) };
            }
            self.found = None;
        }
    }

    fn rebuild_all(&mut self, cards: &[Card]) {
        let selected = self.tabs.selectedTabViewItemIndex().max(0) as usize;
        // (a copy: the list is changed while going through it)
        for item in self.tabs.tabViewItems().to_vec() {
            self.tabs.removeTabViewItem(&item);
        }
        self.target.ivars().slots.borrow_mut().clear();
        self.pages.clear();
        let mtm = self.mtm;
        if cards.is_empty() {
            let vc = NSViewController::new(mtm);
            let footer = self.footer();
            vc.setView(&padded(mtm, &vstack(mtm, &[label(mtm, t!("No plug-ins installed.")).v(), footer], 16.0)));
            self.tabs.addTabViewItem(&NSTabViewItem::tabViewItemWithViewController(&vc));
            return;
        }
        for card in cards {
            let m = &card.info.manifest;
            let vc = NSViewController::new(mtm);
            let (page, log) = self.page(card);
            let holder = NSView::new(mtm);
            hold(&holder, &page);
            holder.layoutSubtreeIfNeeded();
            vc.setPreferredContentSize(page.fittingSize());
            vc.setView(&holder);
            let title = m.tr(&m.name).to_string();
            vc.setTitle(Some(&ns(&title)));
            let item = NSTabViewItem::tabViewItemWithViewController(&vc);
            item.setLabel(&ns(&title));
            let img = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(symbol(&m.id)), Some(&ns(&title)))
                .or_else(|| NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns("puzzlepiece.extension"), None));
            item.setImage(img.as_deref());
            self.tabs.addTabViewItem(&item);
            self.pages.push(Tab { id: m.id.clone(), sig: signature(card), vc, holder, log, log_shown: usize::MAX });
        }
        self.tabs.setSelectedTabViewItemIndex(selected.min(cards.len() - 1) as isize);
        self.window.center();
    }

    /// Keeps the window's top where it is when its content gets taller or shorter.
    fn fit_window(&self, content: NSSize) {
        let old = self.window.frame();
        let want = self.window.frameRectForContentRect(NSRect::new(NSPoint::new(0.0, 0.0), content));
        let frame = NSRect::new(
            NSPoint::new(old.origin.x, old.origin.y + old.size.height - want.size.height),
            NSSize::new(old.size.width.max(want.size.width), want.size.height),
        );
        self.window.setFrame_display(frame, true);
    }

    fn button(&self, title: &str, req: Req) -> Retained<NSButton> {
        let tgt: &AnyObject = &self.target;
        // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
        let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(tgt), Some(sel!(changed:)), self.mtm) };
        b.setTag(self.target.slot(Slot::Do(req)));
        b
    }

    fn footer(&self) -> Retained<NSView> {
        hstack(self.mtm, &[self.button(t!("Add a plug-in…"), Req::Add).v(), self.button(t!("Open plug-ins folder"), Req::OpenFolder).v()])
    }

    /// The page of one plug-in, and its messages view.
    fn page(&self, card: &Card) -> (Retained<NSView>, Option<Retained<NSTextView>>) {
        let mtm = self.mtm;
        let info = &card.info;
        let m = &info.manifest;
        let tgt: &AnyObject = &self.target;
        let w = 400.0;
        let mut rows: Vec<Vec<Retained<NSView>>> = Vec::new();
        // rows with text of several lines
        let mut tall: Vec<usize> = Vec::new();

        // what it is
        let name = label(mtm, &format!("{}  {}", m.tr(&m.name), t!("version {v}", v = m.version)));
        name.setFont(Some(&NSFont::boldSystemFontOfSize(NSFont::systemFontSize())));
        let (state, color) = if let Some(p) = &info.problem {
            (t!("Stopped: {p}", p = p), NSColor::systemRedColor())
        } else if !info.allowed {
            (t!("Off").to_string(), NSColor::secondaryLabelColor())
        } else if info.running {
            (t!("Running").to_string(), NSColor::systemGreenColor())
        } else {
            (t!("Starts when needed").to_string(), NSColor::secondaryLabelColor())
        };
        let state = label(mtm, &state);
        state.setTextColor(Some(&color));
        rows.push(vec![label(mtm, t!("Plug-in:")).v(), name.v()]);
        rows.push(vec![label(mtm, t!("Status:")).v(), state.v()]);
        let origin = if info.builtin {
            t!("Comes with CTnext").to_string()
        } else if m.author.is_empty() {
            t!("Added by you").to_string()
        } else {
            t!("Added by you · made by {author}", author = m.author)
        };
        tall.push(rows.len());
        rows.push(vec![empty(mtm), note(mtm, &origin, w).v()]);
        if !m.description.is_empty() {
            tall.push(rows.len());
            rows.push(vec![label(mtm, t!("What it does:")).v(), text(mtm, m.tr(&m.description), w).v()]);
        }
        tall.push(rows.len());
        rows.push(vec![label(mtm, t!("May:")).v(), text(mtm, &may_do(m), w).v()]);
        tall.push(rows.len());
        rows.push(vec![empty(mtm), note(mtm, cannot(), w).v()]);

        // on, or allowed
        let switch: Retained<NSView> = if info.builtin {
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(t!("On")), Some(tgt), Some(sel!(changed:)), mtm) };
            b.setTag(self.target.slot(Slot::Check(m.id.clone())));
            b.setState(if info.allowed { 1 } else { 0 });
            b.v()
        } else if info.allowed {
            self.button(t!("Turn off"), Req::On(m.id.clone(), false)).v()
        } else {
            let allow = self.button(t!("Allow…"), Req::Allow(m.id.clone())).v();
            if info.changed {
                let warn = label(mtm, t!("Its files changed since you allowed it."));
                warn.setTextColor(Some(&NSColor::systemOrangeColor()));
                vstack(mtm, &[warn.v(), allow], 6.0)
            } else {
                allow
            }
        };
        rows.push(vec![label(mtm, t!("Use:")).v(), switch]);

        // its signal: greyed out while the plug-in is off
        if m.buzz() {
            // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
            let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(t!("A short buzz of the console")), Some(tgt), Some(sel!(changed:)), mtm) };
            b.setTag(self.target.slot(Slot::Buzz(m.id.clone())));
            b.setState(if card.setup.as_ref().is_some_and(|s| s.no_buzz) { 0 } else { 1 });
            b.setEnabled(info.allowed);
            rows.push(vec![label(mtm, t!("Signal:")).v(), b.v()]);
        }

        // its servers
        if info.allowed
            && let Some(spec) = &m.connections
        {
            let list = card.setup.as_ref().map(|s| s.connections.clone()).unwrap_or_default();
            let default = card.setup.as_ref().and_then(|s| s.connection("")).map(|c| c.id.clone()).unwrap_or_default();
            let shown_field = spec.fields.iter().find(|f| f.kind == "text").map(|f| f.id.clone());
            let mut lines: Vec<Retained<NSView>> = Vec::new();
            if list.is_empty() {
                lines.push(note(mtm, t!("None yet: add one to use this plug-in."), w).v());
            }
            for c in &list {
                // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                let radio = unsafe { NSButton::radioButtonWithTitle_target_action(&ns(&c.name), Some(tgt), Some(sel!(changed:)), mtm) };
                radio.setTag(self.target.slot(Slot::Do(Req::ConnDefault(m.id.clone(), c.id.clone()))));
                radio.setState(if c.id == default { 1 } else { 0 });
                radio.setToolTip(Some(&ns(t!("The default: used where a page or button doesn't choose"))));
                let shown = shown_field.as_ref().and_then(|f| c.values.get(f)).cloned().unwrap_or_default();
                let shown = if gets_keys(m) && unencrypted(&shown) { format!("{shown}  ·  {}", t!("not encrypted")) } else { shown };
                let address = note(mtm, &shown, 220.0);
                let status = match info.status.get(&c.id) {
                    Some((true, s)) => {
                        let l = label(mtm, &format!("✓ {s}"));
                        l.setTextColor(Some(&NSColor::systemGreenColor()));
                        l
                    }
                    Some((false, s)) => {
                        let l = label(mtm, &format!("⚠ {s}"));
                        l.setTextColor(Some(&NSColor::systemRedColor()));
                        l
                    }
                    None if info.running => {
                        let l = label(mtm, t!("Connecting…"));
                        l.setTextColor(Some(&NSColor::secondaryLabelColor()));
                        l
                    }
                    None => label(mtm, ""),
                };
                status.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
                let change = self.button(t!("Change…"), Req::ConnEdit(m.id.clone(), Some(c.id.clone())));
                let remove = self.button(t!("Remove…"), Req::AskConnRemove(m.id.clone(), c.id.clone(), c.name.clone()));
                let top = hstack(mtm, &[radio.v(), change.v(), remove.v()]);
                lines.push(vstack(mtm, &[top, hstack(mtm, &[address.v(), status.v()])], 2.0));
            }
            let add = self.button(&first_upper(&t!("Add {p0}…", p0 = m.tr(&spec.name).to_lowercase())), Req::ConnEdit(m.id.clone(), None));
            lines.push(add.v());
            tall.push(rows.len());
            rows.push(vec![label(mtm, &format!("{}:", m.tr(&spec.name))).v(), vstack(mtm, &lines, 10.0)]);
        }

        // defaults for all pages
        let defaults = own_defaults(m);
        if info.allowed && !defaults.is_empty() {
            let chosen = card.setup.as_ref().map(|s| s.defaults.clone()).unwrap_or_default();
            for s in defaults {
                let popup =
                    NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(280.0, 26.0)), false);
                popup.widthAnchor().constraintEqualToConstant(280.0).setActive(true);
                let mut values = vec![String::new()];
                popup.addItemWithTitle(&ns(t!("None")));
                let items: Vec<(String, String)> = if s.choices.is_empty() {
                    s.options.iter().map(|o| (o.value.clone(), m.tr(&o.label).to_string())).collect()
                } else {
                    match plugins::choices(&m.id, &s.choices, &BTreeMap::new()) {
                        Choices::Ready(items) => items.into_iter().map(|c| (c.value, c.label)).collect(),
                        Choices::Loading => {
                            popup.removeAllItems();
                            popup.addItemWithTitle(&ns(t!("Loading…")));
                            popup.setEnabled(false);
                            Vec::new()
                        }
                        Choices::Failed(e) => {
                            popup.addItemWithTitle(&ns(&e));
                            values.push(String::new());
                            Vec::new()
                        }
                    }
                };
                let now = chosen.get(&s.id).cloned().unwrap_or_default();
                for (value, label) in items {
                    popup.addItemWithTitle(&ns(&label));
                    values.push(value);
                }
                if !now.is_empty() && !values.contains(&now) {
                    // chosen before, not in the list now: still shown
                    popup.addItemWithTitle(&ns(&now));
                    values.push(now.clone());
                }
                if let Some(i) = values.iter().position(|v| *v == now) {
                    popup.selectItemAtIndex(i as isize);
                }
                popup.setTag(self.target.slot(Slot::Popup(m.id.clone(), s.id.clone(), values)));
                // SAFETY: the target is this window's Target object, which the window's owner keeps for the window's whole life, so it outlives the control; the action is a method Target implements with one sender argument.
                unsafe {
                    popup.setTarget(Some(tgt));
                    popup.setAction(Some(sel!(changed:)));
                }
                rows.push(vec![label(mtm, &t!("{p0}, default:", p0 = m.tr(&s.name))).v(), popup.v()]);
            }
            tall.push(rows.len());
            rows.push(vec![empty(mtm), note(mtm, t!("A page can have its own: see the left column when the page uses this plug-in."), w).v()]);
        }

        // managing it
        let mut manage = Vec::new();
        // (grey, not hidden, when it can't: a plug-in that may not run, one that comes with CTnext)
        let restart = self.button(t!("Restart"), Req::Restart(m.id.clone()));
        restart.setEnabled(info.allowed);
        if !info.allowed {
            restart.setToolTip(Some(&ns(t!("It is switched off: switch it on to start it"))));
        }
        manage.push(restart.v());
        manage.push(self.button(t!("Show in Finder"), Req::ShowInFinder(info.dir.clone())).v());
        let remove = self.button(t!("Remove…"), Req::AskRemove(m.id.clone(), m.tr(&m.name).to_string()));
        remove.setEnabled(!info.builtin);
        if info.builtin {
            remove.setToolTip(Some(&ns(t!("It comes with CTnext: switch it off instead"))));
        }
        manage.push(remove.v());
        rows.push(vec![label(mtm, t!("Manage:")).v(), hstack(mtm, &manage)]);

        // its messages
        let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w, 110.0)));
        scroll.setHasVerticalScroller(true);
        scroll.setBorderType(objc2_app_kit::NSBorderType::BezelBorder);
        scroll.widthAnchor().constraintEqualToConstant(w).setActive(true);
        scroll.heightAnchor().constraintEqualToConstant(110.0).setActive(true);
        let log = NSTextView::initWithFrame(NSTextView::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w, 110.0)));
        log.setEditable(false);
        log.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(10.0, 0.0)));
        log.setTextContainerInset(NSSize::new(4.0, 4.0));
        scroll.setDocumentView(Some(&log));
        tall.push(rows.len());
        rows.push(vec![label(mtm, t!("Messages:")).v(), scroll.v()]);
        rows.push(vec![empty(mtm), self.footer()]);
        (padded(mtm, &form(mtm, rows, &tall)), Some(log))
    }

    // ---- sheets ----

    fn ask(&self, title: &str, text: &str, buttons: &[&str], accessory: Option<&NSView>, then: impl Fn(isize) + 'static) {
        let alert = NSAlert::new(self.mtm);
        alert.setMessageText(&ns(title));
        alert.setInformativeText(&ns(text));
        for b in buttons {
            alert.addButtonWithTitle(&ns(b));
        }
        if let Some(a) = accessory {
            alert.setAccessoryView(Some(a));
        }
        let block = RcBlock::new(move |r: NSModalResponse| then(r - NSAlertFirstButtonReturn));
        alert.beginSheetModalForWindow_completionHandler(&self.window, Some(&block));
    }

    fn answer(&self) -> impl Fn(Req) + 'static {
        let (reqs, wake) = (self.reqs.clone(), self.wake.clone());
        move |r| {
            reqs.lk().push(r);
            wake();
        }
    }

    /// A message (something went wrong).
    pub fn inform(&self, title: &str, text: &str) {
        self.ask(title, text, &[t!("OK")], None, |_| {});
    }

    /// "Allow this plug-in?", about exactly the files that were read.
    pub fn ask_allow(&self, m: &Manifest) {
        let mut text = format!("{} {}", m.tr(&m.name), m.version);
        if !m.author.is_empty() {
            text.push_str(&format!("\n{}", t!("Made by {author} (as it says itself)", author = m.author)));
        }
        if !m.description.is_empty() {
            text.push_str(&format!("\n\n{}", m.tr(&m.description)));
        }
        text.push_str(&format!(
            "\n\n{}\n{}\n\n{}",
            may_do(m),
            cannot(),
            t!("Only allow plug-ins from someone you trust. When its files change later, CTnext asks again.")
        ));
        let answer = self.answer();
        self.ask(t!("Allow this plug-in?"), &text, &[t!("Allow"), t!("Cancel")], None, move |i| answer(Req::AllowAnswer(i == 0)));
    }

    pub fn ask_remove(&self, id: &str, name: &str) {
        let (answer, id) = (self.answer(), id.to_string());
        self.ask(
            t!("Remove this plug-in?"),
            &t!("{name} and its data are removed. Buttons that use it stay, but do nothing until you add it again.", name = name),
            &[t!("Remove"), t!("Cancel")],
            None,
            move |i| {
                if i == 0 {
                    answer(Req::Remove(id.clone()))
                }
            },
        );
    }

    pub fn ask_remove_connection(&self, plugin: &str, id: &str, name: &str) {
        let (answer, plugin, id) = (self.answer(), plugin.to_string(), id.to_string());
        self.ask(
            t!("Remove this connection?"),
            &t!("{name} is removed, with its saved key. Pages and buttons that chose it use the default instead.", name = name),
            &[t!("Remove"), t!("Cancel")],
            None,
            move |i| {
                if i == 0 {
                    answer(Req::ConnRemove(plugin.clone(), id.clone()))
                }
            },
        );
    }

    /// The sheet to add or change a connection: its name and fields, the secret ones as
    /// password fields (left empty: the saved one stays).
    pub fn edit_connection(&mut self, form: ConnForm, m: &Manifest) {
        let Some(spec) = m.connections.clone() else { return };
        let mtm = self.mtm;
        let field_w = 340.0;
        let name = NSTextField::textFieldWithString(&ns(&form.name), mtm);
        name.widthAnchor().constraintEqualToConstant(field_w).setActive(true);
        let mut views: Vec<Retained<NSView>> = vec![note(mtm, t!("Name"), field_w).v(), name.v()];
        // per field: how to read it back
        enum Read {
            Text(Retained<NSTextField>),
            Combo(Retained<NSComboBox>),
            Secret(Retained<NSSecureTextField>),
            Choice(Retained<NSPopUpButton>, Vec<String>),
        }
        let mut reads: Vec<(String, Read)> = Vec::new();
        self.found = None;
        for f in &spec.fields {
            views.push(note(mtm, m.tr(&f.name), field_w).v());
            let value = form.values.get(&f.id).cloned().unwrap_or_else(|| f.default.clone());
            match f.kind.as_str() {
                "secret" => {
                    let s = NSSecureTextField::initWithFrame(NSSecureTextField::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(field_w, 22.0)));
                    if form.saved.contains(&f.id) {
                        s.setPlaceholderString(Some(&ns(t!("Saved in the keychain; type to replace"))));
                    }
                    s.widthAnchor().constraintEqualToConstant(field_w).setActive(true);
                    views.push(s.v());
                    views.push(
                        note(
                            mtm,
                            &format!(
                                "{} {}",
                                keys_note(m),
                                t!("With an http:// address it goes over the network unencrypted: use https:// when your server has it.")
                            ),
                            field_w,
                        )
                        .v(),
                    );
                    reads.push((f.id.clone(), Read::Secret(s)));
                }
                "choice" => {
                    let p = NSPopUpButton::initWithFrame_pullsDown(
                        NSPopUpButton::alloc(mtm),
                        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(field_w, 26.0)),
                        false,
                    );
                    let values: Vec<String> = f.options.iter().map(|o| o.value.clone()).collect();
                    for o in &f.options {
                        p.addItemWithTitle(&ns(m.tr(&o.label)));
                    }
                    if let Some(i) = values.iter().position(|v| *v == value) {
                        p.selectItemAtIndex(i as isize);
                    }
                    views.push(p.v());
                    reads.push((f.id.clone(), Read::Choice(p, values)));
                }
                _ if !f.choices.is_empty() => {
                    // an address: typed, or picked from what the plug-in found
                    let c = NSComboBox::initWithFrame(NSComboBox::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(field_w, 26.0)));
                    c.setStringValue(&ns(&value));
                    c.setCompletes(true);
                    c.setPlaceholderString(Some(&ns(t!("Type it, or pick one found on the network"))));
                    c.widthAnchor().constraintEqualToConstant(field_w).setActive(true);
                    match plugins::choices(&form.plugin, &f.choices, &BTreeMap::new()) {
                        Choices::Ready(items) => {
                            for i in items {
                                // SAFETY: the value is an NSString, a valid object value for a combo box.
                                unsafe { c.addItemWithObjectValue(&ns(&i.value)) }
                            }
                        }
                        _ => self.found = Some((c.clone(), form.plugin.clone(), f.choices.clone())),
                    }
                    views.push(c.v());
                    reads.push((f.id.clone(), Read::Combo(c)));
                }
                _ => {
                    let t = NSTextField::textFieldWithString(&ns(&value), mtm);
                    t.widthAnchor().constraintEqualToConstant(field_w).setActive(true);
                    views.push(t.v());
                    reads.push((f.id.clone(), Read::Text(t)));
                }
            }
        }
        let form_view = vstack(mtm, &views, 4.0);
        form_view.setFrameSize(form_view.fittingSize());
        let answer = self.answer();
        let (plugin, id) = (form.plugin.clone(), form.id.clone());
        let title =
            if form.id.is_some() { t!("Change {p0}", p0 = m.tr(&spec.name).to_lowercase()) } else { t!("Add {p0}", p0 = m.tr(&spec.name).to_lowercase()) };
        self.ask(&first_upper(&format!("{} · {}", title, m.tr(&m.name))), "", &[t!("Save"), t!("Cancel")], Some(&form_view), move |i| {
            if i != 0 {
                return;
            }
            let (mut values, mut secrets) = (BTreeMap::new(), BTreeMap::new());
            for (fid, r) in &reads {
                match r {
                    Read::Text(t) => {
                        values.insert(fid.clone(), t.stringValue().to_string());
                    }
                    Read::Combo(c) => {
                        values.insert(fid.clone(), c.stringValue().to_string());
                    }
                    Read::Secret(s) => {
                        secrets.insert(fid.clone(), s.stringValue().to_string());
                    }
                    Read::Choice(p, vals) => {
                        if let Some(v) = vals.get(p.indexOfSelectedItem().max(0) as usize) {
                            values.insert(fid.clone(), v.clone());
                        }
                    }
                }
            }
            answer(Req::ConnSave { plugin: plugin.clone(), id: id.clone(), name: name.stringValue().to_string(), values, secrets });
        });
    }

    /// Draws the window (title bar and toolbar too) into a PNG, per tab.
    pub fn save_picture(&self, tab: usize, path: &str) -> Result<(), String> {
        use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
        use objc2_foundation::NSDictionary;
        self.tabs.setSelectedTabViewItemIndex(tab as isize);
        let content = self.window.contentView().ok_or("no content")?;
        content.layoutSubtreeIfNeeded();
        // SAFETY: read on the main thread; the content view's superview is the window's frame view, kept by the window.
        let frame_view = unsafe { content.superview() }.unwrap_or(content);
        frame_view.layoutSubtreeIfNeeded();
        frame_view.displayIfNeeded();
        let bounds = frame_view.bounds();
        let rep: Retained<NSBitmapImageRep> = frame_view.bitmapImageRepForCachingDisplayInRect(bounds).ok_or("no picture")?;
        frame_view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
        // SAFETY: a bitmap rep we just made and a valid properties dictionary.
        let data = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }.ok_or("no PNG")?;
        if data.writeToFile_atomically(&ns(path), true) { Ok(()) } else { Err("writing failed".into()) }
    }

    pub fn tab_count(&self) -> usize {
        self.pages.len()
    }
}

/// Puts `page` in `holder` (instead of what was there), filling it.
pub(crate) fn hold(holder: &NSView, page: &NSView) {
    for old in holder.subviews().iter() {
        old.removeFromSuperview();
    }
    page.setTranslatesAutoresizingMaskIntoConstraints(false);
    holder.addSubview(page);
    page.leadingAnchor().constraintEqualToAnchor(&holder.leadingAnchor()).setActive(true);
    page.trailingAnchor().constraintEqualToAnchor(&holder.trailingAnchor()).setActive(true);
    page.topAnchor().constraintEqualToAnchor(&holder.topAnchor()).setActive(true);
    page.bottomAnchor().constraintEqualToAnchor(&holder.bottomAnchor()).setActive(true);
}

/// Everything a tab shows apart from its messages: when it changes, the tab is drawn again.
fn signature(card: &Card) -> String {
    let i = &card.info;
    let m = &i.manifest;
    let lists: Vec<String> = if i.allowed {
        own_defaults(m).iter().filter(|s| !s.choices.is_empty()).map(|s| choices_sig(&plugins::choices(&m.id, &s.choices, &BTreeMap::new()))).collect()
    } else {
        Vec::new()
    };
    format!("{}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{:?}", m.id, m.version, i.allowed, i.changed, i.running, i.problem, card.setup, i.status, lists)
}

/// "server toevoegen…" → "Server toevoegen…".
pub fn first_upper(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// `ctnext --plugins-shot <prefix>` (debug builds, with CTNEXT_PLUGIN_DIR for the demo
/// plug-ins): a picture of each tab, and of the sheet to change a server.
pub fn plugins_shot(prefix: &str) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Accessory);
    crate::tray::dark_looks(mtm);
    let c =
        |id: &str, name: &str, addr: &str| plugins::Connection { id: id.into(), name: name.into(), values: [("address".to_string(), addr.to_string())].into() };
    let mut setup = BTreeMap::new();
    for p in ["home-assistant", "music-assistant", "demo-ha"] {
        setup.insert(
            p.to_string(),
            Setup {
                on: true,
                connections: vec![c("c1", "Thuis", "http://homeassistant.local:8123"), c("c2", "Zomerhuis", "http://ha.zomerhuis.nl:8123")],
                default_connection: "c1".into(),
                ..Default::default()
            },
        );
    }
    plugins::init_demo(setup.clone());
    let cards: Vec<Card> = plugins::list().into_iter().map(|info| Card { setup: setup.get(&info.manifest.id).cloned(), info }).collect();
    let mut w = NativePlugins::new(mtm, Arc::new(Mutex::new(Vec::new())), || {});
    w.refresh(&cards);
    w.window.orderFrontRegardless();
    for tab in 0..w.tab_count() {
        let path = format!("{prefix}-{tab}.png");
        match w.save_picture(tab, &path) {
            Ok(()) => println!("{path}"),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
    // a tab drawn again while it is shown: its new content shows at once
    let last = w.tab_count().saturating_sub(1);
    w.tabs.setSelectedTabViewItemIndex(last as isize);
    let mut changed = cards.clone();
    if let Some(s) = changed.get_mut(last).and_then(|c| c.setup.as_mut()) {
        s.connections.clear();
    }
    w.refresh(&changed);
    match w.save_picture(last, &format!("{prefix}-redrawn.png")) {
        Ok(()) => println!("{prefix}-redrawn.png"),
        Err(e) => eprintln!("{e}"),
    }
    w.refresh(&cards);
    // the sheet, drawn on its own
    if let Some(card) = cards.iter().find(|c| c.info.manifest.connections.is_some()) {
        let m = card.info.manifest.clone();
        w.edit_connection(
            ConnForm {
                plugin: m.id.clone(),
                id: Some("c1".into()),
                name: "Thuis".into(),
                values: [("address".to_string(), "http://homeassistant.local:8123".to_string())].into(),
                saved: ["token".to_string()].into(),
            },
            &m,
        );
        if let Some(sheet) = w.window.attachedSheet() {
            let path = format!("{prefix}-sheet.png");
            if let Some(view) = sheet.contentView() {
                use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
                view.layoutSubtreeIfNeeded();
                view.displayIfNeeded();
                if let Some(rep) = view.bitmapImageRepForCachingDisplayInRect(view.bounds()) {
                    let rep: Retained<NSBitmapImageRep> = rep;
                    view.cacheDisplayInRect_toBitmapImageRep(view.bounds(), &rep);
                    // SAFETY: a bitmap rep we just made and a valid properties dictionary.
                    if let Some(data) = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &objc2_foundation::NSDictionary::new()) } {
                        data.writeToFile_atomically(&ns(&path), true);
                        println!("{path}");
                    }
                }
            }
        }
    }
}
