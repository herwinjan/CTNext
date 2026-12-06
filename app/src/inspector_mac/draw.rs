//! Small pictures and views the edit window is made of: the style examples, colour dots, a scrolling list and margins.
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit)

use super::*;

/// Coverage (0..1) of a rounded rectangle at a pixel: for clear corners and rings.
pub(super) fn inside(x: usize, y: usize, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    // a corner no larger than half the rectangle: clamp panics when its bounds cross
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    let cx = px.clamp(x0 + r, x1 - r);
    let cy = py.clamp(y0 + r, y1 - r);
    (r + 0.5 - ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()).clamp(0.0, 1.0)
        * (px - x0 + 0.5).clamp(0.0, 1.0)
        * (x1 - px + 0.5).clamp(0.0, 1.0)
        * (py - y0 + 0.5).clamp(0.0, 1.0)
        * (y1 - py + 0.5).clamp(0.0, 1.0)
}

/// A key's picture without the black around it: its rounded face only, clear outside.
pub(super) fn clear_corners(c: &Canvas) -> Canvas {
    let (m, r) = (4usize, 10.0);
    let (w, h) = (c.w.saturating_sub(2 * m).max(1), c.h.saturating_sub(2 * m).max(1));
    let mut out = c.crop(m, m, w, h);
    for y in 0..h {
        for x in 0..w {
            let a = inside(x, y, 0.0, 0.0, w as f32, h as f32, r);
            let i = (y * w + x) * 4;
            out.rgba[i + 3] = (out.rgba[i + 3] as f32 * a) as u8;
        }
    }
    out
}

/// A style's preview: the key, with a ring in the accent colour when it is the one chosen
/// (as the Appearance choice in System Settings).
pub(super) fn style_picture(c: &Canvas, chosen: bool, accent: [u8; 3]) -> Canvas {
    let key = clear_corners(c);
    let pad = 6;
    let (w, h) = (key.w + 2 * pad, key.h + 2 * pad);
    let mut out = Canvas::new(w, h, [0, 0, 0]);
    out.rgba.chunks_mut(4).for_each(|p| p[3] = 0);
    if chosen {
        for y in 0..h {
            for x in 0..w {
                let a = inside(x, y, 0.0, 0.0, w as f32, h as f32, 15.0) - inside(x, y, 3.5, 3.5, w as f32 - 3.5, h as f32 - 3.5, 12.0);
                let i = (y * w + x) * 4;
                out.rgba[i..i + 3].copy_from_slice(&accent);
                out.rgba[i + 3] = (a.max(0.0) * 255.0) as u8;
            }
        }
    }
    for y in 0..key.h {
        for x in 0..key.w {
            let s = (y * key.w + x) * 4;
            let a = key.rgba[s + 3];
            if a > 0 {
                let d = ((y + pad) * w + x + pad) * 4;
                out.rgba[d..d + 4].copy_from_slice(&key.rgba[s..s + 4]);
            }
        }
    }
    out
}

/// The accent colour of macOS (blue unless chosen otherwise).
pub(super) fn accent_color() -> [u8; 3] {
    rgb(&NSColor::controlAccentColor()).unwrap_or([10, 132, 255])
}

/// A round swatch on a clear background, with a white ring when it is the one chosen.
pub(super) fn dot(color: [u8; 3], chosen: bool) -> Canvas {
    let n = 40;
    let mut c = Canvas::new(n, n, [0, 0, 0]);
    for y in 0..n {
        for x in 0..n {
            let d = ((x as f32 + 0.5 - 20.0).powi(2) + (y as f32 + 0.5 - 20.0).powi(2)).sqrt();
            let i = (y * n + x) * 4;
            let (rgb, a) = if chosen && d > 16.5 { ([240, 240, 245], (19.5 - d).clamp(0.0, 1.0)) } else { (color, (17.0 - d).clamp(0.0, 1.0)) };
            c.rgba[i..i + 3].copy_from_slice(&rgb);
            c.rgba[i + 3] = (a * 255.0) as u8;
        }
    }
    c
}

define_class!(
    // SAFETY: NSView has no subclassing requirements; it only answers isFlipped.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CTnextTopDownView"]
    pub struct TopDown;

    impl TopDown {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

/// `content` in a scroll view: from the top, as wide as the window, scrolling down when
/// it is taller.
pub(super) fn scrolling(mtm: MainThreadMarker, content: &NSView) -> Retained<NSView> {
    let scroll = NSScrollView::new(mtm);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setDrawsBackground(false);
    // SAFETY: init of a freshly allocated NSView subclass of ours, on the main thread.
    let doc: Retained<TopDown> = unsafe { msg_send![TopDown::alloc(mtm), init] };
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    doc.addSubview(content);
    content.leadingAnchor().constraintEqualToAnchor(&doc.leadingAnchor()).setActive(true);
    content.trailingAnchor().constraintEqualToAnchor(&doc.trailingAnchor()).setActive(true);
    content.topAnchor().constraintEqualToAnchor(&doc.topAnchor()).setActive(true);
    content.bottomAnchor().constraintEqualToAnchor(&doc.bottomAnchor()).setActive(true);
    doc.setTranslatesAutoresizingMaskIntoConstraints(false);
    scroll.setDocumentView(Some(&doc));
    let clip = scroll.contentView();
    doc.leadingAnchor().constraintEqualToAnchor(&clip.leadingAnchor()).setActive(true);
    doc.trailingAnchor().constraintEqualToAnchor(&clip.trailingAnchor()).setActive(true);
    doc.topAnchor().constraintEqualToAnchor(&clip.topAnchor()).setActive(true);
    scroll.into_super()
}

/// A view with the usual margins, as wide as its space.
pub(super) fn pad_full(mtm: MainThreadMarker, inner: &NSView) -> Retained<NSView> {
    let outer = NSView::new(mtm);
    inner.setTranslatesAutoresizingMaskIntoConstraints(false);
    outer.addSubview(inner);
    inner.leadingAnchor().constraintEqualToAnchor_constant(&outer.leadingAnchor(), 16.0).setActive(true);
    inner.trailingAnchor().constraintEqualToAnchor_constant(&outer.trailingAnchor(), -16.0).setActive(true);
    inner.topAnchor().constraintEqualToAnchor_constant(&outer.topAnchor(), 14.0).setActive(true);
    outer.bottomAnchor().constraintGreaterThanOrEqualToAnchor_constant(&inner.bottomAnchor(), 16.0).setActive(true);
    outer
}

/// A view with the usual margins, at the top of its space.
pub(super) fn pad(mtm: MainThreadMarker, inner: &NSView) -> Retained<NSView> {
    let outer = NSView::new(mtm);
    inner.setTranslatesAutoresizingMaskIntoConstraints(false);
    outer.addSubview(inner);
    inner.leadingAnchor().constraintEqualToAnchor_constant(&outer.leadingAnchor(), 18.0).setActive(true);
    inner.trailingAnchor().constraintLessThanOrEqualToAnchor_constant(&outer.trailingAnchor(), -18.0).setActive(true);
    inner.topAnchor().constraintEqualToAnchor_constant(&outer.topAnchor(), 16.0).setActive(true);
    outer.bottomAnchor().constraintGreaterThanOrEqualToAnchor_constant(&inner.bottomAnchor(), 16.0).setActive(true);
    outer
}
