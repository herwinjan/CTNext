//! Final Cut Pro's colour wheels and colour board: which control an action means, where
//! it is in what Final Cut shows of its window, and the value it gets. No system calls here: those
//! are in `finalcut_mac.rs`.
//!
//! Final Cut has no command for "this value one step up", so the value is set in its
//! colour inspector through macOS's accessibility. The controls are found by their
//! place and kind, not by their name: the names follow Final Cut's language.

/// The controls an action can turn, with their names in the editor.
pub const CONTROLS: &[(&str, &str)] = &[
    ("volume", "Volume"),
    ("volume_up", "Volume: up (+1 dB)"),
    ("volume_down", "Volume: down (−1 dB)"),
    ("volume_reset", "Volume: reset (0 dB)"),
    ("volume_silence", "Volume: silence (−∞)"),
    ("volume_absolute", "Volume: absolute…"),
    ("volume_relative", "Volume: relative…"),
    ("temperature", "Temperature"),
    ("tint", "Tint"),
    ("hue", "Hue"),
    ("mix", "Mix"),
    ("global_saturation", "Global: saturation"),
    ("global_brightness", "Global: brightness"),
    ("global_red", "Global: red"),
    ("global_green", "Global: green"),
    ("global_blue", "Global: blue"),
    ("shadows_saturation", "Shadows: saturation"),
    ("shadows_brightness", "Shadows: brightness"),
    ("shadows_red", "Shadows: red"),
    ("shadows_green", "Shadows: green"),
    ("shadows_blue", "Shadows: blue"),
    ("midtones_saturation", "Midtones: saturation"),
    ("midtones_brightness", "Midtones: brightness"),
    ("midtones_red", "Midtones: red"),
    ("midtones_green", "Midtones: green"),
    ("midtones_blue", "Midtones: blue"),
    ("highlights_saturation", "Highlights: saturation"),
    ("highlights_brightness", "Highlights: brightness"),
    ("highlights_red", "Highlights: red"),
    ("highlights_green", "Highlights: green"),
    ("highlights_blue", "Highlights: blue"),
    ("global_push_x", "Global: colour left/right"),
    ("global_push_y", "Global: colour up/down"),
    ("shadows_push_x", "Shadows: colour left/right"),
    ("shadows_push_y", "Shadows: colour up/down"),
    ("midtones_push_x", "Midtones: colour left/right"),
    ("midtones_push_y", "Midtones: colour up/down"),
    ("highlights_push_x", "Highlights: colour left/right"),
    ("highlights_push_y", "Highlights: colour up/down"),
    ("board_color_global", "Board, colour: global"),
    ("board_color_shadows", "Board, colour: shadows"),
    ("board_color_midtones", "Board, colour: midtones"),
    ("board_color_highlights", "Board, colour: highlights"),
    ("board_angle_global", "Board, colour angle: global"),
    ("board_angle_shadows", "Board, colour angle: shadows"),
    ("board_angle_midtones", "Board, colour angle: midtones"),
    ("board_angle_highlights", "Board, colour angle: highlights"),
    ("board_saturation_global", "Board, saturation: global"),
    ("board_saturation_shadows", "Board, saturation: shadows"),
    ("board_saturation_midtones", "Board, saturation: midtones"),
    ("board_saturation_highlights", "Board, saturation: highlights"),
    ("board_exposure_global", "Board, exposure: global"),
    ("board_exposure_shadows", "Board, exposure: shadows"),
    ("board_exposure_midtones", "Board, exposure: midtones"),
    ("board_exposure_highlights", "Board, exposure: highlights"),
    ("adj_exposure", "Adjustments: exposure"),
    ("adj_contrast", "Adjustments: contrast"),
    ("adj_brightness", "Adjustments: brightness"),
    ("adj_highlights", "Adjustments: highlights"),
    ("adj_black_point", "Adjustments: black point"),
    ("adj_shadows", "Adjustments: shadows"),
    ("adj_saturation", "Adjustments: saturation"),
    ("adj_highlights_warmth", "Adjustments: highlights warmth"),
    ("adj_highlights_tint", "Adjustments: highlights tint"),
    ("adj_midtones_warmth", "Adjustments: midtones warmth"),
    ("adj_midtones_tint", "Adjustments: midtones tint"),
    ("adj_shadows_warmth", "Adjustments: shadows warmth"),
    ("adj_shadows_tint", "Adjustments: shadows tint"),
    ("opacity", "Opacity"),
    ("scale", "Scale (all)"),
    ("rotation", "Rotation"),
    ("position_x", "Position X"),
    ("position_y", "Position Y"),
    ("add_wheels", "Add: colour wheels"),
    ("add_board", "Add: colour board"),
    ("add_curves", "Add: colour curves"),
    ("add_huesat", "Add: hue/saturation curves"),
    ("add_adjustments", "Add: colour adjustments"),
    ("curve_luma_low", "Curves, luma: dark end"),
    ("curve_luma_high", "Curves, luma: light end"),
    ("curve_red_low", "Curves, red: dark end"),
    ("curve_red_high", "Curves, red: light end"),
    ("curve_green_low", "Curves, green: dark end"),
    ("curve_green_high", "Curves, green: light end"),
    ("curve_blue_low", "Curves, blue: dark end"),
    ("curve_blue_high", "Curves, blue: light end"),
    ("huesat_luma_sat_low", "Hue/sat curves, luma vs sat: start"),
    ("huesat_luma_sat_high", "Hue/sat curves, luma vs sat: end"),
    ("huesat_sat_sat_low", "Hue/sat curves, sat vs sat: start"),
    ("huesat_sat_sat_high", "Hue/sat curves, sat vs sat: end"),
    ("huesat_orange_sat_low", "Hue/sat curves, orange vs sat: start"),
    ("huesat_orange_sat_high", "Hue/sat curves, orange vs sat: end"),
    ("show_wheels", "Show: colour wheels"),
    ("show_board", "Show: colour board"),
    ("show_curves", "Show: colour curves"),
    ("show_huesat", "Show: hue/saturation curves"),
    ("show_adjustments", "Show: colour adjustments"),
];

/// Which of Final Cut's volume commands a volume control does, and how often: a
/// button's own command once, whatever its step; a dial 1 dB per step (at most ten at
/// once), and back to 0 dB for step 0.
pub fn volume_command(step: i32, command: Option<&str>) -> (&str, u32) {
    match (command, step.signum()) {
        (Some(c), _) => (c, 1),
        (None, 1) => ("VolumeUp", step.unsigned_abs().min(10)),
        (None, -1) => ("VolumeDown", step.unsigned_abs().min(10)),
        (None, _) => ("VolumeZero", 1),
    }
}

/// Whether a control is a command for a key (adds or shows a correction) and not
/// something to turn: it has no step.
pub fn is_command(control: &str) -> bool {
    control.starts_with("add_") || control.starts_with("show_") || control.starts_with("volume_")
}

/// The steps of a dial that wait until Final Cut shows what the dial is on: one more
/// turn of the same control is added to what waits, another control (or a reset, step
/// 0) takes its place.
pub fn waiting(before: Option<(Place, i32)>, place: Place, step: i32) -> (Place, i32) {
    match before {
        Some((was, steps)) if was == place && steps != 0 && step != 0 => (place, steps.saturating_add(step).clamp(-MAX_STEP, MAX_STEP)),
        _ => (place, step),
    }
}

/// The kinds of colour correction, in the order Final Cut lists them for adding.
pub const BOARD: usize = 0;
pub const WHEELS: usize = 1;
pub const CURVES: usize = 2;
pub const HUESAT: usize = 3;
pub const ADJUSTMENTS: usize = 4;
/// The curves a dial can be on: of the Color Curves correction (all four), and of the
/// Hue/Saturation Curves the three that are a line with two ends (the other three are
/// a ring without points until the person adds some). The number is the curve's place
/// from the top in Final Cut's inspector.
const COLOUR_CURVES: [(&str, usize); 4] = [("luma", 0), ("red", 1), ("green", 2), ("blue", 3)];
const HUESAT_CURVES: [(&str, usize); 3] = [("luma_sat", 3), ("sat_sat", 4), ("orange_sat", 5)];
/// How many curves each of the two corrections shows.
const CURVES_SHOWN: [(usize, usize); 2] = [(CURVES, 4), (HUESAT, 6)];
/// One step of an end of a curve (a curve runs from 0 to 1).
const CURVE_STEP: f64 = 0.01;
/// The number fields of the Color Adjustments correction, from the top; the last is
/// its mix, which is not one of the controls here.
pub const ADJUSTMENT_FIELDS: usize = 14;
const KINDS: usize = 5;

/// The longest name of an effect or transition.
pub const MAX_NAME: usize = 100;

/// The most steps one action takes.
pub const MAX_STEP: i32 = 100;

/// Where a control is in the colour inspector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// One of the sliders under the wheels, counted from the top.
    Slider { index: usize, unit: f64, rest: f64 },
    /// Hue: its dial does not take a value, its number field does.
    Hue { index: usize },
    /// The saturation (0) or brightness (1) beside a wheel.
    Beside { wheel: usize, which: usize },
    /// Red (0), green (1) or blue (2) of a wheel's colour.
    Colour { wheel: usize, channel: usize },
    /// A wheel's colour pushed sideways, or up and down (`vertical`), as a finger on the
    /// wheel does (see `colour_pushed`).
    Push { wheel: usize, vertical: bool },
    /// The colour board: its tab (colour, saturation, exposure), the puck (global,
    /// shadows, midtones, highlights), and whether the puck's angle is meant instead of
    /// its amount (colour tab only).
    Board { tab: usize, puck: usize, angle: bool },
    /// An end of a curve of the Color Curves (`kind` CURVES) or the Hue/Saturation
    /// Curves (HUESAT): the curve counted from the top, and its first point or (`high`)
    /// its last.
    Curve { kind: usize, curve: usize, high: bool },
    /// Not a control: adds a colour correction of this kind to the clip.
    Add { kind: usize },
    /// Not a control: makes Final Cut show the clip's correction of this kind (adding
    /// one when the clip has none), as a dial on it does at its first click.
    Show { kind: usize },
    /// A number field of the Video inspector (see `VIDEO`).
    Video { which: usize },
    /// A number field of the Color Adjustments correction, counted from the top.
    Adjust { index: usize },
    /// The volume of the selected clips: Final Cut's own commands through their keys, not
    /// the inspector. `command`: one of them for a button (as in Modify → Adjust Volume);
    /// None: a dial, 1 dB per step, step 0 back to 0 dB.
    Volume { command: Option<&'static str> },
}

