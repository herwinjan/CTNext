//! "Meerdere acties": one runner per macro that does every step in the order given.
//!
//! - Console steps (pages, brightness) go to the console worker; the runner waits
//!   until it has done them. A console step that is not confirmed ends the macro, and
//!   the worker never does one late (after a stop, a profile change or its deadline).
//! - Computer steps run here. A step that starts a program (shell, script, link,
//!   app) only *starts* it: the next step does not wait for it to finish; put a
//!   "Wacht" step after it when that matters.
//! - Keys, typing and the mouse go only to the app they are meant for: the one in
//!   front when the macro began, or, after an "Open app" step that worked, that app
//!   (once it is seen in front). Nothing else changes where keys may go: a script,
//!   link or key combination that might bring up another app does not. When the app
//!   in front is another one, or can't be told, the macro stops; a failed
//!   "Open app" stops it too.
//! - A macro stops on "Stop alle macro's", when the console is unplugged, and when
//!   another profile comes up before the macro itself switched apps.

use crate::actions::FrontApp;
use crate::config::Action;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

/// At most this many macros run at the same time; more presses are refused.
pub const MAX_RUNNING: usize = 8;
static RUNNING: AtomicUsize = AtomicUsize::new(0);
/// Goes up to stop every running macro; each macro remembers the value it began with.
static STOP: AtomicU64 = AtomicU64::new(0);

/// Stops every running macro at its next step (or within 50 ms of a wait).
pub fn stop_all() {
    STOP.fetch_add(1, Ordering::SeqCst);
}

/// Tests that stop macros, or count on no stop happening, take turns (the stop
/// counter is shared by all tests running at once).
#[cfg(test)]
pub fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn stop_version() -> u64 {
    STOP.load(Ordering::SeqCst)
}

/// A place in the macro count, given back when the macro ends.
pub struct Slot(());

impl Slot {
    pub fn take() -> Option<Slot> {
        RUNNING.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < MAX_RUNNING).then_some(n + 1)).ok().map(|_| Slot(()))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Steps the console itself carries out.
pub fn is_console_step(a: &Action) -> bool {
    matches!(
        a,
        Action::NextPage
            | Action::PrevPage
            | Action::GotoPage { .. }
            | Action::GotoKnobPage { .. }
            | Action::GotoWheelPage { .. }
            | Action::WheelHome
            | Action::MainProfile
            | Action::GotoProfile { .. }
            | Action::Back
            | Action::Brightness { .. }
    )
}

/// Steps that go to the app in front (keys, typing, mouse).
fn needs_focus(a: &Action) -> bool {
    matches!(a, Action::Shortcut { .. } | Action::Text { .. } | Action::HoldKey { .. } | Action::Scroll { .. } | Action::Mouse { .. } | Action::MacFn { .. })
}

/// Every step in order, with nested "Meerdere acties" spelled out.
pub fn flatten(steps: &[Action]) -> Vec<Action> {
    const MAX: usize = crate::config::MAX_STEPS * 4;
    let mut out = Vec::new();
    // stops at MAX while spelling out: a settings file with macros of macros could
    // otherwise make it copy millions of steps before cutting them off
    fn add(a: &Action, out: &mut Vec<Action>) {
        if out.len() >= MAX {
            return;
        }
        match a {
            Action::Sequence { steps } => steps.iter().for_each(|s| add(s, out)),
            Action::None => {}
            other => out.push(other.clone()),
        }
    }
    steps.iter().for_each(|s| add(s, &mut out));
    out
}

/// What the runner needs from the world (the real one, or a test's).
pub trait World {
    /// Does a console step; false when the console worker did not do it.
    fn console(&mut self, a: &Action) -> bool;
    fn computer(&mut self, a: &Action) -> Result<(), String>;
    /// The app in front now, None when it can't be told.
    fn front(&mut self) -> Option<FrontApp>;
    /// The app that was in front when the macro was asked for (at the press, not when
    /// this runner began): the one its keys are meant for. None: not known.
    fn start_app(&mut self) -> Option<FrontApp>;
    fn cancelled(&mut self) -> bool;
    /// The macro opened another app itself: from now on a profile change is expected.
    fn left_app(&mut self);
    fn sleep(&mut self, d: Duration);
    fn log(&mut self, line: String);
}

