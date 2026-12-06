// `media_captions`: words on the film, timed.
//
// Captions are the commonest thing laid over a film and the dullest to lay by hand: one text
// layer to a line, each with a second to start and a second to end, in a style that reads over any
// picture. This tool takes the words in the forms they come in - a list of cues, the text of an
// SRT or VTT file, a file of either, or a block of plain text to be spread over a stretch of the
// film - and lays them as layers on one lane called `captions`, in one style, in one call.
//
// A call replaces the captions that are there, so a model that wants a changed wording sends the
// whole list again and does not have to find and edit twenty layers. `clear` takes them all away.

use std::path::Path;

use serde_json::Value;

use super::edit::timeline_words;
use super::story::{self, Layer, Motion};
use super::{found, pair, peek, read, refused, still_words, told_with, write, Made};

pub const LANE: &str = "captions";
// The most captions one call lays. A film of an hour spoken fast has fewer than this.
const MOST: usize = 600;
// The longest a line of a caption is before it is broken for automatic timing.
const LINE: usize = 84;

// One caption: its words and the moment it is on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub from: f64,
    pub to: f64,
    pub text: String,
}

// A time as it is written in a caption file ("00:01:02,500", "1:02.5", "62.5") or as a number.
pub fn time_of(text: &str) -> Option<f64> {
    let clean = text.trim().replace(',', ".");
    if clean.is_empty() {
        return None;
    }
    let parts: Vec<&str> = clean.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut total = 0.0;
    for part in &parts {
        total = total * 60.0 + part.trim().parse::<f64>().ok()?;
    }
    Some(total)
}

// The cues of the text of an SRT or a VTT file. The numbers of the blocks, the header of a VTT
// and the tags of the text (`<i>`, `<c.colour>`) are not part of the words.
pub fn parse_cues(text: &str) -> Vec<Cue> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues: Vec<Cue> = Vec::new();
    for block in text.split("\n\n") {
        let mut lines = block.lines().map(str::trim_end).filter(|one| !one.trim().is_empty());
        let mut times: Option<(f64, f64)> = None;
        let mut words: Vec<String> = Vec::new();
        while let Some(line) = lines.next() {
            if times.is_none() {
                if let Some((left, right)) = line.split_once("-->") {
                    // A VTT line may carry settings after the second time ("align:start").
                    let right = right.split_whitespace().next().unwrap_or("");
                    if let (Some(from), Some(to)) = (time_of(left.trim()), time_of(right)) {
                        times = Some((from, to));
                        continue;
                    }
                }
                continue;
            }
            words.push(strip_tags(line));
        }
        if let Some((from, to)) = times {
            let joined = words.join("\n").trim().to_string();
            if !joined.is_empty() && to > from {
                cues.push(Cue { from, to, text: joined });
            }
        }
    }
    cues
}

fn strip_tags(line: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in line.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

// Plain text spread over a stretch of the film: cut at the ends of sentences into lines of no
// more than `LINE` letters, each given the share of the time its length earns.
pub fn auto_cues(text: &str, from: f64, to: f64) -> Vec<Cue> {
    let mut pieces: Vec<String> = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut sentence = String::new();
        for word in paragraph.split_whitespace() {
            sentence.push_str(word);
            sentence.push(' ');
            if word.ends_with(['.', '!', '?', ';', ':']) {
                if line.chars().count() + sentence.chars().count() > LINE && !line.is_empty() {
                    pieces.push(line.trim().to_string());
                    line.clear();
                }
                line.push_str(&sentence);
                sentence.clear();
            } else if sentence.chars().count() > LINE {
                if !line.is_empty() {
                    pieces.push(line.trim().to_string());
                    line.clear();
                }
                pieces.push(sentence.trim().to_string());
                sentence.clear();
            }
        }
        line.push_str(&sentence);
        if !line.trim().is_empty() {
            pieces.push(line.trim().to_string());
        }
    }
    pieces.retain(|one| !one.is_empty());
    let weight: f64 = pieces.iter().map(|one| one.chars().count().max(1) as f64).sum();
    if weight <= 0.0 || to <= from {
        return Vec::new();
    }
    let mut at = from;
    pieces
        .into_iter()
        .map(|text| {
            let share = (to - from) * text.chars().count().max(1) as f64 / weight;
            let cue = Cue { from: at, to: at + share, text };
            at += share;
            cue
        })
        .collect()
}

