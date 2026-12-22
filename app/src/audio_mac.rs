//! The Mac's sound outputs: which there are, which one is used, and switching to another
//! (Core Audio), for the "Sound output" action.
#![allow(unsafe_code)] // see AGENTS.md: system calls (Core Audio)

use core_foundation::base::TCFType;
use core_foundation::string::{CFString, CFStringRef};
use std::ffi::c_void;

type AudioObjectID = u32;
type OSStatus = i32;

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

const SYSTEM: AudioObjectID = 1;
const DEVICES: u32 = code(b"dev#");
const DEFAULT_OUTPUT: u32 = code(b"dOut");
const STREAMS: u32 = code(b"stm#");
const NAME: u32 = code(b"lnam");
const GLOBAL: u32 = code(b"glob");
const OUTPUT: u32 = code(b"outp");
const MAIN: u32 = 0;
/// More devices than any Mac has: a bigger answer is not believed.
const MAX_DEVICES: usize = 256;

// SAFETY: Core Audio's property functions with their C signatures (AudioHardware.h,
// AudioHardwareBase.h); every call below passes a buffer of the size it says.
#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(id: AudioObjectID, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32) -> OSStatus;
    fn AudioObjectGetPropertyData(
        id: AudioObjectID,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> OSStatus;
    fn AudioObjectSetPropertyData(
        id: AudioObjectID,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: u32,
        data: *const c_void,
    ) -> OSStatus;
}

fn all_devices() -> Vec<AudioObjectID> {
    let address = Address { selector: DEVICES, scope: GLOBAL, element: MAIN };
    let mut size = 0u32;
    // SAFETY: a valid address struct and an out-parameter for the size.
    if unsafe { AudioObjectGetPropertyDataSize(SYSTEM, &address, 0, std::ptr::null(), &mut size) } != 0 {
        return Vec::new();
    }
    let n = (size as usize / std::mem::size_of::<AudioObjectID>()).min(MAX_DEVICES);
    let mut ids = vec![0 as AudioObjectID; n];
    let mut size = (n * std::mem::size_of::<AudioObjectID>()) as u32;
    // SAFETY: `ids` holds `size` bytes, as passed.
    if unsafe { AudioObjectGetPropertyData(SYSTEM, &address, 0, std::ptr::null(), &mut size, ids.as_mut_ptr().cast()) } != 0 {
        return Vec::new();
    }
    ids.truncate(size as usize / std::mem::size_of::<AudioObjectID>());
    ids
}

/// Whether the device can play sound (it has output streams).
fn is_output(id: AudioObjectID) -> bool {
    let address = Address { selector: STREAMS, scope: OUTPUT, element: MAIN };
    let mut size = 0u32;
    // SAFETY: a valid address struct and an out-parameter for the size.
    let ok = unsafe { AudioObjectGetPropertyDataSize(id, &address, 0, std::ptr::null(), &mut size) } == 0;
    ok && size > 0
}

fn name_of(id: AudioObjectID) -> Option<String> {
    let address = Address { selector: NAME, scope: GLOBAL, element: MAIN };
    let mut name: CFStringRef = std::ptr::null();
    let mut size = std::mem::size_of::<CFStringRef>() as u32;
    // SAFETY: the answer is one CFStringRef, which `name` has room for.
    let status = unsafe { AudioObjectGetPropertyData(id, &address, 0, std::ptr::null(), &mut size, (&mut name as *mut CFStringRef).cast()) };
    if status != 0 || name.is_null() {
        return None;
    }
    // SAFETY: Core Audio hands out a string we own ("Copy" rule): released when dropped.
    Some(unsafe { CFString::wrap_under_create_rule(name) }.to_string())
}

fn default_output() -> Option<AudioObjectID> {
    let address = Address { selector: DEFAULT_OUTPUT, scope: GLOBAL, element: MAIN };
    let mut id: AudioObjectID = 0;
    let mut size = std::mem::size_of::<AudioObjectID>() as u32;
    // SAFETY: the answer is one AudioObjectID, which `id` has room for.
    let status = unsafe { AudioObjectGetPropertyData(SYSTEM, &address, 0, std::ptr::null(), &mut size, (&mut id as *mut AudioObjectID).cast()) };
    (status == 0 && id != 0).then_some(id)
}

