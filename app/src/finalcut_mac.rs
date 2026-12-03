//! Sets Final Cut Pro's colour wheels and colour board through macOS's accessibility (the permission
//! CTnext already has for sending keys). What is set and where it is found is decided in
//! `finalcut.rs`; this file only asks Final Cut and tells it.
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

use crate::finalcut::{self, Board, Names, Node, Place, Video, Wheels};
use core_foundation::array::CFArray;
use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(element: CFTypeRef, attribute: CFStringRef, value: *mut CFTypeRef) -> i32;
    fn AXUIElementSetAttributeValue(element: CFTypeRef, attribute: CFStringRef, value: CFTypeRef) -> i32;
    fn AXUIElementPerformAction(element: CFTypeRef, action: CFStringRef) -> i32;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, out: *mut std::ffi::c_void) -> bool;
    fn AXValueGetTypeID() -> core_foundation::base::CFTypeID;
    fn AXUIElementCreateSystemWide() -> CFTypeRef;
}

/// How long Final Cut gets to answer one question: a busy Final Cut must not hold up
/// the console.
const ANSWER_SECONDS: f32 = 0.5;

/// A part of Final Cut's window.
/// DaVinci Resolve's colour controls (see the file).
#[path = "resolve_mac.rs"]
mod resolve_mac;
pub use resolve_mac::{adjust as resolve_adjust, check as resolve_check};

#[derive(Clone)]
struct Element(CFType);

// SAFETY: an accessibility element is a reference to a part of another app (a CF object
// with thread-safe reference counting); macOS allows asking and telling it from any
// thread. CTnext keeps elements either in `FOUND` (used under its lock) or as locals of
// the one thread that found them.
unsafe impl Send for Element {}

/// Whether what an app handed over is an AXValue (a point, a size, a rectangle).
fn is_ax_value(value: &CFType) -> bool {
    // SAFETY: AXValueGetTypeID takes no arguments and only names a type.
    value.type_of() == unsafe { AXValueGetTypeID() }
}

impl Element {
    fn get(&self, attribute: &str) -> Option<CFType> {
        let name = CFString::new(attribute);
        let mut value: CFTypeRef = std::ptr::null();
        // SAFETY: the element and the attribute name are live CF objects for the whole call, and `value` is a valid place for the one result, which is only read when the call says it succeeded.
        let result = unsafe { AXUIElementCopyAttributeValue(self.0.as_CFTypeRef(), name.as_concrete_TypeRef(), &mut value) };
        if result != 0 || value.is_null() {
            return None;
        }
        // SAFETY: on success the call hands over one reference to a CF object ("Copy"), which this wrapper releases when dropped.
        Some(unsafe { CFType::wrap_under_create_rule(value) })
    }

    fn set(&self, value: &CFType) -> bool {
        self.set_attribute("AXValue", value)
    }

    fn set_attribute(&self, attribute: &str, value: &CFType) -> bool {
        let name = CFString::new(attribute);
        // SAFETY: the element, the attribute name and the value are live CF objects for the whole call; the call keeps none of them.
        unsafe { AXUIElementSetAttributeValue(self.0.as_CFTypeRef(), name.as_concrete_TypeRef(), value.as_CFTypeRef()) == 0 }
    }

    fn number(&self, attribute: &str) -> Option<f64> {
        self.get(attribute)?.downcast::<CFNumber>()?.to_f64()
    }

    fn text(&self, attribute: &str) -> Option<String> {
        Some(self.get(attribute)?.downcast::<CFString>()?.to_string())
    }

    fn set_number(&self, value: f64) -> bool {
        self.set(&CFNumber::from(value).as_CFType())
    }

    fn set_text(&self, value: &str) -> bool {
        self.set(&CFString::new(value).as_CFType())
    }

    /// Where it is on the screen: left, top, width, height.
    fn frame(&self) -> Option<[f64; 4]> {
        let value = self.get("AXFrame").filter(is_ax_value)?;
        let mut rect = [0.0f64; 4];
        // SAFETY: `value` is a live AXValue (checked just above); the call checks that it holds a rectangle (kind 3, CGRect: four doubles) before it writes those four doubles to `rect`, and says whether it did.
        let filled = unsafe { AXValueGetValue(value.as_CFTypeRef(), 3, rect.as_mut_ptr().cast()) };
        filled.then_some(rect)
    }

    /// Where it is on the screen (left, top, width, height), also for an app that says
    /// it as a place and a size apart (DaVinci Resolve).
    fn place(&self) -> Option<[f64; 4]> {
        if let Some(frame) = self.frame() {
            return Some(frame);
        }
        let (x, y) = Node::position(self)?;
        let value = self.get("AXSize").filter(is_ax_value)?;
        let mut size = [0.0f64; 2];
        // SAFETY: `value` is a live AXValue (checked just above); the call checks that it holds a size (kind 2, CGSize: two doubles) before it writes those two doubles to `size`, and says whether it did.
        let filled = unsafe { AXValueGetValue(value.as_CFTypeRef(), 2, size.as_mut_ptr().cast()) };
        filled.then_some([x, y, size[0], size[1]])
    }

    fn confirm(&self) -> bool {
        self.perform("AXConfirm")
    }

    fn perform(&self, action: &str) -> bool {
        let action = CFString::new(action);
        // SAFETY: the element and the action name are live CF objects for the whole call.
        unsafe { AXUIElementPerformAction(self.0.as_CFTypeRef(), action.as_concrete_TypeRef()) == 0 }
    }
}

impl Node for Element {
    fn role(&self) -> String {
        self.text("AXRole").unwrap_or_default()
    }

    fn position(&self) -> Option<(f64, f64)> {
        let value = self.get("AXPosition").filter(is_ax_value)?;
        let mut point = [0.0f64; 2];
        // SAFETY: `value` is a live AXValue (checked just above); the call checks that it holds a point (kind 1, CGPoint: two doubles) before it writes those two doubles to `point`, and says whether it did.
        let filled = unsafe { AXValueGetValue(value.as_CFTypeRef(), 1, point.as_mut_ptr().cast()) };
        filled.then_some((point[0], point[1]))
    }