// The cues a call carries, in whichever of the four forms it was written.
fn cues_of(given: &Value, workdir: &Path, room: &Path, jailed: bool) -> Result<Vec<Cue>, String> {
    if let Some(Value::Array(rows)) = given.get("cues") {
        let mut out: Vec<Cue> = Vec::new();
        for (number, row) in rows.iter().enumerate() {
            let text = story::text_of(row, "text").ok_or_else(|| format!("cue {} has no `text`.", number + 1))?;
            let from = cue_time(row, &["from", "start", "at"]).ok_or_else(|| format!("cue {} has no `from` (a second, or 00:00:01,500).", number + 1))?;
            let to = cue_time(row, &["to", "end"])
                .or_else(|| story::number_of(row, "seconds").map(|one| from + one))
                .ok_or_else(|| format!("cue {} has no `to` or `seconds`.", number + 1))?;
            if to <= from {
                return Err(format!("cue {} ends ({to} s) before it starts ({from} s).", number + 1));
            }
            out.push(Cue { from, to, text });
        }
        return Ok(out);
    }
    if let Some(text) = story::text_of(given, "srt").or_else(|| story::text_of(given, "vtt")) {
        let cues = parse_cues(&text);
        if cues.is_empty() {
            return Err(String::from("no caption was found in `srt`: each one needs a line like 00:00:01,000 --> 00:00:03,500 and the words under it."));
        }
        return Ok(cues);
    }
    if let Some(name) = story::text_of(given, "file") {
        let path = found(workdir, room, &name, jailed)?;
        let text = std::fs::read_to_string(&path).map_err(|why| format!("{name} could not be read as text: {why}"))?;
        let cues = parse_cues(&text);
        if cues.is_empty() {
            return Err(format!("no caption was found in {name}: it should be an SRT or VTT file."));
        }
        return Ok(cues);
    }
    if let Some(text) = story::text_of(given, "text") {
        let from = story::number_of(given, "from").unwrap_or(0.0).max(0.0);
        let to = story::number_of(given, "to")
            .or_else(|| story::number_of(given, "seconds").map(|one| from + one))
            .ok_or_else(|| String::from("`text` needs `from` and `to` (or `seconds`): the stretch of the film the words are spread over."))?;
        let cues = auto_cues(&text, from, to);
        if cues.is_empty() {
            return Err(String::from("there are no words to lay, or `to` is not after `from`."));
        }
        return Ok(cues);
    }
    Err(String::from(
        "give the captions as `cues` ([{\"text\":\"Hello\",\"from\":1,\"to\":2.5}]), as `srt` text, as a `file` (.srt or .vtt), or as plain `text` with `from` and `to` to be spread over.",
    ))
}

fn cue_time(row: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|key| match row.get(*key)? {
        Value::Number(one) => one.as_f64(),
        Value::String(text) => time_of(text),
        _ => None,
    })
}

// A caption as a layer. `position` is bottom, top or center; the style reads over any picture:
// white letters with a dark edge, and a dark box when asked for.
pub fn layer_of(cue: &Cue, id: String, position: &str, size: f64, colour: &str, boxed: bool) -> Layer {
    let y = match position {
        "top" => 0.1,
        "center" | "centre" | "middle" => 0.5,
        _ => 0.88,
    };
    let mut one = Layer::default();
    one.id = id;
    one.name = cue.text.chars().take(24).collect();
    one.kind = String::from("text");
    one.track = String::from(LANE);
    one.from = cue.from;
    one.to = cue.to;
    one.x = 0.5;
    one.y = y;
    one.w = 0.84;
    one.h = 0.18;
    one.style.text = cue.text.clone();
    one.style.size = size;
    one.style.align = String::from("center");
    one.style.weight = String::from("bold");
    one.style.colour = colour.to_string();
    one.style.stroke_colour = String::from("#000000");
    one.style.stroke_width = 0.004;
    one.style.shadow = 0.4;
    one.style.max_lines = 3;
    if boxed {
        one.style.panel = String::from("box");
        one.style.panel_colour = String::from("#000000b3");
        one.style.pad = 0.012;
    }
    one.enter = Some(Motion { kind: String::from("fade"), seconds: 0.08, ease: String::from("linear"), distance: 0.0 });
    one.exit = Some(Motion { kind: String::from("fade"), seconds: 0.08, ease: String::from("linear"), distance: 0.0 });
    one
}

