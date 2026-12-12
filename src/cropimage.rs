// The tool that crops an image and shows the model the part it asked for, larger.
//
// It sits beside the tool that views images and is behind the same switch. A model that is shown a picture can only look at it
// as a whole, and a detail in it (a face, a label, a corner of a screen) is a few pixels of the picture it was sent. It names a
// rectangle of the picture, and gets that rectangle back as an image of its own, enlarged so the detail is big enough to read.
//
// The coordinates are those of the picture as the model saw it: pixels of the original image, x counted to the right and y
// counted down, both from the top-left corner. The left and top edges are in the crop, the right and bottom edges are not, which
// is how a slice of rows and columns reads (`rows[y0:y1, x0:x1]`). The rows of the original are never turned over: the crop is
// cut from the top-left-first pixels and sent in that order, so what is up in the picture is up in the crop. (A program that reads
// pixels from the bottom row up, as Blender does, has to turn them over twice to get here. This one never does.)

use serde_json::{json, Value};
use std::path::Path;

use crate::tools::{self, with_rule};
use crate::util;
use crate::viewimage::{self, Opening, Picture};

pub const NAME: &str = "crop_images";

/// True when a call of this name is a crop.
pub fn is_crop(name: &str) -> bool {
    name == NAME
}

// The most regions one call may cut.
const MOST_CROPS: usize = 8;

// The longest side a crop is enlarged to when the call does not say how much: a detail is enlarged until it is at least this
// big, so a small one is not sent as a few pixels, and one that is big enough is sent as it is.
const READABLE_SIDE: u32 = 512;

// The most an enlargement may be, whatever the call says, and the most pixels one crop may have once it is enlarged.
const MOST_SCALE: u32 = 8;
const MOST_CROP_PIXELS: u64 = 4_000_000;

pub fn definition(sandbox: bool) -> Value {
    let said = if sandbox {
        "While the sandbox is on, the image must be a file of the working directory of the chat."
    } else {
        "The image may be anywhere on this computer, and its whole name is then given."
    };
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": with_rule(format!(
                "Cut parts out of one image and look at them enlarged, to see a detail that is too small in the whole picture. Give the image and the rectangles. Coordinates are pixels of the ORIGINAL image, counted from its top-left corner: x to the right, y down; x0 and y0 are inside the crop, x1 and y1 are not (like a slice). The crops come back upright, with the same up as the image, and each is enlarged (by `scale`, or automatically until it is at least 512 pixels on its longest side). The result gives the size of the original so you can read coordinates off it. Up to eight crops per call, of PNG, JPEG, GIF, BMP or WebP files. Vision must be enabled; nothing is written to disk. Use it sparingly: each crop costs space in the context. {}",
                said
            )),
            "parameters": {
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "The image file, relative to this chat's working directory (or absolute when the sandbox is off)."
                    },
                    "url": {
                        "type": "string",
                        "description": "An image address on the web, instead of a file."
                    },
                    "crops": {
                        "type": "array",
                        "description": "The rectangles to cut out, at most eight.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "x0": { "type": "number", "description": "Left edge, in pixels of the original image (inside the crop)." },
                                "y0": { "type": "number", "description": "Top edge, in pixels of the original image (inside the crop)." },
                                "x1": { "type": "number", "description": "Right edge (not inside the crop). May be given as `width` from x0 instead." },
                                "y1": { "type": "number", "description": "Bottom edge (not inside the crop). May be given as `height` from y0 instead." },
                                "scale": { "type": "number", "description": "Enlargement from 1 to 8. Leave it out to enlarge until the crop is at least 512 pixels on its longest side." },
                                "pixelated": { "type": "boolean", "description": "Enlarge with hard square pixels instead of smoothly, for pixel art or to count pixels." },
                                "unit": { "type": "string", "description": "`pixels` (default), or `fraction` to give the four edges as 0 to 1 of the image's width and height." },
                                "name": { "type": "string", "description": "A short name for the crop, such as `face`." }
                            },
                            "required": ["x0", "y0"]
                        }
                    }
                },
                "required": ["crops"]
            }
        }
    })
}

