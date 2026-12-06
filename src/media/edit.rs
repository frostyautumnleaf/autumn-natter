// `media_edit`: the cuts of a film, made as operations on its timeline.
//
// A composition is free layers, which is the right form for a graphic and the wrong form for
// splicing three films end to end: the model would have to work out every `from` and `to` by hand,
// and move all that follows when one clip is made shorter. This tool is the editor's hand over the
// same layers. A call carries a list of operations - append, insert, trim, split, cut, remove,
// move, speed, volume, fade, transition, overlay, title - and the tool does the arithmetic: where
// a clip starts, how long it runs, what moves when a gap opens or closes, how two clips overlap to
// make a transition.
//
// The operations are applied together or not at all. A call whose third operation is wrong
// changes nothing, says which operation it was and why, and may be sent again whole, so a model
// never has to work out what half a call did.
//
// Clips of one lane follow each other. A lane is a `track` name: `main` for the film itself,
// `overlay` for what stands over it, `audio` for sound, `titles` for words. Ripple edits - the
// ones that close a gap or open one - move the later clips of the same lane and leave the other
// lanes where they are.
//
// What comes back is the timeline as it now stands, in the units the operations take, so the
// next call is written from what the last one said and not from memory.

use std::path::Path;

use serde_json::{json, Value};

use super::source::{self, Kind, Media};
use super::story::{self, Key, Layer, Motion, Project};
use super::{fix_one_media, found, pair, peek, read, refused, still_words, told_with, write, Made};

pub const MAIN: &str = "main";
pub const OVERLAY: &str = "overlay";
pub const SOUND: &str = "audio";
pub const TITLES: &str = "titles";

// The operations, in the order they are described to the model.
pub const OPS: &[&str] = &[
    "append", "insert", "trim", "split", "cut", "remove", "move", "speed", "volume", "fade",
    "transition", "overlay", "title",
];

// The transitions between two clips. The direction is the way the new picture travels.
pub const TRANSITIONS: &[&str] = &[
    "cut", "fade", "dip", "wipe-left", "wipe-right", "wipe-up", "wipe-down", "slide-left",
    "slide-right", "slide-up", "slide-down", "push-left", "push-right", "push-up", "push-down",
    "zoom",
];

// The words a model may use for an operation, taken to the name this tool knows it by.
const OP_WORDS: &[(&str, &str)] = &[
    ("add", "append"),
    ("join", "append"),
    ("concat", "append"),
    ("splice", "insert"),
    ("clip", "trim"),
    ("cut_out", "cut"),
    ("delete", "remove"),
    ("ripple_delete", "remove"),
    ("shift", "move"),
    ("gain", "volume"),
    ("mute", "volume"),
    ("crossfade", "transition"),
    ("pip", "overlay"),
    ("caption", "title"),
    ("text", "title"),
];

const EPS: f64 = 0.001;

// ---------------------------------------------------------------- the timeline

// The moment a clip leaves the screen.
fn end_of(one: &Layer) -> f64 {
    let end = story::end_of(one);
    if end > 0.0 {
        end
    } else {
        one.from
    }
}

fn length_of(one: &Layer) -> f64 {
    (end_of(one) - one.from).max(0.0)
}

fn speed_of(one: &Layer) -> f64 {
    if one.speed.abs() < 0.01 {
        1.0
    } else {
        one.speed.abs()
    }
}

fn is_clip(one: &Layer) -> bool {
    matches!(one.kind.as_str(), "video" | "image" | "audio")
}

// The places of the clips of one lane, in the order they start.
fn lane(project: &Project, track: &str) -> Vec<usize> {
    let mut places: Vec<usize> = project
        .layers
        .iter()
        .enumerate()
        .filter(|(_, one)| is_clip(one) && one.track == track)
        .map(|(place, _)| place)
        .collect();
    places.sort_by(|a, b| {
        project.layers[*a]
            .from
            .partial_cmp(&project.layers[*b].from)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(b))
    });
    places
}

fn lane_end(project: &Project, track: &str) -> f64 {
    lane(project, track)
        .iter()
        .map(|place| end_of(&project.layers[*place]))
        .fold(0.0, f64::max)
}

// Move the clips of a lane that start after `after` by `delta` seconds, the one named by `except`
// excepted. A clip that would start before the beginning of the film stays at it.
fn shift(project: &mut Project, track: &str, after: f64, delta: f64, except: Option<usize>) {
    if delta.abs() < 1e-9 {
        return;
    }
    for place in lane(project, track) {
        if Some(place) == except {
            continue;
        }
        let one = &mut project.layers[place];
        if one.from > after + EPS {
            let was = one.from;
            one.from = (one.from + delta).max(0.0);
            if one.to > 0.0 {
                one.to = (one.to + (one.from - was)).max(one.from);
            }
        }
    }
}

// The clip a call names: by id, by name, or by its number in the list.
fn clip_at(project: &Project, said: &str) -> Result<usize, String> {
    story::find(&project.layers, said).ok_or_else(|| {
        format!("there is no clip \"{said}\". The clips are: {}", clips_words(project))
    })
}

// The ids and the names of the clips, to say what can be named.
fn clips_words(project: &Project) -> String {
    let held: Vec<String> = project
        .layers
        .iter()
        .filter(|one| is_clip(one))
        .take(12)
        .map(|one| format!("{} ({})", one.id, display_name(one)))
        .collect();
    if held.is_empty() {
        String::from("none yet")
    } else {
        held.join(", ")
    }
}

fn display_name(one: &Layer) -> String {
    if !one.name.is_empty() {
        return one.name.clone();
    }
    let file = Path::new(&one.media)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    if file.is_empty() {
        story::name_of(one)
    } else {
        file
    }
}

// The clip a call names in `clip`, or the last clip of the main lane when it names none.
fn target(project: &Project, op: &Value) -> Result<usize, String> {
    let said = story::text_of(op, "clip").or_else(|| story::text_of(op, "one")).unwrap_or_default();
    if said.is_empty() {
        return lane(project, MAIN)
            .last()
            .copied()
            .ok_or_else(|| String::from("name the clip as `clip`: there is nothing on the timeline yet."));
    }
    clip_at(project, &said)
}

fn number(op: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|key| story::number_of(op, key))
}

// A number of seconds without its unit, for the places that put the unit after a range.
fn seconds_words(value: f64) -> String {
    format!("{}", story::trim(value))
}

// ---------------------------------------------------------------- the clips

// What a file is, asked once and kept for the operations of the call.
struct Files {
    seen: Vec<(String, Media)>,
}

impl Files {
    fn media(&mut self, path: &Path) -> Result<Media, String> {
        let key = path.display().to_string();
        if let Some((_, one)) = self.seen.iter().find(|(held, _)| *held == key) {
            return Ok(one.clone());
        }
        let one = source::probe(path)?;
        self.seen.push((key, one.clone()));
        Ok(one)
    }
}

struct Ctx<'a> {
    project: Project,
    room: &'a Path,
    workdir: &'a Path,
    jailed: bool,
    files: Files,
    log: Vec<String>,
    notes: Vec<String>,
    // The last clip an operation made or changed, so the picture of the call is of the work.
    last: Option<String>,
}

