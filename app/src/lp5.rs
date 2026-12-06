//! Reads a profile exported from the original Loupedeck software (`.lp5`: a zip with
//! `ProfileInfo.json`) into the parts CTnext's Lightroom import understands: touch
//! key pages, knob pages, wheel pages and workspaces per mode, own actions, macros and
//! the fixed buttons. Nothing of it is built into CTnext: it is the person's own file.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;

/// One part of the original profile.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Part {
    /// The mode it belongs to ("Develop", "Crop Overlay"…; "Algemeen" for the rest).
    pub mode: String,
    /// What it is: "Schermtoetsen", "Draaiknoppen", "Wiel", "Werkruimten",
    /// "Eigen actie", "Macro" or "Vaste knoppen" (names the import code goes by).
    pub kind: String,
    pub name: String,
    /// The original's own description of it.
    pub raw: Value,
}

/// An imported original profile.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Original {
    pub name: String,
    /// The plug-in it was made for ("Lightroom" for Lightroom Classic).
    pub plugin: String,
    /// The name of the app it was made for, as the original showed it ("Final Cut Pro");
    /// empty when the file does not say.
    #[serde(default)]
    pub app: String,
    /// The app's fixed name for macOS ("com.blackmagic-design.davinciresolve"), when
    /// the file gives one; empty otherwise.
    #[serde(default)]
    pub bundle: String,
    /// The pictures the person put on controls, as the file holds them: the command of
    /// the control (in small letters) and the picture, a PNG. Not kept in the settings.
    #[serde(skip)]
    pub pictures: std::collections::BTreeMap<String, Vec<u8>>,
    /// The workspace its Home button goes to (the workspace's id); empty when the file
    /// does not say.
    #[serde(default)]
    pub home: String,
    pub parts: Vec<Part>,
}

/// The mode names of the original (as its editor showed them).
const MODES: &[(&str, &str)] = &[
    ("loupe", "Develop"),
    ("crop", "Crop Overlay"),
    ("dust", "Remove"),
    ("redeye", "Red Eye Correction"),
    ("upright", "Guided Upright"),
    ("white_balance", "White Balance Selector"),
    ("defringe_color", "Fringe Color Selector"),
    ("hue_target", "Target Adjustment"),
    ("library", "Library"),
    ("map", "Map"),
    ("book", "Book"),
    ("slideshow", "Slideshow"),
    ("print", "Print"),
    ("web", "Web"),
    ("masking", "Masking"),
];

/// The most pictures taken from a profile, and the largest of them and all together.
const MAX_PICTURES: usize = 500;
const MAX_PICTURE: u64 = 2_000_000;
const MAX_ALL_PICTURES: u64 = 40_000_000;

/// The command a picture in the file is for, from the picture's name: the file writes
/// signs a file name cannot hold as "%7C" (that is "|"). In small letters, as the file
/// is not sure of its capitals ("$@generic", "$@Generic").
fn picture_command(entry: &str) -> Option<String> {
    let name = entry.strip_prefix("ActionImages/")?.strip_suffix(".png")?;
    if name.is_empty() || name.len() > 300 || name.contains('/') {
        return None;
    }
    let bytes = name.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| name.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok().map(|n| n.to_lowercase())
}

/// The largest ProfileInfo.json taken in.
const MAX_SIZE: u64 = 50_000_000;