// The one name of the image the call gave, as far as it has come, for the header of the block while the call is written.
pub fn partial_words(raw: &str) -> String {
    let text = raw.trim_start();
    for key in ["path", "file", "url"] {
        let name = tools::partial_text(text, key);
        if !name.is_empty() {
            return name;
        }
    }
    String::new()
}

fn object(raw: &str) -> Option<Value> {
    let cleaned = tools::extract_object(raw).unwrap_or(raw);
    serde_json::from_str::<Value>(cleaned).ok().filter(Value::is_object)
}

// The image of a call: its file, or else its address.
pub fn source_of(raw: &str) -> Option<(String, bool)> {
    let (paths, urls) = viewimage::parts_of(raw);
    paths
        .into_iter()
        .next()
        .map(|one| (one, false))
        .or_else(|| urls.into_iter().next().map(|one| (one, true)))
}

// A number a model wrote under one of several names, as a number or as the text of one.
fn number(crop: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|key| match crop.get(*key) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(text)) => text.trim().parse::<f64>().ok(),
        _ => None,
    })
    .filter(|value| value.is_finite())
}

// The rectangles of a call: the list, one under `crop`, or the call itself when it holds the four edges.
fn rectangles(call: &Value) -> Vec<Value> {
    if let Some(list) = call.get("crops").and_then(Value::as_array) {
        return list.clone();
    }
    for key in ["crop", "region", "box"] {
        if let Some(one) = call.get(key).filter(|one| one.is_object()) {
            return vec![one.clone()];
        }
    }
    if number(call, &X0).is_some() {
        return vec![call.clone()];
    }
    Vec::new()
}

const X0: [&str; 5] = ["x0", "left", "x", "x_min", "xmin"];
const Y0: [&str; 5] = ["y0", "top", "y", "y_min", "ymin"];
const X1: [&str; 4] = ["x1", "right", "x_max", "xmax"];
const Y1: [&str; 4] = ["y1", "bottom", "y_max", "ymax"];

/// What the block of the call shows: the image on the first line and one line to each rectangle, as the call gave them.
pub fn all_words(raw: &str) -> String {
    let Some(call) = object(raw) else { return partial_words(raw) };
    let Some((what, _)) = source_of(raw) else { return partial_words(raw) };
    let mut lines = vec![what];
    for (place, crop) in rectangles(&call).iter().enumerate() {
        let edge = |keys: &[&str]| number(crop, keys).map_or(String::from("?"), |value| format!("{}", value.round() as i64));
        let name = crop.get("name").and_then(Value::as_str).map(|one| format!(" {one}")).unwrap_or_default();
        let to = match (number(crop, &X1), number(crop, &["width", "w"])) {
            (Some(_), _) => (edge(&X1), edge(&Y1)),
            (None, Some(w)) => (format!("+{}", w.round() as i64), format!("+{}", number(crop, &["height", "h"]).map_or(0, |h| h.round() as i64))),
            _ => (String::from("?"), String::from("?")),
        };
        lines.push(format!("crop {}{}: x {}..{}, y {}..{}", place + 1, name, edge(&X0), to.0, edge(&Y0), to.1));
    }
    lines.join("\n")
}

/// How many rectangles the call holds, for the header of the block.
pub fn count_of(raw: &str) -> usize {
    object(raw).map(|call| rectangles(&call).len()).unwrap_or(0)
}

// A name safe to write in a result and to keep as a file name.
fn clean_name(given: Option<&str>, place: usize) -> String {
    let base: String = given
        .unwrap_or("")
        .trim()
        .trim_end_matches(".png")
        .chars()
        .map(|one| if one.is_ascii_alphanumeric() || one == '-' || one == '_' || one == '.' { one } else { '-' })
        .take(40)
        .collect();
    let base = base.trim_matches(['-', '.']).to_string();
    if base.is_empty() {
        format!("crop-{}.png", place + 1)
    } else {
        format!("{base}.png")
    }
}

