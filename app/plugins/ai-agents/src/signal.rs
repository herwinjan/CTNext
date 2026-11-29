//! One signal of an agent ("done", "waits for you"): made from what the agent's hook
//! gets, left as a small file in the plug-in's inbox, and read there by the plug-in.
//!
//! The hook side runs outside CTnext's sandbox, started by the agent: it must be quick,
//! quiet, and never in the agent's way (it always ends well, whatever it was given).

use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The agents a signal can come from.
pub const AGENTS: [&str; 2] = ["claude", "codex"];
/// The most read of what a hook gets (a tool's whole output can be in it).
const MAX_HOOK: u64 = 32 * 1024 * 1024;
/// The largest signal file taken, and the most files waiting in the inbox: with more,
/// new signals are left out (CTnext is not running, nobody reads them).
pub const MAX_FILE: u64 = 8 * 1024;
const MAX_WAITING: usize = 500;

/// What the hook is given, as far as it is used: the rest is skipped while reading,
/// not kept.
#[derive(Deserialize, Default)]
struct Hook {
    #[serde(default)]
    session_id: Value,
    #[serde(default)]
    cwd: Value,
    #[serde(default)]
    hook_event_name: Value,
    #[serde(default)]
    notification_type: Value,
    #[serde(default)]
    agent_id: Value,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Signal {
    pub agent: String,
    /// The hook's event: "Stop", "PermissionRequest"…
    pub event: String,
    pub session: String,
    /// The folder the agent works in.
    pub cwd: String,
    /// Of a notification: what kind.
    pub kind: String,
    /// From a helper agent inside a session, not the session itself.
    pub sub: bool,
    /// When (seconds since 1970), to tell an old signal from a new one.
    pub at: u64,
}

/// A text of at most `max` characters, without control characters.
fn text(v: &Value, max: usize) -> String {
    v.as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(max).collect()
}

fn word(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Signal {
    /// From what an agent's hook gets on its input. None: not something to signal.
    pub fn from_hook(agent: &str, input: impl Read, at: u64) -> Option<Signal> {
        if !AGENTS.contains(&agent) {
            return None;
        }
        let hook: Hook = serde_json::from_reader(input.take(MAX_HOOK)).ok()?;
        let s = Signal {
            agent: agent.to_string(),
            event: text(&hook.hook_event_name, 40),
            session: text(&hook.session_id, 100),
            cwd: text(&hook.cwd, 1024),
            kind: text(&hook.notification_type, 40),
            sub: !text(&hook.agent_id, 1).is_empty(),
            at,
        };
        s.valid().then_some(s)
    }

    fn valid(&self) -> bool {
        AGENTS.contains(&self.agent.as_str()) && word(&self.event) && !self.session.is_empty() && (self.kind.is_empty() || word(&self.kind))
    }

    pub fn to_line(&self) -> String {
        json!({ "agent": self.agent, "event": self.event, "session": self.session, "cwd": self.cwd, "kind": self.kind, "sub": self.sub, "at": self.at })
            .to_string()
    }

    /// From a file of the inbox (anything on this Mac could have put it there: checked
    /// and cut again).
    pub fn from_line(line: &str) -> Option<Signal> {
        let v: Value = serde_json::from_str(line).ok()?;
        let s = Signal {
            agent: text(&v["agent"], 20),
            event: text(&v["event"], 40),
            session: text(&v["session"], 100),
            cwd: text(&v["cwd"], 1024),
            kind: text(&v["kind"], 40),
            sub: v["sub"].as_bool().unwrap_or(false),
            at: v["at"].as_u64().unwrap_or(0),
        };
        s.valid().then_some(s)
    }

    /// The name of the folder the agent works in.
    pub fn project(&self) -> String {
        Path::new(&self.cwd).file_name().map(|n| n.to_string_lossy().chars().take(24).collect()).unwrap_or_default()
    }
}

/// The plug-in's inbox, seen from an agent's hook (the plug-in itself has its data
/// folder as home: `plugin_inbox`).
fn hook_inbox() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    Some(PathBuf::from(home).join("Library/Application Support/CTnext/plugin-data/ai-agents/inbox"))
}

/// Leaves a signal in the inbox: written whole under another name first, so the plug-in
/// never reads half a file. Nothing happens when there is no inbox (the plug-in never
/// ran) or it is full.
pub fn leave(inbox: &Path, s: &Signal) -> std::io::Result<()> {
    if std::fs::read_dir(inbox)?.take(MAX_WAITING + 1).count() > MAX_WAITING {
        return Ok(());
    }
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let pid = std::process::id();
    let tmp = inbox.join(format!(".tmp-{nanos:020}-{pid}"));
    std::fs::write(&tmp, s.to_line())?;
    let done = std::fs::rename(&tmp, inbox.join(format!("{nanos:020}-{pid}.json")));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Takes the signals waiting in the inbox, oldest first, and removes their files. A
/// file that is too large, unreadable or not a signal is removed too.
pub fn take(inbox: &Path) -> Vec<Signal> {
    let Ok(entries) = std::fs::read_dir(inbox) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries.flatten().take(MAX_WAITING * 2).map(|e| e.path()).collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !name.ends_with(".json") {
            // a file being written; one left behind long ago is tidied up
            let old = f.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age > Duration::from_secs(60));
            if old {
                let _ = std::fs::remove_file(&f);
            }
            continue;
        }
        // a plain file of a signal's size only (no link, no folder, no pipe)
        let plain = f.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
        if plain
            && let Ok(text) = std::fs::read_to_string(&f)
            && let Some(s) = Signal::from_line(&text)
        {
            out.push(s);
        }
        if std::fs::remove_file(&f).is_err() {
            // (a folder by that name)
            let _ = std::fs::remove_dir(&f);
        }
    }
    out
}