    fn text(&self) -> Option<String> {
        Element::text(self, "AXValue")
    }

    fn chosen(&self) -> bool {
        self.number("AXValue") == Some(1.0)
    }

    fn children(&self) -> Vec<Element> {
        let Some(list) = self.get("AXChildren").and_then(|v| v.downcast::<CFArray>()) else { return Vec::new() };
        // SAFETY: AXChildren is an array of accessibility elements, which are CF objects; each one is retained here ("get rule") so it stays alive after the array is dropped.
        list.iter().filter(|p| !p.is_null()).take(5_000).map(|p| Element(unsafe { CFType::wrap_under_get_rule(*p) })).collect()
    }
}

/// What Final Cut's colour inspector showed when it was last looked at.
enum Shown {
    Wheels(Wheels<Element>),
    Board(Board<Element>),
    Video(Video<Element>),
    /// The number fields of the Color Adjustments correction.
    Adjustments(Vec<Element>),
    /// The Color Curves or the Hue/Saturation Curves (which: `finalcut::CURVES` or
    /// `HUESAT`): of each curve the list of its points.
    Curves(usize, Vec<Element>),
    /// None of these (another correction, another tab, no window).
    Other,
}

/// What was found last, in which Final Cut (its process number), and when.
struct Found {
    pid: i32,
    at: Instant,
    shown: Shown,
}

static FOUND: Mutex<Option<Found>> = Mutex::new(None);
/// When "show the colour wheels" was last said: a turning knob asks many times a second.
static SAID: Mutex<Option<Instant>> = Mutex::new(None);

/// How long what was found is trusted: after that it is looked up again, in case Final
/// Cut shows another clip's or another correction's controls in its place.
const TRUSTED: Duration = Duration::from_secs(2);
/// How long "not there" is believed: looking costs up to a second when Final Cut shows
/// something else, and a turning knob would ask for it at every click.
const MISSED: Duration = Duration::from_secs(1);

/// The Final Cut Pro in front: its process number. None when another app is in front.
fn front_final_cut() -> Option<i32> {
    use objc2_app_kit::NSWorkspace;
    // (the pool: see `actions::front_app`)
    objc2::rc::autoreleasepool(|_| {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let bundle = app.bundleIdentifier()?.to_string();
        bundle.starts_with("com.apple.FinalCut").then(|| app.processIdentifier())
    })
}

/// The running Final Cut Pro, in front or not.
fn running() -> Option<i32> {
    use objc2_app_kit::NSWorkspace;
    objc2::rc::autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .find(|a| a.bundleIdentifier().is_some_and(|b| b.to_string().starts_with("com.apple.FinalCut")))
            .map(|a| a.processIdentifier())
    })
}

/// The key combinations Final Cut's menus show now, as a shortcut set writes them (the
/// keys held, the character). They are the keys of the set in use there and the ones
/// the person gave to a menu item or a workspace: all taken. None when Final Cut is not
/// running or its menus cannot be read. Takes a moment (every menu item is asked).
pub fn menu_keys() -> Option<Vec<(String, String)>> {
    fn collect(e: Element, depth: usize, seen: &mut usize, out: &mut Vec<(String, String)>) {
        *seen += 1;
        if depth > 6 || *seen > 6_000 {
            return;
        }
        if let Some(character) = e.text("AXMenuItemCmdChar").filter(|c| !c.is_empty() && c.len() <= 8) {
            out.push((finalcut::held_in_menu(e.number("AXMenuItemCmdModifiers").unwrap_or(0.0)), character.to_lowercase()));
        }
        for child in e.children().into_iter().take(200) {
            collect(child, depth + 1, seen, out);
        }
    }
    limit_answers();
    let bar = Element(app(running()?)?.get("AXMenuBar")?);
    let mut out = Vec::new();
    collect(bar, 0, &mut 0, &mut out);
    // (a menu bar always shows some keys: none at all means it was not read)
    (!out.is_empty()).then_some(out)
}

/// The name of the shortcut set in use in Final Cut, from its own menu: the checked one
/// in the menu that holds "Customize…" (found by its key, Option-Command-K, so in any
/// language). None when Final Cut is not running or the menu is not as expected.
pub fn set_in_use() -> Option<String> {
    limit_answers();
    let customize = menu_item(running()?, "K", 2.0)?;
    let menu = Element(customize.get("AXParent")?);
    let checked = menu.children().into_iter().take(200).find(|item| item.text("AXMenuItemMarkChar").is_some_and(|mark| !mark.is_empty()))?;
    checked.text("AXTitle").filter(|title| title.len() <= 400)
}

/// Sets how long any app gets to answer a question of ours, once. Set on one element
/// the limit holds for that element only; set on the "system wide" one it holds for
/// every element this process asks, also the parts of Final Cut's window kept for later.
fn limit_answers() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: creating the system-wide element has no preconditions; the result is one owned reference ("Create"), or null.
        let all = unsafe { AXUIElementCreateSystemWide() };
        if all.is_null() {
            return;
        }
        // SAFETY: `all` is the owned, non-null reference made just above; the wrapper releases it when dropped.
        let all = unsafe { CFType::wrap_under_create_rule(all) };
        // SAFETY: `all` is a live element for the whole call, which keeps nothing of it.
        unsafe { AXUIElementSetMessagingTimeout(all.as_CFTypeRef(), ANSWER_SECONDS) };
    });
}

/// Final Cut itself, to ask things of.
fn app(pid: i32) -> Option<Element> {
    limit_answers();
    // SAFETY: creating an element for a process number has no preconditions; the result is one owned reference ("Create"), or null.
    let app = unsafe { AXUIElementCreateApplication(pid) };
    if app.is_null() {
        return None;
    }
    // SAFETY: `app` is the owned, non-null reference made just above; the wrapper releases it when dropped.
    let app = Element(unsafe { CFType::wrap_under_create_rule(app) });
    // SAFETY: `app` is a live element; the time-out applies to every question asked through it and what is found under it.
    unsafe { AXUIElementSetMessagingTimeout(app.0.as_CFTypeRef(), ANSWER_SECONDS) };
    Some(app)
}

