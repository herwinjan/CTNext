//! Independent Lightroom SDK bridge; installed only for an explicitly linked profile.
use crate::config::{Action, KeyBinding, KnobBinding, PALETTE, Page, Profile};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const PARAMETERS: &[(&str, &str)] = &[
    ("Exposure2012", "Exposure"),
    ("Contrast2012", "Contrast"),
    ("Highlights2012", "Highlights"),
    ("Shadows2012", "Shadows"),
    ("Whites2012", "Whites"),
    ("Blacks2012", "Blacks"),
    ("Temperature", "Temperature"),
    ("Tint", "Tint"),
    ("Clarity2012", "Clarity"),
    ("Vibrance", "Vibrance"),
    ("Saturation", "Saturation"),
    ("Dehaze", "Dehaze"),
    ("Texture", "Texture"),
    ("SplitToningHighlightHue", "Split toning · highlights hue"),
    ("SplitToningHighlightSaturation", "Split toning · highlights saturation"),
    ("SplitToningBalance", "Split toning · balance"),
    ("SplitToningShadowHue", "Split toning · shadows hue"),
    ("SplitToningShadowSaturation", "Split toning · shadows saturation"),
    ("HueAdjustmentRed", "Hue · red"),
    ("SaturationAdjustmentRed", "Saturation · red"),
    ("LuminanceAdjustmentRed", "Luminance · red"),
    ("HueAdjustmentOrange", "Hue · orange"),
    ("SaturationAdjustmentOrange", "Saturation · orange"),
    ("LuminanceAdjustmentOrange", "Luminance · orange"),
    ("HueAdjustmentYellow", "Hue · yellow"),
    ("SaturationAdjustmentYellow", "Saturation · yellow"),
    ("LuminanceAdjustmentYellow", "Luminance · yellow"),
    ("HueAdjustmentGreen", "Hue · green"),
    ("SaturationAdjustmentGreen", "Saturation · green"),
    ("LuminanceAdjustmentGreen", "Luminance · green"),
    ("HueAdjustmentAqua", "Hue · aqua"),
    ("SaturationAdjustmentAqua", "Saturation · aqua"),
    ("LuminanceAdjustmentAqua", "Luminance · aqua"),
    ("HueAdjustmentBlue", "Hue · blue"),
    ("SaturationAdjustmentBlue", "Saturation · blue"),
    ("LuminanceAdjustmentBlue", "Luminance · blue"),
    ("HueAdjustmentPurple", "Hue · purple"),
    ("SaturationAdjustmentPurple", "Saturation · purple"),
    ("LuminanceAdjustmentPurple", "Luminance · purple"),
    ("HueAdjustmentMagenta", "Hue · magenta"),
    ("SaturationAdjustmentMagenta", "Saturation · magenta"),
    ("LuminanceAdjustmentMagenta", "Luminance · magenta"),
    ("GrayMixerRed", "B&W mix · red"),
    ("GrayMixerOrange", "B&W mix · orange"),
    ("GrayMixerYellow", "B&W mix · yellow"),
    ("GrayMixerGreen", "B&W mix · green"),
    ("GrayMixerAqua", "B&W mix · aqua"),
    ("GrayMixerBlue", "B&W mix · blue"),
    ("GrayMixerPurple", "B&W mix · purple"),
    ("GrayMixerMagenta", "B&W mix · magenta"),
    ("DefringePurpleAmount", "Fringe purple · amount"),
    ("DefringePurpleHueHi", "Fringe purple · hue high"),
    ("DefringePurpleHueLo", "Fringe purple · hue low"),
    ("DefringeGreenAmount", "Fringe green · amount"),
    ("DefringeGreenHueHi", "Fringe green · hue high"),
    ("DefringeGreenHueLo", "Fringe green · hue low"),
    // Sliders of the selected mask (Masking panel).
    ("local_Temperature", "Mask · Temperature"),
    ("local_Tint", "Mask · Tint"),
    ("local_Exposure", "Mask · Exposure"),
    ("local_Contrast", "Mask · Contrast"),
    ("local_Highlights", "Mask · Highlights"),
    ("local_Shadows", "Mask · Shadows"),
    ("local_Whites", "Mask · Whites"),
    ("local_Blacks", "Mask · Blacks"),
    ("local_Texture", "Mask · Texture"),
    ("local_Clarity", "Mask · Clarity"),
    ("local_Dehaze", "Mask · Dehaze"),
    ("local_Saturation", "Mask · Saturation"),
    // sliders of the original wheel pages
    ("PostCropVignetteAmount", "Vignette · amount"),
    ("PostCropVignetteMidpoint", "Vignette · midpoint"),
    ("PostCropVignetteRoundness", "Vignette · roundness"),
    ("PostCropVignetteFeather", "Vignette · feather"),
    ("PostCropVignetteHighlightContrast", "Vignette · highlights"),
    ("PostCropVignetteStyle", "Vignette · style"),
    ("GrainAmount", "Grain · amount"),
    ("GrainSize", "Grain · size"),
    ("GrainFrequency", "Grain · roughness"),
    ("Sharpness", "Sharpening · amount"),
    ("SharpenRadius", "Sharpening · radius"),
    ("SharpenDetail", "Sharpening · detail"),
    ("SharpenEdgeMasking", "Sharpening · masking"),
    ("LuminanceSmoothing", "Noise · luminance"),
    ("LuminanceNoiseReductionDetail", "Noise · luminance detail"),
    ("LuminanceNoiseReductionContrast", "Noise · luminance contrast"),
    ("ColorNoiseReduction", "Noise · color"),
    ("ColorNoiseReductionDetail", "Noise · color detail"),
    ("ColorNoiseReductionSmoothness", "Noise · color smoothness"),
    ("ParametricShadows", "Curve · shadows"),
    ("ParametricDarks", "Curve · darks"),
    ("ParametricLights", "Curve · lights"),
    ("ParametricHighlights", "Curve · highlights"),
    ("ParametricShadowSplit", "Curve · shadow split"),
    ("ParametricMidtoneSplit", "Curve · midtone split"),
    ("ParametricHighlightSplit", "Curve · highlight split"),
    ("PerspectiveVertical", "Transform · vertical"),
    ("PerspectiveHorizontal", "Transform · horizontal"),
    ("PerspectiveRotate", "Transform · rotate"),
    ("PerspectiveScale", "Transform · scale"),
    ("PerspectiveAspect", "Transform · aspect"),
    ("PerspectiveX", "Transform · X offset"),
    ("PerspectiveY", "Transform · Y offset"),
    ("LensManualDistortionAmount", "Lens · distortion"),
    ("LensProfileDistortionScale", "Lens profile · distortion"),
    ("LensProfileVignettingScale", "Lens profile · vignetting"),
    ("ShadowTint", "Calibration · shadow tint"),
    ("RedHue", "Calibration · red hue"),
    ("RedSaturation", "Calibration · red saturation"),
    ("GreenHue", "Calibration · green hue"),
    ("GreenSaturation", "Calibration · green saturation"),
    ("BlueHue", "Calibration · blue hue"),
    ("BlueSaturation", "Calibration · blue saturation"),
];

