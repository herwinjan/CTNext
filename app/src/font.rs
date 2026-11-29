//! The font for the text on keys: glyph sizes and shapes read with skrifa (the font reader
//! the window's own text uses too) and filled with tiny-skia.

use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::GlyphMetrics;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::raw::tables::kern::SubtableKind;
use skrifa::{FontRef, GlyphId, MetadataProvider};

/// A font file, kept whole; read anew for each piece of text (that only looks up its tables).
pub struct Face {
    bytes: Vec<u8>,
    /// From the baseline up and down (down is below zero), in the font's own units.
    ascent: f32,
    descent: f32,
}

impl Face {
    /// None when the bytes are no font we can draw text with.
    pub fn new(bytes: Vec<u8>) -> Option<Face> {
        let font = FontRef::new(&bytes).ok()?;
        let m = font.metrics(Size::unscaled(), LocationRef::default());
        let (ascent, descent) = (m.ascent, m.descent);
        // a font without a height cannot be sized (and would divide by zero below)
        (ascent - descent > 0.0 && (ascent - descent).is_finite()).then_some(())?;
        Some(Face { bytes, ascent, descent })
    }

    /// The font at a text height of `size` pixels (from the top of the tallest letter to
    /// the bottom of the lowest). None only when the file can no longer be read.
    pub fn sized(&self, size: f32) -> Option<Sized<'_>> {
        let font = FontRef::new(&self.bytes).ok()?;
        let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        Some(Sized { font, metrics, scale: size / (self.ascent - self.descent), ascent: self.ascent, descent: self.descent })
    }
}

/// A font at one size: everything in pixels.
pub struct Sized<'a> {
    font: FontRef<'a>,
    metrics: GlyphMetrics<'a>,
    /// Pixels per unit of the font.
    scale: f32,
    ascent: f32,
    descent: f32,
}

impl Sized<'_> {
    /// The glyph of a character (the font's "missing" glyph when it has none).
    pub fn glyph_id(&self, ch: char) -> GlyphId {
        self.font.charmap().map(ch).unwrap_or(GlyphId::NOTDEF)
    }

    pub fn ascent(&self) -> f32 {
        self.ascent * self.scale
    }

    /// Below the baseline: a number under zero.
    pub fn descent(&self) -> f32 {
        self.descent * self.scale
    }

    /// How far the next letter starts after this one.
    pub fn h_advance(&self, id: GlyphId) -> f32 {
        self.metrics.advance_width(id).unwrap_or(0.0) * self.scale
    }

    /// The font's own correction of the room between two letters ("AV" closer together).
    pub fn kern(&self, left: GlyphId, right: GlyphId) -> f32 {
        let Ok(kern) = self.font.kern() else { return 0.0 };
        for sub in kern.subtables().flatten() {
            if !sub.is_horizontal() || sub.is_cross_stream() || sub.is_variable() {
                continue;
            }
            if let Ok(SubtableKind::Format0(pairs)) = sub.kind()
                && let Some(k) = pairs.kerning(left, right)
            {
                return k as f32 * self.scale;
            }
        }
        0.0
    }

    /// Draws a glyph with its baseline start at (x, y): `put` gets each pixel it covers
    /// and how much of it (0..1).
    pub fn draw(&self, id: GlyphId, x: f32, y: f32, mut put: impl FnMut(i32, i32, f32)) {
        let Some(outline) = self.font.outline_glyphs().get(id) else { return };
        let mut pen = Pen(tiny_skia::PathBuilder::new());
        if outline.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen).is_err() {
            return;
        }
        // the font's units go up, pixels go down
        let to_pixels = tiny_skia::Transform::from_row(self.scale, 0.0, 0.0, -self.scale, x, y);
        let Some(path) = pen.0.finish().and_then(|p| p.transform(to_pixels)) else { return };
        let b = path.bounds();
        let (left, top) = (b.left().floor(), b.top().floor());
        let (w, h) = ((b.right().ceil() - left) as u32, (b.bottom().ceil() - top) as u32);
        // no glyph of a key's text is anywhere near this: a damaged font gets no huge picture
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return;
        }
        let Some(mut mask) = tiny_skia::Mask::new(w, h) else { return };
        mask.fill_path(&path, tiny_skia::FillRule::Winding, true, tiny_skia::Transform::from_translate(-left, -top));
        for (i, &cover) in mask.data().iter().enumerate() {
            if cover > 0 {
                put(left as i32 + (i as u32 % w) as i32, top as i32 + (i as u32 / w) as i32, cover as f32 / 255.0);
            }
        }
    }
}

/// Takes a glyph's outline from skrifa into a tiny-skia path.
struct Pen(tiny_skia::PathBuilder);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to(cx0, cy0, x, y);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> Face {
        let defs = eframe::egui::FontDefinitions::default();
        defs.font_data.values().find_map(|d| Face::new((*d.font).as_ref().to_vec())).expect("egui brings a font")
    }

    #[test]
    fn letters_have_a_width_and_a_shape_that_grow_with_the_size() {
        let face = face();
        let (small, big) = (face.sized(12.0).unwrap(), face.sized(24.0).unwrap());
        let a = small.glyph_id('A');
        assert!(small.h_advance(a) > 0.0);
        assert!(big.h_advance(a) > small.h_advance(a));
        assert!(small.ascent() > 0.0 && small.descent() < 0.0);
        let covered = |f: &Sized| {
            let (mut n, mut lowest, mut highest) = (0, i32::MIN, i32::MAX);
            f.draw(a, 10.0, 40.0, |_, y, cover| {
                assert!((0.0..=1.0).contains(&cover));
                n += 1;
                lowest = lowest.max(y);
                highest = highest.min(y);
            });
            (n, lowest, highest)
        };
        let (n_small, low, high) = covered(&small);
        assert!(n_small > 0, "an A covers pixels");
        assert!(low <= 40 && high >= 40 - small.ascent().ceil() as i32 - 1, "the A stands on its baseline, inside the font's height");
        assert!(covered(&big).0 > n_small, "bigger text covers more");
        // a space has room but no shape
        let space = small.glyph_id(' ');
        assert!(small.h_advance(space) > 0.0);
        small.draw(space, 0.0, 0.0, |_, _, _| panic!("a space draws nothing"));
    }

    /// Rule 18: bytes that are no font, or a font cut off or damaged anywhere, give no
    /// font or no drawing, never a crash.
    #[test]
    fn damaged_fonts_are_survived() {
        assert!(Face::new(Vec::new()).is_none());
        assert!(Face::new(b"not a font at all".to_vec()).is_none());
        let good = face().bytes;
        let step = (good.len() / 60).max(1);
        for cut in (0..good.len()).step_by(step) {
            let mut bytes = good[..cut].to_vec();
            try_all(bytes.clone());
            // and whole, with a stretch of bytes changed
            bytes = good.clone();
            for b in bytes.iter_mut().skip(cut).take(64) {
                *b = b.wrapping_mul(31).wrapping_add(7);
            }
            try_all(bytes);
        }
    }

    fn try_all(bytes: Vec<u8>) {
        let Some(face) = Face::new(bytes) else { return };
        let Some(f) = face.sized(20.0) else { return };
        let mut prev = None;
        for ch in "Av é€".chars() {
            let id = f.glyph_id(ch);
            if let Some(p) = prev {
                let _ = f.kern(p, id);
            }
            let _ = f.h_advance(id);
            f.draw(id, 5.0, 30.0, |_, _, _| {});
            prev = Some(id);
        }
    }
}