/// Final Cut's window. None when it has none: the menus are a thousand parts more, and a
/// Final Cut without a window gives itself as its own part, without end.
fn window(pid: i32) -> Option<Element> {
    let app = app(pid)?;
    app.get("AXMainWindow").or_else(|| app.get("AXFocusedWindow")).map(Element)
}

/// The item in Final Cut's menu bar with a key: "6" with ⌘ alone (`held` 0) is "go to the
/// colour inspector" in every language, "5" the effects browser, "5" with Control too
/// (`held` 4) the transitions browser. Found by its key, as its name is translated.
fn menu_item(pid: i32, key: &str, held: f64) -> Option<Element> {
    fn search(e: Element, key: &str, held: f64, depth: usize, seen: &mut usize) -> Option<Element> {
        *seen += 1;
        if depth > 6 || *seen > 4_000 {
            return None;
        }
        if e.text("AXMenuItemCmdChar").as_deref() == Some(key) && e.number("AXMenuItemCmdModifiers") == Some(held) {
            return Some(e);
        }
        e.children().into_iter().take(200).find_map(|c| search(c, key, held, depth + 1, seen))
    }
    search(Element(app(pid)?.get("AXMenuBar")?), key, held, 0, &mut 0)
}

/// (It only shows the inspector; choosing it again does not hide it.)
fn colour_inspector_item(pid: i32) -> Option<Element> {
    menu_item(pid, "6", 0.0)
}