/// The controls of the Video inspector: (the control, the name of the section it is in
/// and its own name in Final Cut's list of texts, which of the number fields after its
/// name it is, where it is at rest, its lowest and highest value).
pub const VIDEO: [(&str, &str, &str, usize, f64, f64, f64); 5] = [
    ("opacity", "FFHeliumBlendCompositingEffect", "FFHeliumBlendOpacity", 0, 100.0, 0.0, 100.0),
    ("scale", "FFHeliumXFormEffect", "FFHeliumXFormScaleInspector", 0, 100.0, 0.0, 10_000.0),
    ("rotation", "FFHeliumXFormEffect", "FFHeliumXFormRotation", 0, 0.0, -36_000.0, 36_000.0),
    ("position_x", "FFHeliumXFormEffect", "FFHeliumXFormPosition", 0, 0.0, -100_000.0, 100_000.0),
    ("position_y", "FFHeliumXFormEffect", "FFHeliumXFormPosition", 1, 0.0, -100_000.0, 100_000.0),
];

impl Place {
    /// The kind of colour correction the control is on.
    pub fn kind(&self) -> usize {
        match self {
            Place::Board { .. } => BOARD,
            Place::Add { kind } | Place::Show { kind } | Place::Curve { kind, .. } => *kind,
            Place::Adjust { .. } => ADJUSTMENTS,
            // (never asked: nothing is shown for a control of the Video inspector)
            _ => WHEELS,
        }
    }
}

const RANGES: [&str; 4] = ["global", "shadows", "midtones", "highlights"];

/// One step beside a wheel or of its colour: these run from 0 to 1.
const FINE: f64 = 0.005;

/// The place of a control, None for a name that is not one.
pub fn place(control: &str) -> Option<Place> {
    match control {
        "volume" => return Some(Place::Volume { command: None }),
        // (Final Cut's own names of the commands of Modify → Adjust Volume)
        "volume_up" => return Some(Place::Volume { command: Some("VolumeUp") }),
        "volume_down" => return Some(Place::Volume { command: Some("VolumeDown") }),
        "volume_reset" => return Some(Place::Volume { command: Some("VolumeZero") }),
        "volume_silence" => return Some(Place::Volume { command: Some("VolumeMinusInfinity") }),
        "volume_absolute" => return Some(Place::Volume { command: Some("AdjustVolumeAbsolute") }),
        "volume_relative" => return Some(Place::Volume { command: Some("AdjustVolumeRelative") }),
        "temperature" => return Some(Place::Slider { index: 0, unit: 25.0, rest: 5000.0 }),
        // (Final Cut's tint slider takes whole numbers only)
        "tint" => return Some(Place::Slider { index: 1, unit: 1.0, rest: 0.0 }),
        "hue" => return Some(Place::Hue { index: 2 }),
        "mix" => return Some(Place::Slider { index: 3, unit: 1.0, rest: 100.0 }),
        _ => {}
    }
    if control.starts_with("adj_") {
        // (in the order of the list of controls, which is the order on the screen)
        let index = CONTROLS.iter().filter(|(c, _)| c.starts_with("adj_")).position(|(c, _)| *c == control)?;
        return Some(Place::Adjust { index });
    }
    if let Some(which) = VIDEO.iter().position(|v| v.0 == control) {
        return Some(Place::Video { which });
    }
    for (prefix, kind, curves) in [("curve_", CURVES, &COLOUR_CURVES[..]), ("huesat_", HUESAT, &HUESAT_CURVES[..])] {
        if let Some((name, end)) = control.strip_prefix(prefix).and_then(|rest| rest.rsplit_once('_')) {
            let curve = curves.iter().find(|(c, _)| *c == name)?.1;
            let high = match end {
                "low" => false,
                "high" => true,
                _ => return None,
            };
            return Some(Place::Curve { kind, curve, high });
        }
    }
    const KIND_NAMES: [&str; 5] = ["board", "wheels", "curves", "huesat", "adjustments"];
    if let Some(what) = control.strip_prefix("add_") {
        let kind = KIND_NAMES.iter().position(|k| *k == what)?;
        return Some(Place::Add { kind });
    }
    if let Some(what) = control.strip_prefix("show_") {
        let kind = KIND_NAMES.iter().position(|k| *k == what)?;
        return Some(Place::Show { kind });
    }
    if let Some(rest) = control.strip_prefix("board_") {
        let (what, puck) = rest.split_once('_')?;
        let puck = RANGES.iter().position(|r| *r == puck)?;
        let (tab, angle) = match what {
            "color" => (0, false),
            "angle" => (0, true),
            "saturation" => (1, false),
            "exposure" => (2, false),
            _ => return None,
        };
        return Some(Place::Board { tab, puck, angle });
    }
    let (wheel, what) = control.split_once('_')?;
    let wheel = RANGES.iter().position(|w| *w == wheel)?;
    match what {
        "saturation" => Some(Place::Beside { wheel, which: 0 }),
        "brightness" => Some(Place::Beside { wheel, which: 1 }),
        "red" => Some(Place::Colour { wheel, channel: 0 }),
        "green" => Some(Place::Colour { wheel, channel: 1 }),
        "blue" => Some(Place::Colour { wheel, channel: 2 }),
        "push_x" => Some(Place::Push { wheel, vertical: false }),
        "push_y" => Some(Place::Push { wheel, vertical: true }),
        _ => None,
    }
}

/// A slider's new value: `steps` away from `now` and inside its range; 0 steps puts it
/// back at rest. None when Final Cut gave numbers that are not numbers.
pub fn slider_value(now: f64, steps: i32, unit: f64, rest: f64, min: f64, max: f64) -> Option<f64> {
    if ![now, min, max].iter().all(|v| v.is_finite()) || min > max {
        return None;
    }
    let steps = steps.clamp(-MAX_STEP, MAX_STEP);
    let wanted = if steps == 0 { rest } else { now + unit * f64::from(steps) };
    Some(wanted.clamp(min, max))
}

/// The new value beside a wheel (0 to 1, at rest in the middle).
pub fn beside_value(now: f64, steps: i32) -> Option<f64> {
    slider_value(now, steps, FINE, 0.5, 0.0, 1.0)
}

/// Hue as Final Cut's number field takes it: whole degrees, around the circle.
pub fn hue_text(now: &str, steps: i32) -> Option<String> {
    let now = number(now)?;
    let steps = steps.clamp(-MAX_STEP, MAX_STEP);
    let wanted = if steps == 0 { 0.0 } else { (now + f64::from(steps)).rem_euclid(360.0) };
    Some(format!("{}", wanted.round().rem_euclid(360.0) as i64))
}

/// A puck of the colour board as its number field takes it: the amount in whole per
/// cents (-100 to 100, at rest 0), or the angle in whole degrees around the circle (at
/// rest where Final Cut puts that puck).
pub fn board_text(now: &str, steps: i32, puck: usize, angle: bool) -> Option<String> {
    let now = number(now)?;
    let steps = steps.clamp(-MAX_STEP, MAX_STEP);
    let wanted = match (angle, steps) {
        (true, 0) => *[110.0, 180.0, 215.0, 250.0].get(puck)?,
        (true, _) => (now + f64::from(steps)).rem_euclid(360.0).round().rem_euclid(360.0),
        (false, 0) => 0.0,
        (false, _) => (now + f64::from(steps)).clamp(-100.0, 100.0).round(),
    };
    Some(format!("{}", wanted as i64))
}

/// A control of the Video inspector as its number field takes it: `steps` whole steps
/// away and inside its range, 0 steps back at rest. What is behind the comma stays.
pub fn video_text(now: &str, steps: i32, which: usize) -> Option<String> {
    let (_, _, _, _, rest, min, max) = *VIDEO.get(which)?;
    let value = slider_value(number(now)?, steps, 1.0, rest, min, max)?;
    // (Final Cut reads a point as well as the Mac's own comma)
    let text = format!("{value:.2}");
    Some(text.trim_end_matches('0').trim_end_matches('.').to_string())
}

/// A control of Color Adjustments as its number field takes it: whole steps, what is
/// behind the comma stays, 0 steps back to nothing. Final Cut keeps it in its own range.
pub fn adjust_text(now: &str, steps: i32) -> Option<String> {
    let value = slider_value(number(now)?, steps, 1.0, 0.0, -1000.0, 1000.0)?;
    let text = format!("{value:.2}");
    Some(text.trim_end_matches('0').trim_end_matches('.').to_string())
}

/// Finds the number fields of the Color Adjustments correction: the one scroll area with
/// exactly its fourteen number fields and fourteen sliders, one pop-up, and no wheels or
/// tabs. In the order Final Cut shows them.
#[cfg(test)]
pub fn find_adjustments<N: Node>(root: N) -> Option<Vec<N>> {
    scroll_areas(root).iter().find_map(adjustments_of)
}

fn adjustments_in<N: Node>(children: Vec<N>) -> Option<Vec<N>> {
    let roles: Vec<String> = children.iter().map(|c| c.role()).collect();
    let count = |role: &str| roles.iter().filter(|r| *r == role).count();
    let fits = count("AXTextField") == ADJUSTMENT_FIELDS
        && count("AXSlider") == ADJUSTMENT_FIELDS
        && count("AXPopUpButton") == 1
        && count("AXGroup") == 0
        && count("AXRadioGroup") == 0;
    fits.then(|| children.into_iter().zip(roles).filter(|(_, r)| r == "AXTextField").map(|(c, _)| c).collect())
}

/// The names Final Cut shows for a text of its list, in every language it comes in.
pub type Names = std::collections::BTreeMap<String, Vec<String>>;

/// The number fields of the Video inspector's controls, in the order of `VIDEO`; None
/// for one that does not show (its section is folded in, say).
pub struct Video<N> {
    pub fields: Vec<Option<N>>,
}

/// Finds the controls of the Video inspector: the scroll area with the name of a
/// section ("Compositing", "Transform") in it, there the control's name after it, and
/// the number field that follows. The names are Final Cut's own, in whatever language
/// it runs (`names`: per text of `VIDEO` how Final Cut can show it). An effect's own
/// "Rotation" higher up is not taken: it stands before the section's name.
#[cfg(test)]
pub fn find_video<N: Node>(root: N, names: &Names) -> Option<Video<N>> {
    scroll_areas(root).iter().find_map(|area| video_of(area, names))
}

fn video_in<N: Node>(children: Vec<N>, names: &Names) -> Option<Video<N>> {
    // what each part says, asked once
    let said: Vec<Option<String>> = children.iter().map(|c| if c.role() == "AXStaticText" { c.text() } else { None }).collect();
    let says = |i: usize, key: &str| said[i].as_ref().is_some_and(|text| names.get(key).is_some_and(|all| all.contains(text)));
    let mut places: Vec<Option<usize>> = Vec::new();
    for (_, section, name, nth, ..) in VIDEO {
        let place = (0..children.len()).find(|i| says(*i, section)).and_then(|section_at| {
            let name_at = (section_at + 1..children.len()).find(|i| says(*i, name))?;
            // the fields of one control stand close after its name
            (name_at + 1..children.len().min(name_at + 13)).filter(|i| children[*i].role() == "AXTextField").nth(nth)
        });
        places.push(place);
    }
    if places.iter().all(Option::is_none) {
        return None;
    }
    let mut parts: Vec<Option<N>> = children.into_iter().map(Some).collect();
    // (two controls never share a field; should they, the second finds it gone)
    Some(Video { fields: places.into_iter().map(|p| p.and_then(|i| parts.get_mut(i).and_then(Option::take))).collect() })
}