const PROCESSES: u32 = code(b"prs#");
const PROCESS_PID: u32 = code(b"ppid");
const PROCESS_BUNDLE: u32 = code(b"pbid");
const PROCESS_PLAYING: u32 = code(b"piro");
const PROCESS_LISTENING: u32 = code(b"piri");
/// More programs using sound than a Mac runs: a bigger answer is not believed.
const MAX_PROCESSES: usize = 1024;

/// The programs sending sound to an output now, by bundle id (CTnext itself left out). A
/// paused player may stay in it for up to a minute (seen: Chrome after pausing YouTube).
pub fn sounding_apps() -> Vec<String> {
    // (not known counts as playing: pausing one program too many does no harm)
    apps_where(|id| number(id, PROCESS_PLAYING) != Some(0))
}

/// The programs taking sound from a microphone now, by bundle id (CTnext itself left
/// out): what makes macOS show its orange dot. A call program keeps the microphone
/// open while muted in the call. Only a sure yes counts: a program wrongly taken to be
/// in a call would hold on to the console's profile.
pub fn listening_apps() -> Vec<String> {
    let mut apps: Vec<String> = listening_processes().into_iter().map(|(_, b)| b).filter(|b| !b.is_empty()).collect();
    apps.sort();
    apps.dedup();
    apps
}

/// `listening_apps`, as (process id, bundle id; empty when it has none).
pub fn listening_processes() -> Vec<(u32, String)> {
    processes_where(|id| number(id, PROCESS_LISTENING).is_some_and(|v| v != 0))
        .into_iter()
        .filter_map(|id| Some((number(id, PROCESS_PID)?, text(id, PROCESS_BUNDLE).unwrap_or_default())))
        .collect()
}

/// The bundle ids of the programs Core Audio knows (macOS 14 and later; none before).
fn apps_where(keep: impl Fn(AudioObjectID) -> bool) -> Vec<String> {
    let mut apps: Vec<String> = processes_where(keep).into_iter().filter_map(|id| text(id, PROCESS_BUNDLE)).filter(|b| !b.is_empty()).collect();
    apps.sort();
    apps.dedup();
    apps
}

/// Core Audio's objects for the programs that `keep` keeps (CTnext itself left out).
fn processes_where(keep: impl Fn(AudioObjectID) -> bool) -> Vec<AudioObjectID> {
    let address = Address { selector: PROCESSES, scope: GLOBAL, element: MAIN };
    let mut size = 0u32;
    // SAFETY: a valid address struct and an out-parameter for the size.
    if unsafe { AudioObjectGetPropertyDataSize(SYSTEM, &address, 0, std::ptr::null(), &mut size) } != 0 {
        return Vec::new();
    }
    let n = (size as usize / std::mem::size_of::<AudioObjectID>()).min(MAX_PROCESSES);
    let mut ids = vec![0 as AudioObjectID; n];
    let mut size = (n * std::mem::size_of::<AudioObjectID>()) as u32;
    // SAFETY: `ids` holds `size` bytes, as passed.
    if unsafe { AudioObjectGetPropertyData(SYSTEM, &address, 0, std::ptr::null(), &mut size, ids.as_mut_ptr().cast()) } != 0 {
        return Vec::new();
    }
    ids.truncate(size as usize / std::mem::size_of::<AudioObjectID>());
    let me = std::process::id();
    ids.into_iter().filter(|&id| keep(id)).filter(|&id| number(id, PROCESS_PID) != Some(me)).collect()
}

/// A 32-bit property of a Core Audio object.
fn number(id: AudioObjectID, selector: u32) -> Option<u32> {
    let address = Address { selector, scope: GLOBAL, element: MAIN };
    let mut v = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the answer is one 32-bit value, which `v` has room for.
    let status = unsafe { AudioObjectGetPropertyData(id, &address, 0, std::ptr::null(), &mut size, (&mut v as *mut u32).cast()) };
    (status == 0).then_some(v)
}

