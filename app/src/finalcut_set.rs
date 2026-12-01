//! A shortcut set for Final Cut Pro in which the commands without a key have one.
//!
//! Many of Final Cut's commands have no key in its standard set, so a key of the console
//! cannot do them. Final Cut can import a set of shortcuts from a file (Final Cut Pro →
//! Command Sets → Import…); this makes that file: the person's set (the standard one, or
//! one they exported) with a key added for every command that had none. Which keys were
//! given is read back from the same file, so CTnext and Final Cut cannot disagree.

use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The commands that get a key first: the ones the original Loupedeck profile for
/// Final Cut Pro uses and that have none.
const FIRST: [&str; 5] = ["ToggleSelectedEffectsOff", "ToggleFadeInAudio", "ToggleFadeOutAudio", "ApplyAudioFades", "NewLibrary"];

/// The modifier keys of the combinations given out, in this order. All have Control and
/// two more, which Final Cut's standard set hardly uses and macOS itself rarely does.
const HELD: [&str; 4] = ["control option shift", "control shift command", "control option command", "control option shift command"];

/// The keys given out with them.
const KEYS: &str = "abcdefghijklmnopqrstuvwxyz0123456789-=[];',./\\`";

/// Combinations macOS uses itself (screenshots to the clipboard, inverting colours,
/// contrast): never given out.
const TAKEN: [(&str, &str); 7] = [
    ("control shift command", "3"),
    ("control shift command", "4"),
    ("control shift command", "5"),
    ("control shift command", "6"),
    ("control option command", "8"),
    ("control option command", ","),
    ("control option command", "."),
];

/// The most commands a list may name, and the most a set may hold.
const MAX_COMMANDS: usize = 5_000;

/// The signs that come out with Shift held, and the key each is on (a US keyboard, as
/// Final Cut's own sets are written for).
const SHIFTED: [(char, char); 21] = [
    ('~', '`'),
    ('!', '1'),
    ('@', '2'),
    ('#', '3'),
    ('$', '4'),
    ('%', '5'),
    ('^', '6'),
    ('&', '7'),
    ('*', '8'),
    ('(', '9'),
    (')', '0'),
    ('_', '-'),
    ('+', '='),
    ('{', '['),
    ('}', ']'),
    ('|', '\\'),
    (':', ';'),
    ('"', '\''),
    ('<', ','),
    ('>', '.'),
    ('?', '/'),
];

/// A combination as its modifier keys (sorted) and its key in small letters. A capital
/// letter is that letter with Shift, and a sign that needs Shift is its key with Shift:
/// "{" with Control is the same keys as "[" with Control and Shift.
fn combination(modifiers: &str, character: &str) -> (BTreeSet<String>, String) {
    let mut held: BTreeSet<String> = modifiers.split_whitespace().map(str::to_string).collect();
    let mut chars = character.chars();
    if let (Some(one), None) = (chars.next(), chars.next()) {
        if one.is_uppercase() {
            held.insert("shift".into());
        }
        if let Some((_, key)) = SHIFTED.iter().find(|(sign, _)| *sign == one) {
            held.insert("shift".into());
            return (held, key.to_string());
        }
    }
    (held, character.to_lowercase())
}

/// The set with a key for every command of `commands` that has none in it, as far as
/// the free combinations go, and how many got one. None when `base` is no shortcut set.
pub fn with_keys(base: &Value, commands: &[String]) -> Option<(Value, usize)> {
    let base = base.as_object().filter(|b| b.len() <= MAX_COMMANDS)?;
    let mut used = BTreeSet::new();
    for binding in base.values().flat_map(|v| v.as_array().cloned().unwrap_or_else(|| vec![v.clone()])) {
        // (anything that is not a key leaves the set as it is; it takes no combination)
        if let Some(character) = binding["characterString"].as_str() {
            used.insert(combination(binding["modifiers"].as_str().unwrap_or(""), character));
        }
    }
    used.extend(TAKEN.iter().map(|(held, key)| combination(held, key)));
    let mut free =
        HELD.iter().flat_map(|held| KEYS.chars().map(move |key| (*held, key.to_string()))).filter(|(held, key)| !used.contains(&combination(held, key)));

    // the commands in a fixed order, so the same set always gives the same keys
    let named: BTreeSet<&str> = commands.iter().take(MAX_COMMANDS).map(String::as_str).filter(|c| is_command_name(c)).collect();
    let wanted = FIRST.iter().copied().filter(|c| named.contains(c)).chain(named.iter().copied().filter(|c| !FIRST.contains(c)));
    let mut out: Map<String, Value> = base.clone();
    let mut added = 0;
    for command in wanted {
        if out.contains_key(command) {
            continue;
        }
        let Some((held, key)) = free.next() else { break };
        out.insert(command.to_string(), serde_json::json!({ "characterString": key, "modifiers": held }));
        added += 1;
    }
    Some((Value::Object(out), added))
}

