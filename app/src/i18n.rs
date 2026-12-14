//! Languages. The texts in the code are English; `t!("…")` looks up the text in the
//! chosen language and falls back to English when a translation is missing.
//!
//! A translation is a JSON file `{ "English text": "translated text", … }` with the
//! language's own name under `"_language"`. Built in: Dutch (`locales/nl.json`) and
//! German (`locales/de.json`). More can be added without building CTnext: put
//! `<code>.json` (e.g. `fr.json`) in
//! `~/Library/Application Support/CTnext/locales/`.
//!
//! Placeholders are names in braces, the same in every language:
//! `t!("Saved {n} profiles", n = count)`.

use std::collections::HashMap;
use std::sync::OnceLock;

/// The languages that come with CTnext: (code, translation file).
const BUILT_IN: &[(&str, &str)] = &[("nl", include_str!("../locales/nl.json")), ("de", include_str!("../locales/de.json"))];

static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
static CODE: OnceLock<String> = OnceLock::new();

/// The code of the language in use ("en", "nl"…).
pub fn code() -> &'static str {
    CODE.get().map(String::as_str).unwrap_or("en")
}

/// Looks up a text (English) in the chosen language.
pub fn tr(english: &'static str) -> &'static str {
    TABLE.get().and_then(|t| t.get(english).copied()).unwrap_or(english)
}

/// Fills in the `{name}` placeholders of a text, in one pass over the text itself:
/// what is filled in is never looked at again, so a link or path that happens to
/// contain "{title}" is shown exactly as it is.
pub fn fill(text: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let arg = after.find('}').and_then(|close| args.iter().find(|(n, _)| *n == &after[..close]).map(|(_, v)| (v, close)));
        match arg {
            Some((value, close)) => {
                out.push_str(&value.to_string());
                rest = &after[close + 1..];
            }
            // not a placeholder of this text: keep the brace as it is
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A message that came from elsewhere (the Lightroom plug-in) in English: translated
/// whole, or the part before ": " (the rest is a name, a path...).
pub fn tr_message(text: &str) -> String {
    let Some(t) = TABLE.get() else { return text.to_string() };
    if let Some(x) = t.get(text) {
        return x.to_string();
    }
    match text.split_once(": ") {
        Some((head, rest)) => match t.get(head) {
            Some(x) => format!("{x}: {rest}"),
            None => text.to_string(),
        },
        None => text.to_string(),
    }
}

/// The language codes that can be chosen, with their own names ("English" first).
pub fn available() -> Vec<(String, String)> {
    let mut out = vec![("en".to_string(), "English".to_string())];
    for (code, json) in BUILT_IN {
        out.push((code.to_string(), language_name(json).unwrap_or_else(|| code.to_string())));
    }
    for (code, json) in user_files() {
        if !out.iter().any(|(c, _)| *c == code) {
            let name = language_name(&json).unwrap_or_else(|| code.clone());
            out.push((code, name));
        }
    }
    out
}

fn language_name(json: &str) -> Option<String> {
    serde_json::from_str::<HashMap<String, String>>(json).ok()?.remove("_language")
}

fn user_dir() -> std::path::PathBuf {
    dirs::config_dir().unwrap_or_default().join("CTnext").join("locales")
}

/// Translation files the person added: (code, contents).
fn user_files() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(user_dir()).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "json")
            && let (Some(code), Ok(text)) = (p.file_stem().and_then(|s| s.to_str()), std::fs::read_to_string(&p))
            && text.len() < 2_000_000
        {
            out.push((code.to_string(), text));
        }
    }
    out
}

/// The language of macOS ("nl" for Nederlands), from the first preferred language.
pub fn system_language() -> String {
    if let Ok(out) = std::process::Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output()
        && let Some(first) = first_language(&String::from_utf8_lossy(&out.stdout))
    {
        return first;
    }
    std::env::var("LANG").ok().and_then(|l| l.get(..2).map(str::to_lowercase)).unwrap_or_else(|| "en".into())
}