/// A number as Final Cut shows it ("5000,0" where the Mac writes a comma).
pub fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.len() > 40 {
        return None;
    }
    // with both a point and a comma in it, the last one is before the decimals and the
    // other groups the thousands ("1.234,5" or "1,234.5")
    let tidy = match (text.rfind(','), text.rfind('.')) {
        (Some(comma), Some(point)) if comma > point => text.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => text.replace(',', ""),
        _ => text.replace(',', "."),
    };
    tidy.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Where red, green and blue lie on a colour wheel as CTnext draws it: degrees, counted
/// against the clock from the right. A push in a direction adds the colour that lies there.
pub const PRIMARIES: [f64; 3] = [105.0, 225.0, 345.0];

/// One step of a push: so much of the way from the middle to the rim.
const PUSH: f64 = 0.004;

fn primary(i: usize) -> (f64, f64) {
    let a = PRIMARIES[i % 3].to_radians();
    (a.cos(), a.sin())
}

/// The red, green and blue of a point on the wheel (x to the right, y up; the middle is
/// no colour, the rim is 1). Two of the three at most: the third is what the point is
/// away from.
fn colour_at(x: f64, y: f64) -> [f64; 3] {
    let mut out = [0.0; 3];
    for i in 0..3 {
        let (j, (ax, ay), (bx, by)) = ((i + 1) % 3, primary(i), primary(i + 1));
        let det = ax * by - ay * bx;
        let (alpha, beta) = ((x * by - y * bx) / det, (ax * y - ay * x) / det);
        if alpha >= -1e-9 && beta >= -1e-9 {
            out[i] = alpha.max(0.0);
            out[j] = beta.max(0.0);
            break;
        }
    }
    out
}

/// The colour of the rim at an angle (degrees, against the clock from the right), for
/// drawing the wheel.
pub fn rim_colour(degrees: f64) -> [u8; 3] {
    let a = degrees.to_radians();
    let rgb = colour_at(a.cos(), a.sin());
    let most = rgb.iter().cloned().fold(f64::MIN_POSITIVE, f64::max);
    rgb.map(|c| (60.0 + 195.0 * (c / most).clamp(0.0, 1.0)) as u8)
}

/// A wheel's colour pushed `steps` to the right (or up, with `vertical`; negative: left
/// or down), in the form Final Cut gives and takes it. The push stops at the rim.
pub fn colour_pushed(now: &str, steps: i32, vertical: bool) -> Option<String> {
    let values = rgb(now)?;
    if steps == 0 {
        // back to rest, as step 0 is for every control: the wheel's colour in the middle
        return Some(format!("rgb 0 0 0 {}", values[3]));
    }
    let (mut x, mut y) = (0..3).fold((0.0, 0.0), |(x, y), i| (x + values[i] * primary(i).0, y + values[i] * primary(i).1));
    let push = PUSH * f64::from(steps.clamp(-MAX_STEP, MAX_STEP));
    if vertical {
        y += push;
    } else {
        x += push;
    }
    // the rim is where a colour is all there: further out is brought back onto it
    let colour = colour_at(x, y);
    let most = colour.iter().cloned().fold(1.0, f64::max);
    // What is left after a push there and back is rounding, of Final Cut's and of ours:
    // far less than one step (a step is `PUSH`) is the middle, so that the wheel is
    // really at rest again and not a hair off.
    let tidy = |v: f64| if v.abs() < PUSH / 10.0 { 0.0 } else { (v / most * 1e5).round() / 1e5 };
    let [r, g, b] = colour.map(tidy);
    Some(format!("rgb {r} {g} {b} {}", values[3]))
}

/// Final Cut's "rgb 0 0.1 0 0" as four numbers.
fn rgb(now: &str) -> Option<[f64; 4]> {
    let mut parts = now.split_whitespace();
    if parts.next()? != "rgb" {
        return None;
    }
    let mut values = [0.0f64; 4];
    for v in values.iter_mut() {
        *v = number(parts.next()?)?;
    }
    parts.next().is_none().then_some(values)
}

/// A wheel's colour with one of red, green and blue moved ("rgb 0 0.1 0 0" is how
/// Final Cut gives and takes it; it takes away what the three have in common itself).
/// 0 steps puts the wheel's colour back in the middle: taking out one of the three
/// would leave what Final Cut made of an earlier turn the other way.
pub fn colour_text(now: &str, channel: usize, steps: i32) -> Option<String> {
    let mut parts = now.split_whitespace();
    if parts.next()? != "rgb" {
        return None;
    }
    let mut values = [0.0f64; 4];
    for v in values.iter_mut() {
        *v = number(parts.next()?)?;
    }
    if parts.next().is_some() || channel > 2 {
        return None;
    }
    let steps = steps.clamp(-MAX_STEP, MAX_STEP);
    if steps == 0 {
        return Some("rgb 0 0 0 0".into());
    }
    values[channel] = (values[channel] + FINE * f64::from(steps)).clamp(-1.0, 1.0);
    // (Final Cut leaves crumbs like 5e-9 behind: those are nothing)
    let tidy = |v: f64| if v.abs() < 1e-6 { 0.0 } else { v };
    Some(format!("rgb {} {} {} {}", tidy(values[0]), tidy(values[1]), tidy(values[2]), tidy(values[3])))
}

/// What Final Cut shows of its window, as far as the search needs it.
pub trait Node: Sized {
    fn role(&self) -> String;
    fn children(&self) -> Vec<Self>;
    /// Where it is on the screen (x, y), when Final Cut says.
    fn position(&self) -> Option<(f64, f64)> {
        None
    }
    /// What it says (a text on the screen).
    fn text(&self) -> Option<String> {
        None
    }
    /// Whether it is the chosen one (of a row of tabs).
    fn chosen(&self) -> bool {
        false
    }
}

/// One colour wheel: its colour, and the saturation and brightness beside it.
pub struct Wheel<N> {
    pub colour: N,
    pub beside: [N; 2],
}

/// The controls of the colour wheels.
pub struct Wheels<N> {
    pub wheels: Vec<Wheel<N>>,
    pub sliders: Vec<N>,
    pub fields: Vec<N>,
}

/// The colour board as it shows now.
pub struct Board<N> {
    /// Its three tabs: colour, saturation, exposure.
    pub tabs: Vec<N>,
    /// The tab that shows now.
    pub tab: usize,
    /// Per puck (global, shadows, midtones, highlights) its number fields from left to
    /// right: the angle and the amount on the colour tab, the amount on the others.
    pub pucks: Vec<Vec<N>>,
}

impl<N> Board<N> {
    /// The number field of a puck's amount or angle, when the tab that shows has it.
    pub fn field(&self, tab: usize, puck: usize, angle: bool) -> Option<&N> {
        if tab != self.tab {
            return None;
        }
        let row = self.pucks.get(puck)?;
        match (tab, angle) {
            (0, true) => row.first(),
            (0, false) => row.get(1),
            (_, false) => row.first(),
            _ => None,
        }
    }
}

/// Final Cut's browser of effects or of transitions: its search field, the grid with
/// what it found, and the list of kinds beside it (None when that is hidden).
pub struct Browser<N> {
    pub search: N,
    pub grid: N,
    pub kinds: Option<N>,
}

/// Parts of Final Cut's window the walk for the browser does not go into (see there).
const HEAVY: [&str; 8] = ["AXScrollArea", "AXTable", "AXOutline", "AXGrid", "AXList", "AXLayoutArea", "AXRow", "AXMenuBar"];

/// Finds the browser of effects or transitions (both look the same; which of the two
/// shows is known from Final Cut's menu): the group with a search field and a split
/// area that holds a grid.
pub fn find_browser<N: Node>(root: N) -> Option<Browser<N>> {
    fn inside<N: Node>(node: N, role: &str, depth: usize, seen: &mut usize) -> Option<N> {
        *seen += 1;
        if depth > 3 || *seen > MAX_NODES {
            return None;
        }
        if node.role() == role {
            return Some(node);
        }
        node.children().into_iter().take(MAX_CHILDREN).find_map(|c| inside(c, role, depth + 1, seen))
    }
    fn walk<N: Node>(node: N, depth: usize, seen: &mut usize) -> Option<Browser<N>> {
        *seen += 1;
        if depth > MAX_DEPTH || *seen > MAX_NODES {
            return None;
        }
        let mut children = node.children();
        children.truncate(MAX_CHILDREN);
        if node.role() == "AXGroup" {
            let roles: Vec<String> = children.iter().map(|c| c.role()).collect();
            let split = roles.iter().position(|r| r == "AXSplitGroup");
            // The search field is beside the split area in Final Cut 11; in Final Cut 13
            // it is inside one of the groups beside it (a tester's window showed that).
            let nth = |i: usize| node.children().into_iter().nth(i);
            let search = match roles.iter().position(|r| r == "AXTextField") {
                Some(field) => nth(field),
                None => {
                    let groups: Vec<usize> = roles.iter().enumerate().filter(|(_, r)| *r == "AXGroup").map(|(i, _)| i).take(8).collect();
                    groups.into_iter().find_map(|i| inside(nth(i)?, "AXTextField", 0, seen))
                }
            };
            // (the pop-up "installed effects" tells it from the titles browser, which has
            // a search field and a grid too. In Final Cut 11 it sits in the split area;
            // beside the search field counts as well: a newer Final Cut shows it in the
            // browser's heading, and its window is not known here)
            let has_popup = |split: usize| {
                roles.iter().any(|r| r == "AXPopUpButton")
                    || node.children().into_iter().nth(split).is_some_and(|s| s.children().into_iter().take(MAX_CHILDREN).any(|c| c.role() == "AXPopUpButton"))
            };
            if let (Some(split), Some(search)) = (split, search)
                && has_popup(split)
                && let Some(grid) = inside(node.children().into_iter().nth(split)?, "AXGrid", 0, seen)
            {
                let kinds = inside(node.children().into_iter().nth(split)?, "AXTable", 0, seen);
                return Some(Browser { search, grid, kinds });
            }
        }
        // The browser is never inside a list, a table or a scrolling area, and those
        // are what makes the window large (every clip, every row of the timeline): a
        // tester's Final Cut took ten seconds for a walk of everything. They are passed.
        children.into_iter().filter(|c| !HEAVY.contains(&c.role().as_str())).find_map(|c| walk(c, depth + 1, seen))
    }
    walk(root, 0, &mut 0)
}

