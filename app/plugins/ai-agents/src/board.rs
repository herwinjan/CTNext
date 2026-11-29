//! How each agent session is doing, and what a key shows of it.

use crate::signal::Signal;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Sessions kept; with more, the one longest unchanged goes.
const MAX_SESSIONS: usize = 64;
/// A session "working" without any sign of life this long is forgotten (the agent was
/// interrupted or closed without saying so); one that is done, after longer.
const WORKING_GONE: Duration = Duration::from_secs(2 * 3600);
const DONE_GONE: Duration = Duration::from_secs(12 * 3600);
/// The kinds of notification that mean "waits for you".
const ASKS: [&str; 3] = ["permission_prompt", "elicitation_dialog", "agent_needs_input"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Working,
    /// It waits for your permission or answer.
    Waiting,
    Done,
}

struct Session {
    project: String,
    phase: Phase,
    /// It needs no look: you stopped it yourself, or it is from before CTnext started.
    seen: bool,
    changed: Instant,
}

/// What a key shows: the session that needs you most, and how many more.
#[derive(Debug, PartialEq)]
pub struct Summary {
    pub phase: Phase,
    pub project: String,
    pub more: usize,
    /// While one works: how many others are done.
    pub done: usize,
}

#[derive(Default)]
pub struct Board {
    /// By (agent, session).
    sessions: BTreeMap<(String, String), Session>,
}

impl Board {
    /// Takes a signal in. `fresh`: it is from just now (an old one, found after CTnext
    /// was off, changes what is shown but asks no attention). True: buzz.
    pub fn apply(&mut self, s: &Signal, fresh: bool, now: Instant) -> bool {
        if s.sub {
            return false;
        }
        let key = (s.agent.clone(), s.session.clone());
        let (phase, quiet) = match s.event.as_str() {
            "SessionEnd" => {
                self.sessions.remove(&key);
                return false;
            }
            "UserPromptSubmit" | "PostToolUse" => (Phase::Working, true),
            "PermissionRequest" => (Phase::Waiting, false),
            "Notification" if ASKS.contains(&s.kind.as_str()) => (Phase::Waiting, false),
            "Stop" => (Phase::Done, false),
            // stopped by you: done, and you know
            "Interrupt" => (Phase::Done, true),
            _ => return false,
        };
        let was = self.sessions.get(&key).map(|x| (x.phase, x.seen));
        // the same again (a request for permission comes as two signals): as it was
        if was.is_some_and(|(p, _)| p == phase) && phase != Phase::Working {
            return false;
        }
        if was.is_none() && self.sessions.len() >= MAX_SESSIONS {
            let oldest = self.sessions.iter().min_by_key(|(_, x)| x.changed).map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.sessions.remove(&k);
            }
        }
        let seen = quiet || !fresh;
        self.sessions.insert(key, Session { project: s.project(), phase, seen, changed: now });
        // not again for a session that already asks, unseen
        !seen && !matches!(was, Some((Phase::Waiting | Phase::Done, false)))
    }

    /// Forgets sessions that have been quiet for long.
    pub fn expire(&mut self, now: Instant) {
        self.sessions.retain(|_, x| {
            let quiet = now.saturating_duration_since(x.changed);
            quiet < if x.phase == Phase::Working { WORKING_GONE } else { DONE_GONE }
        });
    }

    /// What to show for `agent` ("all", or one): first a session that waits for you,
    /// then one that works (with how many are done: a "done" would otherwise hide
    /// that another agent is at work), then one that is done. None:
    /// nothing going on.
    pub fn summary(&self, agent: &str) -> Option<Summary> {
        let mine: Vec<&Session> = self.sessions.iter().filter(|((a, _), _)| agent == "all" || a == agent).map(|(_, x)| x).collect();
        let newest = |list: Vec<&Session>, phase: Phase| -> Option<Summary> {
            let first = list.iter().max_by_key(|x| x.changed)?;
            Some(Summary { phase, project: first.project.clone(), more: list.len() - 1, done: 0 })
        };
        let asking = |p: Phase| mine.iter().copied().filter(|x| x.phase == p && !x.seen).collect::<Vec<_>>();
        let (waiting, done) = (asking(Phase::Waiting), asking(Phase::Done));
        let busy: Vec<&Session> = mine.iter().copied().filter(|x| x.phase == Phase::Working || (x.phase == Phase::Waiting && x.seen)).collect();
        if !waiting.is_empty() {
            let more = done.len();
            newest(waiting, Phase::Waiting).map(|s| Summary { more: s.more + more, ..s })
        } else if !busy.is_empty() {
            let done = done.len();
            newest(busy, Phase::Working).map(|s| Summary { done, ..s })
        } else {
            newest(done, Phase::Done)
        }
    }
}

