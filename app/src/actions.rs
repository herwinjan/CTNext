//! Carries out actions on the computer: keys, text, apps, volume, scrolling.
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

use crate::config::Action;
use std::process::Command;

/// Runs a system action. Page and brightness actions are handled by the app.
pub fn run(action: &Action) -> Result<(), String> {
    match action {
        Action::Unavailable { command } => Err(t!("This original command is not linked yet: {command}", command = command)),
        Action::Lightroom { parameter, direction } => crate::lightroom::run(parameter, *direction),
        Action::Shortcut { keys } => shortcut(keys),
        // what the clipboard key shows: pasted as ⌘V would
        Action::Clipboard => shortcut("cmd+v"),
        Action::Text { text } => type_text(text),
        // (front only: brought forward when it runs; when that can't be done, opened)
        Action::OpenApp { name, front_only } if *front_only && bring_forward(name) => Ok(()),
        Action::OpenApp { name, .. } => spawn(open_app_cmd(name)),
        Action::OpenUrl { url } => spawn(open_cmd(url)),
        Action::OpenFile { path } => spawn(open_cmd(&file_path(path)?)),
        Action::AudioOutput { device } => crate::audio_mac::switch_output(device).map(|_| ()),
        Action::PlaySound { path } => play_sound(path),
        Action::Shell { command } => {
            #[cfg(test)]
            if shell_seen::took(command) {
                return Ok(());
            }
            let mut c = Command::new("sh");
            c.args(["-c", command]);
            spawn(c)
        }
        Action::Volume { step } => volume(*step),
        Action::Mute => mute(),
        Action::SetVolume { level } => set_volume(*level),
        Action::Scroll { dx, dy } => scroll(*dx, *dy),
        Action::Mouse { dx, dy, drag } => mouse(*dx, *dy, *drag),
        Action::Click { button, with } => click(button, with),
        Action::Raycast { link, args, .. } => {
            if link.is_empty() {
                return Err(t!("No Raycast command chosen").into());
            }
            let url = raycast_url(link, args);
            // -g: let Raycast run it without coming to the front
            let mut c = Command::new("open");
            c.args(["-g", &url]);
            spawn(c)
        }
        Action::RaycastScript { path, .. } => {
            if path.is_empty() {
                return Err(t!("No script chosen").into());
            }
            let dir = std::path::Path::new(path).parent().map(|d| d.to_path_buf()).unwrap_or_default();
            let mut c = if is_executable(path) {
                Command::new(path)
            } else {
                let mut c = Command::new("/bin/bash");
                c.arg(path);
                c
            };
            c.current_dir(dir);
            spawn(c)
        }
        Action::Media { command } => media(command),
        Action::Plugin { plugin, action, .. } if plugin.is_empty() || action.is_empty() => Err(t!("No plug-in action chosen").into()),
        Action::Plugin { plugin, action, params, page } => crate::plugins::run(plugin, action, params, page.as_ref().unwrap_or(&Default::default())),
        Action::System { function } => system(function),
        Action::FinalCut { control, step } => crate::finalcut_mac::adjust(control, *step),
        Action::Resolve { control, step } => crate::finalcut_mac::resolve_adjust(control, *step),
        Action::Premiere { control, step } => crate::premiere_link::run(control, *step),
        Action::FinalCutApply { what, name } => crate::finalcut_mac::apply_named(what == "transition", name),
        // the console's Fn only: nothing for the Mac
        Action::MacFn { to: crate::config::FnTo::Console, .. } => Ok(()),
        // "Probeer" in the editor: a short press of the Mac's Fn key
        Action::MacFn { .. } => mac_fn(true).and_then(|_| mac_fn(false)),
        Action::HoldKey { key } => hold_key(key, true).and_then(|_| hold_key(key, false)),
        Action::Wait { ms } => {
            std::thread::sleep(std::time::Duration::from_millis((*ms).min(10_000) as u64));
            Ok(())
        }
        Action::Sequence { steps } => {
            // Run every step, even after one fails; report the failures together.
            let errors: Vec<String> = steps.iter().filter_map(|s| run(s).err()).collect();
            if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
        }
        _ => Ok(()),
    }
}