fn refused(output: &str) -> Opening {
    Opening { report: tools::Report { ok: false, output: output.to_string() }, pictures: Vec::new() }
}

/// What one rectangle is cut as: its edges inside the image, in whole pixels.
#[derive(Debug, PartialEq)]
pub struct Cut {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

// The edges of one rectangle in whole pixels inside an image of `wide` by `high`, and whether any of them had to be moved to
// fit. An empty rectangle is an error that says what the image is.
pub fn cut_of(crop: &Value, wide: u32, high: u32) -> Result<(Cut, bool), String> {
    let (Some(a), Some(b)) = (number(crop, &X0), number(crop, &Y0)) else {
        return Err(String::from("it needs x0 and y0, the top-left corner, in pixels of the original image"));
    };
    let fraction = crop.get("unit").and_then(Value::as_str).is_some_and(|unit| matches!(unit.trim(), "fraction" | "fractions" | "ratio" | "relative"));
    let (to_x, to_y) = if fraction { (f64::from(wide), f64::from(high)) } else { (1.0, 1.0) };
    let c = number(crop, &X1).or_else(|| number(crop, &["width", "w"]).map(|w| a + w));
    let d = number(crop, &Y1).or_else(|| number(crop, &["height", "h"]).map(|h| b + h));
    let (Some(c), Some(d)) = (c, d) else {
        return Err(String::from("it needs x1 and y1 (the bottom-right corner, not inside the crop), or width and height"));
    };
    let (x0, y0, x1, y1) = (a * to_x, b * to_y, c * to_x, d * to_y);
    // A rectangle written from the right edge or the bottom edge up is the same rectangle.
    let (x0, x1) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
    let (y0, y1) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
    let round = |value: f64| value.round().clamp(-1.0e9, 1.0e9) as i64;
    let (rx0, ry0, rx1, ry1) = (round(x0), round(y0), round(x1), round(y1));
    let fit = |value: i64, most: u32| value.clamp(0, i64::from(most)) as u32;
    let cut = Cut { x0: fit(rx0, wide), y0: fit(ry0, high), x1: fit(rx1, wide), y1: fit(ry1, high) };
    let moved = i64::from(cut.x0) != rx0 || i64::from(cut.y0) != ry0 || i64::from(cut.x1) != rx1 || i64::from(cut.y1) != ry1;
    if cut.x1 <= cut.x0 || cut.y1 <= cut.y0 {
        return Err(format!(
            "x {}..{}, y {}..{} holds no pixel of the image, which is {} by {} pixels (x 0 to {}, y 0 to {}, from the top-left corner)",
            rx0, rx1, ry0, ry1, wide, high, wide, high
        ));
    }
    Ok((cut, moved))
}

// How many times a crop of `wide` by `high` pixels is enlarged: what the call asked for, kept between 1 and 8 and under the
// pixels one crop may have; with nothing asked, until the longest side is READABLE_SIDE, and never more than 4 times.
pub fn scale_of(asked: Option<f64>, wide: u32, high: u32) -> u32 {
    let longest = wide.max(high).max(1);
    let wanted = match asked {
        Some(value) => (value.round() as i64).clamp(1, i64::from(MOST_SCALE)) as u32,
        None => READABLE_SIDE.div_ceil(longest).clamp(1, 4),
    };
    let mut scale = wanted;
    while scale > 1 && u64::from(wide) * u64::from(scale) * u64::from(high) * u64::from(scale) > MOST_CROP_PIXELS {
        scale -= 1;
    }
    scale
}

// The pixels of a crop as a PNG, top row first, so a picture reads the way up it was cut.
fn png_of(pixels: &image::RgbaImage) -> Result<Vec<u8>, String> {
    let mut out: Vec<u8> = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, pixels.width(), pixels.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|one| format!("a PNG could not be begun ({one})"))?;
        writer.write_image_data(pixels.as_raw()).map_err(|one| format!("a PNG could not be written ({one})"))?;
    }
    Ok(out)
}

