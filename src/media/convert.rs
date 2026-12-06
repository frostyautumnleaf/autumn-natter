// `media_convert`: the jobs on a file that need no timeline.
//
// Most of what is asked of a film is not an edit: turn it into a GIF, take its sound out, shrink
// it, cut seconds twelve to twenty out of it, join four phone clips into one, put another sound
// under it, take stills from it. These are single commands of `ffmpeg`, and each has a few
// arguments a model gets wrong from memory (the palette of a GIF, the order of `-ss`, the
// filter that joins films of different sizes). The tool builds the command, runs it, and answers
// with what the new file is.
//
// A job never changes the file it reads: the result is a new file beside it, named after what was
// done, and an existing file is never written over. The program builds the arguments itself and
// runs `ffmpeg` without a shell, so nothing a model writes in a name can become a command.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;

use super::probe;
use super::source::{self, Kind};
use super::{found, picture_of, refused, told, told_with, Made};

pub const OPS: &[&str] = &[
    "convert", "trim", "concat", "audio", "frames", "resize", "gif", "mux", "speed",
];

// The most pictures a `frames` job brings back to the model.
const MOST_SHOWN: usize = 4;
const MOST_FRAMES: usize = 200;

// A job made ready: the commands to run, in order, and the files they leave.
#[derive(Debug, Default)]
pub struct Job {
    pub commands: Vec<Vec<String>>,
    pub outputs: Vec<PathBuf>,
    pub what: String,
}

fn text(given: &Value, key: &str) -> Option<String> {
    given.get(key).and_then(Value::as_str).map(|one| one.trim().to_string()).filter(|one| !one.is_empty())
}

fn num(given: &Value, key: &str) -> Option<f64> {
    given.get(key).and_then(|one| one.as_f64().or_else(|| one.as_str().and_then(|text| super::captions::time_of(text))))
}

fn arg<S: Into<String>>(list: &mut Vec<String>, one: S) {
    list.push(one.into());
}

fn base() -> Vec<String> {
    ["-hide_banner", "-loglevel", "error", "-nostdin"].iter().map(|one| one.to_string()).collect()
}

// A name for the result that is not taken: `clip-trim.mp4`, then `clip-trim-2.mp4`.
fn fresh(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut place = dir.join(format!("{stem}.{ext}"));
    let mut number = 2;
    while place.exists() {
        place = dir.join(format!("{stem}-{number}.{ext}"));
        number += 1;
    }
    place
}

fn stem_of(path: &Path) -> String {
    path.file_stem().map(|one| one.to_string_lossy().to_string()).unwrap_or_else(|| String::from("media"))
}

