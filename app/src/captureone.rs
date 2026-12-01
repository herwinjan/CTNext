//! Capture One's commands for an original profile.
//!
//! The original plug-in for Capture One works with keys: it puts a shortcut set of its
//! own in Capture One's folder, in which Capture One's commands (also "exposure up" and
//! "exposure down") have a key, and presses those. An original profile only names the
//! plug-in's commands. This reads that shortcut set where the person still has it, and
//! knows which of Capture One's commands a plug-in command means. That table is our
//! own, made from the names on both sides; nothing here was tried with Capture One.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The most commands read from a set.
const MAX_COMMANDS: usize = 5_000;

/// What the plug-in had on a dial, as the two commands of Capture One that do it one
/// step at a time: (the plug-in's name, turning left, turning right). Most of
/// Capture One's are "decrease…" and "increase…" of one name: see `STEPPED`.
const TURN: [(&str, &str, &str); 3] = [
    ("CursorToolBrushSizeAdjustment", "smallerBrush", "biggerBrush"),
    ("CursorToolBrushHardnessAdjustment", "lessHardness", "moreHardness"),
    ("LayerNavigationAdjustment", "selectNextLocalAdjustmentLayerUp", "selectNextLocalAdjustmentLayerDown"),
];

/// Dials of which Capture One has a "decrease<name>" and an "increase<name>": (the
/// plug-in's name, Capture One's name).
const STEPPED: [(&str, &str); 34] = [
    ("Temperature", "WBKelvin"),
    ("Tint", "WBTint"),
    ("Exposure", "Exposure"),
    ("Contrast", "Contrast"),
    ("Brightness", "Brightness"),
    ("Saturation", "Saturation"),
    ("Highlights", "HDRHighlight"),
    ("Shadows", "HDRShadow"),
    ("White", "HDRWhite"),
    ("Black", "HDRBlack"),
    ("Clarity", "Clarity"),
    ("Structure", "ClarityStructure"),
    ("Sharpening", "USMAmount"),
    ("NoiseReduction", "NRLuminance"),
    ("NoiseReductionColor", "NRColor"),
    ("ColorBalanceMasterHue", "ColorBalanceHue"),
    ("ColorBalanceMasterSaturation", "ColorBalanceSaturation"),
    ("ColorBalanceHighlightHue", "ColorBalanceHighlightHue"),
    ("ColorBalanceHighlightSaturation", "ColorBalanceHighlightSaturation"),
    ("ColorBalanceHighlightLight", "ColorBalanceHighlightLightness"),
    ("ColorBalanceMidtoneHue", "ColorBalanceMidtoneHue"),
    ("ColorBalanceMidtoneSaturation", "ColorBalanceMidtoneSaturation"),
    ("ColorBalanceMidtoneLight", "ColorBalanceMidtoneLightness"),
    ("ColorBalanceShadowHue", "ColorBalanceShadowHue"),
    ("ColorBalanceShadowSaturation", "ColorBalanceShadowSaturation"),
    ("ColorBalanceShadowLight", "ColorBalanceShadowLightness"),
    ("LayerOpacityAdjustment", "LayerOpacity"),
    ("CursorToolBrushFlowAdjustment", "BrushFlow"),
    ("CursorToolBrushOpacityAdjustment", "BrushOpacity"),
    ("CursorToolKeystoneAmountAdjustment", "KeystoneAmount"),
    ("CursorToolKeystoneAspectAdjustment", "KeystoneAspect"),
    ("CursorToolKeystoneHorizontalAdjustment", "KeystoneHorizontal"),
    ("CursorToolKeystoneVerticalAdjustment", "KeystoneVertical"),
    // (the levels tool: its lower handles are what comes in, its upper ones what goes out)
    ("LevelsLowMid", "LevelsRGBMidtone"),
];

