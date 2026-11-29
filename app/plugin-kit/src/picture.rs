//! Pictures as CTnext takes them: PNG, at most 1024 × 1024, base64. Covers and the like
//! come as JPEG or PNG; they are read here, inside the plug-in's sandbox.

/// The largest picture file read.
const MAX_FILE: usize = 10 * 1024 * 1024;
/// The largest picture read (pixels per side).
const MAX_SIDE: usize = 6000;

/// RGB pixels.
pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// Reads a JPEG or PNG file.
pub fn decode(bytes: &[u8]) -> Result<Rgb, String> {
    if bytes.len() > MAX_FILE {
        return Err("picture too large".into());
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        use zune_core::bytestream::ZCursor;
        use zune_core::colorspace::ColorSpace;
        use zune_core::options::DecoderOptions;
        let opts = DecoderOptions::default().set_max_width(MAX_SIDE).set_max_height(MAX_SIDE).jpeg_set_out_colorspace(ColorSpace::RGB);
        let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
        let px = d.decode().map_err(|e| format!("JPEG: {e:?}"))?;
        let (w, h) = d.dimensions().ok_or("JPEG: no size")?;
        if px.len() != w * h * 3 {
            return Err("JPEG: unexpected colours".into());
        }
        return Ok(Rgb { w, h, px });
    }
    if bytes.starts_with(b"\x89PNG") {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut r = dec.read_info().map_err(|e| format!("PNG: {e}"))?;
        let (w, h) = (r.info().width as usize, r.info().height as usize);
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
            return Err("PNG: size".into());
        }
        let mut buf = vec![0; r.output_buffer_size().ok_or("PNG: size")?];
        let info = r.next_frame(&mut buf).map_err(|e| format!("PNG: {e}"))?;
        let (w, h) = (info.width as usize, info.height as usize);
        // transparent parts on black
        let px: Vec<u8> = match info.color_type {
            png::ColorType::Rgb => buf[..w * h * 3].to_vec(),
            png::ColorType::Rgba => buf[..w * h * 4]
                .chunks(4)
                .flat_map(|p| {
                    let a = p[3] as u32;
                    [p[0], p[1], p[2]].map(|c| (c as u32 * a / 255) as u8)
                })
                .collect(),
            png::ColorType::Grayscale => buf[..w * h].iter().flat_map(|&g| [g, g, g]).collect(),
            png::ColorType::GrayscaleAlpha => buf[..w * h * 2]
                .chunks(2)
                .flat_map(|p| {
                    let g = (p[0] as u32 * p[1] as u32 / 255) as u8;
                    [g, g, g]
                })
                .collect(),
            _ => return Err("PNG: colours".into()),
        };
        return Ok(Rgb { w, h, px });
    }
    Err("not a JPEG or PNG picture".into())
}

/// Made smaller (never larger) to at most `side` × `side`, keeping its shape.
pub fn shrink(img: &Rgb, side: usize) -> Rgb {
    let k = (side as f64 / img.w as f64).min(side as f64 / img.h as f64);
    if k >= 1.0 {
        return Rgb { w: img.w, h: img.h, px: img.px.clone() };
    }
    let (w, h) = (((img.w as f64 * k).round() as usize).max(1), ((img.h as f64 * k).round() as usize).max(1));
    let mut px = Vec::with_capacity(w * h * 3);
    // each new pixel: the average of the pixels it covers
    for y in 0..h {
        let (y0, y1) = (y * img.h / h, ((y + 1) * img.h / h).max(y * img.h / h + 1));
        for x in 0..w {
            let (x0, x1) = (x * img.w / w, ((x + 1) * img.w / w).max(x * img.w / w + 1));
            let mut sum = [0u32; 3];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = (sy * img.w + sx) * 3;
                    for c in 0..3 {
                        sum[c] += img.px[i + c] as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            px.extend(sum.map(|s| (s / n) as u8));
        }
    }
    Rgb { w, h, px }
}

/// As PNG.
pub fn png(img: &Rgb) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, img.w as u32, img.h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&img.px).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// A picture file as CTnext takes it: PNG of at most `side` × `side`, in base64.
pub fn for_ctnext(bytes: &[u8], side: usize) -> Result<String, String> {
    let img = shrink(&decode(bytes)?, side.min(1024));
    Ok(crate::base64(&png(&img)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_becomes_a_small_png() {
        let big = Rgb { w: 600, h: 300, px: [10, 200, 30].repeat(600 * 300) };
        let file = png(&big).unwrap();
        let back = decode(&file).unwrap();
        assert_eq!((back.w, back.h, &back.px[..3]), (600, 300, &[10, 200, 30][..]));
        let small = shrink(&back, 300);
        assert_eq!((small.w, small.h, &small.px[..3]), (300, 150, &[10, 200, 30][..]));
        assert!(for_ctnext(&file, 300).unwrap().len() < 60_000);
        assert!(decode(b"GIF89a").is_err());
        assert!(decode(&[0xFF, 0xD8, 0, 0]).is_err(), "a broken JPEG is an error");
    }
}
