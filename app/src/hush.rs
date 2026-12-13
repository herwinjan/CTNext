//! "Pause and resume": a press pauses what plays now and remembers it; the next press
//! plays exactly that again, and nothing that was not playing (someone talks to you,
//! you press once; done talking, once more).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// The players asked by name whether they play (AppleScript), and played again by name.
pub const SCRIPTED: [&str; 2] = ["Music", "Spotify"];

/// What the Mac and its plug-ins can be asked and told.
pub trait Players {
    /// The programs sending sound now (bundle ids).
    fn sounding(&mut self) -> Vec<String>;
    /// Which of `SCRIPTED` play now.
    fn scripted_playing(&mut self) -> Vec<String>;
    /// Pause and play for the app macOS says plays now (YouTube in Chrome, say).
    fn pause_now_playing(&mut self);
    fn play_now_playing(&mut self);
    fn pause_app(&mut self, app: &str);
    fn play_app(&mut self, app: &str);
    /// Tells the plug-ins that take part to pause what plays (and remember it), or to
    /// play again what they paused.
    fn tell_plugins(&mut self, hush: bool);
}

/// What was paused by the first press.
#[derive(Debug, Default, PartialEq)]
struct Held {
    /// Something else than the scripted players made sound: the app macOS says plays.
    other: bool,
    /// The scripted players that played.
    apps: Vec<String>,
}

static HELD: Mutex<Option<Held>> = Mutex::new(None);
/// The plug-in settings of the page the press came from (which B&O device, which
/// player): set by the console's worker as it asks for the press.
static PAGE: Mutex<BTreeMap<String, BTreeMap<String, String>>> = Mutex::new(BTreeMap::new());

pub fn set_page(page: BTreeMap<String, BTreeMap<String, String>>) {
    *PAGE.lock().unwrap_or_else(|e| e.into_inner()) = page;
}

/// See `set_page`.
pub fn page() -> BTreeMap<String, BTreeMap<String, String>> {
    PAGE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether something is paused by "Pause and resume" now (its button's lamp lights).
pub fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// A press: pauses what plays and remembers it, or plays again what the press before
/// paused. Returns whether things are paused now.
pub fn toggle(p: &mut impl Players) -> bool {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let now = match held.take() {
        Some(h) => {
            resume(p, &h);
            false
        }
        None => {
            *held = Some(pause(p));
            true
        }
    };
    ACTIVE.store(now, Ordering::SeqCst);
    now
}

fn pause(p: &mut impl Players) -> Held {
    let apps = p.scripted_playing();
    let other = p.sounding().iter().any(|b| counts(b));
    if other {
        p.pause_now_playing();
    }
    for a in &apps {
        p.pause_app(a);
    }
    p.tell_plugins(true);
    Held { other, apps }
}

fn resume(p: &mut impl Players, h: &Held) {
    if h.other {
        p.play_now_playing();
    }
    for a in &h.apps {
        p.play_app(a);
    }
    p.tell_plugins(false);
}

/// Whether a program making sound is a player (not the scripted ones, asked apart, and
/// not a part of macOS that keeps its sound open, such as the call service).
fn counts(bundle: &str) -> bool {
    const APPLE_PLAYERS: [&str; 5] = ["com.apple.Safari", "com.apple.WebKit", "com.apple.TV", "com.apple.podcasts", "com.apple.QuickTimePlayerX"];
    if bundle == "com.apple.Music" || bundle.starts_with("com.spotify.client") {
        return false;
    }
    if bundle.starts_with("com.apple.") {
        return APPLE_PLAYERS.iter().any(|a| bundle.starts_with(a));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Mac made up for the test: what sounds and plays, and what it was told.
    #[derive(Default)]
    struct Fake {
        sounding: Vec<String>,
        playing: Vec<String>,
        told: Vec<String>,
    }

    impl Players for Fake {
        fn sounding(&mut self) -> Vec<String> {
            self.sounding.clone()
        }
        fn scripted_playing(&mut self) -> Vec<String> {
            self.playing.clone()
        }
        fn pause_now_playing(&mut self) {
            self.told.push("pause now playing".into());
        }
        fn play_now_playing(&mut self) {
            self.told.push("play now playing".into());
        }
        fn pause_app(&mut self, app: &str) {
            self.told.push(format!("pause {app}"));
        }
        fn play_app(&mut self, app: &str) {
            self.told.push(format!("play {app}"));
        }
        fn tell_plugins(&mut self, hush: bool) {
            self.told.push(format!("plug-ins {hush}"));
        }
    }

    /// The first press pauses what plays; the second plays exactly that again and
    /// starts nothing that was not playing. (One test: the memory is shared.)
    #[test]
    fn a_second_press_plays_again_only_what_the_first_paused() {
        // YouTube in Chrome plays, Spotify is open but paused; the call service keeps sound open
        let mut mac = Fake { sounding: vec!["com.apple.avconferenced".into(), "com.google.Chrome.helper".into()], ..Default::default() };
        assert!(toggle(&mut mac), "paused");
        assert!(active());
        assert_eq!(mac.told, ["pause now playing", "plug-ins true"]);
        mac.told.clear();
        mac.sounding.clear();
        assert!(!toggle(&mut mac), "playing again");
        assert!(!active());
        assert_eq!(mac.told, ["play now playing", "plug-ins false"]);

        // only Music plays (the call service sounds, but is no player): Music alone again
        let mut mac = Fake { sounding: vec!["com.apple.avconferenced".into(), "com.apple.Music".into()], playing: vec!["Music".into()], ..Default::default() };
        toggle(&mut mac);
        assert_eq!(mac.told, ["pause Music", "plug-ins true"]);
        mac.told.clear();
        toggle(&mut mac);
        assert_eq!(mac.told, ["play Music", "plug-ins false"], "nothing else is started");
    }
}