pub const COMMANDS: &[(&str, &str)] = &[
    ("ToolCrop", "Open crop"),
    ("CropApply", "Finish crop"),
    ("CropReset", "Reset crop"),
    ("ToolSpot", "Healing"),
    ("ToolBrush", "Brush"),
    ("ToolGradient", "Linear gradient"),
    ("ToolRadial", "Radial gradient"),
    ("AutoTone", "Auto"),
    ("AutoWhiteBalance", "Auto white balance"),
    ("ToggleColorMode", "Color / black & white"),
    ("ModuleDevelop", "Develop"),
    ("LibraryGrid", "Library (grid)"),
    ("LibraryLoupe", "Library (loupe)"),
    ("FlagPick", "Flag as pick"),
    ("FlagReject", "Reject"),
    ("FlagNone", "Remove flag"),
    ("TogglePick", "Pick flag on/off"),
    ("ToggleReject", "Reject flag on/off"),
    ("Rating0", "No stars"),
    ("Rating1", "1 star"),
    ("Rating2", "2 stars"),
    ("Rating3", "3 stars"),
    ("Rating4", "4 stars"),
    ("Rating5", "5 stars"),
    ("Undo", "Undo"),
    ("Redo", "Redo"),
    ("CropRotate", "Rotate crop"),
    ("CropSize", "Crop size"),
    ("MaskBrush", "New brush mask"),
    ("MaskLinear", "New linear gradient"),
    ("MaskRadial", "New radial gradient"),
    ("MaskSubject", "Select subject"),
    ("MaskSky", "Select sky"),
    ("MaskInvert", "Invert mask"),
    ("MaskDelete", "Delete mask"),
    ("MaskDeleteTool", "Delete mask component"),
    ("ToolNone", "Close tool"),
    ("Zoom", "Zoom"),
    ("LensProfile", "Lens profile correction on/off"),
    ("UprightToggle", "Upright on/off"),
    ("UprightCycle", "Upright: next mode"),
    ("SpotSize", "Remove: brush size"),
    ("SpotFeather", "Remove: feather"),
    ("SpotVisualize", "Remove: show spots"),
];

/// Commands that carry an argument, written as "Name~argument" in the parameter:
/// Preset~Folder|Name, Filter~rating=3, Export~Folder/Name, Aspect~16:9.
pub const WITH_ARGUMENT: &[(&str, &str)] = &[
    ("Preset", "Preset"),
    ("Filter", "Filter"),
    ("Export", "Export with"),
    ("Aspect", "Crop"),
    ("MaskAdd", "Add to mask"),
    ("MaskSubtract", "Subtract from mask"),
    ("QuickDevelop", "Quick Develop"),
];

/// Mask kinds for adding to or subtracting from a mask: (argument, Dutch name).
pub const MASK_KINDS: &[(&str, &str)] = &[
    ("brush", "Brush"),
    ("gradient", "Linear gradient"),
    ("radialGradient", "Radial gradient"),
    ("aiSelection/subject", "Subject"),
    ("aiSelection/sky", "Sky"),
    ("aiSelection/background", "Background"),
    ("aiSelection/objects", "Objects"),
    ("aiSelection/people", "People"),
    ("rangeMask/color", "Color range"),
    ("rangeMask/luminance", "Luminance range"),
    ("rangeMask/depth", "Depth range"),
];

/// A saved export preset of Lightroom.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportPreset {
    /// "Folder/File", the argument of an Export command.
    pub id: String,
    pub folder: String,
    /// The name Lightroom shows (the file name can differ: "1-1" for "1:1").
    pub title: String,
}

/// The part of an export preset read for its title (it is near the top; presets are a few KB).
const MAX_TEMPLATE: u64 = 1_000_000;

/// The export presets in Lightroom's Export Presets folder, by folder and name.
pub fn export_presets() -> Vec<ExportPreset> {
    let Some(root) = dirs::home_dir().map(|h| h.join("Library/Application Support/Adobe/Lightroom/Export Presets")) else { return Vec::new() };
    let mut out = Vec::new();
    for folder in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let folder_name = folder.file_name().to_string_lossy().to_string();
        for file in std::fs::read_dir(folder.path()).into_iter().flatten().flatten() {
            let path = file.path();
            if path.extension().is_none_or(|e| e != "lrtemplate") {
                continue;
            }
            let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
            let title = crate::catalog::read_at_most(&path, MAX_TEMPLATE).and_then(|text| template_title(&text)).unwrap_or_else(|| stem.clone());
            out.push(ExportPreset { id: format!("{folder_name}/{stem}"), folder: folder_name.clone(), title });
        }
    }
    out.sort_by_key(|a| (a.folder.to_lowercase(), a.title.to_lowercase()));
    out
}

/// A develop preset of Lightroom, as the bridge lists it (version 11 and later).
#[derive(Clone, Debug, PartialEq)]
pub struct DevelopPreset {
    /// "Folder|Name", the argument of a Preset command.
    pub id: String,
    pub folder: String,
    pub name: String,
}

