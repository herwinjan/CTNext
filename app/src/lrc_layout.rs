//! Rebuild the separate touch/encoder banks from the user's original LRC export.
//! Unknown plugin commands retain their identity and never run a guessed action.
use crate::config::{Action, KeyBinding, KnobBinding, PALETTE, Page, Profile};
use serde::Deserialize;
use serde_json::Value;

/// An export made by an earlier CTnext version (each part's description after a marker).
#[derive(Deserialize)]
struct Export {
    entries: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    mode: String,
    kind: String,
    name: String,
    text: String,
}
#[derive(Clone)]
struct Source {
    mode: String,
    name: String,
    /// (shared: a part is looked up again for every command and macro step that names it,
    /// and copying a big one each time would let a made-up profile eat time and memory)
    raw: std::sync::Arc<Value>,
}

type Parts = std::sync::Arc<Vec<(String, Source)>>;
static SOURCE: std::sync::RwLock<Option<Parts>> = std::sync::RwLock::new(None);

/// Where the imported original profile is kept (made by "Import original Loupedeck
/// profile"; nothing of it is built into CTnext).
pub fn original_path() -> std::path::PathBuf {
    dirs::config_dir().unwrap_or_default().join("CTnext").join("import").join("original.json")
}

fn parts_of(original: &crate::lp5::Original) -> Vec<(String, Source)> {
    original.parts.iter().map(|p| (p.kind.clone(), Source { mode: p.mode.clone(), name: p.name.clone(), raw: std::sync::Arc::new(p.raw.clone()) })).collect()
}

/// The largest stored original read: its parts (at most 50 MB, see `lp5`) and its
/// pictures (at most 40 MB, written as numbers: up to four bytes each). A larger file
/// was not written by CTnext; read cut short, it is broken JSON and reads as none.
const MAX_STORED: u64 = 256_000_000;

/// The stored original, if there is one that reads.
fn read_original() -> Option<crate::lp5::Original> {
    crate::catalog::read_at_most(&original_path(), MAX_STORED).as_deref().and_then(read_stored)
}

/// The imported original as stored (also the format of earlier versions).
fn read_stored(text: &str) -> Option<crate::lp5::Original> {
    if let Ok(o) = serde_json::from_str::<crate::lp5::Original>(text) {
        return Some(o);
    }
    let export: Export = serde_json::from_str(text).ok()?;
    let parts = export
        .entries
        .into_iter()
        .filter_map(|e| {
            let raw = serde_json::from_str(e.text.split_once("Exacte gegevens:\n")?.1).ok()?;
            Some(crate::lp5::Part { mode: e.mode, kind: e.kind, name: e.name, raw })
        })
        .collect();
    Some(crate::lp5::Original {
        name: "Lightroom Classic".into(),
        plugin: "Lightroom".into(),
        app: String::new(),
        bundle: String::new(),
        pictures: Default::default(),
        designs: Default::default(),
        home: String::new(),
        parts,
    })
}

fn all_parts() -> Parts {
    if let Some(p) = SOURCE.read().unwrap_or_else(|p| p.into_inner()).as_ref() {
        return p.clone();
    }
    // the tests import a made-up profile in the original's file format (nobody's own)
    let original = if cfg!(test) {
        std::fs::read_to_string("data/example-profile.json").ok().and_then(|t| crate::lp5::from_profile_info(&t).ok())
    } else {
        read_original()
    };
    let parts: Parts = std::sync::Arc::new(original.map(|o| parts_of(&o)).unwrap_or_default());
    // Another thread may have set the parts meanwhile (an import, set_original): those
    // are newer than this file read, and stay.
    let mut source = SOURCE.write().unwrap_or_else(|p| p.into_inner());
    source.get_or_insert(parts).clone()
}

/// Whether an original profile was imported.
pub fn has_original() -> bool {
    !all_parts().is_empty()
}

/// The imported original, for the window that shows it.
pub fn original() -> Option<crate::lp5::Original> {
    read_original()
}

/// Keeps `original` as the one to import from (written whole, then swapped in).
pub fn set_original(original: &crate::lp5::Original) -> Result<(), String> {
    let path = original_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string(original).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    *SOURCE.write().unwrap_or_else(|p| p.into_inner()) = Some(std::sync::Arc::new(parts_of(original)));
    Ok(())
}

/// The first part of `kind` that `pick` takes, without copying the others (looked up for
/// every step of a macro: a profile with many parts must not make that slow).
fn find_source(kind: &str, pick: impl Fn(&Source) -> bool) -> Option<Source> {
    all_parts().iter().find(|(k, s)| k == kind && pick(s)).map(|(_, s)| s.clone())
}

fn sources(kind: &str) -> Vec<Source> {
    all_parts().iter().filter(|(k, _)| k == kind).map(|(_, s)| s.clone()).collect()
}
fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn title(raw: &str) -> String {
    if raw.is_empty() || raw == "$@Generic___@None" {
        return String::new();
    }
    if let Some(target) = raw.rsplit('|').next() {
        for kind in ["Wiel", "Schermtoetsen", "Draaiknoppen", "Werkruimten", "Eigen actie"] {
            if let Some(src) = sources(kind).iter().find(|s| string(&s.raw, "name") == target || string(&s.raw, "name") == raw) {
                return src.name.replace("\\n", " ");
            }
        }
    }
    let raw = raw.strip_prefix("$Lightroom___").or_else(|| raw.strip_prefix("$@Generic___@")).unwrap_or(raw);
    // a slider: its Dutch name
    let slider = match raw {
        "Exposure" | "Contrast" | "Highlights" | "Shadows" | "Whites" | "Blacks" | "Clarity" => format!("{raw}2012"),
        other => other.to_string(),
    };
    if let Some((_, label)) = crate::lightroom::PARAMETERS.iter().find(|(p, _)| *p == slider) {
        return crate::i18n::tr(label).into();
    }
    let label = match raw {
        "MouseDragAndDropHorizontally" => t!("Slide sideways"),
        "MouseDragAndDropVertically" => t!("Slide up and down"),
        "MouseWheel" => t!("Scroll"),
        "MoveToNextOrPreviousPhoto" => t!("Previous / next photo"),
        "AdjustmentBrushSize" => t!("Brush size"),
        "AdjustmentBrushFeatherSize" => t!("Feather"),
        "RotateCropAreaSome" => t!("Straighten"),
        "ChangeCropAreaSize" => t!("Crop size"),
        "CycleInfoDisplay" => t!("Cycle info"),
        "ToggleLoupeGridView" => t!("Grid / loupe"),
        "RatingStar1" => t!("1 star"),
        "RatingStar2" => t!("2 stars"),
        "RatingStar3" => t!("3 stars"),
        "RatingStar4" => t!("4 stars"),
        "RatingStar5" => t!("5 stars"),
        "SelectAll" => t!("Select all"),
        "RatingFilter2" => "Filter ≥ 2",
        "RatingFilter3" => "Filter ≥ 3",
        "RatingFilter4" => "Filter ≥ 4",
        "RatingFilter5" => "Filter ≥ 5",
        "ActivateDevelopTool___redeye" => t!("Red eye"),
        "CreateVirtualCopies" => t!("Virtual copy"),
        "CopyDevelopSettings" => t!("Copy settings"),
        "PasteDevelopSettings" => t!("Paste settings"),
        "PasteFromPrevious" => t!("Previous settings"),
        "ActivateDevelopTool___crop" => t!("Crop"),
        "ActivateDevelopTool___dust" => t!("Healing"),
        "ActivateDevelopTool___localized" => t!("Brush"),
        "ActivateDevelopTool___gradient" => t!("Linear gradient"),
        "ActivateDevelopTool___circularGradient" => t!("Radial gradient"),
        "AutoSettings" => t!("Auto"),
        "AutoWhiteBalance" => t!("Auto white balance"),
        "ToggleColorMode" => t!("Color / black & white"),
        "ToggleBeforeOnly" => t!("Before / after"),
        "ToggleZoomView" => "Zoom",
        "Undo" => t!("Undo"),
        "Redo" => t!("Redo"),
        _ => "",
    };
    if !label.is_empty() {
        return label.into();
    }
    if let Some((_, value)) = raw.split_once("___") {
        return value.replace('|', " · ");
    }
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_uppercase() && !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push(c);
    }
    out.replace("___", " · ")
}
/// Original commands that carry an argument, as CTnext's "Name~argument" commands.
fn with_argument(id: &str) -> Option<String> {
    let arg = |prefix: &str| id.strip_prefix(prefix);
    if let Some(n) = arg("RatingFilter") {
        return Some(format!("Filter~rating={n}"));
    }
    if let Some(n) = arg("ColorFilter") {
        let label = ["red", "yellow", "green", "blue", "purple"].get(n.parse::<usize>().ok()?.checked_sub(1)?)?;
        return Some(format!("Filter~label={label}"));
    }
    if let Some(f) = arg("FlagFilter___") {
        let pick = match f {
            "flagged" => "1",
            "unflagged" => "0",
            "rejected" => "-1",
            _ => return None,
        };
        return Some(format!("Filter~pick={pick}"));
    }
    if let Some(p) = arg("ApplyDevelopPreset___") {
        return Some(format!("Preset~{p}"));
    }
    if let Some(p) = arg("ExportWithPreset___") {
        return Some(format!("Export~{}", p.strip_suffix(".lrtemplate").unwrap_or(p).replace('\\', "/")));
    }
    if let Some(r) = arg("SetCropAspectRatio___") {
        return Some(format!("Aspect~{r}"));
    }
    None
}