/// How a macro ended.
#[derive(Debug, PartialEq)]
pub enum End {
    Done,
    Cancelled,
    /// Keys were due while another app (or no known app) was in front.
    OtherApp,
    /// The console did not do a console step.
    ConsoleFailed,
    /// "Open app" did not work.
    OpenFailed,
}

/// Where keys may go now.
enum Target {
    /// This app (known for sure).
    App(FrontApp),
    /// After "Open app": that app, once it is in front (waited for a moment).
    Next(String),
    /// Not known: keys are not sent.
    Unknown,
}

fn same_app(a: &FrontApp, b: &FrontApp) -> bool {
    if !a.path.is_empty() && !b.path.is_empty() { a.path == b.path } else { a.name == b.name }
}

/// How long "Open app" may take to come forward before its keys are given up.
const APP_WAIT: Duration = Duration::from_secs(2);
const BIT: Duration = Duration::from_millis(50);

/// The app in front, asked a few times when macOS can't say at once. Err(()) when
/// the macro was stopped meanwhile.
fn front_now(w: &mut dyn World) -> Result<Option<FrontApp>, ()> {
    for _ in 0..3 {
        if w.cancelled() {
            return Err(());
        }
        if let Some(f) = w.front() {
            return Ok(Some(f));
        }
        w.sleep(BIT);
    }
    if w.cancelled() { Err(()) } else { Ok(None) }
}