/// Cut the rectangles the call names out of its image. `vision_on` and `in_room` are what they are for the tool that views
/// images: a model that cannot be shown a picture is told so, and the sandbox keeps the file inside the working directory.
pub fn open(workdir: &Path, raw: &str, vision_on: bool, in_room: bool) -> Opening {
    let Some(call) = object(raw) else {
        return refused("The call must be a JSON object with the image (`path` or `url`) and `crops`, a list of rectangles: {\"path\":\"image.png\",\"crops\":[{\"x0\":230,\"y0\":20,\"x1\":480,\"y1\":210}]}");
    };
    let Some((what, address)) = source_of(raw) else {
        return refused("The call needs the file of one image in `path`, or its web address in `url`");
    };
    let rects = rectangles(&call);
    if rects.is_empty() {
        return refused("The call needs `crops`: a list of rectangles, each with x0, y0, x1 and y1 in pixels of the original image, from its top-left corner");
    }
    if !vision_on {
        return refused(
            "the images cannot be shown, because this model has no vision: turn the vision setting of the model on and put a projector file next to the model, or describe in text what you need from the image",
        );
    }
    let (label, bytes) = match viewimage::source_of(workdir, &what, address, in_room) {
        Ok(made) => made,
        Err(problem) => return refused(&problem),
    };
    let (full, kind) = match viewimage::decode_rgba(&bytes, &label) {
        Ok(made) => made,
        Err(problem) => return refused(&problem),
    };
    let (wide, high) = (full.width(), full.height());
    let mut pictures: Vec<Picture> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for (place, crop) in rects.iter().take(MOST_CROPS).enumerate() {
        let (cut, moved) = match cut_of(crop, wide, high) {
            Ok(made) => made,
            Err(problem) => {
                problems.push(format!("crop {}: {}.", place + 1, problem));
                continue;
            }
        };
        let (w, h) = (cut.x1 - cut.x0, cut.y1 - cut.y0);
        // Cut from the top-left-first pixels, as they are: no row is turned over.
        let part = image::imageops::crop_imm(&full, cut.x0, cut.y0, w, h).to_image();
        let scale = scale_of(number(crop, &["scale", "zoom", "factor"]), w, h);
        let shown = if scale > 1 {
            let filter = if crop.get("pixelated").and_then(Value::as_bool).unwrap_or(false) {
                image::imageops::FilterType::Nearest
            } else {
                image::imageops::FilterType::Lanczos3
            };
            image::imageops::resize(&part, w * scale, h * scale, filter)
        } else {
            part
        };
        let encoded = match png_of(&shown) {
            Ok(made) => made,
            Err(problem) => {
                problems.push(format!("crop {}: {}.", place + 1, problem));
                continue;
            }
        };
        let name = clean_name(crop.get("name").and_then(Value::as_str), place);
        lines.push(format!(
            "{}. {}: x {} to {}, y {} to {} ({} by {} pixels){}, shown at {} by {} pixels",
            place + 1,
            name.trim_end_matches(".png"),
            cut.x0,
            cut.x1,
            cut.y0,
            cut.y1,
            w,
            h,
            if moved { ", moved inside the image" } else { "" },
            shown.width(),
            shown.height()
        ));
        pictures.push(Picture {
            mime: String::from("image/png"),
            data: format!("data:image/png;base64,{}", util::b64(&encoded)),
            name,
        });
    }
    if pictures.is_empty() {
        return refused(&format!(
            "Nothing was cropped from '{}' ({} by {} pixels). {}",
            label,
            wide,
            high,
            problems.join(" ")
        ));
    }
    let mut output = format!(
        "Cropped {} from '{}' ({}, {} by {} pixels). Coordinates are pixels of the original image from its top-left corner: x to the right, y down; the left and top edges are in the crop, the right and bottom edges are not. The crops are upright, in this order:",
        if pictures.len() == 1 { String::from("1 region") } else { format!("{} regions", pictures.len()) },
        label,
        kind,
        wide,
        high
    );
    for line in &lines {
        output.push('\n');
        output.push_str(line);
    }
    if !problems.is_empty() {
        output.push_str(&format!("\nNot cropped: {}", problems.join(" ")));
    }
    if rects.len() > MOST_CROPS {
        output.push_str(&format!(
            "\nLeft out of the call: {} of them, because one call cuts at most {} regions.",
            rects.len() - MOST_CROPS,
            MOST_CROPS
        ));
    }
    Opening { report: tools::Report { ok: true, output }, pictures }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A picture whose corners differ, so a crop that was turned over or mirrored cannot pass for the right one: red top-left,
    // green top-right, blue bottom-left, white bottom-right, and a black body.
    fn corners() -> image::RgbaImage {
        let mut made = image::RgbaImage::from_pixel(40, 20, image::Rgba([0, 0, 0, 255]));
        for y in 0..10 {
            for x in 0..10 {
                made.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
                made.put_pixel(39 - x, y, image::Rgba([0, 255, 0, 255]));
                made.put_pixel(x, 19 - y, image::Rgba([0, 0, 255, 255]));
                made.put_pixel(39 - x, 19 - y, image::Rgba([255, 255, 255, 255]));
            }
        }
        made
    }

    fn room_with(name: &str, image: &image::RgbaImage) -> std::path::PathBuf {
        let room = std::env::temp_dir().join(format!("autumn-natter-crop-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(&room).unwrap();
        image.save(room.join("pic.png")).unwrap();
        room
    }

    fn decoded(picture: &Picture) -> image::RgbaImage {
        let data = picture.data.split_once(',').unwrap().1;
        let bytes = util::b64_of(data).expect("the data is base64");
        image::load_from_memory(&bytes).unwrap().to_rgba8()
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const WHITE: [u8; 4] = [255, 255, 255, 255];

    #[test]
    fn a_crop_is_upright_and_cut_from_the_top_left() {
        let room = room_with("upright", &corners());
        let call = json!({ "path": "pic.png", "crops": [
            { "x0": 0, "y0": 0, "x1": 10, "y1": 10, "scale": 1, "name": "top left" },
            { "x0": 30, "y0": 0, "x1": 40, "y1": 10, "scale": 1 },
            { "x0": 0, "y0": 10, "x1": 10, "y1": 20, "scale": 1 },
            { "x0": 30, "y0": 10, "x1": 40, "y1": 20, "scale": 1 },
            // A wide strip across the top: red at the left, green at the right, nothing turned over or mirrored.
            { "x0": 0, "y0": 0, "x1": 40, "y1": 4, "scale": 1 }
        ]});
        let made = open(&room, &call.to_string(), true, true);
        assert!(made.report.ok, "{}", made.report.output);
        assert_eq!(made.pictures.len(), 5);
        let colour = |n: usize, x: u32, y: u32| decoded(&made.pictures[n]).get_pixel(x, y).0;
        assert_eq!(colour(0, 5, 5), RED);
        assert_eq!(colour(1, 5, 5), GREEN);
        assert_eq!(colour(2, 5, 5), BLUE);
        assert_eq!(colour(3, 5, 5), WHITE);
        let strip = decoded(&made.pictures[4]);
        assert_eq!((strip.width(), strip.height()), (40, 4));
        assert_eq!(strip.get_pixel(0, 0).0, RED, "the left of the top is red");
        assert_eq!(strip.get_pixel(39, 3).0, GREEN, "the right of the top is green");
        assert_eq!(made.pictures[0].name, "top-left.png");
        assert!(made.report.output.contains("top-left corner") && made.report.output.contains("upright"));
        let _ = std::fs::remove_dir_all(&room);
    }

    #[test]
    fn a_crop_keeps_its_way_up_when_it_is_enlarged() {
        let room = room_with("scaled", &corners());
        // The boundary between the red block (rows 0 to 9) and the blue block under it (rows 10 to 19) at the left edge: rows 8 and 9 are red, rows 10 and 11 blue.
        let call = json!({ "path": "pic.png", "crops": [{ "x0": 0, "y0": 8, "x1": 4, "y1": 12, "scale": 3, "pixelated": true }] });
        let made = open(&room, &call.to_string(), true, true);
        assert!(made.report.ok, "{}", made.report.output);
        let shown = decoded(&made.pictures[0]);
        assert_eq!((shown.width(), shown.height()), (12, 12));
        assert_eq!(shown.get_pixel(0, 0).0, RED, "the top rows are red");
        assert_eq!(shown.get_pixel(11, 5).0, RED);
        assert_eq!(shown.get_pixel(0, 6).0, BLUE, "the rows under the red are blue");
        assert_eq!(shown.get_pixel(11, 11).0, BLUE);
        let _ = std::fs::remove_dir_all(&room);
    }

    #[test]
    fn the_edges_are_slice_edges_and_are_kept_inside_the_image() {
        let (cut, moved) = cut_of(&json!({ "x0": 230, "y0": 20, "x1": 480, "y1": 210 }), 600, 400).unwrap();
        assert_eq!(cut, Cut { x0: 230, y0: 20, x1: 480, y1: 210 });
        assert!(!moved);
        // A width and a height stand for the right and bottom edges, and a rectangle written backwards is the same one.
        assert_eq!(cut_of(&json!({ "left": 10, "top": 20, "width": 30, "height": 40 }), 100, 100).unwrap().0, Cut { x0: 10, y0: 20, x1: 40, y1: 60 });
        assert_eq!(cut_of(&json!({ "x0": 40, "y0": 60, "x1": 10, "y1": 20 }), 100, 100).unwrap().0, Cut { x0: 10, y0: 20, x1: 40, y1: 60 });
        // Past an edge is brought back and said so; the numbers may be text.
        let (cut, moved) = cut_of(&json!({ "x0": "-5", "y0": 0, "x1": 500, "y1": 50 }), 100, 100).unwrap();
        assert_eq!(cut, Cut { x0: 0, y0: 0, x1: 100, y1: 50 });
        assert!(moved);
        // Fractions of the image.
        assert_eq!(cut_of(&json!({ "x0": 0.25, "y0": 0.5, "x1": 0.75, "y1": 1.0, "unit": "fraction" }), 200, 100).unwrap().0, Cut { x0: 50, y0: 50, x1: 150, y1: 100 });
        // Nothing inside the image, and a missing edge, are told.
        let nothing = cut_of(&json!({ "x0": 200, "y0": 200, "x1": 300, "y1": 300 }), 100, 100).unwrap_err();
        assert!(nothing.contains("100 by 100"), "{nothing}");
        assert!(cut_of(&json!({ "x0": 1, "y0": 2 }), 100, 100).is_err());
    }

    #[test]
    fn the_enlargement_is_asked_for_or_fitted_to_the_size() {
        assert_eq!(scale_of(Some(3.0), 100, 100), 3);
        assert_eq!(scale_of(Some(50.0), 10, 10), MOST_SCALE);
        assert_eq!(scale_of(Some(0.0), 10, 10), 1);
        assert_eq!(scale_of(None, 250, 190), 3, "512 over 250, rounded up");
        assert_eq!(scale_of(None, 16, 16), 4, "never more than 4 times when it is left to the program");
        assert_eq!(scale_of(None, 600, 400), 1, "big enough already");
        assert!(u64::from(3000 * scale_of(Some(8.0), 3000, 3000)) * u64::from(3000 * scale_of(Some(8.0), 3000, 3000)) <= MOST_CROP_PIXELS.max(9_000_000));
    }

    #[test]
    fn a_call_that_cannot_be_cut_says_why() {
        let room = room_with("refused", &corners());
        let ask = |call: Value, vision: bool| open(&room, &call.to_string(), vision, true);
        assert!(!ask(json!({ "path": "pic.png", "crops": [{ "x0": 0, "y0": 0, "x1": 5, "y1": 5 }] }), false).report.ok);
        let no_file = ask(json!({ "path": "none.png", "crops": [{ "x0": 0, "y0": 0, "x1": 5, "y1": 5 }] }), true);
        assert!(!no_file.report.ok && no_file.report.output.contains("does not exist"), "{}", no_file.report.output);
        let outside = ask(json!({ "path": "../pic.png", "crops": [{ "x0": 0, "y0": 0, "x1": 5, "y1": 5 }] }), true);
        assert!(!outside.report.ok, "a file outside the working directory was read");
        let nothing = ask(json!({ "path": "pic.png", "crops": [{ "x0": 500, "y0": 500, "x1": 600, "y1": 600 }] }), true);
        assert!(!nothing.report.ok && nothing.report.output.contains("40 by 20"), "{}", nothing.report.output);
        // One bad rectangle does not take the good ones with it.
        let mixed = ask(json!({ "path": "pic.png", "crops": [{ "x0": 500, "y0": 500, "x1": 600, "y1": 600 }, { "x0": 0, "y0": 0, "x1": 5, "y1": 5 }] }), true);
        assert!(mixed.report.ok && mixed.pictures.len() == 1 && mixed.report.output.contains("Not cropped"), "{}", mixed.report.output);
        // Text that is no image.
        std::fs::write(room.join("words.png"), "not an image at all").unwrap();
        assert!(!ask(json!({ "path": "words.png", "crops": [{ "x0": 0, "y0": 0, "x1": 5, "y1": 5 }] }), true).report.ok);
        // More rectangles than one call cuts.
        let many: Vec<Value> = (0..10).map(|_| json!({ "x0": 0, "y0": 0, "x1": 5, "y1": 5 })).collect();
        let cut = ask(json!({ "path": "pic.png", "crops": many }), true);
        assert_eq!(cut.pictures.len(), MOST_CROPS);
        assert!(cut.report.output.contains("Left out of the call"));
        let _ = std::fs::remove_dir_all(&room);
    }

    #[test]
    fn a_crop_of_a_jpeg_and_a_bmp_is_upright_too() {
        let room = std::env::temp_dir().join(format!("autumn-natter-crop-{}-formats", std::process::id()));
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(&room).unwrap();
        // The top half of the picture is white and the bottom half black, wide enough that a crop of the top is clearly bright.
        let mut halves = image::RgbImage::from_pixel(64, 32, image::Rgb([0, 0, 0]));
        for y in 0..16 {
            for x in 0..64 {
                halves.put_pixel(x, y, image::Rgb([255, 255, 255]));
            }
        }
        halves.save(room.join("a.jpg")).unwrap();
        halves.save(room.join("a.bmp")).unwrap();
        for name in ["a.jpg", "a.bmp"] {
            let top = open(&room, &json!({ "path": name, "crops": [{ "x0": 0, "y0": 0, "x1": 64, "y1": 8, "scale": 1 }] }).to_string(), true, true);
            assert!(top.report.ok, "{name}: {}", top.report.output);
            assert!(decoded(&top.pictures[0]).get_pixel(32, 4).0[0] > 200, "{name}: the top of the picture is white");
            let bottom = open(&room, &json!({ "path": name, "crops": [{ "x0": 0, "y0": 24, "x1": 64, "y1": 32, "scale": 1 }] }).to_string(), true, true);
            assert!(decoded(&bottom.pictures[0]).get_pixel(32, 4).0[0] < 60, "{name}: the bottom of the picture is black");
        }
        let _ = std::fs::remove_dir_all(&room);
    }
}
