//! Premiere Pro's keyboard shortcut files (`.kys`): which key each Premiere command has, so
//! that the commands an original Premiere profile only names ("$PremierePro___Commands___
//! global_cmd.edit.copy") press the person's own shortcut. The file is XML; it is read
//! with a few plain searches, bounded, and anything odd in it is skipped.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The largest shortcut file read (Premiere's own are a few hundred KB).
const MAX_FILE: u64 = 4_000_000;
/// The most shortcuts taken from one file.
const MAX_ITEMS: usize = 20_000;
/// Premiere marks a key given as a character (`C`) with this bit.
const CHARACTER: u64 = 0x8000_0000;

/// Premiere's numbers for keys that are no character.
const SPECIAL: &[(u64, &str)] = &[
    (1, "space"),
    (2, "delete"),
    (3, "tab"),
    (4, "return"),
    (35, "forwarddelete"),
    (36, "home"),
    (37, "end"),
    (38, "pageup"),
    (39, "pagedown"),
    (42, "left"),
    (43, "right"),
    (44, "up"),
    (45, "down"),
];

/// A key of Premiere as a CTnext key name: a character (in small letters), F1–F12, or one
/// of the special keys. None for what CTnext can't press (the keypad, unknown numbers).
pub fn key_name(code: u64) -> Option<String> {
    if code & CHARACTER != 0 {
        let c = char::from_u32((code & !CHARACTER) as u32)?;
        // (a key of the numeric keypad carries another bit: the char is then out of range)
        return (c.is_ascii_graphic()).then(|| c.to_ascii_lowercase().to_string());
    }
    if (7..=18).contains(&code) {
        return Some(format!("f{}", code - 6));
    }
    SPECIAL.iter().find(|(n, _)| *n == code).map(|(_, name)| name.to_string())
}

/// The text between `<tag>` and `</tag>` in `s`, if both are there.
fn inside<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let start = s.find(&open)? + open.len();
    let end = s[start..].find(&format!("</{tag}>"))? + start;
    Some(s[start..end].trim())
}

/// One item of the file as a CTnext shortcut ("cmd+shift+e"), with its command.
fn item(body: &str) -> Option<(String, String)> {
    let command = inside(body, "commandname")?;
    if command.is_empty() || command.len() > 200 {
        return None;
    }
    let key = key_name(inside(body, "virtualkey")?.parse().ok()?)?;
    let mut parts: Vec<&str> = Vec::new();
    for (tag, name) in [("modifier.ctrl", "ctrl"), ("modifier.opt", "alt"), ("modifier.shift", "shift"), ("modifier.command", "cmd")] {
        if inside(body, tag) == Some("true") {
            parts.push(name);
        }
    }
    parts.push(&key);
    Some((command.to_string(), parts.join("+")))
}

/// The shortcuts of a `.kys` file: "context_command" → keys ("global_cmd.edit.copy" →
/// "cmd+c"), and also the command alone (the one of the "global" context, else the first).
/// A command with several shortcuts takes the first. Empty for what is no such file.
pub fn keys(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut alone: BTreeMap<String, (bool, String)> = BTreeMap::new();
    let mut rest = text;
    let mut n = 0;
    while let Some(at) = rest.find("<context.") {
        rest = &rest[at + "<context.".len()..];
        // (a context's name may hold dots: "com.adobe.dva.text")
        let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.').take(100).collect();
        // (one that is not closed is passed over: the next one is looked for after it)
        let Some(end) = rest.find(&format!("</context.{name}>")) else { continue };
        let block = &rest[..end];
        let mut items = block;
        while let Some(i) = items.find("<item.") {
            items = &items[i + "<item.".len()..];
            let Some(close) = items.find("</item.") else { break };
            if let Some((command, shortcut)) = item(&items[..close]) {
                out.entry(format!("{name}_{command}")).or_insert_with(|| shortcut.clone());
                let global = name == "global";
                match alone.get(&command) {
                    Some((true, _)) => {}
                    Some((false, _)) if !global => {}
                    _ => {
                        alone.insert(command, (global, shortcut));
                    }
                }
                n += 1;
                if n >= MAX_ITEMS {
                    break;
                }
            }
            items = &items[close..];
        }
        if n >= MAX_ITEMS {
            break;
        }
        rest = &rest[end..];
    }
    for (command, (_, shortcut)) in alone {
        out.entry(command).or_insert(shortcut);
    }
    out
}