/// The first language of `defaults read -g AppleLanguages`: "(\n    \"nl-NL\"\n)" or,
/// for a plain code, "(\n    nl,\n    \"en-NL\"\n)" (`defaults` quotes only some).
fn first_language(listing: &str) -> Option<String> {
    let first = listing.trim().trim_start_matches('(').split(',').next()?.trim().trim_matches(['"', ')', ' ', '\n']).trim();
    let code = first.split(['-', '_']).next()?.to_lowercase();
    (!code.is_empty() && code.chars().all(|c| c.is_ascii_alphabetic())).then_some(code)
}

/// Whether this choice of language ("" = the one of macOS) is another one than CTnext
/// speaks now, so that it takes a restart to show.
pub fn needs_restart(choice: &str) -> bool {
    let wanted = if choice.is_empty() { system_language() } else { choice.to_string() };
    wanted != code()
}

/// Chooses the language once, at start-up ("" = the one of macOS). Changing it takes
/// a restart.
pub fn init(choice: &str) {
    let code = if choice.is_empty() { system_language() } else { choice.to_string() };
    let json =
        user_files().into_iter().find(|(c, _)| *c == code).map(|(_, j)| j).or_else(|| BUILT_IN.iter().find(|(c, _)| *c == code).map(|(_, j)| j.to_string()));
    let table = json.and_then(|j| serde_json::from_str::<HashMap<String, String>>(&j).ok()).unwrap_or_default();
    let leaked: HashMap<&'static str, &'static str> =
        table.into_iter().filter(|(k, _)| k != "_language").map(|(k, v)| (&*Box::leak(k.into_boxed_str()), &*Box::leak(v.into_boxed_str()))).collect();
    let _ = TABLE.set(leaked);
    let _ = CODE.set(code);
}