/// A text property of a Core Audio object.
fn text(id: AudioObjectID, selector: u32) -> Option<String> {
    let address = Address { selector, scope: GLOBAL, element: MAIN };
    let mut s: CFStringRef = std::ptr::null();
    let mut size = std::mem::size_of::<CFStringRef>() as u32;
    // SAFETY: the answer is one CFStringRef, which `s` has room for.
    let status = unsafe { AudioObjectGetPropertyData(id, &address, 0, std::ptr::null(), &mut size, (&mut s as *mut CFStringRef).cast()) };
    if status != 0 || s.is_null() {
        return None;
    }
    // SAFETY: Core Audio hands out a string we own ("Copy" rule): released when dropped.
    Some(unsafe { CFString::wrap_under_create_rule(s) }.to_string())
}

/// The sound outputs (their names, as Sound settings shows them) and which one is used.
fn outputs_with_ids() -> (Vec<(AudioObjectID, String)>, Option<AudioObjectID>) {
    let list = all_devices().into_iter().filter(|&id| is_output(id)).filter_map(|id| name_of(id).map(|n| (id, n))).collect();
    (list, default_output())
}

/// The names of the sound outputs.
pub fn output_names() -> Vec<String> {
    outputs_with_ids().0.into_iter().map(|(_, n)| n).collect()
}

/// The output used now, by name.
pub fn current_output() -> Option<String> {
    let (list, now) = outputs_with_ids();
    list.into_iter().find(|(id, _)| Some(*id) == now).map(|(_, n)| n)
}

/// Uses output `name` from now on; an empty name: the next one in the list (after the
/// one used now). Gives the name of the output used.
pub fn switch_output(name: &str) -> Result<String, String> {
    let (list, now) = outputs_with_ids();
    let names: Vec<String> = list.iter().map(|(_, n)| n.clone()).collect();
    let current = list.iter().position(|(id, _)| Some(*id) == now);
    let i = pick_output(&names, current, name)
        .ok_or_else(|| if name.is_empty() { t!("No sound output found").to_string() } else { t!("Sound output not found: {p0}", p0 = name) })?;
    let (id, chosen) = &list[i];
    let address = Address { selector: DEFAULT_OUTPUT, scope: GLOBAL, element: MAIN };
    // SAFETY: the value is one AudioObjectID, of the size passed.
    let status = unsafe {
        AudioObjectSetPropertyData(SYSTEM, &address, 0, std::ptr::null(), std::mem::size_of::<AudioObjectID>() as u32, (id as *const AudioObjectID).cast())
    };
    if status != 0 {
        return Err(t!("macOS did not switch the sound output ({p0})", p0 = status.to_string()));
    }
    Ok(chosen.clone())
}

/// Which output of `names` to use: the one named (also with other capitals), or for an
/// empty name the one after `current` (round to the first).
pub fn pick_output(names: &[String], current: Option<usize>, wanted: &str) -> Option<usize> {
    if names.is_empty() {
        return None;
    }
    if wanted.trim().is_empty() {
        return Some(current.map(|c| (c + 1) % names.len()).unwrap_or(0));
    }
    names.iter().position(|n| n == wanted).or_else(|| names.iter().position(|n| n.eq_ignore_ascii_case(wanted.trim())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Next output" goes round the list from the one used now; a name picks that one,
    /// also with other capitals; one that is not there, none.
    #[test]
    fn the_output_to_switch_to_is_the_named_one_or_the_next() {
        let names: Vec<String> = ["MacBook Pro Speakers", "AirPods", "LG UltraFine"].map(String::from).to_vec();
        assert_eq!(pick_output(&names, Some(0), ""), Some(1));
        assert_eq!(pick_output(&names, Some(2), ""), Some(0), "round to the first");
        assert_eq!(pick_output(&names, None, ""), Some(0));
        assert_eq!(pick_output(&names, Some(0), "airpods"), Some(1));
        assert_eq!(pick_output(&names, Some(0), "Sonos"), None);
        assert_eq!(pick_output(&[], None, ""), None);
    }
}
