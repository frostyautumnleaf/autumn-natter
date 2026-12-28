//! Screenshots as the model sees them, and the frame mapping a picture point back to the desktop.
//! A port of Unsloth Studio's `computer_use/screen.py` (its model-specific image budget is not
//! ported: Natter sizes every screenshot the way Unsloth does when no budget is known).
//!
//! SPDX-License-Identifier: AGPL-3.0-only
//! Copyright 2026-present the Unsloth AI Inc. team, for the parts that come from Unsloth Studio. Ported to
//! Rust and changed for this program since November 2026.

use super::computer::{Backend, Display};
use image::{imageops::FilterType, Rgba, RgbaImage};

/// Models that answer in pixels count 28 px cells on the resized image, so it is sent on that grid.
pub const CELL: u32 = 28;
pub const MAX_EDGE: u32 = 1008;
pub const GRID: f64 = 1000.0;
/// A grey level step that means the picture there is different, not merely shaded.
const LEVEL_STEP: u8 = 28;
const PATCH_CHANGED: f64 = 0.30;
const PATCH_RADIUS: f64 = 80.0;
/// "Nothing changed" has to notice one digit ticking over, so it looks for any real step at all.
const STILL_STEP: u8 = 10;
const STILL_PIXELS: usize = 4;
pub const SETTLE_FIRST_S: f64 = 0.3;
pub const SETTLE_STEP_S: f64 = 0.3;
const SETTLE_STEPS: usize = 3;
const SETTLED: f64 = 0.002;

pub type Budget<'a> = Option<&'a std::sync::Mutex<super::budget::ImageBudget>>;

fn sized_by(budget: Budget, width: f64, height: f64, pixels: Option<(u32, u32)>) -> Option<(u32, u32)> {
    budget?.lock().ok()?.size(width, height, pixels)
}

pub fn fit_size(width: f64, height: f64, budget: Budget, pixels: Option<(u32, u32)>) -> (u32, u32) {
    if let Some(sized) = sized_by(budget, width, height, pixels) {
        return sized;
    }
    let scale = (f64::from(MAX_EDGE) / width.max(height).max(1.0)).min(1.0);
    let snap = |value: f64| -> u32 {
        let cells = (value * scale / f64::from(CELL)).round_ties_even() as u32 * CELL;
        cells.clamp(CELL, MAX_EDGE)
    };
    (snap(width), snap(height))
}

/// One shown window: an identity to compare by, and where it is on the desktop.
pub type WindowEntry = (String, [f64; 4]);

#[derive(Clone)]
pub struct Frame {
    pub display: Display,
    pub width: u32,
    pub height: u32,
    pub gray: Vec<u8>,
    pub windows: Option<Vec<WindowEntry>>,
    /// Sent because the screen changed under a target: not re-checked, or a video is never clickable.
    pub lenient: bool,
}

impl Frame {
    pub fn to_desktop(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.display.x + x * self.display.width / f64::from(self.width),
            self.display.y + y * self.display.height / f64::from(self.height),
        )
    }

    pub fn from_desktop(&self, x: f64, y: f64) -> (f64, f64) {
        (
            (x - self.display.x) * f64::from(self.width) / self.display.width,
            (y - self.display.y) * f64::from(self.height) / self.display.height,
        )
    }
}

pub fn image_point(frame: &Frame, grid: bool, x: f64, y: f64) -> Result<(f64, f64), String> {
    let (w, h) = (f64::from(frame.width), f64::from(frame.height));
    let (mut x, mut y) = (x, y);
    if grid {
        if x > GRID || y > GRID {
            return Err(String::from("x and y run from 0 to 1000 across the screenshot."));
        }
        x = x / GRID * w;
        y = y / GRID * h;
    } else if x > w || y > h {
        return Err(format!(
            "({}, {}) is outside the screenshot, which is {}x{} pixels.",
            super::actions::g(x),
            super::actions::g(y),
            frame.width,
            frame.height
        ));
    }
    Ok((x.min(w - 1.0), y.min(h - 1.0)))
}

pub struct Shot {
    pub frame: Frame,
    pub image: RgbaImage,
    pub full: RgbaImage,
}