/// The develop presets Lightroom told CTnext about last, in Lightroom's order. The
/// list stays after Lightroom quits; it is empty before a bridge of version 11 ran.
pub fn develop_presets() -> Vec<DevelopPreset> {
    let Ok(path) = root().map(|r| r.join("develop-presets")) else { return Vec::new() };
    // a file far larger than 5000 names is not the bridge's
    if std::fs::metadata(&path).map_or(true, |m| m.len() > 2_000_000) {
        return Vec::new();
    }
    std::fs::read_to_string(path).map(|text| parse_develop_presets(&text)).unwrap_or_default()
}

/// "Folder|Name" lines: the folder ends at the first "|" (as the bridge's Preset reads
/// it); empty names are skipped and at most 5000 are taken.
fn parse_develop_presets(text: &str) -> Vec<DevelopPreset> {
    text.lines()
        .filter_map(|line| {
            let (folder, name) = line.split_once('|')?;
            (!name.trim().is_empty() && !line.chars().any(char::is_control)).then(|| DevelopPreset {
                id: line.to_string(),
                folder: folder.to_string(),
                name: name.to_string(),
            })
        })
        .take(5000)
        .collect()
}

/// The preset's own title: the first `title = "…"` line (before the settings).
fn template_title(text: &str) -> Option<String> {
    let line = text.lines().find(|l| l.trim_start().starts_with("title ="))?;
    let start = line.find('"')? + 1;
    let end = line.rfind('"')?;
    let title = (end > start).then(|| line[start..end].replace("\\\"", "\""))?;
    // a translatable title (LOC/ZSTR "$$$/Key/Name=Shown text"): Lightroom shows the text
    // after the first "=", or the key's last part when there is none
    match title.strip_prefix("$$$/") {
        Some(key) => match key.split_once('=') {
            Some((_, shown)) if !shown.trim().is_empty() => Some(shown.to_string()),
            _ => key.rsplit('/').next().filter(|s| !s.is_empty()).map(str::to_string),
        },
        None => Some(title),
    }
}

/// Splits "Preset~Folder|Name" into ("Preset", "Folder|Name").
pub fn with_argument(id: &str) -> Option<(&str, &str)> {
    let (name, arg) = id.split_once('~')?;
    WITH_ARGUMENT.iter().any(|(n, _)| *n == name).then_some((name, arg))
}

/// The settings of the Library's Quick Develop CTnext can step (as the bridge's
/// `quickSettings`), with the Develop slider each is.
pub const QUICK_DEVELOP: &[(&str, &str)] = &[
    ("Exposure", "Exposure2012"),
    ("Contrast", "Contrast2012"),
    ("Highlights", "Highlights2012"),
    ("Shadows", "Shadows2012"),
    ("Whites", "Whites2012"),
    ("Blacks", "Blacks2012"),
    ("Clarity", "Clarity2012"),
    ("Vibrance", "Vibrance"),
    ("Saturation", "Saturation"),
];

/// A readable name for a command with an argument.
pub fn argument_label(id: &str) -> Option<String> {
    let (name, arg) = with_argument(id)?;
    Some(match name {
        "Preset" => t!("Preset {p0}", p0 = arg.rsplit('|').next().unwrap_or(arg)),
        "Export" => t!("Export: {p0}", p0 = arg.rsplit('/').next().unwrap_or(arg)),
        "Aspect" => t!("Crop {arg}", arg = arg),
        "QuickDevelop" => t!("Quick Develop {arg}", arg = arg),
        "MaskAdd" | "MaskSubtract" => {
            let kind = MASK_KINDS.iter().find(|(k, _)| *k == arg).map(|(_, n)| crate::i18n::tr(n)).unwrap_or(arg);
            t!("Mask {p0} {kind}", p0 = if name == "MaskAdd" { "+" } else { "−" }, kind = kind)
        }
        _ => match arg.split_once('=') {
            Some(("rating", n)) => t!("Filter ≥ {n} stars", n = n),
            Some(("pick", "1")) => t!("Filter flagged").into(),
            Some(("pick", "0")) => t!("Filter unflagged").into(),
            Some(("pick", _)) => t!("Filter rejected").into(),
            Some(("label", c)) => t!("Filter color {c}", c = c),
            _ => t!("Filter {arg}", arg = arg),
        },
    })
}
/// Commands turned like a knob (direction -2..=2, 0 resets) rather than pressed.
pub fn is_adjustable(id: &str) -> bool {
    matches!(id, "CropRotate" | "CropSize" | "Zoom" | "SpotSize" | "SpotFeather") || matches!(with_argument(id), Some(("QuickDevelop", _)))
}
pub fn is_command(id: &str) -> bool {
    COMMANDS.iter().any(|(p, _)| *p == id) || with_argument(id).is_some()
}

/// Bridge commands with the Lightroom shortcut that does the same thing, for when the
/// running bridge is too old for the command. Only unambiguous shortcuts are listed:
/// keys whose meaning changes with Lightroom's mode (x, a, o, arrows) stay keystrokes.
const SHORTCUTS: &[(&str, &str)] = &[
    ("ToolCrop", "r"),
    ("CropApply", "return"),
    ("CropReset", "cmd+alt+r"),
    ("ToolSpot", "q"),
    ("ToolBrush", "k"),
    ("ToolGradient", "m"),
    ("ToolRadial", "shift+m"),
    ("AutoTone", "cmd+u"),
    ("AutoWhiteBalance", "cmd+shift+u"),
    ("ToggleColorMode", "v"),
    ("ModuleDevelop", "d"),
    ("LibraryGrid", "g"),
    ("LibraryLoupe", "e"),
    ("FlagPick", "p"),
    ("FlagNone", "u"),
    ("TogglePick", "`"),
    ("Rating0", "0"),
    ("Rating1", "1"),
    ("Rating2", "2"),
    ("Rating3", "3"),
    ("Rating4", "4"),
    ("Rating5", "5"),
    ("Undo", "cmd+z"),
    ("Redo", "cmd+shift+z"),
    ("MaskBrush", "k"),
    ("MaskLinear", "m"),
    ("MaskRadial", "shift+m"),
];

