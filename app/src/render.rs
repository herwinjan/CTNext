//! Draws the pictures shown on the console's screens (and in the preview).

use crate::font::Face;
use crate::icons::{self, Rgba};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// How a touch key or block looks: its style and accent, and a plug-in's value and
/// on/off for the accents that show them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub style: crate::config::KeyStyle,
    pub accent: crate::config::Accent,
    pub level: Option<f32>,
    pub on: Option<bool>,
}

/// How light a colour looks (0 black – 1 white).
pub fn luminance(c: [u8; 3]) -> f32 {
    (0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32) / 255.0
}

#[derive(Clone)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

impl Canvas {
    /// A part of this picture: `w` × `h` from (x, y).
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Canvas {
        let mut out = Canvas::new(w, h, [0, 0, 0]);
        for row in 0..h.min(self.h.saturating_sub(y)) {
            let n = w.min(self.w.saturating_sub(x));
            let from = ((y + row) * self.w + x) * 4;
            out.rgba[row * w * 4..row * w * 4 + n * 4].copy_from_slice(&self.rgba[from..from + n * 4]);
        }
        out
    }

    /// Copies another picture onto this one at (x, y).
    pub fn blit(&mut self, other: &Canvas, x: usize, y: usize) {
        for row in 0..other.h {
            let ty = y + row;
            if ty >= self.h {
                break;
            }
            let w = other.w.min(self.w.saturating_sub(x));
            let src = &other.rgba[row * other.w * 4..row * other.w * 4 + w * 4];
            let at = (ty * self.w + x) * 4;
            self.rgba[at..at + w * 4].copy_from_slice(src);
        }
    }

    pub fn new(w: usize, h: usize, bg: [u8; 3]) -> Canvas {
        let mut rgba = Vec::with_capacity(w * h * 4);
        for _ in 0..w * h {
            rgba.extend_from_slice(&[bg[0], bg[1], bg[2], 255]);
        }
        Canvas { w, h, rgba }
    }

    fn blend(&mut self, x: i32, y: i32, c: [u8; 3], a: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || a <= 0.0 {
            return;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        let a = a.min(1.0);
        for k in 0..3 {
            let d = self.rgba[i + k] as f32;
            self.rgba[i + k] = (d + (c[k] as f32 - d) * a).round() as u8;
        }
    }

    /// Rounded rectangle with soft edges.
    pub fn rounded_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, c: [u8; 3]) {
        // a very small one (a bar at 1%): corners no rounder than it is wide or high
        if !(x1 > x0 && y1 > y0) {
            return;
        }
        let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        for y in y0.floor() as i32..y1.ceil() as i32 {
            for x in x0.floor() as i32..x1.ceil() as i32 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let cx = px.clamp(x0 + r, x1 - r);
                let cy = py.clamp(y0 + r, y1 - r);
                let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r;
                let edge_x = (px - x0).min(x1 - px) + 0.5;
                let edge_y = (py - y0).min(y1 - py) + 0.5;
                // square corners: only the edges soften (the distance above is 0 all over
                // the inside then, which would paint everything at half strength)
                let corner = if r < 0.5 { 1.0 } else { (0.5 - d).clamp(0.0, 1.0) };
                let a = corner * edge_x.clamp(0.0, 1.0) * edge_y.clamp(0.0, 1.0);
                self.blend(x, y, c, a);
            }
        }
    }

    /// A ring of rainbow colours, like a colour wheel.
    /// A ring in one colour.
    pub fn ring(&mut self, cx: f32, cy: f32, r_in: f32, r_out: f32, color: [u8; 3]) {
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let a = (d - r_in + 0.5).clamp(0.0, 1.0) * (r_out - d + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.blend(x, y, color, a);
                }
            }
        }
    }

    /// A line with round ends.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: [u8; 3]) {
        let r = width / 2.0;
        let (minx, maxx) = ((x0.min(x1) - r - 1.0).max(0.0) as i32, (x0.max(x1) + r + 1.0).min(self.w as f32) as i32);
        let (miny, maxy) = ((y0.min(y1) - r - 1.0).max(0.0) as i32, (y0.max(y1) + r + 1.0).min(self.h as f32) as i32);
        let (vx, vy) = (x1 - x0, y1 - y0);
        let len2 = (vx * vx + vy * vy).max(1e-6);
        for y in miny..maxy {
            for x in minx..maxx {
                let (px, py) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
                let t = ((px * vx + py * vy) / len2).clamp(0.0, 1.0);
                let d = ((px - t * vx).powi(2) + (py - t * vy).powi(2)).sqrt();
                let a = (r - d + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.blend(x, y, color, a);
                }
            }
        }
    }

    /// The moon at `phase` (0 new, 0.5 full), lit from the right while waxing.
    pub fn moon(&mut self, cx: f32, cy: f32, r: f32, phase: f64) {
        let k = (phase * std::f64::consts::TAU).cos() as f32;
        let (dark, lit) = ([45, 45, 55], [240, 232, 200]);
        let (x0, x1) = ((cx - r - 1.0).max(0.0) as i32, (cx + r + 1.0).min(self.w as f32) as i32);
        let (y0, y1) = ((cy - r - 1.0).max(0.0) as i32, (cy + r + 1.0).min(self.h as f32) as i32);
        for y in y0..y1 {
            for x in x0..x1 {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let d = (dx * dx + dy * dy).sqrt();
                let a = (r - d + 0.5).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let (nx, ny) = (dx / r, (dy / r).clamp(-1.0, 1.0));
                let edge = (1.0 - ny * ny).max(0.0).sqrt();
                // soft terminator, one pixel wide
                let soft = 1.0 / r;
                let light = if phase < 0.5 { (nx - k * edge) / soft } else { (-k * edge - nx) / soft };
                let l = (light + 0.5).clamp(0.0, 1.0);
                let c = [0, 1, 2].map(|i| (dark[i] as f32 + (lit[i] as f32 - dark[i] as f32) * l) as u8);
                self.blend(x, y, c, a);
            }
        }
    }

    /// A filled circle.
    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, color: [u8; 3]) {
        let (x0, x1) = ((cx - r - 1.0).max(0.0) as i32, (cx + r + 1.0).min(self.w as f32) as i32);
        let (y0, y1) = ((cy - r - 1.0).max(0.0) as i32, (cy + r + 1.0).min(self.h as f32) as i32);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let a = (r - d + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.blend(x, y, color, a);
                }
            }
        }
    }

    pub fn rainbow_ring(&mut self, cx: f32, cy: f32, r_in: f32, r_out: f32, rotation: f32) {
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                let a = (d - r_in + 0.5).clamp(0.0, 1.0) * (r_out - d + 0.5).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let hue = (dy.atan2(dx) / std::f32::consts::TAU + 1.0 + rotation).fract();
                self.blend(x, y, hsv(hue, 0.85, 1.0), a);
            }
        }
    }

    /// Draws a picture scaled into a box (smooth). With `tint`, only the
    /// picture's shape is used and filled with that colour.
    pub fn image(&mut self, img: &Rgba, x0: f32, y0: f32, w: f32, h: f32, tint: Option<[u8; 3]>) {
        if img.w == 0 || img.h == 0 {
            return;
        }
        let k = (w / img.w as f32).min(h / img.h as f32);
        let (dw, dh) = (img.w as f32 * k, img.h as f32 * k);
        let (ox, oy) = (x0 + (w - dw) / 2.0, y0 + (h - dh) / 2.0);
        let sample = |sx: f32, sy: f32| -> [f32; 4] {
            let fx = (sx - 0.5).clamp(0.0, img.w as f32 - 1.0);
            let fy = (sy - 0.5).clamp(0.0, img.h as f32 - 1.0);
            let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
            let (x1, y1) = ((x0 + 1).min(img.w - 1), (y0 + 1).min(img.h - 1));
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            let p = |x: usize, y: usize, c: usize| img.px[(y * img.w + x) * 4 + c] as f32;
            let mut out = [0.0; 4];
            for (c, o) in out.iter_mut().enumerate() {
                // weight colour by alpha so transparent edges don't darken
                let a = |x, y| p(x, y, 3) / 255.0;
                let v = |x, y| if c == 3 { p(x, y, 3) } else { p(x, y, c) * a(x, y) };
                let top = v(x0, y0) * (1.0 - tx) + v(x1, y0) * tx;
                let bot = v(x0, y1) * (1.0 - tx) + v(x1, y1) * tx;
                *o = top * (1.0 - ty) + bot * ty;
            }
            out
        };
        // average 2x2 samples per pixel when shrinking a lot
        let ss = if k < 0.6 { 2 } else { 1 };
        for py in oy.floor() as i32..(oy + dh).ceil() as i32 {
            for px in ox.floor() as i32..(ox + dw).ceil() as i32 {
                let mut acc = [0.0f32; 4];
                for sy in 0..ss {
                    for sx in 0..ss {
                        let fx = (px as f32 + (sx as f32 + 0.5) / ss as f32 - ox) / k;
                        let fy = (py as f32 + (sy as f32 + 0.5) / ss as f32 - oy) / k;
                        if fx < 0.0 || fy < 0.0 || fx > img.w as f32 || fy > img.h as f32 {
                            continue;
                        }
                        let s = sample(fx, fy);
                        for c in 0..4 {
                            acc[c] += s[c];
                        }
                    }
                }
                let n = (ss * ss) as f32;
                let a = acc[3] / n / 255.0;
                if a <= 0.003 {
                    continue;
                }
                let col = match tint {
                    Some(t) => t,
                    None => [(acc[0] / n / a).min(255.0) as u8, (acc[1] / n / a).min(255.0) as u8, (acc[2] / n / a).min(255.0) as u8],
                };
                self.blend(px, py, col, a);
            }
        }
    }
}

/// A channel this dark or darker is the black of a picture's ground.
const GROUND_DARK: u8 = 24;

/// A picture drawn on a black ground, with that ground taken out: how light a pixel is
/// becomes how much of it is seen, so what is drawn keeps its colour and its soft edges.
/// None when the picture has no black ground: one with see-through parts, or one whose
/// outer edge is not (nearly) all black, such as a photo.
pub fn without_black_ground(img: &Rgba) -> Option<Rgba> {
    let (w, h) = (img.w, img.h);
    if w < 3 || h < 3 || img.px.len() != w * h * 4 {
        return None;
    }
    let at = |x: usize, y: usize| &img.px[(y * w + x) * 4..(y * w + x) * 4 + 4];
    if img.px.as_chunks::<4>().0.iter().any(|p| p[3] < 250) {
        return None;
    }
    let edge = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((1..h - 1).flat_map(|y| [(0, y), (w - 1, y)]));
    let (mut all, mut dark) = (0usize, 0usize);
    for (x, y) in edge {
        all += 1;
        dark += usize::from(at(x, y)[..3].iter().all(|c| *c <= GROUND_DARK));
    }
    // (a mark may touch the edge here and there)
    if dark * 20 < all * 19 {
        return None;
    }
    let mut px = Vec::with_capacity(img.px.len());
    for p in img.px.as_chunks::<4>().0 {
        let light = p[..3].iter().copied().max().unwrap_or(0);
        if light <= GROUND_DARK {
            px.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            // as light as it can be at this strength: laid over black it is the pixel it was
            let up = |c: u8| (u32::from(c) * 255 / u32::from(light)).min(255) as u8;
            px.extend_from_slice(&[up(p[0]), up(p[1]), up(p[2]), light]);
        }
    }
    Some(Rgba { w, h, px })
}

