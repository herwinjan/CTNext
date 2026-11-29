//! Putting the signal in the agents' own settings, and taking it out: run by the
//! person, in Terminal (`ai-agents setup`, `ai-agents remove`).
//!
//! Both agents keep their hooks the same way: {"hooks": {event: [{"matcher"…,
//! "hooks": [{"type": "command", "command"…}]}]}}. Claude Code in its settings.json,
//! Codex in a hooks.json of its own. Only our own entries are added or removed; what
//! else is in the file stays, and the file as it was is kept next to it as a backup
//! (each change its own: an earlier backup is never written over).

use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// The largest settings file read.
const MAX_SETTINGS: u64 = 4 * 1024 * 1024;
/// Backups kept next to one settings file; with more, nothing is changed until some
/// are removed.
const MAX_BACKUPS: usize = 50;
/// The hook is ended by the agent when it takes longer than this (seconds).
const TIMEOUT: u64 = 5;

/// An event that tells how a session is doing, with what it is limited to.
type Event = (&'static str, Option<&'static str>);

const CLAUDE: [Event; 6] = [
    ("UserPromptSubmit", None),
    ("PostToolUse", None),
    ("PermissionRequest", None),
    ("Notification", Some("permission_prompt|elicitation_dialog|agent_needs_input")),
    ("Stop", None),
    ("SessionEnd", None),
];
const CODEX: [Event; 6] =
    [("UserPromptSubmit", None), ("PostToolUse", None), ("PermissionRequest", None), ("Stop", None), ("Interrupt", None), ("SessionEnd", None)];

/// Is this hook command ours (from this or an earlier place of the program)?
fn ours(command: &str) -> bool {
    command.replace(['\'', '"'], "").contains("/ai-agents signal ")
}

fn odd(what: &str) -> String {
    format!("\"{what}\" is not what was expected: nothing changed")
}

/// Takes our hooks out of the settings. What that leaves empty goes too; what was empty
/// before stays as it was.
fn take_out(doc: &mut Value) -> Result<(), String> {
    let root = doc.as_object_mut().ok_or_else(|| odd("the file"))?;
    let Some(hooks) = root.get_mut("hooks") else { return Ok(()) };
    let hooks = hooks.as_object_mut().ok_or_else(|| odd("hooks"))?;
    let mut emptied = Vec::new();
    for (event, groups) in hooks.iter_mut() {
        let groups = groups.as_array_mut().ok_or_else(|| odd(event))?;
        let had = groups.len();
        groups.retain_mut(|g| {
            let Some(list) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let had = list.len();
            list.retain(|h| !h["command"].as_str().is_some_and(ours));
            had == 0 || !list.is_empty()
        });
        if had > 0 && groups.is_empty() {
            emptied.push(event.clone());
        }
    }
    for event in &emptied {
        hooks.remove(event);
    }
    if !emptied.is_empty() && hooks.is_empty() {
        root.remove("hooks");
    }
    Ok(())
}

/// Puts our hooks in (once: earlier ones of ours are replaced).
fn put_in(doc: &mut Value, events: &[Event], command: &str) -> Result<(), String> {
    take_out(doc)?;
    let root = doc.as_object_mut().ok_or_else(|| odd("the file"))?;
    let hooks = root.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or_else(|| odd("hooks"))?;
    for (event, matcher) in events {
        let groups = hooks.entry(*event).or_insert_with(|| json!([])).as_array_mut().ok_or_else(|| odd(event))?;
        let mut group = Map::new();
        if let Some(m) = matcher {
            group.insert("matcher".into(), json!(m));
        }
        group.insert("hooks".into(), json!([{ "type": "command", "command": command, "timeout": TIMEOUT }]));
        groups.push(Value::Object(group));
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Changed,
    Same,
}

/// Keeps the file as it was, under the first name not taken: "<name>.ctnext-backup",
/// then "<name>.ctnext-backup-2"… (never over an earlier one: the one from before the
/// first change is the one to go back to).
fn back_up(path: &Path, name: &str, text: &str) -> Result<(), String> {
    use std::io::Write;
    for n in 1..=MAX_BACKUPS {
        let backup = path.with_file_name(if n == 1 { format!("{name}.ctnext-backup") } else { format!("{name}.ctnext-backup-{n}") });
        // made only when not there yet (also not when made by someone else just now)
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&backup) {
            Ok(mut f) => return f.write_all(text.as_bytes()).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(format!("there are {MAX_BACKUPS} backups of {name} already: remove old ones first; nothing changed"))
}

/// Changes a settings file through `change`. A file that can't be read as settings is
/// left alone. The file as it was is kept next to it (see `back_up`).
fn edit(path: &Path, change: impl Fn(&mut Value) -> Result<(), String>) -> Result<Outcome, String> {
    use std::io::Read;
    // through a link (settings kept elsewhere): the real file is the one changed
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let before = match std::fs::File::open(&path) {
        Ok(f) => {
            let mut text = String::new();
            f.take(MAX_SETTINGS + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
            if text.len() as u64 > MAX_SETTINGS {
                return Err("the file is too large: nothing changed".into());
            }
            Some(text)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let old: Value = match before.as_deref().map(str::trim) {
        None | Some("") => json!({}),
        Some(text) => serde_json::from_str(text).map_err(|e| format!("it could not be read ({e}): nothing changed"))?,
    };
    let mut new = old.clone();
    change(&mut new)?;
    if new == old {
        return Ok(Outcome::Same);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if let Some(text) = &before {
        back_up(&path, &name, text)?;
    }
    // written whole under another name first: the agent never reads half a file
    let text = serde_json::to_string_pretty(&new).map_err(|e| e.to_string())? + "\n";
    let tmp = path.with_file_name(format!("{name}.ctnext-new"));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })?;
    Ok(Outcome::Changed)
}

/// The hook's command line: this program, as it is installed now.
fn command(exe: &Path, agent: &str) -> Result<String, String> {
    let p = exe.to_str().unwrap_or("");
    let plain = !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || "/._- ".contains(c));
    if !plain {
        return Err(format!("the program is in a folder with unusual characters: {}", exe.display()));
    }
    Ok(format!("'{p}' signal {agent}"))
}

fn dutch() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty()).is_some_and(|v| v.starts_with("nl"))
}

/// A folder from the environment (the agent's own way to move its settings), else one
/// in the home folder.
fn folder(var: &str, home: &Path, default: &str) -> PathBuf {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(default))
}

