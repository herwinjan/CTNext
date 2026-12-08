//! The Mac locked, its screens asleep or the Mac itself going to sleep: the console's
//! screens and lamps go dark too, and come back after (as the original software did).
#![allow(unsafe_code)] // see AGENTS.md: AppKit and Foundation notifications

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::time::Duration;

/// Why the console is dark now: each reason a bit (all gone: light again).
static REASONS: AtomicU8 = AtomicU8::new(0);
/// When the reasons last changed (seconds since 1970), for `recheck`.
static CHANGED_AT: AtomicU64 = AtomicU64::new(0);
const LOCKED: u8 = 1;
const SCREENS_ASLEEP: u8 = 2;
const MAC_ASLEEP: u8 = 4;

/// A reason began (`on`) or ended; gives back whether the console should be dark now.
/// The reasons are counted apart: unlocking while the screens still sleep keeps it dark.
fn note(reason: u8, on: bool) -> bool {
    CHANGED_AT.store(unix_now(), Ordering::SeqCst);
    // The screens waking or the Mac unlocked means the Mac is awake: some Macs say "woke"
    // up to half a minute later than that (issue #8), and the console stayed dark meanwhile.
    let gone = if !on && reason != MAC_ASLEEP { reason | MAC_ASLEEP } else { reason };
    let now = if on { REASONS.fetch_or(reason, Ordering::SeqCst) | reason } else { REASONS.fetch_and(!gone, Ordering::SeqCst) & !gone };
    now != 0
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// How long the reasons must stand before `recheck` looks: macOS says the Mac will sleep
/// a moment before it does (and is awake meanwhile), and locking takes a moment too.
const SETTLE: Duration = Duration::from_secs(10);

/// The reasons as they really are now: the Mac runs (so it is not asleep), and macOS is
/// asked whether it is locked and its screen asleep. Only reasons that are no longer
/// there go; one that is there but was not told stays out (the notifications set those).
/// None: nothing to change (also within `SETTLE` of the last change).
pub fn corrected(reasons: u8, locked: bool, screens_asleep: bool, since_change: Duration) -> Option<u8> {
    if reasons == 0 || since_change < SETTLE {
        return None;
    }
    let mut now = reasons & !MAC_ASLEEP;
    if !locked {
        now &= !LOCKED;
    }
    if !screens_asleep {
        now &= !SCREENS_ASLEEP;
    }
    (now != reasons).then_some(now)
}

/// While the console is dark: checks with macOS whether it should still be (a missed
/// "unlocked" or "woke" message kept it dark). Gives the reasons it dropped, in words,
/// and whether the console may light up now; None when nothing changed. Cheap (no
/// helper program), and it never keeps the Mac awake: while the Mac sleeps nothing runs.
pub fn recheck() -> Option<(Vec<&'static str>, bool)> {
    let reasons = REASONS.load(Ordering::SeqCst);
    if reasons == 0 {
        return None;
    }
    let since = Duration::from_secs(unix_now().saturating_sub(CHANGED_AT.load(Ordering::SeqCst)));
    let locked = screen_locked();
    let asleep = core_graphics::display::CGDisplay::main().is_asleep();
    let now = corrected(reasons, locked, asleep, since)?;
    // (only if no notification changed them meanwhile)
    REASONS.compare_exchange(reasons, now, Ordering::SeqCst, Ordering::SeqCst).ok()?;
    CHANGED_AT.store(unix_now(), Ordering::SeqCst);
    let dropped = reasons & !now;
    let words: Vec<&str> = [(MAC_ASLEEP, "asleep"), (LOCKED, "locked"), (SCREENS_ASLEEP, "screens asleep")]
        .iter()
        .filter(|(bit, _)| dropped & bit != 0)
        .map(|(_, w)| *w)
        .collect();
    Some((words, now == 0))
}

// SAFETY: CGSessionCopyCurrentDictionary as CoreGraphics declares it (CGSession.h): no
// arguments, a dictionary we own (released below) or null.
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGSessionCopyCurrentDictionary() -> core_foundation::dictionary::CFDictionaryRef;
}

/// `ctnext --sleep-check`: what macOS says now about the lock and the screens (only read).
pub fn check() -> String {
    format!("screen locked: {}\nscreens asleep: {}\n", screen_locked(), core_graphics::display::CGDisplay::main().is_asleep())
}

/// Whether the login session's screen is locked now (macOS's own answer).
fn screen_locked() -> bool {
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::CFString;
    // SAFETY: no arguments; the result is checked for null before use.
    let raw = unsafe { CGSessionCopyCurrentDictionary() };
    if raw.is_null() {
        return false;
    }
    // SAFETY: a "Copy" function: the dictionary is ours, released when dropped.
    let dict: CFDictionary<CFString, CFType> = unsafe { CFDictionary::wrap_under_create_rule(raw) };
    dict.find(CFString::from_static_string("CGSSessionScreenIsLocked")).and_then(|v| v.downcast::<CFBoolean>()).is_some_and(bool::from)
}