// The tool.
pub fn run(room: &Path, workdir: &Path, given: &Value, vision: bool, jailed: bool) -> Made {
    let Some(mut project) = read(room) else {
        return refused(String::from(
            "there is no video yet. Put the film in first, with media_edit, then lay the captions over it.",
        ));
    };
    let before = project.layers.len();
    project.layers.retain(|one| one.track != LANE);
    let removed = before - project.layers.len();
    if given.get("clear").and_then(Value::as_bool).unwrap_or(false) {
        if let Err(why) = write(room, &project) {
            return refused(why);
        }
        return super::told(format!("{removed} captions were taken away.\n{}", timeline_words(&project)));
    }
    let mut cues = match cues_of(given, workdir, room, jailed) {
        Ok(cues) => cues,
        Err(why) => return refused(format!("nothing was changed. {why}")),
    };
    let offset = story::number_of(given, "offset").unwrap_or(0.0);
    if offset != 0.0 {
        for cue in &mut cues {
            cue.from = (cue.from + offset).max(0.0);
            cue.to = (cue.to + offset).max(cue.from + 0.05);
        }
    }
    cues.sort_by(|a, b| a.from.partial_cmp(&b.from).unwrap_or(std::cmp::Ordering::Equal));
    let mut notes: Vec<String> = Vec::new();
    if cues.len() > MOST {
        notes.push(format!("{MOST} captions is the most one call lays; the last {} were left out.", cues.len() - MOST));
        cues.truncate(MOST);
    }
    let position = story::text_of(given, "position").unwrap_or_else(|| String::from("bottom")).to_ascii_lowercase();
    if !matches!(position.as_str(), "bottom" | "top" | "center" | "centre" | "middle") {
        return refused(format!("nothing was changed. \"{position}\" is not a position for captions. Use bottom, top or center."));
    }
    let size = story::number_of(given, "size").unwrap_or(0.048).clamp(0.01, 0.3);
    let colour = story::text_of(given, "colour").unwrap_or_else(|| String::from("#ffffff"));
    let boxed = given.get("box").and_then(Value::as_bool).unwrap_or(false);
    // Overlapping cues would draw on top of one another; the earlier one is cut where the next begins.
    for place in 1..cues.len() {
        if cues[place - 1].to > cues[place].from {
            let cut = cues[place].from;
            cues[place - 1].to = cut.max(cues[place - 1].from + 0.05);
            notes.push(format!("the caption at {} s was cut short where the next begins.", story::trim(cues[place - 1].from)));
        }
    }
    notes.truncate(5);
    for cue in &cues {
        let id = story::next_id(&project);
        let mut one = layer_of(cue, id, &position, size, &colour, boxed);
        one.z = story::next_z(&project) + 1000;
        project.layers.push(one);
    }
    if let Err(why) = write(room, &project) {
        return refused(why);
    }
    let whole = story::seconds(&project);
    let last_end = cues.last().map(|one| one.to).unwrap_or(0.0);
    let mut out = format!(
        "{} captions laid on the {LANE} lane, from {} to {} s{}.",
        cues.len(),
        story::trim(cues.first().map(|one| one.from).unwrap_or(0.0)),
        story::trim(last_end),
        if removed > 0 { format!(" (replacing {removed})") } else { String::new() }
    );
    if whole > 0.0 && last_end > whole + 0.5 {
        notes.push(format!("the last caption ends at {} s but the film is {} s long; it is cut off at the end of the film.", story::trim(last_end), story::trim(whole)));
    }
    if !notes.is_empty() {
        out.push_str("\nNotes:\n");
        out.push_str(&notes.join("\n"));
    }
    out.push_str("\nCaptions are listed with media_layer; send `media_captions` again with the whole new list to change them, or {\"clear\":true} to remove them.");
    let (fonts, _) = pair();
    let hint = cues.first().map(|one| (one.from + one.to) / 2.0);
    let (pictures, seen) = peek(room, &project, given, vision, hint, &fonts);
    out.push_str(&still_words(&seen));
    told_with(out, pictures)
}

#[cfg(test)]
mod checks {
    use super::*;
    use serde_json::json;

    #[test]
    fn times_are_read_in_the_forms_they_are_written() {
        assert_eq!(time_of("00:00:01,500"), Some(1.5));
        assert_eq!(time_of("01:02.25"), Some(62.25));
        assert_eq!(time_of("62.5"), Some(62.5));
        assert_eq!(time_of("1:00:00"), Some(3600.0));
        assert_eq!(time_of("soon"), None);
        assert_eq!(time_of(""), None);
    }

