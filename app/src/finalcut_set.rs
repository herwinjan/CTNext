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

/// The keys given out with them: letters and digits only. A sign is on another key, or
/// needs Shift, on a keyboard of another country, so Final Cut and CTnext could then
/// mean different keys by it.
const KEYS: &str = "abcdefghijklmnopqrstuvwxyz0123456789";

/// How many of the keys an earlier set of ours gave may show in Final Cut's menus before
/// that set counts as the one in use there.
const OURS_IN_USE: usize = 5;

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

/// The combinations a set holds, of the commands `of` lets through.
fn combinations(set: &Map<String, Value>, of: impl Fn(&str) -> bool) -> BTreeSet<(BTreeSet<String>, String)> {
    let mut used = BTreeSet::new();
    for (_, value) in set.iter().filter(|(command, _)| of(command)).take(MAX_COMMANDS) {
        for binding in value.as_array().map(Vec::as_slice).unwrap_or(std::slice::from_ref(value)).iter().take(100) {
            // (anything that is not a key leaves the set as it is; it takes no combination)
            if let Some(character) = binding["characterString"].as_str() {
                used.insert(combination(binding["modifiers"].as_str().unwrap_or(""), character));
            }
        }
    }
    used
}

/// How many of the keys `ours` (a set made here earlier) added to `base` are among
/// `taken`, the keys Final Cut's menus show: many means that set is the one in use.
pub fn ours_shown(ours: &Value, base: &Value, taken: &[(String, String)]) -> usize {
    let (Some(ours), Some(base)) = (ours.as_object(), base.as_object()) else { return 0 };
    let added = combinations(ours, |command| !base.contains_key(command));
    let shown: BTreeSet<_> = taken.iter().take(MAX_COMMANDS).map(|(held, key)| combination(held, key)).collect();
    added.intersection(&shown).count()
}