/// Which of the names the browser found is the one that was asked for: the one with
/// exactly that name (capitals aside), else the only one that has it in its name. None
/// when there is no such one or more than one: a wrong effect is worse than none.
pub fn pick(found: &[String], name: &str) -> Option<usize> {
    let name = name.trim().to_lowercase();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return None;
    }
    if let Some(exact) = found.iter().position(|f| f.trim().to_lowercase() == name) {
        return Some(exact);
    }
    let mut holding = found.iter().enumerate().filter(|(_, f)| f.to_lowercase().contains(&name)).map(|(i, _)| i);
    match (holding.next(), holding.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// Finds the button that lists the clip's colour corrections (it is there whenever the
/// colour inspector shows a clip): the one menu button that shares its group with just a
/// check box and a few buttons (Final Cut 11), or with the check box and none or five
/// (Final Cut 13).
pub fn find_corrections<N: Node>(root: N) -> Option<N> {
    let mut seen = 0;
    let mut found = Vec::new();
    search_group(root, 0, &mut seen, &mut found);
    // The shape with buttons beside it says enough. Just the button and its check box
    // (Final Cut 13, a clip without corrections) only counts when it is the one such
    // group: two would be a guess, and a guess could press the wrong menu.
    let bare = found.iter().filter(|(_, buttons)| *buttons == 0).count();
    let with_buttons = found.iter().position(|(_, buttons)| *buttons > 0);
    match (with_buttons, bare) {
        (Some(i), _) => found.into_iter().nth(i).map(|(b, _)| b),
        (None, 1) => found.into_iter().next().map(|(b, _)| b),
        _ => None,
    }
}

/// Every group of one menu button, one check box and buttons only, with how many
/// buttons: Final Cut 11 has 1 to 4 beside the corrections button, Final Cut 13 none
/// (no correction on the clip) or 5.
fn search_group<N: Node>(node: N, depth: usize, seen: &mut usize, found: &mut Vec<(N, usize)>) {
    *seen += 1;
    if depth > MAX_DEPTH || *seen > MAX_NODES || found.len() >= 8 {
        return;
    }
    let mut children = node.children();
    children.truncate(MAX_CHILDREN);
    if node.role() == "AXGroup" && (2..=7).contains(&children.len()) {
        let roles: Vec<String> = children.iter().map(|c| c.role()).collect();
        let count = |role: &str| roles.iter().filter(|r| *r == role).count();
        let buttons = roles.len() - 2;
        if count("AXMenuButton") == 1 && count("AXCheckBox") == 1 && count("AXButton") == buttons && matches!(buttons, 0..=5) {
            if let Some(b) = children.into_iter().find(|c| c.role() == "AXMenuButton") {
                found.push((b, buttons));
            }
            return;
        }
    }
    for c in children {
        search_group(c, depth + 1, seen, found);
    }
}

/// Which item of the corrections menu to choose to get a correction of a kind: the
/// clip's first correction of that kind (`add` false), or the item that adds one (when
/// there is none, or `add` is true). The menu, as Final Cut gives it: a heading, the
/// clip's corrections, an empty line, two items about names, an empty line, a heading,
/// and the five kinds that can be added, each with a "+" in front. The names follow
/// Final Cut's language, so a correction's kind is read from the kind names in the menu
/// itself. None when the menu is not that menu.
pub fn menu_item(titles: &[String], kind: usize, add: bool) -> Option<usize> {
    if titles.len() < KINDS + 2 || titles.len() > 200 || kind >= KINDS {
        return None;
    }
    // the items that add one: the "+" ones at the end. Final Cut 13 has one more after
    // ours ("+Match Color"): the first KINDS of them are ours, in this order.
    let adds = titles.iter().rev().take_while(|t| t.starts_with('+')).count();
    if adds < KINDS {
        return None;
    }
    let first_add = titles.len() - adds;
    let kinds: Vec<&str> =
        titles[first_add..first_add + KINDS].iter().map(|t| t.strip_prefix('+').map(str::trim).filter(|n| !n.is_empty())).collect::<Option<_>>()?;
    if add {
        return Some(first_add + kind);
    }
    // a correction is of the kind whose name its own name starts with (the longest one,
    // should one kind's name start with another's)
    let kind_of = |title: &str| (0..KINDS).filter(|k| title.starts_with(kinds[*k])).max_by_key(|k| kinds[*k].len());
    let own = titles.iter().enumerate().skip(1).take_while(|(i, t)| *i < first_add && !t.is_empty());
    own.filter(|(_, t)| kind_of(t) == Some(kind)).map(|(i, _)| i).next().or(Some(first_add + kind))
}

/// How deep and how far the search goes: Final Cut's window has under a thousand parts,
/// twenty levels deep. Every part costs a question to Final Cut, so the search must end
/// soon when the wheels are not there (seen: a Final Cut without a window names itself
/// as its own part, without end).
const MAX_DEPTH: usize = 40;
const MAX_NODES: usize = 4_000;
const MAX_CHILDREN: usize = 2_000;

/// Finds the colour wheels in what Final Cut shows: the one scroll area that holds four
/// wheels (each a group with a colour and two values beside it), four sliders and four
/// number fields. Anything else (another layout, another correction, a newer Final Cut
/// that changed it) is not taken for them: a wrong guess would turn the wrong control.
#[cfg(test)]
pub fn find_wheels<N: Node>(root: N) -> Option<Wheels<N>> {
    scroll_areas(root).iter().find_map(wheels_of)
}

/// Every scroll area of the window, in the order Final Cut gives them: the colour
/// inspector's controls and the Video inspector's are each the parts of one. One walk
/// of the window finds them all; `wheels_of` and the others then look at one area.
pub fn scroll_areas<N: Node>(root: N) -> Vec<N> {
    fn walk<N: Node>(node: N, depth: usize, seen: &mut usize, out: &mut Vec<N>) {
        *seen += 1;
        if depth > MAX_DEPTH || *seen > MAX_NODES || out.len() >= MAX_AREAS {
            return;
        }
        let mut children = node.children();
        children.truncate(MAX_CHILDREN);
        let area = node.role() == "AXScrollArea";
        for c in children {
            walk(c, depth + 1, seen, out);
        }
        if area && out.len() < MAX_AREAS {
            out.push(node);
        }
    }
    let mut out = Vec::new();
    walk(root, 0, &mut 0, &mut out);
    out
}

/// The most scroll areas looked at (Final Cut's window has about ten).
const MAX_AREAS: usize = 64;

/// The parts of one scroll area.
fn parts<N: Node>(area: &N) -> Vec<N> {
    let mut children = area.children();
    children.truncate(MAX_CHILDREN);
    children
}

/// The colour wheels when this area holds them (see `find_wheels`).
pub fn wheels_of<N: Node>(area: &N) -> Option<Wheels<N>> {
    wheels_in(parts(area))
}

/// The colour board when this area holds it (see `find_board`).
pub fn board_of<N: Node>(area: &N) -> Option<Board<N>> {
    board_in(parts(area))
}

/// The Video inspector's controls when this area holds them (see `find_video`).
pub fn video_of<N: Node>(area: &N, names: &Names) -> Option<Video<N>> {
    video_in(parts(area), names)
}

/// The curves when this area holds them: of each curve, top to bottom, the list of its
/// points; and which correction it is (CURVES or HUESAT), known from how many curves
/// there are. A curve is a group with a list of points and a colour beside it; they are
/// told by that shape, as their names are translated.
pub fn curves_of<N: Node>(area: &N) -> Option<(usize, Vec<N>)> {
    let mut lists = Vec::new();
    for group in parts(area).into_iter().filter(|c| c.role() == "AXGroup") {
        let inside: Vec<N> = group.children().into_iter().take(20).collect();
        let list = inside.iter().position(|c| c.role() == "AXList");
        match (list, inside.iter().any(|c| c.role() == "AXColorWell")) {
            (Some(list), true) => lists.extend(inside.into_iter().nth(list)),
            // (a group that is no curve: this is another correction)
            _ => return None,
        }
    }
    let kind = CURVES_SHOWN.iter().find(|(_, shown)| *shown == lists.len())?.0;
    Some((kind, lists))
}

/// A point of a curve as Final Cut gives it ("pt 0 0.25": where along the curve, how
/// high) with its height a step further, or back where the curve starts out (step 0):
/// `rest`. The Hue/Saturation curves are a change up or down around 0, the colour
/// curves run from 0 to 1. None when it is no point.
pub fn curve_point(point: &str, step: i32, kind: usize, rest: f64) -> Option<String> {
    let mut parts = point.split_whitespace();
    let (Some("pt"), Some(x), Some(y), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return None };
    let (x, y) = (number(x)?, number(y)?);
    let (low, high) = if kind == HUESAT { (-1.0, 1.0) } else { (0.0, 1.0) };
    let step = step.clamp(-MAX_STEP, MAX_STEP);
    let y = if step == 0 { rest } else { (y + f64::from(step) * CURVE_STEP).clamp(low, high) };
    // (to a thousandth: a hundred steps there and back end where they began)
    let y = (y * 1000.0).round() / 1000.0;
    (x.is_finite() && y.is_finite()).then(|| format!("pt {x} {y}"))
}

/// Where an end of a curve is when nothing was changed: the colour curves run from
/// the bottom to the top, the Hue/Saturation curves lie flat.
pub fn curve_rest(kind: usize, high: bool) -> f64 {
    if kind == CURVES && high { 1.0 } else { 0.0 }
}

/// The Color Adjustments' fields when this area holds them (see `find_adjustments`).
pub fn adjustments_of<N: Node>(area: &N) -> Option<Vec<N>> {
    adjustments_in(parts(area))
}

/// Finds the colour board: the one scroll area with a row of three tabs and, for each of
/// the four pucks, a line of number fields (two on the colour tab, one on the others).
/// The fields are told apart by where they are on the screen, not by their names.
#[cfg(test)]
pub fn find_board<N: Node>(root: N) -> Option<Board<N>> {
    scroll_areas(root).iter().find_map(board_of)
}

/// The board when these are the parts of its area.
fn board_in<N: Node>(children: Vec<N>) -> Option<Board<N>> {
    let (mut tabs, mut fields) = (Vec::new(), Vec::new());
    for c in children {
        match c.role().as_str() {
            "AXRadioGroup" => tabs.push(c.children()),
            "AXTextField" => fields.push((c.position()?, c)),
            // (the colour wheels have groups, the board has none)
            "AXGroup" | "AXSlider" => return None,
            _ => {}
        }
    }
    let tabs = match (tabs.pop(), tabs.is_empty()) {
        (Some(t), true) if t.len() == 3 => t,
        _ => return None,
    };
    let tab = tabs.iter().position(|t| t.chosen())?;
    // four lines of one or two fields: from top to bottom, then from left to right
    let per_puck = if tab == 0 { 2 } else { 1 };
    if fields.len() != 4 * per_puck || fields.iter().any(|((x, y), _)| !x.is_finite() || !y.is_finite()) {
        return None;
    }
    fields.sort_by(|a, b| a.0.1.total_cmp(&b.0.1));
    let mut pucks = Vec::new();
    let mut fields = fields.into_iter();
    let mut above = f64::NEG_INFINITY;
    for _ in 0..4 {
        let mut line: Vec<_> = fields.by_ref().take(per_puck).collect();
        // a line is on one height, under the line before it
        let (top, bottom) = line.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(t, b), ((_, y), _)| (t.min(*y), b.max(*y)));
        if bottom - top > 4.0 || top <= above {
            return None;
        }
        above = bottom;
        line.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
        pucks.push(line.into_iter().map(|(_, f)| f).collect());
    }
    Some(Board { tabs, tab, pucks })
}