/// The first bridge version that knows a command (crop came in 3, the rest in 4).
fn needs(id: &str) -> u32 {
    // the specific commands first: "MaskAdd~brush" also starts with "Mask"
    // (an older bridge asks Lightroom for tools it no longer has: the key does it)
    if matches!(with_argument(id), Some(("QuickDevelop", _))) {
        9
    } else if matches!(id, "ToolBrush" | "ToolGradient" | "ToolRadial") {
        8
    } else if matches!(with_argument(id), Some(("MaskAdd" | "MaskSubtract" | "Filter", _))) || matches!(id, "UprightToggle" | "UprightCycle") {
        7
    } else if matches!(id, "ToolCrop" | "CropApply" | "CropReset") {
        3
    } else if id.starts_with("Mask") || id.starts_with("local_") {
        5
    } else if with_argument(id).is_some()
        || matches!(id, "ToolNone" | "Zoom" | "LensProfile" | "UprightToggle" | "UprightCycle" | "SpotSize" | "SpotFeather" | "SpotVisualize")
    {
        6
    } else {
        4
    }
}

/// How an action on a Lightroom Classic page is best carried out right now: inside
/// Lightroom when the bridge knows it (no keyboard permission or focus needed), else
/// as Lightroom's own shortcut.
pub fn route(action: &Action, version: Option<u32>) -> Action {
    let v = version.unwrap_or(0);
    let keys_for = |id: &str| SHORTCUTS.iter().find(|(c, _)| *c == id).map(|(_, k)| *k);
    let command_for = |keys: &str| SHORTCUTS.iter().find(|(_, k)| *k == keys).map(|(c, _)| *c);
    match action {
        Action::Lightroom { parameter, .. } if is_command(parameter) && v < needs(parameter) => match keys_for(parameter) {
            Some(keys) => Action::Shortcut { keys: keys.into() },
            None => action.clone(),
        },
        Action::Shortcut { keys } => match command_for(&keys.to_lowercase()) {
            Some(id) if v >= needs(id) => Action::Lightroom { parameter: id.into(), direction: 0 },
            _ => action.clone(),
        },
        _ => action.clone(),
    }
}

pub fn is_classic(app: &str) -> bool {
    let name = crate::catalog::app_display(app).to_lowercase();
    matches!(name.as_str(), "adobe lightroom classic" | "lightroom classic" | "lrc")
}

fn root() -> Result<PathBuf, String> {
    Ok(dirs::home_dir().ok_or(t!("No home folder found"))?.join("Library/Application Support/Adobe/Lightroom/Modules/CTnext.lrplugin"))
}

fn install_at(root: &Path) -> Result<(), String> {
    std::fs::create_dir_all(root.join("commands")).map_err(|e| e.to_string())?;
    // only this user may drop commands in the queue
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(root.join("commands"), std::fs::Permissions::from_mode(0o700));
    }
    for (name, body) in [
        ("Info.lua", include_str!("../lightroom/CTnext.lrplugin/Info.lua")),
        ("Init.lua", include_str!("../lightroom/CTnext.lrplugin/Init.lua")),
        ("Shutdown.lua", include_str!("../lightroom/CTnext.lrplugin/Shutdown.lua")),
        ("TranslatedStrings_nl.txt", include_str!("../lightroom/CTnext.lrplugin/TranslatedStrings_nl.txt")),
        ("TranslatedStrings_de.txt", include_str!("../lightroom/CTnext.lrplugin/TranslatedStrings_de.txt")),
    ] {
        let path = root.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(body) {
            // whole or not at all: Lightroom reloads Init.lua as soon as it changes
            let tmp = root.join(format!(".{name}.tmp"));
            std::fs::write(&tmp, body).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| t!("Installing the link: {e}", e = e))?;
        }
    }
    Ok(())
}

/// Puts the bridge into Lightroom's plug-in folder, only when Lightroom Classic has
/// been on this Mac (its own folder exists): nothing of Adobe's is made otherwise.
pub fn install() -> Result<(), String> {
    let root = root()?;
    let lightroom = root.parent().and_then(|m| m.parent()).ok_or("?")?;
    if !lightroom.exists() {
        return Err(t!("Lightroom Classic was not found on this Mac").into());
    }
    install_at(&root)
}

/// The bridge version Lightroom is running now (from a heartbeat at most 3 s old).
/// Version 2 handles every slider; crop commands arrived in 3; version 4 can be
/// reloaded from Lightroom's Plug-in Extras menu without restarting Lightroom; 8 makes
/// the brush and gradient tools masks (Lightroom 11 and later refuse the old tools).
pub const BRIDGE_VERSION: u32 = 11;

fn heartbeat_version(text: &str) -> Option<u32> {
    text.split_once('|')?.0.trim().parse().ok().filter(|v| *v >= 2)
}

pub fn running_version() -> Option<u32> {
    let path = root().ok()?.join("heartbeat");
    let age = std::fs::metadata(&path).ok()?.modified().ok()?.elapsed().ok()?;
    if age >= Duration::from_secs(3) {
        return None;
    }
    heartbeat_version(&std::fs::read_to_string(path).ok()?)
}

pub fn ready() -> bool {
    running_version().is_some()
}

/// What Lightroom shows now, from a version 4 heartbeat: the module (library, ...) or,
/// in Develop, the selected tool (loupe, crop, masking...), plus the straighten angle
/// while cropping; and where the slider CTnext asked about stands (see `watch`).
/// A slider in Lightroom, as the bridge reports it (see `LrState::slider`).
#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    pub name: String,
    /// Where it stands, 0..=1 over its range.
    pub at: f32,
    /// Where its 0 lies, 0..=1 over its range (None: not inside, as for Sharpness).
    pub zero: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct LrState {
    pub tool: String,
    pub angle: Option<f32>,
    /// The slider named in `watch`, and where it stands: 0 at its left end, 1 at its
    /// right; with where its 0 lies, when inside its range.
    pub slider: Option<Slider>,
}

fn parse_state(text: &str) -> Option<LrState> {
    let mut parts = text.trim().split('|');
    let version: u32 = parts.next()?.parse().ok()?;
    if version < 4 {
        return None;
    }
    parts.next()?;
    let tool = parts.next().unwrap_or("").to_string();
    let angle = parts.next().and_then(|a| a.parse().ok());
    // (from the bridge: a name and a number, never trusted further than that)
    let number = |n: &str| n.parse::<f32>().ok().filter(|a| a.is_finite()).map(|a| a.clamp(0.0, 1.0));
    let slider = parts.next().and_then(|s| s.split_once('=')).and_then(|(name, rest)| {
        let (at, zero) = rest.split_once(',').unwrap_or((rest, ""));
        let at = number(at)?;
        let name_ok = !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        name_ok.then(|| Slider { name: name.to_string(), at, zero: number(zero) })
    });
    Some(LrState { tool, angle, slider })
}