// A clip made out of a file and the fields of an operation. The clip is not yet placed: `from`
// is left at nought for the operation to set.
pub fn make_clip(media: &Media, op: &Value, name: &str, lane_name: &str) -> Result<Layer, String> {
    let mut one = Layer::default();
    one.name = name.to_string();
    one.track = lane_name.to_string();
    one.fit = story::text_of(op, "fit").unwrap_or_else(|| String::from("contain"));
    let speed = number(op, &["speed"]).unwrap_or(1.0);
    if speed <= 0.0 {
        return Err(String::from("`speed` is how many times faster to play: 2 is twice as fast, 0.5 half. Reverse playback is not supported."));
    }
    let given_in = number(op, &["in", "start"]).unwrap_or(0.0).max(0.0);
    let wanted = number(op, &["seconds", "length", "duration"]);
    match media.kind {
        Kind::Picture => {
            one.kind = String::from("image");
            one.w = 1.0;
            one.h = 1.0;
            let seconds = wanted.unwrap_or(3.0);
            if seconds <= 0.0 {
                return Err(String::from("`seconds` has to be above zero."));
            }
            one.to = seconds;
        }
        Kind::Film | Kind::Sound => {
            one.kind = String::from(if media.kind == Kind::Film { "video" } else { "audio" });
            let total = media.duration;
            let given_out = number(op, &["out", "end"]);
            let out = match (given_out, wanted) {
                (Some(out), _) => out,
                (None, Some(seconds)) => given_in + seconds * speed,
                (None, None) => total,
            };
            let out = if total > 0.0 { out.min(total) } else { out };
            if out <= given_in + 1e-6 {
                return Err(format!(
                    "the part to use is empty: it starts at {} s of the file, which is {} s long.",
                    seconds_words(given_in),
                    seconds_words(total)
                ));
            }
            one.in_at = given_in;
            one.out_at = out;
            one.speed = speed;
            one.to = (out - given_in) / speed;
            one.hold = false;
            if media.kind == Kind::Film {
                one.w = 1.0;
                one.h = 1.0;
                one.volume = if media.has_sound {
                    number(op, &["volume"]).unwrap_or(1.0).clamp(0.0, 4.0)
                } else {
                    0.0
                };
            } else {
                one.volume = number(op, &["volume"]).unwrap_or(1.0).clamp(0.0, 4.0);
            }
        }
    }
    Ok(one)
}

// The place a clip is put in, and the file it was made from, read from the operation.
fn files_of(op: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in ["files", "file", "media", "clips"] {
        match op.get(key) {
            Some(Value::Array(rows)) => out.extend(rows.iter().filter_map(Value::as_str).flat_map(crate::download::names_in)),
            Some(Value::String(one)) => out.extend(crate::download::names_in(one)),
            _ => {}
        }
    }
    out.retain(|one| !one.trim().is_empty());
    out
}

fn default_lane(media: &Media) -> &'static str {
    match media.kind {
        Kind::Sound => SOUND,
        _ => MAIN,
    }
}

// A transition named by a call: a word, or an object with `kind` and `seconds`.
fn transition_of(op: &Value) -> Result<Option<(String, f64)>, String> {
    let Some(given) = op.get("transition") else {
        return Ok(None);
    };
    let (kind, seconds) = match given {
        Value::String(word) => (word.clone(), number(op, &["transition_seconds"]).unwrap_or(0.5)),
        Value::Object(_) => (
            story::text_of(given, "kind").unwrap_or_else(|| String::from("fade")),
            story::number_of(given, "seconds").unwrap_or(0.5),
        ),
        Value::Bool(false) | Value::Null => return Ok(None),
        _ => (String::from("fade"), 0.5),
    };
    let kind = kind.trim().to_ascii_lowercase().replace('_', "-");
    let kind = if kind == "crossfade" || kind == "dissolve" { String::from("fade") } else { kind };
    if !TRANSITIONS.contains(&kind.as_str()) {
        let near = story::nearest(&kind, TRANSITIONS);
        return Err(format!(
            "\"{kind}\" is not a transition{}. The transitions are {}.",
            near.map(|one| format!(" (did you mean \"{one}\"?)")).unwrap_or_default(),
            TRANSITIONS.join(", ")
        ));
    }
    Ok(Some((kind, seconds.clamp(0.05, 10.0))))
}

// A motion a call wrote out, such as {"kind":"rise","seconds":0.4}, read the way a layer reads it.
fn motion_from(given: &Value) -> Option<Motion> {
    let mut faults: Vec<String> = Vec::new();
    story::read_layer(&json!({ "enter": given }), 1, &mut faults)?.enter.filter(|one| !one.kind.is_empty())
}

fn motion(kind: &str, seconds: f64, distance: f64) -> Motion {
    Motion { kind: kind.to_string(), seconds, ease: String::from("ease-in-out"), distance }
}

// Clear what a transition put on two clips, so another may be put there.
fn clear_transition(previous: &mut Layer, next: &mut Layer) {
    previous.exit = None;
    next.enter = None;
    next.anim.retain(|key| key.prop != "opacity" && key.prop != "scale");
    previous.fade_out = 0.0;
    next.fade_in = 0.0;
}

// Join two neighbouring clips of a lane with a transition. The later clip is moved to overlap the
// earlier by the length of the transition (a dip and a cut leave them end to end), and everything
// after it moves with it. Returns how far the later clips moved.
fn connect(project: &mut Project, track: &str, before: usize, after: usize, kind: &str, wanted: f64) -> f64 {
    // Back to end to end first, so the same call serves a new transition and a changed one.
    let was_over = (end_of(&project.layers[before]) - project.layers[after].from).max(0.0);
    let mut moved = 0.0;
    if was_over > EPS {
        let from = project.layers[after].from;
        project.layers[after].from += was_over;
        if project.layers[after].to > 0.0 {
            project.layers[after].to += was_over;
        }
        shift(project, track, from, was_over, Some(after));
        moved += was_over;
    }
    let left = length_of(&project.layers[before]);
    let right = length_of(&project.layers[after]);
    let seconds = wanted.min(left / 2.0).min(right / 2.0).max(0.05);
    let (mut previous, mut next) = (project.layers[before].clone(), project.layers[after].clone());
    clear_transition(&mut previous, &mut next);
    if kind == "cut" {
        project.layers[before] = previous;
        project.layers[after] = next;
        return moved;
    }
    let overlaps = kind != "dip";
    if overlaps {
        let from = next.from;
        let start = (end_of(&previous) - seconds).max(previous.from);
        let delta = start - next.from;
        next.from = start;
        if next.to > 0.0 {
            next.to += delta;
        }
        project.layers[before] = previous.clone();
        project.layers[after] = next.clone();
        shift(project, track, from, delta, Some(after));
        moved += delta;
        previous = project.layers[before].clone();
        next = project.layers[after].clone();
    }
    let half = seconds / 2.0;
    match kind {
        "fade" => next.enter = Some(motion("fade", seconds, 0.0)),
        "dip" => {
            previous.exit = Some(motion("fade", half, 0.0));
            next.enter = Some(motion("fade", half, 0.0));
        }
        "zoom" => {
            let t = next.from;
            next.anim.push(Key { prop: "opacity".into(), keys: vec![json!([t, 0.0]), json!([t + seconds, 1.0])], ease: "ease-out".into() });
            next.anim.push(Key { prop: "scale".into(), keys: vec![json!([t, 1.4]), json!([t + seconds, 1.0])], ease: "ease-out".into() });
        }
        other => {
            let (family, way) = other.split_once('-').unwrap_or((other, "left"));
            match family {
                "wipe" => next.enter = Some(motion(other, seconds, 1.0)),
                "slide" | "push" => {
                    // The new picture travels the way the word says: slide-left comes in from the
                    // right and moves left.
                    let (arrive, leave) = match way {
                        "left" => ("right", "left"),
                        "right" => ("left", "right"),
                        "up" => ("rise", "drop"),
                        _ => ("drop", "rise"),
                    };
                    next.enter = Some(motion(arrive, seconds, 1.0));
                    if family == "push" {
                        previous.exit = Some(motion(leave, seconds, 1.0));
                    }
                }
                _ => {}
            }
        }
    }
    // The sound goes across as the picture does.
    if previous.kind == "video" || previous.kind == "audio" {
        previous.fade_out = if overlaps { seconds } else { half };
    }
    if next.kind == "video" || next.kind == "audio" {
        next.fade_in = if overlaps { seconds } else { half };
    }
    project.layers[before] = previous;
    project.layers[after] = next;
    moved
}

// The clip that stands before another in its lane.
fn before_of(project: &Project, place: usize) -> Option<usize> {
    let track = project.layers[place].track.clone();
    let mine = lane(project, &track);
    let at = mine.iter().position(|one| *one == place)?;
    if at == 0 {
        None
    } else {
        Some(mine[at - 1])
    }
}