/// Reads an `.lp5` file.
pub fn read(path: &std::path::Path) -> Result<Original, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| t!("This is not a Loupedeck profile (.lp5)").to_string())?;
    let entry = zip.by_name("ProfileInfo.json").map_err(|_| t!("This is not a Loupedeck profile (.lp5)").to_string())?;
    if entry.size() > MAX_SIZE {
        return Err(t!("This profile is too large").into());
    }
    let mut text = String::new();
    entry.take(MAX_SIZE).read_to_string(&mut text).map_err(|e| e.to_string())?;
    let mut original = from_profile_info(&text)?;
    // the app's name is in a small file of its own; without it the import still works
    if let Ok(entry) = zip.by_name("ApplicationInfo.json") {
        let mut info = String::new();
        if entry.take(1_000_000).read_to_string(&mut info).is_ok()
            && let Ok(v) = serde_json::from_str::<Value>(info.trim_start_matches('\u{feff}'))
        {
            original.app = v["displayName"].as_str().unwrap_or("").chars().take(80).collect();
            // (a fixed name is letters, digits, dots and dashes, with a dot in it)
            let id = v["processOrBundleName"].as_str().unwrap_or("");
            if id.len() <= 120 && id.contains('.') && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') {
                original.bundle = id.to_string();
            }
        }
    }
    // the pictures the person put on controls (a damaged or huge one is left out)
    let names: Vec<String> =
        zip.file_names().filter_map(|n| n.ok()).filter(|n| n.starts_with("ActionImages/")).take(MAX_PICTURES).map(|n| n.to_string()).collect();
    let mut room = MAX_ALL_PICTURES;
    for name in names {
        let Some(command) = picture_command(&name) else { continue };
        let Ok(entry) = zip.by_name(&name) else { continue };
        if entry.size() == 0 || entry.size() > MAX_PICTURE.min(room) {
            continue;
        }
        let mut bytes = Vec::new();
        if entry.take(MAX_PICTURE).read_to_end(&mut bytes).is_ok() {
            room = room.saturating_sub(bytes.len() as u64);
            original.pictures.insert(command, bytes);
        }
    }
    Ok(original)
}

/// The parts of a `ProfileInfo.json`, in the order the import expects.
pub fn from_profile_info(text: &str) -> Result<Original, String> {
    let info: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let mut parts = Vec::new();
    let name_of = |v: &Value| v["displayName"].as_str().unwrap_or("").to_string();
    for mode in info["layout"]["layoutModes"].as_array().into_iter().flatten() {
        let id = mode["modeName"].as_str().unwrap_or("");
        let label = MODES.iter().find(|(m, _)| *m == id).map(|(_, l)| l.to_string()).unwrap_or_else(|| id.to_string());
        for (section, kind) in [("touchPages", "Schermtoetsen"), ("encoderPages", "Draaiknoppen"), ("wheelPages", "Wiel"), ("workspaces", "Werkruimten")] {
            for page in mode[section].as_array().into_iter().flatten() {
                parts.push(Part { mode: label.clone(), kind: kind.into(), name: name_of(page), raw: without_types(page) });
            }
        }
    }
    for (key, name) in [("roundPage", "Ronde knoppen"), ("squarePage", "Vierkante knoppen")] {
        let page = &info["layout"][key];
        if !page.is_null() {
            parts.push(Part { mode: "Algemeen".into(), kind: "Vaste knoppen".into(), name: name.into(), raw: without_types(page) });
        }
    }
    for (section, kind) in [("macroCommands", "Macro"), ("macroAdjustments", "Draaimacro"), ("profileActions", "Eigen actie")] {
        for a in info[section].as_array().into_iter().flatten() {
            parts.push(Part { mode: "Algemeen".into(), kind: kind.into(), name: name_of(a), raw: without_types(a) });
        }
    }
    if parts.is_empty() {
        return Err(t!("This Loupedeck profile has nothing CTnext can take over").into());
    }
    Ok(Original {
        name: info["displayName"].as_str().unwrap_or("Loupedeck").to_string(),
        plugin: info["nativePluginName"].as_str().unwrap_or("").to_string(),
        app: String::new(),
        bundle: String::new(),
        pictures: Default::default(),
        // (several modes: the first one is the app's main mode)
        home: info["layout"]["layoutModes"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|m| m["homeWorkspaceName"].as_str())
            .unwrap_or("")
            .chars()
            .take(80)
            .collect(),
        parts,
    })
}