/// Asked from the console to show CTnext's window (see the macOS function "ctnext_window").
pub static SHOW_WINDOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// macOS functions, opened directly instead of through their keys. Mission Control,
/// App Exposé, the desktop and Apps go through the Dock's own signal (as the keys
/// do); macOS kills Mission Control's program when started directly.
fn system(function: &str) -> Result<(), String> {
    let dock = match function {
        "mission_control" => Some(("com.apple.expose.awake", None)),
        "app_windows" => Some(("com.apple.expose.front.awake", Some("2"))),
        "desktop" => Some(("com.apple.showdesktop.awake", Some("1"))),
        "apps" => Some(("com.apple.launchpad.toggle", None)),
        _ => None,
    };
    if let Some((signal, mc_arg)) = dock {
        if dock_signal::send(signal) {
            return Ok(());
        }
        // Without the Dock signal: open through Launch Services.
        let mut c = Command::new("open");
        if function == "apps" {
            let app = if std::path::Path::new("/System/Applications/Apps.app").exists() { "Apps" } else { "Launchpad" };
            c.args(["-a", app]);
        } else {
            c.args(["-a", "Mission Control"]);
            if let Some(a) = mc_arg {
                c.args(["--args", a]);
            }
        }
        return checked(c);
    }
    match function {
        "screenshot" => checked({
            let mut c = Command::new("open");
            c.args(["-a", "Screenshot"]);
            c
        }),
        "spotlight" => shortcut("cmd+space"),
        // (the window is the app's: it looks at this when the console worker wakes it)
        "ctnext_window" => {
            SHOW_WINDOW.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
        "brightness_up" => mac_media::key(mac_media::BRIGHTNESS_UP),
        "brightness_down" => mac_media::key(mac_media::BRIGHTNESS_DOWN),
        "display_sleep" => checked({
            let mut c = Command::new("pmset");
            c.arg("displaysleepnow");
            c
        }),
        other => Err(t!("Unknown macOS function \"{other}\"", other = other)),
    }
}

/// Runs a short helper and reports when it fails (spawn alone hides that). In the
/// background: this runs on the console worker, and waiting for `open` or `pmset` there
/// would freeze the knobs and screens meanwhile. A failure goes to the log.
fn checked(mut c: Command) -> Result<(), String> {
    let name = c.get_program().to_string_lossy().to_string();
    std::thread::Builder::new()
        .name("ctnext-helper".into())
        .spawn(move || {
            let why = match c.output() {
                Ok(out) if out.status.success() => return,
                Ok(out) => t!("failed ({p0}): {p1}", p0 = out.status, p1 = String::from_utf8_lossy(&out.stderr).trim()),
                Err(e) => e.to_string(),
            };
            crate::util::logfile::write(&format!("{name}: {why}"));
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

mod dock_signal {
    use std::ffi::c_void;
    unsafe extern "C" {
        fn dlopen(path: *const i8, mode: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const i8) -> *mut c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(alloc: *const c_void, s: *const i8, encoding: u32) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    /// CoreDockSendNotification: the Dock's own trigger for Mission Control and friends.
    pub fn send(signal: &str) -> bool {
        let Ok(name) = std::ffi::CString::new(signal) else { return false };
        // SAFETY: both symbols come from public macOS libraries by name and are checked for null; the cast matches CoreDockSendNotification's C signature (CFStringRef, int) -> int; the CFString is made, used and released here.
        unsafe {
            let lib = dlopen(c"/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices".as_ptr(), 1);
            if lib.is_null() {
                return false;
            }
            let f = dlsym(lib, c"CoreDockSendNotification".as_ptr());
            if f.is_null() {
                return false;
            }
            let notify: extern "C" fn(*const c_void, i32) -> i32 = std::mem::transmute(f);
            let s = CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), 0x0800_0100);
            if s.is_null() {
                return false;
            }
            let r = notify(s, 0);
            CFRelease(s);
            r == 0
        }
    }
}

/// Media control. "pause" stops everything that plays: an explicit pause to the
/// system's now-playing app, plus Music, Spotify and Podcasts when they run.
fn media(command: &str) -> Result<(), String> {
    match command {
        "playpause" => mac_media::key(mac_media::PLAY),
        "next" => mac_media::key(mac_media::NEXT),
        "previous" => mac_media::key(mac_media::PREVIOUS),
        "play" => {
            if !mac_media::remote(mac_media::MR_PLAY) {
                return Err(t!("Cannot play: no app found that plays something").into());
            }
            Ok(())
        }
        // pauses what plays and remembers it; the next press plays that again
        "hush" => {
            crate::hush::toggle(&mut MacPlayers);
            Ok(())
        }
        "pause" => {
            let sent = mac_media::remote(mac_media::MR_PAUSE);
            let apps = osascript(PAUSE_APPS);
            if sent || apps.is_ok() { Ok(()) } else { apps }
        }
        other => Err(t!("Unknown media command \"{other}\"", other = other)),
    }
}

/// Pauses the media apps that are open, without starting any.
const PAUSE_APPS: &str = r#"
if application "Music" is running then tell application "Music" to pause
if application "Spotify" is running then tell application "Spotify" to pause
if application "Podcasts" is running then tell application "Podcasts" to pause
"#;

mod mac_media {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::NSPoint;
    use std::ffi::c_void;

    pub const BRIGHTNESS_UP: isize = 2;
    pub const BRIGHTNESS_DOWN: isize = 3;
    pub const PLAY: isize = 16;
    pub const NEXT: isize = 17;
    pub const PREVIOUS: isize = 18;
    pub const MR_PLAY: u32 = 0;
    pub const MR_PAUSE: u32 = 1;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventPost(tap: u32, event: *mut c_void);
    }
    unsafe extern "C" {
        fn dlopen(path: *const i8, mode: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const i8) -> *mut c_void;
    }

    /// Presses a keyboard media key (the same as F7/F8/F9), down and up.
    pub fn key(code: isize) -> Result<(), String> {
        if !super::has_input_permission() {
            return Err(crate::i18n::tr(super::PERMISSION_HELP).into());
        }
        for down in [true, false] {
            let state: isize = if down { 0xa } else { 0xb };
            let data1 = (code << 16) | (state << 8);
            // SAFETY: otherEventWithType:… is NSEvent's documented class method with these argument types; both results are checked for null before use, and CGEventPost takes the event's own CGEventRef.
            unsafe {
                let event: *mut AnyObject = msg_send![class!(NSEvent),
                    otherEventWithType: 14usize, location: NSPoint::new(0.0, 0.0),
                    modifierFlags: (state << 8) as usize, timestamp: 0.0f64, windowNumber: 0isize,
                    context: std::ptr::null_mut::<AnyObject>(), subtype: 8i16, data1: data1, data2: -1isize];
                if event.is_null() {
                    return Err(t!("Making the media key failed").into());
                }
                let cg: *mut c_void = msg_send![event, CGEvent];
                if cg.is_null() {
                    return Err(t!("Making the media key failed").into());
                }
                CGEventPost(0, cg);
            }
        }
        Ok(())
    }

    /// Sends an explicit command to the app macOS lists as now playing.
    pub fn remote(command: u32) -> bool {
        // SAFETY: the symbol is looked up by name and checked for null; the cast matches MRMediaRemoteSendCommand's C signature (uint32, CFDictionaryRef) -> bool, and null options are allowed.
        unsafe {
            let lib = dlopen(c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote".as_ptr(), 1);
            if lib.is_null() {
                return false;
            }
            let f = dlsym(lib, c"MRMediaRemoteSendCommand".as_ptr());
            if f.is_null() {
                return false;
            }
            let send: extern "C" fn(u32, *const c_void) -> bool = std::mem::transmute(f);
            send(command, std::ptr::null())
        }
    }
}

fn is_executable(path: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// Programs started by CTnext that have not ended yet.
static STARTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// No more than this many at once (a knob turned fast must not start hundreds).
const MAX_STARTED: usize = 32;

/// Starts a program without waiting for it. A small thread waits for its end (so no
/// finished process is left behind) and writes a failure to the log file.
/// A Raycast link with the filled-in arguments added, after "&" when the link has its
/// own query already ("?a=1&arguments=…", not "?a=1?arguments=…").
fn raycast_url(link: &str, args: &std::collections::BTreeMap<String, String>) -> String {
    let filled: std::collections::BTreeMap<_, _> = args.iter().filter(|(_, v)| !v.is_empty()).collect();
    if filled.is_empty() {
        return link.to_string();
    }
    let json = serde_json::to_string(&filled).unwrap_or_default();
    let join = if link.contains('?') { '&' } else { '?' };
    format!("{link}{join}arguments={}", crate::catalog::percent_encode(&json))
}

fn spawn(c: Command) -> Result<(), String> {
    spawn_counted(c, &STARTED).map(|_| ())
}

/// `spawn` with the count of running programs it keeps; the waiter that counts it down
/// again when the program ends (none when no thread could be made).
fn spawn_counted(mut c: Command, started: &'static std::sync::atomic::AtomicUsize) -> Result<Option<std::thread::JoinHandle<()>>, String> {
    use std::sync::atomic::Ordering;
    if started.fetch_add(1, Ordering::SeqCst) >= MAX_STARTED {
        started.fetch_sub(1, Ordering::SeqCst);
        return Err(t!("{MAX_STARTED} commands of CTnext are already running; try again in a moment", MAX_STARTED = MAX_STARTED));
    }
    let name = c.get_program().to_string_lossy().to_string();
    let mut child = match c.spawn() {
        Ok(child) => child,
        Err(e) => {
            started.fetch_sub(1, Ordering::SeqCst);
            return Err(e.to_string());
        }
    };
    let waiter = std::thread::Builder::new().name("ctnext-child".into()).spawn(move || {
        match child.wait() {
            Ok(status) if !status.success() => crate::util::logfile::write(&t!("Command {name} ended with {status}", name = name, status = status)),
            Err(e) => crate::util::logfile::write(&t!("Command {name}: {e}", name = name, e = e)),
            _ => {}
        }
        started.fetch_sub(1, Ordering::SeqCst);
    });
    if waiter.is_err() {
        // no thread: the program runs anyway, it is only not counted
        started.fetch_sub(1, Ordering::SeqCst);
    }
    Ok(waiter.ok())
}

/// The sounds playing now, by the path of their file: pressed again, one stops.
static SOUNDS: std::sync::Mutex<Vec<(String, std::process::Child)>> = std::sync::Mutex::new(Vec::new());
/// At most so many sounds at once (a key pressed fast many times).
const MAX_SOUNDS: usize = 8;

/// Plays a sound file with `afplay` (part of macOS); stops it when it is playing still.
fn play_sound(path: &str) -> Result<(), String> {
    let full = file_path(path)?;
    let mut sounds = SOUNDS.lock().unwrap_or_else(|e| e.into_inner());
    // the ones that ended are let go of (their process is waited for)
    sounds.retain_mut(|(_, c)| matches!(c.try_wait(), Ok(None)));
    if let Some(i) = sounds.iter().position(|(p, _)| *p == full) {
        let (_, mut child) = sounds.remove(i);
        let _ = child.kill();
        let _ = child.wait();
        return Ok(());
    }
    if sounds.len() >= MAX_SOUNDS {
        return Err(t!("{p0} sounds are playing already", p0 = MAX_SOUNDS.to_string()));
    }
    let child = Command::new("afplay").arg(&full).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map_err(|e| e.to_string())?;
    sounds.push((full, child));
    Ok(())
}

/// The file an "Open file or folder" action means: "~/" is the home folder; none, or one
/// that is not there, says so (`open` would only write it in the log).
pub fn file_path(path: &str) -> Result<String, String> {
    let path = path.trim();
    if path.is_empty() {
        return Err(t!("No file or folder chosen").into());
    }
    let full = match path.strip_prefix("~/") {
        Some(rest) => dirs::home_dir().map(|h| h.join(rest).to_string_lossy().to_string()).unwrap_or_else(|| path.to_string()),
        None => path.to_string(),
    };
    if !std::path::Path::new(&full).exists() {
        return Err(t!("Not found: {p0}", p0 = full));
    }
    Ok(full)
}

fn open_cmd(target: &str) -> Command {
    let mut c = Command::new("open");
    c.arg(target);
    c
}

/// Opens an app and waits for macOS's answer (not for the app to close): Ok once it
/// was opened, Err when it doesn't exist, can't be opened, or there is no answer in
/// `limit`. For macros, whose next steps count on the app being there.
pub fn open_app_and_wait(name: &str, limit: std::time::Duration) -> Result<(), String> {
    use std::io::Read;
    let mut c = open_app_cmd(name);
    c.stderr(std::process::Stdio::piped()).stdout(std::process::Stdio::null());
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => {
                let mut why = String::new();
                if let Some(mut err) = child.stderr.take() {
                    let _ = (&mut err).take(2000).read_to_string(&mut why);
                }
                let why = why.trim();
                return Err(if why.is_empty() { t!("could not be opened ({status})", status = status) } else { why.to_string() });
            }
            None if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(t!("no answer from macOS within {s} seconds", s = limit.as_secs()));
            }
            None => std::thread::sleep(std::time::Duration::from_millis(30)),
        }
    }
}

fn open_app_cmd(name: &str) -> Command {
    let mut c = Command::new("open");
    c.args(["-a", name]);
    c
}

/// Runs a script and gives its answer, or None when it fails or takes longer than
/// `limit` (a question of macOS about permission must not hold up the console).
fn osascript_answer(script: &str, limit: std::time::Duration) -> Option<String> {
    use std::io::Read;
    let mut c = Command::new("osascript");
    c.args(["-e", script]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    let mut child = c.spawn().ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(status) if status.success() => {
                let mut out = String::new();
                let _ = child.stdout.take()?.take(4000).read_to_string(&mut out);
                return Some(out.trim().to_string());
            }
            Some(_) => return None,
            None if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}

/// The Mac's side of "Pause and resume" (see `hush`).
pub struct MacPlayers;

/// The players asked by name whether they play (and told to play again by name).
const SCRIPTED_PLAYING: &str = r#"
set out to ""
if application "Music" is running then
  if player state of application "Music" is playing then set out to out & "Music,"
end if
if application "Spotify" is running then
  if player state of application "Spotify" is playing then set out to out & "Spotify,"
end if
return out
"#;

impl crate::hush::Players for MacPlayers {
    fn sounding(&mut self) -> Vec<String> {
        crate::audio_mac::sounding_apps()
    }
    fn scripted_playing(&mut self) -> Vec<String> {
        let out = osascript_answer(SCRIPTED_PLAYING, std::time::Duration::from_secs(3)).unwrap_or_default();
        out.split(',').map(str::trim).filter(|s| crate::hush::SCRIPTED.contains(s)).map(String::from).collect()
    }
    fn pause_now_playing(&mut self) {
        mac_media::remote(mac_media::MR_PAUSE);
    }
    fn play_now_playing(&mut self) {
        mac_media::remote(mac_media::MR_PLAY);
    }
    fn pause_app(&mut self, app: &str) {
        // (only the names in hush::SCRIPTED come here)
        let _ = osascript(&format!("tell application \"{app}\" to pause"));
    }
    fn play_app(&mut self, app: &str) {
        let _ = osascript(&format!("tell application \"{app}\" to play"));
    }
    fn tell_plugins(&mut self, hush: bool) {
        crate::plugins::hush(hush, &crate::hush::page());
    }
}

fn osascript(script: &str) -> Result<(), String> {
    let mut c = Command::new("osascript");
    c.args(["-e", script]);
    spawn(c)
}

/// Volume changes, done one at a time by one helper thread: steps that come in while
/// one runs are added up into a single change, so a fast turn never starts a pile of
/// osascript processes that each read the same old volume.
mod sound {
    use std::sync::OnceLock;
    use std::sync::mpsc::{Sender, channel};

    #[derive(Debug, PartialEq)]
    pub enum Op {
        Step(i32),
        Set(u8),
        Mute,
    }

    static TX: OnceLock<Sender<Op>> = OnceLock::new();

    pub fn send(op: Op) -> Result<(), String> {
        TX.get_or_init(|| {
            let (tx, rx) = channel::<Op>();
            let _ = std::thread::Builder::new().name("ctnext-volume".into()).spawn(move || {
                // (the same problem once a minute in the log, not once per click of a knob)
                let mut last: Option<(String, std::time::Instant)> = None;
                let mut say = |line: String| {
                    if last.as_ref().is_some_and(|(l, at)| *l == line && at.elapsed() < std::time::Duration::from_secs(60)) {
                        return;
                    }
                    crate::util::logfile::write(&line);
                    last = Some((line, std::time::Instant::now()));
                };
                while let Ok(first) = rx.recv() {
                    let mut ops = vec![first];
                    ops.extend(rx.try_iter());
                    for op in merge(ops) {
                        let script = match op {
                            Op::Step(step) => format!("set volume output volume ((output volume of (get volume settings)) + ({step}))"),
                            // also un-mutes: a fixed level means you want to hear it
                            Op::Set(level) => format!("set volume output volume {} without output muted", level.min(100)),
                            Op::Mute => "set volume output muted (not (output muted of (get volume settings)))".into(),
                        };
                        match std::process::Command::new("osascript").args(["-e", &script]).output() {
                            Ok(o) if !o.status.success() => say(problem(&String::from_utf8_lossy(&o.stderr))),
                            Err(e) => say(format!("Volume: {e}")),
                            _ => {}
                        }
                    }
                }
            });
            tx
        })
        .send(op)
        .map_err(|_| t!("volume control does not work right now").to_string())
    }

    /// What macOS's answer means, in words: a sound output without a volume of its own (an
    /// audio interface, a display over HDMI) answers "missing value".
    pub fn problem(stderr: &str) -> String {
        if stderr.contains("missing value") {
            return t!("Volume: this sound output has no volume of its own (an audio interface or a display, say); set the volume on the device itself").into();
        }
        format!("Volume: {}", stderr.trim())
    }

    /// Steps next to each other become one; the order of everything stays.
    pub fn merge(ops: Vec<Op>) -> Vec<Op> {
        let mut out: Vec<Op> = Vec::new();
        for op in ops {
            match (out.last_mut(), op) {
                (Some(Op::Step(a)), Op::Step(b)) => *a = (*a + b).clamp(-100, 100),
                (_, op) => out.push(op),
            }
        }
        out
    }
}

fn volume(step: i32) -> Result<(), String> {
    sound::send(sound::Op::Step(step))
}

fn set_volume(level: u8) -> Result<(), String> {
    sound::send(sound::Op::Set(level))
}

fn mute() -> Result<(), String> {
    sound::send(sound::Op::Mute)
}

/// Whether `name` is a key CTnext can press ("a", "left", "f5"…).
pub fn is_key_name(name: &str) -> bool {
    mac::key_code(name).is_some()
}

/// Parses "cmd+shift+z" into modifiers and the key name.
pub fn parse_shortcut(keys: &str) -> (Vec<String>, String) {
    let parts: Vec<String> = keys.split('+').map(|s| s.trim().to_lowercase()).collect();
    // "cmd++" means the plus key.
    let mut parts = parts;
    if keys.trim_end().ends_with("++") {
        parts.retain(|p| !p.is_empty());
        parts.push("=".into());
    }
    let key = parts.pop().unwrap_or_default();
    (parts, key)
}

mod mac {
    use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation, ScrollEventUnit};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }

    pub fn trusted() -> bool {
        // SAFETY: AXIsProcessTrusted takes no arguments and only reads the process's permission.
        unsafe { AXIsProcessTrusted() }
    }

    fn source() -> Result<CGEventSource, String> {
        CGEventSource::new(CGEventSourceStateID::HIDSystemState).map_err(|_| t!("No access to keyboard events").to_string())
    }

    /// The key for a name on the keyboard in use, and whether Shift goes with it.
    pub fn key_code(name: &str) -> Option<(u16, bool)> {
        crate::keyboard_mac::key(name, us_key_code)
    }

    /// The key for a name by its place on an American keyboard.
    pub fn us_key_code(name: &str) -> Option<u16> {
        let code = match name {
            "a" => 0,
            "s" => 1,
            "d" => 2,
            "f" => 3,
            "h" => 4,
            "g" => 5,
            "z" => 6,
            "x" => 7,
            "c" => 8,
            "v" => 9,
            "b" => 11,
            "q" => 12,
            "w" => 13,
            "e" => 14,
            "r" => 15,
            "y" => 16,
            "t" => 17,
            "1" => 18,
            "2" => 19,
            "3" => 20,
            "4" => 21,
            "6" => 22,
            "5" => 23,
            "=" | "plus" => 24,
            "9" => 25,
            "7" => 26,
            "-" | "minus" => 27,
            "8" => 28,
            "0" => 29,
            "]" => 30,
            "o" => 31,
            "u" => 32,
            "[" => 33,
            "i" => 34,
            "p" => 35,
            "l" => 37,
            "j" => 38,
            "'" => 39,
            "k" => 40,
            ";" => 41,
            "\\" => 42,
            "," => 43,
            "/" => 44,
            "n" => 45,
            "m" => 46,
            "." => 47,
            "`" => 50,
            "return" | "enter" => 36,
            "tab" => 48,
            "space" | "spatie" => 49,
            "delete" | "backspace" => 51,
            "escape" | "esc" => 53,
            "forwarddelete" | "del" => 117,
            "numplus" => 69,
            "numminus" => 78,
            "home" => 115,
            "end" => 119,
            "pageup" => 116,
            "pagedown" => 121,
            "left" => 123,
            "right" => 124,
            "down" => 125,
            "up" => 126,
            "f1" => 122,
            "f2" => 120,
            "f3" => 99,
            "f4" => 118,
            "f5" => 96,
            "f6" => 97,
            "f7" => 98,
            "f8" => 100,
            "f9" => 101,
            "f10" => 109,
            "f11" => 103,
            "f12" => 111,
            "f13" => 105,
            "f14" => 107,
            "f15" => 113,
            _ => return None,
        };
        Some(code)
    }

    pub fn shortcut(mods: &[String], key: &str) -> Result<(), String> {
        let (code, shift) = key_code(key).ok_or_else(|| t!("Unknown key \"{key}\"", key = key))?;
        // (a sign this keyboard makes with Shift)
        let mut flags = if shift { CGEventFlags::CGEventFlagShift } else { CGEventFlags::empty() };
        for m in mods {
            flags |= match m.as_str() {
                "cmd" | "command" | "⌘" => CGEventFlags::CGEventFlagCommand,
                "shift" | "⇧" => CGEventFlags::CGEventFlagShift,
                "ctrl" | "control" => CGEventFlags::CGEventFlagControl,
                "alt" | "option" | "opt" => CGEventFlags::CGEventFlagAlternate,
                "fn" => CGEventFlags::CGEventFlagSecondaryFn,
                other => return Err(t!("Unknown modifier \"{other}\"", other = other)),
            };
        }
        // modifiers a console button holds down join in
        flags |= held_flags();
        // A real keyboard marks arrow keys as keypad + fn keys; without those flags macOS
        // doesn't treat ctrl+arrow as Mission Control or Spaces.
        if (123..=126).contains(&code) {
            flags |= CGEventFlags::CGEventFlagNumericPad | CGEventFlags::CGEventFlagSecondaryFn;
        } else if matches!(code, 115 | 116 | 117 | 119 | 121) || key.starts_with('f') && key.len() > 1 {
            flags |= CGEventFlags::CGEventFlagSecondaryFn;
        }
        let src = source()?;
        for down in [true, false] {
            let e = CGEvent::new_keyboard_event(src.clone(), code, down).map_err(|_| t!("Making the key failed"))?;
            e.set_flags(flags);
            e.post(CGEventTapLocation::HID);
        }
        Ok(())
    }

    /// The Fn key going down or up, as a keyboard reports it (a modifier change).
    pub fn fn_key(down: bool) -> Result<(), String> {
        use core_graphics::event::CGEventType;
        let src = source()?;
        let e = CGEvent::new_keyboard_event(src, 63, down).map_err(|_| t!("Making the Fn key failed"))?;
        e.set_type(CGEventType::FlagsChanged);
        e.set_flags(held_flags() | if down { CGEventFlags::CGEventFlagSecondaryFn } else { CGEventFlags::empty() });
        e.post(CGEventTapLocation::HID);
        Ok(())
    }

    /// The modifier keys console buttons hold down now.
    pub fn held_flags() -> CGEventFlags {
        CGEventFlags::from_bits_truncate(super::HELD_MODS.load(std::sync::atomic::Ordering::SeqCst))
    }

    /// A modifier key (alt, cmd, shift, ctrl) going down or up, as a keyboard reports it.
    pub fn hold_modifier(name: &str, down: bool) -> Result<(), String> {
        use core_graphics::event::CGEventType;
        use std::sync::atomic::Ordering;
        let (code, flag) = match name {
            "alt" => (58, CGEventFlags::CGEventFlagAlternate),
            "cmd" => (55, CGEventFlags::CGEventFlagCommand),
            "shift" => (56, CGEventFlags::CGEventFlagShift),
            "ctrl" => (59, CGEventFlags::CGEventFlagControl),
            other => return Err(t!("Unknown key to hold: {other}", other = other)),
        };
        if down {
            super::HELD_MODS.fetch_or(flag.bits(), Ordering::SeqCst);
        } else {
            super::HELD_MODS.fetch_and(!flag.bits(), Ordering::SeqCst);
        }
        let src = source()?;
        let e = CGEvent::new_keyboard_event(src, code, down).map_err(|_| t!("Making the key failed"))?;
        e.set_type(CGEventType::FlagsChanged);
        let fn_flag = if super::FN_HELD.load(Ordering::SeqCst) { CGEventFlags::CGEventFlagSecondaryFn } else { CGEventFlags::empty() };
        e.set_flags(held_flags() | fn_flag);
        e.post(CGEventTapLocation::HID);
        Ok(())
    }

    /// Watches the Mac's own keyboard so keys typed there while a console Fn button
    /// is held act like Fn+key (Fn+arrows = Home/End/Page Up/Page Down,
    /// Fn+Delete = forward delete, and 🌐-shortcuts such as Fn+F and Fn+E).
    /// Started once, on its own thread.
    pub fn start_keyboard_fn() {
        use crate::util::LockExt;
        use core_foundation::base::TCFType;
        use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes};
        use core_graphics::event::{CGEventTap, CGEventTapOptions, CGEventTapPlacement, CGEventType, CallbackResult, EventField};
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        static STARTED: AtomicBool = AtomicBool::new(false);
        static PORT: AtomicUsize = AtomicUsize::new(0);
        if STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        #[link(name = "ApplicationServices", kind = "framework")]
        unsafe extern "C" {
            fn CGEventTapEnable(tap: *const std::ffi::c_void, enable: bool);
        }
        let me = std::process::id() as i64;
        std::thread::spawn(move || {
            // keys that went down as their Fn version, so they also go up as it
            let swapped = std::sync::Mutex::new(std::collections::HashSet::<i64>::new());
            let tap = CGEventTap::new(
                CGEventTapLocation::Session,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                vec![
                    CGEventType::KeyDown,
                    CGEventType::KeyUp,
                    CGEventType::FlagsChanged,
                    // mouse too, for Alt+click and Alt+drag with a held console button
                    CGEventType::LeftMouseDown,
                    CGEventType::LeftMouseUp,
                    CGEventType::LeftMouseDragged,
                    CGEventType::RightMouseDown,
                    CGEventType::RightMouseUp,
                    CGEventType::ScrollWheel,
                ],
                move |_, kind, e| {
                    if matches!(kind, CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput) {
                        let port = PORT.load(Ordering::SeqCst);
                        if port != 0 {
                            // SAFETY: PORT holds the tap's mach port, which lives as long as the tap thread that runs this callback; 0 (not yet stored) is skipped.
                            unsafe { CGEventTapEnable(port as *const _, true) };
                        }
                        return CallbackResult::Keep;
                    }
                    // CTnext's own keys already carry Fn where needed
                    if e.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID) == me {
                        return CallbackResult::Keep;
                    }
                    let held = super::FN_HELD.load(Ordering::SeqCst);
                    let mods = held_flags();
                    let keyboard = matches!(kind, CGEventType::KeyDown | CGEventType::KeyUp | CGEventType::FlagsChanged);
                    if !keyboard {
                        if !mods.is_empty() {
                            e.set_flags(e.get_flags() | mods);
                        }
                        return CallbackResult::Keep;
                    }
                    let code = e.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE);
                    let mut swapped = swapped.lk();
                    let swap = match kind {
                        CGEventType::KeyDown if held => true,
                        CGEventType::KeyUp => swapped.remove(&code) || held,
                        _ => false,
                    };
                    if swap {
                        let fn_code = match code {
                            123 => 115, // left → Home
                            124 => 119, // right → End
                            126 => 116, // up → Page Up
                            125 => 121, // down → Page Down
                            51 => 117,  // delete → forward delete
                            other => other,
                        };
                        if matches!(kind, CGEventType::KeyDown) && fn_code != code {
                            swapped.insert(code);
                        }
                        e.set_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE, fn_code);
                    }
                    let mut flags = e.get_flags() | mods;
                    if held {
                        flags |= CGEventFlags::CGEventFlagSecondaryFn;
                    }
                    if flags != e.get_flags() {
                        e.set_flags(flags);
                    }
                    CallbackResult::Keep
                },
            );
            let Ok(tap) = tap else {
                STARTED.store(false, Ordering::SeqCst);
                return;
            };
            PORT.store(tap.mach_port().as_concrete_TypeRef() as usize, Ordering::SeqCst);
            let Ok(source) = tap.mach_port().create_runloop_source(0) else { return };
            // SAFETY: kCFRunLoopCommonModes is an immutable CFString constant exported by CoreFoundation.
            CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
            tap.enable();
            CFRunLoop::run_current();
        });
    }

    pub fn text(t: &str) -> Result<(), String> {
        let src = source()?;
        // macOS takes at most 20 UTF-16 units per key event and drops the rest silently
        for piece in super::text_pieces(t, 20) {
            for down in [true, false] {
                let e = CGEvent::new_keyboard_event(src.clone(), 0, down).map_err(|_| t!("Making the text failed"))?;
                e.set_string(piece);
                e.post(CGEventTapLocation::HID);
            }
        }
        Ok(())
    }

    /// Moves the pointer by (dx, dy) points. With `drag` the left button is held
    /// while moving (as dragging with the mouse); it goes up again once the
    /// moving has stopped for a moment, so turning the wheel drags in one go.
    /// The left mouse button is held for a drag (see `mouse`).
    pub static DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// Pressing and letting go of the drag button, one at a time (see `mouse`).
    static BUTTON: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Lets go of the mouse button if a drag holds it.
    pub fn release_mouse() {
        use core_graphics::event::{CGEventType, CGMouseButton};
        // (try: this also runs from the crash handler, maybe on the thread that holds it)
        let _one_at_a_time = BUTTON.try_lock();
        if DOWN.swap(false, std::sync::atomic::Ordering::SeqCst)
            && let Ok(src) = source()
            && let Ok(at) = CGEvent::new(src.clone()).map(|e| e.location())
            && let Ok(e) = CGEvent::new_mouse_event(src, CGEventType::LeftMouseUp, at, CGMouseButton::Left)
        {
            e.post(CGEventTapLocation::HID);
        }
    }

    /// A double click with the left button at a place on the screen; the pointer goes
    /// back to where it was.
    pub fn double_click(x: f64, y: f64) -> Result<(), String> {
        use core_graphics::event::{CGEventType, CGMouseButton, EventField};
        use core_graphics::geometry::CGPoint;
        let src = source()?;
        let here = CGEvent::new(src.clone()).map_err(|_| t!("Reading the mouse failed"))?.location();
        let at = CGPoint::new(x, y);
        for click in 1..=2 {
            for kind in [CGEventType::LeftMouseDown, CGEventType::LeftMouseUp] {
                let e = CGEvent::new_mouse_event(src.clone(), kind, at, CGMouseButton::Left).map_err(|_| t!("Moving the mouse failed"))?;
                e.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, click);
                e.post(CGEventTapLocation::HID);
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        let back = CGEvent::new_mouse_event(src, CGEventType::MouseMoved, here, CGMouseButton::Left).map_err(|_| t!("Moving the mouse failed"))?;
        back.post(CGEventTapLocation::HID);
        Ok(())
    }

    /// A click where the pointer is (see `Action::Click`).
    pub fn click(button: &str, with: &str) -> Result<(), String> {
        use core_graphics::event::{CGEventType, CGMouseButton, EventField};
        let src = source()?;
        let at = CGEvent::new(src.clone()).map_err(|_| t!("Reading the mouse failed"))?.location();
        let mut flags = held_flags();
        flags |= match with {
            "alt" => CGEventFlags::CGEventFlagAlternate,
            "cmd" => CGEventFlags::CGEventFlagCommand,
            "shift" => CGEventFlags::CGEventFlagShift,
            "ctrl" => CGEventFlags::CGEventFlagControl,
            _ => CGEventFlags::empty(),
        };
        let (down, up, which) = match button {
            "right" => (CGEventType::RightMouseDown, CGEventType::RightMouseUp, CGMouseButton::Right),
            _ => (CGEventType::LeftMouseDown, CGEventType::LeftMouseUp, CGMouseButton::Left),
        };
        // a double click: the second down and up say they are the second (as a real mouse)
        let times = if button == "double" { 2 } else { 1 };
        for n in 1..=times {
            for kind in [down, up] {
                let e = CGEvent::new_mouse_event(src.clone(), kind, at, which).map_err(|_| t!("Clicking failed"))?;
                e.set_flags(flags);
                e.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, n);
                e.post(CGEventTapLocation::HID);
            }
        }
        Ok(())
    }

    pub fn mouse(dx: i32, dy: i32, drag: bool) -> Result<(), String> {
        use core_graphics::event::{CGEventType, CGMouseButton};
        use core_graphics::geometry::CGPoint;
        use std::sync::atomic::{AtomicU64, Ordering};
        use std::time::{SystemTime, UNIX_EPOCH};
        static LAST: AtomicU64 = AtomicU64::new(0);
        const RELEASE_MS: u64 = 400;
        let now_ms = || SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let src = source()?;
        let here = CGEvent::new(src.clone()).map_err(|_| t!("Reading the mouse failed"))?.location();
        let to = CGPoint::new(here.x + dx as f64, here.y + dy as f64);
        let post = |kind: CGEventType, at: CGPoint| -> Result<(), String> {
            let e = CGEvent::new_mouse_event(src.clone(), kind, at, CGMouseButton::Left).map_err(|_| t!("Moving the mouse failed"))?;
            e.set_flags(held_flags());
            e.post(CGEventTapLocation::HID);
            Ok(())
        };
        if !drag {
            return post(CGEventType::MouseMoved, to);
        }
        LAST.store(now_ms(), Ordering::SeqCst);
        {
            // "is the button down?" and pressing or letting go happen as one step: else a turn
            // just as the button goes up would drag with no button held
            let _one_at_a_time = BUTTON.lock().unwrap_or_else(|p| p.into_inner());
            if !DOWN.swap(true, Ordering::SeqCst) {
                post(CGEventType::LeftMouseDown, here)?;
                // let go once the turning stops
                std::thread::spawn(move || {
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        let _one_at_a_time = BUTTON.lock().unwrap_or_else(|p| p.into_inner());
                        if now_ms().saturating_sub(LAST.load(Ordering::SeqCst)) >= RELEASE_MS {
                            if DOWN.swap(false, Ordering::SeqCst)
                                && let Ok(src) = source()
                                && let Ok(at) = CGEvent::new(src.clone()).map(|e| e.location())
                                && let Ok(e) = CGEvent::new_mouse_event(src, CGEventType::LeftMouseUp, at, CGMouseButton::Left)
                            {
                                e.post(CGEventTapLocation::HID);
                            }
                            break;
                        }
                    }
                });
            }
        }
        post(CGEventType::LeftMouseDragged, to)
    }

    /// A key held for a control of Premiere's Color mode while its dial turns: which
    /// control and key, where the pointer was before (it goes back there), where it
    /// was when the key went down, how far it is from there now and how far it may
    /// go, when the dial was last turned, and how many notches it was turned so far.
    struct Held {
        name: String,
        code: u16,
        home: core_graphics::geometry::CGPoint,
        start: core_graphics::geometry::CGPoint,
        offset: f64,
        room: f64,
        last: std::time::Instant,
        notches: i32,
        anew: u32,
    }
    static HELD: std::sync::Mutex<Option<Held>> = std::sync::Mutex::new(None);
    /// After this long without a turn the key is let go and the pointer goes back.
    const HELD_LET_GO: std::time::Duration = std::time::Duration::from_millis(400);
    /// The pointer stays this far from the screen's edges.
    const EDGE: f64 = 30.0;

    fn key(code: u16, down: bool) {
        if let Ok(src) = source()
            && let Ok(e) = CGEvent::new_keyboard_event(src, code, down)
        {
            e.set_flags(CGEventFlags::empty());
            e.post(CGEventTapLocation::HID);
        }
    }

    /// The pointer to `at`, having moved `dy` points (an app may go by either).
    fn pointer(at: core_graphics::geometry::CGPoint, dy: f64) {
        use core_graphics::event::{CGEventType, CGMouseButton, EventField};
        if let Ok(src) = source()
            && let Ok(e) = CGEvent::new_mouse_event(src, CGEventType::MouseMoved, at, CGMouseButton::Left)
        {
            e.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_Y, dy.round() as i64);
            e.post(CGEventTapLocation::HID);
        }
    }

    /// Lets go of the key, puts the pointer back and says in the log what was done.
    fn let_go(held: Held) {
        key(held.code, false);
        std::thread::sleep(std::time::Duration::from_millis(15));
        pointer(held.home, 0.0);
        crate::premiere_link::say(t!(
            "{name}: key held for {notches} notches, pointer {points} points from where it began, key pressed anew {anew} times",
            name = held.name,
            notches = format!("{:+}", held.notches),
            points = format!("{:+.0}", -held.offset),
            anew = held.anew.to_string()
        ));
    }

    /// Where the pointer starts for a turn: where it is, or as near to it as leaves
    /// `room` above and below on its screen. As it is when no screen has the pointer.
    fn start_on_screen(at: core_graphics::geometry::CGPoint, room: f64) -> f64 {
        let Ok(screens) = core_graphics::display::CGDisplay::active_displays() else { return at.y };
        screens
            .into_iter()
            .take(16)
            .map(|id| core_graphics::display::CGDisplay::new(id).bounds())
            .find(|b| at.x >= b.origin.x && at.x < b.origin.x + b.size.width && at.y >= b.origin.y && at.y < b.origin.y + b.size.height)
            .filter(|b| b.size.height > 2.0 * (room + EDGE))
            .map_or(at.y, |b| at.y.clamp(b.origin.y + EDGE + room, b.origin.y + b.size.height - EDGE - room))
    }

    pub fn colour_mode(name: &str, key_name: &str, step: i32) -> Result<(), String> {
        use core_graphics::geometry::CGPoint;
        use std::time::{Duration, Instant};
        let (code, _) = key_code(key_name).ok_or_else(|| t!("Unknown key \"{key}\"", key = key_name))?;
        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        // another control than the one being turned, or putting one back: let go first
        if (step == 0 || held.as_ref().is_some_and(|h| h.code != code))
            && let Some(h) = held.take()
        {
            let_go(h);
            std::thread::sleep(Duration::from_millis(30));
        }
        if step == 0 {
            drop(held);
            key(code, true);
            key(code, false);
            std::thread::sleep(Duration::from_millis(60));
            crate::premiere_link::say(t!("{name}: put back (its key, then Command+backslash)", name = name));
            return shortcut(&["cmd".to_string()], "\\");
        }
        if held.is_none() {
            let home = CGEvent::new(source()?).map_err(|_| t!("Reading the mouse failed"))?.location();
            // where the pointer is, when there is room both ways
            let room = crate::premiere_link::COLOUR_MODE_ROOM;
            let start = CGPoint::new(home.x, start_on_screen(home, room));
            pointer(start, 0.0);
            std::thread::sleep(Duration::from_millis(20));
            key(code, true);
            std::thread::sleep(Duration::from_millis(40));
            *held = Some(Held { name: name.to_string(), code, home, start, offset: 0.0, room, last: Instant::now(), notches: 0, anew: 0 });
            // let go once the turning stops
            let started = std::thread::Builder::new().name("ctnext-colour-mode".into()).spawn(|| {
                loop {
                    std::thread::sleep(Duration::from_millis(100));
                    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
                    match held.as_ref() {
                        Some(h) if h.last.elapsed() < HELD_LET_GO => {}
                        _ => {
                            if let Some(h) = held.take() {
                                let_go(h);
                            }
                            break;
                        }
                    }
                }
            });
            if started.is_err()
                && let Some(h) = held.take()
            {
                // (nothing would let the key go later)
                let_go(h);
                return Ok(());
            }
        }
        if let Some(h) = held.as_mut() {
            let (to, anew) = crate::premiere_link::colour_mode_move(h.offset, step, h.room);
            let by = if anew {
                // the key up and down again with the pointer back in the middle
                key(h.code, false);
                std::thread::sleep(Duration::from_millis(15));
                pointer(h.start, 0.0);
                std::thread::sleep(Duration::from_millis(20));
                key(h.code, true);
                std::thread::sleep(Duration::from_millis(40));
                h.anew += 1;
                to
            } else {
                to - h.offset
            };
            h.offset = to;
            h.notches = h.notches.saturating_add(step);
            h.last = Instant::now();
            pointer(CGPoint::new(h.start.x, h.start.y + h.offset), by);
        }
        Ok(())
    }

    /// Lets go of a key held for a Color mode control (when CTnext stops).
    pub fn colour_mode_release() {
        if let Some(h) = HELD.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let_go(h);
        }
    }

    const POINTS_PER_LINE: i32 = 10;

    pub fn scroll(dx: i32, dy: i32) -> Result<(), String> {
        let src = source()?;
        // In points, as a trackpad does: apps (Safari) move such a scroll smoothly, while
        // one in lines jumps a line at a time. The same distance: macOS takes a line as
        // 10 points. (saturating: the amounts come from settings)
        let (dx, dy) = (dx.saturating_mul(POINTS_PER_LINE), dy.saturating_mul(POINTS_PER_LINE));
        let e = CGEvent::new_scroll_event(src, ScrollEventUnit::PIXEL, 2, dy, dx, 0).map_err(|_| t!("Scrolling failed"))?;
        e.post(CGEventTapLocation::HID);
        Ok(())
    }
}