// ---------------------------------------------------------------- the operations

fn opened(ctx: &mut Ctx, op: &Value, name: &str) -> Result<(std::path::PathBuf, Media), String> {
    let path = found(ctx.workdir, ctx.room, name, ctx.jailed)?;
    let media = ctx.files.media(&path)?;
    let _ = op;
    Ok((path, media))
}

fn add_clip(ctx: &mut Ctx, mut clip: Layer, file: &str) -> usize {
    clip.id = story::next_id(&ctx.project);
    clip.media = file.to_string();
    clip.z = story::next_z(&ctx.project);
    let mut faults: Vec<String> = Vec::new();
    fix_one_media(&mut clip, ctx.room, ctx.workdir, &mut faults);
    ctx.notes.extend(faults);
    ctx.project.layers.push(clip);
    ctx.project.layers.len() - 1
}

// The header a first clip sets, when the film has nothing yet: the size and the rate of the clip,
// at no more than 1080p, over black.
fn adopt_header(ctx: &mut Ctx, media: &Media) {
    if !ctx.project.layers.is_empty() || media.kind == Kind::Sound {
        return;
    }
    if media.width > 0 && media.height > 0 {
        let scale = (1920.0 / media.width.max(media.height) as f64).min(1.0);
        let even = |value: f64| ((value * scale / 2.0).round() as u32 * 2).max(2);
        let (width, height) = (even(media.width as f64), even(media.height as f64));
        ctx.project.canvas = format!("{width}x{height}");
        ctx.notes.push(format!("the canvas was set to {width}x{height} from the first clip."));
    }
    if media.kind == Kind::Film && media.fps >= 1.0 {
        ctx.project.fps = (media.fps.round() as u32).clamp(1, 60);
    }
    if ctx.project.background.kind.is_empty() {
        ctx.project.background.kind = String::from("solid");
        ctx.project.background.colour = String::from("#000000");
    }
}

fn append(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let names = files_of(op);
    if names.is_empty() {
        return Err(String::from("`append` needs `file` (or `files` for several): the film, picture or sound to add after the last clip."));
    }
    let transition = transition_of(op)?;
    for name in names {
        let (_, media) = opened(ctx, op, &name)?;
        adopt_header(ctx, &media);
        let track = story::text_of(op, "track").unwrap_or_else(|| default_lane(&media).to_string());
        let stem = Path::new(&name)
            .file_name()
            .map(|one| one.to_string_lossy().to_string())
            .unwrap_or_else(|| name.clone());
        let mut clip = make_clip(&media, op, &stem, &track)?;
        let end = lane_end(&ctx.project, &track);
        clip.from = end;
        clip.to += end;
        let previous = lane(&ctx.project, &track).last().copied();
        let place = add_clip(ctx, clip, &name);
        let mut told = format!(
            "append: {} {} at {}-{} s",
            ctx.project.layers[place].id,
            stem,
            seconds_words(ctx.project.layers[place].from),
            seconds_words(ctx.project.layers[place].to)
        );
        if let (Some(before), Some((kind, seconds))) = (previous, &transition) {
            connect(&mut ctx.project, &track, before, place, kind, *seconds);
            told.push_str(&format!(", {kind} {}s from the clip before", story::trim(*seconds)));
        }
        ctx.last = Some(ctx.project.layers[place].id.clone());
        ctx.log.push(told);
    }
    Ok(())
}

// Cut a clip in two at a second of the film. The second part is a new clip.
fn split_at(ctx: &mut Ctx, place: usize, at: f64) -> Result<usize, String> {
    let one = ctx.project.layers[place].clone();
    if at <= one.from + EPS || at >= end_of(&one) - EPS {
        return Err(format!(
            "{} runs from {} to {} s, so {} s is not inside it.",
            one.id,
            seconds_words(one.from),
            seconds_words(end_of(&one)),
            seconds_words(at)
        ));
    }
    let mut second = one.clone();
    second.id = story::next_id(&ctx.project);
    second.from = at;
    second.to = end_of(&one);
    second.enter = None;
    second.fade_in = 0.0;
    second.anim.retain(|key| key.prop != "opacity" && key.prop != "scale");
    if one.kind == "video" || one.kind == "audio" {
        let cut_in = one.in_at + (at - one.from) * speed_of(&one);
        second.in_at = cut_in;
        let first = &mut ctx.project.layers[place];
        first.out_at = cut_in;
    }
    let first = &mut ctx.project.layers[place];
    first.to = at;
    first.exit = None;
    first.fade_out = 0.0;
    second.z = one.z;
    ctx.project.layers.push(second);
    Ok(ctx.project.layers.len() - 1)
}

fn insert(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let names = files_of(op);
    if names.is_empty() {
        return Err(String::from("`insert` needs `file` and `at`: the film to splice in, and the second of the film to splice it at."));
    }
    let at = number(op, &["at", "time"]).ok_or_else(|| String::from("`insert` needs `at`, the second of the film to splice the clip in at."))?;
    let mut at = at.max(0.0);
    for name in names {
        let (_, media) = opened(ctx, op, &name)?;
        adopt_header(ctx, &media);
        let track = story::text_of(op, "track").unwrap_or_else(|| default_lane(&media).to_string());
        let stem = Path::new(&name)
            .file_name()
            .map(|one| one.to_string_lossy().to_string())
            .unwrap_or_else(|| name.clone());
        let mut clip = make_clip(&media, op, &stem, &track)?;
        let length = clip.to;
        // A clip that stands over the place is cut in two, so the new one goes between the halves.
        for place in lane(&ctx.project, &track) {
            let one = &ctx.project.layers[place];
            if at > one.from + EPS && at < end_of(one) - EPS {
                split_at(ctx, place, at)?;
                break;
            }
        }
        shift(&mut ctx.project, &track, at - EPS - EPS, length, None);
        clip.from = at;
        clip.to += at;
        let place = add_clip(ctx, clip, &name);
        ctx.log.push(format!(
            "insert: {} {} at {}-{} s; the clips after it moved {} s later",
            ctx.project.layers[place].id,
            stem,
            seconds_words(at),
            seconds_words(ctx.project.layers[place].to),
            seconds_words(length)
        ));
        ctx.last = Some(ctx.project.layers[place].id.clone());
        at += length;
    }
    Ok(())
}

fn source_length(ctx: &mut Ctx, place: usize) -> Result<f64, String> {
    let one = &ctx.project.layers[place];
    if one.media.trim().is_empty() {
        return Ok(0.0);
    }
    let path = super::stage::media_key(ctx.room, &one.media);
    Ok(ctx.files.media(&path)?.duration)
}

