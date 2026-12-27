// `media_probe`: what a file is, before it is edited.
//
// A model that is asked to cut a film knows nothing about the film. This tool answers in one call
// what it would otherwise have to find out by guessing: how long the film is, how big, how fast,
// whether it has sound, and, when asked, where it changes scene, where it falls silent, and what
// it looks like at some seconds, as pictures. Everything is read with `ffprobe` and `ffmpeg`
// when the machine has them; a picture is measured without either.
//
// The call takes one file or a list, and each answer stands on its own line, so the model reads
// ten files in the cost of one call. What the call says it found is in the words the editing
// tools use: seconds, and the names of the files as they were given.

use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

use super::source::{self, Kind};
use super::{found, picture_of, refused, told_with, Made};

// The most files one call looks at, and the most pictures it brings back in all. A picture costs
// the space of the context, so a call that wants more is asked to look at fewer files.
const MOST_FILES: usize = 8;
const MOST_FRAMES: usize = 6;
// The width of a picture brought back to the model. Wide enough to read a title, small enough to
// be cheap.
const FRAME_WIDTH: u32 = 640;
// The most cut points and silences that are written out; the rest are counted.
const MOST_LISTED: usize = 30;

// What the tool knows of one file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub kind: &'static str,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub seconds: f64,
    // The seconds of its picture, which may end before its sound does. Nought when the file does not say.
    pub film_seconds: f64,
    pub video_codec: String,
    pub audio_codec: String,
    pub channels: u32,
    pub rate: u32,
    pub kbps: u32,
    pub bytes: u64,
    pub turned: i32,
}

// The file in one line, in the words the model reads.
pub fn line_of(name: &str, one: &Info) -> String {
    let mut parts: Vec<String> = Vec::new();
    match one.kind {
        "image" => parts.push(format!("image {}x{}", one.width, one.height)),
        "audio" => parts.push(format!("audio {}", seconds(one.seconds))),
        _ => {
            parts.push(format!("video {}x{}", one.width, one.height));
            if one.fps > 0.0 {
                parts.push(format!("{} fps", trim(one.fps)));
            }
            parts.push(seconds(one.seconds));
        }
    }
    let mut codecs: Vec<String> = Vec::new();
    if !one.video_codec.is_empty() {
        codecs.push(one.video_codec.clone());
    }
    if !one.audio_codec.is_empty() {
        let mut sound = one.audio_codec.clone();
        let mut more: Vec<String> = Vec::new();
        if one.channels > 0 {
            more.push(match one.channels {
                1 => String::from("mono"),
                2 => String::from("stereo"),
                n => format!("{n} channels"),
            });
        }
        if one.rate > 0 {
            more.push(format!("{} Hz", one.rate));
        }
        if !more.is_empty() {
            sound.push_str(&format!(" ({})", more.join(", ")));
        }
        codecs.push(sound);
    } else if one.kind == "video" {
        codecs.push(String::from("no sound"));
    }
    if !codecs.is_empty() {
        parts.push(codecs.join(" + "));
    }
    if one.kbps > 0 {
        parts.push(format!("{} kb/s", one.kbps));
    }
    if one.bytes > 0 {
        parts.push(size_words(one.bytes));
    }
    if one.turned != 0 {
        parts.push(format!("turned {} degrees (shown upright)", one.turned));
    }
    format!("{name}: {}", parts.join(", "))
}