/// More of the levels tool, by the place of the handle.
const LEVELS: [(&str, &str); 4] = [
    ("LevelsLowLeft", "LevelsRGBShadow"),
    ("LevelsLowRight", "LevelsRGBHighlight"),
    ("LevelsTopLeft", "LevelsTargetShadow"),
    ("LevelsTopRight", "LevelsTargetHighlight"),
];

/// Commands of the plug-in that are a command of Capture One under another name: (the
/// plug-in's name, Capture One's). A command with the same name on both sides needs no
/// line here. The colour tags are numbered in the order Capture One shows them (none,
/// red, orange, yellow, green, blue, pink, purple). Left out on purpose: what toggles
/// (a rating or a tag on and off), which one key cannot do, and the resets of one
/// slider, for which Capture One has no command.
const PRESS: [(&str, &str); 24] = [
    ("ClearRating", "rate0"),
    ("ClearColorTag", "setColorTag0"),
    ("ColorTagRed", "setColorTag1"),
    ("ColorTagYellow", "setColorTag3"),
    ("ColorTagGreen", "setColorTag4"),
    ("ColorTagBlue", "setColorTag5"),
    ("ColorTagPurple", "setColorTag7"),
    ("FullScreen", "toggleFullScreen"),
    ("ShowExposureWarning", "toggleExposureWarningsEnabled"),
    ("ExportOriginal", "exportSelectedOriginals"),
    ("ExportVariant", "openExportDialog"),
    ("Reset", "resetAdjustments"),
    ("InvertMask", "invertLocalAdjustmentMask"),
    ("FeatherMask", "featherLocalAdjustmentMask"),
    ("RefineMask", "refineLocalAdjustmentMask"),
    ("ToggleLayerVisibility", "toggleSelectedLocalAdjustmentLayerOnOff"),
    ("CreateCloningMask", "addCloneLayer"),
    ("CreateHealingMask", "addHealLayer"),
    ("CursorToolsCrop", "Crop"),
    ("CursorToolsDrawHealingMask", "DrawHealingMask"),
    ("CursorToolsMagicBrushLayer", "DrawMagicMask"),
    ("CursorToolsRadialGradientMask", "RadialMask"),
    ("CursorToolsKeyStoneCycle", "KeyStone"),
    ("RemoveSpotTool", "RemoveSpot"),
];

/// A key as Capture One's shortcut sets write it ("~$e": Option-Shift-E; "@" is
/// Command, "^" Control) as a CTnext shortcut. None for what CTnext cannot press.
fn key_equivalent(written: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    let mut rest = written;
    // (the last character is the key, also when it is one of the four signs)
    while rest.chars().count() > 1 {
        let held = match rest.chars().next()? {
            '@' => "cmd",
            '$' => "shift",
            '~' => "alt",
            '^' => "ctrl",
            _ => break,
        };
        if !parts.contains(&held) {
            parts.push(held);
        }
        rest = &rest[1..];
    }
    let key = match rest {
        "\r\n" | "\r" | "\n" => "return".to_string(),
        "\u{8}" | "\u{7f}" => "delete".into(),
        "\t" => "tab".into(),
        " " => "space".into(),
        "\u{1b}" => "escape".into(),
        "\u{f700}" => "up".into(),
        "\u{f701}" => "down".into(),
        "\u{f702}" => "left".into(),
        "\u{f703}" => "right".into(),
        // a plus is the character here, whatever keys make it; "+" itself joins the
        // parts of a CTnext shortcut
        "+" => "plussign".into(),
        "-" => "minus".into(),
        one => {
            let mut chars = one.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else { return None };
            // (the function keys: F1 is U+F704)
            if ('\u{f704}'..='\u{f712}').contains(&c) {
                format!("f{}", c as u32 - 0xf703)
            } else if c.is_control() || c.is_whitespace() {
                return None;
            } else {
                if c.is_uppercase() && !parts.contains(&"shift") {
                    parts.push("shift");
                }
                c.to_lowercase().to_string()
            }
        }
    };
    if !crate::actions::key_known(&key) {
        return None;
    }
    Some(parts.into_iter().chain(std::iter::once(key.as_str())).collect::<Vec<_>>().join("+"))
}