fn trim(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let place = target(&ctx.project, op)?;
    let one = ctx.project.layers[place].clone();
    let old_end = end_of(&one);
    let speed = speed_of(&one);
    let mut made = one.clone();
    let seconds = number(op, &["seconds", "length", "duration"]);
    if one.kind == "image" {
        let length = seconds.ok_or_else(|| String::from("a picture has no start or end to trim: give `seconds`, how long it stays."))?;
        if length <= 0.0 {
            return Err(String::from("`seconds` has to be above zero."));
        }
        made.to = made.from + length;
    } else if one.kind == "video" || one.kind == "audio" {
        let total = source_length(ctx, place).unwrap_or(0.0);
        let cur_in = one.in_at;
        let cur_out = if one.out_at > one.in_at { one.out_at } else { total };
        let mut new_in = number(op, &["in", "start"]).unwrap_or(cur_in);
        let mut new_out = number(op, &["out", "end"]).unwrap_or(cur_out);
        if let Some(head) = number(op, &["head"]) {
            new_in = cur_in + head.max(0.0) * speed;
        }
        if let Some(tail) = number(op, &["tail"]) {
            new_out = cur_out - tail.max(0.0) * speed;
        }
        if let Some(length) = seconds {
            new_out = new_in + length * speed;
        }
        if total > 0.0 {
            new_out = new_out.min(total);
        }
        if new_in < 0.0 || new_out <= new_in + 1e-6 {
            return Err(format!(
                "that leaves nothing of {}: the part to use would run from {} to {} s of its file, which is {} s long.",
                one.id,
                seconds_words(new_in),
                seconds_words(new_out),
                seconds_words(total)
            ));
        }
        made.in_at = new_in;
        made.out_at = new_out;
        made.to = made.from + (new_out - new_in) / speed;
    } else {
        return Err(format!("{} is a {} layer, not a clip of media; change its `to` with media_layer.", one.id, one.kind));
    }
    let delta = end_of(&made) - old_end;
    ctx.project.layers[place] = made;
    if op.get("ripple").and_then(Value::as_bool).unwrap_or(true) {
        let track = ctx.project.layers[place].track.clone();
        let from = ctx.project.layers[place].from;
        shift(&mut ctx.project, &track, from, delta, Some(place));
    }
    ctx.log.push(format!(
        "trim: {} now {}-{} s{}",
        ctx.project.layers[place].id,
        seconds_words(ctx.project.layers[place].from),
        seconds_words(end_of(&ctx.project.layers[place])),
        if delta.abs() > EPS { format!("; later clips moved {} s", seconds_words(delta)) } else { String::new() }
    ));
    ctx.last = Some(ctx.project.layers[place].id.clone());
    Ok(())
}

fn split(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let place = target(&ctx.project, op)?;
    let at = number(op, &["at", "time"]).ok_or_else(|| String::from("`split` needs `at`, the second of the film to cut at."))?;
    let first = ctx.project.layers[place].id.clone();
    let second = split_at(ctx, place, at)?;
    ctx.log.push(format!(
        "split: {first} into {first} (to {} s) and {} (from {} s)",
        seconds_words(at),
        ctx.project.layers[second].id,
        seconds_words(at)
    ));
    ctx.last = Some(ctx.project.layers[second].id.clone());
    Ok(())
}

// Take a stretch of the film out of a lane and close the gap, whatever clips it falls across.
fn cut(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let from = number(op, &["from", "start"]).ok_or_else(|| String::from("`cut` needs `from` and `to`: the stretch of the film to take out, in seconds."))?;
    let to = number(op, &["to", "end"]).ok_or_else(|| String::from("`cut` needs `from` and `to`: the stretch of the film to take out, in seconds."))?;
    if to <= from + EPS {
        return Err(String::from("`cut` needs `to` after `from`."));
    }
    let track = story::text_of(op, "track").unwrap_or_else(|| String::from(MAIN));
    if lane(&ctx.project, &track).is_empty() {
        return Err(format!("the lane \"{track}\" has no clips to cut."));
    }
    for edge in [to, from] {
        for place in lane(&ctx.project, &track) {
            let one = &ctx.project.layers[place];
            if edge > one.from + EPS && edge < end_of(one) - EPS {
                split_at(ctx, place, edge)?;
                break;
            }
        }
    }
    let gone: Vec<usize> = lane(&ctx.project, &track)
        .into_iter()
        .filter(|place| {
            let one = &ctx.project.layers[*place];
            one.from >= from - EPS && end_of(one) <= to + EPS
        })
        .collect();
    let count = gone.len();
    let mut ids: Vec<String> = gone.iter().map(|place| ctx.project.layers[*place].id.clone()).collect();
    ids.sort();
    let mut places = gone;
    places.sort_by(|a, b| b.cmp(a));
    for place in places {
        ctx.project.layers.remove(place);
    }
    shift(&mut ctx.project, &track, to - EPS - EPS, -(to - from), None);
    ctx.log.push(format!(
        "cut: {}-{} s taken out of {track} ({count} piece{} removed{}); later clips moved {} s earlier",
        seconds_words(from),
        seconds_words(to),
        if count == 1 { "" } else { "s" },
        if ids.is_empty() { String::new() } else { format!(": {}", ids.join(", ")) },
        seconds_words(to - from)
    ));
    Ok(())
}

fn remove(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let place = target(&ctx.project, op)?;
    let one = ctx.project.layers.remove(place);
    let length = length_of(&one);
    let mut told = format!("remove: {} {}", one.id, display_name(&one));
    if is_clip(&one) && op.get("ripple").and_then(Value::as_bool).unwrap_or(true) && !one.track.is_empty() && one.track != OVERLAY {
        shift(&mut ctx.project, &one.track, one.from, -length, None);
        told.push_str(&format!("; later clips moved {} s earlier", seconds_words(length)));
    }
    ctx.log.push(told);
    Ok(())
}

fn move_clip(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let place = target(&ctx.project, op)?;
    let length = length_of(&ctx.project.layers[place]);
    let to = if let Some(after) = story::text_of(op, "after") {
        let other = clip_at(&ctx.project, &after)?;
        end_of(&ctx.project.layers[other])
    } else {
        number(op, &["to", "at", "time"]).ok_or_else(|| String::from("`move` needs `to` (a second of the film) or `after` (a clip to follow)."))?
    }
    .max(0.0);
    let one = &mut ctx.project.layers[place];
    one.from = to;
    one.to = to + length;
    ctx.log.push(format!("move: {} now {}-{} s", one.id, seconds_words(to), seconds_words(to + length)));
    ctx.last = Some(one.id.clone());
    Ok(())
}

fn set_speed(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let place = target(&ctx.project, op)?;
    let factor = number(op, &["factor", "speed", "rate"]).ok_or_else(|| String::from("`speed` needs `factor`: 2 plays twice as fast, 0.5 half as fast."))?;
    if factor <= 0.0 || factor > 8.0 {
        return Err(String::from("`factor` has to be above 0 and at most 8. Reverse playback is not supported."));
    }
    let one = ctx.project.layers[place].clone();
    if one.kind != "video" && one.kind != "audio" {
        return Err(format!("{} is a {}; only a film or a sound has a speed.", one.id, one.kind));
    }
    let total = source_length(ctx, place).unwrap_or(0.0);
    let out = if one.out_at > one.in_at { one.out_at } else { total };
    if out <= one.in_at {
        return Err(format!("the length of the file of {} is not known, so its speed cannot be changed.", one.id));
    }
    let old_end = end_of(&one);
    let made = &mut ctx.project.layers[place];
    made.out_at = out;
    made.speed = factor;
    made.to = made.from + (out - made.in_at) / factor;
    let delta = end_of(made) - old_end;
    let (track, from, id) = (made.track.clone(), made.from, made.id.clone());
    shift(&mut ctx.project, &track, from, delta, Some(place));
    if !(0.5..=2.0).contains(&factor) {
        ctx.notes.push(format!("{id}: its sound is kept only between 0.5x and 2x; at {factor}x it is played at the nearest of them."));
    }
    ctx.log.push(format!(
        "speed: {id} at {}x, now {}-{} s{}",
        story::trim(factor),
        seconds_words(from),
        seconds_words(end_of(&ctx.project.layers[place])),
        if delta.abs() > EPS { format!("; later clips moved {} s", seconds_words(delta)) } else { String::new() }
    ));
    ctx.last = Some(id);
    Ok(())
}

fn set_volume(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let place = target(&ctx.project, op)?;
    let one = &mut ctx.project.layers[place];
    if one.kind != "video" && one.kind != "audio" {
        return Err(format!("{} is a {}; only a film or a sound has volume.", one.id, one.kind));
    }
    let word = story::text_of(op, "op").unwrap_or_default();
    let level = number(op, &["level", "volume", "to"]).or(if word == "mute" { Some(0.0) } else { None });
    if let Some(level) = level {
        one.volume = level.clamp(0.0, 4.0);
    }
    if let Some(fade) = number(op, &["fade_in"]) {
        one.fade_in = fade.max(0.0);
    }
    if let Some(fade) = number(op, &["fade_out"]) {
        one.fade_out = fade.max(0.0);
    }
    if level.is_none() && number(op, &["fade_in", "fade_out"]).is_none() {
        return Err(String::from("`volume` needs `level` (1 is full, 0 is silent), or `fade_in` / `fade_out`."));
    }
    ctx.log.push(format!(
        "volume: {} at {}{}",
        one.id,
        story::trim(one.volume),
        if one.volume == 0.0 && one.kind == "video" { " (muted)" } else { "" }
    ));
    ctx.last = Some(one.id.clone());
    Ok(())
}

