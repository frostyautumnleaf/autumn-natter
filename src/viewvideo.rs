// The tool that shows the model a video or a moving image, as one sheet of frames.
//
// Most models read pictures and not videos, and one that takes frames out by itself looks at them one by one, each at the price
// of a whole picture. This tool takes the frames and puts them together on one numbered sheet (see `sheet`), each with its time
// under it, so a single look shows what happens. The call says how many frames it wants or how far apart, from which second to
// which, and how large; with nothing said, a dozen frames are spread over the whole length.
//
// A moving GIF, WebP or PNG is read by the program itself. Every other video is read by `ffmpeg`, and the call says so when the
// computer has none. Frames that lie close together come out of one run of `ffmpeg` over that stretch, and frames that lie far
// apart are each sought by a run of their own, so an hour of video is never read to show twelve moments of it. The time under
// a frame is the one the video gives that frame, not the one that was asked for.
//
// The file may be named by its path, by its address, or by the name of a video the user attached to the chat: those are kept
// where no tool can reach, so the engine hands them over by name.

use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use image::{AnimationDecoder, RgbImage, RgbaImage};
use serde_json::{json, Value};

use crate::editfile;
use crate::media::captions::time_of;
use crate::media::probe;
use crate::media::source::{self, Kind};
use crate::sheet::{self, Cell};
use crate::tools;
use crate::util;
use crate::viewimage::{self, whole_number, Opening};

pub const NAME: &str = "view_video";

// How long a look may take when the settings name no limit for a call.
pub const LONGEST: Duration = Duration::from_secs(180);

// The frames of a call that names none, the most of a call that names only their distance, and the most of any call.
const USUAL_FRAMES: usize = 12;
const MOST_APART: usize = sheet::MOST_CELLS;
const MOST_FRAMES: usize = 72;

// The most bytes of a video from the web, and of a moving image, which is held in memory.
const MOST_BYTES: u64 = 256 * 1024 * 1024;
const MOST_MOVING_BYTES: u64 = 64 * 1024 * 1024;

// The most pixels of one frame of a moving image.
const MOST_PIXELS: u64 = 40_000_000;

// Frames at most this many seconds apart are taken by one run of `ffmpeg` that reads the whole stretch.
const NEAR: f64 = 1.0;

// A stream made for broadcasting has no table of its key frames, and a search in it may land behind the wanted second. The
// reading starts this many seconds earlier there, and what comes before the wanted second is passed over.
const LEAD: f64 = 12.0;
const STREAMS: [&str; 7] = ["ts", "m2ts", "mts", "mpg", "mpeg", "vob", "m2v"];

pub fn definition(sandbox: bool) -> Value {
    let path_said = if sandbox {
        "The video, relative to the working directory, or the name of a video the user attached. The sandbox is on: only files in that directory can be opened."
    } else {
        "The video, anywhere on this computer: relative to the working directory, or by full path. Or the name of a video the user attached."
    };
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": format!("See what happens in a video or a moving GIF, WebP or PNG. Frames of it are put together on one numbered sheet, each with its time, so one call shows the movement; never take frames out and look at them one at a time. By default {USUAL_FRAMES} frames are spread over the whole length. Look at the whole first, then closer at a part with `from` and `to`. Give `path` or `url`. Needs a model with vision."),
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": path_said },
                    "url": { "type": "string", "description": "Address of the video file itself, instead of a path; not of a page that plays it." },
                    "frames": { "type": "integer", "description": format!("How many frames, 1 to {MOST_FRAMES}. Spread evenly from `from` to `to`, unless a distance is given.") },
                    "every": { "type": "number", "description": "Distance between two frames in seconds, such as 0.5." },
                    "step": { "type": "integer", "description": "Distance between two frames counted in frames of the video: 1 takes every frame, 10 every tenth. Instead of `every`." },
                    "from": { "type": "number", "description": "Second to begin at. Default 0." },
                    "to": { "type": "number", "description": "Second to end at. Default the end." },
                    "width": { "type": "integer", "description": "Width of each frame on the sheet, in pixels. By default, as large as fits; fewer frames are larger." },
                    "columns": { "type": "integer", "description": "Frames in a row of the sheet." },
                    "label_place": { "type": "string", "enum": sheet::PLACES, "description": "Number and time under the frames (default), in the corner of each, or nowhere." }
                }
            }
        }
    })
}

// ---------------------------------------------------------------- the call

// What a call asks for. A distance in frames goes before one in seconds when a call gives both.
#[derive(Clone, Copy, Debug, Default)]
struct Ask {
    from: Option<f64>,
    to: Option<f64>,
    frames: Option<usize>,
    every: Option<f64>,
    step: Option<u32>,
    layout: sheet::Ask,
}

// A number of seconds: a number, or a text such as `90`, `1:30` or `2.5s`.
fn seconds(call: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|key| match call.get(*key) {
            Some(Value::Number(one)) => one.as_f64(),
            Some(Value::String(text)) => time_of(text.trim().trim_end_matches(['s', ' '])),
            _ => None,
        })
        .filter(|value| value.is_finite() && *value >= 0.0)
}

fn ask_of(call: &Value) -> Ask {
    Ask {
        from: seconds(call, &["from", "start"]),
        to: seconds(call, &["to", "end"]),
        frames: whole_number(call, &["frames", "count"]).map(|one| (one as usize).min(MOST_FRAMES)),
        every: seconds(call, &["every", "interval"]).filter(|one| *one > 0.0),
        step: whole_number(call, &["step"]),
        layout: viewimage::layout_of(call),
    }
}

fn object(raw: &str) -> Option<Value> {
    let cleaned = tools::extract_object(raw).unwrap_or(raw);
    serde_json::from_str::<Value>(cleaned).ok().filter(Value::is_object)
}

// The one video of a call, and whether it is an address.
fn source_of(raw: &str) -> Option<(String, bool)> {
    let (paths, urls) = viewimage::parts_of(raw);
    paths.into_iter().next().map(|one| (one, false)).or_else(|| urls.into_iter().next().map(|one| (one, true)))
}

/// What the block of the call shows: the video on the first line, and what was asked of it under that.
pub fn words(raw: &str) -> String {
    let (Some(call), Some((what, _))) = (object(raw), source_of(raw)) else {
        return viewimage::partial_words(raw);
    };
    let ask = ask_of(&call);
    let mut lines = vec![what];
    if let Some(frames) = ask.frames {
        lines.push(if frames == 1 { String::from("1 frame") } else { format!("{frames} frames") });
    }
    match (ask.step, ask.every) {
        (Some(1), _) => lines.push(String::from("every frame")),
        (Some(step), _) => lines.push(format!("every {step} frames")),
        (None, Some(every)) => lines.push(format!("every {} s", short(every))),
        (None, None) => {}
    }
    match (ask.from, ask.to) {
        (Some(from), Some(to)) => lines.push(format!("{} to {}", clock(from), clock(to))),
        (Some(from), None) => lines.push(format!("from {}", clock(from))),
        (None, Some(to)) => lines.push(format!("up to {}", clock(to))),
        (None, None) => {}
    }
    lines.join("\n")
}