/// The wheels when these are the parts of the colour wheels' area.
fn wheels_in<N: Node>(children: Vec<N>) -> Option<Wheels<N>> {
    let (mut wheels, mut sliders, mut fields) = (Vec::new(), Vec::new(), Vec::new());
    for c in children {
        match c.role().as_str() {
            "AXGroup" => {
                let (mut colour, mut beside) = (Vec::new(), Vec::new());
                for part in c.children().into_iter().take(20) {
                    match part.role().as_str() {
                        "AXColorWell" => colour.push(part),
                        "AXValueIndicator" => beside.push(part),
                        _ => {}
                    }
                }
                // (a group that is no wheel makes the count wrong on purpose)
                let beside: Result<[N; 2], _> = beside.try_into();
                match (colour.pop(), colour.is_empty(), beside) {
                    (Some(colour), true, Ok(beside)) => wheels.push(Wheel { colour, beside }),
                    _ => return None,
                }
            }
            "AXSlider" => sliders.push(c),
            "AXTextField" => fields.push(c),
            _ => {}
        }
    }
    (wheels.len() == 4 && sliders.len() == 4 && fields.len() == 4).then_some(Wheels { wheels, sliders, fields })
}

/// What a command of the original Final Cut plug-in becomes: `direction` is a turn left
/// (-1) or right (1), None a press. None for a command that is no colour control.
pub fn from_original(raw: &str, direction: Option<i32>) -> Option<crate::config::Action> {
    let name = raw.strip_prefix("$FinalCutPro___")?;
    if direction.is_none() {
        let add = match name {
            "Shortcuts___AddColorWheelsEffect" => Some("add_wheels"),
            "Shortcuts___AddColorBoardEffect" => Some("add_board"),
            "Shortcuts___AddColorCurvesEffect" => Some("add_curves"),
            "Shortcuts___AddHueSaturationEffect" => Some("add_huesat"),
            _ => None,
        };
        if let Some(control) = add {
            return Some(crate::config::Action::FinalCut { control: control.into(), step: 0 });
        }
    }
    // a press is the "Reset…" of the same control
    let (name, steps) = match (direction, name.strip_prefix("Reset")) {
        (Some(d), None) => (name, d.signum()),
        (None, Some(name)) => (name, 0),
        _ => return None,
    };
    let control = match name {
        // (the colour wheels have no contrast; the Color Adjustments correction has)
        "Contrast" => "adj_contrast".to_string(),
        "Temperature" => "temperature".to_string(),
        "Tint" => "tint".to_string(),
        "Hue" => "hue".to_string(),
        "Mix" => "mix".to_string(),
        _ => {
            let (wheel, what) = ["Master", "Shadows", "Midtones", "Highlights"].iter().find_map(|w| name.strip_prefix(w).map(|rest| (*w, rest)))?;
            let wheel = if wheel == "Master" { "global".to_string() } else { wheel.to_lowercase() };
            let what = match what {
                "Saturation" => "saturation",
                "Brightness" => "brightness",
                "ColorWheelR" => "red",
                "ColorWheelG" => "green",
                "ColorWheelB" => "blue",
                _ => return None,
            };
            format!("{wheel}_{what}")
        }
    };
    Some(crate::config::Action::FinalCut { control, step: steps })
}

/// The keys held for a menu item's shortcut, as a shortcut set writes them, from the
/// number macOS gives for them: 1 is Shift, 2 Option, 4 Control, and 8 says Command is
/// not held (it is otherwise).
pub fn held_in_menu(number: f64) -> String {
    let bits = if number.is_finite() && (0.0..16.0).contains(&number) { number as u8 } else { 0 };
    let mut held = Vec::new();
    for (bit, name) in [(4, "control"), (2, "option"), (1, "shift")] {
        if bits & bit != 0 {
            held.push(name);
        }
    }
    if bits & 8 == 0 {
        held.push("command");
    }
    held.join(" ")
}