// A fade of the picture and the sound at the ends of one clip.
fn set_fade(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let place = target(&ctx.project, op)?;
    let inn = number(op, &["in", "fade_in", "seconds"]);
    let out = number(op, &["out", "fade_out", "seconds"]);
    if inn.is_none() && out.is_none() {
        return Err(String::from("`fade` needs `in` and/or `out`, the seconds of the fade at the start and at the end of the clip."));
    }
    let one = &mut ctx.project.layers[place];
    let length = length_of(one);
    if let Some(seconds) = inn.filter(|one| *one > 0.0) {
        let seconds = seconds.min(length / 2.0);
        one.enter = Some(motion("fade", seconds, 0.0));
        if one.kind != "image" {
            one.fade_in = seconds;
        }
    }
    if let Some(seconds) = out.filter(|one| *one > 0.0) {
        let seconds = seconds.min(length / 2.0);
        one.exit = Some(motion("fade", seconds, 0.0));
        if one.kind != "image" {
            one.fade_out = seconds;
        }
    }
    ctx.log.push(format!("fade: {} in {} s, out {} s", one.id, story::trim(inn.unwrap_or(0.0)), story::trim(out.unwrap_or(0.0))));
    ctx.last = Some(one.id.clone());
    Ok(())
}

fn set_transition(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let place = target(&ctx.project, op)?;
    let (kind, seconds) = match transition_of(&json!({ "transition": op.get("kind").cloned().unwrap_or_else(|| json!("fade")), "transition_seconds": op.get("seconds").cloned().unwrap_or(json!(0.5)) }))? {
        Some(pair) => pair,
        None => (String::from("cut"), 0.0),
    };
    let Some(before) = before_of(&ctx.project, place) else {
        return Err(format!(
            "{} is the first clip of its lane, so there is no clip before it to join. Name the later clip of the pair.",
            ctx.project.layers[place].id
        ));
    };
    let track = ctx.project.layers[place].track.clone();
    let ids = (ctx.project.layers[before].id.clone(), ctx.project.layers[place].id.clone());
    let moved = connect(&mut ctx.project, &track, before, place, &kind, seconds);
    ctx.log.push(format!(
        "transition: {kind} between {} and {}{}",
        ids.0,
        ids.1,
        if moved.abs() > EPS { format!("; the clips after moved {} s", seconds_words(moved)) } else { String::new() }
    ));
    ctx.last = Some(ids.1);
    Ok(())
}

// The box a corner or an edge names, as the centre of the box.
fn place_of(word: &str, w: f64, h: f64) -> Option<(f64, f64)> {
    let margin = 0.04;
    let (left, right) = (margin + w / 2.0, 1.0 - margin - w / 2.0);
    let (top, bottom) = (margin + h / 2.0, 1.0 - margin - h / 2.0);
    Some(match word.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "center" | "centre" | "middle" => (0.5, 0.5),
        "top-left" => (left, top),
        "top-right" => (right, top),
        "bottom-left" => (left, bottom),
        "bottom-right" => (right, bottom),
        "top" | "top-center" => (0.5, top),
        "bottom" | "bottom-center" => (0.5, bottom),
        "left" => (left, 0.5),
        "right" => (right, 0.5),
        _ => return None,
    })
}

// A film, picture or sound laid over the main lane: a logo, a picture in picture, a reaction.
fn overlay(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let names = files_of(op);
    let Some(name) = names.first().cloned() else {
        return Err(String::from("`overlay` needs `file`: what to lay over the film, with `at` (when it starts) and `position` such as top-right."));
    };
    let (_, media) = opened(ctx, op, &name)?;
    let track = story::text_of(op, "track").unwrap_or_else(|| String::from(if media.kind == Kind::Sound { SOUND } else { OVERLAY }));
    let stem = Path::new(&name)
        .file_name()
        .map(|one| one.to_string_lossy().to_string())
        .unwrap_or_else(|| name.clone());
    let mut inner = op.clone();
    if media.kind == Kind::Picture && number(&inner, &["seconds", "length", "duration"]).is_none() {
        let whole = story::seconds(&ctx.project).max(0.0);
        let at = number(op, &["at", "time", "from"]).unwrap_or(0.0);
        inner["seconds"] = json!(if whole > at { whole - at } else { 5.0 });
    }
    let mut clip = make_clip(&media, &inner, &stem, &track)?;
    let at = number(op, &["at", "time", "from"]).unwrap_or(0.0).max(0.0);
    clip.from = at;
    clip.to += at;
    if media.kind != Kind::Sound {
        // The box: a size as a part of the width, the shape of the file kept.
        let size = number(op, &["size", "width"]).unwrap_or(0.3).clamp(0.02, 1.0);
        let (canvas_w, canvas_h) = story::size_of(&ctx.project);
        let ratio = if media.width > 0 && media.height > 0 { media.height as f64 / media.width as f64 } else { 0.5625 };
        let height = (size * ratio * canvas_w as f64 / canvas_h.max(1) as f64).min(1.0);
        clip.w = size;
        clip.h = height;
        clip.w = number(op, &["w"]).unwrap_or(clip.w);
        clip.h = number(op, &["h"]).unwrap_or(clip.h);
        let (x, y) = match story::text_of(op, "position") {
            Some(word) => place_of(&word, clip.w, clip.h).ok_or_else(|| {
                format!("\"{word}\" is not a position. Use center, top-left, top-right, bottom-left, bottom-right, top, bottom, left or right, or give x and y.")
            })?,
            None => (0.5, 0.5),
        };
        clip.x = number(op, &["x"]).unwrap_or(x);
        clip.y = number(op, &["y"]).unwrap_or(y);
        if let Some(opacity) = number(op, &["opacity"]) {
            clip.opacity = opacity.clamp(0.0, 1.0);
        }
        if let Some(blend) = story::text_of(op, "blend") {
            clip.blend = blend;
        }
        if media.kind == Kind::Film && op.get("volume").is_none() {
            // A picture laid over a film is not the film's voice; its sound is off unless asked for.
            clip.volume = 0.0;
        }
        clip.enter = op.get("enter").and_then(motion_from).or_else(|| Some(motion("fade", 0.3, 0.0)));
        clip.exit = op.get("exit").and_then(motion_from).or_else(|| Some(motion("fade", 0.3, 0.0)));
    }
    let place = add_clip(ctx, clip, &name);
    ctx.log.push(format!(
        "overlay: {} {} on {track} at {}-{} s",
        ctx.project.layers[place].id,
        stem,
        seconds_words(ctx.project.layers[place].from),
        seconds_words(ctx.project.layers[place].to)
    ));
    ctx.last = Some(ctx.project.layers[place].id.clone());
    Ok(())
}