// A number without the noughts at its end.
fn short(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

// A second of a video as a person reads it: `3.25 s` in the first minute, `1:03.25` after it.
fn clock(at: f64) -> String {
    let hundredths = (at * 100.0).round() as u64;
    let tail = |value: u64| {
        let part = value % 100;
        if part == 0 { String::new() } else { format!(".{part:02}").trim_end_matches('0').to_string() }
    };
    let whole = hundredths / 100;
    if whole < 60 {
        format!("{whole}{} s", tail(hundredths))
    } else if whole < 3600 {
        format!("{}:{:02}{}", whole / 60, whole % 60, tail(hundredths))
    } else {
        format!("{}:{:02}:{:02}{}", whole / 3600, whole / 60 % 60, whole % 60, tail(hundredths))
    }
}

// ---------------------------------------------------------------- which frames

// What a call leaves out at the distance it asked for: how many frames, and the second at which the next call goes on.
type Rest = Option<(usize, f64)>;

// The frames to take out of a video whose frames follow each other evenly: the first second, the distance, how many, and how
// many more there would be at that distance. `step` is set when the distance was counted in frames.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    from: f64,
    apart: f64,
    count: usize,
    step: Option<u32>,
    left: usize,
}

impl Plan {
    fn rest(&self) -> Rest {
        (self.left > 0).then(|| (self.left, self.from + self.count as f64 * self.apart))
    }
}

// The stretch a call names inside a video of this length, whose last frame begins at `last`.
fn stretch(ask: &Ask, whole: f64, last: f64) -> Result<(f64, f64), String> {
    let from = ask.from.unwrap_or(0.0);
    if from > 0.0 && from >= whole {
        return Err(format!("`from` is {}, but the video ends at {}.", clock(from), clock(whole)));
    }
    if ask.to.is_some_and(|to| to < from) {
        return Err(String::from("`to` must not come before `from`."));
    }
    let from = from.min(last);
    Ok((from, ask.to.unwrap_or(last).min(last).max(from)))
}

fn plan(ask: &Ask, whole: f64, fps: f64, most: usize) -> Result<Plan, String> {
    let frame = 1.0 / fps;
    let (from, to) = stretch(ask, whole, (whole - frame).max(0.0))?;
    let held = |apart: f64| ((to - from) / apart + 1.0e-6).floor() as usize + 1;
    let distance = match (ask.step, ask.every) {
        (Some(step), _) => Some(f64::from(step) * frame),
        (None, Some(every)) => Some(every.max(frame)),
        (None, None) => None,
    };
    if let Some(apart) = distance {
        let there = held(apart);
        let count = there.min(ask.frames.unwrap_or(MOST_APART)).min(most);
        return Ok(Plan { from, apart, count, step: ask.step, left: there - count });
    }
    let count = ask.frames.unwrap_or(USUAL_FRAMES).min(most).min(held(frame)).max(1);
    if count == 1 {
        // One frame is the one asked for, or the middle of the stretch when the call named no second.
        let at = if ask.from.is_some() { from } else { (from + to) / 2.0 };
        return Ok(Plan { from: at, apart: frame, count, step: None, left: 0 });
    }
    Ok(Plan { from, apart: (to - from) / (count - 1) as f64, count, step: None, left: 0 })
}

// The same for a moving image, whose frames may each stand for a time of their own: which of them to take, and what is left
// out. Spread frames are spread over the frames and not over the time, so one that stands still for long is shown once.
fn picks(ask: &Ask, starts: &[f64], whole: f64, most: usize) -> Result<(Vec<usize>, Rest), String> {
    let last = starts.last().copied().unwrap_or(0.0);
    let (from, to) = stretch(ask, whole, last)?;
    let shown = |at: f64| starts.partition_point(|one| *one <= at + 1.0e-6).saturating_sub(1);
    let (low, high) = (shown(from), shown(to));
    let mut found: Vec<usize> = match (ask.step, ask.every) {
        (Some(step), _) => (low..=high).step_by(step as usize).collect(),
        (None, Some(every)) => {
            let mut made: Vec<usize> = (0..)
                .map(|place| from + f64::from(place) * every.max(0.001))
                .take_while(|at| *at <= to + 1.0e-6)
                .map(shown)
                .collect();
            made.dedup();
            made
        }
        (None, None) => {
            let count = ask.frames.unwrap_or(USUAL_FRAMES).min(most).min(high - low + 1).max(1);
            return Ok((
                match count {
                    1 if ask.from.is_some() => vec![low],
                    1 => vec![(low + high) / 2],
                    _ => (0..count).map(|place| low + (place * (high - low) + (count - 1) / 2) / (count - 1)).collect(),
                },
                None,
            ));
        }
    };
    let behind = found.split_off(found.len().min(ask.frames.unwrap_or(MOST_APART).min(most)));
    let rest = behind.first().map(|next| (behind.len(), starts[*next]));
    Ok((found, rest))
}

// ---------------------------------------------------------------- moving images

/// Whether these are the bytes of a moving image: a GIF, a WebP or a PNG of more than one frame. Nothing is decoded for it.
pub fn moves(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"GIF8") {
        return delays_of_gif(bytes, 2).is_ok_and(|one| one.len() > 1);
    }
    if bytes.starts_with(b"\x89PNG") {
        return image::codecs::png::PngDecoder::new(Cursor::new(bytes)).is_ok_and(|one| one.is_apng().unwrap_or(false));
    }
    if bytes.starts_with(b"RIFF") {
        return image_webp::WebPDecoder::new(Cursor::new(bytes)).is_ok_and(|one| one.is_animated() && one.num_frames() > 1);
    }
    false
}

// How long a frame is shown, in seconds. A frame that asks for a hundredth of a second or less is shown for a tenth, which is
// what every browser does with it.
fn shown_for(millis: f64) -> f64 {
    if millis <= 10.0 { 0.1 } else { millis / 1000.0 }
}

fn delays_of_gif(bytes: &[u8], most: usize) -> Result<Vec<f64>, String> {
    let mut options = gif::DecodeOptions::new();
    options.skip_frame_decoding(true);
    let mut reader = options.read_info(Cursor::new(bytes)).map_err(|one| one.to_string())?;
    let mut out: Vec<f64> = Vec::new();
    // A file that breaks off keeps the frames before the break.
    while out.len() < most {
        match reader.next_frame_info() {
            Ok(Some(frame)) => out.push(shown_for(f64::from(frame.delay) * 10.0)),
            _ => break,
        }
    }
    Ok(out)
}

type Frames<'a> = Box<dyn Iterator<Item = (f64, RgbaImage)> + 'a>;