/// The original's description without its ".NET type" notes.
fn without_types(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.iter().filter(|(k, _)| *k != "$type").map(|(k, v)| (k.clone(), without_types(v))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(without_types).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_an_original_profile_are_read_in_the_order_it_shows_them() {
        let info = r#"{"$type":"x","displayName":"Test","nativePluginName":"Lightroom",
            "layout":{"layoutModes":[{"modeName":"loupe","touchPages":[{"$type":"p","name":"A","displayName":"Keys","controls":[{"$type":"c","x":1}]}],
                "encoderPages":[],"wheelPages":[{"name":"W","displayName":"Wheel"}],"workspaces":null}],
              "roundPage":{"name":"R","displayName":"","controls":[]},"squarePage":null},
            "profileActions":[{"name":"P","displayName":"Mine"}],"macroCommands":[]}"#;
        let o = from_profile_info(info).unwrap();
        assert_eq!((o.name.as_str(), o.plugin.as_str()), ("Test", "Lightroom"));
        let seen: Vec<(&str, &str, &str)> = o.parts.iter().map(|p| (p.mode.as_str(), p.kind.as_str(), p.name.as_str())).collect();
        assert_eq!(
            seen,
            [
                ("Develop", "Schermtoetsen", "Keys"),
                ("Develop", "Wiel", "Wheel"),
                ("Algemeen", "Vaste knoppen", "Ronde knoppen"),
                ("Algemeen", "Eigen actie", "Mine")
            ]
        );
        // the .NET notes are gone, also deeper down
        assert_eq!(o.parts[0].raw, serde_json::json!({"name":"A","displayName":"Keys","controls":[{"x":1}]}));
        assert!(from_profile_info("{}").is_err());
    }
}