/// Whether a key name can be sent as a shortcut.
/// The name of a key on the Mac's keyboard (for recording a shortcut): "a", "left", "f5"…
pub fn key_name(code: u16) -> Option<&'static str> {
    const NAMES: &[&str] = &[
        "a",
        "b",
        "c",
        "d",
        "e",
        "f",
        "g",
        "h",
        "i",
        "j",
        "k",
        "l",
        "m",
        "n",
        "o",
        "p",
        "q",
        "r",
        "s",
        "t",
        "u",
        "v",
        "w",
        "x",
        "y",
        "z",
        "0",
        "1",
        "2",
        "3",
        "4",
        "5",
        "6",
        "7",
        "8",
        "9",
        "=",
        "-",
        "]",
        "[",
        "'",
        ";",
        "\\",
        ",",
        "/",
        ".",
        "`",
        "return",
        "tab",
        "space",
        "delete",
        "escape",
        "forwarddelete",
        "home",
        "end",
        "pageup",
        "pagedown",
        "left",
        "right",
        "down",
        "up",
        "f1",
        "f2",
        "f3",
        "f4",
        "f5",
        "f6",
        "f7",
        "f8",
        "f9",
        "f10",
        "f11",
        "f12",
        "f13",
        "f14",
        "f15",
    ];
    NAMES.iter().copied().find(|n| mac::us_key_code(n) == Some(code))
}