/// `t!("English text")` → the text in the chosen language (&'static str);
/// `t!("Saved {n} profiles", n = count)` → with the placeholders filled in (String).
#[macro_export]
macro_rules! t {
    ($s:literal) => { $crate::i18n::tr($s) };
    ($s:literal, $($k:ident = $v:expr),+ $(,)?) => {
        $crate::i18n::fill($crate::i18n::tr($s), &[$((stringify!($k), &$v as &dyn std::fmt::Display)),+])
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_first_language_of_macos_is_read_quoted_or_not() {
        assert_eq!(super::first_language("(\n    \"nl-NL\"\n)").as_deref(), Some("nl"));
        assert_eq!(super::first_language("(\n    nl,\n    \"en-NL\"\n)").as_deref(), Some("nl"));
        assert_eq!(super::first_language("(\n    \"en-GB\",\n    nl\n)").as_deref(), Some("en"));
        assert_eq!(super::first_language("(\n)"), None);
    }

    use std::collections::{BTreeSet, HashMap};

    fn placeholders(s: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            let Some(j) = rest[i..].find('}') else { break };
            out.insert(rest[i + 1..i + j].to_string());
            rest = &rest[i + j + 1..];
        }
        out
    }

    /// Every file under src/, also in its folders (a module may be a folder of files).
    fn source_files() -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        let mut dirs = vec![std::path::PathBuf::from("src")];
        while let Some(dir) = dirs.pop() {
            for f in std::fs::read_dir(&dir).unwrap().flatten() {
                if f.path().is_dir() { dirs.push(f.path()) } else { out.push(f.path()) }
            }
        }
        assert!(out.len() > 30, "the sources were not found");
        out
    }

    /// Every text in the code has a translation with the same placeholders in each
    /// language that comes with CTnext, and no translation file has anything the code no
    /// longer uses.
    #[test]
    fn every_text_is_translated() {
        for (code, json) in super::BUILT_IN {
            every_text_is_in(code, json);
        }
    }

    fn every_text_is_in(code: &str, json: &str) {
        let nl: HashMap<String, String> = serde_json::from_str(json).unwrap_or_else(|e| panic!("{code}.json is not valid JSON: {e}"));
        let mut used = BTreeSet::new();
        let mut missing = Vec::new();
        for p in source_files() {
            // (this file only explains t! in its comments)
            if p.extension().is_none_or(|x| x != "rs") || p.ends_with("i18n.rs") {
                continue;
            }
            let src = std::fs::read_to_string(&p).unwrap();
            let mut rest = src.as_str();
            while let Some(i) = rest.find("t!(") {
                // the text may start on the next line (cargo fmt wraps a long call)
                let Some(after) = rest[i + 3..].trim_start().strip_prefix('"') else {
                    rest = &rest[i + 3..];
                    continue;
                };
                // the literal up to the closing quote that is not escaped
                let mut end = 0;
                let b = after.as_bytes();
                while end < b.len() && !(b[end] == b'"' && (end == 0 || b[end - 1] != b'\\')) {
                    end += 1;
                }
                let lit = after[..end].replace("\\\"", "\"").replace("\\n", "\n").replace("\\\\", "\\");
                // "t!(" also ends other macro names (e.g. "assert!(")
                let word_before = rest[..i].chars().last().is_some_and(|c| c.is_alphanumeric() || c == '_');
                if !word_before {
                    used.insert(lit.clone());
                    match nl.get(&lit) {
                        None => missing.push(format!("{}: {lit}", p.display())),
                        Some(x) => assert_eq!(placeholders(&lit), placeholders(x), "{code}: placeholders differ: {lit} → {x}"),
                    }
                }
                rest = &after[end..];
            }
        }
        for (k, v) in &nl {
            if k == "_language" {
                continue;
            }
            assert!(!v.is_empty(), "{code}: empty translation: {k}");
        }
        assert!(missing.is_empty(), "no translation in {code}.json for:\n{}", missing.join("\n"));
        // a translation is in use when its English text is anywhere in the code as a
        // literal (also in lists translated with tr(), and in the Lightroom plug-in)
        let mut all = String::new();
        for p in source_files() {
            all.push_str(&std::fs::read_to_string(p).unwrap_or_default());
        }
        all.push_str(&std::fs::read_to_string("lightroom/CTnext.lrplugin/Init.lua").unwrap_or_default());
        // (and in CTnext's plug-in for Premiere Pro, whose messages the log translates)
        all.push_str(&std::fs::read_to_string("premiere/CTnext/index.js").unwrap_or_default());
        let quoted = |k: &str| {
            let esc = k.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
            let lua = k.replace('\'', "\\'");
            // the plug-in writes "Message: " followed by a name
            all.contains(&format!("\"{esc}\"")) || all.contains(&format!("'{lua}'")) || all.contains(&format!("'{lua}: '"))
        };
        let unused: Vec<&String> = nl.keys().filter(|k| *k != "_language" && !used.contains(*k) && !quoted(k)).collect();
        assert!(unused.is_empty(), "{code}.json: not used any more: {unused:?}");
    }

    #[test]
    fn placeholders_are_filled_in() {
        assert_eq!(super::fill("Saved {n} of {m}", &[("n", &2), ("m", &"3")]), "Saved 2 of 3");
        // what is filled in stays as it is, also when it looks like a placeholder
        let shown = super::fill(
            "Raycast link: {link}{p0}   (named \"{title}\")",
            &[("link", &"raycast://x?a={title}&b={p0}"), ("p0", &" with q={link}"), ("title", &"Volume")],
        );
        assert_eq!(shown, "Raycast link: raycast://x?a={title}&b={p0} with q={link}   (named \"Volume\")");
        assert_eq!(super::fill("Script: {path}", &[("path", &"/tmp/{name}.sh")]), "Script: /tmp/{name}.sh");
        assert_eq!(super::fill("{a} {unknown} {", &[("a", &1)]), "1 {unknown} {");
    }
}
