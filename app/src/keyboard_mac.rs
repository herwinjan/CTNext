//! Which key of the keyboard in use makes which character.
//!
//! A shortcut names a character ("cmd+z"), but what is sent to macOS is a key by its
//! place on the keyboard, and that place differs per layout: on a German keyboard Z and
//! Y have changed places and "+" is a key of its own. macOS is asked what each key makes
//! on the layout in use. That may be asked on the main thread only, so the answer is
//! kept here for the console's thread to read.
#![allow(unsafe_code)]

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// A character, and the key that makes it: its number, and whether Shift is held.
pub type Layout = BTreeMap<char, (u16, bool)>;

static LAYOUT: Mutex<Option<Layout>> = Mutex::new(None);
/// When the layout was last read, in whole seconds of the app's own clock, plus one.
static READ_AT: AtomicU64 = AtomicU64::new(0);
/// How long a layout that was read counts, in seconds: someone can switch keyboards.
const FRESH: u64 = 3;

/// The keys that make a character: the letters, digits and signs. Return (36), Tab (48)
/// and the space bar (49) are in between and are no part of it.
fn character_keys() -> impl Iterator<Item = u16> {
    (0..=50).filter(|code| ![36, 48, 49].contains(code))
}

/// The layout, from what each key makes without and with Shift. A character both a
/// plain key and a key with Shift make is the plain key.
pub fn layout_from(makes: impl Fn(u16, bool) -> Option<char>) -> Layout {
    let mut layout = Layout::new();
    for shift in [false, true] {
        for code in character_keys() {
            if let Some(c) = makes(code, shift).filter(|c| !c.is_control() && !c.is_whitespace()) {
                layout.entry(c).or_insert((code, shift));
            }
        }
    }
    layout
}

/// The key for a key's name on a layout, and whether Shift must be held with it. `us`
/// is the table of an American keyboard, which also knows the keys that are no
/// character (arrows, F-keys). Without a layout the American table decides.
pub fn key_on(layout: Option<&Layout>, name: &str, us: impl Fn(&str) -> Option<u16>) -> Option<(u16, bool)> {
    let american = || us(name).map(|code| (code, false));
    // "plussign" is the plus as a character, whatever keys make it (a set of another
    // app can name it so): on an American keyboard Shift with the "=" key.
    if name == "plussign" {
        return layout.and_then(|l| l.get(&'+')).copied().or_else(|| us("=").map(|code| (code, true)));
    }
    let Some(layout) = layout else { return american() };
    let mut chars = name.chars();
    let one = match (name, chars.next(), chars.next()) {
        // "plus" is the key that makes a plus on its own, where the keyboard has one;
        // elsewhere it is the "=" key, as on an American keyboard, wherever that is
        ("plus", ..) => return layout.get(&'+').filter(|(_, shift)| !shift).or_else(|| layout.get(&'=')).copied().or_else(american),
        ("minus", ..) => '-',
        (_, Some(one), None) => one,
        _ => return american(),
    };
    // The digits stay where they are on every keyboard: a French keyboard makes them
    // with Shift, but its Command-1 is still the bare key.
    if one.is_ascii_digit() {
        return american();
    }
    layout.get(&one).copied().or_else(american)
}

/// The character a key makes without Shift on a layout, by the key's number.
pub fn made_on(layout: &Layout, code: u16) -> Option<char> {
    layout.iter().find(|(_, key)| **key == (code, false)).map(|(c, _)| *c)
}

/// The character a key makes without Shift on the keyboard in use. None while the
/// keyboard is not known.
pub fn made_by(code: u16) -> Option<char> {
    made_on(LAYOUT.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?, code)
}

/// The key for a key's name on the keyboard in use (see `key_on`).
pub fn key(name: &str, us: impl Fn(&str) -> Option<u16>) -> Option<(u16, bool)> {
    key_on(LAYOUT.lock().unwrap_or_else(|e| e.into_inner()).as_ref(), name, us)
}

// SAFETY: the Text Input Sources and UCKeyTranslate functions and keys with their C
// signatures (TextInputSources.h, UnicodeUtilities.h, LowMem.h); the calls below check
// every returned pointer for null before use and release what they copy.
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *const c_void;
    fn TISGetInputSourceProperty(source: *const c_void, key: *const c_void) -> *const c_void;
    fn TISCreateInputSourceList(properties: *const c_void, all: bool) -> *const c_void;
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    static kTISPropertyInputSourceID: *const c_void;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        code: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead_keys: *mut u32,
        room: usize,
        length: *mut usize,
        characters: *mut u16,
    ) -> i32;
}

