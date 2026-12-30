//! Pictures for AI assistants: scaled down and turned upright, so a phone photo fits in an answer.

use base64::Engine;
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb, RgbImage};
use std::io::Cursor;
use std::path::Path;

/// Longest side sent: about what AI models look at; more would only be scaled down there.
const MAX_SIDE: u32 = 1568;

pub struct Picture {
    pub mime: &'static str,
    pub base64: String,
    /// Size of the original (upright).
    pub width: u32,
    pub height: u32,
}

pub fn load(path: &Path) -> Result<Picture, String> {
    let bad = |e: &dyn std::fmt::Display| format!("this picture can't be read ({e})");
    let bytes = std::fs::read(path).map_err(|_| "the picture isn't here yet (it may still be syncing)".to_string())?;
    let mut reader = ImageReader::new(Cursor::new(&bytes)).with_guessed_format().map_err(|e| bad(&e))?;
    // A small file can unpack to an enormous picture: refuse those instead of filling the memory.
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(400 << 20);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| bad(&e))?;
    let turn = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| bad(&e))?;
    img.apply_orientation(turn);
    let (width, height) = (img.width(), img.height());
    if width.max(height) > MAX_SIDE {
        img = img.resize(MAX_SIDE, MAX_SIDE, FilterType::CatmullRom);
    }
    // Drawings and screenshots stay sharp as PNG while that's small; everything else becomes a JPEG.
    let mut out = Vec::new();
    let mut mime = "image/png";
    let png = image::guess_format(&bytes).is_ok_and(|f| f != ImageFormat::Jpeg);
    if png {
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).map_err(|e| bad(&e))?;
    }
    if !png || out.len() > 1 << 20 {
        out.clear();
        mime = "image/jpeg";
        JpegEncoder::new_with_quality(&mut out, 85).encode_image(&on_white(&img)).map_err(|e| bad(&e))?;
    }
    Ok(Picture { mime, base64: base64::engine::general_purpose::STANDARD.encode(&out), width, height })
}

/// JPEG has no transparency: put the picture on white, as the board does.
fn on_white(img: &DynamicImage) -> RgbImage {
    let src = img.to_rgba8();
    RgbImage::from_fn(src.width(), src.height(), |x, y| {
        let [r, g, b, a] = src.get_pixel(x, y).0;
        let mix = |c: u8| ((u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8;
        Rgb([mix(r), mix(g), mix(b)])
    })
}