/// The hook: `ai-agents signal <agent>`, with the agent's hook input on stdin.
pub fn run(agent: &str) {
    let signal = Signal::from_hook(agent, std::io::stdin().lock(), now());
    if let (Some(s), Some(inbox)) = (&signal, hook_inbox()) {
        let _ = leave(&inbox, s);
    }
    // an agent may expect an answer when its turn ends: an empty one decides nothing
    if signal.is_some_and(|s| s.event == "Stop") {
        println!("{{}}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ctnext-ai-agents-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const STOP: &str = r#"{"session_id":"abc","cwd":"/Users/x/devel/My Project","hook_event_name":"Stop","last_assistant_message":"done"}"#;

    #[test]
    fn a_signal_left_by_the_hook_is_the_one_the_plugin_takes() {
        let inbox = temp("roundtrip");
        let s = Signal::from_hook("claude", STOP.as_bytes(), 100).unwrap();
        assert_eq!((s.event.as_str(), s.project().as_str(), s.sub), ("Stop", "My Project", false));
        leave(&inbox, &s).unwrap();
        assert_eq!(take(&inbox), vec![s]);
        assert!(take(&inbox).is_empty(), "taken once");
        let _ = std::fs::remove_dir_all(&inbox);
    }

    #[test]
    fn a_helper_agent_inside_a_session_is_told_apart() {
        let s = Signal::from_hook("claude", STOP.replace("\"abc\"", "\"abc\",\"agent_id\":\"sub-1\"").as_bytes(), 0).unwrap();
        assert!(s.sub);
    }

    #[test]
    fn the_hook_does_nothing_without_an_inbox() {
        let gone = temp("gone").join("no-inbox");
        let s = Signal::from_hook("codex", STOP.as_bytes(), 0).unwrap();
        assert!(leave(&gone, &s).is_err());
        assert!(!gone.exists(), "not made by the hook");
    }

    #[test]
    fn a_full_inbox_takes_no_more() {
        let inbox = temp("full");
        for i in 0..=MAX_WAITING {
            std::fs::write(inbox.join(format!("x{i}")), "").unwrap();
        }
        let before = std::fs::read_dir(&inbox).unwrap().count();
        leave(&inbox, &Signal::from_hook("claude", STOP.as_bytes(), 0).unwrap()).unwrap();
        assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), before);
        let _ = std::fs::remove_dir_all(&inbox);
    }

    /// Damaged, cut-off and oversized input: no signal, never a crash or a hang.
    #[test]
    fn damaged_hook_input_and_inbox_files_are_survived() {
        for cut in 0..STOP.len() {
            let _ = Signal::from_hook("claude", &STOP.as_bytes()[..cut], 0);
            let _ = Signal::from_line(&STOP[..cut]);
        }
        for bad in [
            r#"{"session_id":["a"],"hook_event_name":{"x":1},"cwd":7}"#,
            r#"{"session_id":"a","hook_event_name":"Stop\n; rm"}"#,
            r#"{"session_id":"","hook_event_name":"Stop"}"#,
            "[]",
            "\u{0}\u{0}",
        ] {
            assert!(Signal::from_hook("claude", bad.as_bytes(), 0).is_none(), "{bad}");
        }
        assert!(Signal::from_hook("someone-else", STOP.as_bytes(), 0).is_none());
        let deep = "[".repeat(100_000);
        assert!(Signal::from_hook("claude", deep.as_bytes(), 0).is_none());
        // long values are cut, not refused
        let long = STOP.replace("abc", &"a".repeat(5000));
        assert!(Signal::from_hook("claude", long.as_bytes(), 0).unwrap().session.len() <= 100);

        let inbox = temp("hostile");
        std::fs::write(inbox.join("1.json"), "x".repeat(MAX_FILE as usize + 1)).unwrap();
        std::fs::write(inbox.join("2.json"), "{not json").unwrap();
        std::fs::write(inbox.join("3.json"), r#"{"agent":"root","event":"Stop","session":"s"}"#).unwrap();
        std::fs::create_dir(inbox.join("4.json")).unwrap();
        std::os::unix::fs::symlink("/etc/hosts", inbox.join("5.json")).unwrap();
        assert!(take(&inbox).is_empty());
        assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 0, "all tidied up");
        let _ = std::fs::remove_dir_all(&inbox);
    }
}
