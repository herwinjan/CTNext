//! Pictures for the touch keys: app icons, built-in macOS symbols and your
//! own images. Every picture is turned into a small PNG in the CTnext
//! folder once, so the console worker can draw it on any thread.
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

use std::path::PathBuf;

pub fn icons_dir() -> PathBuf {
    // tests never touch your own pictures: they get a folder of their own
    if cfg!(test) {
        return std::env::temp_dir().join(format!("ctnext-test-icons-{}", std::process::id()));
    }
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("CTnext").join("icons")
}

fn safe(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect()
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn hash_bytes(b: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b.hash(&mut h);
    h.finish()
}

/// PNG file with the icon of an app (or any file).
pub fn app_icon(app_path: &str) -> Result<String, String> {
    let stem = crate::catalog::app_display(app_path);
    let out = icons_dir().join(format!("app-{}-{:x}.png", safe(&stem), hash(app_path)));
    mac::app_icon_png(app_path, &out)?;
    Ok(out.to_string_lossy().to_string())
}

/// Copies a picture (PNG, JPG, HEIC, …) into a key-sized PNG. Named after what is in
/// it, not where it came from: a file replaced later and picked for another key must not
/// change the picture of the first key.
pub fn image_file(path: &str) -> Result<String, String> {
    let made = icons_dir().join(format!("img-new-{}.png", std::process::id()));
    mac::image_png(path, &made)?;
    let bytes = std::fs::read(&made).map_err(|e| e.to_string())?;
    let out = icons_dir().join(format!("img-{:x}.png", hash_bytes(&bytes)));
    std::fs::rename(&made, &out).map_err(|e| e.to_string())?;
    Ok(out.to_string_lossy().to_string())
}

/// A decoded picture, straight (not premultiplied) RGBA.
#[derive(Clone)]
pub struct Rgba {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// Limits for a picture file on a key.
const MAX_FILE: u64 = 20 * 1024 * 1024;
const MAX_SIDE: u32 = 4096;

/// A Tabler icon (see symbols.rs) drawn in white on transparent, `size` pixels square.
pub fn tabler(name: &str, size: u32) -> Option<Rgba> {
    let svg = crate::symbols::svg(name)?.replace("currentColor", "#ffffff");
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let scale = size as f32 / tree.size().width().max(1.0);
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    // the drawing is premultiplied: back to plain colours
    let px = pixmap
        .data()
        .chunks(4)
        .flat_map(|p| {
            let a = p[3];
            if a == 0 {
                [0, 0, 0, 0]
            } else {
                let un = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
                [un(p[0]), un(p[1]), un(p[2]), a]
            }
        })
        .collect();
    Some(Rgba { w: size as usize, h: size as usize, px })
}

/// The largest drawing (SVG text) taken from a file from outside.
const MAX_DRAWING: usize = 300_000;

/// A drawing (SVG) from a file from outside as a PNG of 128 pixels square, white on
/// see-through, so it is drawn in the key's own ink like a symbol. None when it is no
/// drawing CTnext can show, when it points at anything outside itself (other files,
/// addresses) or when nothing is drawn in it.
pub fn drawing_png(svg: &str) -> Option<Vec<u8>> {
    const SIDE: u32 = 128;
    if svg.len() > MAX_DRAWING {
        return None;
    }
    let lower = svg.to_ascii_lowercase();
    if !lower.contains("<svg") || ["href", "<image", "<!doctype", "<!entity", "url(http", "<script"].iter().any(|bad| lower.contains(bad)) {
        return None;
    }
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).ok()?;
    let (w, h) = (tree.size().width(), tree.size().height());
    if !(w.is_finite() && h.is_finite() && w >= 1.0 && h >= 1.0) {
        return None;
    }
    let scale = SIDE as f32 / w.max(h);
    let (dx, dy) = ((SIDE as f32 - w * scale) / 2.0, (SIDE as f32 - h * scale) / 2.0);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(SIDE, SIDE)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy), &mut pixmap.as_mut());
    if pixmap.data().chunks(4).all(|p| p[3] == 0) {
        return None;
    }
    let px: Vec<u8> = pixmap.data().chunks(4).flat_map(|p| [255, 255, 255, p[3]]).collect();
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, SIDE, SIDE);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().ok()?.write_image_data(&px).ok()?;
    }
    Some(out)
}

pub fn load(path: &str) -> Option<Rgba> {
    if let Some(name) = path.strip_prefix("tabler:") {
        return tabler(name, 128);
    }
    // a setting from an earlier version (Logitech's or Apple's picture)
    if let Some(new) = crate::symbols::modernise(path) {
        return tabler(new.strip_prefix("tabler:")?, 128);
    }
    decode_png(&read_own_picture(std::path::Path::new(path))?, MAX_SIDE)
}

/// The bytes of one of CTnext's own pictures (for an export). Ok(None): not one of its
/// own (a path from elsewhere, which no key shows anyway); Err: one of its own that can't
/// go along (missing, unreadable or too large), so the export must not leave it out quietly.
pub fn own_picture_bytes(path: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
    let dir = icons_dir();
    let inside = path.starts_with(&dir) || path.canonicalize().ok().zip(dir.canonicalize().ok()).is_some_and(|(real, d)| real.starts_with(d));
    if !inside {
        return Ok(None);
    }
    let meta = std::fs::metadata(path).map_err(|_| t!("is missing").to_string())?;
    if meta.len() > MAX_FILE {
        return Err(t!("is larger than 2 MB").into());
    }
    read_own_picture(path).map(Some).ok_or_else(|| t!("cannot be read").to_string())
}