/// `ai-agents setup` (on) or `ai-agents remove`. Gives the exit code.
pub fn run(on: bool) -> i32 {
    let nl = dutch();
    let say = |en: &str, dutch: &str| println!("{}", if nl { dutch } else { en });
    let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from) else {
        say("No home folder found.", "Geen thuismap gevonden.");
        return 1;
    };
    let exe = match std::env::current_exe().and_then(|e| e.canonicalize()) {
        Ok(e) => e,
        Err(e) => {
            println!("{e}");
            return 1;
        }
    };
    let agents: [(&str, &str, PathBuf, &str, &[Event]); 2] = [
        ("claude", "Claude Code", folder("CLAUDE_CONFIG_DIR", &home, ".claude"), "settings.json", &CLAUDE),
        ("codex", "Codex", folder("CODEX_HOME", &home, ".codex"), "hooks.json", &CODEX),
    ];
    let mut failed = false;
    for (agent, name, dir, file, events) in agents {
        if !dir.is_dir() {
            say(&format!("{name}: not found on this Mac, skipped."), &format!("{name}: niet gevonden op deze Mac, overgeslagen."));
            continue;
        }
        let path = dir.join(file);
        let result = if on { command(&exe, agent).and_then(|cmd| edit(&path, |doc| put_in(doc, events, &cmd))) } else { edit(&path, take_out) };
        match (result, on) {
            (Ok(Outcome::Changed), true) => {
                say(&format!("{name}: set up ({}).", path.display()), &format!("{name}: ingesteld ({}).", path.display()));
                if agent == "codex" {
                    say(
                        "  Codex only runs new hooks after you approved them: type /hooks in Codex once and trust the CTnext ones.",
                        "  Codex voert nieuwe hooks pas uit nadat je ze hebt goedgekeurd: typ één keer /hooks in Codex en vertrouw die van CTnext.",
                    );
                }
            }
            (Ok(Outcome::Changed), false) => say(&format!("{name}: removed ({}).", path.display()), &format!("{name}: verwijderd ({}).", path.display())),
            (Ok(Outcome::Same), true) => say(&format!("{name}: was set up already."), &format!("{name}: was al ingesteld.")),
            (Ok(Outcome::Same), false) => say(&format!("{name}: nothing to remove."), &format!("{name}: niets te verwijderen.")),
            (Err(e), _) => {
                failed = true;
                println!("{name}: {} — {e}", path.display());
            }
        }
    }
    if on && !failed {
        say(
            "Sessions that are running now only signal after they are started again. In CTnext, give a key the action Plug-in > AI agents.",
            "Sessies die nu lopen geven pas een seintje nadat ze opnieuw zijn gestart. Geef in CTnext een toets de actie Plug-in > AI-agents.",
        );
    }
    i32::from(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ctnext-ai-agents-setup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const CMD: &str = "'/Applications/CTnext.app/Contents/Resources/plugins/ai-agents/ai-agents' signal claude";
    const THEIRS: &str = r#"{"model":"x","hooks":{"Stop":[{"hooks":[{"type":"command","command":"say done"}]}],
        "SessionStart":[{"matcher":"startup","hooks":[{"type":"command","command":"bash other.sh session"}]}]},"statusLine":{"type":"command"}}"#;

    #[test]
    fn setting_up_keeps_what_was_there_and_removing_gives_it_back() {
        let d = temp("keep");
        let f = d.join("settings.json");
        std::fs::write(&f, THEIRS).unwrap();
        let theirs: Value = serde_json::from_str(THEIRS).unwrap();
        assert_eq!(edit(&f, |doc| put_in(doc, &CLAUDE, CMD)), Ok(Outcome::Changed));
        let with: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(
            (&with["model"], &with["statusLine"], &with["hooks"]["SessionStart"]),
            (&theirs["model"], &theirs["statusLine"], &theirs["hooks"]["SessionStart"])
        );
        let stop = with["hooks"]["Stop"].as_array().unwrap();
        assert!(stop.contains(&theirs["hooks"]["Stop"][0]) && stop.len() == 2, "their hook and ours: {stop:?}");
        for (event, _) in CLAUDE {
            assert!(with["hooks"][event].to_string().contains("signal claude"), "{event}");
        }
        // the file as it was is kept
        assert_eq!(std::fs::read_to_string(d.join("settings.json.ctnext-backup")).unwrap(), THEIRS);
        // again: nothing more
        assert_eq!(edit(&f, |doc| put_in(doc, &CLAUDE, CMD)), Ok(Outcome::Same));
        // from another place (CTnext was moved): replaced, not doubled
        edit(&f, |doc| put_in(doc, &CLAUDE, &CMD.replace("/Applications", "/Users/x/Applications"))).unwrap();
        let moved: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(moved["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(edit(&f, take_out), Ok(Outcome::Changed));
        let after: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(after, theirs);
        // the backup from before the first change is still the first one: later changes
        // each kept their own
        assert_eq!(std::fs::read_to_string(d.join("settings.json.ctnext-backup")).unwrap(), THEIRS);
        assert!(std::fs::read_to_string(d.join("settings.json.ctnext-backup-2")).unwrap().contains("signal claude"));
        assert!(d.join("settings.json.ctnext-backup-3").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_agent_without_settings_gets_a_file_and_removing_leaves_no_hooks() {
        let d = temp("new");
        let f = d.join("hooks.json");
        assert_eq!(edit(&f, take_out), Ok(Outcome::Same));
        assert!(!f.exists(), "nothing to remove: no file made");
        assert_eq!(edit(&f, |doc| put_in(doc, &CODEX, CMD)), Ok(Outcome::Changed));
        assert!(!d.join("hooks.json.ctnext-backup").exists(), "there was nothing to keep");
        edit(&f, take_out).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap().trim(), "{}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn settings_reached_through_a_link_stay_a_link() {
        let d = temp("link");
        std::fs::write(d.join("real.json"), "{}").unwrap();
        std::os::unix::fs::symlink(d.join("real.json"), d.join("settings.json")).unwrap();
        edit(&d.join("settings.json"), |doc| put_in(doc, &CLAUDE, CMD)).unwrap();
        assert!(d.join("settings.json").symlink_metadata().unwrap().file_type().is_symlink());
        assert!(std::fs::read_to_string(d.join("real.json")).unwrap().contains("signal claude"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Damaged, cut-off and oddly shaped settings: an error or no change, the file as it
    /// was, never a crash.
    #[test]
    fn damaged_settings_are_left_alone() {
        let d = temp("hostile");
        let f = d.join("settings.json");
        let mut cases: Vec<String> = (1..THEIRS.len()).step_by(7).map(|cut| THEIRS[..cut].to_string()).collect();
        cases.extend(
            [r#"[]"#, r#""text""#, r#"{"hooks":[]}"#, r#"{"hooks":{"Stop":{}}}"#, r#"{"hooks":{"Stop":[7,null,{"hooks":"x"}]}}"#, "{\"a\":\u{0}}"]
                .map(String::from),
        );
        cases.push("[".repeat(100_000));
        // empty places of the person's own are not tidied away
        std::fs::write(&f, r#"{"hooks":{"Stop":[],"PreToolUse":[{"hooks":[]}]}}"#).unwrap();
        assert_eq!(edit(&f, take_out), Ok(Outcome::Same));
        for case in cases {
            std::fs::write(&f, &case).unwrap();
            for on in [true, false] {
                let r = if on { edit(&f, |doc| put_in(doc, &CLAUDE, CMD)) } else { edit(&f, take_out) };
                if r != Ok(Outcome::Changed) {
                    assert_eq!(std::fs::read_to_string(&f).unwrap(), case, "changed though it said {r:?}");
                }
                std::fs::write(&f, &case).unwrap();
            }
        }
        // no room for another backup: an error, and the settings as they were
        std::fs::write(&f, "{}").unwrap();
        for n in 1..=MAX_BACKUPS {
            std::fs::write(d.join(if n == 1 { "settings.json.ctnext-backup".to_string() } else { format!("settings.json.ctnext-backup-{n}") }), "old").unwrap();
        }
        assert!(edit(&f, |doc| put_in(doc, &CLAUDE, CMD)).is_err());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{}");
        assert_eq!(std::fs::read_to_string(d.join("settings.json.ctnext-backup")).unwrap(), "old");
        std::fs::write(&f, "x".repeat(MAX_SETTINGS as usize + 1)).unwrap();
        assert!(edit(&f, take_out).is_err());
        assert!(command(Path::new("/a/b'; rm -rf x; '/ai-agents"), "claude").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