/// Asks the bridge where this slider stands ("" for none): its answer comes in the
/// heartbeat (see `LrState::slider`). The file is only written when the name changes.
pub fn watch(slider: &str) {
    use crate::util::LockExt;
    use std::sync::Mutex;
    static LAST: Mutex<Option<String>> = Mutex::new(None);
    let mut last = LAST.lk();
    if last.as_deref() == Some(slider) {
        return;
    }
    let Ok(dir) = root() else { return };
    if dir.exists() && std::fs::write(dir.join("watch"), slider).is_ok() {
        *last = Some(slider.to_string());
    }
}

pub fn state() -> Option<LrState> {
    running_version()?;
    parse_state(&std::fs::read_to_string(root().ok()?.join("heartbeat")).ok()?)
}

/// A message Lightroom wrote since the last call ("Selecteer eerst een foto..."), if any.
pub fn new_error() -> Option<String> {
    use std::sync::Mutex;
    static SEEN: Mutex<Option<SystemTime>> = Mutex::new(None);
    let path = root().ok()?.join("error");
    let changed = std::fs::metadata(&path).ok()?.modified().ok()?;
    let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let first = seen.is_none();
    if *seen == Some(changed) {
        return None;
    }
    *seen = Some(changed);
    // an old message from before CTnext started is no news
    if first && changed.elapsed().unwrap_or_default() > Duration::from_secs(10) {
        return None;
    }
    clean_error(&std::fs::read_to_string(&path).ok()?)
}

/// Lightroom's own prefix (`[string "..."]:123: `) is no help to read.
fn clean_error(text: &str) -> Option<String> {
    let text = text.rsplit_once("]:").map(|(_, t)| t.split_once(": ").map(|(_, m)| m).unwrap_or(t)).unwrap_or(text);
    // the plug-in speaks English: say it in the chosen language
    Some(crate::i18n::tr_message(text.trim())).filter(|t| !t.is_empty())
}

pub fn status() -> String {
    if let Ok(p) = root()
        && !p.join("Info.lua").exists()
    {
        return t!("Link not installed yet. Click Prepare the link again.").into();
    }
    match running_version() {
        Some(v) if v >= BRIDGE_VERSION => {
            // a message from Lightroom only while it is news (an hour), not one of days ago
            if let Ok(p) = root()
                && let Ok(meta) = std::fs::metadata(p.join("error"))
                && meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age < Duration::from_secs(3600))
                && let Ok(e) = std::fs::read_to_string(p.join("error"))
            {
                return t!("Lightroom link active. Last message from Lightroom: {p0}", p0 = clean_error(&e).unwrap_or_default());
            }
            t!("Lightroom link active. Click a button to change it.").into()
        }
        Some(_) => t!("Lightroom link active (older version): sliders work, buttons go through shortcuts. In Lightroom, choose File → Plug-in Extras → Connect CTnext once; then cropping and the other buttons work directly.").into(),
        None => t!("No connection with Lightroom Classic. Start Lightroom, or choose File → Plug-in Extras → Connect CTnext there. Is CTnext not in the Plug-in Manager? Choose File → Plug-in Manager → Add and pick CTnext.lrplugin in the folder you can open below.").into(),
    }
}

pub fn run(parameter: &str, direction: i32) -> Result<(), String> {
    let front = crate::actions::front_app().ok_or(t!("Lightroom Classic is not running"))?;
    if !is_classic(&front.name) && !is_classic(&front.path) {
        return Err(t!("Lightroom Classic is not running").into());
    }
    let valid = if is_command(parameter) {
        direction == 0 || (is_adjustable(parameter) && (-2..=2).contains(&direction))
    } else {
        PARAMETERS.iter().any(|(id, _)| *id == parameter) && (-1..=1).contains(&direction)
    };
    if !valid {
        return Err(t!("Unknown Lightroom command").into());
    }
    match running_version() {
        None => return Err(status()),
        Some(v) if (is_command(parameter) || parameter.starts_with("local_")) && v < needs(parameter) => return Err(crate::i18n::tr(OUTDATED_HELP).into()),
        _ => {}
    }
    let root = root()?;
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?;
    let name = format!("{:020}-{}", time.as_nanos(), std::process::id());
    let tmp = root.join("commands").join(format!("{name}.tmp"));
    let line = match with_argument(parameter) {
        // the argument may hold any character, so it travels hex-encoded
        // (the way it turns too: Quick Develop steps up or down)
        Some((name, arg)) => format!("{}|{name}|{direction}|{}", time.as_secs(), arg.bytes().map(|b| format!("{b:02x}")).collect::<String>()),
        None => format!("{}|{parameter}|{direction}", time.as_secs()),
    };
    std::fs::write(&tmp, line).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, tmp.with_extension("txt")).map_err(|e| e.to_string())
}

/// Add the starter pages once. Existing bindings and subsequent edits survive relinking.
pub fn prepare(profile: &mut Profile) -> Option<usize> {
    if !is_classic(&profile.app) {
        return None;
    }
    if profile.own_layout {
        return add_icons(profile).then_some(profile.lightroom_page);
    }
    if profile.original_layout {
        return (crate::lrc_layout::enhance(profile) | add_icons(profile)).then_some(profile.lightroom_page);
    }
    prepare_starter(profile);
    crate::lrc_layout::upgrade(profile);
    crate::lrc_layout::enhance(profile);
    add_icons(profile);
    Some(profile.lightroom_page)
}