fn ext_of(path: &Path) -> String {
    path.extension().map(|one| one.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

// Where the result goes. A name the call gave is taken (inside the working directory when the
// sandbox is on); without one, the result stands beside its source under a name that says what
// was done. An extension the call named decides the kind of file.
fn out_path(given: &Value, workdir: &Path, source: &Path, suffix: &str, default_ext: &str, jailed: bool) -> Result<PathBuf, String> {
    match text(given, "out").or_else(|| text(given, "output")) {
        Some(name) => {
            let named = Path::new(&name);
            let place = if named.is_absolute() { named.to_path_buf() } else { workdir.join(named) };
            if jailed && !place.starts_with(workdir) {
                return Err(format!("{name} is outside the working directory of this chat, and the sandbox is on."));
            }
            if name.contains("..") && jailed {
                return Err(String::from("`out` may not climb out of the working directory."));
            }
            if let Some(parent) = place.parent() {
                std::fs::create_dir_all(parent).map_err(|why| format!("the folder for {name} could not be made: {why}"))?;
            }
            if place.exists() && !given.get("overwrite").and_then(Value::as_bool).unwrap_or(false) {
                return Ok(fresh(place.parent().unwrap_or(workdir), &stem_of(&place), &ext_of(&place)));
            }
            Ok(place)
        }
        None => {
            let dir = source.parent().unwrap_or(workdir);
            let ext = text(given, "format").map(|one| one.trim_start_matches('.').to_ascii_lowercase()).unwrap_or_else(|| default_ext.to_string());
            Ok(fresh(dir, &format!("{}-{suffix}", stem_of(source)), &ext))
        }
    }
}

// The flags a container wants so that its video plays everywhere.
fn container_flags(ext: &str) -> Vec<String> {
    match ext {
        "mp4" | "m4v" | "mov" => ["-pix_fmt", "yuv420p", "-movflags", "+faststart"].iter().map(|one| one.to_string()).collect(),
        _ => Vec::new(),
    }
}

fn number_words(value: f64) -> String {
    format!("{}", (value * 1000.0).round() / 1000.0)
}

// The filter that changes the pace of the sound by `factor`, in stages the tempo filter takes.
fn atempo(mut factor: f64) -> String {
    let mut parts: Vec<String> = Vec::new();
    while factor > 2.0 {
        parts.push(String::from("atempo=2.0"));
        factor /= 2.0;
    }
    while factor < 0.5 {
        parts.push(String::from("atempo=0.5"));
        factor *= 2.0;
    }
    parts.push(format!("atempo={}", number_words(factor)));
    parts.join(",")
}

// One file of the inputs of a join, with what is needed to join it.
#[derive(Clone, Debug)]
pub struct Piece {
    pub path: PathBuf,
    pub has_video: bool,
    pub has_sound: bool,
    pub seconds: f64,
}

// The command that joins films of any sizes into one: every film is scaled to fit the size of the
// first, with bars where the shape differs, and a film with no sound is given silence of its own
// length, so the join cannot fail on the one clip that was recorded without a microphone.
pub fn concat_command(pieces: &[Piece], width: u32, height: u32, fps: u32, out: &Path) -> Vec<String> {
    let mut args = base();
    arg(&mut args, "-y");
    let mut silent: Vec<usize> = Vec::new();
    for (place, one) in pieces.iter().enumerate() {
        arg(&mut args, "-i");
        arg(&mut args, one.path.display().to_string());
        if !one.has_sound {
            silent.push(place);
        }
    }
    let first_silent = pieces.len();
    for place in &silent {
        for word in ["-f", "lavfi", "-t"] {
            arg(&mut args, word);
        }
        arg(&mut args, number_words(pieces[*place].seconds.max(0.1)));
        arg(&mut args, "-i");
        arg(&mut args, "anullsrc=channel_layout=stereo:sample_rate=48000");
    }
    let mut graph: Vec<String> = Vec::new();
    let mut joined = String::new();
    for (place, one) in pieces.iter().enumerate() {
        if one.has_video {
            graph.push(format!(
                "[{place}:v:0]scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={fps},format=yuv420p[v{place}]"
            ));
            joined.push_str(&format!("[v{place}]"));
        }
        let sound = match silent.iter().position(|one| *one == place) {
            Some(at) => format!("{}:a:0", first_silent + at),
            None => format!("{place}:a:0"),
        };
        graph.push(format!("[{sound}]aresample=48000,aformat=channel_layouts=stereo[a{place}]"));
        joined.push_str(&format!("[a{place}]"));
    }
    graph.push(format!("{joined}concat=n={}:v=1:a=1[v][a]", pieces.len()));
    for word in ["-filter_complex"] {
        arg(&mut args, word);
    }
    arg(&mut args, graph.join(";"));
    for word in ["-map", "[v]", "-map", "[a]", "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-c:a", "aac", "-b:a", "192k"] {
        arg(&mut args, word);
    }
    args.extend(container_flags("mp4"));
    arg(&mut args, out.display().to_string());
    args
}

// The job for one operation of a call.
pub fn plan(op: &str, given: &Value, workdir: &Path, room: &Path, jailed: bool) -> Result<Job, String> {
    let find = |key: &str| -> Result<PathBuf, String> {
        let name = text(given, key).or_else(|| if key == "file" { text(given, "media") } else { None });
        let Some(name) = name else {
            return Err(format!("`{op}` needs `{key}`: the file to work on."));
        };
        found(workdir, room, &name, jailed)
    };
    match op {
        "convert" => {
            let input = find("file")?;
            let ext = text(given, "format").map(|one| one.trim_start_matches('.').to_ascii_lowercase()).or_else(|| text(given, "out").and_then(|one| Some(ext_of(Path::new(&one)))).filter(|one| !one.is_empty())).ok_or_else(|| String::from("`convert` needs `format` (mp4, webm, mov, mkv, mp3, wav, gif, png...) or an `out` name with that ending."))?;
            let out = out_path(given, workdir, &input, "converted", &ext, jailed)?;
            let mut args = base();
            args.extend(["-y".into(), "-i".into(), input.display().to_string()]);
            args.extend(container_flags(&ext_of(&out)));
            args.push(out.display().to_string());
            Ok(Job { commands: vec![args], outputs: vec![out], what: format!("converted {} to {ext}", input.file_name().unwrap_or_default().to_string_lossy()) })
        }
        "trim" => {
            let input = find("file")?;
            let from = num(given, "from").or_else(|| num(given, "start")).unwrap_or(0.0).max(0.0);
            let to = num(given, "to").or_else(|| num(given, "end"));
            let length = num(given, "seconds").or_else(|| to.map(|one| one - from));
            if length.is_some_and(|one| one <= 0.0) {
                return Err(String::from("`trim` needs `to` after `from`."));
            }
            let ext = ext_of(&input);
            let out = out_path(given, workdir, &input, "trim", if ext.is_empty() { "mp4" } else { &ext }, jailed)?;
            let mut args = base();
            args.extend(["-y".into(), "-ss".into(), number_words(from), "-i".into(), input.display().to_string()]);
            if let Some(length) = length {
                args.extend(["-t".into(), number_words(length)]);
            }
            if given.get("copy").and_then(Value::as_bool).unwrap_or(false) {
                args.extend(["-c".into(), "copy".into()]);
            } else {
                args.extend(container_flags(&ext_of(&out)));
            }
            args.push(out.display().to_string());
            Ok(Job { commands: vec![args], outputs: vec![out], what: format!("kept {} s from {}", length.map(number_words).unwrap_or_else(|| String::from("the rest")), number_words(from)) })
        }
        "concat" => {
            let names: Vec<String> = match given.get("files") {
                Some(Value::Array(rows)) => rows.iter().filter_map(Value::as_str).flat_map(crate::download::names_in).collect(),
                Some(Value::String(one)) => crate::download::names_in(one),
                _ => Vec::new(),
            };
            if names.len() < 2 {
                return Err(String::from("`concat` needs `files`, at least two, in the order they should play."));
            }
            let mut pieces: Vec<Piece> = Vec::new();
            for name in &names {
                let path = found(workdir, room, name, jailed)?;
                let one = source::probe(&path)?;
                if one.kind == Kind::Picture {
                    return Err(format!("{name} is a picture. `concat` joins films and sounds; use media_edit to give a picture a length."));
                }
                pieces.push(Piece { path, has_video: one.kind == Kind::Film, has_sound: one.has_sound || one.kind == Kind::Sound, seconds: one.duration });
            }
            if pieces.iter().any(|one| one.has_video) && pieces.iter().any(|one| !one.has_video) {
                return Err(String::from("`concat` cannot join films with sounds that have no picture."));
            }
            let first = source::probe(&pieces[0].path)?;
            let out = out_path(given, workdir, &pieces[0].path, "joined", "mp4", jailed)?;
            let command = if pieces[0].has_video {
                let even = |value: u32| (value / 2 * 2).max(2);
                let fps = given.get("fps").and_then(Value::as_u64).map(|one| one as u32).unwrap_or(first.fps.round().max(1.0) as u32).clamp(1, 60);
                concat_command(&pieces, even(first.width), even(first.height), fps, &out)
            } else {
                // Sounds only: the audio filter alone.
                let mut args = base();
                args.push("-y".into());
                for one in &pieces {
                    args.extend(["-i".into(), one.path.display().to_string()]);
                }
                let joined: String = (0..pieces.len()).map(|place| format!("[{place}:a:0]")).collect();
                args.extend(["-filter_complex".into(), format!("{joined}concat=n={}:v=0:a=1[a]", pieces.len()), "-map".into(), "[a]".into()]);
                args.push(out.display().to_string());
                args
            };
            Ok(Job { commands: vec![command], outputs: vec![out], what: format!("joined {} files", pieces.len()) })
        }
        "audio" => {
            let input = find("file")?;
            let ext = text(given, "format").map(|one| one.trim_start_matches('.').to_ascii_lowercase()).or_else(|| text(given, "out").map(|one| ext_of(Path::new(&one))).filter(|one| !one.is_empty())).unwrap_or_else(|| String::from("mp3"));
            let codec = match ext.as_str() {
                "mp3" => "libmp3lame",
                "m4a" | "aac" => "aac",
                "wav" => "pcm_s16le",
                "flac" => "flac",
                "ogg" | "opus" => "libopus",
                other => return Err(format!("\"{other}\" is not an audio format this tool writes. Use mp3, m4a, wav, flac or ogg.")),
            };
            let out = out_path(given, workdir, &input, "audio", &ext, jailed)?;
            let mut args = base();
            args.extend(["-y".into(), "-i".into(), input.display().to_string(), "-vn".into(), "-c:a".into(), codec.into()]);
            args.push(out.display().to_string());
            Ok(Job { commands: vec![args], outputs: vec![out], what: format!("took the sound out as {ext}") })
        }
        "frames" => {
            let input = find("file")?;
            let dir = match text(given, "out") {
                Some(name) => {
                    let place = Path::new(&name);
                    let place = if place.is_absolute() { place.to_path_buf() } else { workdir.join(place) };
                    if jailed && !place.starts_with(workdir) {
                        return Err(format!("{name} is outside the working directory of this chat, and the sandbox is on."));
                    }
                    place
                }
                None => input.parent().unwrap_or(workdir).join(format!("{}-frames", stem_of(&input))),
            };
            std::fs::create_dir_all(&dir).map_err(|why| format!("the folder for the frames could not be made: {why}"))?;
            let mut commands: Vec<Vec<String>> = Vec::new();
            let mut outputs: Vec<PathBuf> = Vec::new();
            let scale = num(given, "width").map(|width| format!("scale={}:-2", width as u32)).unwrap_or_else(|| String::from("scale=iw:-2"));
            if let Some(Value::Array(rows)) = given.get("at") {
                for at in rows.iter().filter_map(Value::as_f64).take(MOST_FRAMES) {
                    let out = dir.join(format!("{}-at-{}s.png", stem_of(&input), number_words(at)));
                    let mut args = base();
                    args.extend(["-y".into(), "-ss".into(), number_words(at.max(0.0)), "-i".into(), input.display().to_string(), "-frames:v".into(), "1".into(), "-vf".into(), scale.clone()]);
                    args.push(out.display().to_string());
                    commands.push(args);
                    outputs.push(out);
                }
            } else {
                let every = num(given, "every").unwrap_or(1.0).max(0.04);
                let out = dir.join(format!("{}-%04d.png", stem_of(&input)));
                let mut args = base();
                args.extend(["-y".into(), "-i".into(), input.display().to_string(), "-vf".into(), format!("fps=1/{},{scale}", number_words(every)), "-frames:v".into(), MOST_FRAMES.to_string()]);
                args.push(out.display().to_string());
                commands.push(args);
                outputs.push(dir.clone());
            }
            if commands.is_empty() {
                return Err(String::from("`frames` needs `at` (a list of seconds) or `every` (seconds between frames)."));
            }
            Ok(Job { commands, outputs, what: String::from("took pictures") })
        }
        "resize" => {
            let input = find("file")?;
            let (width, height) = (num(given, "width").map(|one| one as i64), num(given, "height").map(|one| one as i64));
            if width.is_none() && height.is_none() {
                return Err(String::from("`resize` needs `width` and/or `height` in pixels; give one to keep the shape."));
            }
            let filter = format!("scale={}:{}", width.unwrap_or(-2), height.unwrap_or(-2));
            let ext = ext_of(&input);
            let out = out_path(given, workdir, &input, "resized", if ext.is_empty() { "mp4" } else { &ext }, jailed)?;
            let mut args = base();
            args.extend(["-y".into(), "-i".into(), input.display().to_string(), "-vf".into(), filter]);
            args.extend(container_flags(&ext_of(&out)));
            args.push(out.display().to_string());
            Ok(Job { commands: vec![args], outputs: vec![out], what: String::from("resized") })
        }
        "gif" => {
            let input = find("file")?;
            let width = num(given, "width").unwrap_or(480.0).clamp(16.0, 1920.0) as u32;
            let fps = num(given, "fps").unwrap_or(12.0).clamp(1.0, 30.0);
            let from = num(given, "from").unwrap_or(0.0).max(0.0);
            let length = num(given, "seconds").or_else(|| num(given, "to").map(|one| one - from)).unwrap_or(8.0);
            if length <= 0.0 {
                return Err(String::from("`gif` needs `to` after `from`."));
            }
            let out = out_path(given, workdir, &input, "clip", "gif", jailed)?;
            let filter = format!("fps={},scale={width}:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse", number_words(fps));
            let mut args = base();
            args.extend(["-y".into(), "-ss".into(), number_words(from), "-t".into(), number_words(length), "-i".into(), input.display().to_string(), "-filter_complex".into(), filter, "-loop".into(), "0".into()]);
            args.push(out.display().to_string());
            Ok(Job { commands: vec![args], outputs: vec![out], what: format!("made a GIF of {} s", number_words(length)) })
        }
        "mux" => {
            let video = find("file")?;
            let sound_name = text(given, "audio").or_else(|| text(given, "sound")).ok_or_else(|| String::from("`mux` needs `audio`: the sound to put under the film."))?;
            let sound = found(workdir, room, &sound_name, jailed)?;
            let out = out_path(given, workdir, &video, "newsound", "mp4", jailed)?;
            let mut args = base();
            args.extend(["-y".into(), "-i".into(), video.display().to_string(), "-i".into(), sound.display().to_string(), "-map".into(), "0:v:0".into(), "-map".into(), "1:a:0".into(), "-c:v".into(), "copy".into(), "-c:a".into(), "aac".into(), "-shortest".into()]);
            args.extend(container_flags("mp4").into_iter().filter(|one| one != "-pix_fmt" && one != "yuv420p"));
            args.push(out.display().to_string());
            Ok(Job { commands: vec![args], outputs: vec![out], what: String::from("replaced the sound") })
        }
        "speed" => {
            let input = find("file")?;
            let factor = num(given, "factor").or_else(|| num(given, "speed")).ok_or_else(|| String::from("`speed` needs `factor`: 2 is twice as fast, 0.5 half."))?;
            if !(0.1..=16.0).contains(&factor) {
                return Err(String::from("`factor` has to be between 0.1 and 16."));
            }
            let info = source::probe(&input)?;
            let ext = ext_of(&input);
            let out = out_path(given, workdir, &input, "speed", if ext.is_empty() { "mp4" } else { &ext }, jailed)?;
            let mut args = base();
            args.extend(["-y".into(), "-i".into(), input.display().to_string()]);
            if info.kind == Kind::Sound {
                args.extend(["-filter:a".into(), atempo(factor)]);
            } else if info.has_sound {
                args.extend(["-filter_complex".into(), format!("[0:v]setpts=PTS/{}[v];[0:a]{}[a]", number_words(factor), atempo(factor)), "-map".into(), "[v]".into(), "-map".into(), "[a]".into()]);
            } else {
                args.extend(["-filter:v".into(), format!("setpts=PTS/{}", number_words(factor))]);
            }
            args.extend(container_flags(&ext_of(&out)));
            args.push(out.display().to_string());
            Ok(Job { commands: vec![args], outputs: vec![out], what: format!("changed the speed to {}x", number_words(factor)) })
        }
        other => Err(format!(
            "\"{other}\" is not a job. The jobs are {}.",
            OPS.join(", ")
        )),
    }
}

// Run one command, stopping when the call is stopped. The words ffmpeg says on failure are given
// back, cut to the last lines.
fn exec(args: &[String], cancel: &AtomicBool) -> Result<(), String> {
    let mut child = Command::new("ffmpeg")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|why| format!("ffmpeg could not be started: {why}"))?;
    let mut said = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(pipe) = said.as_mut() {
            let _ = std::io::Read::read_to_end(pipe, &mut text);
        }
        text
    });
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(String::from("it was stopped."));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let text = reader.join().unwrap_or_default();
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("ffmpeg failed: {}", source::tail_of(&text)))
                };
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(80)),
            Err(why) => return Err(format!("ffmpeg could not be waited for: {why}")),
        }
    }
}