pub fn key_known(name: &str) -> bool {
    mac::key_code(name).is_some()
}

/// `ctnext --keyboard-check [keyboard]`: the key CTnext presses for some names, on the
/// keyboard in use (or the one named, as macOS names it) and on an American one.
pub fn keyboard_check(named: Option<&str>) -> String {
    use std::fmt::Write;
    let other = named.map(crate::keyboard_mac::named);
    if let Some(None) = other {
        return "macOS has no keyboard of that name (try com.apple.keylayout.German)\n".into();
    }
    let other = other.flatten();
    let mut out = String::new();
    for name in ["a", "q", "w", "z", "y", "m", "1", "minus", "plus", "=", ";", ",", ".", "/", "[", "left"] {
        let key = match &other {
            Some(layout) => crate::keyboard_mac::key_on(Some(layout), name, mac::us_key_code),
            None => mac::key_code(name),
        };
        let here = key.map_or("none".to_string(), |(code, shift)| format!("{code}{}", if shift { "+shift" } else { "" }));
        let american = mac::us_key_code(name).map_or("none".to_string(), |code| code.to_string());
        let _ = writeln!(out, "{name:>6}: key {here:<10} (American keyboard: {american})");
    }
    out
}

/// Whether the system lets us send keys and scrolls.
pub fn has_input_permission() -> bool {
    mac::trusted()
}