pub(crate) fn prepare_starter(profile: &mut Profile) -> Option<usize> {
    if !is_classic(&profile.app) {
        return None;
    }
    if profile.lightroom_prepared {
        let repaired = repair_navigation(profile);
        return (add_icons(profile) | repaired).then_some(profile.lightroom_page);
    }
    let first = profile.pages.len();
    // (only the "LrC ·" in front is looked for elsewhere; the rest follows the language)
    for (group, title) in [format!("LrC · {}", t!("Light")), format!("LrC · {}", t!("Color"))].iter().enumerate() {
        let mut page = Page::empty(title, PALETTE[1]);
        for (i, (parameter, label)) in PARAMETERS[group * 6..group * 6 + 6].iter().enumerate() {
            let action = |direction| Action::Lightroom { parameter: (*parameter).into(), direction };
            page.knobs[i] = KnobBinding { label: crate::i18n::tr(label).into(), left: action(-1), right: action(1), press: action(0), ..Default::default() };
        }
        for (i, (label, keys)) in [
            (t!("Library"), "g"),
            (t!("Develop"), "d"),
            (t!("Crop"), "r"),
            (t!("Flag"), "p"),
            (t!("Reject"), "x"),
            (t!("No flag"), "u"),
            (t!("1 star"), "1"),
            (t!("3 stars"), "3"),
            (t!("5 stars"), "5"),
            (t!("Undo"), "cmd+z"),
        ]
        .iter()
        .enumerate()
        {
            page.keys[i] = KeyBinding { label: (*label).into(), color: PALETTE[1], action: Action::Shortcut { keys: (*keys).into() }, ..Default::default() };
        }
        page.keys[10] =
            KeyBinding { label: t!("Previous photo").into(), color: PALETTE[1], action: Action::Shortcut { keys: "left".into() }, ..Default::default() };
        page.keys[11] = KeyBinding {
            label: if group == 0 { t!("Color") } else { t!("Light") }.into(),
            color: PALETTE[1],
            action: Action::GotoPage { page: first + (1 - group) },
            ..Default::default()
        };
        profile.pages.push(page);
    }
    profile.lightroom_page = first;
    profile.lightroom_prepared = true;
    repair_navigation(profile);
    add_icons(profile);
    Some(first)
}

/// Repair the old starter bindings once, retaining unrelated custom controls.
fn repair_navigation(profile: &mut Profile) -> bool {
    if profile.lightroom_navigation_fixed {
        return false;
    }
    let first = profile.lightroom_page;
    if first + 1 >= profile.pages.len() {
        return false;
    }
    for page in &mut profile.pages {
        for key in &mut page.keys {
            if (key.label == t!("Library") || key.label == "Bibliotheek")
                && key.action == (Action::Lightroom { parameter: "Exposure2012".into(), direction: 1 })
            {
                key.action = Action::Shortcut { keys: "g".into() };
                key.icon = "tabler:layout-grid".into();
                key.icon_tint = true;
            }
        }
    }
    let library = profile.pages.len();
    let mut page = profile.pages[first].clone();
    page.name = format!("LrC · {}", t!("Library"));
    page.keys[11].label = t!("Light").into();
    page.keys[11].action = Action::GotoPage { page: first };
    profile.pages.push(page);
    for (i, target) in [first, first + 1, library].into_iter().enumerate() {
        if profile.round[i].action == (Action::GotoPage { page: i }) {
            profile.round[i].action = Action::GotoPage { page: target };
            profile.round[i].label = [t!("Light"), t!("Color"), t!("Library")][i].into();
        }
    }
    if profile.square[0].action == (Action::GotoPage { page: 0 }) {
        profile.square[0].action = Action::GotoPage { page: first };
    }
    profile.lightroom_navigation_fixed = true;
    true
}

/// Upgrade empty artwork only; preserve all user actions, labels and chosen pictures.
fn add_icons(profile: &mut Profile) -> bool {
    // once only: a picture you took away must not come back at the next start
    if profile.icons_added {
        return false;
    }
    profile.icons_added = true;
    let mut changed = true;
    let assign = |icon: &mut String, tint: &mut bool, name: &str| {
        if !icon.is_empty() {
            return false;
        }
        *icon = format!("tabler:{}", crate::symbols::from_sf(name).unwrap_or(crate::symbols::FALLBACK));
        *tint = true;
        true
    };
    for page in profile.pages.iter_mut().chain(profile.knob_pages.iter_mut()) {
        for key in &mut page.keys {
            let name = match &key.action {
                Action::Shortcut { keys } => match keys.as_str() {
                    "g" => "square.grid.2x2",
                    "d" => "slider.horizontal.3",
                    "r" => "crop",
                    "p" => "flag.fill",
                    "x" => "xmark",
                    "u" => "flag.slash",
                    "1" | "2" | "3" | "4" | "5" => "star.fill",
                    "cmd+z" => "arrow.uturn.backward",
                    "left" => "arrow.left",
                    _ => continue,
                },
                Action::GotoPage { .. } if page.name.starts_with("LrC ·") => "paintpalette",
                _ => continue,
            };
            changed |= assign(&mut key.icon, &mut key.icon_tint, name);
        }
        for knob in &mut page.knobs {
            if let Action::Lightroom { parameter, .. } = &knob.right {
                let name = match parameter.as_str() {
                    "Exposure2012" => "sun.max",
                    "Contrast2012" => "circle.lefthalf.filled",
                    "Highlights2012" => "sun.max.fill",
                    "Shadows2012" => "moon.fill",
                    "Whites2012" => "circle",
                    "Blacks2012" => "circle.fill",
                    "Temperature" => "thermometer",
                    "Tint" => "eyedropper",
                    "Clarity2012" => "circle.dotted",
                    "Vibrance" => "drop.fill",
                    "Saturation" => "drop",
                    "Dehaze" => "cloud.fog",
                    _ => continue,
                };
                changed |= assign(&mut knob.icon, &mut knob.icon_tint, name);
            }
        }
    }
    changed
}

/// The menu item's name in each language the bridge has (Info.lua and its
/// TranslatedStrings files): Lightroom shows it in its own language. (Dutch and
/// German have the same words for it.)
const CONNECT_ITEMS: [&str; 2] = ["Connect CTnext", "CTnext verbinden"];

