//! Pictures for the model: how large they are for the model that is loaded, and how it counts places
//! in them.

use super::budget::{llama_image_tokens, Count, ImageBudget};
use base64::Engine as _;
use image::RgbaImage;
use std::sync::{Arc, Mutex};

/// The server the model runs on and the room its context has.
static SERVER: Mutex<Option<(String, u64)>> = Mutex::new(None);

pub fn note_server(base_url: &str, context: u64) {
    if let Ok(mut held) = SERVER.lock() {
        *held = Some((base_url.to_string(), context));
    }
}

/// Models that answer with places from 0 to 1000 whatever the size of the picture. Every other one
/// is asked for pixels of the picture: a model that was never measured and is told to use 1000 parts
/// often still answers in pixels (Qwen4 does), and every place would be off by the size.
pub fn counts_pixels(model: &str) -> bool {
    let flat: String = model.to_lowercase().chars().filter(|c| !matches!(c, '-' | '_' | ' ')).collect();
    let thousand = ["qwen3vl", "qwen3.5", "qwen3.6", "qwen3.7", "qwen3.8", "qwen3.9", "gemma4", "gemini"];
    !(thousand.iter().any(|name| flat.contains(name)) || (flat.contains("uitars") && !flat.contains("uitars1.5")))
}

/// The longest side of a picture when the server does not say what a picture costs.
const LONGEST: f64 = 1536.0;

/// How large a picture of this size is sent. A part of the screen is never made larger.
pub fn size(width: u32, height: u32, full: bool) -> (u32, u32) {
    if full || width == 0 || height == 0 {
        return (width.max(1), height.max(1));
    }
    let (w, h) = (f64::from(width), f64::from(height));
    let server = SERVER.lock().ok().and_then(|held| held.clone()).filter(|(_, context)| *context > 0);
    let found = server.and_then(|(url, context)| {
        let count: Count = Box::new(move |width, height| llama_image_tokens(&url, width, height));
        ImageBudget::new(count, context).size(w, h, Some((width, height)))
    });
    let (most_w, most_h) = found.map_or_else(
        || {
            let scale = (LONGEST / w.max(h)).min(1.0);
            (w * scale, h * scale)
        },
        |(a, b)| (f64::from(a), f64::from(b)),
    );
    let scale = (most_w / w).min(most_h / h).min(1.0);
    (((w * scale).round() as u32).max(1), ((h * scale).round() as u32).max(1))
}

pub fn shrink(picture: RgbaImage, to: (u32, u32)) -> RgbaImage {
    if picture.dimensions() == to {
        return picture;
    }
    image::imageops::resize(&picture, to.0, to.1, image::imageops::FilterType::Triangle)
}

/// As a JPEG in a data address.
pub fn address(picture: &RgbaImage, quality: u8) -> Result<String, String> {
    let rgb = image::DynamicImage::ImageRgba8(picture.clone()).to_rgb8();
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(&rgb).map_err(|e| e.to_string())?;
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

pub fn incoming(picture: &RgbaImage, name: &str) -> Result<crate::attach::Incoming, String> {
    Ok(crate::attach::Incoming { name: name.to_string(), mime: String::from("image/jpeg"), data: address(picture, 85)?, text: String::new() })
}

/// Fits pictures to the model; shared by the sessions.
pub type Fit = Arc<dyn Fn(u32, u32) -> (u32, u32) + Send + Sync>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_models_count_in_a_thousand_parts_and_others_in_pixels() {
        for name in ["Qwen3.5-4B-Q8_0", "gemma-4-E4B-it", "Qwen3-VL-8B", "UI-TARS-2-7B"] {
            assert!(!counts_pixels(name), "{name}");
        }
        for name in ["Qwen4-35B-A3B", "Qwen2.5-VL-7B", "UI-TARS-1.5-7B", "Something-New"] {
            assert!(counts_pixels(name), "{name}");
        }
    }

    #[test]
    fn a_small_part_keeps_its_size_and_a_picture_is_a_jpeg() {
        assert_eq!(size(300, 200, false), (300, 200));
        let (w, h) = size(2560, 1440, false);
        assert!(w <= 2560 && (f64::from(w) / f64::from(h) - 16.0 / 9.0).abs() < 0.05);
        assert_eq!(size(2560, 1440, true), (2560, 1440));
        let small = shrink(RgbaImage::from_pixel(40, 20, image::Rgba([200, 90, 20, 255])), (20, 10));
        assert_eq!(small.dimensions(), (20, 10));
        assert!(incoming(&small, "a.jpg").unwrap().data.starts_with("data:image/jpeg;base64,/9j/"));
    }
}
