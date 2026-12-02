//! Turning DaVinci Resolve's colour controls: a drag over the control's number, as with
//! the mouse (see `resolve`). A part of `finalcut_mac`, whose way of asking macOS about
//! another app's window it shares.

use super::{Instant, Mutex, limit_answers, said_now, window};
use crate::resolve;
use core_graphics::event::{CGEvent, CGEventTapLocation, CGEventType, CGMouseButton};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use std::time::Duration;

/// A drag that is going on: over which control's number, where the pointer was before
/// (it goes back there), where the drag began, how far it is now, and when the dial
/// was last turned.
struct Drag {
    control: usize,
    home: CGPoint,
    start: CGPoint,
    offset: f64,
    last: Instant,
}

static DRAG: Mutex<Option<Drag>> = Mutex::new(None);
/// Where the numbers and their names are on the screen, of which Resolve (its process
/// number), and when that was looked up: good for a moment.
type Places = (Instant, i32, Shown);
/// Of each number its frame, and where its name stands.
type Shown = (Vec<[f64; 4]>, Vec<Option<(f64, f64)>>);
static PLACES: Mutex<Option<Places>> = Mutex::new(None);
const TRUSTED: Duration = Duration::from_secs(2);
/// After this long without a turn the button is let go and the pointer goes back.
const LET_GO: Duration = Duration::from_millis(400);
/// A drag further than this from where it began takes a new grip there: the pointer
/// stays near the number instead of wandering over the screen.
const FAR: f64 = 160.0;

/// The running DaVinci Resolve when it is the app in front.
fn front_resolve() -> Option<i32> {
    use objc2_app_kit::NSWorkspace;
    objc2::rc::autoreleasepool(|_| {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let bundle = app.bundleIdentifier()?.to_string().to_lowercase();
        bundle.starts_with("com.blackmagic-design.davinciresolve").then(|| app.processIdentifier())
    })
}

/// Where the numbers of the primaries are now (see `PLACES`). None when the Color page
/// does not show them. `again`: looked up afresh, not taken from what was kept.
fn places(pid: i32, again: bool) -> Option<Shown> {
    let mut kept = PLACES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, of, shown)) = kept.as_ref()
        && !again
        && *of == pid
        && at.elapsed() < TRUSTED
    {
        return Some(shown.clone());
    }
    limit_answers();
    let shown = resolve::find_primaries(window(pid)?)?;
    let frames: Vec<[f64; 4]> = shown.numbers.iter().map(|n| n.place()).collect::<Option<_>>()?;
    let shown = (frames, shown.names);
    *kept = Some((Instant::now(), pid, shown.clone()));
    Some(shown)
}

fn post(kind: CGEventType, at: CGPoint) {
    if let Ok(source) = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        && let Ok(event) = CGEvent::new_mouse_event(source, kind, at, CGMouseButton::Left)
    {
        event.post(CGEventTapLocation::HID);
    }
}

/// Lets go of a drag: the button up where the pointer is, the pointer back where it was.
fn finish(drag: Drag) {
    post(CGEventType::LeftMouseUp, CGPoint::new(drag.start.x + drag.offset, drag.start.y));
    std::thread::sleep(Duration::from_millis(10));
    post(CGEventType::MouseMoved, drag.home);
}