/// Asks Lightroom to start the newest bridge by choosing its menu item (found by name
/// in any menu, in any of the languages it has).
/// Needs CTnext's Accessibility permission; returns whether the item was clicked.
pub fn reconnect() -> bool {
    const SCRIPT: &str = r#"on run names
tell application "System Events"
  if not (exists process "Adobe Lightroom Classic") then return "none"
  tell process "Adobe Lightroom Classic"
    repeat with mb in menu bar items of menu bar 1
      try
        repeat with mi in menu items of menu 1 of mb
          try
            repeat with entry in menu items of menu 1 of mi
              if names contains (name of entry as text) then
                click entry
                return "ok"
              end if
            end repeat
          end try
        end repeat
      end try
    end repeat
  end tell
end tell
return "none"
end run"#;
    std::process::Command::new("osascript").args(["-e", SCRIPT]).args(CONNECT_ITEMS).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "ok")
}

/// The installed bridge is newer than the one Lightroom runs.
pub fn outdated() -> bool {
    let installed = include_str!("../lightroom/CTnext.lrplugin/Init.lua");
    running_version().is_some_and(|v| v < BRIDGE_VERSION)
        && root().ok().and_then(|p| std::fs::read_to_string(p.join("Init.lua")).ok()).as_deref() == Some(installed)
}

pub const OUTDATED_HELP: &str = "This command needs the new link: in Lightroom, choose File → Plug-in Extras → Connect CTnext.";