/// A command's name in Final Cut's list is letters, digits and a few signs.
fn is_command_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 100 && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A property list file as JSON, through macOS's own tool. None when it is none, or too
/// large to be a shortcut set.
pub fn read_plist(file: &Path) -> Option<Value> {
    if std::fs::metadata(file).ok()?.len() > 5_000_000 {
        return None;
    }
    let out = std::process::Command::new("/usr/bin/plutil").args(["-convert", "json", "-o", "-", "--"]).arg(file).output().ok()?;
    if !out.status.success() || out.stdout.len() > 20_000_000 {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

/// Where CTnext keeps its own copy of the set it made (in `dir`, CTnext's own folder).
pub fn kept(dir: &Path) -> PathBuf {
    dir.join("final-cut-pro.commandset")
}

/// CTnext's own copy, beside its settings.
pub fn kept_here() -> PathBuf {
    kept(crate::config::Config::path().parent().unwrap_or(Path::new(".")))
}

/// Makes the set: `base` (a set the person exported) or Final Cut's standard one from
/// `resources` (the folder inside the app), with keys for the commands that have none.
/// Written to `out` for Final Cut to import, and to CTnext's own copy in `dir`. Gives
/// how many commands got a key.
pub fn make(resources: &Path, base: Option<&Path>, out: &Path, dir: &Path) -> Result<usize, String> {
    let standard =
        ["en.lproj/Default.commandset", "Base.lproj/Default.commandset", "Default.commandset"].iter().map(|f| resources.join(f)).find(|f| f.is_file());
    let base_file = base.map(Path::to_path_buf).or(standard).ok_or_else(|| t!("Final Cut Pro's standard shortcut set was not found").to_string())?;
    let base = read_plist(&base_file).ok_or_else(|| t!("This is not a shortcut set of Final Cut Pro").to_string())?;
    let commands: Vec<String> = read_plist(&resources.join("NSProCommands.plist"))
        .and_then(|v| v.as_object().map(|o| o.keys().cloned().collect()))
        .ok_or_else(|| t!("Final Cut Pro's list of commands was not found").to_string())?;
    let (set, added) = with_keys(&base, &commands).ok_or_else(|| t!("This is not a shortcut set of Final Cut Pro").to_string())?;
    // as JSON first, then macOS's tool makes the kind of file Final Cut reads
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let json = dir.join("final-cut-pro.commandset.json");
    std::fs::write(&json, serde_json::to_vec(&set).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut result = Ok(added);
    for target in [out.to_path_buf(), kept(dir)] {
        let done = std::process::Command::new("/usr/bin/plutil").args(["-convert", "xml1", "-o"]).arg(&target).arg("--").arg(&json).output();
        if !done.is_ok_and(|o| o.status.success()) {
            result = Err(t!("The shortcut set could not be written to {p0}", p0 = target.display().to_string()));
            break;
        }
    }
    let _ = std::fs::remove_file(&json);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn many_names(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("Command{i}")).collect()
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_command_without_a_key_gets_one_that_ctnext_reads_back_and_nothing_else_changes() {
        let base = json!({
            "Copy": { "characterString": "c", "modifiers": "command" },
            "Two": [{ "characterString": "9", "modifiers": "keypad" }, { "characterString": "i", "modifiers": "" }],
        });
        let (set, added) = with_keys(&base, &names(&["Copy", "NewLibrary", "Zebra", "ApplyAudioFades"])).unwrap();
        assert_eq!(added, 3);
        // what was there is still there, as it was
        assert_eq!(set["Copy"], base["Copy"]);
        assert_eq!(set["Two"], base["Two"]);
        // every new key is one CTnext can press, and no two commands share one
        let keys = crate::original_import::command_set_keys(&set);
        let new: Vec<&String> = ["NewLibrary", "Zebra", "ApplyAudioFades"].iter().map(|c| keys.get(*c).unwrap_or_else(|| panic!("{c} has no key"))).collect();
        assert_eq!(new.iter().collect::<BTreeSet<_>>().len(), 3);
        assert!(!new.contains(&&keys["Copy"]));
    }

    #[test]
    fn the_same_set_always_gives_the_same_keys_whatever_the_order_of_the_list() {
        let base = json!({ "Copy": { "characterString": "c", "modifiers": "command" } });
        let one = with_keys(&base, &names(&["B", "A", "NewLibrary"])).unwrap().0;
        let other = with_keys(&base, &names(&["NewLibrary", "A", "B"])).unwrap().0;
        assert_eq!(one, other);
        // the commands the original profile needs go first
        assert_eq!(one["NewLibrary"]["characterString"], "a");
    }

    #[test]
    fn a_combination_that_is_in_use_is_not_given_out() {
        // the first free one is taken in the set, once as a capital with fewer keys held
        let taken =
            json!({ "X": { "characterString": "a", "modifiers": "shift option control" }, "Y": { "characterString": "B", "modifiers": "control option" } });
        let (set, _) = with_keys(&taken, &names(&["One", "Two"])).unwrap();
        let given: Vec<(String, String)> = ["One", "Two"]
            .iter()
            .map(|c| (set[c]["modifiers"].as_str().unwrap().to_string(), set[c]["characterString"].as_str().unwrap().to_string()))
            .collect();
        assert!(!given.contains(&("control option shift".into(), "a".into())));
        assert!(!given.contains(&("control option shift".into(), "b".into())));
        // a sign that needs Shift is its key with Shift: "{" is "[" with Shift
        let sign = json!({ "X": { "characterString": "{", "modifiers": "control option" }, "Y": { "characterString": "A", "modifiers": "control option" } });
        let (set, _) = with_keys(&sign, &many_names(60)).unwrap();
        let uses = |key: &str| {
            set.as_object().unwrap().iter().any(|(c, v)| c.starts_with("Command") && v["modifiers"] == "control option shift" && v["characterString"] == key)
        };
        assert!(!uses("[") && !uses("a") && uses("b"));
        // and what macOS uses itself is never given out, however many commands ask
        let many: Vec<String> = (0..1000).map(|i| format!("Command{i}")).collect();
        let (full, added) = with_keys(&json!({}), &many).unwrap();
        assert!(added < many.len() && added > 100);
        for (held, key) in TAKEN {
            assert!(!full.as_object().unwrap().values().any(|v| v["modifiers"] == held && v["characterString"] == key), "{held} {key}");
        }
    }

    #[test]
    fn something_that_is_no_shortcut_set_is_refused_and_odd_names_are_left_out() {
        for bad in [json!(null), json!([1, 2]), json!("set"), json!(7)] {
            assert!(with_keys(&bad, &names(&["A"])).is_none());
        }
        // entries that are no keys stay, and take no combination
        let odd = json!({ "A": 5, "B": { "characterString": 3 }, "C": [null, "x"] });
        let (set, added) = with_keys(&odd, &names(&["A", "New", "", "with space", "<x>", &"n".repeat(500)])).unwrap();
        assert_eq!(added, 1);
        assert_eq!(set["A"], 5);
        assert_eq!(set.as_object().unwrap().len(), 4);
    }

    #[test]
    fn the_set_that_was_made_is_the_one_an_import_takes_its_keys_from() {
        let dir = std::env::temp_dir().join(format!("ctnext-fcp-made-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let resources = dir.join("Resources");
        std::fs::create_dir_all(&resources).unwrap();
        let plist = |body: &str| format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>{body}</dict></plist>");
        let key = "<key>Copy</key><dict><key>characterString</key><string>c</string><key>modifiers</key><string>command</string></dict>";
        std::fs::write(resources.join("Default.commandset"), plist(key)).unwrap();
        std::fs::write(resources.join("NSProCommands.plist"), plist("<key>Copy</key><dict/><key>NewLibrary</key><dict/>")).unwrap();
        let (out, own) = (dir.join("CTnext.commandset"), dir.join("own"));
        assert_eq!(make(&resources, None, &out, &own), Ok(1));
        // Final Cut gets a property list, and CTnext's own copy says the same
        assert_eq!(read_plist(&out), read_plist(&kept(&own)));
        let keys = crate::original_import::final_cut_keys(&[], &kept(&own));
        let new = crate::original_import::final_cut_shortcut(&keys, "$FinalCutPro___Shortcuts___NewLibrary", None);
        assert!(new.is_some_and(|k| k != keys["Copy"]));
        // without the copy the keys are not known
        assert!(crate::original_import::final_cut_keys(&[], &dir.join("gone")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_no_set_makes_nothing() {
        let dir = std::env::temp_dir().join(format!("ctnext-fcp-set-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.commandset");
        std::fs::write(&bad, b"not a property list").unwrap();
        // no Final Cut there, and a base that is no set
        assert!(make(&dir.join("nowhere"), None, &dir.join("out.commandset"), &dir.join("own")).is_err());
        assert!(make(&dir.join("nowhere"), Some(&bad), &dir.join("out.commandset"), &dir.join("own")).is_err());
        assert!(!dir.join("out.commandset").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
