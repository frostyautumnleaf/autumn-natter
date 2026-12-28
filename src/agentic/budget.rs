//! Screenshot sizes from the loaded model's own image-token counts: clicks land by tokens per area.
//! A port of Unsloth Studio's `computer_use/budget.py`, with the count taken from llama-server.
//!
//! SPDX-License-Identifier: AGPL-3.0-only
//! Copyright 2026-present the Unsloth AI Inc. team, for the parts that come from Unsloth Studio. Ported to
//! Rust and changed for this program since November 2026.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Past this a screenshot costs more than it gains on every model measured.
const COST_CEILING: u64 = 4096;
/// Below this many tokens per screen the measured models stop landing small targets.
const PRECISE: u64 = 1100;
/// A screenshot may take a quarter of the context but aims at an eighth.
const MOST_OF_CONTEXT: u64 = 4;
const AIM_OF_CONTEXT: u64 = 8;
const ASPECT_SLACK: f64 = 0.05;
/// Sizes the cell is estimated from, larger first.
const CELL_PROBES: [u32; 2] = [896, 448];
/// A square of this many cells a side checks the estimate.
const CHECK_CELLS: u32 = 12;

/// Image tokens for an image of this size, or None when the server cannot say.
pub type Count = Box<dyn Fn(u32, u32) -> Option<i64> + Send + Sync>;

pub struct ImageBudget {
    count: Count,
    context: u64,
    cell: Option<(u32, i64)>,
    cell_known: bool,
    sizes: HashMap<(i64, Option<(u32, u32)>), Option<(u32, u32)>>,
}

/// The fullest columns x rows of at most `tokens` cells within 5% of `aspect`.
pub fn grid(aspect: f64, tokens: i64) -> Option<(u32, u32)> {
    let mut best: Option<(i64, i64)> = None;
    for rows in 1..=tokens.max(0) {
        let cols = (tokens / rows).min((rows as f64 * aspect * (1.0 + ASPECT_SLACK)).floor() as i64);
        if (cols as f64) < (1.0f64).max(rows as f64 * aspect * (1.0 - ASPECT_SLACK)) {
            continue;
        }
        if best.is_none_or(|(c, r)| cols * rows > c * r) {
            best = Some((cols, rows));
        }
    }
    best.map(|(c, r)| (c as u32, r as u32))
}

impl ImageBudget {
    pub fn new(count: Count, context: u64) -> ImageBudget {
        ImageBudget { count, context, cell: None, cell_known: false, sizes: HashMap::new() }
    }

    /// (edge in px, tokens around cells), or (0, 0) when no whole-cell grid counts exactly.
    fn cell_size(&mut self) -> Option<(u32, i64)> {
        if self.cell_known {
            return self.cell;
        }
        let mut found = (0u32, 0i64);
        for probe in CELL_PROBES {
            let small = (self.count)(probe, probe)?;
            let wide = (self.count)(2 * probe, probe)?;
            // Doubling the width adds one square's worth of cells: (probe / cell) ** 2.
            let cell = if wide > small {
                (f64::from(probe) / ((wide - small) as f64).sqrt()).round_ties_even() as i64
            } else {
                0
            };
            if !(8..=128).contains(&cell) {
                continue;
            }
            let cell = cell as u32;
            let square = (self.count)(CHECK_CELLS * cell, CHECK_CELLS * cell)?;
            let longer = (self.count)((CHECK_CELLS + 1) * cell, CHECK_CELLS * cell)?;
            // A floor or cap resizing the image, or a misread cell, breaks the one-column step.
            if longer - square == i64::from(CHECK_CELLS) {
                found = (cell, square - i64::from(CHECK_CELLS * CHECK_CELLS));
                break;
            }
        }
        self.cell = Some(found);
        self.cell_known = true;
        self.cell
    }

    /// The screenshot size for a display of this shape, or None to keep the default. With the
    /// capture's `pixels`, no more cells than they fill unless that is under the precision floor.
    pub fn size(&mut self, width: f64, height: f64, pixels: Option<(u32, u32)>) -> Option<(u32, u32)> {
        let aspect = width / height.max(1.0);
        if self.context == 0 {
            return None;
        }
        let key = ((aspect * 1000.0).round_ties_even() as i64, pixels);
        if let Some(found) = self.sizes.get(&key) {
            return *found;
        }
        let (cell, wrapper) = self.cell_size()?;
        let mut found = None;
        if cell != 0 {
            // A quarter more cells than the ceiling, so its count is the encoder's own cap.
            let long_edge =
                (f64::from(cell) * (1.25 * COST_CEILING as f64 * aspect.max(1.0 / aspect)).sqrt()).ceil();
            let oversized = if aspect >= 1.0 {
                (long_edge as u32, (long_edge / aspect).round_ties_even() as u32)
            } else {
                ((long_edge * aspect).round_ties_even() as u32, long_edge as u32)
            };
            let cap = (self.count)(oversized.0, oversized.1)?.max(0) as u64;
            let precise = cap.min(PRECISE);
            let mut target = cap.min(COST_CEILING).min(precise.max(self.context / AIM_OF_CONTEXT));
            if let Some((pw, ph)) = pixels {
                // Upscaling past the capture adds tokens, not detail.
                let native = u64::from(pw / cell) * u64::from(ph / cell) + wrapper.max(0) as u64;
                target = target.min(precise.max(native));
            }
            let shape = grid(aspect, target as i64 - wrapper);
            if self.context / MOST_OF_CONTEXT < precise {
                // The default size stays: this context is too small for the image tokens that
                // small targets need.
            } else if let Some(shape) = shape {
                let sized = (shape.0 * cell, shape.1 * cell);
                let tokens = (self.count)(sized.0, sized.1)?;
                // Anything else means the server resizes this image, and x and y would not map back.
                if tokens == i64::from(shape.0) * i64::from(shape.1) + wrapper {
                    found = Some(sized);
                }
            }
        }
        self.sizes.insert(key, found);
        found
    }
}