/// Turns a control of DaVinci Resolve's Color page `step` steps; 0 puts it back (a
/// double click on its name, as in Resolve). Does nothing while another app is in
/// front. The pointer goes to the control's number for the drag and back afterwards.
pub fn adjust(control: &str, step: i32) -> Result<(), String> {
    let Some(index) = resolve::index(control) else {
        return Err(t!("Unknown DaVinci Resolve control: {control}", control = control));
    };
    let Some(pid) = front_resolve() else { return Ok(()) };
    if !crate::actions::has_input_permission() {
        return said_now(t!("CTnext needs the Accessibility permission to turn DaVinci Resolve's colour controls").into());
    }
    // What was looked up is used only while the same control goes on turning. A new
    // grip or a reset looks again: Resolve's layout may have changed since, and the
    // click would land where the control was.
    let turning = DRAG.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|d| d.control == index);
    let Some((frames, names)) = places(pid, step == 0 || !turning) else {
        return said_now(t!("Show the Color page of DaVinci Resolve with its colour wheels (Primaries) first").into());
    };
    let Some([x, y, w, h]) = frames.get(index).copied().filter(|[_, _, w, h]| *w > 0.0 && *h > 0.0) else { return Ok(()) };
    let mut going = DRAG.lock().unwrap_or_else(|e| e.into_inner());
    if step == 0 {
        if let Some(drag) = going.take() {
            finish(drag);
        }
        drop(going);
        // (what it shows after this is no longer what was looked up)
        return match names.get(index).copied().flatten() {
            Some((nx, ny)) => crate::actions::double_click(nx + 8.0, ny + 8.0),
            None => Ok(()),
        };
    }
    // another control than the one being dragged: let that one go first
    if going.as_ref().is_some_and(|d| d.control != index)
        && let Some(drag) = going.take()
    {
        finish(drag);
    }
    let start = CGPoint::new(x + w / 2.0, y + h / 2.0);
    let grip = |at: CGPoint| {
        post(CGEventType::MouseMoved, at);
        std::thread::sleep(Duration::from_millis(15));
        post(CGEventType::LeftMouseDown, at);
        std::thread::sleep(Duration::from_millis(15));
    };
    if going.is_none() {
        let home = CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok().and_then(|s| CGEvent::new(s).ok()).map(|e| e.location()).unwrap_or(start);
        grip(start);
        *going = Some(Drag { control: index, home, start, offset: 0.0, last: Instant::now() });
        // let go once the turning stops
        let started = std::thread::Builder::new().name("ctnext-resolve-drag".into()).spawn(|| {
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let mut going = DRAG.lock().unwrap_or_else(|e| e.into_inner());
                match going.as_ref() {
                    Some(drag) if drag.last.elapsed() < LET_GO => {}
                    _ => {
                        if let Some(drag) = going.take() {
                            finish(drag);
                        }
                        break;
                    }
                }
            }
        });
        if started.is_err()
            && let Some(drag) = going.take()
        {
            finish(drag);
            return Ok(());
        }
    }
    if let Some(drag) = going.as_mut() {
        let by = resolve::drag_for(index, step);
        if (drag.offset + by).abs() > FAR {
            // a new grip where the drag began
            post(CGEventType::LeftMouseUp, CGPoint::new(drag.start.x + drag.offset, drag.start.y));
            std::thread::sleep(Duration::from_millis(15));
            grip(drag.start);
            drag.offset = 0.0;
        }
        drag.offset += by;
        drag.last = Instant::now();
        post(CGEventType::LeftMouseDragged, CGPoint::new(drag.start.x + drag.offset, drag.start.y));
    }
    Ok(())
}

/// `ctnext --resolve-check [control step]`: what CTnext sees of the running DaVinci
/// Resolve's primaries; with a control and a step it says where it would drag (the drag
/// itself needs Resolve in front and is not made here).
pub fn check() -> String {
    use objc2_app_kit::NSWorkspace;
    use std::fmt::Write;
    let pid = objc2::rc::autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .find(|a| a.bundleIdentifier().is_some_and(|b| b.to_string().to_lowercase().starts_with("com.blackmagic-design.davinciresolve")))
            .map(|a| a.processIdentifier())
    });
    let Some(pid) = pid else { return "DaVinci Resolve is not running\n".into() };
    limit_answers();
    let began = Instant::now();
    let Some(shown) = window(pid).and_then(resolve::find_primaries) else {
        return format!("DaVinci Resolve does not show its Primaries colour wheels (looked for {} ms)\n", began.elapsed().as_millis());
    };
    let mut out = format!("DaVinci Resolve shows its primaries (looked for {} ms)\n", began.elapsed().as_millis());
    for ((control, _), number) in resolve::CONTROLS.iter().zip(&shown.numbers) {
        let at = number.place().map_or("?".to_string(), |[x, y, w, h]| format!("{x:.0},{y:.0} {w:.0}x{h:.0}"));
        let _ = writeln!(out, "  {control:<12} {:<10} at {at}", number.text("AXValue").unwrap_or_default());
    }
    out
}