/// The keys of a shortcut set of Capture One: its command (in small letters, without
/// the colon some end in) and the CTnext shortcut. Empty for what is no such set.
pub fn keys(set: &Value) -> BTreeMap<String, String> {
    let Some(list) = set["KeyboardShortcuts"].as_object() else { return BTreeMap::new() };
    list.iter()
        .take(MAX_COMMANDS)
        .filter(|(command, _)| !command.is_empty() && command.len() <= 200)
        .filter_map(|(command, key)| Some((command.trim_end_matches(':').to_lowercase(), key_equivalent(key.as_str().filter(|k| k.len() <= 16)?)?)))
        .collect()
}

/// The shortcut for a command of the original Capture One plug-in
/// ("$CaptureOne___Exposure"): for a dial the one of the way it turns, for a press
/// (`direction` None) the command's own.
pub fn shortcut(keys: &BTreeMap<String, String>, raw: &str, direction: Option<i32>) -> Option<String> {
    let name = raw.strip_prefix("$CaptureOne___")?;
    let own = |command: &str| keys.get(&command.to_lowercase()).cloned();
    match direction {
        None => own(PRESS.iter().find(|(theirs, _)| *theirs == name).map_or(name, |(_, ours)| ours)),
        Some(d) => {
            if let Some((_, left, right)) = TURN.iter().find(|(theirs, _, _)| *theirs == name) {
                return own(if d < 0 { left } else { right });
            }
            let stem = STEPPED.iter().chain(LEVELS.iter()).find(|(theirs, _)| *theirs == name)?.1;
            own(&format!("{}{stem}", if d < 0 { "decrease" } else { "increase" }))
        }
    }
}

/// The shortcut set to go by, in Capture One's folder of them: the one the original
/// plug-in made, as long as it is there. (Which set Capture One has in use is not
/// known from outside; someone who used the original has this one chosen there.)
pub fn set_file(folder: &Path) -> Option<PathBuf> {
    let file = folder.join("LogiPlugin_Default.plist");
    file.is_file().then_some(file)
}

/// Capture One's folder of shortcut sets on this Mac.
pub fn folder_here() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join("Library/Application Support/Capture One/KeyboardShortcuts")
}