/// Waits for something of Final Cut's to appear: it is asked every 25 ms, for as long
/// as `tries` times 25 ms, and once at least. The time counts, not the number of
/// questions: one question can take long (a large window, a Final Cut that is slow to
/// answer), and a tester's Final Cut was asked for eighteen seconds.
fn wait_for<T>(tries: usize, mut ask: impl FnMut() -> Option<T>) -> Option<T> {
    let until = Instant::now() + Duration::from_millis(25) * u32::try_from(tries).unwrap_or(u32::MAX).min(400);
    loop {
        if let Some(found) = ask() {
            return Some(found);
        }
        if Instant::now() >= until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// `ctnext --final-cut-shape`: how the parts of Final Cut's window around every list of
/// pictures (the browsers of effects, transitions, titles) are put together: the kinds
/// of parts only, no names and nothing of what they hold. For finding out why a browser
/// is not recognised in a version of Final Cut we do not have.
pub fn shape() -> String {
    use std::fmt::Write;
    fn kind(e: &Element) -> String {
        match e.text("AXSubrole").filter(|s| !s.is_empty() && s.len() <= 60) {
            Some(sub) => format!("{}/{}", e.role().trim_start_matches("AX"), sub.trim_start_matches("AX")),
            None => e.role().trim_start_matches("AX").to_string(),
        }
    }
    /// The kinds of a part's children, the same ones in a row counted.
    fn inside(e: &Element) -> String {
        let mut out: Vec<(String, usize)> = Vec::new();
        for child in e.children().into_iter().take(300) {
            let k = kind(&child);
            match out.last_mut() {
                Some((last, n)) if *last == k => *n += 1,
                _ => out.push((k, 1)),
            }
        }
        out.into_iter().map(|(k, n)| if n > 1 { format!("{k} x{n}") } else { k }).collect::<Vec<_>>().join(", ")
    }
    fn walk(e: Element, above: &mut Vec<Element>, seen: &mut usize, out: &mut String) {
        *seen += 1;
        if above.len() > 40 || *seen > 6_000 {
            return;
        }
        if e.role() == "AXGrid" {
            let _ = writeln!(out, "A list of pictures, {} parts deep:", above.len());
            let _ = writeln!(out, "  the way to it: {}", above.iter().map(kind).collect::<Vec<_>>().join(" > "));
            // the four parts around it, the nearest last
            for (level, part) in above.iter().enumerate().skip(above.len().saturating_sub(4)) {
                let _ = writeln!(out, "  level {level} {}: [{}]", kind(part), inside(part));
            }
            let _ = writeln!(out, "  the list itself: [{}]", inside(&e).chars().take(200).collect::<String>());
            return;
        }
        let children = e.children();
        above.push(e);
        for child in children.into_iter().take(300) {
            walk(child, above, seen, out);
        }
        above.pop();
    }
    limit_answers();
    let Some(pid) = running() else { return "Final Cut Pro is not running\n".into() };
    let Some(window) = window(pid) else { return "Final Cut Pro shows no window here\n".into() };
    let mut out = String::new();
    let began = Instant::now();
    let showing = |held: f64| menu_item(pid, "5", held).and_then(|item| item.text("AXMenuItemMarkChar")).is_some_and(|m| !m.is_empty());
    let _ = writeln!(
        out,
        "Menu: effects browser {}, transitions browser {}",
        if showing(0.0) { "shows" } else { "hidden" },
        if showing(4.0) { "shows" } else { "hidden" }
    );
    let mut seen = 0;
    walk(window, &mut Vec::new(), &mut seen, &mut out);
    let recognised = self::window(pid).and_then(finalcut::find_browser).is_some();
    let _ =
        writeln!(out, "{seen} parts looked at in {} ms; CTnext recognises a browser: {}", began.elapsed().as_millis(), if recognised { "yes" } else { "no" });
    out
}

/// Makes Final Cut show the clip's colour correction of a kind (see `finalcut::WHEELS`),
/// adding one when the clip has none or `add` is true: opens the colour inspector when
/// it is not showing, then chooses from its menu of corrections. The menu shows for a
/// moment. This waits for Final Cut, so it is not for the console's own thread.
fn bring(pid: i32, kind: usize, add: bool) -> Result<(), String> {
    let button = || window(pid).and_then(finalcut::find_corrections);
    let button = match button() {
        Some(b) => b,
        None => {
            let item = colour_inspector_item(pid).ok_or_else(|| t!("Open the Color inspector in Final Cut Pro first").to_string())?;
            item.perform("AXPress");
            wait_for(40, button).ok_or_else(|| t!("Select a clip in Final Cut Pro first").to_string())?
        }
    };
    // (leave no menu open, whatever happens: a press can report a failure and have
    // opened the menu all the same)
    let close = || {
        button.children().iter().for_each(|menu| {
            menu.perform("AXCancel");
        });
    };
    button.perform("AXPress");
    // the items come as the menu opens
    let items = wait_for(20, || Some(button.children().into_iter().flat_map(|menu| menu.children()).collect::<Vec<_>>()).filter(|i| !i.is_empty()));
    let Some(items) = items else {
        close();
        return Err(t!("Final Cut Pro did not open its list of colour corrections").into());
    };
    let titles: Vec<String> = items.iter().take(200).map(|i| i.text("AXTitle").unwrap_or_default()).collect();
    match finalcut::menu_item(&titles, kind, add).and_then(|i| items.get(i)) {
        Some(item) => {
            // (the press may say it failed while the menu did take it: what shows next tells)
            item.perform("AXPress");
            Ok(())
        }
        None => {
            close();
            Err(t!("Final Cut Pro's list of colour corrections is not as CTnext knows it").into())
        }
    }
}

/// Puts `text` in the browser's search field. Final Cut 11 lets it be set; Final Cut 13
/// does not (its field only takes a press): there it is pressed and the text typed, as
/// a person would, while Final Cut is in front. True when the field then says it.
fn search_for(pid: i32, field: &Element, text: &str) -> bool {
    use crate::config::Action;
    // (Final Cut 13 answers "done" to setting it and leaves it as it was: what counts
    // is that the field says it)
    if field.set_text(text) && field.confirm() && field.text("AXValue").unwrap_or_default() == text {
        return true;
    }
    // (the keys go to the app in front: only into Final Cut)
    if front_final_cut() != Some(pid) {
        return false;
    }
    // (twice at most: just after applying an effect Final Cut can still be busy and miss
    // the first keys)
    for _ in 0..2 {
        field.perform("AXPress");
        std::thread::sleep(Duration::from_millis(300));
        let select_all = crate::actions::run(&Action::Shortcut { keys: "cmd+a".into() });
        let typed = if text.is_empty() {
            crate::actions::run(&Action::Shortcut { keys: "delete".into() })
        } else {
            crate::actions::run(&Action::Text { text: text.into() })
        };
        // (the field shows what was typed a moment later)
        if select_all.is_ok() && typed.is_ok() && wait_for(20, || (field.text("AXValue").unwrap_or_default() == text).then_some(())).is_some() {
            return true;
        }
        if front_final_cut() != Some(pid) {
            return false;
        }
    }
    false
}

/// Applies the effect or transition with this name to what is selected in Final Cut: shows
/// the browser, lets it search for the name among all kinds, double-clicks what it found
/// (the pointer jumps there and back) and puts the browser's search back as it was.
/// This waits for Final Cut, so it is not for the console's own thread.
fn apply_in_browser(pid: i32, transitions: bool, name: &str) -> Result<(), String> {
    use core_foundation::array::CFArray;
    let showing = || menu_item(pid, "5", if transitions { 4.0 } else { 0.0 }).filter(|item| item.text("AXMenuItemMarkChar").is_some_and(|m| !m.is_empty()));
    if showing().is_none() {
        let item =
            menu_item(pid, "5", if transitions { 4.0 } else { 0.0 }).ok_or_else(|| t!("Final Cut Pro's menu has no item for this browser").to_string())?;
        item.perform("AXPress");
        // (the other browser looks the same: wait until the menu says this one shows;
        // a Final Cut with a large library takes its time, and the wait ends as soon
        // as it does)
        wait_for(80, showing).ok_or_else(|| t!("Final Cut Pro did not show its browser").to_string())?;
    }
    let browser = wait_for(120, || window(pid).and_then(finalcut::find_browser)).ok_or_else(|| t!("Final Cut Pro did not show its browser").to_string())?;
    let search_before = browser.search.text("AXValue").unwrap_or_default();
    let kinds_before = browser.kinds.as_ref().and_then(|k| k.get("AXSelectedRows"));
    // all kinds: the first line of the list
    if let Some(kinds) = &browser.kinds
        && let Some(all) = kinds.children().into_iter().take(200).find(|r| r.role() == "AXRow")
    {
        kinds.set_attribute("AXSelectedRows", &CFArray::from_CFTypes(&[all.0]).as_CFType());
    }
    let searched = search_for(pid, &browser.search, name);
    // only what shows can be clicked; the search makes the list short enough for that
    let visible = || -> Vec<Element> {
        let list = browser.grid.get("AXVisibleChildren").and_then(|v| v.downcast::<CFArray>());
        // SAFETY: AXVisibleChildren is an array of accessibility elements, which are CF objects; each one is retained here ("get rule") so it stays alive after the array is dropped.
        list.map(|l| l.iter().filter(|p| !p.is_null()).take(500).map(|p| Element(unsafe { CFType::wrap_under_get_rule(*p) })).collect()).unwrap_or_default()
    };
    // The list changes a moment after the search: what it showed before must not be
    // taken for the answer. It counts once it shows the same names twice in a row.
    std::thread::sleep(Duration::from_millis(150));
    let titles = |items: &[Element]| items.iter().map(|i| i.text("AXTitle").unwrap_or_default()).collect::<Vec<String>>();
    let mut before: Option<Vec<String>> = None;
    let found = wait_for(200, || {
        let items = visible();
        let now = titles(&items);
        let settled = before.as_ref() == Some(&now);
        before = Some(now.clone());
        settled.then(|| finalcut::pick(&now, name).and_then(|i| items.into_iter().nth(i).map(|item| (item, now[i].clone())))).flatten()
    });
    let result = match found {
        _ if !searched => Err(t!("Final Cut Pro's browser could not be searched").to_string()),
        Some((item, title)) => {
            // Just before the click, look again: Final Cut still in front (the click
            // goes to whatever is at that place on the screen), and that item still
            // there under that name.
            let frame = item.frame().filter(|[_, _, w, h]| *w > 0.0 && *h > 0.0);
            match frame {
                Some([x, y, w, h]) if front_final_cut() == Some(pid) && item.text("AXTitle").as_deref() == Some(title.as_str()) => {
                    crate::actions::double_click(x + w / 2.0, y + h / 2.0)
                }
                _ => Err(t!("Final Cut Pro was no longer in front, so nothing was clicked").to_string()),
            }
        }
        None if transitions => Err(t!("Final Cut Pro has no transition called \"{name}\", or more than one like it", name = name)),
        None => Err(t!("Final Cut Pro has no effect called \"{name}\", or more than one like it", name = name)),
    };
    // as it was, also when nothing was found
    std::thread::sleep(Duration::from_millis(300));
    search_for(pid, &browser.search, &search_before);
    // The search field keeps the keyboard otherwise (Final Cut 13): ⌘Z would then undo
    // the typing in it instead of the effect. Back to the timeline, as a person would.
    if front_final_cut() == Some(pid)
        && let Some(keys) = final_cut_keys_now().get("GoToTimeline")
    {
        let _ = crate::actions::run(&crate::config::Action::Shortcut { keys: keys.clone() });
    }
    if let (Some(kinds), Some(before)) = (&browser.kinds, kinds_before) {
        kinds.set_attribute("AXSelectedRows", &before);
    }
    result
}

/// Whether an effect or transition is being applied.
static APPLYING: AtomicBool = AtomicBool::new(false);
/// Why the last one could not be applied, until it was said.
static NOT_APPLIED: Mutex<Option<String>> = Mutex::new(None);

/// Applies an effect or a transition by its name to what is selected in Final Cut Pro.
/// Does nothing while another app is in front. The work is done on a thread of its own;
/// when it fails, the log file says so at once and the next press says it too.
pub fn apply_named(transitions: bool, name: &str) -> Result<(), String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(t!("No effect or transition chosen").into());
    }
    let Some(pid) = front_final_cut() else { return Ok(()) };
    if !crate::actions::has_input_permission() {
        return said_now(t!("CTnext needs the Accessibility permission to turn Final Cut Pro's colour controls").into());
    }
    // why the last one failed: said now, in CTnext's own log (this press tries again all
    // the same)
    let failed = NOT_APPLIED.lock().unwrap_or_else(|e| e.into_inner()).take();
    let said = failed.map_or(Ok(()), Err);
    if APPLYING.swap(true, Ordering::SeqCst) {
        return said;
    }
    let started = std::thread::Builder::new().name("ctnext-final-cut-apply".into()).spawn(move || {
        if let Err(why) = apply_in_browser(pid, transitions, &name) {
            crate::util::logfile::write(&why);
            *NOT_APPLIED.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
        }
        APPLYING.store(false, Ordering::SeqCst);
    });
    if started.is_err() {
        APPLYING.store(false, Ordering::SeqCst);
    }
    said
}