// Words on the film for a few seconds: a title, a name, a caption of one line.
fn title(ctx: &mut Ctx, op: &Value) -> Result<(), String> {
    let text = story::text_of(op, "text").ok_or_else(|| String::from("`title` needs `text`, the words to show, with `at` and `seconds`."))?;
    let at = number(op, &["at", "time", "from"]).unwrap_or(0.0).max(0.0);
    let seconds = number(op, &["seconds", "length", "duration"]).unwrap_or(3.0).max(0.1);
    let position = story::text_of(op, "position").unwrap_or_else(|| String::from("center"));
    let (y, size) = match position.to_ascii_lowercase().as_str() {
        "top" => (0.12, 0.06),
        "bottom" | "lower-third" | "lower_third" => (0.85, 0.05),
        "center" | "centre" | "middle" => (0.5, 0.09),
        other => return Err(format!("\"{other}\" is not a position for a title. Use top, center, bottom or lower-third.")),
    };
    let mut clip = Layer::default();
    clip.kind = String::from("text");
    clip.track = String::from(TITLES);
    clip.from = at;
    clip.to = at + seconds;
    clip.x = 0.5;
    clip.y = number(op, &["y"]).unwrap_or(y);
    clip.w = 0.8;
    clip.h = 0.2;
    clip.style.text = text.clone();
    clip.style.size = number(op, &["size"]).unwrap_or(size);
    clip.style.align = String::from("center");
    clip.style.weight = String::from("bold");
    clip.style.colour = story::text_of(op, "colour").unwrap_or_else(|| String::from("#ffffff"));
    clip.style.stroke_colour = String::from("#000000");
    clip.style.stroke_width = 0.004;
    clip.style.shadow = 0.5;
    if position.to_ascii_lowercase().contains("third") || position.eq_ignore_ascii_case("bottom") {
        clip.style.panel = String::from("box");
        clip.style.panel_colour = String::from("#000000aa");
    }
    clip.enter = Some(motion("fade", 0.3, 0.0));
    clip.exit = Some(motion("fade", 0.3, 0.0));
    clip.id = story::next_id(&ctx.project);
    clip.name = text.chars().take(24).collect();
    clip.z = story::next_z(&ctx.project);
    ctx.project.layers.push(clip);
    let place = ctx.project.layers.len() - 1;
    ctx.log.push(format!(
        "title: {} \"{}\" at {}-{} s",
        ctx.project.layers[place].id,
        ctx.project.layers[place].name,
        seconds_words(at),
        seconds_words(at + seconds)
    ));
    ctx.last = Some(ctx.project.layers[place].id.clone());
    Ok(())
}

// ---------------------------------------------------------------- the answer

// The timeline in words: one line to a clip, a lane at a time, in the order they play.
pub fn timeline_words(project: &Project) -> String {
    let whole = story::seconds(project);
    let (width, height) = story::size_of(project);
    let mut out = format!(
        "Timeline: {} s, {width}x{height} at {} fps, {} layer{}.",
        seconds_words(whole),
        project.fps,
        project.layers.len(),
        if project.layers.len() == 1 { "" } else { "s" }
    );
    let mut lanes: Vec<String> = Vec::new();
    for one in &project.layers {
        let name = if one.track.is_empty() { String::from("(no lane)") } else { one.track.clone() };
        if !lanes.contains(&name) {
            lanes.push(name);
        }
    }
    lanes.sort_by_key(|name| match name.as_str() {
        MAIN => 0,
        OVERLAY => 1,
        TITLES => 2,
        SOUND => 3,
        _ => 4,
    });
    let mut printed = 0usize;
    for name in lanes {
        let mut here: Vec<&Layer> = project
            .layers
            .iter()
            .filter(|one| (if one.track.is_empty() { "(no lane)" } else { one.track.as_str() }) == name)
            .collect();
        here.sort_by(|a, b| a.from.partial_cmp(&b.from).unwrap_or(std::cmp::Ordering::Equal));
        out.push_str(&format!("\n{name}:"));
        for one in here {
            if printed >= 40 {
                out.push_str("\n  ... more layers than are listed; read them with media_layer.");
                return out;
            }
            printed += 1;
            out.push_str(&format!("\n  {}", clip_line(project, one)));
        }
    }
    out
}

fn clip_line(project: &Project, one: &Layer) -> String {
    let end = if one.to > 0.0 { one.to } else { story::seconds(project) };
    let mut line = format!("{} {} {}-{} s", one.id, display_name(one), seconds_words(one.from), seconds_words(end));
    if one.kind == "video" || one.kind == "audio" {
        let out = if one.out_at > one.in_at { seconds_words(one.out_at) } else { String::from("end") };
        line.push_str(&format!(" [file {}-{}]", seconds_words(one.in_at), out));
        if (one.speed - 1.0).abs() > 0.001 {
            line.push_str(&format!(" {}x", story::trim(one.speed)));
        }
        if one.kind == "video" && one.volume == 0.0 {
            line.push_str(" muted");
        } else if (one.volume - 1.0).abs() > 0.001 && one.volume > 0.0 {
            line.push_str(&format!(" vol {}", story::trim(one.volume)));
        }
    }
    if one.kind == "text" {
        line.push_str(&format!(" \"{}\"", one.style.text.chars().take(30).collect::<String>()));
    }
    if let Some(enter) = &one.enter {
        line.push_str(&format!(", in: {} {}s", enter.kind, story::trim(enter.seconds)));
    }
    if let Some(exit) = &one.exit {
        line.push_str(&format!(", out: {} {}s", exit.kind, story::trim(exit.seconds)));
    }
    if one.anim.iter().any(|key| key.prop == "scale") {
        line.push_str(", zoom in");
    }
    line
}

// The tool.
pub fn run(room: &Path, workdir: &Path, given: &Value, vision: bool, jailed: bool) -> Made {
    // A call is a list of operations, or one operation written at the top.
    let ops: Vec<Value> = match given.get("ops") {
        Some(Value::Array(rows)) => rows.clone(),
        _ if given.get("op").is_some() => vec![given.clone()],
        _ => Vec::new(),
    };
    if ops.is_empty() {
        return refused(format!(
            "give `ops`, a list of operations, for example {{\"ops\":[{{\"op\":\"append\",\"files\":[\"a.mp4\",\"b.mp4\"],\"transition\":\"fade\"}}]}}. The operations are {}.",
            OPS.join(", ")
        ));
    }
    let had = read(room);
    let fresh = had.is_none();
    let mut project = had.unwrap_or_default();
    if fresh {
        project.name = room
            .file_name()
            .map(|one| one.to_string_lossy().to_string())
            .unwrap_or_else(|| story::DEFAULT_PROJECT.to_string());
    }
    let mut ctx = Ctx {
        project,
        room,
        workdir,
        jailed,
        files: Files { seen: Vec::new() },
        log: Vec::new(),
        notes: Vec::new(),
        last: None,
    };
    for (number, op) in ops.iter().enumerate() {
        let asked = story::text_of(op, "op").unwrap_or_default().trim().to_ascii_lowercase().replace('-', "_");
        let word = OP_WORDS.iter().find(|(said, _)| *said == asked).map(|(_, real)| *real).unwrap_or(asked.as_str()).to_string();
        let done = match word.as_str() {
            "append" => append(&mut ctx, op),
            "insert" => insert(&mut ctx, op),
            "trim" => trim(&mut ctx, op),
            "split" => split(&mut ctx, op),
            "cut" => cut(&mut ctx, op),
            "remove" => remove(&mut ctx, op),
            "move" => move_clip(&mut ctx, op),
            "speed" => set_speed(&mut ctx, op),
            "volume" => set_volume(&mut ctx, op),
            "fade" => set_fade(&mut ctx, op),
            "transition" => set_transition(&mut ctx, op),
            "overlay" => overlay(&mut ctx, op),
            "title" => title(&mut ctx, op),
            "" => Err(format!("it has no `op`. The operations are {}.", OPS.join(", "))),
            other => Err(format!(
                "\"{other}\" is not an operation{}. The operations are {}.",
                story::nearest(other, OPS).map(|one| format!(" (did you mean \"{one}\"?)")).unwrap_or_default(),
                OPS.join(", ")
            )),
        };
        if let Err(why) = done {
            return refused(format!(
                "nothing was changed. Operation {} ({}) could not be done: {why}",
                number + 1,
                if word.is_empty() { String::from("no op") } else { word }
            ));
        }
    }
    if let Err(why) = write(room, &ctx.project) {
        return refused(why);
    }
    let mut out = ctx.log.join("\n");
    out.push('\n');
    out.push_str(&timeline_words(&ctx.project));
    if !ctx.notes.is_empty() {
        out.push_str("\nNotes:\n");
        out.push_str(&ctx.notes.join("\n"));
    }
    out.push_str("\nNext: check the result with media_check (it can show frames), then export with media_render.");
    let (fonts, said) = pair();
    if !said.is_empty() {
        out.push_str(&format!("\n{said}"));
    }
    // The picture of the call: the middle of the clip it touched last.
    let hint = ctx
        .last
        .as_ref()
        .and_then(|id| ctx.project.layers.iter().find(|one| &one.id == id))
        .map(|one| one.from + length_of(one) / 2.0);
    let (pictures, seen) = peek(room, &ctx.project, given, vision, hint, &fonts);
    out.push_str(&still_words(&seen));
    told_with(out, pictures)
}