// The frames of a moving image one after another, each whole, with the seconds it is shown for. They end where the file does,
// or where it is broken.
fn frames_of(bytes: &[u8]) -> Result<Frames<'_>, String> {
    fn of_image(frames: image::Frames<'_>) -> Frames<'_> {
        Box::new(frames.map_while(Result::ok).map(|frame| {
            let (top, bottom) = frame.delay().numer_denom_ms();
            (shown_for(f64::from(top) / f64::from(bottom.max(1))), frame.into_buffer())
        }))
    }
    if bytes.starts_with(b"GIF8") {
        let reader = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).map_err(|one| one.to_string())?;
        return Ok(of_image(reader.into_frames()));
    }
    if bytes.starts_with(b"\x89PNG") {
        let reader = image::codecs::png::PngDecoder::new(Cursor::new(bytes)).and_then(|one| one.apng()).map_err(|one| one.to_string())?;
        return Ok(of_image(reader.into_frames()));
    }
    let mut reader = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|one| one.to_string())?;
    let (wide, high) = reader.dimensions();
    let mut held = vec![0u8; reader.output_buffer_size().ok_or_else(|| String::from("it is too large"))?];
    Ok(Box::new(std::iter::from_fn(move || {
        let millis = reader.read_frame(&mut held).ok()?;
        let full = if reader.has_alpha() {
            RgbaImage::from_raw(wide, high, held.clone())
        } else {
            RgbImage::from_raw(wide, high, held.clone()).map(|one| image::DynamicImage::ImageRgb8(one).to_rgba8())
        };
        full.map(|one| (shown_for(f64::from(millis)), one))
    })))
}

fn size_of(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(b"RIFF") {
        return image_webp::WebPDecoder::new(Cursor::new(bytes)).ok().map(|one| one.dimensions());
    }
    image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()
}

// ---------------------------------------------------------------- videos

// A frame that was taken: the second it stands at, its number in the video, and its pixels, no larger than the cell.
struct Taken {
    at: f64,
    number: u64,
    picture: RgbImage,
}

// Run a program to its end and give what it wrote and what it said. It is ended when the clock of the call has run out, or the
// user stopped the call.
fn run(program: &str, args: &[String], watch: &util::Watch) -> Result<(Vec<u8>, String), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|why| format!("{program} could not be started: {why}"))?;
    let (out, said) = (child.stdout.take(), child.stderr.take());
    fn whole(pipe: Option<impl Read>) -> Vec<u8> {
        let mut held = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut held);
        }
        held
    }
    std::thread::scope(|scope| {
        let out = scope.spawn(|| whole(out));
        let said = scope.spawn(|| whole(said));
        loop {
            if watch.expired() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(String::from(STOPPED));
            }
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                Err(why) => return Err(format!("{program} could not be waited for: {why}")),
            }
        }
        Ok((out.join().unwrap_or_default(), String::from_utf8_lossy(&said.join().unwrap_or_default()).to_string()))
    })
}

const STOPPED: &str = "The look at the video was stopped before it was finished.";

// The pictures `ffmpeg` wrote one behind another as PPM, each of which begins with its own size.
fn pictures_in(bytes: &[u8]) -> Vec<RgbImage> {
    fn number(rest: &mut &[u8]) -> Option<u32> {
        let from = rest.iter().position(u8::is_ascii_digit)?;
        let till = rest[from..].iter().position(|one| !one.is_ascii_digit())?;
        let made = std::str::from_utf8(&rest[from..from + till]).ok()?.parse().ok()?;
        *rest = &rest[from + till..];
        Some(made)
    }
    let mut out = Vec::new();
    let mut rest = bytes;
    while rest.starts_with(b"P6") {
        rest = &rest[2..];
        let (Some(wide), Some(high), Some(_)) = (number(&mut rest), number(&mut rest), number(&mut rest)) else { break };
        let size = wide as usize * high as usize * 3;
        // One white character stands between the header and the pixels.
        let Some(pixels) = rest.get(1..1 + size) else { break };
        out.extend(RgbImage::from_raw(wide, high, pixels.to_vec()));
        rest = &rest[1 + size..];
    }
    out
}

// The times `ffmpeg` said of the frames it wrote, in their order.
fn times_in(said: &str) -> Vec<f64> {
    said.lines()
        .filter(|line| line.contains("showinfo"))
        .filter_map(|line| line.split_once("pts_time:"))
        .filter_map(|(_, rest)| rest.split_whitespace().next()?.parse().ok())
        .collect()
}