/// Reads the layout of the keyboard in use, when that was not done in the last few
/// seconds. `now` is the app's own clock in seconds. Does nothing off the main thread:
/// macOS allows this question there only.
pub fn refresh(now: f64) {
    use core_foundation::base::{CFType, TCFType};
    if objc2::MainThreadMarker::new().is_none() {
        return;
    }
    let second = now.max(0.0) as u64 + 1;
    let last = READ_AT.load(Ordering::Relaxed);
    if last != 0 && second < last.saturating_add(FRESH) {
        return;
    }
    READ_AT.store(second, Ordering::Relaxed);
    // SAFETY: called on the main thread (checked above), as the input source calls ask; no arguments. The answer is one owned reference ("Copy"), or null.
    let source = unsafe { TISCopyCurrentKeyboardLayoutInputSource() };
    if source.is_null() {
        return;
    }
    // SAFETY: `source` is a valid, owned CF object (not null, checked above); the wrapper releases it when dropped.
    let source = unsafe { CFType::wrap_under_create_rule(source.cast()) };
    // (an input method without a table of its own: what was known stays)
    if let Some(layout) = layout_of(&source).filter(|l| !l.is_empty()) {
        *LAYOUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(layout);
    }
}

/// The layout of a keyboard by the name macOS has for it ("com.apple.keylayout.German"),
/// for `ctnext --keyboard-check <name>`: it is only read, not switched to. None off the
/// main thread or when macOS has no such keyboard.
pub fn named(id: &str) -> Option<Layout> {
    use core_foundation::array::CFArray;
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::CFString;
    objc2::MainThreadMarker::new()?;
    // SAFETY: the key is the framework's own constant, a CFString that lives as long as the framework; retained here ("get rule").
    let key = unsafe { CFString::wrap_under_get_rule(kTISPropertyInputSourceID.cast()) };
    let wanted = CFDictionary::from_CFType_pairs(&[(key, CFString::new(id))]);
    // SAFETY: on the main thread (checked above); `wanted` is a live dictionary for the whole call. The answer is one owned array ("Create"), or null.
    let list = unsafe { TISCreateInputSourceList(wanted.as_concrete_TypeRef().cast(), true) };
    if list.is_null() {
        return None;
    }
    // SAFETY: `list` is an owned, non-null CFArray of input sources, which are CF objects.
    let list = unsafe { CFArray::<CFType>::wrap_under_create_rule(list.cast()) };
    let source = list.iter().next()?;
    layout_of(&source)
}

