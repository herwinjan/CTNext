//! The Mac locked, its screens asleep or the Mac itself going to sleep: the console's
//! screens and lamps go dark too, and come back after (as the original software did).
#![allow(unsafe_code)] // see AGENTS.md: AppKit and Foundation notifications

use std::sync::atomic::{AtomicU8, Ordering};

/// Why the console is dark now: each reason a bit (all gone: light again).
static REASONS: AtomicU8 = AtomicU8::new(0);
const LOCKED: u8 = 1;
const SCREENS_ASLEEP: u8 = 2;
const MAC_ASLEEP: u8 = 4;

/// A reason began (`on`) or ended; gives back whether the console should be dark now.
/// The reasons are counted apart: unlocking while the screens still sleep keeps it dark.
fn note(reason: u8, on: bool) -> bool {
    let now = if on { REASONS.fetch_or(reason, Ordering::SeqCst) | reason } else { REASONS.fetch_and(!reason, Ordering::SeqCst) & !reason };
    now != 0
}

/// Calls `dark` with true when the console should go dark, false when it may light up
/// again. Must be called on the main thread; it stays on for good.
pub fn watch(dark: impl Fn(bool) + Send + Sync + 'static) {
    use objc2_app_kit::{
        NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
        NSWorkspaceWillSleepNotification,
    };
    use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSNotificationName, NSString};
    use std::ptr::NonNull;
    use std::sync::Arc;
    let dark = Arc::new(dark);
    let on = |reason: u8, begins: bool| {
        let dark = dark.clone();
        block2::RcBlock::new(move |_note: NonNull<NSNotification>| dark(note(reason, begins)))
    };
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: these are immutable NSString constants AppKit exports; reading them is sound.
    let names: [(&NSNotificationName, u8, bool); 4] = unsafe {
        [
            (NSWorkspaceScreensDidSleepNotification, SCREENS_ASLEEP, true),
            (NSWorkspaceScreensDidWakeNotification, SCREENS_ASLEEP, false),
            (NSWorkspaceWillSleepNotification, MAC_ASLEEP, true),
            (NSWorkspaceDidWakeNotification, MAC_ASLEEP, false),
        ]
    };
    for (name, reason, begins) in names {
        let block = on(reason, begins);
        // SAFETY: a notification name from AppKit, no object filter, delivered on the posting
        // (main) thread; the block only notes the reason and sends a message.
        let token = unsafe { workspace.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
        // kept for the life of CTnext
        std::mem::forget(token);
    }
    // the lock screen: told to every app through the distributed notifications
    let distributed = NSDistributedNotificationCenter::defaultCenter();
    for (name, begins) in [("com.apple.screenIsLocked", true), ("com.apple.screenIsUnlocked", false)] {
        let block = on(LOCKED, begins);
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

    #[test]
    fn the_console_lights_up_only_when_every_reason_to_be_dark_is_gone() {
        REASONS.store(0, Ordering::SeqCst);
        assert!(note(LOCKED, true));
        assert!(note(SCREENS_ASLEEP, true));
        // unlocked while the screens still sleep: still dark
        assert!(note(LOCKED, false));
        assert!(!note(SCREENS_ASLEEP, false));
        // waking without having slept changes nothing
        assert!(!note(MAC_ASLEEP, false));
    }
}