// ---------------------------------------------------------------------------------------------
// The count, from the running llama-server

/// A white picture of this size as a PNG, one bit a pixel: only the size is counted, and an 8-bit
/// raster this large would cost hundreds of MB.
fn bilevel_png(width: u32, height: u32) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::One);
        let mut writer = encoder.write_header().ok()?;
        let row = (width as usize).div_ceil(8);
        let mut stream = writer.stream_writer().ok()?;
        let line = vec![0xffu8; row];
        for _ in 0..height {
            std::io::Write::write_all(&mut stream, &line).ok()?;
        }
        stream.finish().ok()?;
    }
    Some(bytes)
}

type Counts = HashMap<(String, u32, u32), i64>;
static COUNTS: OnceLock<Mutex<Counts>> = OnceLock::new();
static UNSUPPORTED: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn input_tokens(base_url: &str, content: serde_json::Value) -> Result<Option<i64>, ()> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).build();
    let reply = agent
        .post(&format!("{base_url}/v1/chat/completions/input_tokens"))
        .send_json(serde_json::json!({"messages": [{"role": "user", "content": content}]}));
    match reply {
        Ok(reply) => Ok(reply.into_json::<serde_json::Value>().ok().and_then(|body| body["input_tokens"].as_i64())),
        Err(ureq::Error::Status(404 | 405 | 501, _)) => Err(()),
        Err(_) => Ok(None),
    }
}

/// Image tokens for width x height via llama-server's tokenizer alone; None if unknown.
pub fn llama_image_tokens(base_url: &str, width: u32, height: u32) -> Option<i64> {
    use base64::Engine as _;
    let counts = COUNTS.get_or_init(|| Mutex::new(HashMap::new()));
    if UNSUPPORTED.get_or_init(|| Mutex::new(Vec::new())).lock().ok()?.iter().any(|one| one == base_url) {
        return None;
    }
    if let Some(known) = counts.lock().ok()?.get(&(base_url.to_string(), width, height)) {
        return Some(*known);
    }
    let text = serde_json::json!({"type": "text", "text": "image"});
    let base = match input_tokens(base_url, serde_json::json!([text])) {
        Ok(Some(base)) => base,
        Ok(None) => return None,
        Err(()) => {
            UNSUPPORTED.get_or_init(|| Mutex::new(Vec::new())).lock().ok()?.push(base_url.to_string());
            return None;
        }
    };
    let png = bilevel_png(width, height)?;
    let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png));
    let with = input_tokens(
        base_url,
        serde_json::json!([text, {"type": "image_url", "image_url": {"url": url}}]),
    )
    .ok()??;
    let added = with - base;
    counts.lock().ok()?.insert((base_url.to_string(), width, height), added);
    Some(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model whose images are 28 px cells, one token each, with 4 around them.
    fn model(cell: u32, wrapper: i64, cap: i64) -> Count {
        Box::new(move |w, h| Some(((i64::from(w / cell) * i64::from(h / cell)).min(cap)) + wrapper))
    }

    #[test]
    fn the_counting_picture_is_a_whole_png_of_the_size() {
        let bytes = bilevel_png(37, 5).unwrap();
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let reader = decoder.read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (37, 5));
        assert_eq!(reader.info().bit_depth, png::BitDepth::One);
    }

    #[test]
    fn the_grid_fills_the_tokens_in_the_shape_of_the_screen() {
        let (cols, rows) = grid(16.0 / 9.0, 1000).unwrap();
        assert!(cols * rows <= 1000 && cols * rows > 900, "{cols}x{rows}");
        assert!((f64::from(cols) / f64::from(rows) / (16.0 / 9.0) - 1.0).abs() <= 0.05);
        assert_eq!(grid(1.0, 1), Some((1, 1)));
    }

    #[test]
    fn the_cell_is_found_from_the_counts_and_the_size_lands_on_whole_cells() {
        let mut budget = ImageBudget::new(model(28, 4, 100_000), 32_768);
        let size = budget.size(1920.0, 1080.0, Some((1920, 1080))).expect("a size from the counts");
        assert_eq!(size.0 % 28, 0);
        assert_eq!(size.1 % 28, 0);
        let tokens = (size.0 / 28) * (size.1 / 28);
        assert!(tokens <= 4096 - 4 && tokens >= 1000, "{size:?} {tokens}");
        // A context too small for the precision floor keeps the default size.
        let mut small = ImageBudget::new(model(28, 4, 100_000), 2_000);
        assert_eq!(small.size(1920.0, 1080.0, None), None);
        // A server that cannot count leaves the default as well.
        let mut blind = ImageBudget::new(Box::new(|_, _| None), 32_768);
        assert_eq!(blind.size(1920.0, 1080.0, None), None);
    }

    #[test]
    fn a_server_that_resizes_the_image_is_not_trusted() {
        // Every count past 1000 tokens is clamped, so the sized image would not count as its cells.
        let mut budget = ImageBudget::new(model(28, 4, 1000), 32_768);
        let size = budget.size(1920.0, 1080.0, None);
        assert!(size.is_none() || size.is_some_and(|(w, h)| (w / 28) * (h / 28) <= 1000), "{size:?}");
    }
}