/// How deep macros may call macros, and how many steps of macros one command may work
/// out in all. A profile file can come from anyone: a macro that calls itself (or two
/// that call each other) would otherwise be followed for ever, and the import with it
/// (also at every start, as the original is kept and read again).
const MACRO_DEPTH: usize = 8;
const MACRO_WORK: usize = 2000;

/// Amber keys and dials of a Lightroom profile imported before CTnext knew their command
/// (the Library's Quick Develop, say) get it now: done each time the settings are read.
/// Only commands that need nothing else of the original profile. Gives back how many.
pub fn relink(p: &mut Profile) -> usize {
    let n = crate::original_import::relink_with(p, &mut |raw, direction| {
        raw.starts_with("$Lightroom___").then(|| command(raw, direction, &[], &[], 0)).filter(|a| !matches!(a, Action::Unavailable { .. }))
    });
    // (once: after that a Develop slider chosen by hand on such a dial stays)
    if p.quick_develop_set {
        return n;
    }
    p.quick_develop_set = true;
    n + library_quick_develop(p)
}

/// Dials on a Library knob page (its name says "(Library)") that an earlier import gave
/// the Develop slider of their Quick Develop setting (the dial is named after it): they
/// step the Library's Quick Develop now, as the original did, instead of going to Develop.
fn library_quick_develop(p: &mut Profile) -> usize {
    let mut n = 0;
    for page in p.knob_pages.iter_mut().filter(|k| k.name.contains("(Library)")) {
        for k in &mut page.knobs {
            let Some((setting, slider)) = crate::lightroom::QUICK_DEVELOP.iter().find(|(s, _)| k.label.trim() == *s) else { continue };
            let quick = format!("QuickDevelop~{setting}");
            for a in [&mut k.left, &mut k.right, &mut k.press] {
                if let Action::Lightroom { parameter, .. } = a
                    && parameter == slider
                {
                    *parameter = quick.clone();
                    n += 1;
                }
            }
        }
    }
    n
}

/// What CTnext makes of one command of the original.
fn command(raw: &str, direction: Option<i32>, touches: &[Source], knobs: &[Source], first: usize) -> Action {
    command_in(raw, direction, touches, knobs, first, 0, &std::cell::Cell::new(MACRO_WORK))
}

/// `command` inside `depth` macros, with `work` macro steps left to work out.
fn command_in(raw: &str, direction: Option<i32>, touches: &[Source], knobs: &[Source], first: usize, depth: usize, work: &std::cell::Cell<usize>) -> Action {
    if raw.is_empty() || raw == "$@Generic___@None" {
        return Action::None;
    }
    for (prefix, bank, encoder) in [("$@Generic___@ChangeTouchPage___", touches, false), ("$@Generic___@ChangeEncoderPage___", knobs, true)] {
        if let Some(target) = raw.strip_prefix(prefix).and_then(|s| s.rsplit('|').next())
            && let Some(i) = bank.iter().position(|e| string(&e.raw, "name") == target)
        {
            return if encoder { Action::GotoKnobPage { page: i } } else { Action::GotoPage { page: first + i } };
        }
    }
    if let Some(target) = raw.strip_prefix("$@Generic___@ChangeWheelPage___").and_then(|s| s.rsplit('|').next())
        && direction.is_none()
        && let Some(page) = sources("Wiel").iter().position(|w| string(&w.raw, "name") == target)
    {
        return Action::GotoWheelPage { page };
    }
    if let Some(d) = direction {
        let step = if d < 0 { -3 } else { 3 };
        match raw {
            // the original drags with the mouse: moves a retouch spot
            "$@Generic___@MouseDragAndDropHorizontally" => return Action::Mouse { dx: if d < 0 { -2 } else { 2 }, dy: 0, drag: true },
            "$@Generic___@MouseDragAndDropVertically" => return Action::Mouse { dx: 0, dy: if d < 0 { -2 } else { 2 }, drag: true },
            "$@Generic___@MouseWheel" => return Action::Scroll { dx: 0, dy: -step },
            "$Lightroom___MoveToNextOrPreviousPhoto" => return Action::Shortcut { keys: if d < 0 { "left" } else { "right" }.into() },
            "$Lightroom___AdjustmentBrushSize" => return Action::Shortcut { keys: if d < 0 { "[" } else { "]" }.into() },
            "$Lightroom___AdjustmentBrushFeatherSize" => return Action::Shortcut { keys: if d < 0 { "shift+[" } else { "shift+]" }.into() },
            _ => {}
        }
    }
    if let Some(id) = raw.strip_prefix("$Lightroom___") {
        // the Library's Quick Develop: stepped there, without going to Develop
        if let Some(setting) = id.strip_prefix("Reset").unwrap_or(id).strip_prefix("QuickDevelopAdjustImage___")
            && crate::lightroom::QUICK_DEVELOP.iter().any(|(s, _)| *s == setting)
            && (direction.is_some() || id.starts_with("Reset"))
        {
            return Action::Lightroom { parameter: format!("QuickDevelop~{setting}"), direction: direction.unwrap_or(0) };
        }
        let parameter = id.strip_prefix("Reset").unwrap_or(id);
        // the Library's Quick Develop buttons turn the same sliders in Develop
        let parameter =
            parameter.strip_prefix("QuickDevelopAdjustImage___").or_else(|| parameter.strip_prefix("QuickDevelopAdjustWhiteBalance___")).unwrap_or(parameter);
        let local = parameter.strip_prefix("Localized").map(|p| format!("local_{p}"));
        let parameter = local.as_deref().unwrap_or(parameter);
        let parameter = match parameter {
            "Exposure" => "Exposure2012",
            "Contrast" => "Contrast2012",
            "Highlights" => "Highlights2012",
            "Shadows" => "Shadows2012",
            "Whites" => "Whites2012",
            "Blacks" => "Blacks2012",
            "Clarity" => "Clarity2012",
            p => p,
        };
        if crate::lightroom::PARAMETERS.iter().any(|(p, _)| *p == parameter) && (direction.is_some() || id.starts_with("Reset")) {
            return Action::Lightroom { parameter: parameter.into(), direction: direction.unwrap_or(0) };
        }
        if let Some(d) = direction {
            let wheel = match id {
                "RotateCropAreaSome" => "CropRotate",
                "ChangeCropAreaSize" => "CropSize",
                "Zoom" => "Zoom",
                "SpotRemovalSize" => "SpotSize",
                "SpotRemovalFeatherSize" => "SpotFeather",
                _ => "",
            };
            if !wheel.is_empty() {
                return Action::Lightroom { parameter: wheel.into(), direction: d };
            }
            if id == "ChangeThumbnailSize" {
                return Action::Shortcut { keys: if d < 0 { "-" } else { "=" }.into() };
            }
        }
        if direction.is_none() {
            let operation = match id {
                "ResetCropAreaSize" => Some("CropSize"),
                "CreateBrushMask" => Some("MaskBrush"),
                "CreateLinearGradientMask" => Some("MaskLinear"),
                "CreateRadialGradientMask" => Some("MaskRadial"),
                "SelectSubject" => Some("MaskSubject"),
                "SelectSky" => Some("MaskSky"),
                "InvertMask" => Some("MaskInvert"),
                "DeleteActiveMask" => Some("MaskDelete"),
                "DeleteActiveMaskTool" => Some("MaskDeleteTool"),
                "ActivateDevelopTool___crop" => Some("ToolCrop"),
                "CropApplyCrop" => Some("CropApply"),
                "ResetCrop" => Some("CropReset"),
                "TogglePickFlag" => Some("TogglePick"),
                "ToggleRejectFlag" => Some("ToggleReject"),
                "DeactivateDevelopTool" => Some("ToolNone"),
                "Zoom" => Some("Zoom"),
                "Undo" => Some("Undo"),
                "Redo" => Some("Redo"),
                "ToggleLensProfileCorrections" => Some("LensProfile"),
                "TogglePerspectiveUpright" => Some("UprightToggle"),
                "CyclePerspectiveUpright" => Some("UprightCycle"),
                "SpotRemovalVisualizeSpots" => Some("SpotVisualize"),
                _ => None,
            };
            if let Some(parameter) = operation {
                return Action::Lightroom { parameter: parameter.into(), direction: 0 };
            }
            if let Some(parameter) = with_argument(id) {
                return Action::Lightroom { parameter, direction: 0 };
            }
            let shortcut = match id {
                "AutoSettings" => "cmd+u",
                "AutoWhiteBalance" => "cmd+shift+u",
                "PasteFromPrevious" => "cmd+alt+v",
                "EditInPhotoshop" => "cmd+e",
                "ActivateDevelopTool___dust" => "q",
                "ActivateDevelopTool___localized" => "k",
                "ActivateDevelopTool___gradient" => "m",
                "ActivateDevelopTool___circularGradient" => "shift+m",
                "TogglePanels" => "tab",
                "DeleteRejectedPhotos" => "cmd+delete",
                "ActivateGuidedUpright" => "shift+t",
                "CropCropToPreviousRatio" => "shift+a",
                "CycleCropGridOverlay" => "o",
                "CycleCropGridOverlayOrientation" => "shift+o",
                "ToggleCropAspectRatio" => "x",
                "ResetCrop" => "cmd+alt+r",
                "ToggleAspectRatioLock" => "a",
                "RatingStar1" => "1",
                "RatingStar2" => "2",
                "RatingStar3" => "3",
                "RatingStar4" => "4",
                "RatingStar5" => "5",
                "ToggleQuickCollection" => "b",
                "ToggleShowQuickCollection" => "cmd+b",
                "MoveToNextPhoto" => "right",
                "MoveToPreviousPhoto" => "left",
                "LibraryGridView" => "g",
                "LibraryLoupeView" => "e",
                "Develop" => "d",
                "ActivateDevelopTool___crop" => "r",
                "ActivateWhiteBalanceSelector" => "w",
                "CreateVirtualCopies" => "cmd+'",
                "CopyDevelopSettings" => "cmd+shift+c",
                "PasteDevelopSettings" => "cmd+shift+v",
                "ToggleColorMode" => "v",
                "SelectAll" => "cmd+a",
                "OpenExportDialog" => "cmd+shift+e",
                "ExportWithPrevious" => "cmd+alt+shift+e",
                "FullScreen" => "f",
                "Rating1" => "1",
                "Rating2" => "2",
                "Rating3" => "3",
                "Rating4" => "4",
                "Rating5" => "5",
                "Rating0" => "0",
                "RatingColor1" => "6",
                "RatingColor2" => "7",
                "RatingColor3" => "8",
                "RatingColor4" => "9",
                "RotateLeft" => "cmd+[",
                "RotateRight" => "cmd+]",
                "ShowInExplorer" => "cmd+r",
                "ImportPhotos" => "cmd+shift+i",
                "CycleInfoDisplay" => "i",
                "MergeToPanorama" => "ctrl+m",
                "MergeToHdr" => "ctrl+h",
                "EditInOtherApplication" => "cmd+alt+e",
                "SpotRemovalSelectNewAutoSource" => "/",
                "SelectNone" => "cmd+d",
                "ResetAllAdjustments" | "DevelopAdjustmentsRestore" => "cmd+shift+r",
                "ToggleBeforeOnly" => "\\",
                "ToggleZoomView" => "z",
                "SelectLeft" => "shift+left",
                "SelectRight" => "shift+right",
                "DeselectOtherPhotos" => "cmd+shift+d",
                "Keyboard: Enter" | "SpotRemovalApplySpotValues" | "Red-EyeApplyEyeAreaValues" => "return",
                "Keyboard: Escape" => "escape",
                "SpotRemovalRemoveActiveSpot" | "Red-EyeRemoveActiveEyeArea" => "delete",
                "SpotRemovalShowHideSpotOverlays" | "Red-EyeShowHideEyeAreas" => "h",
                _ => "",
            };
            if !shortcut.is_empty() {
                return Action::Shortcut { keys: shortcut.into() };
            }
        }
    }
    if direction.is_none() {
        // own keyboard actions ("Eigen actie") and macros of the original profile
        if let Some(id) = raw.strip_prefix("$@Generic___@ProfileAction___")
            && let Some(spec) = find_source("Eigen actie", |s| string(&s.raw, "name").ends_with(id))
                .and_then(|s| s.raw["actionParameters"]["parameters"]["keyboardKey"].as_str().map(str::to_string))
        {
            if let Some(keys) = keyboard_key(&spec) {
                return Action::Shortcut { keys };
            }
            if let Some(key) = lone_modifier(&spec) {
                return Action::HoldKey { key: key.into() };
            }
        }
        if let Some(id) = raw.strip_prefix("$@Generic___@Macro___")
            && let Some(m) = find_source("Macro", |s| string(&s.raw, "name") == id)
        {
            return macro_steps(&m.raw, touches, knobs, first, depth, work);
        }
        if let Some(ms) = raw.strip_prefix("$@Generic___@Sleep___").and_then(|ms| ms.parse().ok()) {
            return Action::Wait { ms };
        }
        match raw {
            "$@Generic___@ChangeMode___library" => return Action::Lightroom { parameter: "LibraryGrid".into(), direction: 0 },
            "$@Generic___@ChangeMode___loupe" => return Action::Lightroom { parameter: "ModuleDevelop".into(), direction: 0 },
            _ => {}
        }
    }
    Action::Unavailable { command: raw.into() }
}