// One run of `ffmpeg` over a stretch of a video. Frames are chosen by `chosen`, a condition over `t`, the seconds since the
// start of the reading, and `n`, the frames since then. The answer gives the frames and their seconds in the video.
fn read_stretch(path: &Path, from: f64, length: Option<f64>, chosen: &str, count: usize, cell: (u32, u32), watch: &util::Watch) -> Result<Vec<(f64, RgbImage)>, String> {
    let mut args: Vec<String> = ["-hide_banner", "-nostdin", "-nostats", "-loglevel", "info", "-ss"].map(String::from).to_vec();
    args.push(format!("{from:.4}"));
    if let Some(length) = length {
        args.extend([String::from("-t"), format!("{length:.4}")]);
    }
    args.extend([String::from("-i"), path.display().to_string()]);
    args.extend(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf"].map(String::from));
    // Pixels that are not square are made square first. The frames are then set a hundred seconds apart, at a pace of one in a
    // hundred seconds, because `ffmpeg` would otherwise repeat or drop frames to keep the pace of the video.
    args.push(format!(
        "select='{chosen}',scale='if(eq(sar,1),iw,trunc(iw*sar/2)*2)':ih,scale={}:{}:force_original_aspect_ratio=decrease,setsar=1,showinfo,setpts=N*100/TB",
        cell.0, cell.1
    ));
    args.extend(["-r", "1/100", "-frames:v"].map(String::from));
    args.push(count.to_string());
    args.extend(["-pix_fmt", "rgb24", "-c:v", "ppm", "-f", "image2pipe", "-"].map(String::from));
    let (bytes, said) = run("ffmpeg", &args, watch)?;
    let made: Vec<(f64, RgbImage)> = times_in(&said).into_iter().map(|at| from + at).zip(pictures_in(&bytes)).collect();
    if made.is_empty() && !said.contains("nothing was encoded") {
        return Err(format!("ffmpeg could not read it: {}", source::tail_of(said.as_bytes())));
    }
    Ok(made)
}

// Take the frames of a plan out of a video.
fn take(path: &Path, plan: &Plan, fps: f64, cell: (u32, u32), watch: &util::Watch) -> Result<Vec<Taken>, String> {
    let ending = path.extension().map(|one| one.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let lead = if STREAMS.contains(&ending.as_str()) { LEAD } else { 0.0 };
    // A frame is sought a little before its time, so that a time rounded in the file does not lose it. The answer is where the
    // reading begins and how far behind that the frame is sought, which is a little below nought at the start of the video.
    let early = 0.25 / fps;
    let begin = |at: f64| {
        let begin = (at - early - lead).max(0.0);
        (begin, at - early - begin)
    };
    let mut found: Vec<(f64, RgbImage)> = if plan.count > 1 && plan.apart <= NEAR {
        let (from, skip) = begin(plan.from);
        let apart = plan.apart;
        // The first frame of every span of `apart` seconds; or every so many frames, when the distance was counted in them.
        let (chosen, length) = match plan.step {
            Some(step) if skip <= 1.0e-9 => (format!("not(mod(n,{step}))"), None),
            _ => (
                format!("gte(t,{skip:.4})*(isnan(prev_t)+lt(prev_t,{skip:.4})+gt(floor((t-({skip:.4}))/{apart:.6}),floor((prev_t-({skip:.4}))/{apart:.6})))"),
                Some(skip.max(0.0) + apart * (plan.count - 1) as f64 + 2.0 / fps + 0.1),
            ),
        };
        read_stretch(path, from, length, &chosen, plan.count, cell, watch)?
    } else {
        let wanted: Vec<f64> = (0..plan.count).map(|place| plan.from + place as f64 * plan.apart).collect();
        let sought = sheet::on_each(&wanted, |_, at| {
            let (from, skip) = begin(*at);
            read_stretch(path, from, None, &format!("gte(t,{skip:.4})"), 1, cell, watch)
        });
        let mut all = Vec::new();
        let mut problem = None;
        for one in sought {
            match one {
                Ok(made) => all.extend(made),
                Err(why) => problem = Some(why),
            }
        }
        match problem {
            Some(why) if all.is_empty() || watch.expired() => return Err(why),
            _ => all,
        }
    };
    found.sort_by(|one, next| one.0.total_cmp(&next.0));
    found.dedup_by(|next, one| (next.0 - one.0).abs() < 0.5 / fps);
    Ok(found
        .into_iter()
        .map(|(at, picture)| Taken { at, number: (at * fps).round().max(0.0) as u64, picture })
        .collect())
}

// The length and the pace of a video that does not state them, as a recording made in a browser does not, or that ends before
// the length it states: they are read off the times of its frames.
fn measured(path: &Path, watch: &util::Watch) -> Option<(f64, f64)> {
    let args: Vec<String> = ["-v", "error", "-select_streams", "v:0", "-show_entries", "packet=pts_time", "-of", "csv=p=0"]
        .iter()
        .map(|one| one.to_string())
        .chain([path.display().to_string()])
        .collect();
    let (out, _) = run("ffprobe", &args, watch).ok()?;
    let times: Vec<f64> = String::from_utf8_lossy(&out).lines().filter_map(|one| one.trim().trim_end_matches(',').parse().ok()).collect();
    let first = times.iter().copied().reduce(f64::min)?;
    let last = times.iter().copied().reduce(f64::max)?;
    if times.len() < 2 || last <= first {
        return None;
    }
    let frame = (last - first) / (times.len() - 1) as f64;
    Some((last - first + frame, 1.0 / frame))
}

// ---------------------------------------------------------------- the file

// A file written for one look, removed when the look is over however it ended.
struct Kept(PathBuf);

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Kept {
    // A new file whose name ends as the name of the video does, for `ffmpeg` weighs the ending of a name too.
    fn new(name: &str) -> Result<(Kept, std::fs::File), String> {
        let ending: String = Path::new(name)
            .extension()
            .map(|one| one.to_string_lossy().chars().filter(char::is_ascii_alphanumeric).take(8).collect())
            .unwrap_or_default();
        let place = std::env::temp_dir().join(format!("autumn-natter-video-{}.{}", crate::store::new_id(), if ending.is_empty() { "bin" } else { &ending }));
        let mut how = std::fs::OpenOptions::new();
        how.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
        let file = how.open(&place).map_err(|why| format!("a place for the video could not be made: {why}"))?;
        Ok((Kept(place), file))
    }
}

// Fetch a video from the web into a file, up to the most bytes one may have.
fn fetch(address: &str, watch: &util::Watch) -> Result<Kept, String> {
    if !address.starts_with("http://") && !address.starts_with("https://") {
        return Err(format!("\"{address}\" is no address to read. An address starts with http:// or https://"));
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(20))
        .redirects(5)
        .build();
    let response = agent
        .get(address)
        .set("user-agent", viewimage::AGENT)
        .set("accept", "video/*, image/*")
        .call()
        .map_err(|why| format!("the video at {address} could not be read: {why}"))?;
    let last = address.split(['?', '#']).next().unwrap_or(address).rsplit('/').next().unwrap_or("");
    let (kept, mut file) = Kept::new(last)?;
    let mut stream = response.into_reader();
    let mut held = vec![0u8; 128 * 1024];
    let mut whole = 0u64;
    loop {
        if watch.expired() {
            return Err(String::from(STOPPED));
        }
        let count = stream.read(&mut held).map_err(|why| format!("the video at {address} broke off: {why}"))?;
        if count == 0 {
            return Ok(kept);
        }
        whole += count as u64;
        if whole > MOST_BYTES {
            return Err(format!("the video at {address} is larger than {} MB, the most this tool fetches.", MOST_BYTES / 1024 / 1024));
        }
        file.write_all(&held[..count]).map_err(|why| format!("the video could not be kept: {why}"))?;
    }
}

// The file of a call: one of the computer, one of the web, or one the user attached.
fn file_of(workdir: &Path, what: &str, address: bool, in_room: bool, attached: &dyn Fn(&str) -> Option<Vec<u8>>, watch: &util::Watch) -> Result<(PathBuf, Option<Kept>), String> {
    if address {
        let kept = fetch(what, watch)?;
        return Ok((kept.0.clone(), Some(kept)));
    }
    let place = editfile::place_kept(workdir, what, in_room);
    if let Ok(place) = &place {
        if place.is_file() {
            return Ok((place.clone(), None));
        }
    }
    let name = Path::new(what).file_name().map(|one| one.to_string_lossy().to_string()).unwrap_or_default();
    if let Some(bytes) = attached(&name) {
        if bytes.is_empty() {
            return Err(format!("'{name}' is attached to the chat, but its bytes were not kept, because it is too large. Ask the user where the file is on the computer."));
        }
        let (kept, mut file) = Kept::new(&name)?;
        file.write_all(&bytes).map_err(|why| format!("the video could not be kept: {why}"))?;
        return Ok((kept.0.clone(), Some(kept)));
    }
    let place = place?;
    if place.is_dir() {
        return Err(format!("'{what}' is a folder. Name one video."));
    }
    Err(format!("There is no file '{what}'. Give the path of a video, its address as `url`, or the name of a video the user attached."))
}

// The first bytes of a file, and whether they are text. A list of videos, such as an HLS playlist, is a text that names other
// files and addresses, and `ffmpeg` would go and open them: no such file is handed to it.
fn head_of(path: &Path) -> Result<Vec<u8>, String> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(1024).read_to_end(&mut head))
        .map_err(|why| format!("the file could not be read: {why}"))?;
    Ok(head)
}

fn is_text(head: &[u8]) -> bool {
    !head.contains(&0) && std::str::from_utf8(head).map_or_else(|why| why.error_len().is_none(), |_| true)
}

// ---------------------------------------------------------------- the tool

fn refused(problem: &str) -> Opening {
    Opening { report: tools::Report { ok: false, output: problem.to_string() }, pictures: Vec::new() }
}