pub fn hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match (i as i32).rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
}

/// The grey a black key's style and accent are drawn in.
pub const NEUTRAL: [u8; 3] = [128, 128, 136];

/// The colour a style or accent is drawn in: a black key's in grey.
fn seen_color(c: [u8; 3]) -> [u8; 3] {
    if c == [0, 0, 0] { NEUTRAL } else { c }
}

pub fn darken(c: [u8; 3], f: f32) -> [u8; 3] {
    [(c[0] as f32 * f) as u8, (c[1] as f32 * f) as u8, (c[2] as f32 * f) as u8]
}

pub struct Renderer {
    /// None only when no font could be read at all: keys are then drawn without text.
    font: Option<Face>,
    icons: RefCell<HashMap<String, Option<Arc<Rgba>>>>,
    /// How the ring around the wheel's screen looks (see `Ring`).
    ring: std::cell::Cell<Ring>,
    /// Keys without a picture get a tile with two letters (setting "lettertegels").
    tiles: std::cell::Cell<bool>,
    /// The key's own letters for its tile (empty: from its name), see `set_letters`.
    letters: RefCell<String>,
}

/// How bad a meter's value is (0 fine, 1 watch it, 2 bad): what the reading says, else
/// by how full it is (`high_is_bad`) or how empty (a battery).
pub fn severity_of(m: &crate::meters::Reading, high_is_bad: bool) -> u8 {
    if let Some(s) = m.severity {
        return s;
    }
    let level = if high_is_bad { m.fraction } else { 1.0 - m.fraction };
    if level > 0.9 {
        2
    } else if level > 0.7 {
        1
    } else {
        0
    }
}

/// Green, orange or red by `severity` (0 fine, 1 watch it, 2 bad).
fn severity_color(severity: u8) -> [u8; 3] {
    match severity {
        0 => [70, 200, 110],
        1 => [240, 160, 40],
        _ => [235, 70, 60],
    }
}

/// What a graph key shows besides its graph: a meter's bar under it (the memory's
/// pressure), and where the Mac's power comes from beside its name.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GraphExtra {
    /// (how full, severity) for a thin bar under the graph.
    pub bar: Option<(f32, u8)>,
    pub power: Option<Power>,
}

/// Where the Mac's power comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Power {
    Charging,
    /// On the adapter, not charging.
    Plugged,
    OnBattery,
}

/// A meter's bar across a key at height `y`: green, orange or red by `severity`.
fn meter_bar(c: &mut Canvas, y: f32, fraction: f32, severity: u8) {
    let color = severity_color(severity);
    c.rounded_rect(10.0, y, 80.0, y + 7.0, 3.5, [60, 60, 66]);
    c.rounded_rect(10.0, y, 10.0 + 70.0 * fraction.clamp(0.0, 1.0), y + 7.0, 3.5, color);
}

/// A key's own letters as its tile shows them: in capitals, at most three, no spaces.
pub fn tile_letters(own: &str) -> String {
    own.chars().filter(|c| !c.is_whitespace() && !c.is_control()).take(3).collect::<String>().to_uppercase()
}

/// Two letters for a key without a picture: the first letters of the first two
/// words ("Nieuw tabblad" → NT), else the first two of the word ("Spotlight" → SP).
/// A slash, dash, & or + parts words too ("Schwarz/Weiß" → SW, issue #7).
pub fn initials(label: &str) -> String {
    let words: Vec<&str> =
        label.split(|c: char| c.is_whitespace() || "/-&+".contains(c)).filter(|w| w.chars().next().is_some_and(char::is_alphanumeric)).collect();
    let s: String = match words.as_slice() {
        [] => String::new(),
        [one] => one.chars().filter(|c| c.is_alphanumeric()).take(2).collect(),
        [a, b, ..] => a.chars().take(1).chain(b.chars().take(1)).collect(),
    };
    s.to_uppercase()
}

/// The ring around the round screen in the big wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ring {
    Rainbow,
    /// One colour (the page's), with a dot that turns with the wheel.
    Color([u8; 3]),
    /// A thin grey line with a dot.
    Thin,
    None,
}

impl Ring {
    /// The setting's number (0 rainbow, 1 page colour, 2 thin, 3 none) with the page colour.
    pub fn from_setting(n: u8, page_color: [u8; 3]) -> Ring {
        match n {
            1 => Ring::Color(page_color),
            2 => Ring::Thin,
            3 => Ring::None,
            _ => Ring::Rainbow,
        }
    }
}

/// What a screen shows for a plug-in with a problem. (Not "⚠": the console's font has
/// no such sign, and it came out as an empty box.)
pub const PROBLEM: &str = "(!)";

impl Renderer {
    pub fn new() -> Renderer {
        let candidates = [
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ];
        for p in candidates {
            if let Ok(bytes) = std::fs::read(p)
                && let Some(font) = Face::new(bytes)
            {
                return Renderer {
                    font: Some(font),
                    icons: RefCell::new(HashMap::new()),
                    ring: std::cell::Cell::new(Ring::Rainbow),
                    tiles: std::cell::Cell::new(false),
                    letters: RefCell::new(String::new()),
                };
            }
        }
        // egui's own fonts, which are always built in
        let defs = eframe::egui::FontDefinitions::default();
        let font = defs.font_data.get("Ubuntu-Light").into_iter().chain(defs.font_data.values()).find_map(|d| Face::new((*d.font).as_ref().to_vec()));
        Renderer {
            font,
            icons: RefCell::new(HashMap::new()),
            ring: std::cell::Cell::new(Ring::Rainbow),
            tiles: std::cell::Cell::new(false),
            letters: RefCell::new(String::new()),
        }
    }

    fn line_width(&self, size: f32, text: &str) -> f32 {
        let Some(f) = self.font.as_ref().and_then(|font| font.sized(size)) else { return 0.0 };
        let mut w = 0.0;
        let mut prev = None;
        for ch in text.chars() {
            let id = f.glyph_id(ch);
            if let Some(p) = prev {
                w += f.kern(p, id);
            }
            w += f.h_advance(id);
            prev = Some(id);
        }
        w
    }

    /// Breaks text into lines no wider than `max_w`.
    /// With `split`, a word wider than a line is broken over several lines.
    fn wrap(&self, size: f32, text: &str, max_w: f32, split: bool) -> Vec<String> {
        let mut lines = Vec::new();
        for para in text.split('\n') {
            let mut cur = String::new();
            let mut words: Vec<String> = Vec::new();
            for word in para.split_whitespace() {
                if !split || self.line_width(size, word) <= max_w {
                    words.push(word.to_string());
                    continue;
                }
                // A word with a slash or a dash in it breaks there first ("Play/" and
                // "Pause", not "Play/Pau-" and "se"); only a part that is still too
                // wide is broken inside, with a dash.
                let mut parts: Vec<String> = Vec::new();
                let mut part = String::new();
                for ch in word.chars() {
                    part.push(ch);
                    if ch == '/' || ch == '-' {
                        parts.push(std::mem::take(&mut part));
                    }
                }
                if !part.is_empty() {
                    parts.push(part);
                }
                for part in parts {
                    if self.line_width(size, &part) <= max_w {
                        words.push(part);
                        continue;
                    }
                    let mut piece = String::new();
                    for ch in part.chars() {
                        let trial = format!("{piece}{ch}-");
                        if !piece.is_empty() && self.line_width(size, &trial) > max_w {
                            words.push(format!("{piece}-"));
                            piece.clear();
                        }
                        piece.push(ch);
                    }
                    words.push(piece);
                }
            }
            for word in words.iter().map(String::as_str) {
                let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
                if self.line_width(size, &trial) <= max_w || cur.is_empty() {
                    cur = trial;
                } else {
                    lines.push(std::mem::take(&mut cur));
                    cur = word.to_string();
                }
            }
            lines.push(cur);
        }
        lines
    }

    /// Draws text centred in a box, shrinking it until it fits.
    #[allow(clippy::too_many_arguments)]
    pub fn text_in_box(&self, c: &mut Canvas, text: &str, x0: f32, y0: f32, w: f32, h: f32, size: f32, color: [u8; 3]) {
        if text.trim().is_empty() {
            return;
        }
        // shrink to keep words whole; below a readable size, break long words instead
        let readable = (size * 0.6).max(10.0);
        let mut size = size;
        let lines = loop {
            let split = size <= readable;
            let lines = self.wrap(size, text, w, split);
            let widest = lines.iter().map(|l| self.line_width(size, l)).fold(0.0, f32::max);
            let total_h = lines.len() as f32 * size * 1.1;
            if (widest <= w && total_h <= h) || size <= 9.0 {
                break lines;
            }
            size -= 1.0;
        };
        let Some(f) = self.font.as_ref().and_then(|font| font.sized(size)) else { return };
        let line_h = size * 1.1;
        let total_h = lines.len() as f32 * line_h;
        let mut y = y0 + (h - total_h) / 2.0 + f.ascent() + (line_h - (f.ascent() - f.descent())) / 2.0;
        for line in lines {
            let lw = self.line_width(size, &line);
            let mut x = x0 + (w - lw) / 2.0;
            let mut prev = None;
            for ch in line.chars() {
                let id = f.glyph_id(ch);
                if let Some(p) = prev {
                    x += f.kern(p, id);
                }
                f.draw(id, x, y, |px, py, cover| c.blend(px, py, color, cover));
                x += f.h_advance(id);
                prev = Some(id);
            }
            y += line_h;
        }
    }