pub fn show_plugin() -> Result<(), String> {
    install()?;
    std::process::Command::new("open").arg("-R").arg(root()?).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_command_is_sent_only_to_a_bridge_version_that_knows_it() {
        assert_eq!(needs("MaskAdd~brush"), 7);
        assert_eq!(needs("MaskSubtract~aiSelection/subject"), 7);
        assert_eq!(needs("Filter~rating=3"), 7);
        assert_eq!(needs("MaskBrush"), 5);
        assert_eq!(needs("Export~User Presets/Web"), 6);
        assert_eq!(needs("ToolCrop"), 3);
    }
    #[test]
    fn only_classic_and_never_overwrite_edits() {
        let mut p = Profile::general();
        p.app = "Adobe Lightroom".into();
        assert_eq!(prepare_starter(&mut p), None);
        p.app = "/Applications/Adobe Lightroom Classic/Adobe Lightroom Classic.app".into();
        let first = prepare_starter(&mut p).unwrap();
        p.pages[first].knobs[0].label = "Mijn licht".into();
        assert_eq!(prepare_starter(&mut p), None);
        let mut restored: Profile = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(prepare_starter(&mut restored), None);
        assert_eq!(restored.pages[first].knobs[0].label, "Mijn licht");
        assert_eq!(restored.pages[0].keys[0].label, "Copy");
        restored.app.clear();
        assert_eq!(prepare_starter(&mut restored), None);
    }
    /// The Lightroom symbols are put on the keys once; a picture taken away or replaced
    /// later stays as you left it, and no action changes.
    #[test]
    fn icons_come_once_and_your_changes_stay() {
        let mut p = Profile::general();
        p.app = "Lightroom Classic".into();
        let first = prepare_starter(&mut p).unwrap();
        assert!(!p.pages[first].keys[0].icon.is_empty(), "the symbols came");
        p.pages[first].keys[0].icon.clear();
        p.pages[first].keys[1].icon = "my-picture.png".into();
        let actions: Vec<_> = p.pages[first].keys.iter().map(|k| k.action.clone()).collect();
        assert_eq!(prepare_starter(&mut p), None);
        assert_eq!(p.pages[first].keys[0].icon, "", "a picture taken away came back");
        assert_eq!(p.pages[first].keys[1].icon, "my-picture.png");
        assert_eq!(actions, p.pages[first].keys.iter().map(|k| k.action.clone()).collect::<Vec<_>>());
        for page in &p.pages[first..] {
            for icon in page.keys.iter().map(|k| &k.icon).chain(page.knobs.iter().map(|k| &k.icon)) {
                if icon == "my-picture.png" || icon.is_empty() {
                    continue;
                }
                let img = crate::icons::load(icon).expect("embedded icon must load");
                assert!(img.px.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
            }
        }
        assert_eq!(prepare_starter(&mut p), None);
    }

    #[test]
    fn routes_buttons_through_the_bridge_or_shortcuts() {
        let crop = Action::Lightroom { parameter: "ToolCrop".into(), direction: 0 };
        let key = |k: &str| Action::Shortcut { keys: k.into() };
        assert_eq!(route(&crop, Some(2)), key("r"));
        assert_eq!(route(&crop, None), key("r"));
        assert_eq!(route(&crop, Some(4)), crop);
        assert_eq!(route(&key("r"), Some(4)), crop);
        assert_eq!(route(&key("r"), Some(2)), key("r"));
        assert_eq!(route(&key("shift+m"), Some(8)), Action::Lightroom { parameter: "ToolRadial".into(), direction: 0 });
        // a bridge from before 8 would ask Lightroom for a tool it no longer has
        assert_eq!(route(&key("shift+m"), Some(7)), key("shift+m"));
        assert_eq!(route(&key("x"), Some(4)), key("x"));
        assert_eq!(route(&key("left"), Some(4)), key("left"));
        for (id, _) in SHORTCUTS {
            assert!(is_command(id), "{id}");
        }
        let lua = include_str!("../lightroom/CTnext.lrplugin/Init.lua");
        for (id, _) in COMMANDS {
            assert!(lua.contains(&format!("{id} = {{")) || id.starts_with("Rating"), "bridge lacks {id}");
        }
    }

    #[test]
    fn lightroom_says_its_tool_and_crop_angle() {
        assert_eq!(parse_state("4|1795178451|crop|1.25"), Some(LrState { tool: "crop".into(), angle: Some(1.25), ..Default::default() }));
        assert_eq!(parse_state("4|1795178451|library|"), Some(LrState { tool: "library".into(), angle: None, ..Default::default() }));
        assert_eq!(parse_state("2|1795178451"), None);
    }

    /// Where the watched slider stands comes from Lightroom's side: only a plain name
    /// and a number from 0 to 1 are taken, anything else is no answer (rule 18).
    #[test]
    fn where_a_slider_stands_is_read_and_nothing_else() {
        let slider = |text: &str| parse_state(text).and_then(|s| s.slider).map(|s| (s.name, s.at, s.zero));
        assert_eq!(slider("8|1|loupe||Exposure2012=0.6250,0.5000"), Some(("Exposure2012".into(), 0.625, Some(0.5))));
        assert_eq!(slider("8|1|loupe||Sharpness=0.2000,"), Some(("Sharpness".into(), 0.2, None)));
        assert_eq!(slider("8|1|loupe||Exposure2012=7"), Some(("Exposure2012".into(), 1.0, None)));
        for odd in ["8|1|loupe||", "8|1|loupe||=0.5", "8|1|loupe||Exp osure=0.5", "8|1|loupe||Exposure2012=NaN", "8|1|loupe||Exposure2012=", "8|1|loupe|"] {
            assert_eq!(slider(odd), None, "{odd}");
        }
        crate::util::hostile::must_finish("lightroom state", || {
            for bytes in crate::util::hostile::variants(b"8|1795178451|loupe||Tint=0.5000,0.5000") {
                let _ = parse_state(&String::from_utf8_lossy(&bytes));
            }
        });
    }

    #[test]
    fn an_older_running_bridge_is_recognised_and_nonsense_is_not() {
        assert_eq!(heartbeat_version("2|1795178451"), Some(2));
        assert_eq!(heartbeat_version("4|1795178451"), Some(4));
        assert_eq!(heartbeat_version("1|1795178451"), None);
        assert_eq!(heartbeat_version("garbage"), None);
        assert!(include_str!("../lightroom/CTnext.lrplugin/Init.lua").contains(&format!("'{BRIDGE_VERSION}|'")));
    }

    #[test]
    fn installs_complete_bridge_idempotently() {
        let root = std::env::temp_dir().join(format!("ctnext-bridge-test-{}", std::process::id()));
        install_at(&root).unwrap();
        install_at(&root).unwrap();
        assert!(root.join("commands").is_dir());
        assert!(std::fs::read_to_string(root.join("Info.lua")).unwrap().contains("LrForceInitPlugin"));
        assert!(root.join("TranslatedStrings_nl.txt").is_file());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// CTnext clicks the menu item by its name: every name Lightroom can show it under
    /// (the English one in Info.lua, each translation) is one CTnext looks for, and
    /// every translation file is installed.
    #[test]
    fn every_name_of_the_menu_item_is_one_ctnext_looks_for() {
        let name_in = |text: &str, end: char| text.split_once("$$$/CTnext/Connect=").unwrap().1.split_once(end).unwrap().0.to_string();
        let english = name_in(include_str!("../lightroom/CTnext.lrplugin/Info.lua"), '\'');
        assert!(CONNECT_ITEMS.contains(&english.as_str()), "{english}");
        let root = std::env::temp_dir().join(format!("ctnext-bridge-names-{}", std::process::id()));
        install_at(&root).unwrap();
        let mut translations = 0;
        for f in std::fs::read_dir("lightroom/CTnext.lrplugin").unwrap().flatten() {
            let file = f.file_name().to_string_lossy().to_string();
            if !file.starts_with("TranslatedStrings_") {
                continue;
            }
            translations += 1;
            let name = name_in(&std::fs::read_to_string(f.path()).unwrap(), '"');
            assert!(CONNECT_ITEMS.contains(&name.as_str()), "{file}: {name}");
            assert!(root.join(&file).is_file(), "{file} is not installed");
        }
        assert!(translations >= 2, "the translations were not found");
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod export_presets {
    #[test]
    fn a_presets_title_and_lightrooms_error_are_read_as_people_read_them() {
        let text = "s = {\n\tid = \"X\",\n\tinternalName = \"1-1\",\n\ttitle = \"1:1 (c) HJS\",\n\ttype = \"Export\",\n\tvalue = {\n\t\ttitle = \"Graphical Watermark\",\n";
        assert_eq!(super::template_title(text).as_deref(), Some("1:1 (c) HJS"));
        assert_eq!(super::argument_label("Export~presets/2800nowatermark").as_deref(), Some("Export: 2800nowatermark"));
        assert_eq!(
            super::clean_error("[string \"-- Every run\"]:210: Choose a mask in Lightroom Classic first.").as_deref(),
            Some("Choose a mask in Lightroom Classic first.")
        );
        assert_eq!(super::clean_error("Export failed: disk full\n").as_deref(), Some("Export failed: disk full"));
    }

    #[test]
    fn a_translatable_preset_title_is_read_as_lightroom_shows_it() {
        let read = |line: &str| super::template_title(&format!("s = {{\n\t{line}\n"));
        assert_eq!(read(r#"title = ZSTR "$$$/AgExport/Preset/ForEMail=For Email","#).as_deref(), Some("For Email"));
        assert_eq!(read(r#"title = LOC "$$$/Dx/ExportPreset/Preview=Preview = and Process","#).as_deref(), Some("Preview = and Process"));
        assert_eq!(read(r#"title = LOC "$$$/AgExport/Preset/ExportToDNG","#).as_deref(), Some("ExportToDNG"));
        assert_eq!(read(r#"title = "$$$/","#), None);
    }

    #[test]
    fn a_listed_develop_preset_is_the_argument_the_bridge_looks_up() {
        let list = super::parse_develop_presets("Mine|Warm\nMine|B|W\n|NoFolder\n");
        assert_eq!(list.len(), 3);
        // the folder ends at the first "|", as the bridge's Preset command reads it
        assert_eq!((list[1].folder.as_str(), list[1].name.as_str()), ("Mine", "B|W"));
        for p in &list {
            let id = format!("Preset~{}", p.id);
            assert_eq!(super::with_argument(&id), Some(("Preset", p.id.as_str())));
            assert!(super::is_command(&id));
        }
    }

    #[test]
    fn a_damaged_or_huge_preset_list_gives_fewer_presets_never_a_crash() {
        assert!(super::parse_develop_presets("").is_empty());
        assert!(super::parse_develop_presets("no bar\nFolder|\nFolder|  \nA|b\u{0}c\n\u{1b}|x").is_empty());
        let cut = super::parse_develop_presets("Mine|Warm\nMine|Co");
        assert_eq!(cut.len(), 2);
        let huge = "F|P\n".repeat(20_000);
        assert!(super::parse_develop_presets(&huge).len() < 20_000);
    }
}