fn trim(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

// A length of time in the words the editing tools take: seconds, with minutes when it is long.
fn seconds(value: f64) -> String {
    if value >= 120.0 {
        format!("{} s ({}m{:02}s)", trim(value), (value / 60.0).floor() as u64, (value % 60.0).round() as u64)
    } else {
        format!("{} s", trim(value))
    }
}

fn size_words(bytes: u64) -> String {
    let value = bytes as f64;
    if value >= 1_073_741_824.0 {
        format!("{:.1} GB", value / 1_073_741_824.0)
    } else if value >= 1_048_576.0 {
        format!("{:.1} MB", value / 1_048_576.0)
    } else {
        format!("{:.0} KB", (value / 1024.0).max(1.0))
    }
}

// What `ffprobe` says of a file, made into the facts the line is written from. None when the
// machine has no `ffprobe` or it could not read the file.
pub fn info_from_ffprobe(text: &[u8], kind: Kind, bytes: u64) -> Option<Info> {
    let read: Value = serde_json::from_slice(text).ok()?;
    let streams = read.get("streams")?.as_array()?;
    let of = |what: &str| {
        streams
            .iter()
            .find(|one| one.get("codec_type").and_then(Value::as_str) == Some(what))
    };
    let video = of("video");
    let sound = of("audio");
    let number = |one: Option<&Value>, key: &str| -> f64 {
        one.and_then(|one| one.get(key))
            .and_then(|value| value.as_f64().or_else(|| value.as_str().and_then(|text| text.parse().ok())))
            .unwrap_or(0.0)
    };
    let word = |one: Option<&Value>, key: &str| -> String {
        one.and_then(|one| one.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let duration = read
        .get("format")
        .and_then(|one| one.get("duration"))
        .and_then(Value::as_str)
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or_else(|| number(video, "duration").max(number(sound, "duration")));
    let fps = video
        .and_then(|one| one.get("avg_frame_rate"))
        .and_then(Value::as_str)
        .and_then(|text| {
            let (top, bottom) = text.split_once('/')?;
            let (top, bottom) = (top.parse::<f64>().ok()?, bottom.parse::<f64>().ok()?);
            (bottom > 0.0).then_some(top / bottom)
        })
        .unwrap_or(0.0);
    // Matroska keeps the length of a stream in a tag, as a clock.
    let film_seconds = Some(number(video, "duration"))
        .filter(|one| *one > 0.0)
        .or_else(|| super::captions::time_of(video?.get("tags")?.get("DURATION")?.as_str()?))
        .unwrap_or(0.0);
    // A phone holds a film sideways and says so in a note; the pictures are given upright.
    let turned = video
        .and_then(|one| one.get("side_data_list"))
        .and_then(Value::as_array)
        .and_then(|list| list.iter().find_map(|one| one.get("rotation")))
        .and_then(Value::as_i64)
        .map(|value| value.rem_euclid(360) as i32)
        .map(|value| if value > 180 { value - 360 } else { value })
        .unwrap_or(0);
    let (mut width, mut height) = (number(video, "width") as u32, number(video, "height") as u32);
    if turned.abs() == 90 {
        std::mem::swap(&mut width, &mut height);
    }
    let kbps = read
        .get("format")
        .and_then(|one| one.get("bit_rate"))
        .and_then(Value::as_str)
        .and_then(|text| text.parse::<f64>().ok())
        .map(|bits| (bits / 1000.0).round() as u32)
        .unwrap_or(0);
    Some(Info {
        kind: match kind {
            Kind::Picture => "image",
            Kind::Sound => "audio",
            Kind::Film => "video",
        },
        width,
        height,
        fps: if kind == Kind::Film { fps } else { 0.0 },
        seconds: if kind == Kind::Picture { 0.0 } else { duration },
        film_seconds: if kind == Kind::Film { film_seconds } else { 0.0 },
        video_codec: if kind == Kind::Sound { String::new() } else { word(video, "codec_name") },
        audio_codec: word(sound, "codec_name"),
        channels: number(sound, "channels") as u32,
        rate: number(sound, "sample_rate") as u32,
        kbps,
        bytes,
        turned,
    })
}

// The facts of one file: from `ffprobe` when it is there, from the plainer reading of the engine
// when it is not.
pub fn info(path: &Path) -> Result<Info, String> {
    let plain = source::probe(path)?;
    let bytes = std::fs::metadata(path).map(|one| one.len()).unwrap_or(0);
    let from_tool = Command::new("ffprobe")
        .args(["-hide_banner", "-loglevel", "quiet", "-print_format", "json", "-show_streams", "-show_format"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|made| made.status.success())
        .and_then(|made| info_from_ffprobe(&made.stdout, plain.kind, bytes));
    Ok(from_tool.unwrap_or(Info {
        kind: match plain.kind {
            Kind::Picture => "image",
            Kind::Sound => "audio",
            Kind::Film => "video",
        },
        width: plain.width,
        height: plain.height,
        fps: plain.fps,
        seconds: plain.duration,
        film_seconds: 0.0,
        video_codec: String::new(),
        audio_codec: if plain.has_sound { String::from("sound") } else { String::new() },
        channels: 0,
        rate: 0,
        kbps: 0,
        bytes,
        turned: 0,
    }))
}

// The seconds a film changes scene at. `limit` is how different two frames must be, from 0 to 1;
// 0.3 finds a cut and ignores a camera move.
pub fn scenes(path: &Path, limit: f64) -> Result<Vec<f64>, String> {
    let filter = format!("select='gt(scene,{limit:.2})',showinfo");
    let made = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(path)
        .args(["-an", "-vf", &filter, "-f", "null", "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(|why| format!("ffmpeg could not be started: {why}"))?;
    if !made.status.success() {
        return Err(format!("the scenes could not be found: {}", source::tail_of(&made.stderr)));
    }
    Ok(times_after(&String::from_utf8_lossy(&made.stderr), "pts_time:"))
}

// The stretches of a sound that are silent: (from, to) in seconds. A silence still going at the
// end of the file is closed at `end`.
pub fn silences(path: &Path, end: f64) -> Result<Vec<(f64, f64)>, String> {
    let made = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(path)
        .args(["-vn", "-af", "silencedetect=noise=-30dB:d=0.5", "-f", "null", "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(|why| format!("ffmpeg could not be started: {why}"))?;
    if !made.status.success() {
        return Err(format!("the silences could not be found: {}", source::tail_of(&made.stderr)));
    }
    let said = String::from_utf8_lossy(&made.stderr).to_string();
    let starts = times_after(&said, "silence_start:");
    let ends = times_after(&said, "silence_end:");
    Ok(starts
        .iter()
        .enumerate()
        .map(|(place, from)| (*from, ends.get(place).copied().unwrap_or(end)))
        .collect())
}

// Every number that follows a mark in a text, in order.
fn times_after(text: &str, mark: &str) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for line in text.lines() {
        if let Some(at) = line.find(mark) {
            let rest = &line[at + mark.len()..];
            let number: String = rest
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                .collect();
            if let Ok(value) = number.parse::<f64>() {
                out.push((value * 1000.0).round() / 1000.0);
            }
        }
    }
    out
}

// One picture of a film at a second, as PNG bytes, no wider than the width given.
pub fn grab(path: &Path, at: f64, width: u32) -> Result<Vec<u8>, String> {
    let made = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-ss", &format!("{at:.3}"), "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", &format!("scale='min({width},iw)':-2")])
        .args(["-f", "image2pipe", "-vcodec", "png", "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(|why| format!("ffmpeg could not be started: {why}"))?;
    if !made.status.success() || made.stdout.is_empty() {
        return Err(format!("no picture at {} s: {}", trim(at), source::tail_of(&made.stderr)));
    }
    Ok(made.stdout)
}

// The seconds a call wants pictures at: a list of seconds, or a number that is how many to take,
// spread over the length of the file. Nothing when the call asked for none.
pub fn moments(given: Option<&Value>, whole: f64) -> Vec<f64> {
    let spread = |count: usize| -> Vec<f64> {
        let count = count.clamp(1, MOST_FRAMES);
        (0..count)
            .map(|place| ((whole * (place as f64 + 0.5) / count as f64) * 100.0).round() / 100.0)
            .collect()
    };
    match given {
        Some(Value::Array(rows)) => rows
            .iter()
            .filter_map(Value::as_f64)
            .filter(|one| *one >= 0.0)
            .map(|one| one.min((whole - 0.05).max(0.0)))
            .take(MOST_FRAMES)
            .collect(),
        Some(Value::Number(count)) => {
            let count = count.as_f64().unwrap_or(0.0);
            if count >= 1.0 {
                spread(count as usize)
            } else {
                Vec::new()
            }
        }
        Some(Value::Bool(true)) => spread(4),
        _ => Vec::new(),
    }
}

// The names of the files a call is about: `files` as a list, or `file` as one name.
fn names_of(given: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in ["files", "file", "media", "path"] {
        match given.get(key) {
            Some(Value::Array(rows)) => out.extend(rows.iter().filter_map(Value::as_str).flat_map(crate::download::names_in)),
            Some(Value::String(one)) => out.extend(crate::download::names_in(one)),
            _ => {}
        }
    }
    out.retain(|one| !one.trim().is_empty());
    out
}

// The tool.
pub fn run(given: &Value, workdir: &Path, room: &Path, vision: bool, jailed: bool) -> Made {
    let names = names_of(given);
    if names.is_empty() {
        return refused(String::from(
            "name the file to look at as `file`, or several as `files`, for example \
             {\"file\":\"clip.mp4\",\"frames\":3}.",
        ));
    }
    let want_scenes = given.get("scenes").is_some_and(|one| one.as_bool().unwrap_or_else(|| one.as_f64().is_some()));
    let limit = given.get("scenes").and_then(Value::as_f64).filter(|one| *one > 0.0 && *one < 1.0).unwrap_or(0.3);
    let want_silence = given.get("silence").and_then(Value::as_bool).unwrap_or(false);
    let mut lines: Vec<String> = Vec::new();
    let mut pictures = Vec::new();
    let mut shown: Vec<String> = Vec::new();
    let mut left = names.len().saturating_sub(MOST_FILES);
    for name in names.iter().take(MOST_FILES) {
        let path = match found(workdir, room, name, jailed) {
            Ok(path) => path,
            Err(why) => {
                lines.push(format!("{name}: {why}"));
                continue;
            }
        };
        let one = match info(&path) {
            Ok(one) => one,
            Err(why) => {
                lines.push(format!("{name}: could not be read: {why}"));
                continue;
            }
        };
        lines.push(line_of(name, &one));
        if one.kind == "audio" && !source::has_ffmpeg() {
            continue;
        }
        if want_scenes && one.kind == "video" {
            match scenes(&path, limit) {
                Ok(cuts) if cuts.is_empty() => lines.push(String::from("  scenes: no cuts found; it is one shot")),
                Ok(cuts) => {
                    let listed: Vec<String> = cuts.iter().take(MOST_LISTED).map(|one| trim(*one)).collect();
                    let more = cuts.len().saturating_sub(MOST_LISTED);
                    lines.push(format!(
                        "  scenes: {} cuts at {} s{}",
                        cuts.len(),
                        listed.join(", "),
                        if more > 0 { format!(" and {more} more") } else { String::new() }
                    ));
                }
                Err(why) => lines.push(format!("  scenes: {why}")),
            }
        }
        if want_silence && !one.audio_codec.is_empty() {
            match silences(&path, one.seconds) {
                Ok(held) if held.is_empty() => lines.push(String::from("  silence: none longer than half a second")),
                Ok(held) => {
                    let listed: Vec<String> = held
                        .iter()
                        .take(MOST_LISTED)
                        .map(|(from, to)| format!("{}-{}", trim(*from), trim(*to)))
                        .collect();
                    lines.push(format!("  silence: {} s", listed.join(", ")));
                }
                Err(why) => lines.push(format!("  silence: {why}")),
            }
        }
        let wants = moments(given.get("frames").or_else(|| given.get("look")), one.seconds);
        if !wants.is_empty() && one.kind != "audio" {
            if !vision {
                lines.push(String::from("  frames: this model cannot be shown pictures"));
            } else if one.kind == "image" {
                match source::read_still(&path, FRAME_WIDTH) {
                    Ok(frame) => {
                        if let Ok(bytes) = frame.png() {
                            if pictures.len() < MOST_FRAMES {
                                pictures.push(picture_of(bytes, name.clone()));
                                shown.push(format!("{name}"));
                            }
                        }
                    }
                    Err(why) => lines.push(format!("  frames: {why}")),
                }
            } else {
                let mut taken: Vec<String> = Vec::new();
                for at in wants {
                    if pictures.len() >= MOST_FRAMES {
                        left += 1;
                        continue;
                    }
                    match grab(&path, at, FRAME_WIDTH) {
                        Ok(bytes) => {
                            pictures.push(picture_of(bytes, format!("{name} at {} s", trim(at))));
                            taken.push(trim(at));
                        }
                        Err(why) => lines.push(format!("  frames: {why}")),
                    }
                }
                if !taken.is_empty() {
                    lines.push(format!("  frames attached at {} s", taken.join(", ")));
                }
            }
        }
    }
    if !shown.is_empty() {
        lines.push(format!("image attached: {}", shown.join(", ")));
    }
    if left > 0 {
        lines.push(format!("{left} more not looked at: a call takes at most {MOST_FILES} files and {MOST_FRAMES} pictures."));
    }
    if pictures.is_empty() {
        super::told(lines.join("\n"))
    } else {
        told_with(lines.join("\n"), pictures)
    }
}

#[cfg(test)]
mod checks {
    use super::*;

    #[test]
    fn files_written_as_text_are_read_as_files() {
        let given = serde_json::json!({"files": "[\"a.mp4\", \"b.mp4\"]"});
        assert_eq!(names_of(&given), vec!["a.mp4", "b.mp4"]);
        let given = serde_json::json!({"file": "[\"a.mp4\"]"});
        assert_eq!(names_of(&given), vec!["a.mp4"]);
    }

    #[test]
    fn a_film_is_told_in_one_line() {
        let text = br#"{"streams":[{"codec_type":"video","codec_name":"h264","width":1080,"height":1920,"avg_frame_rate":"30000/1001","side_data_list":[{"rotation":-90}]},{"codec_type":"audio","codec_name":"aac","channels":2,"sample_rate":"48000"}],"format":{"duration":"12.4","bit_rate":"2400000"}}"#;
        let one = info_from_ffprobe(text, Kind::Film, 3_700_000).unwrap();
        assert_eq!((one.width, one.height), (1920, 1080), "a turned film is told upright");
        assert!((one.fps - 29.97).abs() < 0.01);
        let said = line_of("clip.mp4", &one);
        assert!(said.contains("video 1920x1080, 29.97 fps, 12.4 s"), "{said}");
        assert!(said.contains("h264 + aac (stereo, 48000 Hz)"), "{said}");
        assert!(said.contains("2400 kb/s") && said.contains("3.5 MB"), "{said}");
        assert!(said.contains("turned -90 degrees"), "{said}");
    }

    #[test]
    fn a_picture_and_a_sound_are_told_plainly() {
        let picture = Info { kind: "image", width: 800, height: 600, bytes: 40_000, ..Info::default() };
        assert_eq!(line_of("a.png", &picture), "a.png: image 800x600, 39 KB");
        let sound = Info { kind: "audio", seconds: 125.5, audio_codec: "mp3".into(), channels: 1, rate: 44100, ..Info::default() };
        let said = line_of("v.mp3", &sound);
        assert!(said.contains("audio 125.5 s (2m06s)") && said.contains("mp3 (mono, 44100 Hz)"), "{said}");
        let silent = Info { kind: "video", width: 10, height: 10, fps: 25.0, seconds: 1.0, video_codec: "h264".into(), ..Info::default() };
        assert!(line_of("s.mp4", &silent).contains("no sound"));
    }

    #[test]
    fn times_are_read_from_the_words_of_ffmpeg() {
        let text = "[Parsed_showinfo_1 @ 0x1] n: 0 pts: 52 pts_time:2.1 pos: 1\n[x] n: 1 pts_time:5.84 pos: 2\nnoise";
        assert_eq!(times_after(text, "pts_time:"), vec![2.1, 5.84]);
        let quiet = "[silencedetect @ 0x2] silence_start: 3.0\n[silencedetect @ 0x2] silence_end: 4.25 | silence_duration: 1.25\n";
        assert_eq!(times_after(quiet, "silence_start:"), vec![3.0]);
        assert_eq!(times_after(quiet, "silence_end:"), vec![4.25]);
    }

    #[test]
    fn the_pictures_asked_for_are_a_list_or_a_count() {
        assert_eq!(moments(Some(&serde_json::json!([1.0, 99.0, -2.0])), 10.0), vec![1.0, 9.95]);
        assert_eq!(moments(Some(&serde_json::json!(2)), 10.0), vec![2.5, 7.5]);
        assert_eq!(moments(Some(&serde_json::json!(true)), 8.0).len(), 4);
        assert!(moments(Some(&serde_json::json!(0)), 10.0).is_empty());
        assert!(moments(None, 10.0).is_empty());
        assert_eq!(moments(Some(&serde_json::json!(50)), 10.0).len(), MOST_FRAMES);
    }

    // With a real ffmpeg the whole tool runs on a film made on the spot.
    #[test]
    fn a_made_film_is_looked_at() {
        if !source::has_ffmpeg() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("media-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clip.mp4");
        let made = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=duration=2:size=320x240:rate=10", "-f", "lavfi", "-i", "sine=duration=2", "-shortest", "-pix_fmt", "yuv420p"])
            .arg(&file)
            .status()
            .unwrap();
        assert!(made.success());
        let given = serde_json::json!({"file": "clip.mp4", "frames": 2, "silence": true, "scenes": true});
        let done = run(&given, &dir, &dir, true, false);
        assert!(done.report.ok, "{}", done.report.output);
        assert!(done.report.output.contains("video 320x240, 10 fps, 2"), "{}", done.report.output);
        assert!(done.report.output.contains("scenes:"), "{}", done.report.output);
        assert_eq!(done.pictures.len(), 2, "{}", done.report.output);
        // A name nothing answers to is said on its own line and does not stop the rest.
        let two = serde_json::json!({"files": ["clip.mp4", "gone.mp4"]});
        let said = run(&two, &dir, &dir, false, false).report.output;
        assert!(said.contains("clip.mp4: video") && said.contains("gone.mp4:"), "{said}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