/// Look at a video. `vision_on` and `in_room` are what they are for the tool that views images, `attached` gives the bytes of a
/// file of this name the user attached to the chat, and `watch` is the clock of the call.
pub fn open(workdir: &Path, raw: &str, vision_on: bool, in_room: bool, attached: &dyn Fn(&str) -> Option<Vec<u8>>, watch: &util::Watch) -> Opening {
    let (Some(call), Some((what, address))) = (object(raw), source_of(raw)) else {
        return refused("The call needs the file of a video in `path`, or its web address in `url`");
    };
    if !vision_on {
        return refused(
            "the video cannot be shown, because this model has no vision: turn the vision setting of the model on and put a projector file next to the model",
        );
    }
    let made = file_of(workdir, &what, address, in_room, attached, watch).and_then(|(path, _kept)| look(&path, &what, &ask_of(&call), watch));
    match made {
        Ok(made) => made,
        Err(_) if watch.expired() => refused(STOPPED),
        Err(problem) => refused(&problem),
    }
}

fn look(path: &Path, what: &str, ask: &Ask, watch: &util::Watch) -> Result<Opening, String> {
    let name = what.split(['?', '#']).next().unwrap_or(what).rsplit(['/', '\\']).next().filter(|one| !one.is_empty()).unwrap_or("video").to_string();
    let head = head_of(path)?;
    if head.is_empty() {
        return Err(format!("'{name}' is empty."));
    }
    if is_text(&head) {
        let page = String::from_utf8_lossy(&head).trim_start().starts_with('<');
        return Err(if page {
            format!("'{name}' is a page, not a video. Give the address of the video file itself, or download the video first.")
        } else {
            format!("'{name}' holds text, not a video.")
        });
    }
    let still = |kind: &str| Err(format!("'{name}' is {kind}, not a video: look at it with {}.", viewimage::NAME));
    let (facts, frames, rest, layout) = match viewimage::kind_name(&head) {
        Some(kind @ ("GIF" | "WebP" | "PNG")) => {
            if std::fs::metadata(path).is_ok_and(|one| one.len() > MOST_MOVING_BYTES) {
                return Err(format!("'{name}' is larger than {} MB, the most of a moving image this tool reads.", MOST_MOVING_BYTES / 1024 / 1024));
            }
            let bytes = std::fs::read(path).map_err(|why| format!("the file could not be read: {why}"))?;
            if !moves(&bytes) {
                return still(&format!("a {kind} of a single frame"));
            }
            look_at_moving(&name, kind, &bytes, ask, watch)?
        }
        Some(kind) => return still(&format!("a {kind} image")),
        None => look_at_film(&name, path, ask, watch)?,
    };
    if watch.expired() {
        return Err(String::from(STOPPED));
    }
    if frames.is_empty() {
        return Err(format!("{facts}\nNo frame could be read out of that stretch."));
    }
    let shown = frames.iter().map(|one| one.picture.dimensions()).max().unwrap_or_default();
    let listed: Vec<String> = frames.iter().enumerate().map(|(place, one)| format!("{}. {} ({})", place + 1, clock(one.at), one.number)).collect();
    let (first, last, count) = (frames[0].at, frames[frames.len() - 1].at, frames.len());
    let mean = (last - first) / (count.max(2) - 1) as f64;
    let even = frames.windows(2).all(|two| (two[1].at - two[0].at - mean).abs() < mean * 0.3);
    let cells: Vec<Cell> = frames
        .into_iter()
        .enumerate()
        .map(|(place, one)| Cell { label: format!("{} \u{b7} {}", place + 1, clock(one.at)), picture: one.picture })
        .collect();
    let stem = Path::new(&name).file_stem().map(|one| one.to_string_lossy().to_string()).unwrap_or_default();
    let (pictures, laid) = viewimage::sheets_of(&layout, &cells, &format!("{stem}-frames"))?;
    let mut output = facts;
    if count == 1 {
        output.push_str(&format!("\n1 frame, at {} (frame {}), {} by {} pixels.", clock(first), listed[0].rsplit('(').next().unwrap_or("").trim_end_matches(')'), shown.0, shown.1));
    } else {
        output.push_str(&format!(
            "\n{count} frames, {}, each {} by {} pixels, on {laid}. Each with its time and, in brackets, its number in the video:\n{}",
            if even { format!("about {} s apart", short(mean)) } else { String::from("not evenly apart") },
            shown.0,
            shown.1,
            listed.join(", ")
        ));
        output.push_str("\nFor a closer look at a part, take frames between `from` and `to`; with `frames` 1 and `from` you get one frame at its largest.");
    }
    if let Some((left, next)) = rest {
        output.push_str(&format!("\nLeft out: {left} more at this distance. To go on, make the same call with `from` {}.", short(next)));
    }
    Ok(Opening { report: tools::Report { ok: true, output }, pictures })
}

// What was read of a video: the line of its facts, the frames, what was left out, and the layout of the sheet.
type Seen = (String, Vec<Taken>, Rest, sheet::Grid);

// The layout for this many frames of this size, and how many of them the sheets hold.
fn laid_out(size: (u32, u32), count: usize, ask: &Ask) -> (sheet::Grid, usize) {
    let grid = sheet::grid(&vec![size; count], ask.layout);
    (grid, grid.per_sheet() * sheet::MOST_SHEETS)
}

fn look_at_moving(name: &str, kind: &str, bytes: &[u8], ask: &Ask, watch: &util::Watch) -> Result<Seen, String> {
    let broken = |why: String| format!("'{name}' could not be read ({why}).");
    let size = size_of(bytes).ok_or_else(|| broken(String::from("its size is not known")))?;
    if u64::from(size.0) * u64::from(size.1) > MOST_PIXELS {
        return Err(broken(format!("{} by {} pixels are too many", size.0, size.1)));
    }
    let delays: Vec<f64> = if kind == "GIF" {
        delays_of_gif(bytes, usize::MAX).map_err(broken)?
    } else {
        frames_of(bytes).map_err(broken)?.take_while(|_| !watch.expired()).map(|(delay, _)| delay).collect()
    };
    let mut whole = 0.0;
    let starts: Vec<f64> = delays
        .iter()
        .map(|delay| {
            let at = whole;
            whole += delay;
            at
        })
        .collect();
    let (mut wanted, mut rest) = picks(ask, &starts, whole, MOST_FRAMES)?;
    let (mut grid, most) = laid_out(size, wanted.len(), ask);
    if wanted.len() > most {
        (wanted, rest) = picks(ask, &starts, whole, most)?;
        grid = laid_out(size, wanted.len(), ask).0;
    }
    let mut frames: Vec<Taken> = Vec::new();
    let last = wanted.last().copied().unwrap_or(0);
    let mut next = wanted.iter().copied().peekable();
    for (place, (_, picture)) in frames_of(bytes).map_err(broken)?.enumerate().take(last + 1) {
        if watch.expired() {
            break;
        }
        if next.next_if_eq(&place).is_some() {
            frames.push(Taken { at: starts[place], number: place as u64, picture: sheet::fit(&picture, grid.wide, grid.high) });
        }
    }
    let facts = format!("{name}: moving {kind}, {}x{}, {} frames, {}", size.0, size.1, starts.len(), clock(whole));
    Ok((facts, frames, rest, grid))
}

