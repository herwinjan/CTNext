//! CTnext plug-in: AI agents. A key shows whether your coding agents (Claude Code,
//! Codex) work, are done or wait for you, and the console buzzes when one needs you.
//!
//! One program, three uses:
//! - without arguments: the plug-in, started by CTnext in its sandbox;
//! - `signal <agent>`: what an agent's hook runs to leave a signal (see signal.rs);
//! - `setup` / `remove`: puts that hook in the agents' settings, or takes it out
//!   (run by you, in Terminal: a plug-in in its sandbox can't touch those files).

mod board;
mod setup;
mod signal;

use board::Board;
use ctnext_plugin_kit::io::{self, Shown};
use ctnext_plugin_kit::param;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How often the inbox is looked into.
const POLL: Duration = Duration::from_millis(250);
/// A signal older than this (seconds) was left while CTnext was off: no buzz for it.
const FRESH: u64 = 30;

struct Shared {
    language: String,
    board: Board,
    /// The keys shown now: (id, which agent).
    watch: Vec<(String, String)>,
    shown: Shown,
}

type Sh = Arc<Mutex<Shared>>;

fn lock(s: &Sh) -> MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

fn which(params: &Value) -> String {
    let a = params.as_object().map(|m| param(m, "agent")).unwrap_or_default();
    if signal::AGENTS.contains(&a.as_str()) { a } else { "all".into() }
}

fn show(s: &mut Shared) {
    for (id, agent) in s.watch.clone() {
        let face = board::face(&s.language, s.board.summary(&agent).as_ref());
        s.shown.face(&id, face);
    }
}

/// The inbox: in the plug-in's data folder, which is its home here.
fn plugin_inbox() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("inbox")
}

fn poller(sh: Sh, inbox: PathBuf) {
    loop {
        std::thread::sleep(POLL);
        let signals = signal::take(&inbox);
        let (now, clock) = (Instant::now(), signal::now());
        let mut s = lock(&sh);
        let mut buzz = false;
        for sig in &signals {
            buzz |= s.board.apply(sig, clock.saturating_sub(sig.at) <= FRESH, now);
        }
        s.board.expire(now);
        show(&mut s);
        drop(s);
        if buzz {
            io::send(json!({ "type": "buzz" }));
        }
    }
}

fn plugin() {
    let inbox = plugin_inbox();
    if let Err(e) = std::fs::create_dir_all(&inbox) {
        io::report(format!("no inbox for the agents' signals: {e}"));
    }
    let sh: Sh = Arc::new(Mutex::new(Shared { language: "en".into(), board: Board::default(), watch: Vec::new(), shown: Shown::default() }));
    {
        let sh = sh.clone();
        std::thread::spawn(move || poller(sh, inbox));
    }
    io::send(json!({ "type": "ready" }));
    io::read(|msg| {
        let mut s = lock(&sh);
        match msg["type"].as_str().unwrap_or("") {
            "hello" => s.language = msg["language"].as_str().unwrap_or("en").to_string(),
            "watch" => {
                s.watch =
                    msg["items"].as_array().into_iter().flatten().take(64).filter_map(|i| Some((i["id"].as_str()?.to_string(), which(&i["params"])))).collect();
                let ids = s.watch.iter().map(|(id, _)| id.clone()).collect();
                s.shown.set_current(ids);
                show(&mut s);
            }
            // a press ("run") does nothing: the key shows how things are, and that
            // only changes when an agent goes on or its session ends
            _ => {}
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).take(4).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    match (arg(0), arg(1)) {
        (None, _) => plugin(),
        (Some("signal"), Some(agent)) => signal::run(agent),
        (Some("setup"), None) => std::process::exit(setup::run(true)),
        (Some("remove"), None) => std::process::exit(setup::run(false)),
        _ => {
            eprintln!("ai-agents setup    put the signal in the settings of Claude Code and Codex");
            eprintln!("ai-agents remove   take it out again");
            std::process::exit(2);
        }
    }
}