/// "ControlOrCommand+Shift+KeyD___1043___Cmd+Shift+D___" -> "cmd+shift+d".
/// None for a lone modifier ("AltOrOption+None"), which CTnext can't hold down.
pub(crate) fn keyboard_key(spec: &str) -> Option<String> {
    let combo = spec.split("___").next()?;
    let mut parts = Vec::new();
    for part in combo.split('+') {
        let name = match part {
            "ControlOrCommand" => "cmd".to_string(),
            "Shift" => "shift".into(),
            "AltOrOption" => "alt".into(),
            "Control" => "ctrl".into(),
            "Space" => "space".into(),
            "Delete" => "delete".into(),
            "Divide" | "Slash" => "/".into(),
            "Comma" => ",".into(),
            "Period" => ".".into(),
            "Enter" => "return".into(),
            "Escape" => "escape".into(),
            "Tab" => "tab".into(),
            "None" => return None,
            p => {
                if let Some(arrow) = p.strip_prefix("Arrow") {
                    arrow.to_lowercase()
                } else {
                    let k = p.strip_prefix("Key").or_else(|| p.strip_prefix("Digit"))?;
                    k.to_lowercase()
                }
            }
        };
        parts.push(name);
    }
    let keys = parts.join("+");
    crate::actions::key_known(&crate::actions::parse_shortcut(&keys).1).then_some(keys)
}

/// "AltOrOption+None___…": a modifier key on its own, to hold down.
pub(crate) fn lone_modifier(spec: &str) -> Option<&'static str> {
    match spec.split("___").next()? {
        "AltOrOption+None" => Some("alt"),
        "ControlOrCommand+None" => Some("cmd"),
        "Shift+None" => Some("shift"),
        "Control+None" => Some("ctrl"),
        _ => None,
    }
}