/// The shortcut for a command of the original Premiere Pro plug-in
/// ("$PremierePro___Commands___global_cmd.edit.copy"): its own context's, else the
/// command's in another context.
///
/// The original plug-in's dials for going through the film (see `DIALS`) have no
/// command of their own: turning one presses the key of a command of Premiere each
/// step, and pressing it another (Premiere's standard keys when the file has none).
pub fn shortcut(keys: &BTreeMap<String, String>, raw: &str, direction: Option<i32>) -> Option<String> {
    if let Some((_, back, forward, press)) = DIALS.iter().find(|d| d.0 == raw) {
        let (command, standard) = match direction {
            Some(d) if d < 0 => *back,
            Some(_) => *forward,
            None => *press,
        };
        return Some(keys.get(command).cloned().unwrap_or_else(|| standard.to_string()));
    }
    let name = raw.strip_prefix("$PremierePro___Commands___")?;
    keys.get(name).or_else(|| keys.get(name.split_once('_').map_or(name, |(_, command)| command))).cloned()
}

/// The original plug-in's dial for going through the film a frame at a time.
pub const JOG_DIAL: &str = "$PremierePro___JogDial";

/// A command of Premiere and its standard key.
type Key = (&'static str, &'static str);
const PLAY: Key = ("cmd.transport.toggleplay", "space");

/// The original plug-in's dials for going through the film: what a step back, a step
/// forward and a press do. The shuttle plays: each step forward plays faster (or
/// slower backward), each step back the other way, as Premiere's own J and L keys do;
/// a press stops it (K).
const DIALS: [(&str, Key, Key, Key); 4] = [
    (JOG_DIAL, ("cmd.transport.step.back", "left"), ("cmd.transport.step.forward", "right"), PLAY),
    ("$PremierePro___Step1", ("cmd.transport.step.back", "left"), ("cmd.transport.step.forward", "right"), PLAY),
    ("$PremierePro___Step5", ("cmd.transport.step.back.five", "shift+left"), ("cmd.transport.step.forward.five", "shift+right"), PLAY),
    ("$PremierePro___ShuttleDial", ("cmd.transport.shuttle.left", "j"), ("cmd.transport.shuttle.right", "l"), ("cmd.transport.shuttle.stop", "k")),
];

/// Is this one of the original plug-in's dials for going through the film?
pub fn is_dial(raw: &str) -> bool {
    DIALS.iter().any(|d| d.0 == raw)
}

/// Reads a `.kys` file (at most `MAX_FILE`).
pub fn read(path: &Path) -> Result<BTreeMap<String, String>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    let found = keys(&String::from_utf8_lossy(&bytes));
    if found.is_empty() {
        return Err(t!("This is not a Premiere Pro shortcut file (.kys)").into());
    }
    Ok(found)
}