/// The control that shows the correction of a kind ("show_wheels"), for the kinds a
/// dial can be on.
pub fn show_control(kind: usize) -> Option<&'static str> {
    match kind {
        BOARD => Some("show_board"),
        CURVES => Some("show_curves"),
        HUESAT => Some("show_huesat"),
        WHEELS => Some("show_wheels"),
        ADJUSTMENTS => Some("show_adjustments"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_are_the_groups_with_points_and_their_number_says_which_correction() {
        let curve = |id: usize| Fake("AXGroup", vec![leaf("AXButton", 0), leaf("AXColorWell", 0), Fake("AXList", vec![leaf("AXValueIndicator", 0)], id)], 0);
        let area = |n: usize, more: Vec<Fake>| Fake("AXScrollArea", (0..n).map(|i| curve(10 + i)).chain(more).collect(), 0);
        let found = curves_of(&area(4, vec![leaf("AXSlider", 0), leaf("AXTextField", 0)])).unwrap();
        assert_eq!((found.0, found.1.iter().map(|l| l.2).collect::<Vec<_>>()), (CURVES, vec![10, 11, 12, 13]));
        assert_eq!(curves_of(&area(6, vec![])).map(|c| c.0), Some(HUESAT));
        // another number of curves, or a group that is no curve (the colour wheels have
        // a colour too, but no points), is not it
        assert!(curves_of(&area(5, vec![])).is_none() && curves_of(&area(0, vec![])).is_none());
        assert!(curves_of(&area(3, vec![wheel(1)])).is_none());
        assert!(wheels_of(&area(4, vec![leaf("AXSlider", 0); 4])).is_none());
        // every control of a curve is on a curve that is there
        for (control, _) in CONTROLS.iter().filter(|(c, _)| c.starts_with("curve_") || c.starts_with("huesat_")) {
            let Some(Place::Curve { kind, curve, .. }) = place(control) else { panic!("{control}") };
            assert!(CURVES_SHOWN.iter().any(|(k, shown)| *k == kind && curve < *shown), "{control}");
        }
        assert_eq!(place("curve_luma_middle"), None);
        assert_eq!(place("curve_pink_low"), None);
    }

    #[test]
    fn an_end_of_a_curve_moves_up_and_down_and_stays_on_the_curve() {
        let y = |text: &str| text.split_whitespace().nth(2).and_then(|y| y.parse::<f64>().ok()).unwrap();
        let up = curve_point("pt 0 0.25", 1, CURVES, 0.0).unwrap();
        assert!(y(&up) > 0.25 && up.starts_with("pt 0 "));
        // there and back is where it was, a reset is where the curve starts out
        assert_eq!(y(&curve_point(&up, -1, CURVES, 0.0).unwrap()), 0.25);
        assert_eq!(y(&curve_point("pt 1 0.4", 0, CURVES, curve_rest(CURVES, true)).unwrap()), 1.0);
        assert_eq!(y(&curve_point("pt 1 0.4", 0, HUESAT, curve_rest(HUESAT, true)).unwrap()), 0.0);
        // never off the curve, however far it is turned; the other curves go below 0
        assert_eq!(y(&curve_point("pt 0 0", -5, CURVES, 0.0).unwrap()), 0.0);
        assert_eq!(y(&curve_point("pt 1 0.99", i32::MAX, CURVES, 1.0).unwrap()), 1.0);
        assert!(y(&curve_point("pt 0 0", -5, HUESAT, 0.0).unwrap()) < 0.0);
        // a comma for the decimals is read too
        assert!(curve_point("pt 0,5 0,25", 1, CURVES, 0.0).is_some());
        for odd in ["", "pt", "pt 0", "pt a b", "pt 0 0 0", "rgb 0 0 0 0", "pt 0 nan", "pt inf 0"] {
            assert_eq!(curve_point(odd, 1, CURVES, 0.0), None, "{odd:?}");
        }
    }

    #[test]
    fn turns_made_while_final_cut_switches_wait_together() {
        let (tint, hue) = (place("tint").unwrap(), place("hue").unwrap());
        let one = waiting(None, tint, 1);
        let three = waiting(Some(waiting(Some(one), tint, 1)), tint, 1);
        assert_eq!(three, (tint, 3));
        // back the other way takes off again, another control starts anew, a reset wins
        assert_eq!(waiting(Some(three), tint, -1), (tint, 2));
        assert_eq!(waiting(Some(three), hue, -1), (hue, -1));
        assert_eq!(waiting(Some(three), tint, 0), (tint, 0));
        assert_eq!(waiting(Some((tint, 0)), tint, 1), (tint, 1));
        // and it never grows past what one turn may be
        let many = (0..1000).fold(None, |w, _| Some(waiting(w, tint, i32::MAX)));
        assert!(many.is_some_and(|(_, steps)| steps <= MAX_STEP));
    }

    #[test]
    fn showing_a_correction_is_a_command_for_the_kinds_a_dial_is_on() {
        for control in ["temperature", "board_color_global", "adj_contrast"] {
            let kind = place(control).unwrap().kind();
            let show = show_control(kind).unwrap();
            assert_eq!(place(show), Some(Place::Show { kind }), "{control}");
            assert!(is_command(show) && !is_command(control));
        }
        assert_eq!(place("show_nothing"), None);
        assert!(CONTROLS.iter().all(|(c, _)| place(c).is_some()));
    }
    use crate::config::Action;

    /// A made-up window: a role and what is inside it.
    #[derive(Clone)]
    struct Fake(&'static str, Vec<Fake>, usize);

    impl Node for Fake {
        fn role(&self) -> String {
            self.0.to_string()
        }
        fn children(&self) -> Vec<Fake> {
            self.1.clone()
        }
    }

    fn leaf(role: &'static str, id: usize) -> Fake {
        Fake(role, Vec::new(), id)
    }

    fn wheel(id: usize) -> Fake {
        Fake("AXGroup", vec![leaf("AXButton", 0), leaf("AXColorWell", id), leaf("AXValueIndicator", id + 1), leaf("AXValueIndicator", id + 2)], 0)
    }

    /// The colour inspector as Final Cut Pro 11.2 shows it, inside a window with other
    /// things around it.
    fn window(wheels: usize, sliders: usize) -> Fake {
        let mut area: Vec<Fake> = vec![leaf("AXMenuButton", 0)];
        area.extend((0..wheels).map(|w| wheel(100 * (w + 1))));
        for s in 0..sliders {
            area.extend([leaf("AXStaticText", 0), leaf("AXSlider", 10 + s), leaf("AXTextField", 20 + s), leaf("AXButton", 0)]);
        }
        let browser = Fake("AXScrollArea", vec![Fake("AXGrid", vec![leaf("AXImage", 0); 50], 0)], 0);
        Fake("AXWindow", vec![Fake("AXSplitGroup", vec![browser, Fake("AXGroup", vec![Fake("AXScrollArea", area, 0)], 0)], 0)], 0)
    }

    #[test]
    fn a_volume_button_does_its_command_once_and_a_volume_dial_steps_or_resets() {
        let Some(Place::Volume { command }) = place("volume_silence") else { panic!() };
        assert_eq!(volume_command(5, command), ("VolumeMinusInfinity", 1));
        assert!(is_command("volume_reset") && !is_command("volume"));
        assert_eq!(volume_command(3, None), ("VolumeUp", 3));
        assert_eq!(volume_command(-500, None), ("VolumeDown", 10));
        assert_eq!(volume_command(0, None), ("VolumeZero", 1));
    }

    #[test]
    fn every_control_in_the_list_has_a_place_and_no_two_share_one() {
        let places: Vec<Place> = CONTROLS.iter().map(|(id, _)| place(id).unwrap_or_else(|| panic!("{id} has no place"))).collect();
        for (i, a) in places.iter().enumerate() {
            assert!(!places[i + 1..].contains(a), "{} shares its place", CONTROLS[i].0);
        }
        assert_eq!(place("global_"), None);
        assert_eq!(place("nowhere_red"), None);
        assert_eq!(place(""), None);
    }

    #[test]
    fn the_wheels_are_found_by_their_shape_in_the_order_final_cut_shows_them() {
        let found = find_wheels(window(4, 4)).unwrap();
        // the third wheel's colour and what is beside it, the second slider and field
        assert_eq!(found.wheels[2].colour.2, 300);
        assert_eq!([found.wheels[2].beside[0].2, found.wheels[2].beside[1].2], [301, 302]);
        assert_eq!(found.sliders[1].2, 11);
        assert_eq!(found.fields[1].2, 21);
    }

    #[test]
    fn one_walk_finds_the_area_that_the_wheels_are_in() {
        let areas = scroll_areas(window(4, 4));
        // the browser's area and the inspector's
        assert_eq!(areas.len(), 2);
        assert_eq!(areas.iter().filter(|a| wheels_of(*a).is_some()).count(), 1);
        assert!(areas.iter().all(|a| board_of(a).is_none() && adjustments_of(a).is_none()));
    }

    #[test]
    fn another_layout_is_not_taken_for_the_colour_wheels() {
        // one wheel showing, a slider more or less, no colour inspector at all
        assert!(find_wheels(window(1, 4)).is_none());
        assert!(find_wheels(window(4, 5)).is_none());
        assert!(find_wheels(window(4, 3)).is_none());
        assert!(find_wheels(window(0, 0)).is_none());
        // a group in the area that is no wheel
        let mut odd = window(4, 4);
        odd.1[0].1[1].1[0].1.push(Fake("AXGroup", vec![leaf("AXButton", 0)], 0));
        assert!(find_wheels(odd).is_none());
    }

    #[test]
    fn a_window_without_end_stops_the_search() {
        // every part holds itself again, and a part with far too many parts
        struct Endless;
        impl Node for Endless {
            fn role(&self) -> String {
                "AXGroup".into()
            }
            fn children(&self) -> Vec<Endless> {
                vec![Endless, Endless]
            }
        }
        assert!(find_wheels(Endless).is_none());
        assert!(find_board(Endless).is_none());
        assert!(find_adjustments(Endless).is_none());
        assert!(find_video(Endless, &names()).is_none());
        assert!(find_corrections(Endless).is_none());
        assert!(find_browser(Endless).is_none());
        assert!(scroll_areas(Endless).is_empty());
        // every part a scroll area with scroll areas in it: not more of them than fit
        struct Areas;
        impl Node for Areas {
            fn role(&self) -> String {
                "AXScrollArea".into()
            }
            fn children(&self) -> Vec<Areas> {
                vec![Areas, Areas, Areas]
            }
        }
        assert!(scroll_areas(Areas).len() <= MAX_AREAS);
        assert!(find_wheels(Fake("AXWindow", vec![leaf("AXGroup", 0); 100_000], 0)).is_none());
    }

    /// A part of a made-up Video inspector: a text, or a number field with a number.
    #[derive(Clone)]
    struct Line(&'static str, &'static str, usize);

    impl Node for Line {
        fn role(&self) -> String {
            self.0.to_string()
        }
        fn children(&self) -> Vec<Line> {
            Vec::new()
        }
        fn text(&self) -> Option<String> {
            Some(self.1.to_string())
        }
    }

    /// The inspector's area with its parts, to walk to as through a window.
    enum Inspector {
        Area(Vec<Line>),
        Part(Line),
    }

    impl Node for Inspector {
        fn role(&self) -> String {
            match self {
                Inspector::Area(_) => "AXScrollArea".into(),
                Inspector::Part(line) => line.role(),
            }
        }
        fn children(&self) -> Vec<Inspector> {
            match self {
                Inspector::Area(lines) => lines.iter().cloned().map(Inspector::Part).collect(),
                Inspector::Part(_) => Vec::new(),
            }
        }
        fn text(&self) -> Option<String> {
            match self {
                Inspector::Area(_) => None,
                Inspector::Part(line) => line.text(),
            }
        }
    }

    fn names() -> Names {
        [
            ("FFHeliumBlendCompositingEffect", vec!["Compositing"]),
            ("FFHeliumBlendOpacity", vec!["Opacity", "Deckkraft"]),
            ("FFHeliumXFormEffect", vec!["Transform", "Transformation"]),
            ("FFHeliumXFormScaleInspector", vec!["Scale (All)", "Skalieren (alle)"]),
            ("FFHeliumXFormRotation", vec!["Rotation"]),
            ("FFHeliumXFormPosition", vec!["Position"]),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.into_iter().map(String::from).collect()))
        .collect()
    }

    /// The Video inspector of a clip with an effect that has a "Rotation" of its own,
    /// as a German Final Cut shows it (the number is which field it is).
    fn video() -> Vec<Line> {
        let t = |text| Line("AXStaticText", text, 0);
        let f = |id| Line("AXTextField", "", id);
        vec![
            t("Effekte"),
            t("Rotation"),
            f(1),
            t("Compositing"),
            t("Deckkraft"),
            Line("AXSlider", "", 0),
            f(2),
            t("%"),
            t("Transformation"),
            t("Position"),
            t("X"),
            f(3),
            t("px"),
            t("Y"),
            f(4),
            t("Rotation"),
            t("°"),
            Line("AXSlider", "", 0),
            f(5),
            t("Skalieren (alle)"),
            f(6),
        ]
    }

    /// `find_video` on a flat list of parts (the real one walks a window to it).
    fn found(lines: Vec<Line>) -> Option<Vec<Option<usize>>> {
        video_in(lines, &names()).map(|v| v.fields.into_iter().map(|f| f.map(|l| l.2)).collect())
    }

    #[test]
    fn the_video_controls_are_found_by_final_cuts_own_names_in_its_language() {
        // opacity, scale, rotation, position x and y: not the effect's own rotation
        assert_eq!(found(video()), Some(vec![Some(2), Some(6), Some(5), Some(3), Some(4)]));
        // through a window too
        let through = find_video(Inspector::Area(video()), &names());
        assert!(through.is_some_and(|v| v.fields.iter().all(Option::is_some)));
        // a section folded in: its controls are not there, the others are
        let folded: Vec<Line> = video().into_iter().take(9).collect();
        assert_eq!(found(folded), Some(vec![Some(2), None, None, None, None]));
        // no section at all (another tab), and names Final Cut does not use
        assert_eq!(found(video().into_iter().take(3).collect()), None);
        assert!(video_in(video(), &Names::new()).is_none());
    }

    #[test]
    fn a_video_control_moves_whole_steps_keeps_its_fraction_and_stays_in_range() {
        assert_eq!(video_text("100,0", -5, 0).as_deref(), Some("95"));
        assert_eq!(video_text("99,5", 3, 0).as_deref(), Some("100"));
        assert_eq!(video_text("-3,5", 2, 3).as_deref(), Some("-1.5"));
        assert_eq!(video_text("243", 0, 1).as_deref(), Some("100"));
        assert_eq!(video_text("90,0", 0, 2).as_deref(), Some("0"));
        assert_eq!(video_text("abc", 1, 0), None);
        assert_eq!(video_text("1", 1, 5), None);
    }

    /// A part of a made-up colour board: its role, where it is, whether it is chosen.
    #[derive(Clone)]
    struct Part {
        role: &'static str,
        at: Option<(f64, f64)>,
        chosen: bool,
        inside: Vec<Part>,
        id: usize,
    }

    impl Node for Part {
        fn role(&self) -> String {
            self.role.to_string()
        }
        fn children(&self) -> Vec<Part> {
            self.inside.clone()
        }
        fn position(&self) -> Option<(f64, f64)> {
            self.at
        }
        fn chosen(&self) -> bool {
            self.chosen
        }
    }

    fn part(role: &'static str, inside: Vec<Part>) -> Part {
        Part { role, at: None, chosen: false, inside, id: 0 }
    }

    /// The colour board with one tab chosen, its fields in the mixed order Final Cut
    /// gives them in (id: 10 × puck + column).
    fn board(tab: usize) -> Part {
        let tabs = (0..3).map(|t| Part { chosen: t == tab, ..part("AXRadioButton", vec![]) }).collect();
        let mut area = vec![part("AXButton", vec![]), part("AXRadioGroup", tabs)];
        let columns = if tab == 0 { 2 } else { 1 };
        for puck in [2usize, 0, 3, 1] {
            for column in (0..columns).rev() {
                let at = Some((1700.0 - 60.0 * (columns - 1 - column) as f64, 430.0 + 25.0 * puck as f64));
                area.push(Part { at, id: 10 * puck + column, ..part("AXTextField", vec![]) });
                area.push(part("AXStaticText", vec![]));
            }
        }
        part("AXWindow", vec![part("AXGroup", vec![part("AXScrollArea", area)])])
    }

    #[test]
    fn the_boards_fields_are_told_apart_by_where_they_are() {
        let colour = find_board(board(0)).unwrap();
        assert_eq!(colour.tab, 0);
        // shadows: the angle is left of the amount
        assert_eq!(colour.field(0, 1, true).map(|f| f.id), Some(10));
        assert_eq!(colour.field(0, 1, false).map(|f| f.id), Some(11));
        // another tab than the one that shows has no field to set
        assert!(colour.field(1, 1, false).is_none());
        let exposure = find_board(board(2)).unwrap();
        assert_eq!(exposure.field(2, 3, false).map(|f| f.id), Some(30));
        assert!(exposure.field(2, 3, true).is_none());
        assert!(exposure.field(2, 4, false).is_none());
    }

    #[test]
    fn something_else_is_not_taken_for_the_colour_board() {
        let area = |b: &mut Part| b.inside[0].inside[0].inside.clone();
        let with = |change: &dyn Fn(&mut Vec<Part>)| {
            let mut b = board(0);
            let mut parts = area(&mut b);
            change(&mut parts);
            b.inside[0].inside[0].inside = parts;
            find_board(b).is_none()
        };
        // a field too few, no tab chosen, a field Final Cut gives no place for, two
        // lines on one height, a place that is no number
        assert!(with(&|p| {
            p.pop();
            p.pop();
        }));
        assert!(with(&|p| p[1].inside.iter_mut().for_each(|t| t.chosen = false)));
        assert!(with(&|p| p[2].at = None));
        assert!(with(&|p| p.iter_mut().filter(|x| x.role == "AXTextField").for_each(|x| x.at = Some((x.id as f64, 400.0)))));
        assert!(with(&|p| p[2].at = Some((f64::NAN, 430.0))));
        // the colour wheels are no board, and the board is no colour wheels
        assert!(find_wheels(board(0)).is_none());
        assert!(find_board(window(4, 4)).is_none());
    }

    /// The corrections menu of a clip with three corrections, as Final Cut 11.2 gives it.
    fn menu() -> Vec<String> {
        [
            "CORRECTIONS",
            "Color Adjustments 1",
            "Color Wheels 1",
            "Color Board 1",
            "",
            "Rename Correction…",
            "Reset Name",
            "",
            "ADD CORRECTION",
            "+Color Board",
            "+Color Wheels",
            "+Color Curves",
            "+Hue/Saturation Curves",
            "+Color Adjustments",
        ]
        .map(String::from)
        .to_vec()
    }

    #[test]
    fn the_clips_own_correction_is_chosen_and_one_is_added_when_there_is_none() {
        let m = menu();
        assert_eq!(menu_item(&m, WHEELS, false), Some(2));
        assert_eq!(menu_item(&m, BOARD, false), Some(3));
        // no curves on this clip: the item that adds them; asked to add: always that item
        assert_eq!(menu_item(&m, 2, false).map(|i| m[i].as_str()), Some("+Color Curves"));
        assert_eq!(menu_item(&m, WHEELS, true).map(|i| m[i].as_str()), Some("+Color Wheels"));
        // another language: the kinds are read from the menu itself
        let german: Vec<String> = [
            "KORREKTUREN",
            "Farbräder 2",
            "",
            "Umbenennen…",
            "Zurücksetzen",
            "",
            "HINZUFÜGEN",
            "+Farbtafel",
            "+Farbräder",
            "+Farbkurven",
            "+Farbton",
            "+Farbanpassungen",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(menu_item(&german, WHEELS, false), Some(1));
        assert_eq!(menu_item(&german, BOARD, false), Some(7));
        // a correction the person renamed is of no kind: nothing wrong is chosen
        let mut renamed = m.clone();
        renamed[2] = "Sky".into();
        assert_eq!(menu_item(&renamed, WHEELS, false).map(|i| renamed[i].as_str()), Some("+Color Wheels"));
        // Final Cut 13: one more kind after ours, here on a clip without corrections
        let thirteen: Vec<String> =
            ["ADD CORRECTION", "+Color Board", "+Color Wheels", "+Color Curves", "+Hue/Saturation Curves", "+Color Adjustments", "+Match Color"]
                .map(String::from)
                .to_vec();
        assert_eq!(menu_item(&thirteen, BOARD, false).map(|i| thirteen[i].as_str()), Some("+Color Board"));
        assert_eq!(menu_item(&thirteen, WHEELS, true).map(|i| thirteen[i].as_str()), Some("+Color Wheels"));
        let mut with_one = m.clone();
        with_one.push("+Match Color".into());
        assert_eq!(menu_item(&with_one, BOARD, false), Some(3));
    }

    #[test]
    fn another_menu_is_not_taken_for_the_corrections_menu() {
        let words = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(menu_item(&[], WHEELS, false), None);
        assert_eq!(menu_item(&words(&["A", "B", "C"]), WHEELS, true), None);
        assert_eq!(menu_item(&words(&["H", "x", "", "a", "b", "c", "d", "e"]), WHEELS, true), None);
        assert_eq!(menu_item(&words(&["H", "x", "+a", "+b", "+", "+d", "+e"]), WHEELS, true), None);
        assert_eq!(menu_item(&menu(), 5, true), None);
        assert_eq!(menu_item(&vec!["+x".to_string(); 5000], WHEELS, true), None);
    }

    #[test]
    fn the_corrections_button_is_the_one_that_shares_its_group_with_a_check_box() {
        let group = |roles: &[&'static str]| Fake("AXGroup", roles.iter().enumerate().map(|(i, r)| leaf(r, i + 1)).collect(), 0);
        let viewer = group(&["AXMenuButton", "AXMenuButton", "AXButton", "AXCheckBox"]);
        let other = group(&["AXMenuButton", "AXCheckBox", "AXStaticText"]);
        let ours = group(&["AXButton", "AXMenuButton", "AXCheckBox", "AXButton"]);
        let found = find_corrections(Fake("AXWindow", vec![viewer.clone(), other.clone(), Fake("AXSplitGroup", vec![ours], 0)], 0)).unwrap();
        assert_eq!((found.0, found.2), ("AXMenuButton", 2));
        assert!(find_corrections(Fake("AXWindow", vec![viewer.clone(), other.clone()], 0)).is_none());
        // Final Cut 13: the button and its check box alone in their group (a clip without
        // corrections), or with five buttons (with one)
        let thirteen = group(&["AXMenuButton", "AXCheckBox"]);
        let found = find_corrections(Fake("AXWindow", vec![viewer.clone(), other.clone(), thirteen], 0)).unwrap();
        assert_eq!((found.0, found.2), ("AXMenuButton", 1));
        let with_one = group(&["AXMenuButton", "AXCheckBox", "AXButton", "AXButton", "AXButton", "AXButton", "AXButton"]);
        let found = find_corrections(Fake("AXWindow", vec![viewer.clone(), other.clone(), with_one], 0)).unwrap();
        assert_eq!((found.0, found.2), ("AXMenuButton", 1));
        // two bare groups of that shape: no guess
        let (one, two) = (group(&["AXMenuButton", "AXCheckBox"]), group(&["AXMenuButton", "AXCheckBox"]));
        assert!(find_corrections(Fake("AXWindow", vec![viewer, other, one, two], 0)).is_none());
    }

    #[test]
    fn the_browser_is_the_group_with_a_search_field_and_a_grid_in_its_split_area() {
        let grid = Fake("AXScrollArea", vec![Fake("AXGrid", vec![leaf("AXImage", 5)], 7)], 0);
        let kinds = Fake("AXScrollArea", vec![leaf("AXTable", 9)], 0);
        let browser = Fake(
            "AXGroup",
            vec![Fake("AXSplitGroup", vec![kinds, leaf("AXPopUpButton", 0), grid.clone()], 0), leaf("AXStaticText", 0), leaf("AXTextField", 3)],
            0,
        );
        // a search field without a grid beside it (the media browser) comes first, and a
        // search field and a grid without the pop-up (the titles browser) is not it either
        let media = Fake("AXGroup", vec![Fake("AXSplitGroup", vec![leaf("AXOutline", 0)], 0), leaf("AXTextField", 1)], 0);
        let titles = Fake("AXGroup", vec![Fake("AXSplitGroup", vec![grid.clone()], 0), leaf("AXTextField", 8)], 0);
        assert!(find_browser(Fake("AXWindow", vec![titles.clone()], 0)).is_none());
        let found = find_browser(Fake("AXWindow", vec![media.clone(), titles, browser], 0)).unwrap();
        assert_eq!((found.search.2, found.grid.2, found.kinds.map(|k| k.2)), (3, 7, Some(9)));
        // the list of kinds hidden: still the browser
        let bare = Fake("AXGroup", vec![leaf("AXTextField", 3), Fake("AXSplitGroup", vec![leaf("AXPopUpButton", 0), grid], 0)], 0);
        assert!(find_browser(Fake("AXWindow", vec![bare], 0)).is_some_and(|b| b.kinds.is_none()));
        assert!(find_browser(Fake("AXWindow", vec![media], 0)).is_none());
        // the search field inside a group beside the split area (Final Cut 13): found too
        let grid13 = Fake("AXScrollArea", vec![Fake("AXGrid", vec![leaf("AXImage", 5)], 7)], 0);
        let newer = Fake(
            "AXGroup",
            vec![
                Fake("AXSplitGroup", vec![leaf("AXPopUpButton", 0), grid13], 0),
                leaf("AXStaticText", 0),
                Fake("AXGroup", vec![leaf("AXButton", 0)], 0),
                Fake("AXGroup", vec![leaf("AXTextField", 4)], 0),
            ],
            0,
        );
        assert!(find_browser(Fake("AXWindow", vec![newer.clone()], 0)).is_some_and(|b| b.search.2 == 4 && b.grid.2 == 7));
        // a browser is not looked for inside a list or a scrolling area
        assert!(find_browser(Fake("AXWindow", vec![Fake("AXScrollArea", vec![newer], 0)], 0)).is_none());
        // the pop-up beside the search field instead of in the split area: the browser too
        let grid = Fake("AXScrollArea", vec![Fake("AXGrid", vec![leaf("AXImage", 5)], 7)], 0);
        let heading = Fake("AXGroup", vec![leaf("AXPopUpButton", 0), Fake("AXSplitGroup", vec![grid], 0), leaf("AXTextField", 3)], 0);
        assert!(find_browser(Fake("AXWindow", vec![heading], 0)).is_some_and(|b| b.search.2 == 3 && b.grid.2 == 7));
    }

    #[test]
    fn only_the_effect_that_was_asked_for_is_picked() {
        let found: Vec<String> = ["Gaussian", "Blur - 360° Gaussian Blur", "Sharpen"].map(String::from).to_vec();
        assert_eq!(pick(&found, "gaussian "), Some(0));
        assert_eq!(pick(&found, "360° gaussian"), Some(1));
        assert_eq!(pick(&found, "Sharp"), Some(2));
        // two that have it in their name and none that is called so: not guessed
        assert_eq!(pick(&found, "Gauss"), None);
        assert_eq!(pick(&found, "Glow"), None);
        assert_eq!(pick(&found, ""), None);
        assert_eq!(pick(&[], "Gaussian"), None);
        assert_eq!(pick(&found, &"g".repeat(5000)), None);
    }

    #[test]
    fn the_colour_adjustments_are_found_by_their_count_and_nothing_else_is() {
        let area = |fields: usize| {
            let mut parts = vec![leaf("AXStaticText", 0), leaf("AXPopUpButton", 0)];
            for i in 0..fields {
                parts.extend([leaf("AXStaticText", 0), leaf("AXSlider", 0), leaf("AXTextField", i + 1), leaf("AXButton", 0)]);
            }
            Fake("AXWindow", vec![Fake("AXGroup", vec![Fake("AXScrollArea", parts, 0)], 0)], 0)
        };
        let found = find_adjustments(area(ADJUSTMENT_FIELDS)).unwrap();
        assert_eq!(found.iter().map(|f| f.2).collect::<Vec<_>>(), (1..=ADJUSTMENT_FIELDS).collect::<Vec<_>>());
        // the second field from the top is the contrast
        assert_eq!(place("adj_contrast"), Some(Place::Adjust { index: 1 }));
        assert!(find_adjustments(area(ADJUSTMENT_FIELDS - 1)).is_none());
        assert!(find_adjustments(area(4)).is_none());
        assert!(find_adjustments(window(4, 4)).is_none());
        assert!(find_wheels(area(ADJUSTMENT_FIELDS)).is_none());
        assert_eq!(adjust_text("14,7", 2).as_deref(), Some("16.7"));
        assert_eq!(adjust_text("-3", 0).as_deref(), Some("0"));
        assert_eq!(adjust_text("?", 1), None);
    }

    #[test]
    fn a_puck_moves_by_whole_steps_and_goes_back_to_where_final_cut_puts_it() {
        assert_eq!(board_text("3", 2, 1, false).as_deref(), Some("5"));
        assert_eq!(board_text("99", 5, 1, false).as_deref(), Some("100"));
        assert_eq!(board_text("-99,5", -5, 1, false).as_deref(), Some("-100"));
        assert_eq!(board_text("40", 0, 1, false).as_deref(), Some("0"));
        assert_eq!(board_text("359", 2, 0, true).as_deref(), Some("1"));
        assert_eq!(board_text("0", -1, 0, true).as_deref(), Some("359"));
        // at rest every puck has its own angle
        let rests: Vec<_> = (0..4).map(|p| board_text("7", 0, p, true)).collect();
        assert!(rests.iter().all(|r| r.is_some()) && rests[0] != rests[1]);
        assert_eq!(board_text("7", 0, 4, true), None);
        assert_eq!(board_text("x", 1, 0, false), None);
    }

    #[test]
    fn a_value_moves_by_steps_stays_in_its_range_and_goes_back_to_rest() {
        let up = slider_value(5000.0, 2, 25.0, 5000.0, 2500.0, 10000.0).unwrap();
        let down = slider_value(5000.0, -2, 25.0, 5000.0, 2500.0, 10000.0).unwrap();
        assert!(down < 5000.0 && 5000.0 < up);
        assert_eq!(slider_value(9990.0, 100, 25.0, 5000.0, 2500.0, 10000.0), Some(10000.0));
        assert_eq!(slider_value(7000.0, 0, 25.0, 5000.0, 2500.0, 10000.0), Some(5000.0));
        // more steps than one action may take count as the most
        assert_eq!(slider_value(0.0, i32::MAX, 1.0, 0.0, -1e9, 1e9), slider_value(0.0, MAX_STEP, 1.0, 0.0, -1e9, 1e9));
        assert_eq!(beside_value(0.999, 5), Some(1.0));
        assert_eq!(beside_value(0.2, 0), Some(0.5));
        // numbers that are none
        assert_eq!(slider_value(f64::NAN, 1, 1.0, 0.0, 0.0, 1.0), None);
        assert_eq!(slider_value(0.5, 1, 1.0, 0.0, f64::INFINITY, 1.0), None);
        assert_eq!(slider_value(0.5, 1, 1.0, 0.0, 1.0, 0.0), None);
    }

    #[test]
    fn hue_goes_around_the_circle_and_reads_the_macs_comma() {
        assert_eq!(hue_text("359,0", 2).as_deref(), Some("1"));
        assert_eq!(hue_text("0", -1).as_deref(), Some("359"));
        assert_eq!(hue_text("12.4", 0).as_deref(), Some("0"));
        assert_eq!(hue_text("359.6", 0).as_deref(), Some("0"));
        // thousands grouped the Dutch or the English way
        assert_eq!(video_text("1.234,5", 1, 3).as_deref(), Some("1235.5"));
        assert_eq!(video_text("1,234.5", 1, 3).as_deref(), Some("1235.5"));
        for bad in ["", "abc", "NaN", "inf", "1e999", &"9".repeat(500)] {
            assert_eq!(hue_text(bad, 1), None, "{bad:?}");
        }
    }

    #[test]
    fn one_colour_of_a_wheel_moves_and_the_others_stay() {
        let now = "rgb 0.1 0 0.25 0";
        let read = |s: &str| s.split_whitespace().skip(1).map(|v| v.parse::<f64>().unwrap()).collect::<Vec<_>>();
        let up = read(&colour_text(now, 1, 2).unwrap());
        assert!(up[1] > 0.0);
        assert_eq!([up[0], up[2], up[3]], [0.1, 0.25, 0.0]);
        // below nothing is allowed: Final Cut turns that into the other two colours
        assert!(read(&colour_text(now, 1, -2).unwrap())[1] < 0.0);
        // back to rest is the whole wheel's colour, whichever of the three is pressed
        assert_eq!(read(&colour_text(now, 2, 0).unwrap()), [0.0; 4]);
        assert_eq!(read(&colour_text("rgb 0,5 0 0 0", 0, 1).unwrap())[1..], [0.0, 0.0, 0.0]);
        // what Final Cut leaves behind of an earlier turn is not sent back
        assert_eq!(read(&colour_text("rgb 5.00896e-09 0 0 0", 1, 1).unwrap())[0], 0.0);
        for bad in ["", "rgb", "rgb 0 0 0", "rgb 0 0 0 0 0", "hsv 0 0 0 0", "rgb a 0 0 0", "rgb NaN 0 0 0", "rgb inf 0 0 0"] {
            assert_eq!(colour_text(bad, 0, 1), None, "{bad:?}");
        }
        assert_eq!(colour_text(now, 3, 1), None);
    }

    #[test]
    fn a_push_on_the_wheel_adds_the_colour_that_lies_that_way_and_a_push_back_undoes_it() {
        let read = |s: &str| s.split_whitespace().skip(1).map(|v| v.parse::<f64>().unwrap()).collect::<Vec<_>>();
        // to the right lies blue (with a little red, which is the next one round), no green
        let right = read(&colour_pushed("rgb 0 0 0 0", 10, false).unwrap());
        assert!(right[2] > right[0] && right[1] == 0.0, "{right:?}");
        // up lies red
        let up = read(&colour_pushed("rgb 0 0 0 0", 10, true).unwrap());
        assert!(up[0] > up[1] && up[0] > up[2], "{up:?}");
        // back again is the middle again, and never more than two colours at once
        let there = colour_pushed("rgb 0 0 0 0", 25, false).unwrap();
        let back = read(&colour_pushed(&there, -25, false).unwrap());
        assert!(back[..3].iter().all(|c| c.abs() < 1e-4), "{back:?}");
        assert!(read(&there)[..3].iter().filter(|c| **c > 0.0).count() <= 2);
        // there and back in small steps too, and over what Final Cut leaves of a push
        // (it hands a colour back with crumbs like 1.7e-12 in it): exactly the middle
        for steps in [1, 3, 7] {
            let mut colour = "rgb 0 0 0 0".to_string();
            for (n, vertical) in [(steps, false), (steps, true), (-steps, false), (-steps, true)] {
                colour = colour_pushed(&colour, n, vertical).unwrap().replace(" 0 0", " 1.66965e-12 0");
            }
            let rest = read(&colour.replace("1.66965e-12", "0"));
            assert!(rest[..3].iter().all(|c| *c == 0.0), "{steps}: {colour}");
        }
        // a hair off the middle (what an older CTnext left) is the middle after a push and back
        let hair = colour_pushed(&colour_pushed("rgb 1e-05 1.66965e-12 0 0", 2, false).unwrap(), -2, false).unwrap();
        assert_eq!(read(&hair)[..3], [0.0, 0.0, 0.0]);
        // no steps is "back to rest", as for every control
        assert_eq!(read(&colour_pushed("rgb 0.2 0 0.1 0", 0, true).unwrap())[..3], [0.0, 0.0, 0.0]);
        // one step is still a step
        assert!(read(&colour_pushed("rgb 0 0 0 0", 1, true).unwrap())[0] > 0.0);
        // the rim is the end: pushing on stays inside what Final Cut takes
        let mut colour = "rgb 0 0 0 0".to_string();
        for _ in 0..10 {
            colour = colour_pushed(&colour, MAX_STEP, true).unwrap();
        }
        assert!(read(&colour)[..3].iter().all(|c| (0.0..=1.0).contains(c)), "{colour}");
        // what Final Cut made of a colour is the same place on the wheel: a step right and
        // a step left is that colour again
        let same = read(&colour_pushed(&colour_pushed("rgb 0.2 0 0.1 0", 1, false).unwrap(), -1, false).unwrap());
        assert!((same[0] - 0.2).abs() < 1e-4 && (same[2] - 0.1).abs() < 1e-4 && same[1] == 0.0);
        for bad in ["", "rgb 0 0 0", "rgb x 0 0 0", "rgb NaN 0 0 0"] {
            assert_eq!(colour_pushed(bad, 1, false), None, "{bad:?}");
        }
        // the rim's colours follow the same wheel: red where up-and-a-little-left is
        let red = rim_colour(PRIMARIES[0]);
        assert!(red[0] > red[1] && red[0] > red[2]);
    }

    #[test]
    fn the_originals_colour_commands_become_turns_and_resets() {
        let turn = |raw: &str, d| from_original(raw, Some(d));
        assert_eq!(turn("$FinalCutPro___Temperature", 1), Some(Action::FinalCut { control: "temperature".into(), step: 1 }));
        assert_eq!(turn("$FinalCutPro___MasterSaturation", -3), Some(Action::FinalCut { control: "global_saturation".into(), step: -1 }));
        assert_eq!(turn("$FinalCutPro___HighlightsColorWheelB", 1), Some(Action::FinalCut { control: "highlights_blue".into(), step: 1 }));
        assert_eq!(from_original("$FinalCutPro___ResetShadowsBrightness", None), Some(Action::FinalCut { control: "shadows_brightness".into(), step: 0 }));
        // every control the original names is one CTnext has
        for wheel in ["Master", "Shadows", "Midtones", "Highlights"] {
            for what in ["Saturation", "Brightness", "ColorWheelR", "ColorWheelG", "ColorWheelB"] {
                let raw = format!("$FinalCutPro___{wheel}{what}");
                let Some(Action::FinalCut { control, .. }) = from_original(&raw, Some(1)) else { panic!("{wheel}{what}") };
                assert!(place(&control).is_some(), "{control}");
            }
        }
        // adding a correction is a press, not a turn
        assert_eq!(from_original("$FinalCutPro___Shortcuts___AddColorWheelsEffect", None), Some(Action::FinalCut { control: "add_wheels".into(), step: 0 }));
        assert_eq!(turn("$FinalCutPro___Shortcuts___AddColorWheelsEffect", 1), None);
        assert_eq!(turn("$FinalCutPro___Contrast", -1), Some(Action::FinalCut { control: "adj_contrast".into(), step: -1 }));
        assert_eq!(from_original("$FinalCutPro___ResetContrast", None), Some(Action::FinalCut { control: "adj_contrast".into(), step: 0 }));
        // not a colour control, a turn of a reset, a press of a turn, another plug-in
        assert_eq!(turn("$FinalCutPro___Sharpness", 1), None);
        assert_eq!(turn("$FinalCutPro___ResetTint", 1), None);
        assert_eq!(from_original("$FinalCutPro___Tint", None), None);
        assert_eq!(turn("$Editor___Tint", 1), None);
        assert_eq!(turn("$FinalCutPro___MasterColorWheelX", 1), None);
    }
}