fn look_at_film(name: &str, path: &Path, ask: &Ask, watch: &util::Watch) -> Result<Seen, String> {
    if !source::has_ffmpeg() {
        return Err(String::from(
            "This computer has no ffmpeg, which is needed to read a video. Tell the user to install it. A moving GIF, WebP or PNG is read without it.",
        ));
    }
    let mut info = probe::info(path)
        .map_err(|_| format!("'{name}' could not be read as a video: it is damaged or cut off, or of a kind the ffmpeg of this computer does not know."))?;
    match source::probe(path).map(|one| one.kind) {
        Ok(Kind::Sound) => return Err(format!("'{name}' is a sound and has no picture.")),
        Ok(Kind::Picture) => return Err(format!("'{name}' is a still image, not a video: look at it with {}.", viewimage::NAME)),
        _ => {}
    }
    let mut whole = if info.film_seconds > 0.0 { info.film_seconds } else { info.seconds };
    if whole <= 0.0 || info.fps <= 0.0 || info.fps > 240.0 {
        let (length, pace) = measured(path, watch).ok_or_else(|| format!("The length of '{name}' could not be read."))?;
        whole = length;
        info.fps = (pace * 1000.0).round() / 1000.0;
        info.seconds = (length * 1000.0).round() / 1000.0;
    }
    let size = if info.width > 0 && info.height > 0 { (info.width, info.height) } else { (1280, 720) };
    let read = |whole: f64| -> Result<(Vec<Taken>, Plan, sheet::Grid), String> {
        let mut made = plan(ask, whole, info.fps, MOST_FRAMES)?;
        let (mut grid, most) = laid_out(size, made.count, ask);
        if made.count > most {
            made = plan(ask, whole, info.fps, most)?;
            grid = laid_out(size, made.count, ask).0;
        }
        let frames = take(path, &made, info.fps, (grid.wide, grid.high), watch)
            .map_err(|why| format!("'{name}' could not be read as a video: {why}"))?;
        Ok((frames, made, grid))
    };
    let (mut frames, mut made, mut grid) = read(whole)?;
    let mut facts = probe::line_of(name, &info);
    // Frames are missing. When the video ends before the length it states, as one that was cut off does, the frames are spread
    // over what there is.
    if frames.len() < made.count && !watch.expired() {
        if let Some((there, _)) = measured(path, watch).filter(|(there, _)| there + 1.5 / info.fps < whole) {
            (frames, made, grid) = read(there)?;
            facts.push_str(&format!("\nIts picture ends at {}, before the length it states.", clock(there)));
        }
    }
    Ok((facts, frames, made.rest(), grid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    // A folder for one test, removed when the test is over.
    struct Room(PathBuf);

    impl Room {
        fn new(name: &str) -> Room {
            let place = std::env::temp_dir().join(format!("autumn-natter-view-video-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&place);
            std::fs::create_dir_all(&place).unwrap();
            Room(place)
        }

        fn look(&self, call: Value) -> Opening {
            open(&self.0, &call.to_string(), true, true, &|_| None, &util::Watch::unbounded())
        }

        // A video in which every frame has a grey of its own: the frame `n` is `40 + n` bright.
        fn film(&self, name: &str, more: &[&str]) {
            let made = Command::new("ffmpeg")
                .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
                .arg("nullsrc=size=320x180:rate=10:duration=10,format=gray,geq=lum='40+N'")
                .args(more)
                .arg(self.0.join(name))
                .output()
                .unwrap();
            assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // A GIF of ten frames, the frame `n` of which is `20 * n` red. The last one stands for two seconds.
    fn gif() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut made = image::codecs::gif::GifEncoder::new(&mut out);
            for place in 0..10u32 {
                let picture = RgbaImage::from_pixel(160, 90, Rgba([place as u8 * 20, 0, 0, 255]));
                let delay = image::Delay::from_numer_denom_ms(if place == 9 { 2000 } else { 200 }, 1);
                made.encode_frame(image::Frame::from_parts(picture, 0, 0, delay)).unwrap();
            }
        }
        out
    }

    fn cells(made: &Opening) -> RgbImage {
        let bytes = util::b64_of(made.pictures[0].data.split_once(',').unwrap().1).unwrap();
        image::load_from_memory(&bytes).unwrap().to_rgb8()
    }

    #[test]
    fn a_second_is_read_and_written_as_a_person_does() {
        assert_eq!(clock(0.0), "0 s");
        assert_eq!(clock(3.25), "3.25 s");
        assert_eq!(clock(3.5), "3.5 s");
        assert_eq!(clock(63.04), "1:03.04");
        assert_eq!(clock(3723.0), "1:02:03");
        let call = json!({ "from": "1:30", "to": "95.5s", "every": "0.5" });
        assert_eq!(seconds(&call, &["from"]), Some(90.0));
        assert_eq!(seconds(&call, &["to"]), Some(95.5));
        assert_eq!(seconds(&call, &["every"]), Some(0.5));
        assert_eq!(seconds(&json!({ "from": -2 }), &["from"]), None);
    }

    #[test]
    fn the_block_of_a_call_says_which_frames_were_asked_for() {
        assert_eq!(words(r#"{"path":"a/clip.mp4"}"#), "a/clip.mp4");
        assert_eq!(words(r#"{"path":"clip.mp4","frames":24,"from":3,"to":75}"#), "clip.mp4\n24 frames\n3 s to 1:15");
        assert_eq!(words(r#"{"url":"https://e.org/x.gif","step":1}"#), "https://e.org/x.gif\nevery frame");
        assert_eq!(words(r#"{"path":"clip.mp4","every":0.5,"from":9}"#), "clip.mp4\nevery 0.5 s\nfrom 9 s");
        assert_eq!(words(r#"{"path":"cli"#), "cli");
    }

    #[test]
    fn the_frames_are_spread_or_a_distance_apart() {
        let ask = Ask::default();
        // Ten seconds at ten frames a second: the last frame begins at 9.9.
        let spread = plan(&ask, 10.0, 10.0, MOST_FRAMES).unwrap();
        assert_eq!((spread.count, spread.from, spread.left), (12, 0.0, 0));
        assert!((spread.apart - 0.9).abs() < 1e-9);
        let every = plan(&Ask { every: Some(0.5), ..ask }, 10.0, 10.0, MOST_FRAMES).unwrap();
        assert_eq!((every.count, every.apart, every.left), (20, 0.5, 0));
        let step = plan(&Ask { step: Some(1), from: Some(2.0), ..ask }, 10.0, 10.0, MOST_FRAMES).unwrap();
        assert_eq!((step.count, step.step, step.left), (36, Some(1), 80 - 36));
        let few = plan(&Ask { every: Some(1.0), frames: Some(3), to: Some(5.0), ..ask }, 10.0, 10.0, MOST_FRAMES).unwrap();
        assert_eq!((few.count, few.left), (3, 3));
        // A stretch of four frames has no more than four to give, and one frame alone is the one asked for or the middle.
        let short = plan(&Ask { from: Some(1.0), to: Some(1.3), ..ask }, 10.0, 10.0, MOST_FRAMES).unwrap();
        assert_eq!(short.count, 4);
        assert_eq!(plan(&Ask { frames: Some(1), from: Some(4.0), ..ask }, 10.0, 10.0, MOST_FRAMES).unwrap().from, 4.0);
        assert!((plan(&Ask { frames: Some(1), ..ask }, 10.0, 10.0, MOST_FRAMES).unwrap().from - 4.95).abs() < 1e-9);
        assert!(plan(&Ask { from: Some(12.0), ..ask }, 10.0, 10.0, MOST_FRAMES).unwrap_err().contains("ends at 10 s"));
        assert!(plan(&Ask { from: Some(5.0), to: Some(2.0), ..ask }, 10.0, 10.0, MOST_FRAMES).is_err());
        // An end past the end is the end.
        assert!((plan(&Ask { frames: Some(2), to: Some(99.0), ..ask }, 10.0, 10.0, MOST_FRAMES).unwrap().apart - 9.9).abs() < 1e-9);
    }

    #[test]
    fn a_moving_image_is_shown_without_ffmpeg() {
        let room = Room::new("gif");
        std::fs::write(room.0.join("walk.gif"), gif()).unwrap();
        assert!(moves(&gif()));
        let made = room.look(json!({ "path": "walk.gif", "columns": 5 }));
        let said = &made.report.output;
        assert!(made.report.ok, "{said}");
        assert_eq!(made.pictures.len(), 1);
        assert!(said.starts_with("walk.gif: moving GIF, 160x90, 10 frames, 3.8 s\n10 frames"), "{said}");
        assert!(said.contains("3. 0.4 s (2)") && said.contains("10. 1.8 s (9)"), "{said}");
        let sheet = cells(&made);
        let red = |place: u32| sheet.get_pixel(2 + (place % 5) * 164 + 80, 2 + (place / 5) * 118 + 45).0[0];
        assert_eq!((0..10).map(red).collect::<Vec<_>>(), (0..10).map(|one| one * 20).collect::<Vec<u8>>());
        // Every third frame, a stretch, and seconds: the frame that is on the screen at that second.
        assert!(room.look(json!({ "path": "walk.gif", "step": 3 })).report.output.contains("1. 0 s (0), 2. 0.6 s (3), 3. 1.2 s (6), 4. 1.8 s (9)"));
        assert!(room.look(json!({ "path": "walk.gif", "every": 0.5, "to": 1.6 })).report.output.contains("1. 0 s (0), 2. 0.4 s (2), 3. 1 s (5), 4. 1.4 s (7)"));
        let one = room.look(json!({ "path": "walk.gif", "from": 1.05, "frames": 1 }));
        assert!(one.report.output.contains("1 frame, at 1 s (frame 5), 160 by 90 pixels."), "{}", one.report.output);
        let more = room.look(json!({ "path": "walk.gif", "step": 1, "frames": 4 }));
        assert!(more.report.output.contains("Left out: 6 more at this distance. To go on, make the same call with `from` 0.8."), "{}", more.report.output);
        // It stands in the way of the tool for single images too: only its first frame is shown there, and that is said.
        let still = viewimage::open(&room.0, r#"{"path":"walk.gif"}"#, true, true, &util::Watch::unbounded());
        assert!(still.report.output.contains("view_video shows the others"), "{}", still.report.output);
    }

    #[test]
    fn a_moving_webp_is_shown_too() {
        // Two frames of 16 by 16, a red one and a blue one, of 300 and 700 milliseconds, put together chunk by chunk.
        let frame = |colour: [u8; 4], millis: u32| {
            let mut still = Vec::new();
            let pixels: Vec<u8> = colour.iter().copied().cycle().take(16 * 16 * 4).collect();
            image_webp::WebPEncoder::new(&mut still).encode(&pixels, 16, 16, image_webp::ColorType::Rgba8).unwrap();
            // The chunk of the picture alone, without the twelve bytes in front of it.
            let mut body = vec![0, 0, 0, 0, 0, 0, 15, 0, 0, 15, 0, 0];
            body.extend_from_slice(&millis.to_le_bytes()[..3]);
            body.push(0);
            let picture = still.windows(4).position(|one| one == b"VP8L").unwrap();
            body.extend_from_slice(&still[picture..]);
            body
        };
        let chunk = |name: &[u8], body: &[u8]| {
            let mut made = name.to_vec();
            made.extend_from_slice(&(body.len() as u32).to_le_bytes());
            made.extend_from_slice(body);
            if body.len() % 2 == 1 {
                made.push(0);
            }
            made
        };
        let mut body = b"WEBP".to_vec();
        body.extend(chunk(b"VP8X", &[0x12, 0, 0, 0, 15, 0, 0, 15, 0, 0]));
        body.extend(chunk(b"ANIM", &[0, 0, 0, 0, 0, 0]));
        body.extend(chunk(b"ANMF", &frame([255, 0, 0, 255], 300)));
        body.extend(chunk(b"ANMF", &frame([0, 0, 255, 255], 700)));
        let film = chunk(b"RIFF", &body);
        assert!(moves(&film));
        let room = Room::new("webp");
        std::fs::write(room.0.join("two.webp"), &film).unwrap();
        let made = room.look(json!({ "path": "two.webp", "columns": 2 }));
        assert!(made.report.output.contains("moving WebP, 16x16, 2 frames, 1 s"), "{}", made.report.output);
        assert!(made.report.output.contains("1. 0 s (0), 2. 0.3 s (1)"), "{}", made.report.output);
        let sheet = cells(&made);
        let (red, blue) = (sheet.get_pixel(2 + 80, 2 + 80).0, sheet.get_pixel(2 + 164 + 80, 2 + 80).0);
        assert!(red[0] > 250 && red[2] < 5 && blue[0] < 5 && blue[2] > 250, "{red:?} {blue:?}");
    }

    #[test]
    fn what_is_no_video_is_sent_to_the_right_tool() {
        let room = Room::new("other");
        RgbImage::new(8, 8).save(room.0.join("one.png")).unwrap();
        std::fs::write(room.0.join("page.mp4"), "<!doctype html><title>x</title>").unwrap();
        std::fs::write(room.0.join("list.mp4"), "#EXTM3U\n#EXTINF:1,\nhttp://127.0.0.1/secret.ts\n").unwrap();
        std::fs::create_dir(room.0.join("films")).unwrap();
        let said = |call: Value| {
            let made = room.look(call);
            assert!(!made.report.ok && made.pictures.is_empty());
            made.report.output
        };
        assert!(said(json!({ "path": "one.png" })).contains("look at it with view_images"));
        assert!(said(json!({ "path": "page.mp4" })).contains("is a page, not a video"));
        assert!(said(json!({ "path": "list.mp4" })).contains("holds text, not a video"));
        assert!(said(json!({ "path": "films" })).contains("is a folder"));
        assert!(said(json!({ "path": "gone.mp4" })).contains("There is no file 'gone.mp4'"));
        assert!(said(json!({ "path": "../../x.mp4" })).contains("outside the working directory"));
        assert!(said(json!({ "frames": 3 })).contains("needs the file of a video"));
        let blind = open(&room.0, r#"{"path":"one.png"}"#, false, true, &|_| None, &util::Watch::unbounded());
        assert!(blind.report.output.contains("no vision"));
    }

    #[test]
    fn a_file_the_user_attached_is_found_by_its_name() {
        let room = Room::new("attached");
        let held = |name: &str| match name {
            "walk.gif" => Some(gif()),
            "huge.mp4" => Some(Vec::new()),
            _ => None,
        };
        let look = |name: &str| open(&room.0, &json!({ "path": name, "frames": 2 }).to_string(), true, true, &held, &util::Watch::unbounded());
        let made = look("walk.gif");
        assert!(made.report.ok && made.report.output.contains("1. 0 s (0), 2. 1.8 s (9)"), "{}", made.report.output);
        assert_eq!(made.pictures[0].name, "walk-frames.png");
        assert!(look("huge.mp4").report.output.contains("too large"));
        assert!(look("none.mp4").report.output.contains("There is no file"));
    }

    // The brightness in the middle of each cell says which frame of the video stands there.
    fn numbers(made: &Opening, count: u32, columns: u32) -> Vec<i32> {
        let sheet = cells(made);
        let (wide, high) = (sheet.width() / columns, sheet.height() / count.div_ceil(columns));
        (0..count)
            .map(|place| i32::from(sheet.get_pixel((place % columns) * wide + wide / 2, (place / columns) * high + high / 3).0[0]) - 40)
            .collect()
    }

    // The frames that are shown are the ones the times under them name. Needs ffmpeg; without it there is nothing to try.
    #[test]
    fn the_frames_of_a_video_are_the_ones_that_were_asked_for() {
        if !source::has_ffmpeg() {
            return;
        }
        let room = Room::new("film");
        let grey = ["-c:v", "ffv1"];
        room.film("grey.mkv", &grey);
        let close = |found: Vec<i32>, wanted: &[i32]| {
            assert!(found.len() == wanted.len() && found.iter().zip(wanted).all(|(one, next)| (one - next).abs() <= 1), "{found:?} instead of {wanted:?}");
        };
        // A dozen, 0.9 s apart, by one reading; every seventh frame; and frames far apart, each sought by itself.
        let made = room.look(json!({ "path": "grey.mkv", "columns": 4 }));
        assert!(made.report.ok, "{}", made.report.output);
        assert!(made.report.output.contains("2. 0.9 s (9)") && made.report.output.contains("12. 9.9 s (99)"), "{}", made.report.output);
        close(numbers(&made, 12, 4), &[0, 9, 18, 27, 36, 45, 54, 63, 72, 81, 90, 99]);
        let made = room.look(json!({ "path": "grey.mkv", "columns": 4, "step": 7, "from": 2, "frames": 4 }));
        assert!(made.report.output.contains("1. 2 s (20), 2. 2.7 s (27), 3. 3.4 s (34), 4. 4.1 s (41)"), "{}", made.report.output);
        assert!(made.report.output.contains("with `from` 4.8"), "{}", made.report.output);
        close(numbers(&made, 4, 4), &[20, 27, 34, 41]);
        let made = room.look(json!({ "path": "grey.mkv", "columns": 2, "every": 3 }));
        close(numbers(&made, 4, 2), &[0, 30, 60, 90]);
        let made = room.look(json!({ "path": "grey.mkv", "from": "0:05", "frames": 1 }));
        assert!(made.report.output.contains("1 frame, at 5 s (frame 50), 320 by 180 pixels."), "{}", made.report.output);
        close(numbers(&made, 1, 1), &[50]);
    }

    // Kinds of files that go wrong easily: a sound longer than the picture, a stream without a table of its key frames, and a
    // recording that does not say how long it is.
    #[test]
    fn a_video_is_measured_by_its_picture() {
        if !source::has_ffmpeg() {
            return;
        }
        let room = Room::new("kinds");
        room.film("sound.mkv", &["-f", "lavfi", "-i", "sine=duration=25", "-c:v", "ffv1", "-c:a", "pcm_s16le"]);
        let made = room.look(json!({ "path": "sound.mkv", "frames": 3 }));
        assert!(made.report.output.contains("1. 0 s (0)") && made.report.output.contains("3. 9.9 s (99)"), "{}", made.report.output);
        room.film("cast.ts", &["-c:v", "mpeg2video", "-q:v", "2", "-g", "60"]);
        for call in [json!({ "path": "cast.ts", "from": 3, "every": 0.5, "to": 4 }), json!({ "path": "cast.ts", "from": 3, "every": 2 })] {
            let made = room.look(call);
            assert!(made.report.output.contains("1. 3 s (30)"), "{}", made.report.output);
        }
        room.film("live.mkv", &["-c:v", "ffv1", "-live", "1"]);
        let made = room.look(json!({ "path": "live.mkv", "frames": 2 }));
        assert!(made.report.output.contains("1. 0 s (0), 2. 9.9 s (99)"), "{}", made.report.output);
        // A file that was cut off in the middle: the frames are spread over the half that is there.
        room.film("whole.mkv", &["-c:v", "ffv1", "-g", "1"]);
        let bytes = std::fs::read(room.0.join("whole.mkv")).unwrap();
        std::fs::write(room.0.join("half.mkv"), &bytes[..bytes.len() / 2]).unwrap();
        let made = room.look(json!({ "path": "half.mkv", "frames": 5 }));
        assert!(made.report.output.contains("Its picture ends at"), "{}", made.report.output);
        assert!(made.report.output.contains("5 frames, about"), "{}", made.report.output);
        std::fs::write(room.0.join("broken.mp4"), [0u8; 5000]).unwrap();
        assert!(room.look(json!({ "path": "broken.mp4" })).report.output.contains("damaged or cut off"));
        room.film("song.wav", &["-f", "lavfi", "-i", "sine=duration=2", "-map", "1:a"]);
        assert!(room.look(json!({ "path": "song.wav" })).report.output.contains("is a sound"));
    }

    // A call that is stopped ends at once, with the program that was reading.
    #[test]
    fn a_look_that_was_stopped_ends() {
        let room = Room::new("stopped");
        std::fs::write(room.0.join("walk.gif"), gif()).unwrap();
        let made = open(&room.0, r#"{"path":"walk.gif"}"#, true, true, &|_| None, &util::Watch::new(Duration::ZERO));
        assert!(!made.report.ok && made.report.output == STOPPED, "{}", made.report.output);
        if cfg!(unix) {
            let began = std::time::Instant::now();
            assert_eq!(run("sleep", &[String::from("20")], &util::Watch::new(Duration::from_millis(60))).unwrap_err(), STOPPED);
            assert!(began.elapsed() < Duration::from_secs(5));
        }
    }

    #[test]
    fn the_tool_says_what_may_be_asked_of_it() {
        let made = definition(true);
        assert!(made["function"]["parameters"]["properties"]["path"]["description"].as_str().unwrap().contains("The sandbox is on"));
        assert!(!definition(false).to_string().contains("sandbox"));
        for key in ["frames", "every", "step", "from", "to", "width", "columns"] {
            assert!(made["function"]["parameters"]["properties"][key].is_object(), "{key}");
        }
    }
}