/// The shortcut file to go by on this Mac: the newest `.kys` in Premiere's folders under
/// Documents (Adobe/Premiere Pro/<version>/Profile-<name>/Mac). None without one.
pub fn file_here() -> Option<PathBuf> {
    let base = dirs::document_dir()?.join("Adobe").join("Premiere Pro");
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for version in std::fs::read_dir(base).into_iter().flatten().flatten().take(50) {
        for profile in std::fs::read_dir(version.path()).into_iter().flatten().flatten().take(50) {
            let mac = profile.path().join("Mac");
            for f in std::fs::read_dir(mac).into_iter().flatten().flatten().take(200) {
                let p = f.path();
                if p.extension().is_some_and(|e| e == "kys")
                    && let Ok(when) = f.metadata().and_then(|m| m.modified())
                    && best.as_ref().is_none_or(|(t, _)| when > *t)
                {
                    best = Some((when, p));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// The keys of the shortcut file on this Mac; empty without one.
pub fn keys_here() -> BTreeMap<String, String> {
    file_here().and_then(|f| read(&f).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jog_dial_steps_a_frame_with_the_files_keys_and_else_with_premieres_standard_ones() {
        let jog = |keys: &BTreeMap<String, String>| [Some(-1), Some(1), None].map(|d| shortcut(keys, JOG_DIAL, d));
        let none = BTreeMap::new();
        let [back, forward, play] = jog(&none);
        assert!(back.is_some() && forward.is_some() && play.is_some(), "works without a shortcut file");
        assert_ne!(back, forward);
        // a file that gives stepping back another key: that key, the others as before
        let own = BTreeMap::from([("cmd.transport.step.back".to_string(), "shift+j".to_string())]);
        assert_eq!(jog(&own), [Some("shift+j".to_string()), forward, play]);
    }

    #[test]
    fn every_dial_for_going_through_the_film_turns_two_ways_and_the_shuttle_stops_on_its_own_key() {
        let none = BTreeMap::new();
        let of = |raw: &str| [Some(-1), Some(1), None].map(|d| shortcut(&none, raw, d));
        for (raw, ..) in DIALS {
            assert!(is_dial(raw));
            let [back, forward, press] = of(raw);
            assert!(back.is_some() && forward.is_some() && press.is_some(), "{raw}");
            assert_ne!(back, forward, "{raw}");
        }
        // five frames is another step than one, and the shuttle's press is not play
        assert_ne!(of("$PremierePro___Step5")[0], of("$PremierePro___Step1")[0]);
        assert_ne!(of("$PremierePro___ShuttleDial")[2], of(JOG_DIAL)[2]);
        assert!(!is_dial("$PremierePro___Zoom") && shortcut(&none, "$PremierePro___Zoom", Some(1)).is_none());
    }

    const FILE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<PremiereData Version="3"><shortcuts Version="6"><platform>macintosh</platform><mode.Edit Version="1">
<context.global Version="1"><itemcount>3</itemcount>
<item.0 Version="1"><virtualkey>2147483715</virtualkey><modifier.command>true</modifier.command><modifier.opt>false</modifier.opt><modifier.shift>false</modifier.shift><modifier.ctrl>false</modifier.ctrl><commandname>cmd.edit.copy</commandname></item.0>
<item.1 Version="1"><virtualkey>2147483717</virtualkey><modifier.command>true</modifier.command><modifier.shift>true</modifier.shift><commandname>cmd.clip.enable</commandname></item.1>
<item.2 Version="1"><virtualkey>42</virtualkey><modifier.command>false</modifier.command><commandname>cmd.history.step.backward</commandname></item.2>
<item.3 Version="1"><commandname>cmd.clip.autocolor</commandname></item.3>
</context.global>
<context.com.adobe.dva.text Version="1"><item.0 Version="1"><virtualkey>45</virtualkey><modifier.shift>true</modifier.shift><commandname>cmd.text.select.prev.line</commandname></item.0></context.com.adobe.dva.text>
<context.color Version="1"><item.0 Version="1"><virtualkey>8</virtualkey><commandname>cmd.color.autotone</commandname></item.0></context.color>
</mode.Edit></shortcuts></PremiereData>"#;

    /// A shortcut file gives each command its keys, by context and by itself; a command
    /// without a key gets none.
    #[test]
    fn a_premiere_shortcut_file_gives_each_command_its_keys() {
        let k = keys(FILE);
        assert_eq!(shortcut(&k, "$PremierePro___Commands___global_cmd.edit.copy", None).as_deref(), Some("cmd+c"));
        assert_eq!(shortcut(&k, "$PremierePro___Commands___global_cmd.clip.enable", None).as_deref(), Some("shift+cmd+e"));
        assert_eq!(shortcut(&k, "$PremierePro___Commands___global_cmd.history.step.backward", None).as_deref(), Some("left"));
        assert_eq!(shortcut(&k, "$PremierePro___Commands___color_cmd.color.autotone", None).as_deref(), Some("f2"), "after a context with dots in its name");
        assert_eq!(shortcut(&k, "$PremierePro___Commands___text_cmd.text.select.prev.line", None).as_deref(), Some("shift+down"));
        // a profile that names another context: the command's key all the same
        assert_eq!(shortcut(&k, "$PremierePro___Commands___timeline_cmd.edit.copy", None).as_deref(), Some("cmd+c"));
        assert_eq!(shortcut(&k, "$PremierePro___Commands___global_cmd.clip.autocolor", None), None);
        assert_eq!(shortcut(&k, "$PremierePro___JsxEffectAdjustment___motionPositionX1", None), None);
    }

    /// Premiere's key numbers: characters, F-keys and the special keys; the keypad and
    /// unknown numbers give none (CTnext can't press those as Premiere means them).
    #[test]
    fn premiere_key_numbers_become_key_names() {
        assert_eq!(key_name(0x8000_0043).as_deref(), Some("c"));
        assert_eq!(key_name(0x8000_002C).as_deref(), Some(","));
        assert_eq!(key_name(7).as_deref(), Some("f1"));
        assert_eq!(key_name(18).as_deref(), Some("f12"));
        assert_eq!(key_name(45).as_deref(), Some("down"));
        assert_eq!(key_name(0x8000_0000 | 0x4000_0031), None, "a keypad key");
        assert_eq!(key_name(0), None);
        assert_eq!(key_name(5), None);
    }

    /// A damaged, cut-off or huge file gives fewer shortcuts or none, never a crash or a
    /// hang (rule 18).
    #[test]
    fn a_damaged_shortcut_file_gives_fewer_keys_never_a_crash() {
        crate::util::hostile::must_finish("premiere kys", || {
            for bytes in crate::util::hostile::variants(FILE.as_bytes()) {
                let _ = keys(&String::from_utf8_lossy(&bytes));
            }
            let many = format!("<context.global Version=\"1\">{}</context.global>", FILE.repeat(2000));
            assert!(keys(&many).len() <= MAX_ITEMS * 2);
            assert!(keys("<context.").is_empty());
            assert!(
                keys("<context.global><item.0><virtualkey>99999999999999999999</virtualkey><commandname>x</commandname></item.0></context.global>").is_empty()
            );
        });
    }
}