/// Calls `dark` with true when the console should go dark, false when it may light up
/// again. Must be called on the main thread; it stays on for good.
/// `dark` also gets what happened, in words, for the log ("Mac goes to sleep").
pub fn watch(dark: impl Fn(bool, &'static str) + Send + Sync + 'static) {
    use objc2_app_kit::{
        NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
        NSWorkspaceWillSleepNotification,
    };
    use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSNotificationName, NSString};
    use std::ptr::NonNull;
    use std::sync::Arc;
    let dark = Arc::new(dark);
    let on = |reason: u8, begins: bool, what: &'static str| {
        let dark = dark.clone();
        block2::RcBlock::new(move |_note: NonNull<NSNotification>| dark(note(reason, begins), what))
    };
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: these are immutable NSString constants AppKit exports; reading them is sound.
    let names: [(&NSNotificationName, u8, bool, &'static str); 4] = unsafe {
        [
            (NSWorkspaceScreensDidSleepNotification, SCREENS_ASLEEP, true, "screens asleep"),
            (NSWorkspaceScreensDidWakeNotification, SCREENS_ASLEEP, false, "screens awake"),
            (NSWorkspaceWillSleepNotification, MAC_ASLEEP, true, "Mac goes to sleep"),
            (NSWorkspaceDidWakeNotification, MAC_ASLEEP, false, "Mac woke up"),
        ]
    };
    for (name, reason, begins, what) in names {
        let block = on(reason, begins, what);
        // SAFETY: a notification name from AppKit, no object filter, delivered on the posting
        // (main) thread; the block only notes the reason and sends a message.
        let token = unsafe { workspace.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
        // kept for the life of CTnext
        std::mem::forget(token);
    }
    // the lock screen: told to every app through the distributed notifications
    let distributed = NSDistributedNotificationCenter::defaultCenter();
    for (name, begins, what) in [("com.apple.screenIsLocked", true, "locked"), ("com.apple.screenIsUnlocked", false, "unlocked")] {
        let block = on(LOCKED, begins, what);
        let name = NSString::from_str(name);
        // SAFETY: a plain name, no object filter, delivered on the main thread; the block
        // only notes the reason and sends a message.
        let token = unsafe { distributed.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block) };
        std::mem::forget(token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (the tests below share the reasons: one at a time)
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// While the console is dark, a reason macOS no longer has goes (the Mac runs, so it
    /// is not asleep; unlocked; screens on), but only after the reasons stood a while
    /// (macOS says it will sleep a moment before it does), and a reason that is there
    /// stays.
    #[test]
    fn a_missed_wake_or_unlock_is_put_right_after_a_while() {
        let long = SETTLE + Duration::from_secs(1);
        assert_eq!(corrected(LOCKED, false, false, long), Some(0), "unlock missed");
        assert_eq!(corrected(MAC_ASLEEP | SCREENS_ASLEEP, false, false, long), Some(0), "wake missed");
        assert_eq!(corrected(LOCKED | SCREENS_ASLEEP, true, false, long), Some(LOCKED), "still locked");
        assert_eq!(corrected(LOCKED, true, false, long), None, "nothing to change");
        assert_eq!(corrected(MAC_ASLEEP, false, false, Duration::from_secs(1)), None, "just told: about to sleep");
        assert_eq!(corrected(0, false, false, long), None, "not dark");
    }

    #[test]
    fn the_console_lights_up_only_when_every_reason_to_be_dark_is_gone() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
        REASONS.store(0, Ordering::SeqCst);
        assert!(note(LOCKED, true));
        assert!(note(SCREENS_ASLEEP, true));
        // unlocked while the screens still sleep: still dark
        assert!(note(LOCKED, false));
        assert!(!note(SCREENS_ASLEEP, false));
        // waking without having slept changes nothing
        assert!(!note(MAC_ASLEEP, false));
    }

    /// The order a Mac told it in issue #8: asleep, screens off, locked; then on a key
    /// press screens on and unlocked at once, and "woke" only 25 s later. The console
    /// lights up with the screen, not with the late "woke".
    #[test]
    fn the_console_lights_up_with_the_screen_not_with_a_late_wake() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
        REASONS.store(0, Ordering::SeqCst);
        assert!(note(SCREENS_ASLEEP, true));
        assert!(note(MAC_ASLEEP, true));
        assert!(note(LOCKED, true));
        assert!(note(SCREENS_ASLEEP, false), "still locked");
        assert!(!note(LOCKED, false), "screens on and unlocked: the Mac is awake");
        assert!(!note(MAC_ASLEEP, false), "the late \"woke\" changes nothing");
    }
}