pub fn open_permission_settings() {
    let _ = spawn(open_cmd("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"));
}

/// After every new CTnext version macOS may forget the earlier permission, while the list
/// still shows CTnext switched on.
pub const PERMISSION_HELP: &str =
    "macOS does not let CTnext send keys. Open System Settings → Privacy & Security → Accessibility, remove CTnext with − and add it again with +.";

/// Modifier keys console buttons hold down right now (CGEventFlags bits).
static HELD_MODS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The keys "Toets vasthouden" can hold.
pub const HOLD_KEYS: &[(&str, &str)] = &[("alt", "Alt (Option ⌥)"), ("cmd", "Cmd ⌘"), ("shift", "Shift ⇧"), ("ctrl", "Ctrl ⌃")];

/// How many holders (console buttons, a one-time press) hold alt, cmd, shift, ctrl and
/// the Mac's Fn now. The Mac hears "down" for the first and "up" only after the last:
/// two buttons holding Shift, one let go, Shift stays down.
static HOLDERS: [std::sync::atomic::AtomicU32; 5] = [const { std::sync::atomic::AtomicU32::new(0) }; 5];
const FN_HOLDER: usize = 4;

fn holder_index(key: &str) -> Option<usize> {
    ["alt", "cmd", "shift", "ctrl"].iter().position(|k| *k == key)
}

/// Counts one holder more (`down`) or less; true when the Mac must hear it (the first
/// down, the last up, or an up with nobody counted: sent anyway, it does no harm).
fn count_holder(i: usize, down: bool) -> bool {
    use std::sync::atomic::Ordering;
    let Some(n) = HOLDERS.get(i) else { return true };
    if down {
        return n.fetch_add(1, Ordering::SeqCst) == 0;
    }
    match n.try_update(Ordering::SeqCst, Ordering::SeqCst, |c| c.checked_sub(1)) {
        Ok(before) => before == 1,
        Err(_) => true,
    }
}

/// Presses (`down`) or lets go of a modifier key for as long as a button is held.
pub fn hold_key(key: &str, down: bool) -> Result<(), String> {
    if !mac::trusted() {
        return Err(crate::i18n::tr(PERMISSION_HELP).into());
    }
    mac::start_keyboard_fn();
    if holder_index(key).is_some_and(|i| !count_holder(i, down)) {
        return Ok(());
    }
    mac::hold_modifier(key, down)
}

/// Lets go of everything a console button holds for the Mac: Fn, held modifier
/// keys and a mouse drag. Called when CTnext stops, so nothing stays stuck.
pub fn release_all() {
    use std::sync::atomic::Ordering;
    mac::colour_mode_release();
    // whoever holds them: all up now
    for n in &HOLDERS {
        if n.load(Ordering::SeqCst) > 1 {
            n.store(1, Ordering::SeqCst);
        }
    }
    if FN_HELD.load(Ordering::SeqCst) {
        let _ = mac_fn(false);
    }
    for (key, _) in HOLD_KEYS {
        use core_graphics::event::CGEventFlags;
        let flag = match *key {
            "alt" => CGEventFlags::CGEventFlagAlternate,
            "cmd" => CGEventFlags::CGEventFlagCommand,
            "shift" => CGEventFlags::CGEventFlagShift,
            _ => CGEventFlags::CGEventFlagControl,
        };
        if HELD_MODS.load(Ordering::SeqCst) & flag.bits() != 0 {
            let _ = hold_key(key, false);
        }
    }
    mac::release_mouse();
}

/// After an older CTnext was stopped (it may have held Fn or Alt): tell the Mac
/// all those keys are up.
pub fn release_keys_of_stopped_copy() {
    if mac::trusted() {
        let _ = mac::fn_key(false);
        for (key, _) in HOLD_KEYS {
            let _ = mac::hold_modifier(key, false);
        }
    }
}

/// Whether a console button holds the Mac's Fn key down right now.
static FN_HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Presses (`down`) or lets go of the Mac's own Fn (Globe) key.
pub fn mac_fn(down: bool) -> Result<(), String> {
    if !count_holder(FN_HOLDER, down) {
        return Ok(());
    }
    FN_HELD.store(down, std::sync::atomic::Ordering::SeqCst);
    if !mac::trusted() {
        return Err(crate::i18n::tr(PERMISSION_HELP).into());
    }
    mac::start_keyboard_fn();
    mac::fn_key(down)
}