    /// Hint lines, centred, at one readable size: a line that doesn't fit whole is
    /// left out (better nothing than text too small to read).
    #[allow(clippy::too_many_arguments)]
    pub fn lines_in_box(&self, c: &mut Canvas, text: &str, x0: f32, y0: f32, w: f32, h: f32, size: f32, color: [u8; 3]) {
        let line_h = size * 1.2;
        let max_lines = (h / line_h).floor() as usize;
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty() && self.line_width(size, l) <= w).take(max_lines).collect();
        let mut y = y0 + (h - line_h * lines.len() as f32) / 2.0;
        for l in lines {
            self.text_in_box(c, l, x0 - 20.0, y, w + 40.0, line_h, size, color);
            y += line_h;
        }
    }

    /// The picture for a key that has a colour: one drawn on a black ground (as the
    /// pictures of an original profile are) without that ground, so the key's colour
    /// shows around what is drawn instead of a black box. Any other picture as it is.
    fn icon_on_colour(&self, path: &str) -> Option<Arc<Rgba>> {
        let pic = self.icon(path)?;
        let cut = format!("{path}\0no ground");
        if let Some(known) = self.icons.borrow().get(&cut) {
            return known.clone().or(Some(pic));
        }
        let made = without_black_ground(&pic).map(Arc::new);
        self.icons.borrow_mut().insert(cut, made.clone());
        made.or(Some(pic))
    }

    /// A picture from disk, loaded once.
    pub fn icon(&self, path: &str) -> Option<Arc<Rgba>> {
        if path.is_empty() {
            return None;
        }
        self.icons.borrow_mut().entry(path.to_string()).or_insert_with(|| icons::load(path).map(Arc::new)).clone()
    }

    pub fn set_ring(&self, ring: Ring) {
        self.ring.set(ring);
    }

    pub fn set_tiles(&self, on: bool) {
        self.tiles.set(on);
    }

    /// The letters the next key drawn chose itself for its tile ("" for its name's).
    pub fn set_letters(&self, letters: &str) {
        *self.letters.borrow_mut() = letters.to_string();
    }

    /// The ring around the wheel's screen, as set with `set_ring`.
    fn draw_ring(&self, c: &mut Canvas, rotation: f32) {
        let dot = |c: &mut Canvas, color: [u8; 3]| {
            let a = rotation * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            c.disc(120.0 + 98.0 * a.cos(), 120.0 + 98.0 * a.sin(), 6.0, color);
        };
        match self.ring.get() {
            Ring::Rainbow => c.rainbow_ring(120.0, 120.0, 92.0, 104.0, rotation),
            Ring::Color(color) => {
                c.ring(120.0, 120.0, 94.0, 102.0, darken(color, 0.55));
                dot(c, color);
            }
            Ring::Thin => {
                c.ring(120.0, 120.0, 97.0, 99.0, [80, 80, 90]);
                dot(c, [200, 200, 210]);
            }
            Ring::None => {}
        }
    }

    /// Short marks just outside the wheel's ring, at these turns (see `draw_ring`): the
    /// ends and the 0 of the Lightroom slider the dot shows.
    pub fn ring_marks(&self, c: &mut Canvas, turns: &[f32]) {
        if matches!(self.ring.get(), Ring::None) {
            return;
        }
        for t in turns {
            let a = t * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let (dx, dy) = (a.cos(), a.sin());
            c.line(120.0 + 106.0 * dx, 120.0 + 106.0 * dy, 120.0 + 116.0 * dx, 120.0 + 116.0 * dy, 2.5, [210, 210, 220]);
        }
    }

    /// One 90x90 touch key, optionally with a picture.
    pub fn key(&self, label: &str, color: [u8; 3], pressed: bool, icon: &str, tint: bool) -> Canvas {
        self.key_styled(label, color, pressed, icon, tint, &Look::default())
    }

    /// The face of a key or block: its style's background, and an accent that goes under
    /// what is on it (a border, a glow). Gives the colour for its text and icons.
    fn face(&self, c: &mut Canvas, look: &Look, color: [u8; 3], pressed: bool) -> [u8; 3] {
        use crate::config::{Accent, KeyStyle};
        let (w, h) = (c.w as f32, c.h as f32);
        let white = [245, 245, 245];
        // Dark keeps the colour as it is (a black key stays black); the other styles and
        // the accents show a black key in grey (black on black would show nothing)
        let dark = color;
        let color = seen_color(color);
        let bg = match look.style {
            KeyStyle::Dark | KeyStyle::IconOnly => {
                let color = dark;
                if pressed { darken(color, 0.65) } else { darken(color, 0.22) }
            }
            KeyStyle::Filled => {
                if pressed {
                    darken(color, 0.7)
                } else {
                    color
                }
            }
            KeyStyle::Outlined | KeyStyle::Minimal => {
                if pressed {
                    darken(color, 0.3)
                } else {
                    [12, 12, 14]
                }
            }
        };
        if look.style == KeyStyle::Outlined || look.accent == Accent::Border {
            // on a filled key a border in the same colour wouldn't show
            let edge = if look.style == KeyStyle::Filled { darken(color, 0.55) } else { color };
            c.rounded_rect(4.0, 4.0, w - 4.0, h - 4.0, 10.0, edge);
            c.rounded_rect(7.0, 7.0, w - 7.0, h - 7.0, 7.5, bg);
        } else {
            c.rounded_rect(4.0, 4.0, w - 4.0, h - 4.0, 9.0, bg);
        }
        if look.accent == Accent::Glow {
            // its colour rising from the bottom
            let top = h * 0.45;
            for y in top as i32..(h - 4.0) as i32 {
                let a = 0.6 * (y as f32 - top) / (h - 4.0 - top);
                for x in 6..(w - 6.0) as i32 {
                    c.blend(x, y, color, a);
                }
            }
        }
        match look.style {
            KeyStyle::Filled if luminance(color) > 0.62 => [22, 22, 24],
            KeyStyle::Minimal => {
                if luminance(color) < 0.25 {
                    white
                } else {
                    color
                }
            }
            _ => white,
        }
    }

    /// What goes over a key or block's content: a line at the bottom, a value, on/off.
    fn accent(&self, c: &mut Canvas, look: &Look, color: [u8; 3]) {
        use crate::config::{Accent, KeyStyle};
        let color = seen_color(color);
        let (w, h) = (c.w as f32, c.h as f32);
        let line = if look.style == KeyStyle::Filled { darken(color, 0.55) } else { color };
        match look.accent {
            Accent::Stripe => c.rounded_rect(4.0, h - 11.0, w - 4.0, h - 4.0, 3.0, line),
            Accent::Value => {
                if let Some(level) = look.level {
                    self.level_bar(c, level, color);
                }
            }
            Accent::OnOff => {
                let lit = if look.on == Some(true) { line } else { darken(color, 0.3) };
                c.rounded_rect(4.0, h - 11.0, w - 4.0, h - 4.0, 3.0, lit);
            }
            _ => {}
        }
    }

    /// One 90x90 touch key in its style, with its accent.
    pub fn key_styled(&self, label: &str, color: [u8; 3], pressed: bool, icon: &str, tint: bool, look: &Look) -> Canvas {
        use crate::config::KeyStyle;
        let mut c = Canvas::new(90, 90, [0, 0, 0]);
        // (a symbol is drawn in one colour and has no ground; on a black key a black
        // ground is not seen)
        let pic = if tint || color == [0, 0, 0] { self.icon(icon) } else { self.icon_on_colour(icon) };
        if label.is_empty() && color == [0, 0, 0] && pic.is_none() {
            return c;
        }
        // "Icon only" with a picture whose black ground made way: the key in its full
        // colour, as the picture's owner sees it in the original (the deep shade of
        // "Icon only" reads as a dimmed key under a picture that fills it)
        let cut = !tint && color != [0, 0, 0] && self.icons.borrow().get(&format!("{icon}\0no ground")).is_some_and(|p| p.is_some());
        let filled = Look { style: KeyStyle::Filled, ..*look };
        let ink = self.face(&mut c, if cut && look.style == KeyStyle::IconOnly { &filled } else { look }, color, pressed);
        let white = ink;
        // a symbol (drawn in one colour) takes the text's colour
        let tint = (tint || look.style == KeyStyle::Minimal).then_some(ink);
        match pic {
            // "Icon only" with a picture of your own (not a symbol drawn in one colour):
            // the picture is the key, nearly to its edges. A picture taken over from an
            // original profile has the key's name drawn in it, too small to read at
            // the size of a symbol.
            Some(p) if look.style == KeyStyle::IconOnly && tint.is_none() => c.image(&p, 5.0, 5.0, 80.0, 80.0, None),
            Some(p) if label.is_empty() || look.style == KeyStyle::IconOnly => c.image(&p, 14.0, 10.0, 62.0, 62.0, tint),
            Some(p) => {
                c.image(&p, 23.0, 9.0, 44.0, 44.0, tint);
                self.text_in_box(&mut c, label, 7.0, 54.0, 76.0, 24.0, 14.0, white);
            }
            None => {
                // its own letters (up to three): a tile also with the tiles switched off,
                // since you asked for it on this key
                let own = tile_letters(&self.letters.borrow());
                let letters = if own.is_empty() { initials(label) } else { own.clone() };
                // a tile only helps when the name is longer than its letters
                if !own.is_empty() || (self.tiles.get() && letters.chars().count() == 2 && label.chars().count() > 3) {
                    c.rounded_rect(26.0, 11.0, 64.0, 49.0, 8.0, darken(color, 0.6));
                    self.text_in_box(&mut c, &letters, 26.0, 11.0, 38.0, 38.0, 19.0, white);
                    self.text_in_box(&mut c, label, 7.0, 52.0, 76.0, 26.0, 14.0, white);
                } else if !label.is_empty() {
                    // a little larger than a name under a picture (14), not so large that
                    // one word reaches the key's edges
                    self.text_in_box(&mut c, label, 10.0, 8.0, 70.0, 68.0, 16.0, white);
                }
            }
        }
        self.accent(&mut c, look, color);
        c
    }

    /// A touch key with a plug-in's value (a temperature, a meter) in `kind` (Large,
    /// ValueOnly or IconValue; Even is `key_styled` with the two under each other): the
    /// value large, the name small and dimmer above it, or the picture small above it.
    #[allow(clippy::too_many_arguments)]
    pub fn key_value(
        &self,
        kind: crate::config::ValueLook,
        label: &str,
        value: &str,
        color: [u8; 3],
        pressed: bool,
        icon: &str,
        tint: bool,
        look: &Look,
    ) -> Canvas {
        self.value_face(90, 90, kind, label, value, color, pressed, icon, tint, look)
    }

    /// The same over `cols` × `rows` keys, spread over them as a block is.
    #[allow(clippy::too_many_arguments)]
    pub fn block_value(
        &self,
        cols: usize,
        rows: usize,
        kind: crate::config::ValueLook,
        label: &str,
        value: &str,
        color: [u8; 3],
        pressed: bool,
        icon: &str,
        tint: bool,
        look: &Look,
    ) -> Canvas {
        let (cols, rows) = (cols.clamp(1, 4), rows.clamp(1, 3));
        let c = self.value_face(cols * FACE + 2 * EDGE, rows * FACE + 2 * EDGE, kind, label, value, color, pressed, icon, tint, look);
        spread(&c, cols, rows)
    }

    /// `key_value` drawn `w` × `h` (a single key is 90 × 90; the rest grows with it).
    #[allow(clippy::too_many_arguments)]
    fn value_face(
        &self,
        w: usize,
        h: usize,
        kind: crate::config::ValueLook,
        label: &str,
        value: &str,
        color: [u8; 3],
        pressed: bool,
        icon: &str,
        tint: bool,
        look: &Look,
    ) -> Canvas {
        use crate::config::{KeyStyle, ValueLook};
        let mut c = Canvas::new(w, h, [0, 0, 0]);
        let (sx, sy) = (w as f32 / 90.0, h as f32 / 90.0);
        let k = sx.min(sy);
        let ink = self.face(&mut c, look, color, pressed);
        // (a bar or line along the bottom takes the lowest part)
        let bottom = h as f32 - if look.level.is_some() || look.accent != crate::config::Accent::None { 14.0 } else { 8.0 };
        let pic = if kind == ValueLook::IconValue { self.icon(icon) } else { None };
        let top = match (kind, pic) {
            (ValueLook::IconValue, Some(p)) => {
                let tint = (tint || look.style == KeyStyle::Minimal).then_some(ink);
                let side = 30.0 * k;
                c.image(&p, (w as f32 - side) / 2.0, 9.0 * sy, side, side, tint);
                9.0 * sy + side + 1.0
            }
            (ValueLook::ValueOnly, _) => 8.0,
            _ if label.trim().is_empty() => 8.0,
            _ => {
                // the name dimmer, so the value stands out
                let dim = darken(ink, 0.78);
                let name = label.replace('\n', " ");
                self.text_in_box(&mut c, &name, 6.0, 7.0, w as f32 - 12.0, 28.0 * k, 12.0 * k, dim);
                7.0 + 29.0 * k
            }
        };
        // on one line, smaller if need be: a number broken in two ("84.86.210.2-35") is
        // misread; only a value that doesn't fit even small goes over lines
        let room = w as f32 - 10.0;
        let most = (26.0 * k) as i32;
        let one_line = (10..=most.max(10)).rev().map(|s| s as f32).find(|s| !value.contains('\n') && self.line_width(*s, value) <= room);
        self.text_in_box(&mut c, value, 5.0, top, room, bottom - top, one_line.unwrap_or(26.0 * k), ink);
        self.accent(&mut c, look, color);
        c
    }

    /// A touch key with a plug-in's value and a small graph of its last values: the name
    /// small on top, the value under it, the graph along the bottom. `points`: the values
    /// over the time shown in columns, oldest first, None where nothing is known yet (see
    /// `history::Series::columns`); `warn`: the limits past which the line is red.
    #[allow(clippy::too_many_arguments)]
    pub fn key_graph(
        &self,
        label: &str,
        value: &str,
        points: &[Option<f64>],
        warn: crate::config::Warn,
        extra: GraphExtra,
        color: [u8; 3],
        pressed: bool,
        look: &Look,
    ) -> Canvas {
        self.graph_face(90, 90, label, value, points, warn, extra, color, pressed, look)
    }

    /// The same over `cols` × `rows` keys, spread over them as a block is.
    #[allow(clippy::too_many_arguments)]
    pub fn block_graph(
        &self,
        cols: usize,
        rows: usize,
        label: &str,
        value: &str,
        points: &[Option<f64>],
        warn: crate::config::Warn,
        extra: GraphExtra,
        color: [u8; 3],
        pressed: bool,
        look: &Look,
    ) -> Canvas {
        let (cols, rows) = (cols.clamp(1, 4), rows.clamp(1, 3));
        let c = self.graph_face(cols * FACE + 2 * EDGE, rows * FACE + 2 * EDGE, label, value, points, warn, extra, color, pressed, look);
        spread(&c, cols, rows)
    }

    /// How many columns the graph of a block `cols` keys wide has (one per pixel of its
    /// line; 74 on a single key).
    pub fn graph_columns(cols: usize) -> usize {
        cols.clamp(1, 4) * FACE + 2 * EDGE - 16
    }

    /// `key_graph` drawn `w` × `h` (a single key is 90 × 90; the rest grows with it).
    #[allow(clippy::too_many_arguments)]
    fn graph_face(
        &self,
        w: usize,
        h: usize,
        label: &str,
        value: &str,
        points: &[Option<f64>],
        warn: crate::config::Warn,
        extra: GraphExtra,
        color: [u8; 3],
        pressed: bool,
        look: &Look,
    ) -> Canvas {
        let mut c = Canvas::new(w, h, [0, 0, 0]);
        let (wf, hf) = (w as f32, h as f32);
        let k = (wf / 90.0).min(hf / 90.0);
        let ink = self.face(&mut c, look, color, pressed);
        let dim = darken(ink, 0.78);
        let name = label.replace('\n', " ");
        let inner = wf - 12.0;
        // the name, with where the power comes from beside it (room kept for it)
        let room = if extra.power.is_some() { 14.0 } else { 0.0 };
        let name_size = 11.0 * k;
        let value_top = if name.trim().is_empty() && extra.power.is_none() {
            8.0
        } else {
            self.text_in_box(&mut c, &name, 6.0, 6.0, inner - room, 15.0 * k, name_size, dim);
            if let Some(power) = extra.power {
                let nw = if name.trim().is_empty() { 0.0 } else { self.line_width(name_size, &name).min(inner - room) };
                let x = 6.0 + (inner - room - nw) / 2.0 + nw + 3.0;
                self.power_sign(&mut c, power, x, 6.0 + (15.0 * k - 11.0) / 2.0, dim);
            }
            6.0 + 15.0 * k
        };
        let most = (22.0 * k) as i32;
        let one_line = (10..=most.max(10)).rev().map(|s| s as f32).find(|s| self.line_width(*s, value) <= inner);
        let value_h = 24.0 * k;
        self.text_in_box(&mut c, value, 6.0, value_top, inner, value_h, one_line.unwrap_or(22.0 * k), ink);
        // the graph from under the value to near the bottom
        let (gx, gw) = (8.0, wf - 16.0);
        let gy = value_top + value_h + 5.0 * k;
        match extra.bar {
            // a thin bar under the graph (the memory's pressure)
            Some((fraction, severity)) => {
                self.graph(&mut c, points, warn, gx, gy, gw, (hf - 15.0 - gy).max(4.0), ink);
                let fraction = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
                c.rounded_rect(gx, hf - 11.0, gx + gw, hf - 6.0, 2.5, darken(ink, 0.3));
                c.rounded_rect(gx, hf - 11.0, gx + gw * fraction, hf - 6.0, 2.5, severity_color(severity));
            }
            None => self.graph(&mut c, points, warn, gx, gy, gw, (hf - 10.0 - gy).max(4.0), ink),
        }
        c
    }

    /// A small sign (11 high) of where the power comes from, its left edge at `x`: a bolt
    /// (charging), a plug (on the adapter) or a battery (on the battery).
    fn power_sign(&self, c: &mut Canvas, power: Power, x: f32, y: f32, ink: [u8; 3]) {
        match power {
            Power::Charging => match self.icon("tabler:bolt") {
                Some(p) => c.image(&p, x - 1.0, y - 1.0, 13.0, 13.0, Some(severity_color(0))),
                None => c.line(x + 6.0, y, x + 3.0, y + 11.0, 2.0, severity_color(0)),
            },
            Power::Plugged => {
                // two pins, the body, the cord
                c.line(x + 3.0, y, x + 3.0, y + 3.0, 1.5, ink);
                c.line(x + 7.0, y, x + 7.0, y + 3.0, 1.5, ink);
                c.rounded_rect(x + 1.0, y + 3.0, x + 9.0, y + 8.0, 1.5, ink);
                c.line(x + 5.0, y + 8.0, x + 5.0, y + 11.0, 1.5, ink);
            }
            Power::OnBattery => {
                // its outline and its knob
                c.line(x, y + 2.0, x + 9.0, y + 2.0, 1.2, ink);
                c.line(x, y + 9.0, x + 9.0, y + 9.0, 1.2, ink);
                c.line(x, y + 2.0, x, y + 9.0, 1.2, ink);
                c.line(x + 9.0, y + 2.0, x + 9.0, y + 9.0, 1.2, ink);
                c.rounded_rect(x + 9.5, y + 4.0, x + 11.0, y + 7.0, 0.5, ink);
                c.rounded_rect(x + 1.5, y + 3.5, x + 6.0, y + 7.5, 0.5, ink);
            }
        }
    }

    /// A line of `points` in a box, with its area under it lightly filled; red where it is
    /// past `warn`. The values span the box's height (a flat line in the middle).
    #[allow(clippy::too_many_arguments)]
    fn graph(&self, c: &mut Canvas, columns: &[Option<f64>], warn: crate::config::Warn, x0: f32, y0: f32, w: f32, h: f32, ink: [u8; 3]) {
        let columns: Vec<Option<f64>> = columns.iter().map(|v| v.filter(|v| v.is_finite())).collect();
        let known: Vec<f64> = columns.iter().flatten().copied().collect();
        // (the line along the bottom: where nothing is known yet, it is all there is)
        c.line(x0, y0 + h, x0 + w, y0 + h, 1.0, darken(ink, 0.35));
        if known.len() < 2 || columns.len() < 2 {
            return;
        }
        let (lo, hi) = known.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        // a small change stays small: the height spans at least a fifth of the value
        // itself (memory going from 58 to 62 % is no mountain)
        let least = 0.2 * lo.abs().max(hi.abs());
        let (lo, hi) = if hi - lo < least {
            let mid = (lo + hi) / 2.0;
            (mid - least / 2.0, mid + least / 2.0)
        } else {
            (lo, hi)
        };
        let span = hi - lo;
        let y_of = |v: f64| if span <= f64::EPSILON { y0 + h / 2.0 } else { y0 + h - ((v - lo) / span) as f32 * h };
        let red = crate::plugins::Tone::Alert.color();
        let past = |v: f64| warn.above.is_some_and(|a| v > a) || warn.below.is_some_and(|b| v < b);
        let n = columns.len();
        let step = w / (n - 1) as f32;
        // the area under the line, column by column (only where it is known)
        for px in 0..w as i32 {
            let t = px as f32 / step;
            let i = (t as usize).min(n - 2);
            let (Some(a), Some(b)) = (columns[i], columns[i + 1]) else { continue };
            let f = (t - i as f32).clamp(0.0, 1.0) as f64;
            let v = a * (1.0 - f) + b * f;
            let shade = if past(v) { red } else { ink };
            for py in y_of(v) as i32..(y0 + h) as i32 {
                c.blend(x0 as i32 + px, py, shade, 0.22);
            }
        }
        for i in 0..n - 1 {
            let (Some(a), Some(b)) = (columns[i], columns[i + 1]) else { continue };
            let line = if past(a) || past(b) { red } else { ink };
            c.line(x0 + i as f32 * step, y_of(a), x0 + (i + 1) as f32 * step, y_of(b), 1.6, line);
        }
    }

    /// "Can't reach it": a small orange sign at the top right of a key or block.
    pub fn problem_badge(&self, c: &mut Canvas) {
        let (cx, cy) = (c.w as f32 - 17.0, 17.0);
        c.disc(cx, cy, 10.0, [245, 165, 35]);
        self.text_in_box(c, "!", cx - 10.0, cy - 10.0, 20.0, 20.0, 15.0, [20, 20, 20]);
    }

    /// A bar along the bottom of a key (or block), filled to `level` (0..1), e.g. a volume.
    pub fn level_bar(&self, c: &mut Canvas, level: f32, color: [u8; 3]) {
        let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
        let (w, h) = (c.w as f32, c.h as f32);
        c.rounded_rect(4.0, h - 11.0, w - 4.0, h - 4.0, 3.0, darken(color, 0.35));
        if level > 0.0 {
            c.rounded_rect(4.0, h - 11.0, 4.0 + (w - 8.0) * level, h - 4.0, 3.0, [245, 245, 245]);
        }
    }

    /// A touch key over `cols` × `rows` keys: a picture (a plug-in's, e.g. an album
    /// cover) filling it or whole with black edges, else its picture and name, large.
    /// `text`: a plug-in's value (under the picture, or under the name).
    #[allow(clippy::too_many_arguments)]
    pub fn block(
        &self,
        cols: usize,
        rows: usize,
        label: &str,
        color: [u8; 3],
        pressed: bool,
        icon: &str,
        tint: bool,
        picture: Option<(&Rgba, bool)>,
        text: &str,
        look: &Look,
    ) -> Canvas {
        let (cols, rows) = (cols.clamp(1, 4), rows.clamp(1, 3));
        // drawn as one, without the console's bars between the keys, then spread out over
        // the keys: so nothing (a letter, a part of a cover) is lost under a bar
        let c = self.block_unspread(cols, rows, label, color, pressed, icon, tint, picture, text, look);
        spread(&c, cols, rows)
    }

    #[allow(clippy::too_many_arguments)]
    fn block_unspread(
        &self,
        cols: usize,
        rows: usize,
        label: &str,
        color: [u8; 3],
        pressed: bool,
        icon: &str,
        tint: bool,
        picture: Option<(&Rgba, bool)>,
        text: &str,
        look: &Look,
    ) -> Canvas {
        let (w, h) = (cols * FACE + 2 * EDGE, rows * FACE + 2 * EDGE);
        let mut c = Canvas::new(w, h, [0, 0, 0]);
        let (wf, hf) = (w as f32, h as f32);
        let scale = cols.min(rows) as f32;
        if let Some((img, fit)) = picture.filter(|(i, _)| i.w > 0 && i.h > 0) {
            // the picture inside the keys' edge
            let mut inner = Canvas::new(w - 8, h - 8, [0, 0, 0]);
            let (iw, ih) = (inner.w as f32, inner.h as f32);
            let k = if fit { (iw / img.w as f32).min(ih / img.h as f32) } else { (iw / img.w as f32).max(ih / img.h as f32) };
            let (dw, dh) = (img.w as f32 * k, img.h as f32 * k);
            inner.image(img, (iw - dw) / 2.0, (ih - dh) / 2.0, dw, dh, None);
            if pressed {
                for p in inner.rgba.chunks_mut(4) {
                    for v in &mut p[..3] {
                        *v = (*v as f32 * 0.6) as u8;
                    }
                }
            }
            c.blit(&inner, 4, 4);
            self.cover_look(&mut c, cols, rows, color, text, look);
            self.accent(&mut c, look, color);
            return c;
        }
        let white = self.face(&mut c, look, color, pressed);
        let tint = tint || look.style == crate::config::KeyStyle::Minimal;
        let shown = match (label.is_empty(), text.is_empty()) {
            (_, true) => label.to_string(),
            (true, false) => text.to_string(),
            (false, false) => format!("{label}\n{text}"),
        };
        match self.icon(icon) {
            Some(p) if shown.is_empty() => {
                let side = (wf.min(hf) - 40.0).max(20.0);
                c.image(&p, (wf - side) / 2.0, (hf - side) / 2.0 - 4.0, side, side, tint.then_some(white));
            }
            Some(p) => {
                let side = (hf * 0.5).min(wf - 30.0);
                c.image(&p, (wf - side) / 2.0, 12.0, side, side, tint.then_some(white));
                self.text_in_box(&mut c, &shown, 10.0, 18.0 + side, wf - 20.0, hf - side - 34.0, 14.0 + 4.0 * scale, white);
            }
            None if !shown.is_empty() => self.text_in_box(&mut c, &shown, 12.0, 12.0, wf - 24.0, hf - 30.0, 19.0 + 6.0 * scale, white),
            None => {}
        }
        self.accent(&mut c, look, color);
        c
    }

    /// A picture's block in its style and accent: a rim (Outlined, Border), the colour
    /// rising from the bottom (Glow), and the value on a band in the key's colour (Dark:
    /// dark, Filled: the colour itself), straight on the picture (Minimal) or not at all
    /// (Icon only).
    fn cover_look(&self, c: &mut Canvas, cols: usize, rows: usize, color: [u8; 3], text: &str, look: &Look) {
        use crate::config::{Accent, KeyStyle};
        let (wf, hf) = (c.w as f32, c.h as f32);
        let white = [245, 245, 245];
        if look.accent == Accent::Glow {
            let top = hf * 0.45;
            for y in top as i32..(hf - 4.0) as i32 {
                let a = 0.6 * (y as f32 - top) / (hf - 4.0 - top);
                for x in 4..(wf - 4.0) as i32 {
                    c.blend(x, y, color, a);
                }
            }
        }
        if !text.is_empty() && look.style != KeyStyle::IconOnly {
            let scale = cols.min(rows) as f32;
            let band = 22.0 + 8.0 * scale;
            let ink = match look.style {
                KeyStyle::Filled => {
                    c.rounded_rect(4.0, hf - 4.0 - band, wf - 4.0, hf - 4.0, 0.0, color);
                    if luminance(color) > 0.62 { [22, 22, 24] } else { white }
                }
                KeyStyle::Minimal => {
                    if luminance(color) < 0.25 {
                        white
                    } else {
                        color
                    }
                }
                _ => {
                    c.rounded_rect(4.0, hf - 4.0 - band, wf - 4.0, hf - 4.0, 0.0, darken(color, 0.22));
                    white
                }
            };
            let size = 12.0 + 3.0 * scale;
            let y = hf - 4.0 - band;
            // over bars: the first half bottom left, the second bottom right, each within its key
            let boxes: Vec<(&str, f32, f32)> = match split_at_bar(text, cols) {
                Some((left, right)) => {
                    let face = FACE as f32;
                    let last = (EDGE + (cols - 1) * FACE) as f32;
                    vec![(left, EDGE as f32 + 4.0, face - 8.0), (right, last + 4.0, face - 8.0)]
                }
                None => vec![(text, 10.0, wf - 20.0)],
            };
            for (t, x, w) in boxes {
                if look.style == KeyStyle::Minimal {
                    // no band: a dark edge keeps it readable on any picture
                    for (dx, dy) in [(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5)] {
                        self.text_in_box(c, t, x + dx, y + dy, w, band, size, [0, 0, 0]);
                    }
                }
                self.text_in_box(c, t, x, y, w, band, size, ink);
            }
        }
        // the rim last: over the band too
        if look.style == KeyStyle::Outlined || look.accent == Accent::Border {
            let edge = if look.style == KeyStyle::Filled { darken(color, 0.55) } else { color };
            let t = 4.0;
            c.rounded_rect(4.0, 4.0, wf - 4.0, 4.0 + t, 0.0, edge);
            c.rounded_rect(4.0, hf - 4.0 - t, wf - 4.0, hf - 4.0, 0.0, edge);
            c.rounded_rect(4.0, 4.0, 4.0 + t, hf - 4.0, 0.0, edge);
            c.rounded_rect(wf - 4.0 - t, 4.0, wf - 4.0, hf - 4.0, 0.0, edge);
        }
    }

    /// A 60x270 side strip with three knob labels.
    /// A 60x270 side strip: per knob a label, optionally with a picture
    /// (label, picture file, draw picture in white).
    /// One side screen: three knobs, each with label, picture and (like the keys) a colour.
    /// `hints`: per knob a line or two about what turning and pressing do (or "").
    pub fn strip(&self, cells: [(&str, &str, bool, [u8; 3]); 3], hints: [&str; 3], active: Option<usize>) -> Canvas {
        let mut c = Canvas::new(60, 270, [0, 0, 0]);
        c.rounded_rect(2.0, 2.0, 58.0, 268.0, 6.0, [14, 14, 16]);
        let white = [235, 235, 235];
        for (i, (l, icon, tint, color)) in cells.iter().enumerate() {
            let y = i as f32 * 90.0;
            let pressed = active == Some(i);
            if *color != [0, 0, 0] {
                let face = if pressed { darken(*color, 0.65) } else { darken(*color, 0.22) };
                c.rounded_rect(4.0, y + 4.0, 56.0, y + 86.0, 7.0, face);
                c.rounded_rect(4.0, y + 80.0, 56.0, y + 86.0, 3.0, *color);
            } else if pressed {
                c.rounded_rect(4.0, y + 6.0, 56.0, y + 84.0, 6.0, [60, 60, 66]);
            }
            let hint = hints[i];
            if !hint.is_empty() {
                // name above, what it does below in grey
                // Under a picture there is room for two lines of the name: a longer name
                // goes without its picture, or it would run through the picture and the hint.
                let pic = self.icon(icon).filter(|_| self.wrap(9.0, l, 54.0, true).len() <= 2);
                if let Some(p) = &pic {
                    c.image(p, 20.0, y + 8.0, 20.0, 20.0, tint.then_some(white));
                }
                let top = if pic.is_some() { y + 28.0 } else { y + 6.0 };
                self.text_in_box(&mut c, l, 3.0, top, 54.0, y + 44.0 - top, 13.0, white);
                self.lines_in_box(&mut c, hint, 2.0, y + 44.0, 56.0, 34.0, 13.0, [175, 175, 185]);
                continue;
            }
            match self.icon(icon) {
                Some(p) if l.is_empty() => c.image(&p, 10.0, y + 15.0, 40.0, 40.0, tint.then_some(white)),
                Some(p) => {
                    c.image(&p, 15.0, y + 12.0, 30.0, 30.0, tint.then_some(white));
                    self.text_in_box(&mut c, l, 3.0, y + 44.0, 54.0, 34.0, 13.0, white);
                }
                None => self.text_in_box(&mut c, l, 3.0, y + 4.0, 54.0, 74.0, 15.0, white),
            }
        }
        c
    }

    /// The round 240x240 screen inside the wheel.
    /// The wheel split in two halves (top and bottom), the chosen half lit, like the
    /// original's two-part wheel tools. `values` shows under each title.
    pub fn wheel_split(&self, titles: [&str; 2], values: [&str; 2], chosen: usize, rotation: f32) -> Canvas {
        let mut c = Canvas::new(240, 240, [0, 0, 0]);
        self.draw_ring(&mut c, rotation);
        for half in 0..2 {
            let y0 = if half == 0 { 34.0 } else { 122.0 };
            let lit = half == chosen;
            c.rounded_rect(36.0, y0, 204.0, y0 + 84.0, 14.0, if lit { [70, 55, 150] } else { [28, 28, 34] });
            let color = if lit { [250, 250, 250] } else { [150, 150, 160] };
            self.text_in_box(&mut c, titles[half], 40.0, y0 + 8.0, 160.0, 36.0, 22.0, color);
            self.text_in_box(&mut c, values[half], 40.0, y0 + 44.0, 160.0, 30.0, 17.0, color);
        }
        c
    }

    /// A wheel page with a list of sliders: the chosen one in the middle, with
    /// marks to tap above (previous) and below (next).
    pub fn wheel_list(&self, title: &str, subtitle: &str, rotation: f32) -> Canvas {
        let mut c = Canvas::new(240, 240, [0, 0, 0]);
        self.draw_ring(&mut c, rotation);
        let dim = [120, 120, 130];
        self.text_in_box(&mut c, "▲", 100.0, 36.0, 40.0, 26.0, 18.0, dim);
        self.text_in_box(&mut c, &title.replace("\\n", " "), 40.0, 76.0, 160.0, 56.0, 26.0, [250, 250, 250]);
        self.text_in_box(&mut c, subtitle, 50.0, 134.0, 140.0, 30.0, 15.0, [170, 170, 180]);
        self.text_in_box(&mut c, "▼", 100.0, 178.0, 40.0, 26.0, 18.0, dim);
        c
    }

    /// A wheel page with areas to tap (2, 3 or 4), the picked one lit.
    /// `icons`: per area its picture ("" for none) and whether it is drawn white.
    pub fn wheel_zones(&self, layout: crate::config::WheelLayout, labels: &[&str], icons: &[(&str, bool)], chosen: Option<usize>, rotation: f32) -> Canvas {
        use crate::config::WheelLayout;
        let mut c = Canvas::new(240, 240, [0, 0, 0]);
        self.draw_ring(&mut c, rotation);
        // boxes inside the ring: (x0, y0, x1, y1)
        let boxes: Vec<(f32, f32, f32, f32)> = match layout {
            WheelLayout::List | WheelLayout::Halves | WheelLayout::Clock | WheelLayout::Info | WheelLayout::Colour => {
                vec![(36.0, 34.0, 204.0, 118.0), (36.0, 122.0, 204.0, 206.0)]
            }
            WheelLayout::Thirds => vec![(30.0, 66.0, 84.0, 174.0), (93.0, 50.0, 147.0, 190.0), (156.0, 66.0, 210.0, 174.0)],
            WheelLayout::Grid => vec![(40.0, 40.0, 118.0, 118.0), (122.0, 40.0, 200.0, 118.0), (40.0, 122.0, 118.0, 200.0), (122.0, 122.0, 200.0, 200.0)],
            WheelLayout::Cross => vec![(72.0, 26.0, 168.0, 82.0), (152.0, 92.0, 214.0, 148.0), (72.0, 158.0, 168.0, 214.0), (26.0, 92.0, 88.0, 148.0)],
        };
        for (i, (x0, y0, x1, y1)) in boxes.into_iter().enumerate() {
            let label = labels.get(i).copied().unwrap_or("").replace("\\n", " ");
            let lit = chosen == Some(i);
            // an area with nothing in it is not drawn: an original profile's wheel
            // often has one area in use and the others empty
            if label.is_empty() && icons.get(i).is_none_or(|(icon, _)| icon.is_empty()) && !lit {
                continue;
            }
            let fill = if lit {
                [70, 55, 150]
            } else if label.is_empty() {
                [14, 14, 18]
            } else {
                [28, 28, 34]
            };
            c.rounded_rect(x0, y0, x1, y1, 10.0, fill);
            let color = if lit { [250, 250, 250] } else { [190, 190, 200] };
            let (icon, tint) = icons.get(i).copied().unwrap_or(("", false));
            match self.icon(icon) {
                // a picture alone in the middle, or above the name
                Some(picture) if label.is_empty() => {
                    let size = (x1 - x0).min(y1 - y0) * 0.55;
                    c.image(&picture, (x0 + x1 - size) / 2.0, (y0 + y1 - size) / 2.0, size, size, tint.then_some(color));
                }
                Some(picture) => {
                    let size = ((y1 - y0) * 0.42).min(x1 - x0 - 10.0).min(30.0);
                    c.image(&picture, (x0 + x1 - size) / 2.0, y0 + 4.0, size, size, tint.then_some(color));
                    let top = y0 + 5.0 + size;
                    self.text_in_box(&mut c, &label, x0 + 3.0, top, x1 - x0 - 6.0, y1 - top - 3.0, 14.0, color);
                }
                None => self.text_in_box(&mut c, &label, x0 + 3.0, y0 + 3.0, x1 - x0 - 6.0, y1 - y0 - 6.0, 17.0, color),
            }
        }
        c
    }

    /// How far from the middle the colour wheel's rim is drawn.
    const COLOUR_RIM: f32 = 94.0;

    /// A colour wheel: the colours lie where a push with a finger adds them (see
    /// `finalcut::PRIMARIES`), its name in the middle.
    pub fn wheel_colour(&self, name: &str, which: &str) -> Canvas {
        let mut c = Canvas::new(240, 240, [0, 0, 0]);
        // (in place of the ring the other pages have: two rings of colours would not
        // say which one the finger follows)
        for step in 0..120 {
            let degrees = step as f64 * 3.0;
            let a = degrees.to_radians() as f32;
            // (the screen's y runs down)
            c.disc(120.0 + Self::COLOUR_RIM * a.cos(), 120.0 - Self::COLOUR_RIM * a.sin(), 8.0, crate::finalcut::rim_colour(degrees));
        }
        c.disc(120.0, 120.0, 4.0, [200, 200, 210]);
        self.text_in_box(&mut c, which, 70.0, 84.0, 100.0, 26.0, 18.0, [250, 250, 250]);
        self.text_in_box(&mut c, name, 66.0, 132.0, 108.0, 20.0, 13.0, [150, 150, 160]);
        c
    }

    /// An analogue clock with the date.
    pub fn wheel_clock(&self, t: &crate::util::clock::Local, rotation: f32) -> Canvas {
        let mut c = Canvas::new(240, 240, [0, 0, 0]);
        self.draw_ring(&mut c, rotation);
        let (cx, cy) = (120.0, 120.0);
        for i in 0..12 {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            let (s, co) = (a.sin(), -a.cos());
            let (r0, w) = if i % 3 == 0 { (70.0, 4.0) } else { (76.0, 2.0) };
            c.line(cx + r0 * s, cy + r0 * co, cx + 84.0 * s, cy + 84.0 * co, w, [200, 200, 210]);
        }
        self.text_in_box(&mut c, &t.date_short(), 70.0, 146.0, 100.0, 22.0, 15.0, [150, 150, 160]);
        let hand = |c: &mut Canvas, turns: f32, len: f32, width: f32, color: [u8; 3]| {
            let a = turns * std::f32::consts::TAU;
            c.line(cx, cy, cx + len * a.sin(), cy - len * a.cos(), width, color);
        };
        let (h, m, s) = (t.hour as f32, t.minute as f32, t.second as f32);
        hand(&mut c, (h % 12.0 + m / 60.0) / 12.0, 44.0, 7.0, [245, 245, 250]);
        hand(&mut c, (m + s / 60.0) / 60.0, 66.0, 5.0, [245, 245, 250]);
        hand(&mut c, s / 60.0, 72.0, 2.0, [255, 120, 90]);
        c.disc(cx, cy, 5.0, [255, 120, 90]);
        c
    }

    /// Time, date and the moon.
    pub fn wheel_info(&self, t: &crate::util::clock::Local, rotation: f32) -> Canvas {
        let phase = crate::util::clock::moon_phase(t.unix);
        let (next, date) = crate::util::clock::moon_next_text(t);
        self.wheel_info_lines([&t.time(), &t.date_long(), &next, &date], phase, rotation)
    }

    /// The info screen from its four lines: time, date, the next full or new moon and
    /// its date. All of it stays above the page dots (see `page_dots`, from 180 down) and
    /// inside the ring's turning dot (see `draw_ring`, 92 to 104 from the middle).
    fn wheel_info_lines(&self, [time, date, next, when]: [&str; 4], phase: f64, rotation: f32) -> Canvas {
        let mut c = Canvas::new(240, 240, [0, 0, 0]);
        self.draw_ring(&mut c, rotation);
        self.text_in_box(&mut c, time, 40.0, 32.0, 160.0, 52.0, 48.0, [250, 250, 250]);
        self.text_in_box(&mut c, date, 36.0, 84.0, 168.0, 24.0, 17.0, [190, 190, 200]);
        c.moon(120.0, 125.0, 17.0, phase);
        self.text_in_box(&mut c, next, 46.0, 145.0, 148.0, 18.0, 14.0, [190, 190, 200]);
        self.text_in_box(&mut c, when, 60.0, 162.0, 120.0, 16.0, 13.0, [140, 140, 150]);
        c
    }

    /// A touch key that shows the time ("time"), the date ("date"), the moon ("moon")
    /// or a small clock ("clock").
    /// A stopwatch key: its time large, its name under it (or "stopwatch"); a dot while
    /// it runs.
    pub fn key_timer(&self, label: &str, time: &str, running: bool, color: [u8; 3]) -> Canvas {
        let mut c = Canvas::new(90, 90, [0, 0, 0]);
        c.rounded_rect(2.0, 2.0, 88.0, 88.0, 10.0, darken(color, 0.25));
        let size = if time.len() > 5 { 20.0 } else { 28.0 };
        self.text_in_box(&mut c, time, 3.0, 16.0, 84.0, 36.0, size, if running { [250, 250, 250] } else { [170, 170, 180] });
        let name = if label.trim().is_empty() { t!("stopwatch") } else { label };
        self.text_in_box(&mut c, name, 3.0, 58.0, 84.0, 20.0, 13.0, [180, 180, 190]);
        if running {
            c.disc(78.0, 12.0, 4.0, [80, 220, 120]);
        }
        c
    }

    /// A key with the clock, the date, the moon or a meter of the Mac, in its style and
    /// with its accent, like any key (the text in the style's colour).
    pub fn key_info(&self, what: &str, color: [u8; 3], pressed: bool, look: &Look, t: &crate::util::clock::Local) -> Canvas {
        let mut c = Canvas::new(90, 90, [0, 0, 0]);
        let white = self.face(&mut c, look, color, pressed);
        let grey = darken(white, 0.72);
        self.info_content(&mut c, what, white, grey, t);
        self.accent(&mut c, look, color);
        c
    }

    fn info_content(&self, c: &mut Canvas, what: &str, white: [u8; 3], grey: [u8; 3], t: &crate::util::clock::Local) {
        // the processor and the graphics chip together: two rows, each with its bar
        if what == "cpu_gpu" {
            for (row, (name, part)) in [(t!("CPU"), "cpu"), (t!("GPU"), "gpu")].into_iter().enumerate() {
                let y = 8.0 + row as f32 * 40.0;
                let m = crate::meters::reading(part);
                let value = m.as_ref().map(|m| m.text.clone()).unwrap_or_else(|| "—".into());
                self.text_in_box(c, name, 6.0, y, 36.0, 20.0, 13.0, grey);
                self.text_in_box(c, &value, 40.0, y, 46.0, 20.0, 17.0, white);
                meter_bar(c, y + 24.0, m.as_ref().map_or(0.0, |m| m.fraction), m.as_ref().map(|m| severity_of(m, true)).unwrap_or(0));
            }
            return;
        }
        if let Some((name, high_is_bad)) = match what {
            "cpu" => Some((t!("processor"), true)),
            "gpu" => Some((t!("graphics"), true)),
            "memory" => Some((t!("memory"), true)),
            "battery" => Some((t!("battery"), false)),
            _ => None,
        } {
            self.text_in_box(c, name, 4.0, 6.0, 82.0, 16.0, 13.0, grey);
            let Some(m) = crate::meters::reading(what) else {
                self.text_in_box(c, t!("none"), 4.0, 30.0, 82.0, 30.0, 20.0, grey);
                return;
            };
            let (top, size) = if m.detail.is_empty() { (26.0, 26.0) } else { (21.0, 24.0) };
            self.text_in_box(c, &m.text, 4.0, top, 82.0, 30.0, size, white);
            if !m.detail.is_empty() {
                self.text_in_box(c, &m.detail, 2.0, 51.0, 86.0, 15.0, 10.0, grey);
            }
            meter_bar(c, 70.0, m.fraction, severity_of(&m, high_is_bad));
            return;
        }
        match what {
            "seconds" => {
                self.text_in_box(c, &t.time_with_seconds(), 3.0, 16.0, 84.0, 36.0, 24.0, white);
                self.text_in_box(c, &t.date_short(), 3.0, 56.0, 84.0, 20.0, 13.0, grey);
            }
            "week" => {
                self.text_in_box(c, t!("week"), 4.0, 8.0, 82.0, 18.0, 14.0, grey);
                self.text_in_box(c, &t.iso_week().to_string(), 4.0, 24.0, 82.0, 44.0, 40.0, white);
                self.text_in_box(c, &t.year.to_string(), 4.0, 66.0, 82.0, 18.0, 13.0, grey);
            }
            "date" => {
                self.text_in_box(c, t.weekday_name(), 4.0, 6.0, 82.0, 18.0, 14.0, grey);
                self.text_in_box(c, &t.day.to_string(), 4.0, 22.0, 82.0, 44.0, 40.0, white);
                self.text_in_box(c, t.month_short(), 4.0, 64.0, 82.0, 20.0, 15.0, grey);
            }
            "moon" => {
                let phase = crate::util::clock::moon_phase(t.unix);
                c.moon(45.0, 30.0, 20.0, phase);
                // "Volle maan" / "over 3 dagen" on two lines (in any language)
                let (name, when) = crate::util::clock::moon_next_lines(t);
                self.text_in_box(c, &name, 3.0, 52.0, 84.0, 17.0, 13.0, darken(white, 0.9));
                self.text_in_box(c, &when, 3.0, 69.0, 84.0, 17.0, 12.0, grey);
            }
            "clock" => {
                let (cx, cy) = (45.0, 45.0);
                for i in 0..12 {
                    let a = i as f32 / 12.0 * std::f32::consts::TAU;
                    c.disc(cx + 34.0 * a.sin(), cy - 34.0 * a.cos(), if i % 3 == 0 { 2.5 } else { 1.2 }, grey);
                }
                let hand = |c: &mut Canvas, turns: f32, len: f32, w: f32| {
                    let a = turns * std::f32::consts::TAU;
                    c.line(cx, cy, cx + len * a.sin(), cy - len * a.cos(), w, white);
                };
                hand(c, (t.hour as f32 % 12.0 + t.minute as f32 / 60.0) / 12.0, 18.0, 4.0);
                hand(c, t.minute as f32 / 60.0, 28.0, 3.0);
                c.disc(cx, cy, 3.0, white);
            }
            _ => {
                self.text_in_box(c, &t.time(), 3.0, 14.0, 84.0, 40.0, 30.0, white);
                self.text_in_box(c, &t.date_short(), 3.0, 56.0, 84.0, 20.0, 13.0, grey);
            }
        }
    }

    /// Which wheel page of how many: dots low on the round screen (or "3/12" when
    /// there are too many for dots).
    pub fn page_dots(&self, c: &mut Canvas, i: usize, n: usize) {
        if n < 2 {
            return;
        }
        if n <= 8 {
            let gap = 11.0;
            let x0 = 120.0 - gap * (n - 1) as f32 / 2.0;
            for d in 0..n {
                let color = if d == i { [240, 240, 240] } else { [90, 90, 100] };
                c.disc(x0 + gap * d as f32, 190.0, if d == i { 3.5 } else { 2.8 }, color);
            }
        } else {
            self.text_in_box(c, &format!("{}/{}", i + 1, n), 90.0, 180.0, 60.0, 18.0, 13.0, [170, 170, 180]);
        }
    }

    pub fn wheel(&self, title: &str, subtitle: &str, rotation: f32, icon: &str, tint: bool) -> Canvas {
        let mut c = Canvas::new(240, 240, [0, 0, 0]);
        self.draw_ring(&mut c, rotation);
        match self.icon(icon) {
            Some(p) => {
                c.image(&p, 98.0, 52.0, 44.0, 44.0, tint.then_some([250, 250, 250]));
                self.text_in_box(&mut c, title, 45.0, 100.0, 150.0, 40.0, 24.0, [250, 250, 250]);
                self.text_in_box(&mut c, subtitle, 55.0, 140.0, 130.0, 28.0, 15.0, [170, 170, 180]);
            }
            None => {
                self.text_in_box(&mut c, title, 40.0, 78.0, 160.0, 50.0, 28.0, [250, 250, 250]);
                self.text_in_box(&mut c, subtitle, 50.0, 128.0, 140.0, 34.0, 16.0, [170, 170, 180]);
            }
        }
        c
    }
}