/// The keys to go by on this Mac, from `folder`. Empty without a set.
pub fn keys_in(folder: &Path) -> BTreeMap<String, String> {
    set_file(folder).and_then(|file| crate::finalcut_set::read_plist(&file)).map(|set| keys(&set)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set() -> Value {
        json!({ "KeyboardShortcuts": {
            "increaseExposure:": "~+", "decreaseExposure:": "~-", "increaseWBKelvin:": "$+", "decreaseWBKelvin:": "$-",
            "rate0:": "0", "rate3:": "3", "copyAdjustments:": "$@c", "Crop": "c", "setColorTag5:": "$4",
            "biggerBrush:": "+", "smallerBrush:": "-", "selectNextPage:": "~\u{f703}", "clearCompareVariant:": "@\r\n",
            "showHelpGeneral:": "\u{f704}", "renameImage:": "\u{f705}", "trash:": "@\u{8}",
        }, "GodModeShortcuts": { "Exposure": "q" }, "Editable": true })
    }

    #[test]
    fn a_dial_of_the_plug_in_is_the_two_commands_of_capture_one_that_step_it() {
        let keys = keys(&set());
        let (left, right) = (shortcut(&keys, "$CaptureOne___Exposure", Some(-1)), shortcut(&keys, "$CaptureOne___Exposure", Some(1)));
        assert!(left.is_some() && right.is_some() && left != right, "{left:?} {right:?}");
        // every one is a shortcut CTnext can press, with the keys held that the set says
        let (held, key) = crate::actions::parse_shortcut(&left.unwrap_or_default());
        assert!(held == ["alt"] && crate::actions::key_known(&key), "{held:?} {key}");
        // a dial under another name in Capture One, and one that is no "decrease/increase"
        assert_ne!(shortcut(&keys, "$CaptureOne___Temperature", Some(3)), shortcut(&keys, "$CaptureOne___Temperature", Some(-3)));
        assert_ne!(shortcut(&keys, "$CaptureOne___CursorToolBrushSizeAdjustment", Some(1)), None);
        // a dial has no key for a press, a key none for a turn, and a set without the
        // command has none at all
        assert_eq!(shortcut(&keys, "$CaptureOne___Exposure", None), None);
        assert_eq!(shortcut(&keys, "$CaptureOne___ClearRating", Some(1)), None);
        assert_eq!(shortcut(&keys, "$CaptureOne___Contrast", Some(1)), None);
    }

    #[test]
    fn a_press_is_capture_ones_command_of_the_same_name_or_the_one_it_means() {
        let keys = keys(&set());
        assert_eq!(shortcut(&keys, "$CaptureOne___CopyAdjustments", None).as_deref(), Some("shift+cmd+c"));
        assert_eq!(shortcut(&keys, "$CaptureOne___ClearRating", None).as_deref(), Some("0"));
        assert_eq!(shortcut(&keys, "$CaptureOne___CursorToolsCrop", None).as_deref(), Some("c"));
        assert_eq!(shortcut(&keys, "$CaptureOne___ColorTagBlue", None).as_deref(), Some("shift+4"));
        // what toggles and what resets one slider stays without a key, and so does a
        // command of another plug-in
        for none in ["$CaptureOne___ToggleRating3", "$CaptureOne___ResetExposure", "$FinalCutPro___Shortcuts___Crop", "$CaptureOne___", "Crop"] {
            assert_eq!(shortcut(&keys, none, None), None, "{none}");
        }
    }

    #[test]
    fn keys_are_read_as_capture_one_writes_them() {
        let keys = keys(&set());
        assert_eq!(keys.get("selectnextpage").map(String::as_str), Some("alt+right"));
        assert_eq!(keys.get("clearcomparevariant").map(String::as_str), Some("cmd+return"));
        assert_eq!(keys.get("showhelpgeneral").map(String::as_str), Some("f1"));
        assert_eq!(keys.get("renameimage").map(String::as_str), Some("f2"));
        assert_eq!(keys.get("trash").map(String::as_str), Some("cmd+delete"));
        // a sign that is also how a held key is written is the key when it comes last
        for (written, held) in [("@", 0), ("~$", 1), ("^^", 1), ("$@~^", 3)] {
            let read = key_equivalent(written);
            assert!(read.as_ref().is_none_or(|r| r.split('+').count() == held + 1), "{written}: {read:?}");
        }
    }

    #[test]
    fn something_that_is_no_shortcut_set_gives_no_keys() {
        for bad in [json!(null), json!([1]), json!("x"), json!({ "KeyboardShortcuts": 3 }), json!({ "KeyboardShortcuts": [] })] {
            assert!(keys(&bad).is_empty());
        }
        // odd entries are left out, the rest stays
        let odd =
            json!({ "KeyboardShortcuts": { "a:": 5, "b:": "", "c:": "\u{0}", "d:": "@@@@@@@@@@@@@@@@@@@@@@@@", "": "x", "e:": "@x", "f:": "~\u{f8ff}x" } });
        assert_eq!(keys(&odd).into_iter().collect::<Vec<_>>(), vec![("e".to_string(), "cmd+x".to_string())]);
        // and a folder without the set, or with something else under its name
        let dir = std::env::temp_dir().join(format!("ctnext-capture-one-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(keys_in(&dir).is_empty());
        std::fs::write(dir.join("LogiPlugin_Default.plist"), b"not a property list").unwrap();
        assert!(keys_in(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