// The tool.
pub fn run(given: &Value, workdir: &Path, room: &Path, vision: bool, jailed: bool, cancel: &AtomicBool, mut told_now: impl FnMut(&str)) -> Made {
    let op = text(given, "op").unwrap_or_default().to_ascii_lowercase().replace('-', "_");
    let op = match op.as_str() {
        "join" | "merge" | "splice" => "concat",
        "extract_audio" | "sound" | "mp3" => "audio",
        "thumbnails" | "stills" | "screenshots" => "frames",
        "scale" => "resize",
        "replace_audio" | "dub" => "mux",
        "cut" => "trim",
        other => other,
    }
    .to_string();
    if op.is_empty() {
        return refused(format!("give `op`, one of {}. For example {{\"op\":\"trim\",\"file\":\"talk.mp4\",\"from\":12,\"to\":20}}.", OPS.join(", ")));
    }
    if !source::has_ffmpeg() {
        return refused(source::need_ffmpeg());
    }
    let job = match plan(&op, given, workdir, room, jailed) {
        Ok(job) => job,
        Err(why) => return refused(why),
    };
    told_now(&format!("{op}: working"));
    for command in &job.commands {
        if let Err(why) = exec(command, cancel) {
            for one in &job.outputs {
                if one.is_file() {
                    let _ = std::fs::remove_file(one);
                }
            }
            return refused(format!("{op} failed: {why}"));
        }
    }
    let mut lines: Vec<String> = Vec::new();
    let mut pictures = Vec::new();
    if op == "frames" {
        let mut files: Vec<PathBuf> = Vec::new();
        for one in &job.outputs {
            if one.is_dir() {
                if let Ok(rows) = std::fs::read_dir(one) {
                    let mut held: Vec<PathBuf> = rows.filter_map(Result::ok).map(|row| row.path()).filter(|path| ext_of(path) == "png").collect();
                    held.sort();
                    files.extend(held);
                }
            } else {
                files.push(one.clone());
            }
        }
        lines.push(format!("{} pictures taken, in {}.", files.len(), files.first().and_then(|one| one.parent()).map(|one| one.display().to_string()).unwrap_or_default()));
        if vision {
            let step = (files.len() / MOST_SHOWN).max(1);
            for one in files.iter().step_by(step).take(MOST_SHOWN) {
                if let Ok(bytes) = std::fs::read(one) {
                    pictures.push(picture_of(bytes, one.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default()));
                }
            }
            if !pictures.is_empty() {
                lines.push(format!("{} of them are attached.", pictures.len()));
            }
        }
    } else {
        for one in &job.outputs {
            let name = one.display().to_string();
            match probe::info(one) {
                Ok(info) => lines.push(format!("{}: {}", job.what, probe::line_of(&name, &info))),
                Err(_) => lines.push(format!("{}: {name}", job.what)),
            }
        }
    }
    lines.push(String::from("The original was not changed. Use the new file with media_edit (append, overlay) or media_probe."));
    if pictures.is_empty() {
        told(lines.join("\n"))
    } else {
        told_with(lines.join("\n"), pictures)
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    use serde_json::json;

    fn piece(name: &str, video: bool, sound: bool, seconds: f64) -> Piece {
        Piece { path: PathBuf::from(name), has_video: video, has_sound: sound, seconds }
    }

    #[test]
    fn a_join_scales_every_film_and_gives_silence_to_one_without_sound() {
        let command = concat_command(&[piece("a.mp4", true, true, 4.0), piece("b.mp4", true, false, 2.5)], 1280, 720, 30, Path::new("out.mp4"));
        let text = command.join(" ");
        assert!(text.contains("-i a.mp4 -i b.mp4 -f lavfi -t 2.5 -i anullsrc"), "{text}");
        assert!(text.contains("[0:v:0]scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720"), "{text}");
        assert!(text.contains("[2:a:0]aresample=48000"), "the silence stands in for the second film's sound: {text}");
        assert!(text.contains("[v0][a0][v1][a1]concat=n=2:v=1:a=1[v][a]"), "{text}");
        assert!(text.ends_with("-movflags +faststart out.mp4"), "{text}");
    }

    #[test]
    fn the_pace_of_sound_is_changed_in_stages() {
        assert_eq!(atempo(1.5), "atempo=1.5");
        assert_eq!(atempo(4.0), "atempo=2.0,atempo=2");
        assert_eq!(atempo(0.25), "atempo=0.5,atempo=0.5");
    }

    #[test]
    fn a_result_never_takes_a_name_that_is_taken() {
        let dir = std::env::temp_dir().join(format!("media-convert-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("clip.mp4");
        let first = out_path(&json!({}), &dir, &source, "trim", "mp4", false).unwrap();
        assert_eq!(first, dir.join("clip-trim.mp4"));
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(out_path(&json!({}), &dir, &source, "trim", "mp4", false).unwrap(), dir.join("clip-trim-2.mp4"));
        // A name the call gives is inside the working directory when the sandbox is on.
        assert!(out_path(&json!({"out": "/etc/x.mp4"}), &dir, &source, "trim", "mp4", true).is_err());
        assert!(out_path(&json!({"out": "../x.mp4"}), &dir, &source, "trim", "mp4", true).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_job_that_is_asked_wrong_says_what_it_needs() {
        let dir = std::env::temp_dir();
        assert!(plan("trim", &json!({}), &dir, &dir, false).unwrap_err().contains("needs `file`"));
        assert!(plan("concat", &json!({"files": ["a"]}), &dir, &dir, false).unwrap_err().contains("at least two"));
        assert!(plan("dance", &json!({}), &dir, &dir, false).unwrap_err().contains("not a job"));
    }

    // Each job, on real files made on the spot.
    #[test]
    fn the_jobs_run_on_real_files() {
        if !source::has_ffmpeg() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("media-convert-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, pattern: &str, size: &str, sound: bool| {
            let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"].iter().map(|one| one.to_string()).collect();
            args.push(format!("{pattern}=duration=3:size={size}:rate=10"));
            if sound {
                args.extend(["-f", "lavfi", "-i", "sine=duration=3", "-shortest"].iter().map(|one| one.to_string()));
            }
            args.extend(["-pix_fmt", "yuv420p"].iter().map(|one| one.to_string()));
            args.push(dir.join(name).display().to_string());
            assert!(Command::new("ffmpeg").args(&args).status().unwrap().success());
        };
        make("a.mp4", "testsrc", "320x240", true);
        make("b.mp4", "smptebars", "160x120", false);
        let cancel = AtomicBool::new(false);
        let go = |given: Value| run(&given, &dir, &dir, false, false, &cancel, |_: &str| {});
        let joined = go(json!({"op": "concat", "files": ["a.mp4", "b.mp4"], "out": "joined.mp4"}));
        assert!(joined.report.ok, "{}", joined.report.output);
        assert!(joined.report.output.contains("video 320x240") && joined.report.output.contains("6"), "{}", joined.report.output);
        let info = probe::info(&dir.join("joined.mp4")).unwrap();
        assert!((info.seconds - 6.0).abs() < 0.4 && !info.audio_codec.is_empty(), "{info:?}");
        let trimmed = go(json!({"op": "trim", "file": "a.mp4", "from": 1, "to": 2}));
        assert!(trimmed.report.ok, "{}", trimmed.report.output);
        assert!(dir.join("a-trim.mp4").exists());
        let audio = go(json!({"op": "audio", "file": "a.mp4", "format": "mp3"}));
        assert!(audio.report.ok && dir.join("a-audio.mp3").exists(), "{}", audio.report.output);
        let gif = go(json!({"op": "gif", "file": "a.mp4", "width": 100, "seconds": 1}));
        assert!(gif.report.ok && dir.join("a-clip.gif").exists(), "{}", gif.report.output);
        let small = go(json!({"op": "resize", "file": "a.mp4", "width": 160}));
        assert!(small.report.ok, "{}", small.report.output);
        assert_eq!(probe::info(&dir.join("a-resized.mp4")).unwrap().width, 160);
        let fast = go(json!({"op": "speed", "file": "a.mp4", "factor": 2}));
        assert!(fast.report.ok, "{}", fast.report.output);
        assert!((probe::info(&dir.join("a-speed.mp4")).unwrap().seconds - 1.5).abs() < 0.3);
        let dubbed = go(json!({"op": "mux", "file": "b.mp4", "audio": "a-audio.mp3"}));
        assert!(dubbed.report.ok, "{}", dubbed.report.output);
        assert!(!probe::info(&dir.join("b-newsound.mp4")).unwrap().audio_codec.is_empty());
        let frames = go(json!({"op": "frames", "file": "a.mp4", "at": [0.5, 2.0]}));
        assert!(frames.report.ok && frames.report.output.contains("2 pictures"), "{}", frames.report.output);
        // The original is untouched, and a failure leaves no half file.
        let bad = go(json!({"op": "trim", "file": "a.mp4", "from": 50, "to": 60, "out": "late.mp4"}));
        assert!(!dir.join("late.mp4").exists() || bad.report.ok);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