    #[test]
    fn an_srt_and_a_vtt_give_the_same_cues() {
        let srt = "1\n00:00:01,000 --> 00:00:03,500\nHello <i>there</i>\nfriend\n\n2\n00:00:04,000 --> 00:00:06,000\nSecond one\n";
        let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:03.500 align:start\nHello <i>there</i>\nfriend\n\n00:00:04.000 --> 00:00:06.000\nSecond one\n";
        let want = vec![
            Cue { from: 1.0, to: 3.5, text: "Hello there\nfriend".into() },
            Cue { from: 4.0, to: 6.0, text: "Second one".into() },
        ];
        assert_eq!(parse_cues(srt), want);
        assert_eq!(parse_cues(vtt), want);
        assert!(parse_cues("nothing here").is_empty());
    }

    #[test]
    fn plain_text_is_spread_over_the_time_by_length() {
        let cues = auto_cues("First sentence here, which is fairly long on its own. Second one is a little bit longer than the first one was. Third and last, short.", 10.0, 20.0);
        assert!(cues.len() >= 2, "{cues:?}");
        assert!((cues[0].from - 10.0).abs() < 1e-9);
        assert!((cues.last().unwrap().to - 20.0).abs() < 1e-9, "the cues fill the stretch");
        for pair in cues.windows(2) {
            assert!((pair[0].to - pair[1].from).abs() < 1e-9, "one follows the other");
        }
        assert!(cues.iter().all(|one| one.text.chars().count() <= 90), "{cues:?}");
        assert!(auto_cues("words", 5.0, 5.0).is_empty());
        // A long unbroken run is cut at the length of a line.
        let long = "word ".repeat(60);
        assert!(auto_cues(&long, 0.0, 10.0).len() >= 3);
    }

    #[test]
    fn a_caption_is_a_text_layer_on_its_own_lane() {
        let one = layer_of(&Cue { from: 1.0, to: 2.0, text: "Hi".into() }, "l1".into(), "bottom", 0.05, "#fff", true);
        assert_eq!((one.kind.as_str(), one.track.as_str(), one.y), ("text", LANE, 0.88));
        assert_eq!(one.style.panel, "box");
        assert_eq!(layer_of(&Cue { from: 0.0, to: 1.0, text: "x".into() }, "l2".into(), "top", 0.05, "#fff", false).y, 0.1);
    }

    #[test]
    fn captions_replace_the_ones_there_and_clear_takes_them_away() {
        let dir = std::env::temp_dir().join(format!("media-captions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let room = dir.join("room");
        std::fs::create_dir_all(&room).unwrap();
        // Without a film there is nothing to lay them over.
        assert!(!run(&room, &dir, &json!({"text": "hi", "from": 0, "to": 2}), false, false).report.ok);
        let mut project = story::Project::default();
        let mut base = Layer::default();
        base.id = "c1".into();
        base.kind = "shape".into();
        base.from = 0.0;
        base.to = 10.0;
        project.layers.push(base);
        write(&room, &project).unwrap();
        let made = run(&room, &dir, &json!({"cues": [{"text": "One", "from": 1, "to": 3}, {"text": "Two", "from": "00:00:02,500", "to": 4}]}), false, false);
        assert!(made.report.ok, "{}", made.report.output);
        assert!(made.report.output.contains("2 captions") && made.report.output.contains("cut short"), "{}", made.report.output);
        let held = read(&room).unwrap();
        assert_eq!(held.layers.iter().filter(|one| one.track == LANE).count(), 2);
        // A second call replaces them.
        let again = run(&room, &dir, &json!({"srt": "1\n00:00:00,000 --> 00:00:01,000\nOnly\n"}), false, false);
        assert!(again.report.output.contains("replacing 2"), "{}", again.report.output);
        assert_eq!(read(&room).unwrap().layers.iter().filter(|one| one.track == LANE).count(), 1);
        let gone = run(&room, &dir, &json!({"clear": true}), false, false);
        assert!(gone.report.output.contains("1 captions were taken away"), "{}", gone.report.output);
        // A cue with no end is refused and changes nothing.
        let bad = run(&room, &dir, &json!({"cues": [{"text": "x", "from": 1}]}), false, false);
        assert!(!bad.report.ok && bad.report.output.starts_with("nothing was changed"), "{}", bad.report.output);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
