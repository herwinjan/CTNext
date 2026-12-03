//! What is on the Mac's clipboard, for a key that shows it (and pastes it when pressed).
#![allow(unsafe_code)] // see AGENTS.md: AppKit (NSPasteboard)

use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use std::sync::Mutex;

/// What a clipboard key shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Peek {
    Empty,
    /// The start of the text: its first line with something on it, shortened.
    Text(String),
    /// A picture, a file or anything else that is not text.
    Other,
    /// Marked as secret by the app that copied it (a password manager): not shown.
    Hidden,
}

/// Types an app puts next to what it copies to say "don't show or keep this"
/// (nspasteboard.org, used by password managers).
const SECRET_TYPES: [&str; 3] = ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType", "com.agilebits.onepassword"];

/// At most this many characters of the text on the key.
const SHOWN_CHARS: usize = 40;

/// What a key shows of a clipboard with `types` and (if any) `text`.
pub fn peek_of(types: &[String], text: Option<&str>) -> Peek {
    if types.iter().any(|t| SECRET_TYPES.contains(&t.as_str())) {
        return Peek::Hidden;
    }
    // (only the first lines are looked at: a clipboard can hold megabytes)
    let line = text.and_then(|t| t.lines().take(50).map(str::trim).find(|l| !l.is_empty()));
    match line {
        Some(l) if l.chars().count() > SHOWN_CHARS => Peek::Text(format!("{}…", l.chars().take(SHOWN_CHARS).collect::<String>().trim_end())),
        Some(l) => Peek::Text(l.to_string()),
        None if types.is_empty() || text.is_some() => Peek::Empty,
        None => Peek::Other,
    }
}

/// The clipboard as a key shows it. Read anew only when it changed (macOS counts each
/// change), so asking every second costs next to nothing.
pub fn peek() -> Peek {
    // (called from the console's worker, which has no autorelease pool of its own: what
    // AppKit hands out, a large text too, is let go of at the end of this)
    objc2::rc::autoreleasepool(|_| peek_in_pool())
}

fn peek_in_pool() -> Peek {
    static LAST: Mutex<Option<(isize, Peek)>> = Mutex::new(None);
    let board = NSPasteboard::generalPasteboard();
    let count = board.changeCount();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((c, p)) = last.as_ref()
        && *c == count
    {
        return p.clone();
    }
    let types: Vec<String> = board.types().map(|a| a.iter().map(|t| t.to_string()).collect()).unwrap_or_default();
    // SAFETY: NSPasteboardTypeString is an immutable NSString constant AppKit exports; reading it is sound.
    let string_type = unsafe { NSPasteboardTypeString };
    let text = board.stringForType(string_type).map(|s| s.to_string());
    let p = peek_of(&types, text.as_deref());
    *last = Some((count, p.clone()));
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_copied_password_is_never_shown() {
        let p = peek_of(&types(&["public.utf8-plain-text", "org.nspasteboard.ConcealedType"]), Some("hunter2"));
        assert_eq!(p, Peek::Hidden);
    }

    #[test]
    fn the_key_shows_the_first_line_with_text_shortened() {
        assert_eq!(peek_of(&types(&["public.utf8-plain-text"]), Some("\n   \n  hello\nworld")), Peek::Text("hello".into()));
        let long = "x".repeat(10_000);
        let Peek::Text(shown) = peek_of(&types(&["public.utf8-plain-text"]), Some(&long)) else { panic!() };
        assert!(shown.chars().count() < 100);
    }

    #[test]
    fn a_picture_or_nothing_is_said_as_such() {
        assert_eq!(peek_of(&types(&["public.png"]), None), Peek::Other);
        assert_eq!(peek_of(&[], None), Peek::Empty);
        assert_eq!(peek_of(&types(&["public.utf8-plain-text"]), Some("   ")), Peek::Empty);
    }
}