/// The wheel's round screen: clear outside its circle (its picture is square).
pub fn round_screen(c: &Canvas) -> Canvas {
    let mut out = c.clone();
    let (cx, cy, r) = (c.w as f32 / 2.0, c.h as f32 / 2.0, c.w.min(c.h) as f32 / 2.0);
    for y in 0..c.h {
        for x in 0..c.w {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let i = (y * c.w + x) * 4;
            out.rgba[i + 3] = (out.rgba[i + 3] as f32 * (r - d).clamp(0.0, 1.0)) as u8;
        }
    }
    out
}

/// A one-line text for a block two or more keys wide, split in two (for its bottom left
/// and bottom right key) so no bar cuts it: "1:23 / 3:45" → "1:23" and "3:45" (a lone
/// "/", "·", "-" or "|" between them goes), else at the space nearest the middle.
/// None: keep it whole.
fn split_at_bar(text: &str, cols: usize) -> Option<(&str, &str)> {
    if cols < 2 || text.contains('\n') {
        return None;
    }
    let half = text.chars().count() / 2;
    // the gap nearest the middle, counted in letters
    let (at, _) = text.char_indices().filter(|(_, ch)| *ch == ' ').min_by_key(|(i, _)| text[..*i].chars().count().abs_diff(half))?;
    let (left, right) = (text[..at].trim(), text[at..].trim());
    let lone = |s: &str| matches!(s, "/" | "·" | "-" | "|" | "–");
    let (left, right) = match (left.rsplit_once(' '), right.split_once(' ')) {
        (Some((l, sep)), _) if lone(sep) => (l.trim(), right),
        (_, Some((sep, r))) if lone(sep) => (left, r.trim()),
        _ => (left, right),
    };
    (!left.is_empty() && !right.is_empty()).then_some((left, right))
}