#[cfg(test)]
mod checks {
    use super::*;

    fn film(seconds: f64) -> Media {
        Media { kind: Kind::Film, width: 1280, height: 720, fps: 30.0, duration: seconds, has_sound: true }
    }

    // A project with clips of the given lengths, end to end on the main lane, made without any file.
    fn laid(lengths: &[f64]) -> Project {
        let mut project = Project::default();
        let mut at = 0.0;
        for (number, length) in lengths.iter().enumerate() {
            let mut clip = make_clip(&film(*length), &json!({}), &format!("c{number}.mp4"), MAIN).unwrap();
            clip.id = format!("c{}", number + 1);
            clip.from = at;
            clip.to += at;
            at += length;
            project.layers.push(clip);
        }
        project
    }

    fn ctx(project: Project) -> Ctx<'static> {
        Ctx {
            project,
            room: Path::new("."),
            workdir: Path::new("."),
            jailed: false,
            files: Files { seen: Vec::new() },
            log: Vec::new(),
            notes: Vec::new(),
            last: None,
        }
    }

    fn spans(project: &Project) -> Vec<(String, f64, f64)> {
        lane(project, MAIN)
            .iter()
            .map(|place| {
                let one = &project.layers[*place];
                (one.id.clone(), one.from, end_of(one))
            })
            .collect()
    }

    #[test]
    fn a_clip_is_made_from_what_the_file_is() {
        let clip = make_clip(&film(10.0), &json!({"in": 2, "out": 6, "speed": 2}), "a.mp4", MAIN).unwrap();
        assert_eq!((clip.in_at, clip.out_at, clip.speed), (2.0, 6.0, 2.0));
        assert!((clip.to - 2.0).abs() < 1e-9, "four seconds of file at double speed is two seconds: {}", clip.to);
        assert_eq!(clip.volume, 1.0, "a film with sound keeps it");
        let mute = Media { has_sound: false, ..film(4.0) };
        assert_eq!(make_clip(&mute, &json!({}), "a.mp4", MAIN).unwrap().volume, 0.0);
        let picture = Media { kind: Kind::Picture, width: 10, height: 10, fps: 0.0, duration: 0.0, has_sound: false };
        assert_eq!(make_clip(&picture, &json!({"seconds": 5}), "p.png", MAIN).unwrap().to, 5.0);
        assert!(make_clip(&film(3.0), &json!({"in": 3}), "a.mp4", MAIN).is_err(), "nothing is left of the file");
        assert!(make_clip(&film(3.0), &json!({"speed": -1}), "a.mp4", MAIN).is_err());
    }

    #[test]
    fn a_cut_takes_out_a_stretch_across_clips_and_closes_the_gap() {
        // 0-4, 4-9, 9-12 : take out 3-10.
        let mut c = ctx(laid(&[4.0, 5.0, 3.0]));
        cut(&mut c, &json!({"from": 3, "to": 10})).unwrap();
        let held = spans(&c.project);
        assert_eq!(held.len(), 2, "{held:?}");
        assert_eq!((held[0].1, held[0].2), (0.0, 3.0), "the first keeps its first three seconds");
        assert!((held[1].1 - 3.0).abs() < 1e-9 && (held[1].2 - 5.0).abs() < 1e-9, "the last two seconds of the third clip close up: {held:?}");
        // The third clip now reads from two seconds into its file.
        let last = &c.project.layers[lane(&c.project, MAIN)[1]];
        assert!((last.in_at - 1.0).abs() < 1e-9, "{}", last.in_at);
    }

    #[test]
    fn a_split_makes_two_clips_that_play_the_same_film() {
        let mut c = ctx(laid(&[10.0]));
        split(&mut c, &json!({"clip": "c1", "at": 4})).unwrap();
        let held = spans(&c.project);
        assert_eq!(held.len(), 2);
        assert_eq!((held[0].1, held[0].2, held[1].1, held[1].2), (0.0, 4.0, 4.0, 10.0));
        let second = &c.project.layers[lane(&c.project, MAIN)[1]];
        assert_eq!(second.in_at, 4.0, "the second half starts where the first stops");
        assert!(split(&mut c, &json!({"clip": "c1", "at": 99})).is_err());
    }

    #[test]
    fn a_trim_ripples_the_clips_after_it() {
        let mut c = ctx(laid(&[4.0, 5.0, 3.0]));
        trim(&mut c, &json!({"clip": "c1", "tail": 1.5})).unwrap();
        let held = spans(&c.project);
        assert_eq!(held[0], ("c1".into(), 0.0, 2.5));
        assert_eq!((held[1].1, held[2].1), (2.5, 7.5), "{held:?}");
        // A head trim moves the start into the file and shortens the clip too.
        trim(&mut c, &json!({"clip": "c2", "head": 1})).unwrap();
        let second = &c.project.layers[1];
        assert_eq!(second.in_at, 1.0);
        assert!(trim(&mut c, &json!({"clip": "c2", "head": 99})).is_err());
    }

    #[test]
    fn a_remove_closes_the_gap_and_a_move_does_not() {
        let mut c = ctx(laid(&[4.0, 5.0, 3.0]));
        remove(&mut c, &json!({"clip": "c2"})).unwrap();
        let held = spans(&c.project);
        assert_eq!(held, vec![("c1".into(), 0.0, 4.0), ("c3".into(), 4.0, 7.0)]);
        move_clip(&mut c, &json!({"clip": "c3", "to": 10})).unwrap();
        assert_eq!(spans(&c.project)[1], ("c3".into(), 10.0, 13.0));
        assert!(clip_at(&c.project, "nope").is_err());
    }

    #[test]
    fn a_transition_overlaps_the_clips_and_shortens_the_film() {
        let mut c = ctx(laid(&[4.0, 5.0, 3.0]));
        set_transition(&mut c, &json!({"clip": "c2", "kind": "fade", "seconds": 1})).unwrap();
        let held = spans(&c.project);
        assert_eq!((held[1].1, held[1].2), (3.0, 8.0), "the second clip starts a second early: {held:?}");
        assert_eq!(held[2].1, 8.0, "and what follows moves with it");
        let second = &c.project.layers[1];
        assert_eq!(second.enter.as_ref().unwrap().kind, "fade");
        assert_eq!((second.fade_in, c.project.layers[0].fade_out), (1.0, 1.0), "the sound crosses as the picture does");
        // Changing it first closes the overlap, then makes the new one.
        set_transition(&mut c, &json!({"clip": "c2", "kind": "push-left", "seconds": 0.5})).unwrap();
        let held = spans(&c.project);
        assert_eq!((held[1].1, held[2].1), (3.5, 8.5), "{held:?}");
        assert_eq!(c.project.layers[0].exit.as_ref().unwrap().kind, "left");
        assert_eq!(c.project.layers[1].enter.as_ref().unwrap().kind, "right");
        // A cut puts them end to end again and clears the motions.
        set_transition(&mut c, &json!({"clip": "c2", "kind": "cut"})).unwrap();
        let held = spans(&c.project);
        assert_eq!((held[1].1, held[2].1), (4.0, 9.0));
        assert!(c.project.layers[1].enter.is_none() && c.project.layers[0].exit.is_none());
        assert!(set_transition(&mut c, &json!({"clip": "c1", "kind": "fade"})).is_err(), "the first clip has nothing before it");
        assert!(transition_of(&json!({"transition": "swoosh"})).is_err());
    }

    #[test]
    fn a_dip_goes_through_the_ground_and_a_zoom_adds_keys() {
        let mut c = ctx(laid(&[4.0, 4.0]));
        set_transition(&mut c, &json!({"clip": "c2", "kind": "dip", "seconds": 1})).unwrap();
        assert_eq!(spans(&c.project)[1].1, 4.0, "a dip leaves the clips end to end");
        assert_eq!(c.project.layers[0].exit.as_ref().unwrap().seconds, 0.5);
        set_transition(&mut c, &json!({"clip": "c2", "kind": "zoom", "seconds": 1})).unwrap();
        assert!(c.project.layers[1].anim.iter().any(|key| key.prop == "scale"));
        assert!(c.project.layers[0].exit.is_none(), "the dip was cleared");
    }

    #[test]
    fn a_speed_changes_the_length_and_a_volume_the_sound() {
        // The length comes from the out point the clip already carries, for there is no file.
        let mut c = ctx(laid(&[4.0, 4.0]));
        set_speed(&mut c, &json!({"clip": "c1", "factor": 2})).unwrap();
        let held = spans(&c.project);
        assert_eq!(held[0].2, 2.0);
        assert_eq!(held[1].1, 2.0, "the next clip follows the shorter one");
        set_volume(&mut c, &json!({"op": "mute", "clip": "c2"})).unwrap();
        assert_eq!(c.project.layers[1].volume, 0.0);
        set_volume(&mut c, &json!({"clip": "c2", "level": 0.5, "fade_out": 1})).unwrap();
        assert_eq!((c.project.layers[1].volume, c.project.layers[1].fade_out), (0.5, 1.0));
        assert!(set_speed(&mut c, &json!({"clip": "c1", "factor": 0})).is_err());
    }

    #[test]
    fn a_title_and_an_overlay_go_on_their_own_lanes() {
        let mut c = ctx(laid(&[6.0]));
        title(&mut c, &json!({"text": "Chapter one", "at": 1, "seconds": 2, "position": "lower-third"})).unwrap();
        let one = c.project.layers.last().unwrap();
        assert_eq!((one.kind.as_str(), one.track.as_str(), one.from, one.to), ("text", TITLES, 1.0, 3.0));
        assert!(title(&mut c, &json!({"text": "x", "position": "sideways"})).is_err());
        let (x, y) = place_of("top-right", 0.3, 0.2).unwrap();
        assert!((x - 0.81).abs() < 1e-9 && (y - 0.14).abs() < 1e-9);
        assert!(place_of("nowhere", 0.3, 0.2).is_none());
    }

    #[test]
    fn the_timeline_is_listed_lane_by_lane() {
        let mut c = ctx(laid(&[4.0, 5.0]));
        set_transition(&mut c, &json!({"clip": "c2", "kind": "fade", "seconds": 1})).unwrap();
        title(&mut c, &json!({"text": "Hello", "at": 0, "seconds": 2})).unwrap();
        let said = timeline_words(&c.project);
        assert!(said.starts_with("Timeline: 8 s, 1920x1080"), "{said}");
        assert!(said.contains("main:\n  c1 c0.mp4 0-4 s") && said.contains("c2 c1.mp4 3-8 s"), "{said}");
        assert!(said.contains("in: fade 1s") && said.contains("titles:"), "{said}");
    }

    #[test]
    fn a_call_that_fails_changes_nothing_and_names_the_operation() {
        let dir = std::env::temp_dir().join(format!("media-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Without a file the first operation fails; the answer says which and why.
        let given = json!({"ops": [{"op": "append", "file": "gone.mp4"}]});
        let made = run(&dir.join("room"), &dir, &given, false, false);
        assert!(!made.report.ok);
        assert!(made.report.output.starts_with("nothing was changed. Operation 1 (append)"), "{}", made.report.output);
        assert!(!dir.join("room").exists(), "nothing was written");
        let made = run(&dir.join("room"), &dir, &json!({"ops": [{"op": "chop"}]}), false, false);
        assert!(made.report.output.contains("not an operation"), "{}", made.report.output);
        let made = run(&dir.join("room"), &dir, &json!({}), false, false);
        assert!(made.report.output.contains("give `ops`"), "{}", made.report.output);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The whole tool on real files: two films appended with a fade, one cut out of the middle.
    #[test]
    fn films_are_spliced_together_for_real() {
        if !source::has_ffmpeg() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("media-splice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, pattern) in [("a.mp4", "testsrc"), ("b.mp4", "smptebars")] {
            let made = std::process::Command::new("ffmpeg")
                .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", &format!("{pattern}=duration=4:size=320x240:rate=10"), "-f", "lavfi", "-i", "sine=duration=4", "-shortest", "-pix_fmt", "yuv420p"])
                .arg(dir.join(name))
                .status()
                .unwrap();
            assert!(made.success());
        }
        let room = dir.join("media").join("main");
        let given = json!({"ops": [
            {"op": "append", "files": ["a.mp4", "b.mp4"], "transition": {"kind": "fade", "seconds": 1}},
            {"op": "cut", "from": 2, "to": 3}
        ]});
        let made = run(&room, &dir, &given, false, false);
        assert!(made.report.ok, "{}", made.report.output);
        assert!(made.report.output.contains("Timeline: 6 s, 320x240 at 10 fps"), "{}", made.report.output);
        let project = read(&room).unwrap();
        assert_eq!(project.background.kind, "solid", "a first clip sets a black ground");
        // And the film it describes is the film that comes out: six seconds, with its sound.
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let done = crate::media::render(&room, &json!({"form": "mp4", "preview": "none"}), false, &cancel, &mut |_: &str| {});
        assert!(done.report.ok, "{}", done.report.output);
        let file = std::fs::read_dir(&room)
            .unwrap()
            .filter_map(Result::ok)
            .map(|one| one.path())
            .find(|path| path.extension().is_some_and(|ext| ext == "mp4"))
            .expect("the film was written into the folder of the composition");
        let made = crate::media::probe::info(&file).unwrap();
        assert!((made.seconds - 6.0).abs() < 0.3, "{made:?}");
        assert!(!made.audio_codec.is_empty(), "the sound of the clips is in the film: {made:?}");
        assert_eq!((made.width, made.height), (320, 240));
        // The same film in other forms, and a stretch of it, and its sound alone.
        let go = |given: serde_json::Value| crate::media::render(&room, &given, false, &cancel, &mut |_: &str| {});
        let web = go(json!({"form": "webm", "preview": "none", "from": 1, "to": 3, "name": "part"}));
        assert!(web.report.ok, "{}", web.report.output);
        let part = crate::media::probe::info(&room.join("part.webm")).unwrap();
        assert!((part.seconds - 2.0).abs() < 0.3 && part.video_codec == "vp9", "{part:?}");
        let mov = go(json!({"form": "mov", "preview": "none", "to": 1, "name": "master"}));
        assert!(mov.report.ok, "{}", mov.report.output);
        assert_eq!(crate::media::probe::info(&room.join("master.mov")).unwrap().video_codec, "prores");
        let sound = go(json!({"form": "mp3", "name": "voice", "from": 2, "to": 4}));
        assert!(sound.report.ok, "{}", sound.report.output);
        let heard = crate::media::probe::info(&room.join("voice.mp3")).unwrap();
        assert!((heard.seconds - 2.0).abs() < 0.3 && heard.kind == "audio", "{heard:?}");
        let sequence = go(json!({"form": "frames", "preview": "none", "to": 1, "name": "seq"}));
        assert!(sequence.report.ok && sequence.report.output.contains("numbered PNG"), "{}", sequence.report.output);
        assert_eq!(std::fs::read_dir(room.join("seq-frames")).unwrap().count(), 10);
        assert!(!go(json!({"form": "avi"})).report.ok);
        assert!(!go(json!({"from": 50})).report.ok, "a stretch past the end is refused");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