fn tr(language: &str, en: &'static str) -> &'static str {
    let german = match en {
        "Waiting" => "Wartet",
        "Done" => "Fertig",
        "Working" => "Arbeitet",
        "done" => "fertig",
        _ => en,
    };
    if language == "de" {
        return german;
    }
    if language != "nl" {
        return en;
    }
    match en {
        "Waiting" => "Wacht",
        "Done" => "Klaar",
        "Working" => "Bezig",
        "done" => "klaar",
        other => other,
    }
}

/// What a key shows for a summary.
pub fn face(language: &str, s: Option<&Summary>) -> Value {
    let Some(s) = s else { return json!({ "text": "", "on": false, "icon": "tabler:terminal" }) };
    let (word, icon, tone) = match s.phase {
        Phase::Waiting => ("Waiting", "tabler:bell", "alert"),
        Phase::Done => ("Done", "tabler:check", "good"),
        Phase::Working => ("Working", "tabler:sparkles", "busy"),
    };
    let mut text = tr(language, word).to_string();
    if !s.project.is_empty() {
        text.push_str(&format!(": {}", s.project));
    }
    if s.more > 0 {
        text.push_str(&format!(" +{}", s.more));
    }
    if s.done > 0 {
        text.push_str(&format!(" · {} {}", s.done, tr(language, "done")));
    }
    json!({ "text": text, "on": true, "icon": icon, "tone": tone })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(agent: &str, session: &str, event: &str) -> Signal {
        Signal { agent: agent.into(), event: event.into(), session: session.into(), cwd: format!("/work/{session}"), ..Default::default() }
    }

    #[test]
    fn a_finished_turn_buzzes_once_and_stays_shown_until_the_agent_goes_on() {
        let (mut b, t) = (Board::default(), Instant::now());
        assert!(!b.apply(&sig("claude", "a", "UserPromptSubmit"), true, t));
        assert_eq!(b.summary("all").unwrap().phase, Phase::Working);
        assert!(b.apply(&sig("claude", "a", "Stop"), true, t), "done: buzz");
        assert!(!b.apply(&sig("claude", "a", "Stop"), true, t), "not twice");
        assert_eq!(b.summary("all"), Some(Summary { phase: Phase::Done, project: "a".into(), more: 0, done: 0 }));
        // you go on with it: at work again, and its next end is a new signal
        assert!(!b.apply(&sig("claude", "a", "UserPromptSubmit"), true, t));
        assert_eq!(b.summary("all").unwrap().phase, Phase::Working);
        assert!(b.apply(&sig("claude", "a", "Stop"), true, t));
        b.apply(&sig("claude", "a", "SessionEnd"), true, t);
        assert_eq!(b.summary("all"), None);
    }

    #[test]
    fn asking_permission_waits_until_the_agent_goes_on() {
        let (mut b, t) = (Board::default(), Instant::now());
        b.apply(&sig("codex", "a", "UserPromptSubmit"), true, t);
        assert!(b.apply(&sig("codex", "a", "PermissionRequest"), true, t));
        let mut note = sig("codex", "a", "Notification");
        note.kind = "permission_prompt".into();
        assert!(!b.apply(&note, true, t), "the same request, told twice");
        assert_eq!(b.summary("all").unwrap().phase, Phase::Waiting);
        // allowed at the keyboard: it works again, and its end is a new signal
        assert!(!b.apply(&sig("codex", "a", "PostToolUse"), true, t));
        assert_eq!(b.summary("all").unwrap().phase, Phase::Working);
        assert!(b.apply(&sig("codex", "a", "Stop"), true, t));
    }

    #[test]
    fn what_asks_nothing_of_you_stays_silent() {
        let (mut b, t) = (Board::default(), Instant::now());
        let mut helper = sig("claude", "a", "Stop");
        helper.sub = true;
        assert!(!b.apply(&helper, true, t), "a helper agent inside a session");
        let mut idle = sig("claude", "a", "Notification");
        idle.kind = "idle_prompt".into();
        assert!(!b.apply(&idle, true, t), "a notification that is not a question");
        assert!(!b.apply(&sig("claude", "a", "Stop"), false, t), "an old signal");
        assert!(!b.apply(&sig("codex", "b", "Interrupt"), true, t), "stopped by you");
        assert!(!b.apply(&sig("claude", "c", "SomethingNew"), true, t));
        assert_eq!(b.summary("all"), None);
    }

    #[test]
    fn the_one_waiting_for_you_comes_first_and_each_agent_has_its_own() {
        let (mut b, t) = (Board::default(), Instant::now());
        b.apply(&sig("claude", "a", "Stop"), true, t);
        b.apply(&sig("codex", "b", "PermissionRequest"), true, t + Duration::from_secs(1));
        b.apply(&sig("claude", "c", "UserPromptSubmit"), true, t + Duration::from_secs(2));
        assert_eq!(b.summary("all"), Some(Summary { phase: Phase::Waiting, project: "b".into(), more: 1, done: 0 }));
        // one at work shows before one that is done, which is counted
        assert_eq!(b.summary("claude"), Some(Summary { phase: Phase::Working, project: "c".into(), more: 0, done: 1 }));
        assert_ne!(face("en", b.summary("claude").as_ref()), face("en", Some(&Summary { phase: Phase::Working, project: "c".into(), more: 0, done: 0 })));
        assert_eq!(b.summary("codex").unwrap().phase, Phase::Waiting);
        b.apply(&sig("codex", "b", "SessionEnd"), true, t);
        assert_eq!(b.summary("codex"), None);
    }

    #[test]
    fn quiet_sessions_are_forgotten_and_their_number_is_bounded() {
        let (mut b, t) = (Board::default(), Instant::now());
        b.apply(&sig("claude", "work", "UserPromptSubmit"), true, t);
        b.apply(&sig("claude", "done", "Stop"), true, t);
        b.expire(t + WORKING_GONE);
        assert_eq!(b.summary("all").unwrap().phase, Phase::Done, "the working one went first");
        b.expire(t + DONE_GONE);
        assert_eq!(b.summary("all"), None);
        for i in 0..MAX_SESSIONS + 10 {
            b.apply(&sig("claude", &format!("s{i}"), "Stop"), true, t + Duration::from_secs(i as u64));
        }
        assert_eq!(b.summary("all").unwrap().more, MAX_SESSIONS - 1);
    }

    #[test]
    fn a_key_tells_working_done_and_waiting_apart() {
        let s = |phase| Summary { phase, project: "p".into(), more: 0, done: 0 };
        let faces: Vec<Value> = [Phase::Working, Phase::Done, Phase::Waiting].into_iter().map(|p| face("en", Some(&s(p)))).collect();
        assert!(faces[0] != faces[1] && faces[1] != faces[2] && faces[0] != faces[2]);
        let tone = |i: usize| faces[i]["tone"].clone();
        assert!(tone(0) != tone(1) && tone(1) != tone(2) && tone(0) != tone(2), "each its own colour");
        assert!(face("en", None)["tone"].is_null(), "nothing going on: the key's own colour");
        assert_ne!(face("en", None)["on"], faces[0]["on"], "nothing going on: dimmed");
        assert_ne!(face("nl", Some(&s(Phase::Done)))["text"], faces[1]["text"]);
    }
}