/// What each key of an input source makes. None when it has no table of keys.
fn layout_of(source: &core_foundation::base::CFType) -> Option<Layout> {
    use core_foundation::base::TCFType;
    use core_foundation::data::{CFData, CFDataRef};
    // SAFETY: `source` is a live input source and the key is the framework's own constant; the answer is not owned by us ("Get").
    let data = unsafe { TISGetInputSourceProperty(source.as_CFTypeRef(), kTISPropertyUnicodeKeyLayoutData) };
    if data.is_null() {
        return None;
    }
    // SAFETY: this property is a CFData; retained here ("get rule") so it lives as long as `data`.
    let data = unsafe { CFData::wrap_under_get_rule(data as CFDataRef) };
    let table = data.bytes();
    if table.is_empty() {
        return None;
    }
    // SAFETY: takes no arguments and only reads which kind of keyboard is attached.
    let keyboard = u32::from(unsafe { LMGetKbdType() });
    let makes = |code: u16, shift: bool| -> Option<char> {
        let (mut dead, mut length, mut out) = (0u32, 0usize, [0u16; 4]);
        // (Shift as this call wants it: the Carbon bit for Shift, shifted down a byte;
        // option 1: a key that waits for a second one gives its own sign)
        let modifiers = if shift { 2 } else { 0 };
        // SAFETY: `table` is the layout data macOS gave, alive for this call; the out-pointers point to locals, and `room` is the size of `out`.
        let status = unsafe { UCKeyTranslate(table.as_ptr(), code, 0, modifiers, keyboard, 1, &mut dead, out.len(), &mut length, out.as_mut_ptr()) };
        if status != 0 || length != 1 {
            return None;
        }
        char::from_u32(u32::from(out[0]))
    };
    Some(layout_from(makes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small American table, as `actions` has it.
    fn us(name: &str) -> Option<u16> {
        Some(match name {
            "z" => 6,
            "y" => 16,
            "=" | "plus" => 24,
            "-" | "minus" => 27,
            "1" => 18,
            ";" => 41,
            "left" => 123,
            _ => return None,
        })
    }

    /// A keyboard on which Z and Y have changed places, plus is a key of its own, the
    /// minus is elsewhere and the semicolon needs Shift (as on a German one).
    fn other() -> Layout {
        layout_from(|code, shift| match (code, shift) {
            (6, false) => Some('y'),
            (16, false) => Some('z'),
            (30, false) => Some('+'),
            (44, false) => Some('-'),
            (43, false) => Some(','),
            (43, true) => Some(';'),
            (18, false) => Some('&'),
            (18, true) => Some('1'),
            (40, false) => Some('ö'),
            _ => None,
        })
    }

    #[test]
    fn a_letter_goes_to_the_key_that_makes_it_on_the_keyboard_in_use() {
        let layout = other();
        let (z, y) = (key_on(Some(&layout), "z", us), key_on(Some(&layout), "y", us));
        assert_eq!(z, us("y").map(|c| (c, false)));
        assert_eq!(y, us("z").map(|c| (c, false)));
        // and without a layout the American table decides, as before
        assert_eq!(key_on(None, "z", us), us("z").map(|c| (c, false)));
    }

    #[test]
    fn plus_and_minus_are_the_keys_that_make_them_and_a_sign_with_shift_gets_shift() {
        let layout = other();
        assert_ne!(key_on(Some(&layout), "plus", us), key_on(None, "plus", us));
        assert_eq!(key_on(Some(&layout), "minus", us), key_on(Some(&layout), "-", us));
        assert_ne!(key_on(Some(&layout), "minus", us), key_on(None, "minus", us));
        assert!(key_on(Some(&layout), ";", us).is_some_and(|(_, shift)| shift));
        // the plus as a character: its own key here, Shift with "=" on an American keyboard
        assert_eq!(key_on(Some(&layout), "plussign", us), key_on(Some(&layout), "plus", us));
        assert_eq!(key_on(None, "plussign", us), us("=").map(|code| (code, true)));
        // a keyboard without a plus of its own: "plus" is its "=" key, wherever that is
        let american = layout_from(|code, shift| (code == 24).then_some(if shift { '+' } else { '=' }));
        assert_eq!(key_on(Some(&american), "plus", us), key_on(None, "plus", us));
        let moved = layout_from(|code, shift| (code == 44).then_some(if shift { '+' } else { '=' }));
        assert_eq!(key_on(Some(&moved), "plus", us), key_on(Some(&moved), "=", us));
        assert_ne!(key_on(Some(&moved), "plus", us), key_on(None, "plus", us));
    }

    #[test]
    fn a_key_by_its_place_gives_the_character_this_keyboard_has_there() {
        let layout = other();
        // the way back from `key_on`: the place of the plus key gives a plus
        let plus = key_on(Some(&layout), "plus", us).map(|(code, _)| code);
        assert_eq!(plus.and_then(|code| made_on(&layout, code)), Some('+'));
        // a key that makes a character with Shift only, or none at all, gives none
        assert_eq!(made_on(&layout, 99), None);
        assert_ne!(made_on(&layout, 43), Some(';'));
    }

    #[test]
    fn digits_arrows_and_unknown_names_do_not_move() {
        let layout = other();
        for name in ["1", "left"] {
            assert_eq!(key_on(Some(&layout), name, us), key_on(None, name, us), "{name}");
        }
        // a character only this keyboard has is a key now; nonsense still is none
        assert!(key_on(Some(&layout), "ö", us).is_some() && key_on(None, "ö", us).is_none());
        for name in ["", "nonsense", "öö", "\u{0}", " "] {
            assert_eq!(key_on(Some(&layout), name, us), None, "{name:?}");
        }
    }

    #[test]
    fn a_keyboard_that_answers_nonsense_gives_no_keys() {
        assert!(layout_from(|_, _| None).is_empty());
        assert!(layout_from(|_, _| Some('\u{7}')).is_empty());
        // every key claiming the same character: the first plain key has it
        let same = layout_from(|_, _| Some('a'));
        assert_eq!(same.len(), 1);
        assert!(same.get(&'a').is_some_and(|(_, shift)| !shift));
    }
}