pub fn run(steps: &[Action], w: &mut dyn World) -> End {
    let steps = flatten(steps);
    let stopped = |w: &mut dyn World| {
        w.log(t!("Macro stopped").into());
        End::Cancelled
    };
    if w.cancelled() {
        return stopped(w);
    }
    let mut target = match w.start_app() {
        Some(f) => Target::App(f),
        None => Target::Unknown,
    };
    for step in &steps {
        if w.cancelled() {
            return stopped(w);
        }
        match step {
            Action::Wait { ms } => {
                // in small bits, so a stop is noticed straight away
                let mut left = Duration::from_millis((*ms).min(crate::config::MAX_WAIT_MS) as u64);
                while !left.is_zero() {
                    if w.cancelled() {
                        return stopped(w);
                    }
                    let bit = left.min(BIT);
                    w.sleep(bit);
                    left -= bit;
                }
            }
            Action::BackToApp => {
                // the app of the press, brought forward as "Open app" (front only) would:
                // the keys after it go there
                let Some(start) = w.start_app() else {
                    w.log(t!("Macro stopped: CTnext could not tell which app was in front").into());
                    return End::OtherApp;
                };
                let name = if start.path.is_empty() { start.name.clone() } else { start.path.clone() };
                let open = Action::OpenApp { name: name.clone(), front_only: true };
                if let Err(e) = w.computer(&open) {
                    w.log(t!("Macro stopped: {p0} did not work ({e})", p0 = step.describe(), e = e));
                    return End::OpenFailed;
                }
                target = Target::Next(name);
                w.left_app();
            }
            s if is_console_step(s) => {
                if !w.console(s) {
                    w.log(t!("Macro stopped: the console did not do \"{p0}\"", p0 = s.describe()));
                    return End::ConsoleFailed;
                }
            }
            s => {
                if needs_focus(s) {
                    // settle where the keys may go, or stop
                    let mut waited = Duration::ZERO;
                    let ok = loop {
                        let now = match front_now(w) {
                            Err(()) => return stopped(w),
                            Ok(None) => break Err(t!("CTnext could not tell which app is in front").to_string()),
                            Ok(Some(now)) => now,
                        };
                        match &target {
                            Target::App(a) if same_app(a, &now) => break Ok(()),
                            Target::App(a) => break Err(t!("another app came to the front ({p0} instead of {p1})", p0 = now.name, p1 = a.name)),
                            Target::Unknown => break Err(t!("CTnext could not tell which app was in front").to_string()),
                            Target::Next(name) if crate::actions::app_matches(name, &now) => {
                                target = Target::App(now);
                                break Ok(());
                            }
                            Target::Next(name) => {
                                if waited >= APP_WAIT {
                                    break Err(t!("{name} did not come to the front (put a Wait after opening it)", name = name));
                                }
                                if w.cancelled() {
                                    return stopped(w);
                                }
                                w.sleep(BIT);
                                waited += BIT;
                            }
                        }
                    };
                    if let Err(why) = ok {
                        w.log(t!("Macro stopped: {why}, so \"{p0}\" was not done", why = why, p0 = s.describe()));
                        return End::OtherApp;
                    }
                }
                // a stop asked for while finding the app wins over the key
                if w.cancelled() {
                    return stopped(w);
                }
                let result = w.computer(s);
                match (s, result) {
                    // only an app that was really opened may get the keys from now on
                    (Action::OpenApp { name, .. }, Ok(())) => {
                        target = Target::Next(name.clone());
                        w.left_app();
                    }
                    (Action::OpenApp { .. }, Err(e)) => {
                        w.log(t!("Macro stopped: {p0} did not work ({e})", p0 = s.describe(), e = e));
                        return End::OpenFailed;
                    }
                    (_, Err(e)) => w.log(t!("Action failed ({p0}): {e}", p0 = s.describe(), e = e)),
                    _ => {}
                }
            }
        }
    }
    End::Done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        did: Vec<String>,
        /// the app in front per 100 ms that passed (None: can't be told)
        front: Vec<Option<&'static str>>,
        cancel_after: Option<usize>,
        console_fails: bool,
        /// steps whose action fails
        fails: Vec<&'static str>,
        /// stop asked once the clock passed this
        cancel_at: Option<Duration>,
        /// the app in front at the press, when it differs from the list's first
        start: Option<Option<&'static str>>,
        clock: Duration,
        left: bool,
    }
    impl World for Fake {
        fn console(&mut self, a: &Action) -> bool {
            if self.console_fails {
                return false;
            }
            self.did.push(format!("console {}", a.describe()));
            true
        }
        fn computer(&mut self, a: &Action) -> Result<(), String> {
            if self.fails.iter().any(|f| a.describe().contains(f)) {
                return Err("mislukt".into());
            }
            self.did.push(a.describe());
            Ok(())
        }
        fn front(&mut self) -> Option<FrontApp> {
            let i = ((self.clock.as_millis() / 100) as usize).min(self.front.len().saturating_sub(1));
            self.front.get(i).copied().flatten().map(|n| FrontApp { name: n.to_string(), path: String::new(), ..Default::default() })
        }
        fn start_app(&mut self) -> Option<FrontApp> {
            match self.start {
                Some(s) => s.map(|n| FrontApp { name: n.to_string(), path: String::new(), ..Default::default() }),
                None => self.front.first().copied().flatten().map(|n| FrontApp { name: n.to_string(), path: String::new(), ..Default::default() }),
            }
        }
        fn cancelled(&mut self) -> bool {
            self.cancel_after.is_some_and(|n| self.did.len() >= n) || self.cancel_at.is_some_and(|t| self.clock >= t)
        }
        fn left_app(&mut self) {
            self.left = true;
        }
        fn sleep(&mut self, d: Duration) {
            self.clock += d;
        }
        fn log(&mut self, line: String) {
            self.did.push(format!("log {line}"));
        }
    }

    fn key(k: &str) -> Action {
        Action::Shortcut { keys: k.into() }
    }
    fn did_key(w: &Fake, k: &str) -> bool {
        w.did.iter().any(|d| *d == format!("Key {k}"))
    }

    #[test]
    fn steps_run_in_the_order_given_also_around_waits_and_pages() {
        let mut w = Fake { front: vec![Some("Notes")], ..Default::default() };
        let steps = [
            key("cmd+c"),
            Action::Wait { ms: 300 },
            Action::GotoPage { page: 1 },
            Action::Sequence { steps: vec![key("cmd+v"), Action::Mute] },
            Action::Brightness { step: 1 },
        ];
        assert_eq!(run(&steps, &mut w), End::Done);
        assert_eq!(w.did, ["Key cmd+c", "console Page 2", "Key cmd+v", "Sound on/off", "console Brightness +1"]);
        assert_eq!(w.clock, Duration::from_millis(300));
    }

    #[test]
    fn keys_after_a_wait_never_go_to_another_app() {
        let mut w = Fake { front: vec![Some("Lightroom"), Some("Finder")], ..Default::default() };
        let steps = [key("p"), Action::Wait { ms: 500 }, key("delete"), Action::Text { text: "x".into() }];
        assert_eq!(run(&steps, &mut w), End::OtherApp);
        assert!(did_key(&w, "p") && !did_key(&w, "delete"));
    }

    #[test]
    fn a_later_app_switch_does_not_free_the_keys_before_it() {
        // Wait → Delete → Open Safari, while Finder came forward during the wait
        let mut w = Fake { front: vec![Some("Lightroom"), Some("Finder")], ..Default::default() };
        let steps = [Action::Wait { ms: 500 }, key("delete"), Action::OpenApp { name: "Safari".into(), front_only: false }];
        assert_eq!(run(&steps, &mut w), End::OtherApp);
        assert!(!did_key(&w, "delete"));
        // and changing the console's profile frees nothing either
        let mut w = Fake { front: vec![Some("Lightroom"), Some("Finder")], ..Default::default() };
        let steps = [Action::Wait { ms: 500 }, key("delete"), Action::MainProfile];
        assert_eq!(run(&steps, &mut w), End::OtherApp);
        assert!(!did_key(&w, "delete") && !w.left);
    }

    #[test]
    fn an_unknown_app_in_front_gets_no_keys() {
        // not known at the start
        let mut w = Fake { front: vec![None], ..Default::default() };
        assert_eq!(run(&[key("delete")], &mut w), End::OtherApp);
        assert!(!did_key(&w, "delete"));
        // known at the start, not after the wait
        let mut w = Fake { front: vec![Some("Notes"), None], ..Default::default() };
        assert_eq!(run(&[key("a"), Action::Wait { ms: 500 }, key("b")], &mut w), End::OtherApp);
        assert!(did_key(&w, "a") && !did_key(&w, "b"));
        // can't be told for a moment only: asked again, then fine
        let mut w = Fake { front: vec![None, Some("Notes")], start: Some(Some("Notes")), ..Default::default() };
        w.clock = Duration::from_millis(60);
        assert_eq!(run(&[key("a")], &mut w), End::Done);
    }

    #[test]
    fn a_macro_that_opens_an_app_types_in_that_app_only() {
        let mut w = Fake { front: vec![Some("Finder"), Some("Safari")], ..Default::default() };
        let steps = [Action::OpenApp { name: "Safari".into(), front_only: false }, Action::Wait { ms: 500 }, key("cmd+t")];
        assert_eq!(run(&steps, &mut w), End::Done);
        assert!(did_key(&w, "cmd+t") && w.left);
        // the opened app never comes forward: no keys into the old one
        let mut w = Fake { front: vec![Some("Finder")], ..Default::default() };
        assert_eq!(run(&[Action::OpenApp { name: "Safari".into(), front_only: false }, key("cmd+t")], &mut w), End::OtherApp);
        assert!(!did_key(&w, "cmd+t"));
        // after Safari came forward, the keys stay with Safari
        let mut w = Fake { front: vec![Some("Finder"), Some("Safari"), Some("Safari"), Some("Mail")], ..Default::default() };
        let steps = [Action::OpenApp { name: "Safari".into(), front_only: false }, Action::Wait { ms: 100 }, key("a"), Action::Wait { ms: 300 }, key("b")];
        assert_eq!(run(&steps, &mut w), End::OtherApp);
        assert!(did_key(&w, "a") && !did_key(&w, "b"));
    }

    #[test]
    fn back_to_the_app_of_the_press_gives_it_the_keys_after_it() {
        // Notes in front at the press; Teams comes forward, gets its key; Notes comes back
        let mut w = Fake { front: vec![Some("Notes"), Some("Teams"), Some("Notes")], ..Default::default() };
        let steps = [
            Action::OpenApp { name: "Teams".into(), front_only: true },
            Action::Wait { ms: 100 },
            key("cmd+shift+m"),
            Action::BackToApp,
            Action::Wait { ms: 100 },
            key("cmd+s"),
        ];
        assert_eq!(run(&steps, &mut w), End::Done);
        assert!(did_key(&w, "cmd+shift+m") && did_key(&w, "cmd+s"));
        assert!(w.did.iter().any(|d| d == "Open Notes"), "{:?}", w.did);
        // Notes never comes back: its key goes nowhere else
        let mut w = Fake { front: vec![Some("Teams")], start: Some(Some("Notes")), ..Default::default() };
        let steps = [Action::OpenApp { name: "Teams".into(), front_only: true }, Action::BackToApp, key("cmd+s")];
        assert_eq!(run(&steps, &mut w), End::OtherApp);
        assert!(!did_key(&w, "cmd+s"));
        // the app of the press not known: nothing is brought forward
        let mut w = Fake { front: vec![None], ..Default::default() };
        assert_eq!(run(&[Action::BackToApp], &mut w), End::OtherApp);
        assert!(!w.did.iter().any(|d| d.starts_with("Open")));
    }

    #[test]
    fn a_script_or_link_never_frees_the_keys() {
        // Shell → Wait → Delete, Finder came forward during the wait
        for first in [
            Action::Shell { command: "true".into() },
            Action::OpenUrl { url: "https://x".into() },
            Action::System { function: "mission_control".into() },
            key("cmd+tab"),
        ] {
            let mut w = Fake { front: vec![Some("Lightroom"), Some("Finder")], ..Default::default() };
            assert_eq!(run(&[first.clone(), Action::Wait { ms: 500 }, key("delete")], &mut w), End::OtherApp, "{first:?}");
            assert!(!did_key(&w, "delete") && !w.left);
        }
        // and a failing one neither
        let mut w = Fake { front: vec![Some("Lightroom"), Some("Finder")], fails: vec!["$ false"], ..Default::default() };
        assert_eq!(run(&[Action::Shell { command: "false".into() }, Action::Wait { ms: 500 }, key("delete")], &mut w), End::OtherApp);
        assert!(!did_key(&w, "delete") && !w.left);
    }

    #[test]
    fn keys_go_to_the_app_of_the_press_not_of_the_start() {
        // pressed in Lightroom; by the time the runner began, Finder was in front
        let mut w = Fake { front: vec![Some("Finder")], start: Some(Some("Lightroom")), ..Default::default() };
        assert_eq!(run(&[key("delete")], &mut w), End::OtherApp);
        assert!(!did_key(&w, "delete"));
        // not known at the press: no keys either
        let mut w = Fake { front: vec![Some("Finder")], start: Some(None), ..Default::default() };
        assert_eq!(run(&[key("delete")], &mut w), End::OtherApp);
    }

    #[test]
    fn a_failed_open_app_ends_the_macro() {
        let mut w = Fake { front: vec![Some("Finder")], fails: vec!["Open"], ..Default::default() };
        assert_eq!(run(&[Action::OpenApp { name: "Safari".into(), front_only: false }, key("cmd+t")], &mut w), End::OpenFailed);
        assert!(!did_key(&w, "cmd+t") && !w.left);
    }

    #[test]
    fn a_stop_while_finding_the_app_lets_no_key_through() {
        // the app can't be told for a moment; meanwhile the stop comes; then it can
        let mut w = Fake { front: vec![Some("Notes"), None, Some("Notes")], cancel_at: Some(Duration::from_millis(150)), ..Default::default() };
        w.clock = Duration::from_millis(0);
        let steps = [Action::Wait { ms: 100 }, key("a")];
        assert_eq!(run(&steps, &mut w), End::Cancelled);
        assert!(!did_key(&w, "a"));
    }

    #[test]
    fn a_stop_ends_the_macro_even_during_a_wait() {
        let mut w = Fake { front: vec![Some("Notes")], cancel_after: Some(1), ..Default::default() };
        let steps = [key("a"), Action::Wait { ms: 10_000 }, key("b")];
        assert_eq!(run(&steps, &mut w), End::Cancelled);
        assert!(w.clock < Duration::from_millis(100));
        assert!(!did_key(&w, "b"));
    }

    #[test]
    fn a_console_step_that_is_not_done_ends_the_macro() {
        let mut w = Fake { front: vec![Some("Notes")], console_fails: true, ..Default::default() };
        assert_eq!(run(&[Action::GotoPage { page: 1 }, key("a")], &mut w), End::ConsoleFailed);
        assert!(!did_key(&w, "a"));
    }

    #[test]
    fn no_more_than_the_limit_at_once() {
        let slots: Vec<Slot> = std::iter::from_fn(Slot::take).take(MAX_RUNNING + 2).collect();
        assert!(slots.len() <= MAX_RUNNING);
        drop(slots);
        assert!(Slot::take().is_some());
    }
}