/// `ctnext --final-cut-apply effect|transition <name>`: applies it in the running Final
/// Cut Pro (which must be in front for the double click to land) and says how it went.
pub fn apply_check(transitions: bool, name: &str) -> String {
    use objc2_app_kit::NSWorkspace;
    let pid = objc2::rc::autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .find(|a| a.bundleIdentifier().is_some_and(|b| b.to_string().starts_with("com.apple.FinalCut")))
            .map(|a| a.processIdentifier())
    });
    let Some(pid) = pid else { return "Final Cut Pro is not running\n".into() };
    // (run from a terminal, the terminal is in front: Final Cut first, as Try does)
    crate::actions::bring_to_front(crate::actions::FINAL_CUT_APP);
    if wait_for(60, || (front_final_cut() == Some(pid)).then_some(())).is_none() {
        return "Final Cut Pro did not come to the front\n".into();
    }
    let began = Instant::now();
    match apply_in_browser(pid, transitions, name) {
        Ok(()) => format!("double-clicked \"{name}\" in the browser ({} ms)\n", began.elapsed().as_millis()),
        Err(why) => format!("not applied: {why}\n"),
    }
}

/// Whether a `bring` is on its way.
static BRINGING: AtomicBool = AtomicBool::new(false);
/// A `bring` that was done: when, for which kind, and how it went.
type Brought = (Instant, usize, Result<(), String>);
/// The last `bring` that was not asked for by an "add" key, or an add that failed.
static BROUGHT: Mutex<Option<Brought>> = Mutex::new(None);

/// Starts a `bring` on a thread of its own, unless one is on its way.
fn start_bring(pid: i32, kind: usize, add: bool) {
    if BRINGING.swap(true, Ordering::SeqCst) {
        return;
    }
    let started = std::thread::Builder::new().name("ctnext-final-cut".into()).spawn(move || {
        let result = bring(pid, kind, add);
        // Final Cut needs a moment to show what was chosen: until then a dial finds
        // nothing. Wait for it here (a second and a half at most), so the next click
        // of the dial is not told that Final Cut does not show it.
        let showing = result.is_ok() && !add && wait_for(60, || shows(&look(pid), kind).then_some(())).is_some();
        // what was found before is of the correction that showed until now
        *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = None;
        // the turns made meanwhile, together
        let waited = WAITING.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some((place, step)) = waited.filter(|(place, _)| showing && place.kind() == kind) {
            adjust_in(pid, place, step);
        }
        if !add || result.is_err() {
            *BROUGHT.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), kind, result));
        }
        BRINGING.store(false, Ordering::SeqCst);
    });
    if started.is_err() {
        BRINGING.store(false, Ordering::SeqCst);
    }
}

/// The turns of a dial that wait for Final Cut to show what the dial is on.
static WAITING: Mutex<Option<(Place, i32)>> = Mutex::new(None);

fn wait_with(place: Place, step: i32) {
    let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    *waiting = Some(finalcut::waiting(waiting.take(), place, step));
}