/// Where a picture from outside (an imported profile) will be kept, if it is a PNG CTnext
/// can use. Named by what is in it, like `image_file`. Nothing is written.
pub fn picture_path(bytes: &[u8]) -> Option<String> {
    if bytes.len() as u64 > MAX_FILE || decode_png(bytes, MAX_SIDE).is_none() {
        return None;
    }
    Some(icons_dir().join(format!("img-{:x}.png", hash_bytes(bytes))).to_string_lossy().to_string())
}

/// Stores such a picture in the icons folder (once its import was accepted); its path.
pub fn store_picture(bytes: &[u8]) -> Option<String> {
    let out = std::path::PathBuf::from(picture_path(bytes)?);
    std::fs::create_dir_all(icons_dir()).ok()?;
    if !out.exists() {
        std::fs::write(&out, bytes).ok()?;
    }
    Some(out.to_string_lossy().to_string())
}

/// The bytes of a picture CTnext made: only a plain file inside its own icons folder.
/// A setting from outside (an imported profile, a pasted button) may name any path:
/// /dev/zero or a pipe would never end, a network share could hang the console.
fn read_own_picture(path: &std::path::Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let dir = icons_dir().canonicalize().ok()?;
    let real = path.canonicalize().ok()?;
    if !real.starts_with(&dir) || !std::fs::symlink_metadata(&real).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    // a key picture is small: a huge file is no CTnext picture
    std::fs::File::open(&real).ok()?.take(MAX_FILE + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_FILE).then_some(bytes)
}

/// A PNG picture, at most `max_side` pixels wide and high (looked at before room is made).
pub fn decode_png(bytes: &[u8], max_side: u32) -> Option<Rgba> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    // look at the size before making room for it
    let (w, h) = (reader.info().width, reader.info().height);
    if w == 0 || h == 0 || w > max_side || h > max_side {
        return None;
    }
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let px = match info.color_type {
        png::ColorType::Rgba => buf[..w * h * 4].to_vec(),
        png::ColorType::Rgb => buf[..w * h * 3].chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf[..w * h * 2].chunks(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => buf[..w * h].iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => return None,
    };
    Some(Rgba { w, h, px })
}

mod mac {
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage, NSWorkspace};
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
    use std::path::Path;

    const SIZE: f64 = 128.0;

    fn write(img: &NSImage, out: &Path, inset: f64) -> Result<(), String> {
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // SAFETY: null planes ask NSBitmapImageRep to allocate its own buffer of the size and layout given, which the code below fills within bounds.
        let rep = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                SIZE as isize,
                SIZE as isize,
                8,
                4,
                true,
                false,
                NSDeviceRGBColorSpace,
                0,
                0,
            )
        }
        .ok_or(t!("Could not make a picture"))?;
        // fit the picture inside the square, keeping its shape
        let s = img.size();
        let (w, h) = if s.width <= 0.0 || s.height <= 0.0 { (1.0, 1.0) } else { (s.width, s.height) };
        let avail = SIZE - 2.0 * inset;
        let k = (avail / w).min(avail / h);
        let (dw, dh) = (w * k, h * k);
        let rect = NSRect::new(NSPoint::new((SIZE - dw) / 2.0, (SIZE - dh) / 2.0), NSSize::new(dw, dh));
        // (the canvas first: without one, nothing was saved that must be put back)
        let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep).ok_or(t!("No canvas"))?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&ctx));
        img.drawInRect_fromRect_operation_fraction(rect, NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)), NSCompositingOperation::SourceOver, 1.0);
        ctx.flushGraphics();
        NSGraphicsContext::restoreGraphicsState_class();
        let props = NSDictionary::new();
        // SAFETY: a bitmap rep we made and a valid properties dictionary.
        let data = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) }.ok_or(t!("Making the PNG failed"))?;
        let path = NSString::from_str(&out.to_string_lossy());
        if data.writeToFile_atomically(&path, true) { Ok(()) } else { Err(t!("Saving failed").into()) }
    }

    pub fn app_icon_png(app: &str, out: &Path) -> Result<(), String> {
        let img = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(app));
        img.setSize(NSSize::new(SIZE, SIZE));
        write(&img, out, 0.0)
    }

    pub fn image_png(path: &str, out: &Path) -> Result<(), String> {
        let img = NSImage::initWithContentsOfFile(NSImage::alloc(), &NSString::from_str(path)).ok_or(t!("This file cannot be opened as a picture"))?;
        write(&img, out, 0.0)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod strip_tests {
    #[test]
    fn the_crop_wheel_picture_shows_its_light_text() {
        let r = crate::render::Renderer::new();
        let c = r.wheel_split(["Draaien", "Grootte"], ["+1.25°", ""], 0, 0.0);
        assert!(c.rgba.as_chunks::<4>().0.iter().any(|p| p[0] > 200 && p[1] > 200 && p[2] > 200));
    }
}

#[cfg(test)]
mod own_pictures {
    /// A picture path from outside the icons folder (an imported profile) is not read:
    /// a device file, a file elsewhere, or a link out of the folder.
    #[test]
    fn only_own_pictures_are_read() {
        let outside = std::env::temp_dir().join(format!("ctnext-icon-{}.png", std::process::id()));
        let _ = std::fs::write(&outside, b"not really a png");
        for path in ["/dev/zero", "/dev/random", outside.to_str().unwrap_or_default(), "/etc/hosts"] {
            assert!(super::read_own_picture(std::path::Path::new(path)).is_none(), "{path} was read");
        }
        crate::util::hostile::must_finish("icon from /dev/zero", || {
            let _ = super::load("/dev/zero");
        });
        let _ = std::fs::remove_file(&outside);
    }
}