/// The part of a touch key you see between the console's bars, and the black edge
/// around it (90 = 4 + 82 + 4, as a single key is drawn).
const FACE: usize = 82;
const EDGE: usize = 4;

/// A block drawn as one face (`cols` × 82 + 8 wide) spread over its keys: each key gets
/// its 82 × 82 part with the edge around it, where the console has its bars.
fn spread(c: &Canvas, cols: usize, rows: usize) -> Canvas {
    let mut out = Canvas::new(cols * 90, rows * 90, [0, 0, 0]);
    for row in 0..rows {
        for col in 0..cols {
            let part = c.crop(EDGE + col * FACE, EDGE + row * FACE, FACE, FACE);
            out.blit(&part, EDGE + col * 90, EDGE + row * 90);
        }
    }
    out
}

#[cfg(test)]
mod blocks {
    use super::*;

    /// A graph over several keys (2 × 2) is drawn over all of them: its line reaches
    /// the lower keys, not only the first.
    #[test]
    fn a_graph_over_several_keys_fills_the_block() {
        let r = Renderer::new();
        let n = Renderer::graph_columns(2);
        let points: Vec<Option<f64>> = (0..n).map(|i| Some((i % 10) as f64)).collect();
        let c = r.block_graph(2, 2, "Power", "1068 W", &points, Default::default(), Default::default(), [200, 40, 30], false, &Look::default());
        assert_eq!((c.w, c.h), (180, 180));
        let lower_right = c.crop(90, 90, 90, 90);
        let lit = lower_right.rgba.chunks(4).filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200).count();
        assert!(lit > 20, "the line in the lower right key");
    }

    /// A black key's styles differ (in grey); in Dark it stays as black as before.
    #[test]
    fn a_black_key_shows_its_style_in_grey_and_stays_black_in_dark() {
        let r = Renderer::new();
        let draw = |style| r.key_styled("Play", [0, 0, 0], false, "", false, &Look { style, ..Look::default() });
        let (dark, filled) = (draw(crate::config::KeyStyle::Dark), draw(crate::config::KeyStyle::Filled));
        assert_ne!(dark.rgba, filled.rgba);
        // the middle of a Dark key's face, away from its text: black
        let p = (10 * 90 + 45) * 4;
        assert_eq!(&dark.rgba[p..p + 3], &[0, 0, 0]);
    }

    /// A key with the clock or a meter takes the style chosen, like any key.
    #[test]
    fn an_info_key_looks_different_in_another_style() {
        let r = Renderer::new();
        let t = crate::util::clock::Local::now();
        let draw = |style| r.key_info("week", [250, 180, 40], false, &Look { style, ..Look::default() }, &t);
        assert_ne!(draw(crate::config::KeyStyle::Dark).rgba, draw(crate::config::KeyStyle::Filled).rgba);
    }

    /// The marks CTnext puts on the console's screens itself are in the font the screens
    /// are drawn with: one it lacks comes out as an empty box (as "⚠" did).
    #[test]
    fn the_marks_ctnext_draws_are_in_the_screens_font() {
        let r = Renderer::new();
        let Some(f) = r.font.as_ref().and_then(|f| f.sized(16.0)) else { return };
        for mark in [PROBLEM, "▲", "▼", "·", "°", "…"] {
            for ch in mark.chars() {
                assert_ne!(f.glyph_id(ch), skrifa::GlyphId::NOTDEF, "{ch:?} of {mark:?}");
            }
        }
    }

    /// A wide picture in a square block: "fill" covers it all (cut off at the sides),
    /// "whole" leaves black edges above and below.
    /// The colour wheel page shows each colour where a slide of the finger adds it.
    /// An area of a wheel page shows its picture: with one the screen differs from the
    /// same page without, inside that area and nowhere else.
    #[test]
    fn an_area_of_the_wheels_screen_shows_its_picture() {
        use crate::config::WheelLayout;
        let r = Renderer::new();
        let labels = ["Jog", "Scroll", "Play / Stop", "Shuttle"];
        let plain = r.wheel_zones(WheelLayout::Cross, &labels, &[], Some(0), 0.0);
        let icons = [("tabler:arrows-left-right", true), ("", false), ("tabler:player-play", true), ("", false)];
        let pictured = r.wheel_zones(WheelLayout::Cross, &labels, &icons, Some(0), 0.0);
        // (for a look at it: CTNEXT_WHEEL_SHOTS=<folder> writes the picture there)
        if let Ok(dir) = std::env::var("CTNEXT_WHEEL_SHOTS") {
            let f = std::fs::File::create(format!("{dir}/jog-shuttle-scroll.png")).unwrap();
            let mut e = png::Encoder::new(f, 240, 240);
            e.set_color(png::ColorType::Rgba);
            e.write_header().unwrap().write_image_data(&pictured.rgba).unwrap();
        }
        let differs = |x0: usize, y0: usize, x1: usize, y1: usize| {
            (y0..y1).any(|y| (x0..x1).any(|x| plain.rgba[(y * 240 + x) * 4..(y * 240 + x) * 4 + 3] != pictured.rgba[(y * 240 + x) * 4..(y * 240 + x) * 4 + 3]))
        };
        // the top and the bottom area changed, the right and the left one did not
        assert!(differs(72, 26, 168, 82) && differs(72, 158, 168, 214));
        assert!(!differs(152, 92, 214, 148) && !differs(26, 92, 88, 148));
    }

    #[test]
    fn the_colour_wheel_shows_a_colour_where_a_push_that_way_adds_it() {
        let c = Renderer::new().wheel_colour("Midtones Wheel", "Midtones");
        let at = |degrees: f64| {
            let (a, rim) = (degrees.to_radians(), f64::from(Renderer::COLOUR_RIM));
            let (x, y) = ((120.0 + rim * a.cos()).round() as usize, (120.0 - rim * a.sin()).round() as usize);
            let i = (y * c.w + x) * 4;
            [c.rgba[i], c.rgba[i + 1], c.rgba[i + 2]]
        };
        let most = |rgb: [u8; 3]| (0..3).max_by_key(|i| rgb[*i]).unwrap();
        for (channel, degrees) in crate::finalcut::PRIMARIES.iter().enumerate() {
            assert_eq!(most(at(*degrees)), channel, "at {degrees}°: {:?}", at(*degrees));
        }
    }

    /// "Can't reach it": an orange sign at the top right.
    #[test]
    fn a_problem_shows_a_sign() {
        let r = Renderer::new();
        let mut c = r.key("Kopieer", [40, 120, 255], false, "", false);
        r.problem_badge(&mut c);
        let px = |x: usize, y: usize| {
            let i = (y * c.w + x) * 4;
            [c.rgba[i], c.rgba[i + 1], c.rgba[i + 2]]
        };
        assert_eq!(px(c.w - 23, 17), [245, 165, 35]);
    }

    /// A bar at the very start (a song just begun, a volume of 1%) or at nothing: drawn
    /// (or not), never a crash.
    #[test]
    fn a_bar_of_any_level_and_a_tiny_rounded_box_are_drawn_without_a_crash() {
        let r = Renderer::new();
        for level in [0.0, 0.001, 0.011, 0.05, 1.0, f32::NAN] {
            let mut c = Canvas::new(90, 90, [0, 0, 0]);
            r.level_bar(&mut c, level, [200, 60, 60]);
            let mut big = Canvas::new(270, 270, [0, 0, 0]);
            r.level_bar(&mut big, level, [200, 60, 60]);
        }
        let mut c = Canvas::new(10, 10, [0, 0, 0]);
        c.rounded_rect(5.0, 5.0, 4.0, 9.0, 3.0, [1, 1, 1]);
    }

    /// A picture with a black ground (an original profile's) on a key with a colour:
    /// the colour shows where the ground was, the mark stays. A photo stays whole, and
    /// on a black key nothing changes.
    #[test]
    fn a_pictures_black_ground_makes_way_for_the_keys_colour() {
        let r = Renderer::new();
        // black, a light square in its middle
        let mut px = [0u8, 0, 0, 255].repeat(60 * 60);
        for y in 20..40 {
            for x in 20..40 {
                px[(y * 60 + x) * 4..(y * 60 + x) * 4 + 3].copy_from_slice(&[240, 240, 240]);
            }
        }
        r.icons.borrow_mut().insert("mark".into(), Some(Arc::new(Rgba { w: 60, h: 60, px })));
        r.icons.borrow_mut().insert(
            "photo".into(),
            Some(Arc::new(Rgba { w: 60, h: 60, px: [10, 10, 10, 255].repeat(60 * 59).into_iter().chain([200, 180, 90, 255].repeat(60)).collect() })),
        );
        let look = Look { style: crate::config::KeyStyle::IconOnly, ..Look::default() };
        let px = |c: &Canvas, x: usize, y: usize| {
            let i = (y * c.w + x) * 4;
            [c.rgba[i], c.rgba[i + 1], c.rgba[i + 2]]
        };
        let red = [200, 30, 30];
        let empty = r.key_styled("", red, false, "", false, &look);
        let marked = r.key_styled("", red, false, "mark", false, &look);
        // where the picture's ground is: the key's colour in full, as a filled key
        // has it (not the deep shade of an "Icon only" key without a picture)
        let filled = r.key_styled("", red, false, "", false, &Look { style: crate::config::KeyStyle::Filled, ..Look::default() });
        assert_eq!(px(&marked, 12, 12), px(&filled, 12, 12));
        assert!(luminance(px(&marked, 12, 12)) > luminance(px(&empty, 12, 12)));
        // the mark itself is there, light
        assert!(luminance(px(&marked, 45, 45)) > luminance(px(&empty, 45, 45)));
        // a picture whose edge is not black is no mark on a ground: all of it stays
        let photo = r.key_styled("", red, false, "photo", false, &look);
        assert_ne!(px(&photo, 45, 20), px(&empty, 45, 20));
        // on a black key the picture is as it was
        assert!(without_black_ground(&r.icon("photo").unwrap()).is_none());
        assert_eq!(px(&r.key_styled("", [0, 0, 0], false, "mark", false, &look), 45, 45), [240, 240, 240]);
    }

    #[test]
    fn a_picture_fills_or_fits() {
        let r = Renderer::new();
        let img = Rgba { w: 200, h: 100, px: [230, 40, 40, 255].repeat(200 * 100) };
        let px = |c: &Canvas, x: usize, y: usize| {
            let i = (y * c.w + x) * 4;
            [c.rgba[i], c.rgba[i + 1], c.rgba[i + 2]]
        };
        let fill = r.block(2, 2, "", [0, 0, 0], false, "", false, Some((&img, false)), "", &Look::default());
        let fit = r.block(2, 2, "", [0, 0, 0], false, "", false, Some((&img, true)), "", &Look::default());
        assert_eq!((fill.w, fill.h), (180, 180));
        assert_eq!(px(&fill, 45, 10), [230, 40, 40], "fill reaches the top");
        assert_eq!(px(&fit, 45, 10), [0, 0, 0], "whole: black above");
        assert_eq!(px(&fit, 45, 45), [230, 40, 40]);
        // a crop is the part asked for
        let part = fill.crop(90, 90, 90, 90);
        assert_eq!((part.w, part.h), (90, 90));
        assert_eq!(px(&part, 45, 45), px(&fill, 135, 135));
    }

    /// A time on a block two or more keys wide goes in two halves (bottom left, bottom
    /// right), without the separator; one key wide, or two lines: left whole.
    #[test]
    fn a_text_is_split_where_the_bar_is() {
        assert_eq!(split_at_bar("1:23 / 3:45", 2), Some(("1:23", "3:45")));
        assert_eq!(split_at_bar("12:03 · 1:02:45", 4), Some(("12:03", "1:02:45")));
        assert_eq!(split_at_bar("Bohemian Rhapsody", 2), Some(("Bohemian", "Rhapsody")));
        assert_eq!(split_at_bar("1:23 / 3:45", 1), None);
        assert_eq!(split_at_bar("2:33 / 3:17", 3), Some(("2:33", "3:17")));
        assert_eq!(split_at_bar("1:23", 2), None);
        assert_eq!(split_at_bar("Titel\nArtiest", 2), None);
        assert_eq!(split_at_bar(" / ", 2), None);
    }

    /// On a cover the style and colour count: Filled puts the value on the key's colour,
    /// Icon only shows the picture without a band, Outlined draws a rim in the colour,
    /// and the five styles don't all look the same.
    #[test]
    fn a_cover_shows_its_style_and_colour() {
        use crate::config::KeyStyle;
        let r = Renderer::new();
        let img = Rgba { w: 100, h: 100, px: [40, 200, 90, 255].repeat(100 * 100) };
        let color = [200, 40, 160];
        let draw = |style| r.block(2, 2, "", color, false, "", false, Some((&img, false)), "1:23 / 3:45", &Look { style, ..Look::default() });
        let px = |c: &Canvas, x: usize, y: usize| {
            let i = (y * c.w + x) * 4;
            [c.rgba[i], c.rgba[i + 1], c.rgba[i + 2]]
        };
        // a spot on the band, away from the text: the band's left end
        let (bx, by) = (6, 150);
        assert_eq!(px(&draw(KeyStyle::Filled), bx, by), color, "Filled: a band in the colour");
        assert_eq!(px(&draw(KeyStyle::IconOnly), bx, by), [40, 200, 90], "Icon only: the picture, no band");
        assert_ne!(px(&draw(KeyStyle::Dark), bx, by), [40, 200, 90], "Dark: a band");
        assert_eq!(px(&draw(KeyStyle::Outlined), 5, 45), color, "Outlined: a rim");
        assert_eq!(px(&draw(KeyStyle::Dark), 5, 45), [40, 200, 90], "Dark: no rim");
        let all: Vec<Vec<u8>> = KeyStyle::ALL.iter().map(|s| draw(*s).rgba).collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b, "two styles look the same on a cover");
            }
        }
    }

    /// The console has bars between its keys: a block leaves them black and nothing of
    /// its picture falls under them (the middle of a cover, the "/" of "1:23 / 3:45").
    #[test]
    fn nothing_of_a_block_falls_under_the_bars() {
        let r = Renderer::new();
        // red, with a blue line down the middle
        let mut px_in = [230u8, 40, 40, 255].repeat(200 * 100);
        for y in 0..100 {
            for x in 98..102 {
                px_in[(y * 200 + x) * 4..(y * 200 + x) * 4 + 4].copy_from_slice(&[30, 60, 240, 255]);
            }
        }
        let img = Rgba { w: 200, h: 100, px: px_in };
        let c = r.block(2, 1, "", [0, 0, 0], false, "", false, Some((&img, false)), "", &Look::default());
        let px = |x: usize, y: usize| {
            let i = (y * c.w + x) * 4;
            [c.rgba[i], c.rgba[i + 1], c.rgba[i + 2]]
        };
        let under_bar = |x: usize| x % 90 < EDGE || x % 90 >= 90 - EDGE;
        for x in (0..c.w).filter(|&x| under_bar(x)) {
            assert_eq!(px(x, 45), [0, 0, 0], "under the bar at {x}");
        }
        assert!((0..c.w).filter(|&x| !under_bar(x)).any(|x| px(x, 45)[2] > px(x, 45)[0]), "the middle line is seen");
    }
}