/// Whether what the inspector shows is the correction of this kind.
fn shows(shown: &Shown, kind: usize) -> bool {
    matches!((shown, kind), (Shown::Wheels(_), finalcut::WHEELS) | (Shown::Board(_), finalcut::BOARD) | (Shown::Adjustments(_), finalcut::ADJUSTMENTS))
        || matches!(shown, Shown::Curves(shown, _) if *shown == kind)
}

/// What the inspector shows now: one walk of the window for its scroll areas, then a
/// look at each (the walk is what costs; a hundred questions to Final Cut or more).
fn look(pid: i32) -> Shown {
    let Some(window) = window(pid) else { return Shown::Other };
    let areas = finalcut::scroll_areas(window);
    let names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    let names = names.as_ref().filter(|(of, _)| *of == pid).map(|(_, names)| names);
    for area in &areas {
        if let Some(wheels) = finalcut::wheels_of(area) {
            return Shown::Wheels(wheels);
        }
        if let Some(board) = finalcut::board_of(area) {
            return Shown::Board(board);
        }
        if let Some(fields) = finalcut::adjustments_of(area) {
            return Shown::Adjustments(fields);
        }
        if let Some((kind, lists)) = finalcut::curves_of(area) {
            return Shown::Curves(kind, lists);
        }
        if let Some(video) = names.and_then(|names| finalcut::video_of(area, names)) {
            return Shown::Video(video);
        }
    }
    Shown::Other
}

/// How Final Cut names the controls of its Video inspector, in every language it comes
/// in, and of which Final Cut (its process number) that was read.
static NAMES: Mutex<Option<(i32, Names)>> = Mutex::new(None);
static NAMES_LOADING: AtomicBool = AtomicBool::new(false);

/// Reads those names from Final Cut's own lists of texts (one per language, inside the
/// app). Takes a moment: not for the console's own thread.
fn load_names(pid: i32) {
    use objc2_app_kit::NSRunningApplication;
    let app = objc2::rc::autoreleasepool(|_| NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?.bundleURL()?.path().map(|p| p.to_string()));
    let mut names = Names::new();
    let resources = app.map(|a| std::path::Path::new(&a).join("Contents/Frameworks/Flexo.framework/Versions/A/Resources"));
    let languages = resources.and_then(|r| std::fs::read_dir(r).ok()).into_iter().flatten().flatten().take(200);
    for language in languages.filter(|l| l.path().extension().is_some_and(|x| x == "lproj")).take(60) {
        let Some(texts) = crate::finalcut_set::read_plist(&language.path().join("FFLocalizable.strings")) else { continue };
        for key in finalcut::VIDEO.iter().flat_map(|v| [v.1, v.2]) {
            if let Some(text) = texts[key].as_str().filter(|t| !t.is_empty() && t.len() <= 200) {
                let all = names.entry(key.to_string()).or_default();
                if !all.iter().any(|a| a == text) {
                    all.push(text.to_string());
                }
            }
        }
    }
    *NAMES.lock().unwrap_or_else(|e| e.into_inner()) = Some((pid, names));
    *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Whether the names are there; when not, reading them is started.
fn names_ready(pid: i32) -> bool {
    if NAMES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|(of, _)| *of == pid) {
        return true;
    }
    if !NAMES_LOADING.swap(true, Ordering::SeqCst) {
        let started = std::thread::Builder::new().name("ctnext-final-cut-names".into()).spawn(move || {
            load_names(pid);
            NAMES_LOADING.store(false, Ordering::SeqCst);
        });
        if started.is_err() {
            NAMES_LOADING.store(false, Ordering::SeqCst);
        }
    }
    false
}

/// The volume of the selected clips one dB per step up or down, or (step 0) back to
/// 0 dB: Final Cut's own commands, with the keys they have in the set Final Cut uses.
fn volume(step: i32, command: Option<&str>) -> Result<(), String> {
    let keys = final_cut_keys_now();
    let (command, times) = finalcut::volume_command(step, command);
    let Some(k) = keys.get(command) else {
        return Err(t!("This Final Cut Pro command has no key: make the shortcut set (File → Shortcut Set for Final Cut Pro…)").into());
    };
    // (a fast turn: at most ten steps at once, as for any action)
    for _ in 0..times.min(10) {
        crate::actions::run(&crate::config::Action::Shortcut { keys: k.clone() })?;
    }
    Ok(())
}

/// The keys of Final Cut's commands now: read again only when CTnext's set changed.
fn final_cut_keys_now() -> std::collections::BTreeMap<String, String> {
    use std::collections::BTreeMap;
    /// When CTnext's set was last changed, and its keys then.
    type Kept = (Option<std::time::SystemTime>, BTreeMap<String, String>);
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let own = crate::finalcut_set::kept_here();
    let changed = std::fs::metadata(&own).and_then(|m| m.modified()).ok();
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((when, keys)) = kept.as_ref()
        && *when == changed
        && !keys.is_empty()
    {
        return keys.clone();
    }
    // (without CTnext's own set: the standard set of the Final Cut on this Mac, found
    // among the installed apps; macOS alone does not know Final Cut 13 or a trial by name)
    let apps: Vec<String> = crate::catalog::list_apps().into_iter().map(|a| a.path).collect();
    let keys = crate::original_import::final_cut_keys(&apps, &own);
    *kept = Some((changed, keys.clone()));
    keys
}