#[cfg(test)]
mod against_the_old_export {
    /// A person's own .lp5 reads exactly as the export an earlier CTnext made of it: same
    /// parts, order, names and descriptions. Both are the person's own files, so neither
    /// is in the repository: CTNEXT_LP5 and CTNEXT_OLD_EXPORT say where they are.
    #[test]
    #[ignore = "needs a person's own files; run by hand: CTNEXT_LP5=… CTNEXT_OLD_EXPORT=… cargo test -- --ignored"]
    fn own_lp5_matches_the_old_export() {
        let (Ok(lp5), Ok(export)) = (std::env::var("CTNEXT_LP5"), std::env::var("CTNEXT_OLD_EXPORT")) else { return };
        let o = super::read(std::path::Path::new(&lp5)).unwrap();
        let old: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(export).unwrap()).unwrap();
        let old = old["entries"].as_array().unwrap();
        assert_eq!(o.parts.len(), old.len());
        for (p, e) in o.parts.iter().zip(old) {
            assert_eq!(
                (p.mode.as_str(), p.kind.as_str(), p.name.as_str()),
                (e["mode"].as_str().unwrap(), e["kind"].as_str().unwrap(), e["name"].as_str().unwrap())
            );
            let raw: serde_json::Value = serde_json::from_str(e["text"].as_str().unwrap().split_once("Exacte gegevens:\n").unwrap().1).unwrap();
            assert_eq!(p.raw, raw, "{}", p.name);
        }
        println!("LP5 OK: {} parts", o.parts.len());
    }

    /// A damaged ProfileInfo.json from a .lp5 gives an error or parts, never a crash (rule 18).
    #[test]
    fn damaged_originals_are_survived() {
        crate::util::hostile::must_finish("lp5", || {
            let info = r#"{"$type":"x","displayName":"Test","nativePluginName":"Lightroom",
                "layout":{"layoutModes":[{"modeName":"loupe","touchPages":[{"$type":"p","name":"A","displayName":"Keys","controls":[{"$type":"c","x":1}]}],
                    "encoderPages":[],"wheelPages":[{"name":"W","displayName":"Wheel"}],"workspaces":null}],
                  "roundPage":{"name":"R","displayName":"","controls":[]},"squarePage":null},
                "profileActions":[{"name":"P","displayName":"Mine"}],"macroCommands":[]}"#;
            for bytes in crate::util::hostile::variants(info.as_bytes()) {
                let _ = super::from_profile_info(&String::from_utf8_lossy(&bytes));
            }
            // and as a file that is no zip at all, or a cut-off one
            let path = std::env::temp_dir().join(format!("ctnext-hostile-{}.lp5", std::process::id()));
            for bytes in crate::util::hostile::variants(b"PK\x03\x04 not really a zip") {
                let _ = std::fs::write(&path, &bytes);
                assert!(super::read(&path).is_err());
            }
            let _ = std::fs::remove_file(&path);
        });
    }

    /// A real-shaped .lp5 cut off anywhere or damaged gives an error or a profile, never a
    /// crash or a hang; one whose ProfileInfo.json is larger than MAX_SIZE is refused
    /// without reading it in (rule 18).
    #[test]
    fn a_cut_off_damaged_or_oversized_lp5_is_refused() {
        use std::io::Write;
        fn lp5(info: &[u8]) -> Vec<u8> {
            let mut file = Vec::new();
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut file));
            zip.start_file("ProfileInfo.json", zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(info).unwrap();
            zip.finish().unwrap();
            file
        }
        let info = std::fs::read("data/example-profile.json").unwrap();
        let good = lp5(&info);
        let path = std::env::temp_dir().join(format!("ctnext-hostile-real-{}.lp5", std::process::id()));
        std::fs::write(&path, &good).unwrap();
        assert!(super::read(&path).is_ok());
        let p = path.clone();
        crate::util::hostile::must_finish("lp5 file", move || {
            for bytes in crate::util::hostile::variants(&good) {
                let _ = std::fs::write(&p, &bytes);
                let _ = super::read(&p);
            }
        });
        let huge = lp5(&vec![b' '; super::MAX_SIZE as usize + 1]);
        std::fs::write(&path, &huge).unwrap();
        let read = super::read(&path);
        let _ = std::fs::remove_file(&path);
        assert!(read.is_err());
    }

    /// The pictures in a file come from outside: an empty one, one that is too large and
    /// one with a name that is no command are left out, and the profile is still read.
    #[test]
    fn odd_pictures_in_a_file_are_left_out_and_the_rest_is_read() {
        use std::io::Write;
        let info = r#"{"displayName":"Test","nativePluginName":"X","layout":{"layoutModes":[{"modeName":"m","touchPages":[{"$type":"p","name":"A","displayName":"Keys","controls":[{"$type":"c","x":1}]}],"encoderPages":[],"wheelPages":[]}]}}"#;
        let too_large = vec![0u8; super::MAX_PICTURE as usize + 1];
        let long_name = format!("ActionImages/{}.png", "a".repeat(400));
        let entries: [(&str, &[u8]); 8] = [
            ("ProfileInfo.json", info.as_bytes()),
            ("ActionImages/Good%7CName.png", b"bytes"),
            ("ActionImages/empty.png", b""),
            ("ActionImages/large.png", &too_large),
            ("ActionImages/deeper/inside.png", b"bytes"),
            ("ActionImages/no-picture.txt", b"bytes"),
            // (what "%FF" stands for is no text; a "%" without two hex digits stays as it is)
            ("ActionImages/bad%FF.png", b"bytes"),
            (&long_name, b"bytes"),
        ];
        let mut file = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut file));
            for (name, bytes) in entries {
                zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(bytes).unwrap();
            }
            zip.finish().unwrap();
        }
        let path = std::env::temp_dir().join(format!("ctnext-odd-pictures-{}.lp5", std::process::id()));
        std::fs::write(&path, &file).unwrap();
        let original = super::read(&path);
        let _ = std::fs::remove_file(&path);
        let original = original.unwrap();
        assert_eq!(original.pictures.keys().collect::<Vec<_>>(), ["good|name"]);
        assert_eq!(super::picture_command("ActionImages/50%.png").as_deref(), Some("50%"));
    }
}