#[cfg(test)]
mod letters {
    use super::*;

    /// The letters of a key's tile: a slash, dash, & or + parts words (issue #7), and a
    /// key's own letters are shown in capitals, at most three, without spaces.
    #[test]
    fn a_tile_takes_the_words_apart_and_its_own_letters_as_typed() {
        assert_eq!(initials("Schwarz/Weiß"), "SW");
        assert_eq!(initials("Zoom-in"), "ZI");
        assert_eq!(initials("Copy & paste"), "CP");
        assert_eq!(initials("Nieuw tabblad"), "NT");
        assert_eq!(initials("Spotlight"), "SP");
        assert_eq!(tile_letters(" s w "), "SW");
        assert_eq!(tile_letters("abcd"), "ABC");
    }

    /// A key with letters of its own gets its tile even with the letter tiles switched
    /// off: it looks different from the same key without them.
    #[test]
    fn own_letters_give_a_tile_also_with_tiles_off() {
        let r = Renderer::new();
        r.set_tiles(false);
        let look = Look { style: crate::config::KeyStyle::Dark, accent: crate::config::Accent::None, level: None, on: None };
        let plain = r.key_styled("Schwarz/Weiß", [60, 90, 200], false, "", false, &look);
        r.set_letters("sw");
        let tiled = r.key_styled("Schwarz/Weiß", [60, 90, 200], false, "", false, &look);
        r.set_letters("");
        assert_ne!(plain.rgba, tiled.rgba);
    }
}

#[cfg(test)]
mod info_screen {
    use super::*;

    /// Nothing of the info screen lies under the page dots (from 180 down, or "3/12"
    /// there) or where the ring's dot turns (92 to 104 from the middle), even with the
    /// longest texts the languages give: either would cover it.
    #[test]
    fn the_info_screen_leaves_room_for_the_page_dots_and_the_rings_dot() {
        let r = Renderer::new();
        r.set_ring(Ring::None);
        let lines = ["23:58", "woensdag 30 september", "Nieuwe maan over 29 dagen", "wo 30 sep"];
        let c = r.wheel_info_lines(lines, 0.5, 0.0);
        let (mut low, mut outside) = (0, 0);
        for (i, p) in c.rgba.chunks(4).enumerate() {
            if p[..3].iter().all(|v| *v <= 40) {
                continue;
            }
            let (x, y) = ((i % c.w) as f32 + 0.5, (i / c.w) as f32 + 0.5);
            low += usize::from(y > 180.0);
            outside += usize::from(((x - 120.0).powi(2) + (y - 120.0).powi(2)).sqrt() > 91.0);
        }
        assert_eq!(low, 0, "pixels under the page dots");
        assert_eq!(outside, 0, "pixels where the ring's dot turns");
    }
}