/// Turns one control of Final Cut Pro's colour wheels or colour board `step` steps (0:
/// back to rest). Does nothing while another app is in front.
pub fn adjust(control: &str, step: i32) -> Result<(), String> {
    let Some(place) = finalcut::place(control) else {
        return Err(t!("Unknown Final Cut Pro control: {control}", control = control));
    };
    let Some(pid) = front_final_cut() else { return Ok(()) };
    // (keys to Final Cut in front: nothing to find in its window)
    if let Place::Volume { command } = place {
        return volume(step, command);
    }
    if !crate::actions::has_input_permission() {
        return said_now(t!("CTnext needs the Accessibility permission to turn Final Cut Pro's colour controls").into());
    }
    if let Place::Show { kind } = place {
        // (nothing to do when it shows already: the menu would only flash)
        if !shows(&look(pid), kind) {
            start_bring(pid, kind, false);
        }
        return Ok(());
    }
    if let Place::Add { kind } = place {
        start_bring(pid, kind, true);
        // (how an add went shows in Final Cut; a failure is said at the next press)
        let failed = BROUGHT.lock().unwrap_or_else(|e| e.into_inner()).take_if(|(_, k, r)| *k == kind && r.is_err());
        return failed.map_or(Ok(()), |(_, _, result)| result);
    }
    if let Place::Video { .. } = place {
        // (the first click reads Final Cut's names for these controls; the next ones turn)
        if !names_ready(pid) || adjust_in(pid, place, step) {
            return Ok(());
        }
        return said_now(t!("Show the Video inspector of Final Cut Pro with Compositing and Transform unfolded first").into());
    }
    // While Final Cut is switching to the correction, the turns wait and are made
    // together once it shows (they were lost before, and the dial seemed dead).
    if BRINGING.load(Ordering::SeqCst) {
        wait_with(place, step);
        return Ok(());
    }
    if adjust_in(pid, place, step) {
        return Ok(());
    }
    // What the control is on is not showing: let Final Cut show it, and the next click
    // of the knob finds it. Not again within a few seconds: when it is still not found
    // then (one wheel showing instead of four, say), asking again would only make the
    // menu flash at every click.
    let kind = place.kind();
    let recent = BROUGHT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(at, k, _)| *k == kind && at.elapsed() < Duration::from_secs(5))
        .map(|(_, _, r)| r.clone());
    match recent {
        None => {
            wait_with(place, step);
            start_bring(pid, kind, false);
            Ok(())
        }
        Some(Err(why)) => said_now(why),
        Some(Ok(())) => said_now(match place {
            Place::Board { .. } => t!("Final Cut Pro does not show its colour board as CTnext knows it").into(),
            Place::Curve { .. } => t!("Final Cut Pro does not show its curves as CTnext knows them").into(),
            Place::Adjust { .. } => t!("Final Cut Pro does not show its Color Adjustments as CTnext knows them").into(),
            _ => t!("Final Cut Pro does not show four colour wheels: choose All Wheels under View in the Color inspector").into(),
        }),
    }
}

/// Whether the control of the Final Cut with this process number took its new value.
fn adjust_in(pid: i32, place: Place, step: i32) -> bool {
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    // (twice: what was found may be gone, e.g. another clip; thrice for the board, whose
    // other tab is chosen first and then has to be looked at again)
    for _ in 0..3 {
        let known = found.as_ref().filter(|f| f.pid == pid && f.at.elapsed() < if matches!(f.shown, Shown::Other) { MISSED } else { TRUSTED });
        if known.is_none() {
            *found = Some(Found { pid, at: Instant::now(), shown: look(pid) });
        }
        let Some(f) = found.as_ref() else { return false };
        match apply(&f.shown, place, step) {
            Some(true) => return true,
            // (changed under our hands: look again)
            Some(false) => *found = None,
            None => return false,
        }
    }
    false
}

/// Whether the control took its new value; None when what shows is not what the control
/// is on.
fn apply(shown: &Shown, place: Place, step: i32) -> Option<bool> {
    let done = match (shown, place) {
        (Shown::Curves(shown, lists), Place::Curve { kind, curve, high }) if *shown == kind => lists.get(curve).and_then(|list| {
            // (the points as they are now: the person can add and remove them)
            let points = list.children();
            let point = if high { points.last() } else { points.first() }?;
            let value = finalcut::curve_point(&point.text("AXValue")?, step, kind, finalcut::curve_rest(kind, high))?;
            Some(point.set_text(&value))
        }),
        (Shown::Wheels(w), Place::Slider { index, unit, rest }) => w.sliders.get(index).and_then(|s| {
            let value = finalcut::slider_value(s.number("AXValue")?, step, unit, rest, s.number("AXMinValue")?, s.number("AXMaxValue")?)?;
            Some(s.set_number(value))
        }),
        (Shown::Wheels(w), Place::Hue { index }) => w.fields.get(index).and_then(|f| {
            let text = finalcut::hue_text(&f.text("AXValue")?, step)?;
            Some(f.set_text(&text) && f.confirm())
        }),
        (Shown::Wheels(w), Place::Beside { wheel, which }) => w.wheels.get(wheel).and_then(|x| x.beside.get(which)).and_then(|v| {
            let value = finalcut::beside_value(v.number("AXValue")?, step)?;
            Some(v.set_number(value))
        }),
        (Shown::Wheels(w), Place::Colour { wheel, channel }) => w.wheels.get(wheel).and_then(|x| {
            let text = finalcut::colour_text(&x.colour.text("AXValue")?, channel, step)?;
            Some(x.colour.set_text(&text))
        }),
        (Shown::Wheels(w), Place::Push { wheel, vertical }) => w.wheels.get(wheel).and_then(|x| {
            let text = finalcut::colour_pushed(&x.colour.text("AXValue")?, step, vertical)?;
            Some(x.colour.set_text(&text))
        }),
        (Shown::Board(b), Place::Board { tab, puck, angle }) => match b.field(tab, puck, angle) {
            Some(f) => f.text("AXValue").and_then(|now| finalcut::board_text(&now, step, puck, angle)).map(|text| f.set_text(&text) && f.confirm()),
            // Another tab of the board shows: choose the right one. What was found is
            // of the old tab, so it is looked at again ("not taken" asks for that).
            None => {
                let wanted = b.tabs.get(tab)?;
                wanted.perform("AXPress");
                // (a moment for Final Cut to show the tab, at most a tenth of a second:
                // looked at too soon the old tab still shows)
                let shown = wait_for(4, || wanted.chosen().then_some(()));
                return shown.map(|()| false);
            }
        },
        (Shown::Adjustments(fields), Place::Adjust { index }) => fields.get(index).and_then(|f| {
            let text = finalcut::adjust_text(&f.text("AXValue")?, step)?;
            Some(f.set_text(&text) && f.confirm())
        }),
        (Shown::Video(v), Place::Video { which }) => {
            let f = v.fields.get(which).and_then(Option::as_ref)?;
            f.text("AXValue").and_then(|now| finalcut::video_text(&now, step, which)).map(|text| f.set_text(&text) && f.confirm())
        }
        _ => return None,
    };
    Some(done.unwrap_or(false))
}