/// The set with a key for every command of `commands` that has none in it, as far as
/// the free combinations go, and how many got one. `taken` are combinations in use
/// that the set does not say (what Final Cut's menus show: keys the person gave to a
/// menu item or a workspace). None when `base` is no shortcut set.
pub fn with_keys(base: &Value, commands: &[String], taken: &[(String, String)]) -> Option<(Value, usize)> {
    let base = base.as_object().filter(|b| b.len() <= MAX_COMMANDS)?;
    let mut used = combinations(base, |_| true);
    used.extend(TAKEN.iter().map(|(held, key)| combination(held, key)));
    used.extend(taken.iter().take(MAX_COMMANDS).map(|(held, key)| combination(held, key)));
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

/// The folders inside an app in which the texts and keys of a language can be, for a
/// language as macOS names it ("de-DE", "zh-Hans-CN"): the most exact first.
fn folders_of(language: &str) -> Vec<String> {
    let parts: Vec<&str> =
        language.split(['-', '_']).filter(|p| !p.is_empty() && p.len() <= 8 && p.chars().all(|c| c.is_ascii_alphanumeric())).take(4).collect();
    let mut out = Vec::new();
    for n in (1..=parts.len()).rev() {
        out.push(parts[..n].join("_"));
        out.push(parts[..n].join("-"));
    }
    // (Chinese: the folder names the country, the language its script first)
    if let (Some(first), Some(last)) = (parts.first(), parts.last()) {
        out.push(format!("{first}_{last}"));
    }
    out.dedup();
    out
}

/// Final Cut's standard shortcut set, from `resources` (the folder inside the app). It
/// has one per language, and they differ (zooming in is Command-= in English and
/// Command-+ in German): the one of the first of `languages` Final Cut comes in is the
/// one it uses. Without one of those, the English one.
pub fn standard(resources: &Path, languages: &[String]) -> Option<PathBuf> {
    let of_language = languages
        .iter()
        .take(50)
        .find_map(|language| folders_of(language).into_iter().map(|folder| resources.join(format!("{folder}.lproj"))).find(|folder| folder.is_dir()))
        .map(|folder| folder.join("Default.commandset"));
    let others = ["en.lproj/Default.commandset", "Base.lproj/Default.commandset", "Default.commandset"].iter().map(|f| resources.join(f));
    of_language.into_iter().chain(others).find(|f| f.is_file())
}

/// The languages the person prefers, the first first: the ones set for Final Cut Pro
/// alone when there are, otherwise the Mac's. Empty when macOS does not say.
pub fn languages() -> Vec<String> {
    ["com.apple.FinalCut", "-g"]
        .iter()
        .filter_map(|domain| std::process::Command::new("/usr/bin/defaults").args(["read", domain, "AppleLanguages"]).output().ok())
        .filter(|out| out.status.success() && out.stdout.len() <= 10_000)
        .map(|out| languages_in(&String::from_utf8_lossy(&out.stdout)))
        .find(|found| !found.is_empty())
        .unwrap_or_default()
}

/// The languages in what `defaults read … AppleLanguages` prints: a list in brackets,
/// one per line, with or without quotes.
fn languages_in(printed: &str) -> Vec<String> {
    printed
        .lines()
        .map(|line| line.trim().trim_end_matches(',').trim_matches('"'))
        .filter(|l| !l.is_empty() && l.len() <= 40 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .map(str::to_string)
        .take(50)
        .collect()
}

/// Makes the set: `base` (a set the person exported) or Final Cut's standard one from
/// `resources` (the folder inside the app) in the first of `languages` it has, with
/// keys for the commands that have none. `taken` are the keys Final Cut's menus show
/// (see `with_keys`). Written to `out` for Final Cut to import, and to CTnext's own copy
/// in `dir`. Gives how many commands got a key.
pub fn make(resources: &Path, base: Option<&Path>, out: &Path, dir: &Path, languages: &[String], taken: &[(String, String)]) -> Result<usize, String> {
    let base_file = base
        .map(Path::to_path_buf)
        .or_else(|| standard(resources, languages))
        .ok_or_else(|| t!("Final Cut Pro's standard shortcut set was not found").to_string())?;
    let base = read_plist(&base_file).ok_or_else(|| t!("This is not a shortcut set of Final Cut Pro").to_string())?;
    // With the set made here earlier in use in Final Cut, its menus show the keys that
    // set gave: they would all count as taken, and the new set would have few left.
    if read_plist(&kept(dir)).is_some_and(|ours| ours_shown(&ours, &base, taken) >= OURS_IN_USE) {
        return Err(
            t!("Final Cut Pro uses the set CTnext made before. Choose another set there first (Final Cut Pro → Command Sets), then make it again.").to_string()
        );
    }
    let commands: Vec<String> = read_plist(&resources.join("NSProCommands.plist"))
        .and_then(|v| v.as_object().map(|o| o.keys().cloned().collect()))
        .ok_or_else(|| t!("Final Cut Pro's list of commands was not found").to_string())?;
    let (set, added) = with_keys(&base, &commands, taken).ok_or_else(|| t!("This is not a shortcut set of Final Cut Pro").to_string())?;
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
        let (set, added) = with_keys(&base, &names(&["Copy", "NewLibrary", "Zebra", "ApplyAudioFades"]), &[]).unwrap();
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
        let one = with_keys(&base, &names(&["B", "A", "NewLibrary"]), &[]).unwrap().0;
        let other = with_keys(&base, &names(&["NewLibrary", "A", "B"]), &[]).unwrap().0;
        assert_eq!(one, other);
        // the commands the original profile needs go first
        assert_eq!(one["NewLibrary"]["characterString"], "a");
    }

    #[test]
    fn a_combination_that_is_in_use_is_not_given_out() {
        // the first free one is taken in the set, once as a capital with fewer keys held
        let taken =
            json!({ "X": { "characterString": "a", "modifiers": "shift option control" }, "Y": { "characterString": "B", "modifiers": "control option" } });
        let (set, _) = with_keys(&taken, &names(&["One", "Two"]), &[]).unwrap();
        let given: Vec<(String, String)> = ["One", "Two"]
            .iter()
            .map(|c| (set[c]["modifiers"].as_str().unwrap().to_string(), set[c]["characterString"].as_str().unwrap().to_string()))
            .collect();
        assert!(!given.contains(&("control option shift".into(), "a".into())));
        assert!(!given.contains(&("control option shift".into(), "b".into())));
        // a sign that needs Shift is its key with Shift: "{" is "[" with Shift
        let sign = json!({ "X": { "characterString": "{", "modifiers": "control option" }, "Y": { "characterString": "A", "modifiers": "control option" } });
        let (set, _) = with_keys(&sign, &many_names(60), &[]).unwrap();
        let uses = |key: &str| {
            set.as_object().unwrap().iter().any(|(c, v)| c.starts_with("Command") && v["modifiers"] == "control option shift" && v["characterString"] == key)
        };
        assert!(!uses("[") && !uses("a") && uses("b"));
        // and what macOS uses itself is never given out, however many commands ask
        let many: Vec<String> = (0..1000).map(|i| format!("Command{i}")).collect();
        let (full, added) = with_keys(&json!({}), &many, &[]).unwrap();
        assert!(added < many.len() && added > 100);
        for (held, key) in TAKEN {
            assert!(!full.as_object().unwrap().values().any(|v| v["modifiers"] == held && v["characterString"] == key), "{held} {key}");
        }
    }

    #[test]
    fn something_that_is_no_shortcut_set_is_refused_and_odd_names_are_left_out() {
        for bad in [json!(null), json!([1, 2]), json!("set"), json!(7)] {
            assert!(with_keys(&bad, &names(&["A"]), &[]).is_none());
        }
        // entries that are no keys stay, and take no combination
        let odd = json!({ "A": 5, "B": { "characterString": 3 }, "C": [null, "x"] });
        let (set, added) = with_keys(&odd, &names(&["A", "New", "", "with space", "<x>", &"n".repeat(500)]), &[]).unwrap();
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
        assert_eq!(make(&resources, None, &out, &own, &[], &[]), Ok(1));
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
        assert!(make(&dir.join("nowhere"), None, &dir.join("out.commandset"), &dir.join("own"), &[], &[]).is_err());
        assert!(make(&dir.join("nowhere"), Some(&bad), &dir.join("out.commandset"), &dir.join("own"), &[], &[]).is_err());
        assert!(!dir.join("out.commandset").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_key_the_menus_of_final_cut_show_is_not_given_out() {
        let base = json!({ "Copy": { "characterString": "c", "modifiers": "command" } });
        let key_of =
            |set: &Value| (set["NewLibrary"]["modifiers"].as_str().unwrap().to_string(), set["NewLibrary"]["characterString"].as_str().unwrap().to_string());
        let free = key_of(&with_keys(&base, &names(&["NewLibrary"]), &[]).unwrap().0);
        // the person gave that very key to a workspace (the menu shows it in any order,
        // capital or not)
        let shown = [(free.0.split(' ').rev().collect::<Vec<_>>().join(" "), free.1.clone())];
        let other = key_of(&with_keys(&base, &names(&["NewLibrary"]), &shown).unwrap().0);
        assert_ne!(other, free);
    }

    #[test]
    fn a_set_made_here_before_is_seen_when_final_cut_uses_it() {
        let base = json!({ "Copy": { "characterString": "c", "modifiers": "command" } });
        let (ours, added) = with_keys(&base, &many_names(20), &[]).unwrap();
        let shown: Vec<(String, String)> = ours
            .as_object()
            .unwrap()
            .iter()
            .filter(|(c, _)| c.starts_with("Command"))
            .map(|(_, v)| (v["modifiers"].as_str().unwrap().to_string(), v["characterString"].as_str().unwrap().to_string()))
            .collect();
        assert_eq!(ours_shown(&ours, &base, &shown), added);
        // the keys of the set it started from do not count, and neither does nonsense
        assert_eq!(ours_shown(&ours, &base, &[("command".into(), "c".into())]), 0);
        assert_eq!(ours_shown(&json!(3), &base, &shown), 0);
        assert_eq!(ours_shown(&ours, &json!([]), &shown), 0);
    }

    #[test]
    fn the_standard_set_is_the_one_of_the_language_final_cut_runs_in() {
        let dir = std::env::temp_dir().join(format!("ctnext-fcp-language-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for language in ["en", "de", "zh_CN"] {
            std::fs::create_dir_all(dir.join(format!("{language}.lproj"))).unwrap();
            std::fs::write(dir.join(format!("{language}.lproj/Default.commandset")), b"x").unwrap();
        }
        let of = |languages: &[&str]| {
            standard(&dir, &names(languages)).and_then(|f| f.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()))
        };
        assert_eq!(of(&["de-DE", "en-DE"]).as_deref(), Some("de.lproj"));
        assert_eq!(of(&["zh-Hans-CN"]).as_deref(), Some("zh_CN.lproj"));
        // a language Final Cut does not come in: the next one, and English in the end
        assert_eq!(of(&["nl-NL", "de"]).as_deref(), Some("de.lproj"));
        assert_eq!(of(&["nl-NL"]).as_deref(), Some("en.lproj"));
        assert_eq!(of(&[]).as_deref(), Some("en.lproj"));
        // a name that is no language leads nowhere else
        for odd in ["../de", "", "de/../../x", &"d".repeat(500)] {
            assert_eq!(of(&[odd]).as_deref(), Some("en.lproj"), "{odd:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_languages_macos_prints_are_read_and_anything_else_is_not() {
        assert_eq!(languages_in("(\n    \"de-DE\",\n    \"en-DE\"\n)\n"), names(&["de-DE", "en-DE"]));
        assert_eq!(languages_in("(\n    nl\n)"), names(&["nl"]));
        for odd in ["", "(\n)", "The domain/default pair does not exist", "(\n \"../x\"\n)"] {
            assert!(languages_in(odd).is_empty(), "{odd:?}");
        }
    }
}