/// A macro of the original profile as "Meerdere acties" (`depth` macros deep; see `MACRO_WORK`).
fn macro_steps(raw: &Value, touches: &[Source], knobs: &[Source], first: usize, depth: usize, work: &std::cell::Cell<usize>) -> Action {
    if depth >= MACRO_DEPTH {
        return Action::Unavailable { command: string(raw, "name").chars().take(200).collect() };
    }
    // (only so many of its own keys are looked through: each step searches them)
    let inline: &[Value] = raw["actionEditorCommands"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let inline = &inline[..inline.len().min(MACRO_WORK)];
    let mut steps = Vec::new();
    for a in raw["actions"].as_array().into_iter().flatten().filter_map(|a| a.as_str()) {
        // Past the work allowed the macro is not followed further: one step that does
        // nothing stands for the rest, so a macro of a million steps costs no more than
        // one of a few thousand. Every step counts, also one with a key of its own.
        if work.get() == 0 {
            steps.push(Action::Unavailable { command: a.chars().take(200).collect() });
            break;
        }
        work.set(work.get() - 1);
        if let Some(keys) = inline.iter().find(|c| string(c, "name") == a).and_then(|c| keyboard_key(c["actionParameters"]["keyboardKey"].as_str()?)) {
            steps.push(Action::Shortcut { keys });
            continue;
        }
        steps.push(command_in(a, None, touches, knobs, first, depth + 1, work));
    }
    Action::Sequence { steps }
}

/// The original's wheel pages, and which one each imported key page starts with
/// (the first wheel page of the page's workspace). Done once per profile.
fn add_wheel_pages(profile: &mut Profile) -> bool {
    // once only: wheel pages you removed must not come back at the next start
    if profile.wheel_pages_added {
        return false;
    }
    profile.wheel_pages_added = true;
    if !profile.wheel_pages.is_empty() {
        return true;
    }
    let touches = sources("Schermtoetsen");
    let wheels = sources("Wiel");
    profile.wheel_pages = imported_wheel_pages(profile.lightroom_page);
    profile.wheel_labels = WHEEL_LABELS;
    let workspaces = sources("Werkruimten");
    for (i, page) in profile.pages.iter().enumerate() {
        let Some(src) = touches.iter().find(|s| page.name == format!("{} · {}", s.mode, s.name)) else { continue };
        let id = string(&src.raw, "name");
        let wheel = workspaces
            .iter()
            .find(|w| w.raw["touchPageNames"].as_array().is_some_and(|ids| ids.iter().any(|v| v.as_str() == Some(id))))
            .and_then(|w| w.raw["wheelPageNames"][0].as_str())
            .and_then(|wid| wheels.iter().position(|w| string(&w.raw, "name") == wid));
        if let Some(w) = wheel {
            profile.wheel_defaults.insert(i, w);
        }
    }
    true
}

/// Version of the wheel page names; older imported pages get the newer names.
const WHEEL_LABELS: u32 = 3;

/// Gives imported wheel pages the current (readable, Dutch) names, where the
/// actions are still the imported ones: names you changed yourself stay.
fn relabel_wheel_pages(profile: &mut Profile) -> bool {
    if profile.wheel_labels >= WHEEL_LABELS || profile.wheel_pages.is_empty() {
        return false;
    }
    profile.wheel_labels = WHEEL_LABELS;
    let fresh = imported_wheel_pages(profile.lightroom_page);
    let same = |a: &KnobBinding, b: &KnobBinding| a.left == b.left && a.right == b.right && a.press == b.press;
    let scrolls = |k: &KnobBinding| matches!(k.left, Action::Scroll { .. }) && matches!(k.right, Action::Scroll { .. });
    for (old, new) in profile.wheel_pages.iter_mut().zip(fresh) {
        // version 3: the clock and info pages came in as empty lists
        if old.layout == crate::config::WheelLayout::List
            && old.items.is_empty()
            && matches!(new.layout, crate::config::WheelLayout::Clock | crate::config::WheelLayout::Info)
        {
            old.layout = new.layout;
        }
        if old.layout != new.layout {
            continue;
        }
        for (o, n) in old.items.iter_mut().zip(&new.items) {
            // version 3: "drag" was imported as scrolling
            if o.label == n.label && scrolls(o) && matches!(n.right, Action::Mouse { .. }) {
                o.left = n.left.clone();
                o.right = n.right.clone();
            }
            if same(o, n) {
                o.label = n.label.clone();
            }
        }
        if same(&old.turn, &new.turn) {
            old.turn.label = new.turn.label.clone();
        }
    }
    true
}

/// The original's wheel pages, in the order of the export.
fn imported_wheel_pages(first: usize) -> Vec<crate::config::WheelPage> {
    use crate::config::{WheelLayout, WheelPage};
    let mut touches = sources("Schermtoetsen");
    let mut knobs = sources("Draaiknoppen");
    // (the same limits as `upgrade`, so a page these point at is there)
    touches.truncate(crate::config::MAX_PAGES.saturating_sub(first + 3));
    knobs.truncate(crate::config::MAX_PAGES);
    let wheels = sources("Wiel");
    wheels
        .iter()
        .take(crate::config::MAX_PAGES)
        .map(|w| {
            let params = &w.raw["parameters"];
            let actions: Vec<&str> =
                params["actions"].as_str().unwrap_or("").split(',').filter(|a| !a.is_empty()).take(crate::config::MAX_WHEEL_ITEMS).collect();
            let adjustment = params["adjustment"].as_str().unwrap_or("");
            let turn = |raw: &str| KnobBinding {
                label: title(raw),
                left: command(raw, Some(-1), &touches, &knobs, first),
                right: command(raw, Some(1), &touches, &knobs, first),
                ..Default::default()
            };
            let usable = |a: &Action| !matches!(a, Action::Unavailable { .. });
            let layout = match string(&w.raw, "templateName") {
                "WheelToolGenericList" => WheelLayout::List,
                "WheelToolGeneric2x1Vertical" => WheelLayout::Halves,
                "WheelToolGeneric3x1Horizontal" => WheelLayout::Thirds,
                "WheelToolGeneric2x2" => WheelLayout::Grid,
                "WheelToolGeneric2x2Cross" => WheelLayout::Cross,
                "WheelToolAnalogClock" => WheelLayout::Clock,
                "WheelToolBasicInfo" => WheelLayout::Info,
                // clock, info, mouse pad, masking: a plain page that only turns
                _ => WheelLayout::List,
            };
            let templated = layout != WheelLayout::List || string(&w.raw, "templateName") == "WheelToolGenericList";
            let items = if !templated {
                Vec::new()
            } else {
                actions
                    .iter()
                    .map(|a| {
                        let mut item = turn(a);
                        if !(usable(&item.left) && usable(&item.right)) {
                            item.left = Action::None;
                            item.right = Action::None;
                            item.press = command(a, None, &touches, &knobs, first);
                        } else if let Some(id) = a.strip_prefix("$Lightroom___") {
                            // pressing the wheel on a slider resets it
                            item.press = command(&format!("$Lightroom___Reset{id}"), None, &touches, &knobs, first);
                            if !usable(&item.press) {
                                item.press = Action::None;
                            }
                        }
                        if let Action::Lightroom { parameter, .. } = &item.right
                            && let Some((_, label)) = crate::lightroom::PARAMETERS.iter().find(|(p, _)| p == parameter)
                        {
                            item.label = crate::i18n::tr(label).into();
                        }
                        if let Action::GotoWheelPage { page } = item.press {
                            item.label = wheels.get(page).map(|t| t.name.replace("\\n", " ")).unwrap_or_default();
                        }
                        if matches!(item.press, Action::Unavailable { .. }) && item.left == Action::None {
                            item.press = Action::None;
                        }
                        item
                    })
                    .collect()
            };
            let mut turn = turn(adjustment);
            if !usable(&turn.left) || !usable(&turn.right) {
                turn = KnobBinding::default();
            }
            WheelPage { name: w.name.replace("\\n", " "), layout, items, turn, ..Default::default() }
        })
        .collect()
}

/// The original's round and square buttons with their Fn actions, once. Buttons
/// the original left empty, and the two Fn buttons, stay as they are.
fn import_fixed_buttons(profile: &mut Profile) -> bool {
    if profile.fixed_imported {
        let held = import_hold_keys(profile);
        return import_workspace_modules(profile) | held;
    }
    profile.fixed_imported = true;
    profile.hold_keys_imported = true;
    profile.workspace_modules_imported = true;
    let fixed = sources("Vaste knoppen");
    let (Some(round), Some(square)) = (fixed.iter().find(|s| s.name.starts_with("Ronde")), fixed.iter().find(|s| s.name.starts_with("Vierkante"))) else {
        return true;
    };
    if !cfg!(test) {
        // what the buttons did until now stays retrievable
        let _ = crate::config::backup::make(&crate::config::Config::path());
    }
    let touches = sources("Schermtoetsen");
    let knobs = sources("Draaiknoppen");
    let workspaces = sources("Werkruimten");
    let first = profile.lightroom_page;
    let pages: Vec<String> = profile.pages.iter().map(|p| p.name.clone()).collect();
    let resolve = |raw: &str| -> Option<(Action, String)> {
        if let Some(found) = workspace(raw, &workspaces, &touches, &pages) {
            return Some(found);
        }
        let a = command(raw, None, &touches, &knobs, first);
        let label = title(raw).replace("\\n", " ");
        // "Key: (Space)" -> "Space"
        let label = label.strip_prefix("Key: (").and_then(|l| l.strip_suffix(')')).map(str::to_string).unwrap_or(label);
        (!matches!(a, Action::None | Action::Unavailable { .. })).then_some((a, label))
    };
    let controls = |src: &Source| src.raw["controls"].as_array().cloned().unwrap_or_default();
    const SQUARE: [usize; 12] = SQUARE_ORDER;
    let mut targets: Vec<(&mut crate::config::KeyBinding, Value, bool)> = Vec::new();
    let (round_keys, square_keys) = (&mut profile.round, &mut profile.square);
    for (k, c) in round_keys.iter_mut().zip(controls(round)) {
        targets.push((k, c, true));
    }
    let square_controls = controls(square);
    let mut by_index: Vec<Option<&mut crate::config::KeyBinding>> = square_keys.iter_mut().map(Some).collect();
    for (n, c) in square_controls.into_iter().enumerate().take(12) {
        if let Some(k) = by_index[SQUARE[n]].take() {
            targets.push((k, c, false));
        }
    }
    for (k, c, is_round) in targets {
        if matches!(k.action, Action::MacFn { .. }) {
            continue;
        }
        if let Some((a, label)) = resolve(string(&c, "pressAction")) {
            k.action = a;
            // square buttons keep the name printed on them
            if is_round {
                k.label = label;
            }
        }
        if let Some((f, _)) = resolve(string(&c, "fnPressAction")) {
            k.fn_action = f;
        }
    }
    true
}

/// A workspace of the original ("$@Generic___@ChangeWorkspace___library|id"): Lightroom's
/// module it belongs to, then its first key page. Its name goes with it.
fn workspace(raw: &str, workspaces: &[Source], touches: &[Source], pages: &[String]) -> Option<(Action, String)> {
    let rest = raw.strip_prefix("$@Generic___@ChangeWorkspace___")?;
    let (mode, id) = rest.split_once('|')?;
    let ws = workspaces.iter().find(|w| string(&w.raw, "name") == id)?;
    let touch_id = ws.raw["touchPageNames"][0].as_str()?;
    let src = touches.iter().find(|t| string(&t.raw, "name") == touch_id)?;
    let page = Action::GotoPage { page: pages.iter().position(|p| *p == format!("{} · {}", src.mode, src.name))? };
    // the original also switched Lightroom to the workspace's module (as its ChangeMode)
    let module = match mode {
        "library" => "LibraryGrid",
        "loupe" => "ModuleDevelop",
        _ => return Some((page, ws.name.clone())),
    };
    let steps = vec![Action::Lightroom { parameter: module.into(), direction: 0 }, page];
    Some((Action::Sequence { steps }, ws.name.clone()))
}

/// Fixed buttons taken over before they switched Lightroom's module as well: a button
/// that still only goes to the workspace's page now also switches the module.
fn import_workspace_modules(profile: &mut Profile) -> bool {
    if profile.workspace_modules_imported {
        return false;
    }
    profile.workspace_modules_imported = true;
    let fixed = sources("Vaste knoppen");
    let (touches, workspaces) = (sources("Schermtoetsen"), sources("Werkruimten"));
    let pages: Vec<String> = profile.pages.iter().map(|p| p.name.clone()).collect();
    let controls = |prefix: &str| -> Vec<Value> {
        fixed.iter().find(|s| s.name.starts_with(prefix)).and_then(|s| s.raw["controls"].as_array().cloned()).unwrap_or_default()
    };
    let mut keys: Vec<(&mut crate::config::KeyBinding, Value)> = profile.round.iter_mut().zip(controls("Ronde")).collect();
    let mut by_index: Vec<Option<&mut crate::config::KeyBinding>> = profile.square.iter_mut().map(Some).collect();
    for (n, c) in controls("Vierkante").into_iter().enumerate().take(12) {
        if let Some(k) = by_index[SQUARE_ORDER[n]].take() {
            keys.push((k, c));
        }
    }
    for (k, c) in keys {
        for (field, mine) in [("pressAction", &mut k.action), ("fnPressAction", &mut k.fn_action)] {
            let Some((new, _)) = workspace(string(&c, field), &workspaces, &touches, &pages) else { continue };
            // (only where the button still does what was taken over: your own choice stays)
            if let Action::Sequence { steps } = &new
                && steps.last() == Some(mine)
            {
                *mine = new;
            }
        }
    }
    true
}

/// The original counts the square buttons per block, column by column.
const SQUARE_ORDER: [usize; 12] = [0, 2, 4, 1, 3, 5, 6, 8, 10, 7, 9, 11];

/// Fixed buttons taken over before "Toets vasthouden" existed: the original's
/// held modifier (round button 4: Alt), where the button still does what it did
/// out of the box.
fn import_hold_keys(profile: &mut Profile) -> bool {
    if profile.hold_keys_imported {
        return false;
    }
    profile.hold_keys_imported = true;
    let fixed = sources("Vaste knoppen");
    let Some(round) = fixed.iter().find(|s| s.name.starts_with("Ronde")) else { return true };
    let general = Profile::general();
    let (touches, knobs) = (sources("Schermtoetsen"), sources("Draaiknoppen"));
    for (i, c) in round.raw["controls"].as_array().into_iter().flatten().enumerate().take(8) {
        let a = command(string(c, "pressAction"), None, &touches, &knobs, profile.lightroom_page);
        if matches!(a, Action::HoldKey { .. }) && profile.round[i].action == general.round[i].action {
            profile.round[i].action = a;
        }
    }
    true
}

/// The original's "add to mask" and "subtract from mask" keys opened a list of mask
/// kinds. Here each gets a page with a key per kind: a tap adds (or subtracts) that
/// kind to the selected mask and goes back to the page the key was on.
fn add_mask_pages(profile: &mut Profile) -> bool {
    let folders: [(&str, &str, &str); 2] = [
        ("LightroomAddToMaskCommandFolder", "MaskAdd", t!("Add to mask")),
        ("LightroomSubsctractMaskingCommandFolder", "MaskSubtract", t!("Subtract from mask")),
    ];
    let mut changed = false;
    for (folder, command, title) in folders {
        for from in 0..profile.pages.len() {
            for k in 0..profile.pages[from].keys.len() {
                let is_folder = matches!(&profile.pages[from].keys[k].action, Action::Unavailable { command: c } if c.ends_with(folder));
                if !is_folder {
                    continue;
                }
                let color = profile.pages[from].keys.iter().map(|k| k.color).find(|c| *c != UNAVAILABLE).unwrap_or(PALETTE[1]);
                let mut page = Page::empty(&format!("{} · {title}", profile.pages[from].name), color);
                for (i, (kind, name)) in crate::lightroom::MASK_KINDS.iter().enumerate().take(11) {
                    page.keys[i] = KeyBinding {
                        label: crate::i18n::tr(name).into(),
                        color,
                        action: Action::Sequence {
                            steps: vec![Action::Lightroom { parameter: format!("{command}~{kind}"), direction: 0 }, Action::GotoPage { page: from }],
                        },
                        ..Default::default()
                    };
                }
                page.keys[11] = KeyBinding { label: t!("Back").into(), color, action: Action::GotoPage { page: from }, ..Default::default() };
                let index = profile.pages.len();
                let knobs = profile.default_knobs(from);
                profile.knob_defaults.insert(index, knobs);
                if let Some(w) = profile.default_wheel(from) {
                    profile.wheel_defaults.insert(index, w);
                }
                profile.pages.push(page);
                let key = &mut profile.pages[from].keys[k];
                key.action = Action::GotoPage { page: index };
                key.label = title.into();
                if key.color == UNAVAILABLE {
                    key.color = color;
                }
                changed = true;
            }
        }
    }
    changed
}

pub fn upgrade(profile: &mut Profile) {
    // nothing imported: the profile keeps CTnext's own Lightroom layout
    if profile.original_layout || !has_original() {
        return;
    }
    let first = profile.lightroom_page;
    let mut touches = sources("Schermtoetsen");
    // Keep the three physical starter page buttons useful: Basic, Color, Library.
    touches.sort_by_key(|s| match (s.mode.as_str(), s.name.as_str()) {
        ("Develop", "Basic Adj. Page") => 0,
        ("Develop", "Color Adj. Page") => 1,
        ("Library", _) => 2,
        _ => 3,
    });
    let mut knobs = sources("Draaiknoppen");
    // within what a profile may have (a file from outside: never a huge profile, which
    // would be kept and built again at every start); the starter pages and the
    // personal ones come first
    touches.truncate(crate::config::MAX_PAGES.saturating_sub(first + 3));
    knobs.truncate(crate::config::MAX_PAGES);
    let workspaces = sources("Werkruimten");
    let mut baseline = Profile::general();
    baseline.pages = (0..first).map(|_| Page::empty("", PALETTE[1])).collect();
    baseline.app = "Lightroom Classic".into();
    crate::lightroom::prepare_starter(&mut baseline);
    // Preserve complete edited starter pages as personal pages before replacing them.
    // Edited means other actions: names and labels follow the language the page was made
    // in, so a starter page made in Dutch is not "edited" when CTnext now speaks English.
    let actions = |p: &Page| {
        let mut out: Vec<Action> = p.keys.iter().flat_map(|k| [k.action.clone(), k.fn_action.clone()]).collect();
        out.extend(p.knobs.iter().flat_map(|k| [k.left.clone(), k.right.clone(), k.press.clone()]));
        out
    };
    let mut personal = Vec::new();
    for (i, mine) in profile.pages.iter().enumerate().skip(first).take(3) {
        if baseline.pages.get(i).is_none_or(|b| actions(mine) != actions(b)) {
            let mut page = mine.clone();
            page.name = t!("My settings · {p0}", p0 = page.name);
            personal.push(page);
        }
    }
    let mut imported = Vec::new();
    for (i, src) in touches.iter().enumerate() {
        let mut page = Page::empty(&format!("{} · {}", src.mode, src.name), PALETTE[i % PALETTE.len()]);
        for (k, c) in src.raw["controls"].as_array().into_iter().flatten().take(12).enumerate() {
            let raw = string(c, "pressAction");
            let action = command(raw, None, &touches, &knobs, first);
            let label = match &action {
                Action::GotoPage { page } => touches[*page - first].name.clone(),
                Action::GotoKnobPage { page } => knobs[*page].name.clone(),
                _ => title(raw),
            };
            let unavailable = matches!(action, Action::Unavailable { .. });
            page.keys[k] = KeyBinding { label, action, color: if unavailable { UNAVAILABLE } else { PALETTE[i % PALETTE.len()] }, ..Default::default() };
        }
        let id = string(&src.raw, "name");
        let bank = workspaces
            .iter()
            .find(|w| w.raw["touchPageNames"].as_array().is_some_and(|ids| ids.iter().any(|v| v.as_str() == Some(id))))
            .and_then(|w| w.raw["encoderPageNames"][0].as_str())
            .and_then(|id| knobs.iter().position(|k| string(&k.raw, "name") == id))
            .unwrap_or(0);
        profile.knob_defaults.insert(first + i, bank);
        imported.push(page);
    }
    profile.knob_pages = knobs
        .iter()
        .map(|src| {
            let workspace = workspaces
                .iter()
                .find(|w| w.raw["encoderPageNames"].as_array().is_some_and(|ids| ids.iter().any(|v| v.as_str() == Some(string(&src.raw, "name")))));
            let mut page = Page::empty(&format!("{} · {} · {}", src.mode, workspace.map(|w| w.name.as_str()).unwrap_or(""), src.name), PALETTE[1]);
            for (i, c) in src.raw["controls"].as_array().into_iter().flatten().take(6).enumerate() {
                let raw = string(c, "rotateAction");
                page.knobs[i] = KnobBinding {
                    label: title(raw),
                    left: command(raw, Some(-1), &touches, &knobs, first),
                    right: command(raw, Some(1), &touches, &knobs, first),
                    press: command(string(c, "pressAction"), None, &touches, &knobs, first),
                    ..Default::default()
                };
            }
            page
        })
        .collect();
    // Keep existing indices (and user navigation) stable, remap imported page links.
    // Older saved profiles can retain the migration flags after pages were
    // deleted. Reserve the replacement slots before indexing or remapping them.
    profile.pages.resize_with(profile.pages.len().max(first + 3), || Page::empty("", PALETTE[1]));
    let old_len = profile.pages.len();
    let remap = |i: usize| if i < first + 3 { i } else { old_len + i - first - 3 };
    // every imported link, also inside macros and on the imported knob pages (built with
    // the pages one after another; the 4th and later now come after your own pages)
    let mut relink = |a: &mut Action| {
        if let Action::GotoPage { page } = a {
            *page = remap(*page);
        }
    };
    for p in imported.iter_mut().chain(profile.knob_pages.iter_mut()) {
        p.for_each_top("", &mut |_, a| a.walk_mut(&mut relink));
    }
    profile.knob_defaults = std::mem::take(&mut profile.knob_defaults).into_iter().map(|(k, v)| (remap(k), v)).collect();
    for (i, page) in imported.into_iter().enumerate() {
        if i < 3 {
            profile.pages[first + i] = page;
        } else {
            profile.pages.push(page);
        }
    }
    for i in 0..old_len {
        if (first..first + 3).contains(&i) {
            continue;
        }
        profile.knob_defaults.insert(i, profile.knob_pages.len());
        profile.knob_pages.push(profile.pages[i].clone());
    }
    for page in personal {
        profile.knob_defaults.insert(profile.pages.len(), profile.knob_pages.len());
        profile.knob_pages.push(page.clone());
        profile.pages.push(page);
    }
    for (i, label) in [t!("Basic"), t!("Color"), t!("Library")].iter().enumerate() {
        if profile.round[i].action == (Action::GotoPage { page: first + i }) {
            profile.round[i].label = (*label).into();
        }
    }
    profile.original_layout = true;
    // the imported pages get their symbols (once), and their wheel pages
    profile.icons_added = false;
    profile.wheel_pages_added = false;
    // wheel pages made now are imported too: their links move the same way
    if add_wheel_pages(profile) {
        for w in &mut profile.wheel_pages {
            for item in w.items.iter_mut().chain(std::iter::once(&mut w.turn)) {
                for a in [&mut item.press, &mut item.left, &mut item.right] {
                    a.walk_mut(&mut relink);
                }
            }
        }
    }
    import_fixed_buttons(profile);
}

/// Colour of keys whose original command CTnext can't do yet.
const UNAVAILABLE: [u8; 3] = [185, 125, 45];

/// Fill source artwork and migrate only recognized original bindings, preserving edits.
pub fn enhance(profile: &mut Profile) -> bool {
    if !has_original() {
        return false;
    }
    let touches = sources("Schermtoetsen");
    let knobs = sources("Draaiknoppen");
    let mut changed = add_wheel_pages(profile);
    changed |= relabel_wheel_pages(profile);
    changed |= add_mask_pages(profile);
    changed |= import_fixed_buttons(profile);
    let artwork = |raw: &str, icon: &mut String, tint: &mut bool| {
        let Some(id) = raw.strip_prefix("$Lightroom___") else {
            return false;
        };
        let Some(name) = crate::symbols::lightroom(id) else {
            return false;
        };
        if !(icon.is_empty() || icon.starts_with("builtin:lrc/")) {
            return false;
        }
        *icon = format!("tabler:{name}");
        *tint = true;
        true
    };
    for page in &mut profile.pages {
        let Some(src) = touches.iter().find(|s| page.name == format!("{} · {}", s.mode, s.name)) else {
            continue;
        };
        // keys that become available lose the amber "not yet" colour
        let page_color = page.keys.iter().map(|k| k.color).find(|c| *c != UNAVAILABLE).unwrap_or(PALETTE[1]);
        for (key, control) in page.keys.iter_mut().zip(src.raw["controls"].as_array().into_iter().flatten()) {
            let raw = string(control, "pressAction");
            let expected = command(raw, None, &touches, &knobs, profile.lightroom_page);
            let old = match raw {
                "$Lightroom___ActivateDevelopTool___crop" => "r",
                "$Lightroom___ResetCrop" => "cmd+alt+r",
                _ => "",
            };
            if (!old.is_empty() && key.action == (Action::Shortcut { keys: old.into() }))
                || key.action == (Action::Unavailable { command: raw.into() }) && !matches!(expected, Action::Unavailable { .. })
            {
                key.action = expected.clone();
                changed = true;
                if key.color == UNAVAILABLE {
                    key.color = page_color;
                }
            }
            if key.action == expected {
                changed |= artwork(raw, &mut key.icon, &mut key.icon_tint);
            }
        }
    }
    for page in &mut profile.knob_pages {
        let Some(src) = knobs.iter().find(|s| page.name.starts_with(&format!("{} · ", s.mode)) && page.name.ends_with(&format!(" · {}", s.name))) else {
            continue;
        };
        for (knob, control) in page.knobs.iter_mut().zip(src.raw["controls"].as_array().into_iter().flatten()) {
            let raw = string(control, "rotateAction");
            let (left, right) =
                (command(raw, Some(-1), &touches, &knobs, profile.lightroom_page), command(raw, Some(1), &touches, &knobs, profile.lightroom_page));
            if knob.right == (Action::Unavailable { command: raw.into() }) && !matches!(right, Action::Unavailable { .. }) {
                knob.left = left;
                knob.right = right.clone();
                changed = true;
            }
            let press_raw = string(control, "pressAction");
            let press = command(press_raw, None, &touches, &knobs, profile.lightroom_page);
            if knob.press == (Action::Unavailable { command: press_raw.into() }) && !matches!(press, Action::Unavailable { .. }) {
                knob.press = press;
                changed = true;
            }
            if knob.right == right {
                changed |= artwork(raw, &mut knob.icon, &mut knob.icon_tint);
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kept original is read back whole; damaged or cut short (a full disk, a file
    /// cut at `MAX_STORED`) it reads as none, never as a crash (rule 18).
    #[test]
    fn a_damaged_or_cut_off_stored_original_reads_as_none() {
        let text = std::fs::read_to_string("data/example-profile.json").expect("example profile");
        let original = crate::lp5::from_profile_info(&text).expect("example reads");
        let stored = serde_json::to_string(&original).expect("stored");
        assert!(read_stored(&stored).is_some());
        for cut in (0..stored.len()).step_by(97).filter(|&c| stored.is_char_boundary(c)) {
            assert!(read_stored(&stored[..cut]).is_none(), "cut at {cut} read as a profile");
        }
        assert!(read_stored("\u{0}\u{ff}{[[[").is_none());
    }

    #[test]
    fn migrates_crop_and_artwork_preserving_customizations() {
        let mut p = Profile::general();
        p.app = "Lightroom Classic".into();
        crate::lightroom::prepare(&mut p);
        let first = p.lightroom_page;
        assert_eq!(p.pages[first].keys[8].action, Action::Lightroom { parameter: "ToolCrop".into(), direction: 0 });
        assert_eq!(p.pages[first].keys[8].icon, "tabler:crop");
        p.pages[first].keys[8].action = Action::Shortcut { keys: "r".into() };
        p.pages[first].keys[8].icon = "custom.png".into();
        p.pages[first].keys[0].action = Action::Text { text: "mine".into() };
        assert!(enhance(&mut p));
        assert_eq!(p.pages[first].keys[8].action, Action::Lightroom { parameter: "ToolCrop".into(), direction: 0 });
        assert_eq!(p.pages[first].keys[8].icon, "custom.png");
        assert_eq!(p.pages[first].keys[0].action, Action::Text { text: "mine".into() });
        assert!(!enhance(&mut p));
        for page in p.pages.iter().chain(p.knob_pages.iter()) {
            for icon in page.keys.iter().map(|k| &k.icon).chain(page.knobs.iter().map(|k| &k.icon)) {
                if icon.starts_with("tabler:") {
                    let image = crate::icons::load(icon).unwrap();
                    assert!(image.px.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
                }
            }
        }
    }
    #[test]
    fn upgrades_saved_profiles_with_deleted_starter_pages() {
        for remaining in 0..3 {
            let mut p = Profile::general();
            p.app = "Lightroom Classic".into();
            crate::lightroom::prepare_starter(&mut p);
            let first = p.lightroom_page;
            p.pages.truncate(first + remaining);
            let existing = serde_json::to_value(&p.pages[..first]).unwrap();
            // Exercise the same serialized flags and missing slots as startup.
            let mut p: Profile = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
            assert_eq!(crate::lightroom::prepare(&mut p), Some(first));
            // every imported key page, plus the two mask kind pages
            assert_eq!(p.pages.len(), first + sources("Schermtoetsen").len() + 2);
            assert_eq!(serde_json::to_value(&p.pages[..first]).unwrap(), existing);
            assert!(p.original_layout);
            for page in &p.pages {
                for key in &page.keys {
                    if let Action::GotoPage { page } = key.action {
                        assert!(page < p.pages.len());
                    }
                }
            }
            let saved = serde_json::to_string(&p).unwrap();
            assert_eq!(crate::lightroom::prepare(&mut p), None);
            assert_eq!(serde_json::to_string(&p).unwrap(), saved);
        }
    }
    /// A page of your own after the three starter pages: every imported link (keys,
    /// macros, knob presses, wheel pages, fixed buttons) still goes to the page it went to
    /// without it (compared by name).
    #[test]
    fn imported_links_skip_your_own_later_pages() {
        let targets = |own: bool| {
            let mut p = Profile::general();
            p.app = "Lightroom Classic".into();
            crate::lightroom::prepare_starter(&mut p);
            let first = p.lightroom_page;
            p.pages.truncate(first + 3);
            if own {
                p.pages.push(crate::config::Page::empty("Mijn eigen pagina", [1, 2, 3]));
            }
            crate::lightroom::prepare(&mut p);
            let names: Vec<String> = p.pages.iter().map(|pg| pg.name.clone()).collect();
            let mut out = Vec::new();
            p.for_each_action_mut(&mut |a| {
                if let Action::GotoPage { page } = a {
                    out.push(names.get(*page).cloned().unwrap_or_default());
                }
            });
            out.sort();
            out
        };
        assert_eq!(targets(true), targets(false));
    }

    /// Wheel pages you removed stay removed at the next start (the import adds them once).
    #[test]
    fn removed_wheel_pages_stay_removed() {
        let mut p = Profile::general();
        p.app = "Lightroom Classic".into();
        crate::lightroom::prepare(&mut p);
        assert!(!p.wheel_pages.is_empty(), "the import brought wheel pages");
        p.wheel_pages.clear();
        p.wheel_defaults.clear();
        p.wheel_default = None;
        crate::lightroom::prepare(&mut p);
        assert!(p.wheel_pages.is_empty(), "removed wheel pages came back");
    }

    #[test]
    fn imports_original_banks_and_preserves_user_edits() {
        let mut p = Profile::general();
        p.app = "Lightroom Classic".into();
        crate::lightroom::prepare_starter(&mut p);
        let first = p.lightroom_page;
        p.pages[first].keys[0].label = "Mijn eigen toets".into();
        p.pages[first].keys[0].action = Action::Text { text: "persoonlijk".into() };
        crate::lightroom::prepare(&mut p);
        // the imported knob pages, the pages there were before, and the edited starter page
        let knob_pages = sources("Draaiknoppen").len() + first + 1;
        assert_eq!(p.knob_pages.len(), knob_pages);
        assert_eq!(p.pages.len(), first + sources("Schermtoetsen").len() + 1 + 2);
        let mine = p.pages.iter().find(|pg| pg.name.starts_with("My settings")).unwrap();
        assert_eq!(mine.keys[0].label, "Mijn eigen toets");
        assert_ne!(p.pages[first].keys[0].action, p.pages[first + 1].keys[0].action);
        let bank = p.default_knobs(first);
        assert_eq!(p.knob_pages[bank].knobs[0].right, Action::Lightroom { parameter: "Temperature".into(), direction: 1 });
        assert_eq!(p.knob_pages[bank].knobs[1].press, Action::Lightroom { parameter: "Exposure2012".into(), direction: 0 });
        let crop = p.knob_pages.iter().find(|k| k.name.ends_with("Crop Dials")).expect("crop dials");
        assert_eq!(crop.knobs[2].right, Action::Lightroom { parameter: "CropRotate".into(), direction: 1 });
        assert_eq!(crop.knobs[1].left, Action::Lightroom { parameter: "CropSize".into(), direction: -1 });
        assert_eq!(crop.knobs[1].press, Action::Lightroom { parameter: "CropSize".into(), direction: 0 });
        let local = p.knob_pages.iter().find(|k| k.name.ends_with("Local Dials")).expect("mask dials");
        assert_eq!(local.knobs[1].right, Action::Lightroom { parameter: "local_Exposure".into(), direction: 1 });
        assert_eq!(local.knobs[1].press, Action::Lightroom { parameter: "local_Exposure".into(), direction: 0 });
        let masking = p.pages.iter().find(|k| k.name == "Masking · Masking").expect("mask page");
        assert_eq!(masking.keys[4].action, Action::Lightroom { parameter: "MaskSubject".into(), direction: 0 });
        assert_eq!(masking.keys[8].action, Action::Lightroom { parameter: "MaskBrush".into(), direction: 0 });
        // Saved profiles from before the crop wheel get the crop dials linked once.
        let mut old = p.clone();
        let i = old.knob_pages.iter().position(|k| k.name.ends_with("Crop Dials")).unwrap();
        old.knob_pages[i].knobs[2].right = Action::Unavailable { command: "$Lightroom___RotateCropAreaSome".into() };
        old.knob_pages[i].knobs[2].left = Action::Unavailable { command: "$Lightroom___RotateCropAreaSome".into() };
        assert!(enhance(&mut old));
        assert_eq!(old.knob_pages[i].knobs[2].left, Action::Lightroom { parameter: "CropRotate".into(), direction: -1 });
        let before = serde_json::to_string(&p).unwrap();
        assert_eq!(crate::lightroom::prepare(&mut p), None);
        assert_eq!(before, serde_json::to_string(&p).unwrap());
        let restored: Profile = serde_json::from_str(&before).unwrap();
        assert_eq!(restored.knob_pages.len(), knob_pages);
        for page in &p.pages {
            for key in &page.keys {
                match key.action {
                    Action::GotoPage { page } => assert!(page < p.pages.len()),
                    Action::GotoKnobPage { page } => assert!(page < p.knob_pages.len()),
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod coverage {
    use crate::config::{Action, Profile};

    fn unavailable(p: &Profile) -> Vec<String> {
        let mut out = Vec::new();
        let mut see = |a: &Action| {
            if let Action::Unavailable { command } = a {
                out.push(command.clone())
            }
        };
        for page in p.pages.iter().chain(p.knob_pages.iter()) {
            for k in &page.keys {
                see(&k.action);
            }
            for k in &page.knobs {
                see(&k.left);
                see(&k.right);
                see(&k.press);
            }
        }
        out
    }

    #[test]
    fn most_original_commands_are_linked() {
        let mut p = Profile::general();
        p.app = "Lightroom Classic".into();
        crate::lightroom::prepare(&mut p);
        let left = unavailable(&p);
        let mut unique: Vec<_> = left.clone();
        unique.sort();
        unique.dedup();
        eprintln!("{} not linked ({} distinct): {unique:#?}", left.len(), unique.len());
        assert!(unique.iter().all(|c| !c.contains("QuickDevelop") && !c.contains("Filter") && !c.contains("ApplyDevelopPreset")));
    }
}

#[cfg(test)]
mod wheel_import {
    use crate::config::{Action, Profile, WheelLayout};

    #[test]
    fn wheel_pages_come_along() {
        let mut p = Profile::general();
        p.app = "Lightroom Classic".into();
        crate::lightroom::prepare(&mut p);
        assert_eq!(p.wheel_pages.len(), super::sources("Wiel").len());
        assert!(!p.wheel_defaults.is_empty());
        let vignette = p.wheel_pages.iter().find(|w| w.name == "Vignette Wheel").unwrap();
        assert_eq!(vignette.layout, WheelLayout::List);
        assert_eq!(vignette.items[1].right, Action::Lightroom { parameter: "PostCropVignetteAmount".into(), direction: 1 });
        let tools = p.wheel_pages.iter().find(|w| w.name == "Tools Wheel").unwrap();
        assert_eq!(tools.layout, WheelLayout::Cross);
        assert!(matches!(tools.items[0].press, Action::GotoWheelPage { .. }));
        assert_eq!(tools.turn.right, Action::Shortcut { keys: "right".into() });
        let mut missing = Vec::new();
        for w in &p.wheel_pages {
            for it in &w.items {
                for a in [&it.left, &it.right, &it.press] {
                    if let Action::Unavailable { command } = a {
                        missing.push(format!("{}: {command}", w.name));
                    }
                }
            }
        }
        eprintln!("wheel items not linked: {missing:#?}");
        // a picture of a few wheel pages, to look at
        let r = crate::render::Renderer::new();
        if let Ok(dir) = std::env::var("CTNEXT_WHEEL_SHOTS") {
            for name in ["Vignette Wheel", "Tools Wheel", "Rating Wheel", "Crop Wheel", "Brush Wheel"] {
                let w = p.wheel_pages.iter().find(|w| w.name == name).unwrap();
                let c = if w.layout == WheelLayout::List {
                    r.wheel_list(w.items.first().map(|i| i.label.as_str()).unwrap_or(""), &w.name, 0.0)
                } else {
                    let labels: Vec<&str> = w.items.iter().map(|i| i.label.as_str()).collect();
                    r.wheel_zones(w.layout, &labels, &[], Some(0), 0.0)
                };
                let f = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
                let mut e = png::Encoder::new(f, 240, 240);
                e.set_color(png::ColorType::Rgba);
                e.write_header().unwrap().write_image_data(&c.rgba).unwrap();
            }
        }
    }
}

#[cfg(test)]
mod fixed_import {
    use crate::config::{Action, Profile};

    #[test]
    fn fixed_buttons_and_fn_actions() {
        let mut p = Profile::general();
        p.app = "Lightroom Classic".into();
        crate::lightroom::prepare(&mut p);
        for (i, k) in p.round.iter().enumerate() {
            eprintln!("rond {}: {} = {} | Fn: {}", i + 1, k.label, k.action.describe(), k.fn_action.describe());
        }
        for (i, k) in p.square.iter().enumerate() {
            eprintln!("vierkant {i}: {} = {} | Fn: {}", k.label, k.action.describe(), k.fn_action.describe());
        }
        assert_eq!(p.square[5].action, Action::MacFn { page: None, to: crate::config::FnTo::Both });
        assert_eq!(p.square[10].action, Action::MacFn { page: None, to: crate::config::FnTo::Both });
        // a workspace of the original's Library: Lightroom goes to the Library, and the
        // console to the workspace's page
        assert!(
            matches!(&p.round[0].action, Action::Sequence { steps } if matches!(steps.as_slice(), [Action::Lightroom { parameter, .. }, Action::GotoPage { .. }] if parameter == "LibraryGrid")),
            "{:?}",
            p.round[0].action
        );
        assert_ne!(p.square[2].fn_action, Action::None);
        assert_eq!(p.round[3].action, Action::HoldKey { key: "alt".into() });
    }

    /// A profile whose fixed buttons were taken over when a workspace was only its page:
    /// such a button now also switches Lightroom's module, one you changed stays.
    #[test]
    fn workspace_buttons_taken_over_earlier_also_switch_the_module() {
        let mut p = Profile::general();
        p.app = "Lightroom Classic".into();
        crate::lightroom::prepare(&mut p);
        let Action::Sequence { steps } = p.round[0].action.clone() else { panic!("{:?}", p.round[0].action) };
        let Action::Sequence { steps: fn_steps } = p.round[0].fn_action.clone() else { panic!("{:?}", p.round[0].fn_action) };
        // as an earlier version left it; the Fn action changed by hand
        p.round[0].action = steps[1].clone();
        p.round[0].fn_action = Action::Shortcut { keys: "cmd+k".into() };
        p.workspace_modules_imported = false;
        crate::lightroom::prepare(&mut p);
        assert_eq!(p.round[0].action, Action::Sequence { steps });
        assert_eq!(p.round[0].fn_action, Action::Shortcut { keys: "cmd+k".into() });
        assert_ne!(p.round[0].fn_action, Action::Sequence { steps: fn_steps });
        // once: going back to only the page later is kept
        p.round[0].action = Action::GotoPage { page: 1 };
        crate::lightroom::prepare(&mut p);
        assert_eq!(p.round[0].action, Action::GotoPage { page: 1 });
    }
}

#[cfg(test)]
mod keyboard {
    #[test]
    fn an_original_profiles_key_names_become_shortcuts() {
        let k = |s: &str| super::keyboard_key(s);
        assert_eq!(k("ControlOrCommand+Shift+KeyD___1043___Cmd+Shift+D___").as_deref(), Some("cmd+shift+d"));
        assert_eq!(k("AltOrOption+ArrowLeft___1043___Opt+ArrowLeft___").as_deref(), Some("alt+left"));
        assert_eq!(k("Divide___1043___Divide___").as_deref(), Some("/"));
        assert_eq!(k("Space___1043___Space___").as_deref(), Some("space"));
        assert_eq!(k("ControlOrCommand+AltOrOption+Shift+Comma___1043___x___").as_deref(), Some("cmd+alt+shift+,"));
        // a lone modifier can't be a shortcut
        assert_eq!(k("AltOrOption+None___1043___Opt___"), None);
    }
}

#[cfg(test)]
mod hostile {
    use super::*;

    /// (the tests below each add parts to the one imported profile: one at a time, or
    /// one could put back the parts without the other's)
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A macro that calls itself, and two that call each other, are followed only so
    /// far: the import ends (rule 18), and the steps it did not follow do nothing.
    #[test]
    fn a_macro_that_calls_itself_ends() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
        // the made-up profile, with three macros added that loop (names of their own:
        // the other tests do not look them up)
        let mut parts: Vec<(String, Source)> = all_parts().iter().cloned().collect();
        let looping = |name: &str, calls: &[&str]| {
            let actions: Vec<String> = calls.iter().map(|c| format!("$@Generic___@Macro___{c}")).collect();
            (
                "Macro".to_string(),
                Source { mode: String::new(), name: name.into(), raw: std::sync::Arc::new(serde_json::json!({ "name": name, "actions": actions })) },
            )
        };
        parts.push(looping("loop-self", &["loop-self"]));
        parts.push(looping("loop-a", &["loop-b", "loop-b"]));
        parts.push(looping("loop-b", &["loop-a", "loop-a"]));
        *SOURCE.write().unwrap_or_else(|p| p.into_inner()) = Some(std::sync::Arc::new(parts));
        crate::util::hostile::must_finish("lrc macro", || {
            for name in ["loop-self", "loop-a"] {
                let a = command(&format!("$@Generic___@Macro___{name}"), None, &[], &[], 0);
                assert!(matches!(a, Action::Sequence { .. }), "{a:?}");
                // somewhere down, a step is left doing nothing
                assert!(format!("{a:?}").contains("Unavailable"));
            }
        });
    }

    /// A made-up profile with one huge macro that calls itself at every step: the
    /// import does only so much work for it, and what it makes stays small.
    #[test]
    fn a_huge_macro_makes_no_more_than_a_small_one() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
        fn count(a: &Action) -> usize {
            match a {
                Action::Sequence { steps } => 1 + steps.iter().map(count).sum::<usize>(),
                _ => 1,
            }
        }
        let mut parts: Vec<(String, Source)> = all_parts().iter().cloned().collect();
        let steps: Vec<String> = (0..200_000).map(|_| "$@Generic___@Macro___huge".to_string()).collect();
        let raw = serde_json::json!({ "name": "huge", "actions": steps });
        parts.push(("Macro".into(), Source { mode: String::new(), name: "huge".into(), raw: std::sync::Arc::new(raw) }));
        *SOURCE.write().unwrap_or_else(|p| p.into_inner()) = Some(std::sync::Arc::new(parts));
        crate::util::hostile::must_finish("lrc huge macro", || {
            let a = command("$@Generic___@Macro___huge", None, &[], &[], 0);
            assert!(matches!(a, Action::Sequence { .. }), "{a:?}");
            // (a few steps more than the work allowed: one stand-in per macro cut short)
            assert!(count(&a) < 3 * MACRO_WORK, "{}", count(&a));
        });
    }
}
