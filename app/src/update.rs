//! Is there a newer CTnext? At the start and once a day CTnext asks GitHub for the
//! number of the latest release. Only that question goes out: nothing of the settings or
//! of the person. Nothing is fetched or installed: the window and the menu say that there
//! is a newer one, and lead to the page to download it from.

use crate::util::LockExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The page a person downloads CTnext from. Fixed here, never taken from an answer:
/// an answer from outside must not decide which page CTnext opens.
const PAGE: &str = "https://github.com/herwinjan/CTNext/releases/latest";
const HOST: &str = "api.github.com";
const QUESTION: &str = "/repos/herwinjan/CTNext/releases/latest";
/// The largest answer taken (the release's text is in it).
const LIMIT: usize = 500_000;
const DAY: Duration = Duration::from_secs(24 * 3600);
/// After a question that got no answer (no network, say).
const AGAIN: Duration = Duration::from_secs(3600);

/// "0.43.0" or "v0.43.0" as numbers; None for anything else.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let v = version.strip_prefix('v').unwrap_or(version);
    // (digits and dots only: "+1" is a number to Rust, not to us)
    if v.len() > 20 || !v.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let mut parts = v.split('.');
    let out = [parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?];
    parts.next().is_none().then_some(out)
}

/// The version GitHub's answer names, when it is newer than `current` and no test
/// version. None for an answer that cannot be read.
pub fn newer(answer: &[u8], current: &str) -> Option<String> {
    let latest = latest(answer)?;
    (latest > numbers(current)?).then(|| format!("{}.{}.{}", latest[0], latest[1], latest[2]))
}

/// The version GitHub's answer names (None for a test version, and when it cannot be read).
fn latest(answer: &[u8]) -> Option<[u32; 3]> {
    let v: serde_json::Value = serde_json::from_slice(answer).ok()?;
    if v["prerelease"].as_bool() == Some(true) || v["draft"].as_bool() == Some(true) {
        return None;
    }
    numbers(v["tag_name"].as_str()?)
}

fn ask() -> Result<Vec<u8>, String> {
    let server = ctnext_plugin_kit::http::Server { host: HOST.into(), port: 443, base: String::new(), tls: true };
    let answer = ctnext_plugin_kit::http::request(&server, "GET", QUESTION, None, None, LIMIT)?;
    if answer.status != 200 {
        return Err(format!("status {}", answer.status));
    }
    Ok(answer.body)
}

/// `ctnext --update-check`: one question to GitHub, and what CTnext makes of the answer.
pub fn check() -> String {
    let current = env!("CARGO_PKG_VERSION");
    let body = match ask() {
        Ok(body) => body,
        Err(e) => return format!("This is CTnext {current}. GitHub gave no answer: {e}\n"),
    };
    let Some(latest) = latest(&body) else { return format!("This is CTnext {current}. GitHub's answer names no version ({} bytes)\n", body.len()) };
    let said = if newer(&body, current).is_some() { "CTnext would say so" } else { "nothing newer, CTnext says nothing" };
    format!("This is CTnext {current}. The newest on GitHub: {}.{}.{} ({said})\n", latest[0], latest[1], latest[2])
}

/// Opens the page with the newest version in the browser.
pub fn open_page() {
    let _ = std::process::Command::new("open").arg(PAGE).spawn();
}

/// The looking itself, on a thread of its own (a question to the network can take long).
pub struct Watch {
    found: Arc<Mutex<Option<String>>>,
    on: Arc<AtomicBool>,
    /// Ask now, not at the next day: at the start, and when looking is switched on.
    now: Arc<AtomicBool>,
    thread: Option<std::thread::Thread>,
}

impl Watch {
    /// `wake` is called when a newer version was found (to draw the window again).
    pub fn start(on: bool, wake: impl Fn() + Send + 'static) -> Watch {
        let found = Arc::new(Mutex::new(None));
        let on = Arc::new(AtomicBool::new(on));
        let now = Arc::new(AtomicBool::new(true));
        let (found2, on2, now2) = (found.clone(), on.clone(), now.clone());
        let thread = std::thread::Builder::new().name("update".into()).spawn(move || {
            let mut next = Instant::now();
            loop {
                // (a parked thread may wake by itself: the clock decides, not the waking)
                if on2.load(Ordering::Relaxed) && (now2.swap(false, Ordering::Relaxed) || Instant::now() >= next) {
                    let answer = ask();
                    next = Instant::now() + if answer.is_ok() { DAY } else { AGAIN };
                    if let Ok(body) = answer {
                        let version = newer(&body, env!("CARGO_PKG_VERSION"));
                        let mut found = found2.lk();
                        if *found != version {
                            *found = version;
                            drop(found);
                            wake();
                        }
                    }
                }
                std::thread::park_timeout(next.saturating_duration_since(Instant::now()).clamp(Duration::from_secs(60), DAY));
            }
        });
        Watch { found, on, now, thread: thread.ok().map(|t| t.thread().clone()) }
    }

    /// The setting "look for a new version" changed.
    pub fn set_on(&self, on: bool) {
        if self.on.swap(on, Ordering::Relaxed) != on && on {
            self.now.store(true, Ordering::Relaxed);
            if let Some(t) = &self.thread {
                t.unpark();
            }
        }
    }

    /// The newer version that is out, if one was found (none while looking is off).
    pub fn found(&self) -> Option<String> {
        if !self.on.load(Ordering::Relaxed) {
            return None;
        }
        self.found.lk().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn only_a_higher_number_of_a_real_release_is_a_newer_version() {
        let answer = |tag: &str| format!(r#"{{"tag_name":"{tag}","prerelease":false,"draft":false,"body":"text"}}"#).into_bytes();
        assert_eq!(newer(&answer("v0.44.0"), "0.43.0").as_deref(), Some("0.44.0"));
        // numbers, not text: 0.100.0 is after 0.43.0, 0.9.0 is before it
        assert_eq!(newer(&answer("v0.100.0"), "0.43.0").as_deref(), Some("0.100.0"));
        assert_eq!(newer(&answer("0.43.1"), "0.43.0").as_deref(), Some("0.43.1"));
        for same_or_older in ["v0.43.0", "v0.42.11", "v0.9.0"] {
            assert_eq!(newer(&answer(same_or_older), "0.43.0"), None, "{same_or_older}");
        }
        // a test version is not offered
        assert_eq!(newer(br#"{"tag_name":"v0.44.0","prerelease":true}"#, "0.43.0"), None);
        // what is no version number is no version
        for odd in ["", "v", "latest", "0.44", "0.44.0.1", "0.44.0-beta", "+1.2.3", "1.2.99999999999", "v0.44.0\\n"] {
            assert_eq!(newer(&answer(odd), "0.43.0"), None, "{odd:?}");
        }
    }

    /// The answer comes from the network: a damaged, cut-off or huge one gives no
    /// version, never a crash or a hang (rule 18).
    #[test]
    fn a_damaged_answer_is_survived() {
        crate::util::hostile::must_finish("update", || {
            let good = br#"{"tag_name":"v0.44.0","prerelease":false,"draft":false,"assets":[{"name":"a","size":1}]}"#;
            for bytes in crate::util::hostile::variants(good) {
                let _ = newer(&bytes, "0.43.0");
            }
            assert_eq!(newer(b"", "0.43.0"), None);
            assert_eq!(newer(br#"{"tag_name":7}"#, "0.43.0"), None);
            assert_eq!(newer(br#"["v9.9.9"]"#, "0.43.0"), None);
        });
    }
}