fn luma(image: &RgbaImage) -> Vec<u8> {
    image
        .pixels()
        .map(|p| ((u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000) as u8)
        .collect()
}

pub fn take(backend: &dyn Backend, display: &Display, budget: Budget, _grid: bool, full_size: bool) -> Result<Shot, String> {
    // Listed before the capture: a window opening in between counts as a change, not a miss.
    let windows = backend.window_stack();
    let full = backend.capture(display)?;
    // The picture as captured, when the user asked for it: no scaling, so no detail is lost.
    let (width, height) = if full_size {
        (full.width(), full.height())
    } else {
        fit_size(display.width, display.height, budget, Some((full.width(), full.height())))
    };
    let mut image = if (full.width(), full.height()) == (width, height) {
        full.clone()
    } else {
        image::imageops::resize(&full, width, height, FilterType::Lanczos3)
    };
    let frame = Frame {
        display: display.clone(),
        width,
        height,
        // Kept without the pointer: comparing two screens must not see the pointer having moved.
        gray: luma(&image),
        windows,
        lenient: false,
    };
    if let Ok((cx, cy)) = backend.cursor() {
        let (x, y) = frame.from_desktop(cx, cy);
        if x >= 0.0 && y >= 0.0 && x < f64::from(width) && y < f64::from(height) && backend.draws_pointer() {
            draw_pointer(&mut image, x, y);
        }
    }
    // No rulers here: they cover parts of the screen. The helper view draws them on a copy.
    Ok(Shot { frame, image, full })
}

/// 3x5 digits, one row per entry, the left column in the highest of the three bits.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];
const DIGIT_SCALE: i64 = 3;

fn blend(image: &mut RgbaImage, x: i64, y: i64, colour: [u8; 3], alpha: u32) {
    if x < 0 || y < 0 || x >= i64::from(image.width()) || y >= i64::from(image.height()) {
        return;
    }
    let pixel = image.get_pixel_mut(x as u32, y as u32);
    for channel in 0..3 {
        pixel[channel] = ((u32::from(pixel[channel]) * (255 - alpha) + u32::from(colour[channel]) * alpha) / 255) as u8;
    }
}

/// A number in white on a dark patch, its top-left corner at (x, y). Returns its width.
fn draw_number(image: &mut RgbaImage, x: i64, y: i64, number: u32) -> i64 {
    let digits: Vec<usize> = number.to_string().bytes().map(|b| usize::from(b - b'0')).collect();
    let width = digits.len() as i64 * 4 * DIGIT_SCALE + DIGIT_SCALE;
    let height = 5 * DIGIT_SCALE + 2 * DIGIT_SCALE;
    for py in 0..height {
        for px in 0..width {
            blend(image, x + px, y + py, [0, 0, 0], 190);
        }
    }
    for (n, digit) in digits.iter().enumerate() {
        for (row, bits) in DIGITS[*digit].iter().enumerate() {
            for col in 0..3 {
                if bits >> (2 - col) & 1 == 1 {
                    for dy in 0..DIGIT_SCALE {
                        for dx in 0..DIGIT_SCALE {
                            let px = x + DIGIT_SCALE + (n as i64 * 4 + col) * DIGIT_SCALE + dx;
                            let py = y + DIGIT_SCALE + row as i64 * DIGIT_SCALE + dy;
                            blend(image, px, py, [255, 255, 255], 255);
                        }
                    }
                }
            }
        }
    }
    width
}

/// A copy of a picture with the rulers on it, for the helper view that asks for them.
pub fn with_rulers(image: &RgbaImage, grid: bool) -> RgbaImage {
    let mut copy = image.clone();
    draw_rulers(&mut copy, grid);
    copy
}

/// Rulers along the top and left edges that count in the units the model has to answer in: 0 to
/// 1000 on the grid, picture pixels otherwise. A model reads a position off the picture by eye;
/// numbers on the edge let it read them instead of guessing.
pub fn draw_rulers(image: &mut RgbaImage, grid: bool) {
    let (w, h) = (f64::from(image.width()), f64::from(image.height()));
    let label_h = 7 * DIGIT_SCALE;
    // (value, offset in the picture) along one axis, a tick every 50 units or 50 pixels.
    let ticks = |length: f64| -> Vec<(u32, i64)> {
        let (span, step) = if grid { (GRID, 50u32) } else { (length, 50u32) };
        let mut out = Vec::new();
        let mut value = 0u32;
        while f64::from(value) <= span {
            let at = if grid { f64::from(value) / GRID * length } else { f64::from(value) };
            out.push((value, (at.round() as i64).min(length as i64 - 1)));
            value += step;
        }
        out
    };
    let columns = ticks(w);
    let rows = ticks(h);
    let tick_of = |value: u32| if value % 100 == 0 { 10 } else { 5 };
    for &(value, at) in &columns {
        for along in 0..tick_of(value) {
            blend(image, at, along, [255, 255, 0], 255);
            blend(image, at + 1, along, [0, 0, 0], 255);
        }
    }
    for &(value, at) in &rows {
        for along in 0..tick_of(value) {
            blend(image, along, at, [255, 255, 0], 255);
            blend(image, along, at + 1, [0, 0, 0], 255);
        }
    }
    // Faint dotted lines through the major ticks, so a small target is placed against a line
    // near it rather than measured from the edge of the picture.
    let dot = [255, 0, 200];
    for &(_, at) in columns.iter().filter(|(v, _)| v % 100 == 0 && *v > 0) {
        for y in (0..image.height() as i64).step_by(4) {
            blend(image, at, y, dot, 110);
        }
    }
    for &(_, at) in rows.iter().filter(|(v, _)| v % 100 == 0 && *v > 0) {
        for x in (0..image.width() as i64).step_by(4) {
            blend(image, x, at, dot, 110);
        }
    }
    for &(value, at) in columns.iter().filter(|(v, _)| v % 100 == 0) {
        let width = value.to_string().len() as i64 * 4 * DIGIT_SCALE + DIGIT_SCALE;
        let left = if at + 3 + width > image.width() as i64 { at - width - 1 } else { at + 3 };
        draw_number(image, left.max(0), 0, value);
    }
    for &(value, at) in rows.iter().filter(|(v, _)| v % 100 == 0 && *v > 0) {
        let top = if at + 3 + label_h > image.height() as i64 { at - label_h - 1 } else { at + 3 };
        draw_number(image, 0, top.max(label_h), value);
    }
}

fn inside(polygon: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut odd = false;
    let mut j = polygon.len() - 1;
    for i in 0..polygon.len() {
        let (xi, yi) = polygon[i];
        let (xj, yj) = polygon[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// The same arrow Unsloth draws: black with a white edge.
fn draw_pointer(image: &mut RgbaImage, x: f64, y: f64) {
    let polygon = [
        (x, y),
        (x, y + 17.0),
        (x + 4.5, y + 13.0),
        (x + 8.0, y + 20.0),
        (x + 11.0, y + 18.5),
        (x + 7.5, y + 12.0),
        (x + 12.5, y + 12.0),
    ];
    let (w, h) = (image.width() as i64, image.height() as i64);
    let mut put = |px: i64, py: i64, colour: Rgba<u8>| {
        if (0..w).contains(&px) && (0..h).contains(&py) {
            image.put_pixel(px as u32, py as u32, colour);
        }
    };
    for py in (y.floor() as i64)..=(y.floor() as i64 + 21) {
        for px in (x.floor() as i64)..=(x.floor() as i64 + 14) {
            if inside(&polygon, px as f64 + 0.5, py as f64 + 0.5) {
                put(px, py, Rgba([0, 0, 0, 255]));
            }
        }
    }
    for index in 0..polygon.len() {
        let (x0, y0) = polygon[index];
        let (x1, y1) = polygon[(index + 1) % polygon.len()];
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0).ceil().max(1.0) as i64;
        for step in 0..=steps {
            let t = step as f64 / steps as f64;
            put((x0 + (x1 - x0) * t).round() as i64, (y0 + (y1 - y0) * t).round() as i64, Rgba([255, 255, 255, 255]));
        }
    }
}

/// The count of pixels whose grey differs by `step` or more, and how many were compared.
fn changed_pixels(
    before: &[u8],
    after: &[u8],
    size: (u32, u32),
    bounds: Option<(u32, u32, u32, u32)>,
    step: u8,
) -> (usize, usize) {
    let (left, top, right, bottom) = bounds.unwrap_or((0, 0, size.0, size.1));
    let mut changed = 0;
    for row in top..bottom {
        let from = (row * size.0 + left) as usize;
        let to = (row * size.0 + right) as usize;
        changed += before[from..to]
            .iter()
            .zip(&after[from..to])
            .filter(|(a, b)| a.abs_diff(**b) >= step)
            .count();
    }
    (changed, (((right - left) * (bottom - top)) as usize).max(1))
}

fn window_at<'a>(windows: &'a [WindowEntry], x: f64, y: f64) -> Option<&'a WindowEntry> {
    windows.iter().find(|(_, [left, top, width, height])| {
        *left <= x && x < left + width && *top <= y && y < top + height
    })
}

pub fn target_moved(frame: &Frame, now: &Frame, x: f64, y: f64) -> bool {
    if frame.gray.len() != now.gray.len() || (frame.width, frame.height) != (now.width, now.height) {
        return true;
    }
    // A light dialog over a light page changes too few pixels for the check below.
    if let (Some(before), Some(after)) = (&frame.windows, &now.windows) {
        let (dx, dy) = frame.to_desktop(x, y);
        if window_at(before, dx, dy) != window_at(after, dx, dy) {
            return true;
        }
    }
    let (w, h) = (f64::from(frame.width), f64::from(frame.height));
    let bounds = (
        (x - PATCH_RADIUS).max(0.0) as u32,
        (y - PATCH_RADIUS).max(0.0) as u32,
        (x + PATCH_RADIUS).min(w) as u32,
        (y + PATCH_RADIUS).min(h) as u32,
    );
    if bounds.2 <= bounds.0 || bounds.3 <= bounds.1 {
        return false;
    }
    let (changed, total) = changed_pixels(&frame.gray, &now.gray, (frame.width, frame.height), Some(bounds), LEVEL_STEP);
    changed as f64 / total as f64 > PATCH_CHANGED
}

pub fn unchanged(before: &Frame, after: &Frame) -> bool {
    if before.gray.is_empty() || (before.width, before.height) != (after.width, after.height) {
        return false;
    }
    let (changed, _) = changed_pixels(&before.gray, &after.gray, (before.width, before.height), None, STILL_STEP);
    changed <= STILL_PIXELS
}

/// The screen once it stops moving. `sleep` returns false when the run was stopped.
pub fn settle(
    shoot: &mut dyn FnMut() -> Result<Shot, String>,
    sleep: &mut dyn FnMut(f64) -> bool,
) -> Result<Shot, String> {
    if !sleep(SETTLE_FIRST_S) {
        return shoot();
    }
    let mut shot = shoot()?;
    for _ in 0..SETTLE_STEPS {
        if !sleep(SETTLE_STEP_S) {
            break;
        }
        let following = shoot()?;
        let (changed, total) = changed_pixels(
            &shot.frame.gray,
            &following.frame.gray,
            (shot.frame.width, shot.frame.height),
            None,
            LEVEL_STEP,
        );
        let same_size = (shot.frame.width, shot.frame.height) == (following.frame.width, following.frame.height);
        shot = following;
        if same_size && changed as f64 / total as f64 <= SETTLED {
            break;
        }
    }
    Ok(shot)
}

pub fn zoom(shot: &Shot, region: (f64, f64, f64, f64), budget: Budget) -> Result<RgbaImage, String> {
    let (frame, full) = (&shot.frame, &shot.full);
    let sx = f64::from(full.width()) / f64::from(frame.width);
    let sy = f64::from(full.height()) / f64::from(frame.height);
    let (x0, y0, x1, y1) = region;
    let bounds = (
        (x0.min(f64::from(frame.width)) * sx).max(0.0) as u32,
        (y0.min(f64::from(frame.height)) * sy).max(0.0) as u32,
        ((x1.min(f64::from(frame.width)) * sx) as u32).min(full.width()),
        ((y1.min(f64::from(frame.height)) * sy) as u32).min(full.height()),
    );
    if bounds.2.saturating_sub(bounds.0) < 2 || bounds.3.saturating_sub(bounds.1) < 2 {
        return Err(String::from("region is outside the screenshot."));
    }
    let crop = image::imageops::crop_imm(full, bounds.0, bounds.1, bounds.2 - bounds.0, bounds.3 - bounds.1).to_image();
    let longest = f64::from(crop.width().max(crop.height()));
    let wanted = longest.max(2.0 * (x1 - x0).max(y1 - y0));
    // No more image tokens than a screenshot of that shape, at the size that was counted.
    let sized = sized_by(budget, f64::from(crop.width()), f64::from(crop.height()), None);
    if let Some(sized) = sized.filter(|sized| wanted >= f64::from(sized.0.max(sized.1))) {
        return Ok(image::imageops::resize(&crop, sized.0, sized.1, FilterType::Lanczos3));
    }
    let scale = (if sized.is_some() { wanted } else { wanted.min(f64::from(MAX_EDGE)) }) / longest;
    let size = (
        ((f64::from(crop.width()) * scale).round_ties_even() as u32).max(1),
        ((f64::from(crop.height()) * scale).round_ties_even() as u32).max(1),
    );
    if size == (crop.width(), crop.height()) {
        Ok(crop)
    } else {
        Ok(image::imageops::resize(&crop, size.0, size.1, FilterType::Lanczos3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshots_are_sent_on_the_28_pixel_grid() {
        assert_eq!(fit_size(1920.0, 1080.0, None, None), (1008, 560));
        assert_eq!(fit_size(800.0, 600.0, None, None), (812, 588));
        assert_eq!(fit_size(10.0, 10.0, None, None), (28, 28));
    }

    #[test]
    fn a_patch_that_changed_is_noticed_and_a_still_screen_is_not() {
        let display = Display { index: 1, id: 1, x: 0.0, y: 0.0, width: 280.0, height: 280.0, primary: true };
        let frame = |gray: Vec<u8>| Frame { display: display.clone(), width: 280, height: 280, gray, windows: None, lenient: false };
        let still = frame(vec![10; 280 * 280]);
        assert!(unchanged(&still, &frame(vec![10; 280 * 280])));
        let mut moved = vec![10u8; 280 * 280];
        for row in 80..200 {
            for col in 80..200 {
                moved[row * 280 + col] = 200;
            }
        }
        let moved = frame(moved);
        assert!(!unchanged(&still, &moved));
        assert!(target_moved(&still, &moved, 140.0, 140.0));
        assert!(!target_moved(&still, &frame(vec![10; 280 * 280]), 140.0, 140.0));
    }
}