/// Whether what shows is what the control is on.
fn adjust_shows(shown: &Shown, place: Place) -> bool {
    let on_wheels = matches!(place, Place::Slider { .. } | Place::Hue { .. } | Place::Beside { .. } | Place::Colour { .. } | Place::Push { .. });
    matches!((shown, place), (Shown::Board(_), Place::Board { .. }) | (Shown::Video(_), Place::Video { .. }) | (Shown::Adjustments(_), Place::Adjust { .. }))
        || matches!((shown, place), (Shown::Curves(shown, _), Place::Curve { kind, .. }) if *shown == kind)
        || (on_wheels && matches!(shown, Shown::Wheels(_)))
}

/// The message, unless it was said a moment ago.
fn said_now(message: String) -> Result<(), String> {
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if said.is_some_and(|at| at.elapsed() < Duration::from_secs(5)) {
        return Ok(());
    }
    *said = Some(Instant::now());
    Err(message)
}

/// `ctnext --final-cut-check [control step]`: what CTnext sees of the colour wheels or
/// the colour board of the Final Cut Pro that is running (in front or not), in words.
/// With a control and a step it also turns that control once.
pub fn check(turn: Option<(&str, i32)>) -> String {
    use std::fmt::Write;
    let Some(pid) = running() else { return "Final Cut Pro is not running\n".into() };
    load_names(pid);
    let began = Instant::now();
    let shown = look(pid);
    let what = match &shown {
        Shown::Video(_) => "the Video inspector",
        Shown::Adjustments(_) => "the Color Adjustments correction",
        Shown::Wheels(_) => "the colour wheels",
        Shown::Curves(kind, _) if *kind == finalcut::CURVES => "the Color Curves correction",
        Shown::Curves(..) => "the Hue/Saturation Curves correction",
        Shown::Board(b) => ["the colour board, tab colour", "the colour board, tab saturation", "the colour board, tab exposure"]
            .get(b.tab)
            .copied()
            .unwrap_or("the colour board"),
        Shown::Other => "neither the four colour wheels, nor the colour board, nor the Video inspector's controls",
    };
    let mut out = format!("Final Cut Pro shows {what} (looked for {} ms)\n", began.elapsed().as_millis());
    // (the browser of effects or transitions, as the action that applies one needs it)
    let showing = |held: f64| menu_item(pid, "5", held).and_then(|item| item.text("AXMenuItemMarkChar")).is_some_and(|m| !m.is_empty());
    let browser = match (showing(0.0), showing(4.0)) {
        (true, _) => "the effects browser shows",
        (_, true) => "the transitions browser shows",
        _ => "no browser of effects or transitions shows",
    };
    let recognised = match window(pid).and_then(finalcut::find_browser) {
        Some(b) if b.kinds.is_some() => "its search field, its list and its kinds are found",
        Some(_) => "its search field and its list are found (the kinds are hidden)",
        None => "none is found in the window",
    };
    let _ = writeln!(out, "Final Cut Pro's menu says {browser}; {recognised}");
    let value = |shown: &Shown, control: &str| match (shown, finalcut::place(control)?) {
        (Shown::Wheels(w), Place::Slider { index, .. }) => w.sliders.get(index)?.number("AXValue").map(|v| v.to_string()),
        (Shown::Wheels(w), Place::Hue { index }) => w.fields.get(index)?.text("AXValue"),
        (Shown::Wheels(w), Place::Beside { wheel, which }) => w.wheels.get(wheel)?.beside.get(which)?.number("AXValue").map(|v| v.to_string()),
        (Shown::Wheels(w), Place::Colour { wheel, .. } | Place::Push { wheel, .. }) => w.wheels.get(wheel)?.colour.text("AXValue"),
        (Shown::Board(b), Place::Board { tab, puck, angle }) => b.field(tab, puck, angle)?.text("AXValue"),
        (Shown::Video(v), Place::Video { which }) => v.fields.get(which)?.as_ref()?.text("AXValue"),
        (Shown::Adjustments(fields), Place::Adjust { index }) => fields.get(index)?.text("AXValue"),
        (Shown::Curves(shown, lists), Place::Curve { kind, curve, high }) if *shown == kind => {
            let points = lists.get(curve)?.children();
            if high { points.last() } else { points.first() }?.text("AXValue")
        }
        _ => None,
    };
    for (control, _) in finalcut::CONTROLS {
        if let Some(v) = value(&shown, control) {
            let _ = writeln!(out, "  {control:<28} {v}");
        }
    }
    if let Some((control, step)) = turn {
        let before = value(&shown, control);
        // (as a knob does it: what the control is on is shown first; an "add" adds)
        let brought = match finalcut::place(control) {
            Some(Place::Add { kind }) => Some(bring(pid, kind, true)),
            Some(Place::Video { .. }) => None,
            Some(place) if !adjust_shows(&shown, place) => Some(bring(pid, place.kind(), false)),
            _ => None,
        };
        if let Some(result) = &brought {
            let _ = writeln!(out, "asked Final Cut Pro to show or add it: {}", result.as_ref().map_or_else(|e| e.clone(), |_| "done".into()));
            // (Final Cut needs a moment to show it: wait until it does, two seconds at most)
            let _ = wait_for(80, || finalcut::place(control).filter(|place| adjust_shows(&look(pid), *place)));
            *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        let took = finalcut::place(control).is_some_and(|place| adjust_in(pid, place, step));
        let after = value(&look(pid), control);
        let show = |v: Option<String>| v.unwrap_or_else(|| "not showing".into());
        let _ = writeln!(out, "{control} {step:+}: {} → {} ({})", show(before), show(after), if took { "taken" } else { "not taken" });
    }
    out
}