/// A short press of Fn on its own: do what this Mac does for a tap on the
/// Globe/Fn key (Keyboard settings, "Druk op 🌐-toets om"). Emoji & symbols is
/// macOS's default; the other choices can't be started from outside.
pub fn fn_tap() -> Result<(), String> {
    // asking `defaults` takes a moment: not on the console worker
    std::thread::Builder::new()
        .name("ctnext-fn-tap".into())
        .spawn(|| {
            if let Err(e) = fn_tap_now() {
                crate::util::logfile::write(&t!("Tapping the Fn key failed: {e}", e = e));
            }
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn fn_tap_now() -> Result<(), String> {
    let usage = Command::new("defaults")
        .args(["read", "com.apple.HIToolbox", "AppleFnUsageType"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u32>().ok());
    match usage {
        // 0: nothing; 1: change input source; 3: dictation
        Some(0) | Some(1) | Some(3) => Ok(()),
        // 2 or not set: Emoji & symbols
        _ => shortcut("ctrl+cmd+space"),
    }
}

/// What a key becomes while Fn is held, as on a Mac keyboard
/// (Fn+arrows = Home/End/Page Up/Page Down, Fn+Delete = forward delete).
fn with_fn(key: &str) -> &str {
    match key {
        "left" => "home",
        "right" => "end",
        "up" => "pageup",
        "down" => "pagedown",
        "delete" | "backspace" => "forwarddelete",
        other => other,
    }
}

/// A double click at a place on the screen (see `mac::double_click`). Waits a moment:
/// not for the console's own thread.
pub fn double_click(x: f64, y: f64) -> Result<(), String> {
    if !mac::trusted() {
        return Err(crate::i18n::tr(PERMISSION_HELP).into());
    }
    mac::double_click(x, y)
}

fn click(button: &str, with: &str) -> Result<(), String> {
    if !mac::trusted() {
        return Err(crate::i18n::tr(PERMISSION_HELP).into());
    }
    mac::click(button, with)
}

fn mouse(dx: i32, dy: i32, drag: bool) -> Result<(), String> {
    if !mac::trusted() {
        return Err(crate::i18n::tr(PERMISSION_HELP).into());
    }
    mac::mouse(dx, dy, drag)
}

/// Turns a control of Premiere Pro's Color mode `step` notches, the way it goes by
/// hand there: its key held down and the pointer moved up or down (see
/// `premiere_link::COLOUR_MODE`). Step 0 puts it back: its key once, then Premiere's
/// own key for that (Command+backslash). Does nothing while another app is in front:
/// the keys would be typed there.
pub fn colour_mode(name: &str, key: &str, step: i32) -> Result<(), String> {
    if !app_in_front(PREMIERE_APP) {
        return Ok(());
    }
    if !mac::trusted() {
        return Err(crate::i18n::tr(PERMISSION_HELP).into());
    }
    mac::colour_mode(name, key, step)
}

fn shortcut(keys: &str) -> Result<(), String> {
    let (mut mods, mut key) = parse_shortcut(keys);
    if FN_HELD.load(std::sync::atomic::Ordering::SeqCst) {
        key = with_fn(&key).to_string();
        mods.push("fn".into());
    }
    // macOS drops keys silently without permission; say so instead of doing nothing.
    if !mac::trusted() {
        return Err(crate::i18n::tr(PERMISSION_HELP).into());
    }
    mac::shortcut(&mods, &key)
}

/// `t` in pieces of at most `units` UTF-16 units, never splitting a character.
fn text_pieces(t: &str, units: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut used) = (0, 0);
    for (i, c) in t.char_indices() {
        let n = c.len_utf16();
        if used + n > units && i > start {
            out.push(&t[start..i]);
            (start, used) = (i, 0);
        }
        used += n;
    }
    if start < t.len() {
        out.push(&t[start..]);
    }
    out
}

fn type_text(t: &str) -> Result<(), String> {
    // macOS drops typed text silently without permission; say so instead of doing nothing.
    if !mac::trusted() {
        return Err(crate::i18n::tr(PERMISSION_HELP).into());
    }
    mac::text(t)
}

fn scroll(dx: i32, dy: i32) -> Result<(), String> {
    mac::scroll(dx, dy)
}

/// The app in front: its name and (when known) its bundle path.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct FrontApp {
    pub name: String,
    pub path: String,
    /// macOS's fixed name of the app (e.g. "com.adobe.Photoshop"), when known.
    pub bundle: String,
}

/// First "quoted" value in a piece of text; `[ NULL ]` counts as nothing.
fn first_quoted(s: &str) -> Option<String> {
    let start = s.find('"')? + 1;
    let end = start + s[start..].find('"')?;
    let v = s[start..end].trim().to_string();
    if v.is_empty() { None } else { Some(v) }
}

fn lsappinfo(args: &[&str]) -> Option<String> {
    let out = Command::new("lsappinfo").args(args).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Calls `changed` as soon as macOS reports that another app became active (on the
/// main thread; so the moment of the switch is known within milliseconds rather than
/// at the next look). Must be called on the main thread; it stays on for good.
pub fn watch_front_app(changed: impl Fn() + Send + Sync + 'static) {
    use objc2_app_kit::{NSWorkspace, NSWorkspaceDidActivateApplicationNotification};
    let block = block2::RcBlock::new(move |_note: std::ptr::NonNull<objc2_foundation::NSNotification>| changed());
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // Safety: a notification name from AppKit, no object filter, delivered on the
    // posting (main) thread; the block only reads the front app and sends a message.
    let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(NSWorkspaceDidActivateApplicationNotification), None, None, &block) };
    // keep it for the life of CTnext
    std::mem::forget(token);
}

/// The fixed macOS name in an app setting "bundle:<id>|<shown name>", if it is one.
pub fn bundle_of(app: &str) -> Option<&str> {
    let rest = app.strip_prefix("bundle:")?;
    Some(rest.split('|').next().unwrap_or(rest))
}

/// Where an app with that fixed macOS name is installed: the one macOS knows by
/// exactly that name, else one of `apps` (paths) whose name starts with it (a trial or
/// a numbered version).
pub fn app_path_for_bundle(id: &str, apps: &[String]) -> Option<String> {
    if let Some(p) =
        objc2_app_kit::NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&objc2_foundation::NSString::from_str(id)).and_then(|u| u.path())
    {
        return Some(p.to_string());
    }
    apps.iter().find(|p| bundle_id_of(p).is_some_and(|b| b.starts_with(id))).cloned()
}

/// The fixed macOS name of the app at `path`.
pub fn bundle_id_of(path: &str) -> Option<String> {
    let b = objc2_foundation::NSBundle::bundleWithPath(&objc2_foundation::NSString::from_str(path))?;
    b.bundleIdentifier().map(|s| s.to_string())
}

/// Can macOS say which apps use a microphone (macOS 14 and later)?
pub fn calls_known() -> bool {
    objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion().majorVersion >= 14
}

/// The apps using a microphone now (in a call). A program inside another app (Teams
/// records through helpers of its own, and those of the web view it carries) counts
/// as the outermost app it sits in, so it is found under that app's name. At most a
/// few are looked up.
pub fn call_apps() -> Vec<FrontApp> {
    let mut out: Vec<FrontApp> = Vec::new();
    for (pid, bundle) in crate::audio_mac::listening_processes().into_iter().take(16) {
        let app = match process_path(pid).as_deref().and_then(outer_app) {
            Some(top) => FrontApp { name: crate::catalog::app_display(&top), bundle: bundle_id_of(&top).unwrap_or(bundle), path: top },
            None if !bundle.is_empty() => FrontApp { name: String::new(), path: String::new(), bundle },
            None => continue,
        };
        if !out.iter().any(|a| a.path == app.path && a.bundle == app.bundle) {
            out.push(app);
        }
    }
    out
}

/// The outermost app a program's file is in ("/Applications/X.app/Contents/…/Y.app/…"
/// → "/Applications/X.app"), None when it is in none.
pub fn outer_app(path: &str) -> Option<String> {
    let end = path.find(".app/").map(|i| i + 4).or_else(|| path.ends_with(".app").then_some(path.len()))?;
    Some(path[..end].to_string())
}

/// The file a running program was started from.
fn process_path(pid: u32) -> Option<String> {
    // SAFETY: libproc's proc_pidpath (libproc.h), always in libSystem; it writes at most
    // `size` bytes into the buffer and returns how many it wrote (0 or less: failed).
    unsafe extern "C" {
        fn proc_pidpath(pid: i32, buffer: *mut std::ffi::c_void, size: u32) -> i32;
    }
    let pid = i32::try_from(pid).ok()?;
    let mut buf = vec![0u8; 4096];
    // SAFETY: `buf` holds the 4096 bytes passed as its size.
    let n = unsafe { proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    let n = usize::try_from(n).ok().filter(|n| *n > 0 && *n <= buf.len())?;
    String::from_utf8(buf[..n].to_vec()).ok()
}

pub fn front_app() -> Option<FrontApp> {
    // straight from macOS: instant, no helper programs
    use objc2_app_kit::NSWorkspace;
    // The pool is needed: this is asked ten times a second on threads of our own, which
    // have none. Without it what macOS hands out here (the app, its address, its names)
    // is never given back: tens of thousands of them after an hour, each of which macOS
    // keeps up to date, so that bringing a window to the front took longer and longer.
    let known = objc2::rc::autoreleasepool(|_| {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let path = app.bundleURL().and_then(|u| u.path()).map(|p| p.to_string()).unwrap_or_default();
        let name = app.localizedName().map(|n| n.to_string()).or_else(|| (!path.is_empty()).then(|| crate::catalog::app_display(&path)));
        let bundle = app.bundleIdentifier().map(|b| b.to_string()).unwrap_or_default();
        name.map(|name| FrontApp { name, path, bundle })
    });
    if known.is_some() {
        return known;
    }
    let asn = lsappinfo(&["front"])?.trim().to_string();
    if asn.is_empty() {
        return None;
    }
    // e.g. `"Safari" ASN:0x0-...` and `bundle path="/Applications/Safari.app"`
    let name = lsappinfo(&["info", "-only", "name", &asn]).and_then(|s| first_quoted(&s));
    let path = lsappinfo(&["info", "-only", "bundlepath", &asn])
        .and_then(|s| s.lines().find(|l| l.contains("bundle path")).and_then(first_quoted))
        .unwrap_or_default();
    let name = name.or_else(|| (!path.is_empty()).then(|| crate::catalog::app_display(&path)))?;
    Some(FrontApp { name, path, bundle: String::new() })
}

/// Does a profile's "for app" value (a name or a path) mean this app?
pub fn app_matches(wanted: &str, front: &FrontApp) -> bool {
    let w = wanted.trim();
    if w.is_empty() {
        return false;
    }
    // "bundle:com.adobe.Photoshop|Photoshop": every version whose fixed macOS name
    // starts with that (Photoshop 2026, 2027…, Final Cut Pro and its trial)
    // (capitals do not count: an original profile writes DaVinci Resolve's name in
    // small letters, the app itself with capitals)
    if let Some(id) = bundle_of(w) {
        return !front.bundle.is_empty() && front.bundle.to_lowercase().starts_with(&id.to_lowercase());
    }
    (crate::lightroom::is_classic(w) && (crate::lightroom::is_classic(&front.name) || crate::lightroom::is_classic(&front.path)))
        || (!front.path.is_empty() && w == front.path)
        // the app that runs is inside the one that was chosen: an iPhone or iPad app on
        // a Mac runs as "/Applications/X.app/Wrapper/Y.app", and some apps start a
        // helper app of their own that is the one in front
        || (w.ends_with(".app") && front.path.strip_prefix(w).is_some_and(|rest| rest.starts_with('/')))
        || w.eq_ignore_ascii_case(&front.name)
        || crate::catalog::app_display(w).eq_ignore_ascii_case(&front.name)
        || (!front.path.is_empty() && crate::catalog::app_display(w).eq_ignore_ascii_case(&crate::catalog::app_display(&front.path)))
}

/// The app a profile's "for app" setting stands for, as macOS would report it in front;
/// `bundle_at` gives the fixed macOS name of the app at a path. None for "all apps".
fn app_as_front(app: &str, bundle_at: &dyn Fn(&str) -> Option<String>) -> Option<FrontApp> {
    let a = app.trim();
    if a.is_empty() {
        return None;
    }
    if let Some(id) = bundle_of(a) {
        return Some(FrontApp { name: crate::catalog::app_display(a), path: String::new(), bundle: id.to_string() });
    }
    if a.starts_with('/') {
        return Some(FrontApp { name: crate::catalog::app_display(a), path: a.to_string(), bundle: bundle_at(a).unwrap_or_default() });
    }
    Some(FrontApp { name: a.to_string(), path: String::new(), bundle: String::new() })
}

/// Do two profiles' "for app" settings mean the same app (written in different ways:
/// by its fixed macOS name, its path or its name)? Then only the first of them in the
/// list is ever chosen by itself.
pub fn same_app(a: &str, b: &str, bundle_at: &dyn Fn(&str) -> Option<String>) -> bool {
    app_as_front(a, bundle_at).is_some_and(|f| app_matches(b, &f)) || app_as_front(b, bundle_at).is_some_and(|f| app_matches(a, &f))
}

const LOGIN_LABEL: &str = "app.ctnext.agent";

fn login_plist() -> Option<std::path::PathBuf> {
    Some(dirs::home_dir()?.join("Library/LaunchAgents").join(format!("{LOGIN_LABEL}.plist")))
}

/// Starts CTnext when you log in (macOS login agent).
pub fn set_start_at_login(on: bool) -> Result<(), String> {
    let plist = login_plist().ok_or(t!("No home folder"))?;
    if !on {
        if plist.exists() {
            std::fs::remove_file(&plist).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
    let body = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>Label</key><string>{LOGIN_LABEL}</string>
<key>ProgramArguments</key><array><string>{exe}</string></array>
<key>RunAtLoad</key><true/>
<key>ProcessType</key><string>Interactive</string>
<key>LimitLoadToSessionType</key><string>Aqua</string>
</dict>
</plist>
"#
    );
    if let Some(dir) = plist.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&plist, body).map_err(|e| e.to_string())
}

pub fn starts_at_login() -> bool {
    login_plist().is_some_and(|p| p.exists())
}

/// Asks the Logi background service to quit so the port becomes free.
pub fn stop_vendor_service() -> Result<(), String> {
    // Logitech's agent restarts the service on demand, so the caller
    // must open the port right away and keep it.
    let _ = Command::new("pkill").args(["-f", "/Applications/Utilities/LogiPluginService.app/"]).status();
    let _ = Command::new("pkill").args(["-f", "/Applications/Loupedeck.app/"]).status();
    Ok(())
}

/// Keep the Logi Plugin Service closed (see `watch_vendor_service`).
pub static KEEP_VENDOR_CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the Logi Plugin Service or the old Loupedeck app runs.
fn vendor_running() -> bool {
    ["/Applications/Utilities/LogiPluginService.app/", "/Applications/Loupedeck.app/"]
        .iter()
        .any(|p| Command::new("pgrep").args(["-f", p]).output().is_ok_and(|o| o.status.success() && !o.stdout.is_empty()))
}

/// In the background: closes the Logi Plugin Service whenever it shows up (Logi
/// Options+ starts it again and again), while `KEEP_VENDOR_CLOSED` is on. Logi
/// Options+ itself (the mouse) is left alone.
pub fn watch_vendor_service() {
    std::thread::spawn(|| {
        loop {
            if KEEP_VENDOR_CLOSED.load(std::sync::atomic::Ordering::Relaxed) && vendor_running() {
                let _ = stop_vendor_service();
                crate::util::logfile::write(t!("Logi Plugin Service closed (Keep Logi Plugin Service closed is on)"));
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    });
}

/// Stops older copies of CTnext (or the earlier "paneel") that are still
/// running, so the new one can use the console. Check runs (--screenshot,
/// --probe) are left alone.
pub fn stop_previous_instances() -> usize {
    stop_instances_named(&["ctnext", "paneel"])
}

/// The apps whose actions only work while they are in front: the start of their
/// macOS name (lower case).
pub const FINAL_CUT_APP: &str = "com.apple.finalcut";
pub const RESOLVE_APP: &str = "com.blackmagic-design.davinciresolve";
pub const PREMIERE_APP: &str = "com.adobe.premierepro";

/// The app an action (or a step of its macro) only works in while that app is in front.
pub fn front_needed(a: &Action) -> Option<&'static str> {
    match a {
        Action::FinalCut { .. } | Action::FinalCutApply { .. } => Some(FINAL_CUT_APP),
        Action::Resolve { .. } => Some(RESOLVE_APP),
        // (the controls of Premiere's Color mode go by key and pointer; its others
        // through the plug-in, whichever app is in front)
        Action::Premiere { control, .. } if crate::premiere_link::colour_mode_key(control).is_some() => Some(PREMIERE_APP),
        Action::Sequence { steps } => steps.iter().find_map(front_needed),
        _ => None,
    }
}

/// Whether the action presses keys in the app in front (a shortcut, typed text, a held
/// key), also as a step of a macro.
pub fn keys_to_front(a: &Action) -> bool {
    match a {
        Action::Shortcut { .. } | Action::Text { .. } | Action::HoldKey { .. } => true,
        Action::Sequence { steps } => steps.iter().any(keys_to_front),
        _ => false,
    }
}

/// The app Try brings to the front before doing the action (its macOS name, lower
/// case): the one the action needs, or for keys the app that was in front before
/// CTnext (from CTnext's window, keys would go to CTnext itself, where a shortcut of
/// another app does nothing). None: done as it is.
pub fn try_in(a: &Action, before: Option<&FrontApp>) -> Option<String> {
    if let Some(app) = front_needed(a) {
        return Some(app.to_string());
    }
    let bundle = before.map(|f| f.bundle.trim()).filter(|b| !b.is_empty())?;
    keys_to_front(a).then(|| bundle.to_lowercase())
}

/// The running app whose macOS name starts with `prefix` (lower case).
fn running_app(prefix: &str) -> Option<objc2::rc::Retained<objc2_app_kit::NSRunningApplication>> {
    objc2::rc::autoreleasepool(|_| {
        objc2_app_kit::NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .find(|a| a.bundleIdentifier().is_some_and(|b| b.to_string().to_lowercase().starts_with(prefix)))
    })
}

/// Is that app running?
pub fn app_running(prefix: &str) -> bool {
    running_app(prefix).is_some()
}

/// Is that app the one in front?
pub fn app_in_front(prefix: &str) -> bool {
    objc2::rc::autoreleasepool(|_| {
        objc2_app_kit::NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .and_then(|a| a.bundleIdentifier())
            .is_some_and(|b| b.to_string().to_lowercase().starts_with(prefix))
    })
}

/// Whether an app a profile is for (its setting, see `app_matches`) runs now.
pub fn app_is_running(app: &str) -> bool {
    objc2::rc::autoreleasepool(|_| {
        objc2_app_kit::NSWorkspace::sharedWorkspace().runningApplications().iter().any(|a| {
            let path = a.bundleURL().and_then(|u| u.path()).map(|p| p.to_string()).unwrap_or_default();
            let name = a.localizedName().map(|n| n.to_string()).unwrap_or_default();
            let bundle = a.bundleIdentifier().map(|b| b.to_string()).unwrap_or_default();
            app_matches(app, &FrontApp { name, path, bundle })
        })
    })
}

/// Whether a running app is the one an "Open app" action names: by its path when the
/// action has one, else by its name ("Finder", "Finder.app"), in any case.
pub fn is_named_app(wanted: &str, path: &str, name: &str) -> bool {
    let wanted = wanted.trim();
    if wanted.starts_with('/') {
        return path.trim_end_matches('/') == wanted.trim_end_matches('/');
    }
    let wanted = wanted.trim_end_matches(".app");
    !wanted.is_empty() && (name.eq_ignore_ascii_case(wanted) || crate::catalog::app_display(path).eq_ignore_ascii_case(wanted))
}

/// Brings the running app an "Open app" action names to the front, without the new
/// window that opening it would make; false when it does not run (or macOS refused).
pub fn bring_forward(wanted: &str) -> bool {
    objc2::rc::autoreleasepool(|_| {
        let apps = objc2_app_kit::NSWorkspace::sharedWorkspace().runningApplications();
        let found = apps.iter().find(|a| {
            let path = a.bundleURL().and_then(|u| u.path()).map(|p| p.to_string()).unwrap_or_default();
            let name = a.localizedName().map(|n| n.to_string()).unwrap_or_default();
            is_named_app(wanted, &path, &name)
        });
        found.is_some_and(|a| a.activateWithOptions(objc2_app_kit::NSApplicationActivationOptions::empty()))
    })
}

/// Brings that app to the front; false when it does not run.
pub fn bring_to_front(prefix: &str) -> bool {
    let Some(app) = running_app(prefix) else { return false };
    app.activateWithOptions(objc2_app_kit::NSApplicationActivationOptions::empty());
    true
}

/// Is another CTnext running (the app, not a check run like this one)?
pub fn other_instance_running() -> bool {
    let me = std::process::id();
    let Ok(out) = Command::new("pgrep").args(["-x", "ctnext"]).output() else { return false };
    String::from_utf8_lossy(&out.stdout).split_whitespace().filter_map(|p| p.parse::<u32>().ok()).filter(|pid| *pid != me).any(|pid| {
        let args = Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "args="])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();
        !args.contains("--")
    })
}

/// Stops other running programs with one of these names (not this one).
fn stop_instances_named(names: &[&str]) -> usize {
    let me = std::process::id();
    let mut stopped = Vec::new();
    for &name in names {
        let Ok(out) = Command::new("pgrep").args(["-x", name]).output() else { continue };
        for pid in String::from_utf8_lossy(&out.stdout).split_whitespace().filter_map(|p| p.parse::<u32>().ok()) {
            if pid == me {
                continue;
            }
            let args = Command::new("ps")
                .args(["-p", &pid.to_string(), "-o", "args="])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                .unwrap_or_default();
            if args.contains("--screenshot") || args.contains("--probe") || args.contains("--settings-shot") {
                continue;
            }
            let _ = Command::new("kill").arg(pid.to_string()).status();
            stopped.push(pid);
        }
    }
    // give them a moment, then make sure
    for _ in 0..20 {
        let alive = stopped.iter().any(|p| Command::new("kill").args(["-0", &p.to_string()]).status().is_ok_and(|s| s.success()));
        if !alive {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    for p in &stopped {
        let alive = Command::new("kill").args(["-0", &p.to_string()]).status().is_ok_and(|s| s.success());
        let comm =
            Command::new("ps").args(["-p", &p.to_string(), "-o", "comm="]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        if alive && names.iter().any(|n| comm.trim_end().ends_with(n)) {
            let _ = Command::new("kill").args(["-9", &p.to_string()]).status();
        }
    }
    stopped.len()
}

/// Lets a test hear that a shell action ran, the moment it runs, instead of watching
/// for a file it makes (which needs waiting with a clock). Only commands a test asked
/// for are taken; they are then not started.
#[cfg(test)]
pub(crate) mod shell_seen {
    use std::sync::Mutex;
    use std::sync::mpsc::{Receiver, Sender, channel};

    static WATCHED: Mutex<Vec<(String, Sender<String>)>> = Mutex::new(Vec::new());

    /// A command no other test uses: each of `names`, made unique to this test run.
    pub fn commands(names: &[&str]) -> Vec<String> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        names.iter().map(|name| format!(": ctnext-test-{}-{n}-{name}", std::process::id())).collect()
    }

    /// Each of `commands`, when run, is sent to the receiver.
    pub fn watch(commands: &[String]) -> Receiver<String> {
        let (tx, rx) = channel();
        let mut w = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
        // (a finished test's receiver is gone: its entries go)
        w.retain(|(_, t)| t.send(String::new()).is_ok());
        w.extend(commands.iter().map(|c| (c.clone(), tx.clone())));
        rx
    }

    pub(super) fn took(command: &str) -> bool {
        let w = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
        w.iter().find(|(c, _)| c == command).is_some_and(|(c, tx)| tx.send(c.clone()).is_ok())
    }

    /// The next command run (empty messages are only checks that someone listens).
    pub fn next(rx: &Receiver<String>) -> Option<String> {
        // (the limit only keeps a broken test from hanging; nothing is measured)
        let until = std::time::Duration::from_secs(10);
        loop {
            match rx.recv_timeout(until) {
                Ok(c) if c.is_empty() => continue,
                Ok(c) => return Some(c),
                Err(_) => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_helper_program_counts_as_the_app_it_sits_in() {
        let helper = "/Applications/Microsoft Teams.app/Contents/Helpers/Microsoft Teams WebView.app/Contents/Frameworks/Edge.framework/Helpers/Edge Helper.app/Contents/MacOS/Edge Helper";
        assert_eq!(outer_app(helper).as_deref(), Some("/Applications/Microsoft Teams.app"));
        assert_eq!(outer_app("/Applications/Zoom.app").as_deref(), Some("/Applications/Zoom.app"));
        // a program in no app (a tool), or a folder that only looks like one
        assert_eq!(outer_app("/usr/bin/say"), None);
        assert_eq!(outer_app("/Users/x/my.apps/tool"), None);
    }

    /// "Open file or folder" opens what is there, and says so when nothing is chosen or
    /// the file is gone (`open` would only write that in the log).
    #[test]
    fn the_file_to_open_is_found_or_said_missing() {
        let dir = std::env::temp_dir().join(format!("ctnext-open-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Windows 11.vmwarevm");
        std::fs::create_dir_all(&file).unwrap();
        let full = file.to_string_lossy().to_string();
        assert_eq!(file_path(&full).as_deref(), Ok(full.as_str()));
        assert!(file_path("  ").is_err());
        assert!(file_path(&format!("{full}-gone")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// "Only bring it to the front" finds the running app the action names: by its path,
    /// or by its name as macOS or the Applications folder gives it, and no other app.
    #[test]
    fn the_app_to_bring_forward_is_the_one_named() {
        let finder = "/System/Library/CoreServices/Finder.app";
        assert!(is_named_app(finder, finder, "Finder"));
        assert!(is_named_app("Finder", finder, "Finder"));
        assert!(is_named_app("finder.app", finder, "Finder"));
        assert!(!is_named_app("/Applications/Safari.app", finder, "Finder"));
        assert!(!is_named_app("Find", finder, "Finder"));
        assert!(!is_named_app("", finder, "Finder"));
    }

    /// The flag is off in settings from before it, and left out of the file while off
    /// (older CTnext versions read such a file too).
    #[test]
    fn open_app_front_only_is_off_unless_set() {
        let old: Action = serde_json::from_str(r#"{"type":"OpenApp","name":"Finder"}"#).unwrap();
        assert_eq!(old, Action::OpenApp { name: "Finder".into(), front_only: false });
        assert!(!serde_json::to_string(&old).unwrap().contains("front_only"));
        let on = Action::OpenApp { name: "Finder".into(), front_only: true };
        assert_eq!(serde_json::from_str::<Action>(&serde_json::to_string(&on).unwrap()).unwrap(), on);
    }

    /// Try from CTnext's window sends a shortcut to the app that was in front before
    /// CTnext (where it means something), but leaves an action without keys alone, and
    /// an app the action needs (Final Cut Pro) comes first.
    #[test]
    fn try_sends_keys_to_the_app_that_was_in_front_before_ctnext() {
        let finder = FrontApp { name: "Finder".into(), path: String::new(), bundle: "com.apple.Finder".into() };
        let shortcut = Action::Shortcut { keys: "cmd+k".into() };
        assert_eq!(try_in(&shortcut, Some(&finder)).as_deref(), Some("com.apple.finder"));
        let open_then_keys = Action::Sequence { steps: vec![Action::OpenApp { name: "Finder".into(), front_only: false }, shortcut.clone()] };
        assert_eq!(try_in(&open_then_keys, Some(&finder)).as_deref(), Some("com.apple.finder"));
        assert_eq!(try_in(&Action::Mute, Some(&finder)), None);
        assert_eq!(try_in(&shortcut, None), None);
        let unknown = FrontApp { bundle: String::new(), ..finder.clone() };
        assert_eq!(try_in(&shortcut, Some(&unknown)), None);
        let fcp = Action::Sequence { steps: vec![shortcut, Action::FinalCutApply { what: "effect".into(), name: "x".into() }] };
        assert_eq!(try_in(&fcp, Some(&finder)).as_deref(), Some(FINAL_CUT_APP));
    }

    /// A sound output without a volume of its own is said in words, not as AppleScript's
    /// "missing value" error; another error is passed on as it is.
    #[test]
    fn a_sound_output_without_a_volume_is_said_in_words() {
        let missing = "70:71: execution error: Can’t make missing value into type number. (-1700)";
        assert!(!sound::problem(missing).contains("-1700"));
        assert!(sound::problem("some other error").contains("some other error"));
    }

    #[test]
    fn volume_steps_in_a_row_become_one_change() {
        use sound::{Op, merge};
        assert_eq!(
            merge(vec![Op::Step(2), Op::Step(2), Op::Step(-1), Op::Mute, Op::Step(2), Op::Set(40), Op::Step(1)]),
            vec![Op::Step(3), Op::Mute, Op::Step(2), Op::Set(40), Op::Step(1)]
        );
    }

    #[test]
    fn a_raycast_links_own_query_keeps_working_with_arguments() {
        let args: std::collections::BTreeMap<String, String> = [("q".to_string(), "x".to_string())].into();
        let with_query = raycast_url("raycast://extensions/a/b/c?launchType=background", &args);
        assert_eq!(with_query.matches('?').count(), 1, "{with_query}");
        assert!(with_query.contains("&arguments="));
        assert!(raycast_url("raycast://extensions/a/b/c", &args).contains("c?arguments="));
        assert_eq!(raycast_url("raycast://x?y=1", &Default::default()), "raycast://x?y=1");
    }

    #[test]
    fn apps_by_their_fixed_macos_name() {
        let app = |b: &str| FrontApp { name: "x".into(), path: String::new(), bundle: b.into() };
        assert!(app_matches("bundle:com.apple.FinalCut|Final Cut Pro", &app("com.apple.FinalCutTrial")));
        assert!(app_matches("bundle:com.blackmagic-design.davinciresolve|DaVinci Resolve", &app("com.blackmagic-design.DaVinciResolve")));
        assert!(app_matches("bundle:com.adobe.LightroomClassic|Lightroom Classic", &app("com.adobe.LightroomClassicCC7")));
        assert!(!app_matches("bundle:com.apple.Safari|Safari", &app("com.google.Chrome")));
        assert!(!app_matches("bundle:com.apple.Safari|Safari", &app("")));
        assert_eq!(crate::catalog::app_display("bundle:com.dxo.PhotoLab|DxO PhotoLab"), "DxO PhotoLab");
        assert!(crate::lightroom::is_classic("bundle:com.adobe.LightroomClassic|Lightroom Classic"));
    }

    #[test]
    fn two_profiles_are_for_the_same_app_however_it_is_written() {
        let bundle_at = |p: &str| match p {
            "/Applications/Google Chrome.app" => Some("com.google.Chrome".to_string()),
            "/Applications/Adobe Premiere Pro 2025/Adobe Premiere Pro 2025.app" => Some("com.adobe.PremierePro.25".to_string()),
            _ => None,
        };
        let chrome = "/Applications/Google Chrome.app";
        let premiere = crate::original_import::PREMIERE;
        // an imported profile and one set with "Use the active app"
        assert!(same_app("bundle:com.google.Chrome|Google Chrome", chrome, &bundle_at));
        assert!(same_app(chrome, "bundle:com.google.Chrome|Google Chrome", &bundle_at));
        assert!(same_app(premiere, "/Applications/Adobe Premiere Pro 2025/Adobe Premiere Pro 2025.app", &bundle_at));
        assert!(same_app("Google Chrome", chrome, &bundle_at));
        assert!(!same_app(premiere, chrome, &bundle_at));
        assert!(!same_app("bundle:com.google.Chrome|Google Chrome", "bundle:com.apple.Safari|Safari", &bundle_at));
        // "all apps" is no app
        assert!(!same_app("", "", &bundle_at));
        assert!(!same_app("", chrome, &bundle_at));
    }

    #[test]
    fn opening_an_app_that_is_not_there_fails() {
        let r = open_app_and_wait("CTnext test app that does not exist 7f3a", std::time::Duration::from_secs(10));
        assert!(r.is_err(), "{r:?}");
    }

    #[test]
    fn started_programs_are_counted_down_when_they_end_and_past_the_limit_none_starts() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        // (a count of its own: other tests start programs at the same time)
        static MINE: AtomicUsize = AtomicUsize::new(0);
        // a program that runs until the test lets it end (it waits for its input to
        // close): "while it runs" is then certain, not a race with a program that
        // ends at once
        let (input, close) = std::io::pipe().unwrap();
        let mut c = Command::new("cat");
        c.stdin(input).stdout(std::process::Stdio::null());
        let waiter = spawn_counted(c, &MINE).unwrap();
        assert_eq!(MINE.load(Ordering::SeqCst), 1, "counted while it runs");
        drop(close);
        waiter.unwrap().join().unwrap();
        assert_eq!(MINE.load(Ordering::SeqCst), 0, "counted down when it ended");
        MINE.store(MAX_STARTED, Ordering::SeqCst);
        assert!(spawn_counted(Command::new("true"), &MINE).is_err(), "one past the limit starts");
        assert_eq!(MINE.load(Ordering::SeqCst), MAX_STARTED, "a refused one is not counted");
    }

    /// A key two holders hold goes up for the Mac only when the last lets go; a let-go
    /// nobody counted is still sent (so nothing can stay stuck).
    #[test]
    fn a_held_key_goes_up_after_its_last_holder() {
        let i = 2; // shift
        assert!(count_holder(i, true), "the first holder presses it");
        assert!(!count_holder(i, true), "a second one: already down");
        assert!(!count_holder(i, false), "one let go: still held by the other");
        assert!(count_holder(i, false), "the last let go: up");
        assert!(count_holder(i, false), "an extra let-go is still sent");
        assert!(count_holder(i, true) && count_holder(i, false));
    }

    /// Long text goes in pieces macOS takes whole (20 UTF-16 units), with no character
    /// split (an emoji is two units) and nothing lost.
    #[test]
    fn long_text_is_typed_in_whole_pieces() {
        let t = "Een hele lange zin met 😀 emoji en é accenten, langer dan twintig tekens.";
        let pieces = text_pieces(t, 20);
        assert!(pieces.len() > 1);
        assert_eq!(pieces.concat(), t);
        assert!(pieces.iter().all(|p| p.encode_utf16().count() <= 20));
        assert!(text_pieces("", 20).is_empty());
    }

    #[test]
    fn a_shortcut_text_is_read_into_modifiers_and_a_key() {
        assert_eq!(parse_shortcut("cmd+shift+z"), (vec!["cmd".to_string(), "shift".into()], "z".into()));
        assert_eq!(parse_shortcut("Cmd + C"), (vec!["cmd".to_string()], "c".into()));
        // "cmd++" is the plus key
        assert_eq!(parse_shortcut("cmd++"), (vec!["cmd".to_string()], "=".into()));
        assert_eq!(parse_shortcut("space"), (vec![], "space".into()));
    }

    #[test]
    fn fn_turns_keys_into_their_fn_version() {
        assert_eq!(with_fn("left"), "home");
        assert_eq!(with_fn("right"), "end");
        assert_eq!(with_fn("up"), "pageup");
        assert_eq!(with_fn("down"), "pagedown");
        assert_eq!(with_fn("delete"), "forwarddelete");
        assert_eq!(with_fn("a"), "a");
    }

    #[test]
    fn stops_an_older_copy() {
        let dir = std::env::temp_dir().join(format!("ctnext-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // its own name: the test must never stop the CTnext you are using
        let fake = dir.join("ctnext-fake");
        let src = dir.join("fake.c");
        std::fs::write(&src, "#include <unistd.h>\nint main(){sleep(30);return 0;}\n").unwrap();
        if !Command::new("cc").arg(&src).arg("-o").arg(&fake).status().is_ok_and(|s| s.success()) {
            eprintln!("no C compiler; skipped");
            return;
        }
        // (spawning returns once the program runs under its own name: nothing to wait for)
        let mut child = Command::new(&fake).arg("30").spawn().unwrap();
        assert!(stop_instances_named(&["ctnext-fake"]) >= 1);
        let status = child.wait().unwrap();
        assert!(!status.success(), "old copy should have been stopped");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_front_app_output() {
        assert_eq!(first_quoted("\"cmux\" ASN:0x0-0x26026: (in front) \n bundleID=[ NULL ]"), Some("cmux".into()));
        assert_eq!(first_quoted("[ NULL ]  ASN:0x0 (in front)\n bundleID=[ NULL ]"), None);
        let line = "    bundle path=\"/Applications/cmux.app\"";
        assert_eq!(first_quoted(line), Some("/Applications/cmux.app".into()));
        let f = FrontApp { name: "cmux".into(), path: "/Applications/cmux.app".into(), ..Default::default() };
        assert!(app_matches("/Applications/cmux.app", &f));
        assert!(app_matches("cmux", &f));
        assert!(!app_matches("Safari", &f));
        println!("live front app: {:?}", front_app());
    }

    #[test]
    fn an_app_running_inside_the_chosen_app_counts_as_that_app() {
        // (an iPad app on a Mac: the chosen one is the wrapper, the running one is inside it under another name)
        let inside = FrontApp { name: "Dream".into(), path: "/Applications/CineDream.app/Wrapper/Dream.app".into(), ..Default::default() };
        assert!(app_matches("/Applications/CineDream.app", &inside));
        // not: another app whose path only starts with the same letters
        let other = FrontApp { name: "Dream".into(), path: "/Applications/CineDream.app2/Dream.app".into(), ..Default::default() };
        assert!(!app_matches("/Applications/CineDream.app", &other));
        let beside = FrontApp { name: "Dream".into(), path: "/Applications/Dream.app".into(), ..Default::default() };
        assert!(!app_matches("/Applications/CineDream.app", &beside));
    }
}
