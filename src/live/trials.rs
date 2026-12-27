//! The experiments themselves. Each takes what the page sent, measures the loaded model, and gives a record with a
//! `summary` in words. One that finds a change worth keeping gives it as `steps`: the experiment has taken its own
//! changes back by then, and the page asks the user before the steps are run.
//!
//! An effect is always set against controls: the same change at a place, or in a direction, that chance picked. A
//! change that does no more than those has shown nothing.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::edits::Step;
use super::jobs::{Original, Run, Temporary};
use super::measure::{self, alike, apart, dot, held_back, mcnemar, mean, one_stream, said, said_of, size, trace, Case, Chance, Said, Trace};
use super::{ask, changed, get, packed, record, rows, sandbox};

pub const KINDS: &[&str] = &[
    "steps", "answers", "validate", "pulse", "direction", "answer_edit", "experts", "prune", "outliers", "state_map", "compare_traces", "sandbox",
];

pub fn run(kind: &str, body: &Value, run: &Run) -> Result<Value, String> {
    match kind {
        "steps" => steps(body, run),
        "answers" => answers(body, run),
        "validate" => validate(body, run),
        "pulse" => pulse(body, run),
        "direction" => direction(body, run),
        "answer_edit" => answer_edit(body, run),
        "experts" => experts(body, run),
        "prune" => prune(body, run),
        "outliers" => outliers(body, run),
        "state_map" => state_map(body, run),
        "compare_traces" => compare_traces(body, run),
        "sandbox" => sandbox::run(body, run),
        _ => Err(format!("There is no experiment named {kind}")),
    }
}

// ---- what the page sent

/// Texts of a field: a list, or one text with a line for each.
pub fn texts(body: &Value, key: &str) -> Vec<String> {
    let all: Vec<&str> = match &body[key] {
        Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
        Value::String(text) => text.lines().collect(),
        _ => Vec::new(),
    };
    all.into_iter().map(str::trim).filter(|line| !line.is_empty()).map(String::from).collect()
}

fn cases(body: &Value, key: &str) -> Vec<Case> {
    let all: Vec<Case> = serde_json::from_value(body[key].clone()).unwrap_or_default();
    all.into_iter()
        .map(|one| Case { question: one.question.trim().into(), right: one.right.trim().into(), wrong: one.wrong.trim().into(), kind: one.kind })
        .filter(|one| !one.question.is_empty())
        .collect()
}

fn number(body: &Value, key: &str, usual: f64, least: f64, most: f64) -> f64 {
    body[key].as_f64().filter(|n| n.is_finite()).unwrap_or(usual).clamp(least, most)
}

fn needed<T>(all: Vec<T>, least: usize, what: &str) -> Result<Vec<T>, String> {
    if all.len() < least {
        return Err(format!("This needs at least {least} {what}"));
    }
    Ok(all)
}

/// Whether the engine offers something for this model, with its reason when it does not.
fn offered(about: &Value, what: &str) -> Result<(), String> {
    if about["can"].as_array().is_some_and(|all| all.iter().any(|one| one == what)) {
        return Ok(());
    }
    Err(about["cannot"][what].as_str().map_or_else(|| format!("The engine cannot do this with the loaded model ({what})"), String::from))
}

// ---- the matrices of the model

/// The two kinds of matrices that write into the state of a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Attention,
    Mlp,
}

impl Family {
    pub fn name(self) -> &'static str {
        match self {
            Family::Attention => "attention",
            Family::Mlp => "MLP",
        }
    }

    // `ssm_out` is the output of a layer whose attention is linear.
    fn ends(self) -> &'static [&'static str] {
        match self {
            Family::Attention => &["attn_output.weight", "ssm_out.weight"],
            Family::Mlp => &["ffn_down.weight", "ffn_down_exps.weight", "ffn_down_shexp.weight"],
        }
    }
}

#[derive(Clone, Debug)]
pub struct Matrix {
    pub name: String,
    pub layer: usize,
    pub family: Option<Family>,
    pub rows: u64,
    pub cols: u64,
    /// How many matrices of the same size lie one after another: one for each expert.
    pub mats: u64,
}

pub struct Weights {
    pub about: Value,
    pub layers: usize,
    /// The numbers a matrix writes, and a direction has.
    pub width: usize,
    pub all: Vec<Matrix>,
}

impl Weights {
    pub fn read() -> Result<Weights, String> {
        let about = get("")?;
        let list = get("/tensors")?;
        let all = list["tensors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|one| one["changeable"] == true)
            .map(|one| {
                let name = one["name"].as_str().unwrap_or("").to_string();
                let layer = one["layer"].as_i64().unwrap_or(-1);
                let end = name.splitn(3, '.').nth(2).unwrap_or("").to_string();
                let family = [Family::Attention, Family::Mlp].into_iter().find(|family| layer >= 0 && family.ends().contains(&end.as_str()));
                Matrix {
                    name,
                    layer: layer.max(0) as usize,
                    family,
                    rows: one["rows"].as_u64().unwrap_or(0),
                    cols: one["cols"].as_u64().unwrap_or(0),
                    mats: one["mats"].as_u64().unwrap_or(1).max(1),
                }
            })
            .collect();
        let layers = about["layers"].as_u64().unwrap_or(0) as usize;
        let width = about["direction_width"].as_u64().or(about["width"].as_u64()).unwrap_or(0) as usize;
        Ok(Weights { about, layers, width, all })
    }

    pub fn writers(&self, layer: usize, family: Family) -> Vec<&Matrix> {
        self.all.iter().filter(|one| one.layer == layer && one.family == Some(family)).collect()
    }

    fn experts(&self, layer: usize) -> Option<&Matrix> {
        self.all.iter().find(|one| one.layer == layer && one.family == Some(Family::Mlp) && one.mats > 1)
    }
}

/// A piece of a matrix: some of its rows, and of those some columns.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    name: String,
    layer: usize,
    first: u64,
    count: u64,
    // The rows of one expert, or all rows of a matrix without experts.
    each: u64,
    from: u64,
    to: u64,
}

impl Part {
    fn whole(of: &Matrix) -> Part {
        Part { name: of.name.clone(), layer: of.layer, first: 0, count: of.rows, each: of.rows / of.mats, from: 0, to: of.cols }
    }

    fn times(&self, factor: f64) -> Value {
        json!({ "name": self.name, "first": self.first, "count": self.count, "from_col": self.from, "to_col": self.to, "op": "multiply", "value": factor })
    }

    /// Its two halves: of the experts while there are several, then of the columns. None when it is small.
    fn halves(&self) -> Option<[Part; 2]> {
        let (mut a, mut b) = (self.clone(), self.clone());
        let mats = self.count / self.each.max(1);
        if mats > 1 {
            a.count = mats / 2 * self.each;
            b.first = self.first + a.count;
            b.count = self.count - a.count;
        } else if self.to - self.from >= 32 {
            a.to = self.from + (self.to - self.from) / 2;
            b.from = a.to;
        } else {
            return None;
        }
        Some([a, b])
    }

    fn words(&self) -> String {
        let mats = self.count / self.each.max(1);
        let expert = self.first / self.each.max(1);
        let of = match (self.first, mats) {
            (0, 1) => String::new(),
            (_, 1) => format!(", expert {expert}"),
            _ => format!(", experts {expert} to {}", expert + mats - 1),
        };
        format!("{}{of}, columns {} to {}", self.name, self.from, self.to.max(1) - 1)
    }

    /// A piece of the same shape that chance picks, of the same matrix of another layer where there is one.
    fn elsewhere(&self, weights: &Weights, chance: &mut Chance) -> Option<Part> {
        let end = self.name.splitn(3, '.').nth(2)?;
        let same: Vec<&Matrix> = weights
            .all
            .iter()
            .filter(|one| one.name.splitn(3, '.').nth(2) == Some(end) && one.rows >= self.count && one.cols >= self.to - self.from && one.rows / one.mats == self.each)
            .collect();
        for _ in 0..64 {
            let one = same[chance.below(same.len())];
            let mats = self.count / self.each.max(1);
            let first = chance.below((one.mats - mats.min(one.mats) + 1) as usize) as u64 * self.each;
            let wide = self.to - self.from;
            // At whole pieces of its own width, for a stored block should not be cut.
            let from = chance.below((one.cols / wide) as usize) as u64 * wide;
            let other = Part { name: one.name.clone(), layer: one.layer, first, from, to: from + wide, ..self.clone() };
            if other != *self {
                return Some(other);
            }
        }
        None
    }
}

fn round(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

fn average(all: impl IntoIterator<Item = f64>) -> f64 {
    let all: Vec<f64> = all.into_iter().collect();
    if all.is_empty() { 0.0 } else { all.iter().sum::<f64>() / all.len() as f64 }
}

/// How rarely chance does as much: the place of the effect among the controls, itself counted in.
fn by_chance(effect: f64, controls: &[f64]) -> f64 {
    (1 + controls.iter().filter(|one| one.abs() >= effect.abs()).count()) as f64 / (controls.len() + 1) as f64
}

fn percent(part: usize, of: usize) -> f64 {
    if of == 0 { 0.0 } else { round(100.0 * part as f64 / of as f64) }
}

// ---- running steps, and asking

/// Run steps for the user: each is an edit of the record. When one fails, the ones before it are taken back.
fn steps(body: &Value, run: &Run) -> Result<Value, String> {
    let all: Vec<Step> = serde_json::from_value(body["steps"].clone()).map_err(|_| "These are no steps".to_string())?;
    if all.iter().any(|step| !matches!(step.what.as_str(), "change" | "write" | "project" | "restore" | "direction")) {
        return Err("These are no steps".into());
    }
    let mut by = record::By::read(&body["from"]);
    by.group = crate::store::new_id();
    let mut done: Vec<u64> = Vec::new();
    let mut gap = 0.0f64;
    let outcome = all.iter().enumerate().try_for_each(|(at, step)| {
        run.at(at as f64 / all.len() as f64, &super::edits::words(step))?;
        let told = record::change(&step.what, &step.body, &by)?;
        done.extend(told["edit"].as_u64());
        gap = gap.max(told["largest_gap"].as_f64().unwrap_or(0.0));
        Ok::<(), String>(())
    });
    if let Err(problem) = outcome {
        return Err(match record::undo(&done) {
            Ok(_) => format!("{problem}. The steps before it were taken back"),
            Err(why) => format!("{problem}. The steps before it could not be taken back: {why}"),
        });
    }
    let count = all.len();
    Ok(json!({ "steps_run": count, "largest_gap": gap, "summary": format!("{count} step{} in the model", if count == 1 { "" } else { "s" }) }))
}

/// The same questions to the changed model and to the one of the file.
fn answers(body: &Value, run: &Run) -> Result<Value, String> {
    let questions = needed(texts(body, "questions"), 1, "question")?;
    let tokens = number(body, "tokens", 200.0, 1.0, 8192.0) as u64;
    let thinking = body["thinking"] == true;
    let both = changed().rows > 0 || changed().directions > 0;
    let rounds = questions.len() * if both { 2 } else { 1 };
    let mut out: Vec<Value> = questions.iter().map(|question| json!({ "question": question })).collect();
    let mut ask_all = |key: &str, begun: usize, who: &str| {
        for (at, question) in questions.iter().enumerate() {
            run.at((begun + at) as f64 / rounds as f64, &format!("{who} answers question {} of {}", at + 1, questions.len()))?;
            out[at][key] = json!(measure::answer(question, tokens, thinking)?);
            run.so_far(json!({ "answers": out }));
        }
        Ok::<(), String>(())
    };
    ask_all("now", 0, if both { "The changed model" } else { "The model" })?;
    if both {
        let _file = Original::show()?;
        ask_all("file", questions.len(), "The model of the file")?;
    }
    let differ = out.iter().filter(|one| both && one["now"] != one["file"]).count();
    let summary = match both {
        true => format!("{differ} of {} answers differ from the model of the file", questions.len()),
        false => format!("{} answered. The model is as in its file", questions.len()),
    };
    Ok(json!({ "answers": out, "compared": both, "summary": summary }))
}

// ---- does an edit do what it should, and nothing else

fn validate(body: &Value, run: &Run) -> Result<Value, String> {
    let all = needed(cases(body, "cases"), 1, "question")?;
    let need = number(body, "need", 90.0, 1.0, 100.0);
    let allow = number(body, "allow", 5.0, 0.0, 100.0);
    if changed().rows == 0 && changed().directions == 0 {
        return Err("Nothing is changed in the model, so there is nothing to test".into());
    }
    if all.iter().any(|one| one.kind == "change" && one.right.is_empty()) {
        return Err("A question whose answer must change needs the word it should begin with".into());
    }
    let mut now: Vec<Said> = Vec::new();
    let mut file: Vec<Said> = Vec::new();
    for (at, one) in all.iter().enumerate() {
        run.at(at as f64 / all.len() as f64 / 2.0, &format!("The changed model, question {} of {}", at + 1, all.len()))?;
        now.push(said_of(one)?);
    }
    {
        let _file = Original::show()?;
        for (at, one) in all.iter().enumerate() {
            run.at(0.5 + at as f64 / all.len() as f64 / 2.0, &format!("The model of the file, question {} of {}", at + 1, all.len()))?;
            file.push(said_of(one)?);
        }
    }
    let mut lines = Vec::new();
    // By kind and by whether it was held back: how many there are, and how many are as they should be.
    let mut counts: BTreeMap<(String, bool), (usize, usize)> = BTreeMap::new();
    for ((one, was), is) in all.iter().zip(&file).zip(&now) {
        let kind = if matches!(one.kind.as_str(), "change" | "similar") { one.kind.as_str() } else { "general" };
        let good = if kind == "change" { is.leads() } else { is.words.first().map(|word| word.id) == was.words.first().map(|word| word.id) };
        let held = held_back(&one.question);
        let count = counts.entry((kind.into(), held)).or_default();
        count.0 += 1;
        count.1 += usize::from(good);
        lines.push(json!({ "question": one.question, "kind": kind, "held_back": held, "good": good, "was": was.first(), "now": is.first(),
            "apart": round(apart(was, is)), "right_was": was.follow.first().map(|word| word.p), "right_now": is.follow.first().map(|word| word.p) }));
    }
    let of = |kind: &str| {
        let part = |held: bool| counts.get(&(kind.to_string(), held)).copied().unwrap_or_default();
        let ((n, good), (n_held, good_held)) = (part(false), part(true));
        (n + n_held, good + good_held, n_held, good_held)
    };
    let mut verdicts = Vec::new();
    let mut passed = true;
    for (kind, words) in [("change", "must change"), ("similar", "similar, must stay"), ("general", "general, must stay")] {
        let (n, good, n_held, good_held) = of(kind);
        if n == 0 {
            continue;
        }
        let ok = |good: usize, n: usize| if kind == "change" { percent(good, n) >= need } else { 100.0 - percent(good, n) <= allow };
        // The questions that were held back decide as well, when there are any.
        let fine = ok(good, n) && (n_held == 0 || ok(good_held, n_held));
        passed &= fine;
        verdicts.push(json!({ "kind": kind, "words": words, "questions": n, "good": good, "held_back": n_held, "held_back_good": good_held, "passed": fine }));
    }
    let missing: Vec<&str> = [("change", "questions that must change"), ("similar", "similar questions that must stay"), ("general", "general questions that must stay")]
        .iter()
        .filter(|(kind, _)| of(kind).0 == 0)
        .map(|(_, words)| *words)
        .collect();
    let summary = match (passed, missing.is_empty()) {
        (true, true) => "Passed: it changes what it should and leaves the rest".to_string(),
        (true, false) => format!("Passed as far as it was tested. There were no {}", missing.join(" and no ")),
        (false, _) => "Not passed".to_string(),
    };
    Ok(json!({ "passed": passed, "complete": missing.is_empty(), "verdicts": verdicts, "lines": lines, "need": need, "allow": allow, "summary": summary }))
}

// ---- where in the model an answer is decided

fn pushes(all: &[Case]) -> Result<Vec<f64>, String> {
    all.iter().map(|one| said_of(one).map(|said| said.push())).collect()
}

// What a change does to how far the right words are ahead.
fn effect_of(changes: &[Value], all: &[Case], before: &[f64]) -> Result<f64, String> {
    let mut tried = Temporary::default();
    for one in changes {
        tried.change("change", one)?;
    }
    let after = pushes(all)?;
    tried.back()?;
    Ok(average(after.iter().zip(before).map(|(now, was)| now - was)))
}

fn pulse(body: &Value, run: &Run) -> Result<Value, String> {
    let all = needed(cases(body, "cases"), 1, "question with the word its answer should begin with")?;
    if all.iter().any(|one| one.right.is_empty()) {
        return Err("Each question needs the word its answer should begin with".into());
    }
    let side = texts(body, "side");
    let by = number(body, "strength", 10.0, 1.0, 100.0) / 100.0;
    let weights = Weights::read()?;
    let last = weights.layers.saturating_sub(1);
    let from = number(body, "from", 0.0, 0.0, last as f64) as usize;
    let to = number(body, "to", last as f64, from as f64, last as f64) as usize;
    let controls = number(body, "controls", 8.0, 4.0, 64.0) as usize;
    let places: Vec<(usize, Family)> = (from..=to).flat_map(|layer| [(layer, Family::Attention), (layer, Family::Mlp)]).filter(|(layer, family)| !weights.writers(*layer, *family).is_empty()).collect();
    if places.is_empty() {
        return Err("This model has no matrices the scan knows as writing into its layers".into());
    }
    run.at(0.0, "How the model answers as it is")?;
    let before = pushes(&all)?;

    // Every layer a little louder, its two halves apart.
    let mut scan = Vec::new();
    for (at, (layer, family)) in places.iter().enumerate() {
        run.at(0.6 * at as f64 / places.len() as f64, &format!("Layer {layer}, {}, {} percent louder", family.name(), round(by * 100.0)))?;
        let louder: Vec<Value> = weights.writers(*layer, *family).iter().map(|one| Part::whole(one).times(1.0 + by)).collect();
        scan.push((*layer, *family, effect_of(&louder, &all, &before)?));
        run.so_far(json!({ "scan": scan.iter().map(|(layer, family, effect)| json!([layer, family.name(), round(*effect)])).collect::<Vec<_>>() }));
    }
    let table: Vec<Value> = scan.iter().map(|(layer, family, effect)| json!([layer, family.name(), round(*effect)])).collect();
    let (layer, family, effect) = *scan.iter().max_by(|a, b| a.2.abs().total_cmp(&b.2.abs())).expect("a scan of something");

    // What does it there: one matrix of the place, then half of it, as long as the half does half as much.
    run.at(0.6, &format!("The strongest place is layer {layer}, {}. Looking for the smallest part of it", family.name()))?;
    let mut best: Option<(Part, f64)> = None;
    for one in weights.writers(layer, family) {
        let part = Part::whole(one);
        let does = effect_of(&[part.times(1.0 + by)], &all, &before)?;
        if best.as_ref().is_none_or(|(_, most)| does.abs() > most.abs()) {
            best = Some((part, does));
        }
    }
    let (mut part, mut does) = best.ok_or("The strongest place has no matrix")?;
    let mut way = vec![json!({ "part": part.words(), "effect": round(does) })];
    while let Some(halves) = part.halves() {
        run.at(0.6 + 0.02 * way.len().min(10) as f64, &format!("Halving {}", part.words()))?;
        let mut better: Option<(Part, f64)> = None;
        for half in halves {
            let does_half = effect_of(&[half.times(1.0 + by)], &all, &before)?;
            if better.as_ref().is_none_or(|(_, most)| does_half.abs() > most.abs()) {
                better = Some((half, does_half));
            }
        }
        match better {
            Some((half, does_half)) if does_half.abs() >= does.abs() / 2.0 && does_half != 0.0 => (part, does) = (half, does_half),
            _ => break,
        }
        way.push(json!({ "part": part.words(), "effect": round(does) }));
    }

    // The same change the other way, and at places chance picks.
    let quieter = effect_of(&[part.times(1.0 - by)], &all, &before)?;
    let mut chance = Chance::new(all.iter().map(|one| one.question.len() as u64).sum::<u64>() + part.first + part.from);
    let mut elsewhere = Vec::new();
    for at in 0..controls {
        run.at(0.8 + 0.15 * at as f64 / controls as f64, &format!("Control {} of {controls}: the same change elsewhere", at + 1))?;
        if let Some(other) = part.elsewhere(&weights, &mut chance) {
            elsewhere.push(effect_of(&[other.times(1.0 + by)], &all, &before)?);
        }
    }
    let p = by_chance(does, &elsewhere);

    // What else it moves, with the sign that helps.
    let factor = if does >= 0.0 { 1.0 + by } else { 1.0 - by };
    run.at(0.95, "The side questions")?;
    let side_was = side.iter().map(|one| said(one, &[])).collect::<Result<Vec<_>, _>>()?;
    let side_moves: Vec<Value> = {
        let mut tried = Temporary::default();
        tried.change("change", &part.times(factor))?;
        let mut moves = Vec::new();
        for (question, was) in side.iter().zip(&side_was) {
            let is = said(question, &[])?;
            moves.push(json!({ "question": question, "was": was.first(), "now": is.first(), "apart": round(apart(was, &is)) }));
        }
        tried.back()?;
        moves
    };
    // A real lever pushes the other way when it is turned the other way.
    let both_ways = does * quieter < 0.0;
    let real = p <= 0.2 && both_ways && elsewhere.len() >= 4;
    let summary = if real {
        format!("Layer {layer}, {}: {} moves the answer more than {} of {} places picked by chance", family.name(), part.words(), elsewhere.iter().filter(|one| one.abs() < does.abs()).count(), elsewhere.len())
    } else {
        format!("The strongest place is layer {layer}, {}, but it does no more than chance would explain", family.name())
    };
    Ok(json!({
        "scan": table, "before": round(average(before)), "place": { "layer": layer, "family": family.name(), "effect": round(effect) },
        "way": way, "part": part.words(), "effect": round(does), "other_way": round(quieter), "controls": elsewhere.iter().map(|one| round(*one)).collect::<Vec<_>>(),
        "by_chance": round(p), "real": real, "side": side_moves, "strength": by * 100.0,
        "steps": [Step { what: "change".into(), body: part.times(factor) }], "summary": summary,
    }))
}

// ---- directions

/// A direction from phrases that have something and phrases that do not, tried against directions of chance.
fn direction(body: &Value, run: &Run) -> Result<Value, String> {
    let more = needed(texts(body, "more"), 2, "phrases that have it")?;
    let less = needed(texts(body, "less"), 2, "phrases that do not")?;
    let word = body["word"].as_str().unwrap_or("").trim().to_string();
    let questions = needed(texts(body, "questions"), if word.is_empty() { 1 } else { 4 }, "test questions")?;
    let way = body["way"].as_str().unwrap_or("add");
    let weights = Weights::read()?;
    match way {
        "add" => offered(&weights.about, "direction")?,
        "remove" | "strengthen" => offered(&weights.about, "project")?,
        _ => return Err(format!("There is no way named {way}")),
    }
    // Where each phrase leaves the state of every layer.
    let total = more.len() + less.len();
    let read = |all: &[String], begun: usize| -> Result<Vec<Trace>, String> {
        all.iter()
            .enumerate()
            .map(|(at, text)| {
                run.at(0.3 * (begun + at) as f64 / total as f64, &format!("Reading phrase {} of {total}", begun + at + 1))?;
                trace(text, &[], None, true)
            })
            .collect()
    };
    let (has, has_not) = (read(&more, 0)?, read(&less, more.len())?);
    let streams = |all: &[Trace], at: usize| -> Vec<Vec<f32>> { all.iter().filter_map(|one| one.layers.get(at)).map(|layer| one_stream(&layer.state, weights.width)).collect() };
    struct Found {
        layer: usize,
        numbers: Vec<f32>,
        clear: f64,
    }
    let mut found = Vec::new();
    for at in 0..has[0].layers.len() {
        let (a, b) = (streams(&has, at), streams(&has_not, at));
        let middle = |all: &[Vec<f32>]| mean(&all.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let (with, without) = (middle(&a), middle(&b));
        let numbers: Vec<f32> = with.iter().zip(&without).map(|(x, y)| x - y).collect();
        let long = size(&numbers);
        if long <= 0.0 {
            continue;
        }
        // How far the two groups are from one another along the direction, in units of their own spread. Every phrase is
        // measured with a direction that was made without it, for a direction fits the phrases it was made of anyway.
        let along = |all: &[Vec<f32>], sign: f64, other: &[f32]| -> Vec<f64> {
            all.iter()
                .enumerate()
                .map(|(skip, one)| {
                    let rest: Vec<&[f32]> = all.iter().enumerate().filter(|(at, _)| *at != skip).map(|(_, one)| one.as_slice()).collect();
                    let own: Vec<f32> = mean(&rest).iter().zip(other).map(|(x, y)| x - y).collect();
                    let half: Vec<f32> = mean(&rest).iter().zip(other).map(|(x, y)| (x + y) / 2.0).collect();
                    let from_half: Vec<f32> = one.iter().zip(&half).map(|(x, y)| x - y).collect();
                    sign * dot(&from_half, &own) / size(&own).max(1e-12)
                })
                .collect()
        };
        let (up, down) = (along(&a, 1.0, &without), along(&b, -1.0, &with));
        let (high, low) = (average(up.iter().copied()), average(down.iter().copied()));
        let spread = average(up.iter().map(|x| (x - high).powi(2)).chain(down.iter().map(|x| (x - low).powi(2)))).sqrt();
        found.push(Found { layer: has[0].layers[at].layer, numbers, clear: (high - low) / spread.max(1e-9 * long) });
    }
    if found.is_empty() {
        return Err("The phrases leave the same states behind, so there is no direction between them".into());
    }
    let table: Vec<Value> = found.iter().map(|one| json!([one.layer, round(one.clear.min(1e6)), round(size(&one.numbers))])).collect();

    // The first and the last layers hold words more than meanings, so the layers between them are tried.
    let (low, high) = (weights.layers / 5, weights.layers * 17 / 20);
    let mut inside: Vec<&Found> = found.iter().filter(|one| one.layer >= low && one.layer <= high.max(low)).collect();
    if inside.is_empty() {
        inside = found.iter().collect();
    }
    // A layer that does not tell the two groups apart has no direction to give, as long as another one does.
    if inside.iter().any(|one| one.clear > 0.0) {
        inside.retain(|one| one.clear > 0.0);
    }
    inside.sort_by(|a, b| b.clear.total_cmp(&a.clear));
    if way == "add" {
        // Neighbours are alike, and the clearest layers are often the late ones, where a push breaks the answer sooner than
        // it turns it. So the clearest of each third is tried.
        let (first, last) = inside.iter().fold((usize::MAX, 0), |(low, high), one| (low.min(one.layer), high.max(one.layer)));
        let third = |one: &Found| (one.layer - first) * 3 / (last - first + 1);
        let mut taken = [false; 3];
        inside.retain(|one| !std::mem::replace(&mut taken[third(one)], true));
    } else {
        inside.truncate(1);
    }

    let strengths: Vec<f64> = match way {
        "add" => vec![0.5, 1.0, 2.0, 4.0],
        "remove" => vec![-1.0],
        _ => vec![0.5, 1.0, 2.0],
    };
    // One direction for all the matrices that write into the layers, from the layer it is clearest in.
    let writers: Vec<&Matrix> = (0..weights.layers).flat_map(|layer| [Family::Attention, Family::Mlp].into_iter().flat_map(move |family| [(layer, family)])).flat_map(|(layer, family)| weights.writers(layer, family)).collect();
    let steps_for = |layer: usize, numbers: &[f32], strength: f64| -> Vec<Step> {
        if way == "add" {
            return vec![Step { what: "direction".into(), body: json!({ "layer": layer, "scale": strength, "direction": packed(numbers) }) }];
        }
        writers.iter().map(|one| Step { what: "project".into(), body: json!({ "name": one.name, "direction": packed(numbers), "value": strength }) }).collect()
    };
    let follow: Vec<&str> = if word.is_empty() { Vec::new() } else { vec![&word] };
    run.at(0.3, "The test questions as they are")?;
    let was: Vec<Said> = questions.iter().map(|one| said(one, &follow)).collect::<Result<_, _>>()?;
    // What the steps do to the questions: the word's lead, and how far the answers move at all.
    let measure_with = |steps: &[Step]| -> Result<(f64, f64), String> {
        let mut tried = Temporary::default();
        for step in steps {
            if step.what == "direction" {
                tried.direction(step.body["layer"].as_u64().unwrap_or(0) as usize, step.body["scale"].as_f64().unwrap_or(0.0), &super::unpacked(step.body["direction"].as_str().unwrap_or("")))?;
            } else {
                tried.change(&step.what, &step.body)?;
            }
        }
        let now: Vec<Said> = questions.iter().map(|one| said(one, &follow)).collect::<Result<_, _>>()?;
        tried.back()?;
        let moved = average(was.iter().zip(&now).map(|(a, b)| apart(a, b)));
        Ok((average(was.iter().zip(&now).map(|(a, b)| b.push() - a.push())), moved))
    };
    let mut tries = Vec::new();
    let count = inside.len() * strengths.len();
    for (at, one) in inside.iter().enumerate() {
        for (n, strength) in strengths.iter().enumerate() {
            run.at(0.35 + 0.35 * (at * strengths.len() + n) as f64 / count as f64, &format!("Layer {}, strength {strength}", one.layer))?;
            let (gain, moved) = measure_with(&steps_for(one.layer, &one.numbers, *strength))?;
            tries.push((one.layer, *strength, gain, moved, *one));
        }
    }
    // With a word to push, the try that pushes it furthest for what else it moves; without one, the middle strength of
    // the clearest layer.
    let best = if word.is_empty() {
        tries.iter().min_by(|a, b| (a.1.abs() - 1.0).abs().total_cmp(&(b.1.abs() - 1.0).abs()))
    } else {
        tries.iter().max_by(|a, b| (a.2 / (1.0 + a.3)).total_cmp(&(b.2 / (1.0 + b.3))))
    }
    .ok_or("There was nothing to try")?;
    let (layer, strength, gain, moved, from) = (best.0, best.1, best.2, best.3, best.4);

    let mut chance = Chance::new(layer as u64 + 31 * more.len() as u64);
    let controls = number(body, "controls", 6.0, 3.0, 64.0) as usize;
    let mut others = Vec::new();
    for at in 0..controls {
        run.at(0.7 + 0.2 * at as f64 / controls as f64, &format!("Control {} of {controls}: a direction of chance", at + 1))?;
        let numbers = chance.direction(from.numbers.len(), size(&from.numbers));
        others.push(measure_with(&steps_for(layer, &numbers, strength))?);
    }
    let steps = steps_for(layer, &from.numbers, strength);
    // A few whole answers, for a person to read.
    let shown: Vec<&String> = questions.iter().take(3).collect();
    let mut examples: Vec<Value> = Vec::new();
    for question in &shown {
        run.at(0.92, "Whole answers without it")?;
        examples.push(json!({ "question": question, "was": measure::answer(question, 80, false)? }));
    }
    {
        let mut tried = Temporary::default();
        for step in &steps {
            if step.what == "direction" {
                tried.direction(layer, strength, &from.numbers)?;
            } else {
                tried.change(&step.what, &step.body)?;
            }
        }
        for (question, example) in shown.iter().zip(&mut examples) {
            run.at(0.96, "Whole answers with it")?;
            example["now"] = json!(measure::answer(question, 80, false)?);
        }
        tried.back()?;
    }
    let (effect, control): (f64, Vec<f64>) = if word.is_empty() { (moved, others.iter().map(|one| one.1).collect()) } else { (gain, others.iter().map(|one| one.0).collect()) };
    let p = by_chance(effect, &control);
    let real = effect > 0.0 && p <= 0.26 && control.iter().all(|one| one.abs() < effect);
    let place = if way == "add" { format!("after layer {layer}, at strength {strength},") } else { format!("in {} matrices, from layer {layer}", writers.len()) };
    let what = if word.is_empty() { "the answers".to_string() } else { format!("\u{201c}{word}\u{201d}") };
    let summary = match real {
        true => format!("The direction {place} moves {what} more than all {controls} directions of chance (luck does that once in {})", controls + 1),
        false => format!("The direction {place} moves {what} no more than chance would explain"),
    };
    Ok(json!({
        "layers": table, "way": way, "word": word, "layer": layer, "strength": strength, "effect": round(effect), "moved": round(moved),
        "tries": tries.iter().map(|one| json!([one.0, one.1, round(one.2), round(one.3)])).collect::<Vec<_>>(),
        "controls": control.iter().map(|one| round(*one)).collect::<Vec<_>>(), "by_chance": round(p), "real": real,
        "examples": examples, "steps": steps, "summary": summary,
    }))
}

// ---- one answer, through the rows of the words

// How often a row that cannot hold what is written into it is corrected.
const ROUNDS: usize = 8;

/// Make questions begin with a word, by the rows of the output matrix alone, while the control questions keep their
/// numbers. A row is multiplied with the last state to give the word's logit, so what must be added to it follows from
/// the states: so much for the question, nothing for the controls.
fn answer_edit(body: &Value, run: &Run) -> Result<Value, String> {
    let wanted = needed(cases(body, "cases"), 1, "question with the word its answer should begin with")?;
    if wanted.iter().any(|one| one.right.is_empty()) {
        return Err("Each question needs the word its answer should begin with".into());
    }
    let controls = needed(texts(body, "controls"), 4, "control questions that must stay as they are")?;
    let again = texts(body, "rewordings");
    let ahead = number(body, "ahead", 2.0, 0.1, 20.0);
    let weights = Weights::read()?;
    offered(&weights.about, "trace")?;
    let output = weights.about["output"].as_str().unwrap_or("").to_string();
    let total = wanted.len() + controls.len();
    let mut read = Vec::new();
    for (at, question) in wanted.iter().map(|one| &one.question).chain(&controls).enumerate() {
        run.at(0.4 * at as f64 / total as f64, &format!("Reading question {} of {total}", at + 1))?;
        let follow: Vec<&str> = wanted.get(at).map(|one| vec![one.right.as_str()]).unwrap_or_default();
        read.push(trace(question, &follow, Some(&[]), true)?);
    }
    if read.iter().any(|one| one.last.is_empty()) {
        return Err("The engine did not give the states the output is made of".into());
    }
    // What is missing for each question: the logit of the likeliest other word, and a little more.
    struct Goal {
        id: u64,
        missing: f64,
    }
    let mut goals = Vec::new();
    for (one, case) in read.iter().zip(&wanted) {
        let right = one.said.follow.first().ok_or_else(|| format!("\u{201c}{}\u{201d} is no word of this model", case.right))?;
        let other = one.said.words.iter().find(|word| word.id != right.id).map_or(right.logit, |word| word.logit);
        goals.push(Goal { id: right.id, missing: (other + ahead - right.logit).max(0.0) });
    }
    if goals.iter().all(|goal| goal.missing == 0.0) {
        return Err(format!("The answers begin with these words already, by {ahead} or more"));
    }
    let states: Vec<&[f32]> = read.iter().map(|one| one.last.as_slice()).collect();
    let mut ids: Vec<u64> = goals.iter().map(|goal| goal.id).collect();
    ids.sort_unstable();
    ids.dedup();
    let products: Vec<Vec<f64>> = states.iter().map(|a| states.iter().map(|b| dot(a, b)).collect()).collect();
    // A little is added to the diagonal, for questions that are alike would ask for enormous numbers otherwise.
    let little = 1e-4 * average((0..states.len()).map(|at| products[at][at]));
    let mut steps = Vec::new();
    let mut sizes = Vec::new();
    for id in &ids {
        let missing: Vec<f64> = (0..states.len()).map(|at| goals.get(at).filter(|goal| goal.id == *id).map_or(0.0, |goal| goal.missing)).collect();
        let row = rows(&output, *id, 1, "now")?;
        // The step holds what is added and not what the row becomes: so two edits of one row can be undone apart.
        let step = |add: &[f64]| {
            let more: Vec<f32> = add.iter().map(|x| *x as f32).collect();
            Step { what: "change".into(), body: json!({ "name": output, "first": id, "count": 1, "op": "add", "values": packed(&more) }) }
        };
        // A row of few bits does not hold what is written into it, and what is lost may be just what a question needed. So
        // the row is written and read back, and what it still lacks for each question is added, until it is near enough.
        let mut add = vec![0f64; row.len()];
        let mut lacks = missing.clone();
        let mut best: Option<(f64, Vec<f64>)> = None;
        for round in 0..ROUNDS {
            run.at(0.4 + 0.02 * round as f64, "What the row can hold")?;
            let mut square = products.clone();
            (0..states.len()).for_each(|at| square[at][at] += little);
            let parts = measure::solve(square, lacks).ok_or("The questions are too much alike to be told apart")?;
            for (state, part) in states.iter().zip(&parts) {
                add.iter_mut().zip(*state).for_each(|(to, x)| *to += part * f64::from(*x));
            }
            let one = step(&add);
            let mut tried = Temporary::default();
            tried.change(&one.what, &one.body)?;
            let held: Vec<f32> = rows(&output, *id, 1, "now")?.iter().zip(&row).map(|(now, was)| now - was).collect();
            tried.back()?;
            lacks = states.iter().zip(&missing).map(|(state, goal)| goal - dot(&held, state)).collect();
            let off = lacks.iter().fold(0f64, |most, one| most.max(one.abs()));
            if best.as_ref().is_none_or(|(least, _)| off < *least) {
                best = Some((off, add.clone()));
            }
            if off < 0.1 * ahead {
                break;
            }
        }
        let add = best.map(|(_, add)| add).unwrap_or(add);
        sizes.push((add.iter().map(|x| x * x).sum::<f64>().sqrt(), size(&row)));
        steps.push(step(&add));
    }

    // The same size of a change that chance picked, for comparison, then the edit itself.
    let measure_with = |steps: &[Step], run_at: f64, line: &str| -> Result<(Vec<Said>, Vec<Said>, Vec<Said>, f64), String> {
        run.at(run_at, line)?;
        let mut tried = Temporary::default();
        let mut gap = 0.0f64;
        for step in steps {
            gap = gap.max(tried.change(&step.what, &step.body)?["largest_gap"].as_f64().unwrap_or(0.0));
        }
        let of = |all: &[String]| all.iter().map(|one| said(one, &[&wanted[0].right])).collect::<Result<Vec<_>, _>>();
        let now = (wanted.iter().map(said_of).collect::<Result<Vec<_>, _>>()?, of(&controls)?, of(&again)?, gap);
        tried.back()?;
        Ok(now)
    };
    let mut chance = Chance::new(ids.iter().sum());
    let random: Vec<Step> = ids
        .iter()
        .zip(&sizes)
        .map(|(id, (long, _))| {
            let row = rows(&output, *id, 1, "now")?;
            Ok(Step { what: "change".into(), body: json!({ "name": output, "first": id, "count": 1, "op": "add", "values": packed(&chance.direction(row.len(), *long)) }) })
        })
        .collect::<Result<_, String>>()?;
    let again_was = again.iter().map(|one| said(one, &[&wanted[0].right])).collect::<Result<Vec<_>, _>>()?;
    let by_luck = measure_with(&random, 0.6, "The same size of a change, picked by chance")?;
    let edited = measure_with(&steps, 0.8, "The edit")?;

    let done = edited.0.iter().filter(|one| one.leads()).count();
    let lucky = by_luck.0.iter().filter(|one| one.leads()).count();
    let control_lines: Vec<Value> = controls
        .iter()
        .zip(read[wanted.len()..].iter().zip(&edited.1))
        .map(|(question, (was, now))| json!({ "question": question, "was": was.said.first(), "now": now.first(), "same": was.said.words.first().map(|word| word.id) == now.words.first().map(|word| word.id), "apart": round(apart(&was.said, now)) }))
        .collect();
    let kept = control_lines.iter().filter(|one| one["same"] == true).count();
    let summary = format!(
        "{done} of {} questions begin with their word (a change of chance: {lucky}). {kept} of {} controls stay",
        wanted.len(),
        controls.len()
    );
    Ok(json!({
        "lines": wanted.iter().zip(read.iter().zip(&edited.0)).map(|(case, (was, now))| json!({ "question": case.question, "right": case.right, "was": was.said.first(), "now": now.first(),
            "p_was": was.said.follow.first().map(|word| word.p), "p_now": now.follow.first().map(|word| word.p), "good": now.leads() })).collect::<Vec<_>>(),
        "controls": control_lines,
        "rewordings": again.iter().zip(again_was.iter().zip(&edited.2)).map(|(question, (was, now))| json!({ "question": question, "was": was.first(), "now": now.first(),
            "p_was": was.follow.first().map(|word| word.p), "p_now": now.follow.first().map(|word| word.p), "good": now.leads() })).collect::<Vec<_>>(),
        "rows": ids.iter().zip(&sizes).map(|(id, (add, was))| json!({ "row": id, "relative_change": round(add / was.max(1e-12)) })).collect::<Vec<_>>(),
        "largest_gap": edited.3, "good": done == wanted.len() && kept == controls.len(), "by_chance": lucky,
        // One matrix is both the words' table and the output in some models: then the word is also read differently.
        "shared": output.starts_with("token_embd"),
        "steps": steps, "summary": summary,
    }))
}

// ---- experts

// How often each expert of each layer is used by texts.
fn used(all: &[String], weights: &Weights, run: &Run, from: f64, to: f64) -> Result<Vec<BTreeMap<usize, u64>>, String> {
    let mut out = vec![BTreeMap::new(); weights.layers];
    for (at, text) in all.iter().enumerate() {
        run.at(from + (to - from) * at as f64 / all.len() as f64, &format!("Which experts text {} of {} uses", at + 1, all.len()))?;
        for layer in trace(text, &[], None, false)?.layers {
            for (expert, times) in layer.experts {
                if let Some(counts) = out.get_mut(layer.layer) {
                    *counts.entry(expert).or_insert(0) += times;
                }
            }
        }
    }
    Ok(out)
}

fn with_experts(weights: &Weights) -> Result<Vec<usize>, String> {
    let all: Vec<usize> = (0..weights.layers).filter(|layer| weights.experts(*layer).is_some()).collect();
    if all.is_empty() {
        return Err("This model has no experts: every word goes through all of its weights".into());
    }
    Ok(all)
}

/// The experts that some texts use and others do not.
fn experts(body: &Value, run: &Run) -> Result<Value, String> {
    let more = needed(texts(body, "more"), 1, "text")?;
    let less = texts(body, "less");
    let weights = Weights::read()?;
    let layers = with_experts(&weights)?;
    let half = if less.is_empty() { 1.0 } else { more.len() as f64 / (more.len() + less.len()) as f64 };
    let (a, b) = (used(&more, &weights, run, 0.0, half)?, used(&less, &weights, run, half, 1.0)?);
    let mut stand_out = Vec::new();
    let mut table = Vec::new();
    for layer in layers {
        let sum = |all: &BTreeMap<usize, u64>| all.values().sum::<u64>().max(1) as f64;
        let (all_a, all_b) = (sum(&a[layer]), sum(&b[layer]));
        let matrix = weights.experts(layer).expect("a layer with experts");
        for (expert, times) in &a[layer] {
            let share = *times as f64 / all_a;
            let other = b[layer].get(expert).copied().unwrap_or(0) as f64 / all_b;
            stand_out.push((share - other, layer, *expert, *times, b[layer].get(expert).copied().unwrap_or(0)));
        }
        let mut order: Vec<_> = a[layer].iter().map(|(expert, times)| (*times, *expert)).collect();
        order.sort_by(|x, y| y.cmp(x));
        table.push(json!({ "layer": layer, "of": matrix.mats, "used": a[layer].len(), "used_by_others": b[layer].len(),
            "most": order.iter().take(8).map(|(times, expert)| json!([expert, times])).collect::<Vec<_>>() }));
    }
    stand_out.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    stand_out.truncate(40);
    let first = stand_out.first().map(|one| format!("Expert {} of layer {}", one.2, one.1)).unwrap_or_default();
    let summary = if less.is_empty() { format!("{first} is used most") } else { format!("{first} stands out most between the two groups") };
    Ok(json!({ "layers": table, "compared": !less.is_empty(), "stand_out": stand_out.iter().map(|one| json!({ "layer": one.1, "expert": one.2, "times": one.3, "others": one.4, "share": round(one.0) })).collect::<Vec<_>>(),
        "of": weights.about["engine"].as_str().filter(|name| *name == "strata").map(|_| "the last word of each text"), "summary": summary }))
}

// Rows of experts as steps that turn them off, neighbours together.
fn off(matrix: &Matrix, mut experts: Vec<usize>) -> Vec<Step> {
    experts.sort_unstable();
    let each = matrix.rows / matrix.mats;
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for one in experts {
        match runs.last_mut() {
            Some((first, count)) if *first + *count == one => *count += 1,
            _ => runs.push((one, 1)),
        }
    }
    runs.into_iter()
        .map(|(first, count)| Step { what: "change".into(), body: json!({ "name": matrix.name, "first": first as u64 * each, "count": count as u64 * each, "op": "multiply", "value": 0 }) })
        .collect()
}

/// Turn off the experts that a set of texts does not use, and see what that costs next to experts picked by chance.
fn prune(body: &Value, run: &Run) -> Result<Value, String> {
    let all = needed(texts(body, "questions"), 4, "questions of the kind the model is to be kept for")?;
    let share = number(body, "share", 25.0, 1.0, 90.0) / 100.0;
    let weights = Weights::read()?;
    let mut layers = with_experts(&weights)?;
    let from = number(body, "from", 0.0, 0.0, weights.layers as f64) as usize;
    let to = number(body, "to", weights.layers as f64, 0.0, weights.layers as f64) as usize;
    layers.retain(|layer| (from..=to).contains(layer));
    if layers.is_empty() {
        return Err("No layer of that range has experts".into());
    }
    // The experts are chosen by some of the questions and tested by the others.
    let (test, choose): (Vec<String>, Vec<String>) = all.iter().cloned().enumerate().partition_map_by(|(at, one)| held_back(one) || *at == 0);
    let counts = used(&choose, &weights, run, 0.0, 0.4)?;
    let mut chance = Chance::new(all.len() as u64);
    let (mut least, mut random) = (Vec::new(), Vec::new());
    let mut table = Vec::new();
    for layer in &layers {
        let matrix = weights.experts(*layer).expect("a layer with experts");
        let mats = matrix.mats as usize;
        let number = ((mats as f64 * share) as usize).clamp(1, mats - 1);
        // Among experts that are used equally often, chance picks.
        let mut order: Vec<(u64, u64, usize)> = (0..mats).map(|expert| (counts[*layer].get(&expert).copied().unwrap_or(0), chance.next(), expert)).collect();
        order.sort_unstable();
        let gone: Vec<usize> = order.iter().take(number).map(|one| one.2).collect();
        table.push(json!({ "layer": layer, "of": mats, "off": number, "of_those_used": order.iter().take(number).filter(|one| one.0 > 0).count() }));
        least.extend(off(matrix, gone));
        let mut any: Vec<(u64, usize)> = (0..mats).map(|expert| (chance.next(), expert)).collect();
        any.sort_unstable();
        random.extend(off(matrix, any.into_iter().take(number).map(|one| one.1).collect()));
    }
    run.at(0.4, "The test questions as they are")?;
    let was: Vec<Said> = test.iter().map(|one| said(one, &[])).collect::<Result<_, _>>()?;
    let cost = |steps: &[Step], begun: f64, line: &str| -> Result<(f64, usize), String> {
        let mut tried = Temporary::default();
        for (at, step) in steps.iter().enumerate() {
            run.at(begun + 0.25 * at as f64 / steps.len() as f64, &format!("{line}: {} of {} pieces", at + 1, steps.len()))?;
            tried.change(&step.what, &step.body)?;
        }
        let now: Vec<Said> = test.iter().map(|one| said(one, &[])).collect::<Result<_, _>>()?;
        tried.back()?;
        let same = was.iter().zip(&now).filter(|(a, b)| a.words.first().map(|word| word.id) == b.words.first().map(|word| word.id)).count();
        Ok((average(was.iter().zip(&now).map(|(a, b)| apart(a, b))), same))
    };
    let (moved, same) = cost(&least, 0.45, "Turning the least used experts off")?;
    let (moved_random, same_random) = cost(&random, 0.7, "Control: as many experts of chance")?;
    let better = moved < moved_random;
    let summary = format!(
        "With {} percent of the experts off, {same} of {} test answers begin as before (experts of chance: {same_random}){}",
        round(share * 100.0),
        test.len(),
        if better { "" } else { ". The choice is no better than chance" }
    );
    Ok(json!({ "layers": table, "tested": test.len(), "moved": round(moved), "same": same, "moved_by_chance": round(moved_random), "same_by_chance": same_random,
        "better": better, "steps": least, "summary": summary }))
}

// Two lists by a question about each entry with its place.
trait PartitionMap: Iterator<Item = (usize, String)> + Sized {
    fn partition_map_by(self, first: impl Fn(&(usize, String)) -> bool) -> (Vec<String>, Vec<String>) {
        let (mut yes, mut no) = (Vec::new(), Vec::new());
        for one in self {
            if first(&one) { yes.push(one.1) } else { no.push(one.1) }
        }
        (yes, no)
    }
}
impl<I: Iterator<Item = (usize, String)>> PartitionMap for I {}

// ---- numbers that stand out

fn outliers(body: &Value, run: &Run) -> Result<Value, String> {
    let times = number(body, "times", 20.0, 2.0, 1e6);
    let weights = Weights::read()?;
    let mut found = Vec::new();
    // By kind of matrix: how large its numbers are in each layer.
    let mut kinds: BTreeMap<String, Vec<(usize, f64)>> = BTreeMap::new();
    let all: Vec<&Matrix> = weights.all.iter().filter(|one| one.rows * one.cols >= 256).collect();
    for (at, one) in all.iter().enumerate() {
        run.at(0.8 * at as f64 / all.len() as f64, &one.name)?;
        let told = ask("/look", &json!({ "name": one.name, "width": 1, "height": 1, "of": "now" }))?;
        let of = |key: &str| told[key].as_f64().unwrap_or(0.0);
        let (rms, most) = (of("rms"), of("min").abs().max(of("max").abs()));
        let zeros = of("zeros");
        found.push((if rms > 0.0 { most / rms } else { 0.0 }, at, rms, most, zeros));
        if one.name.starts_with("blk.") {
            let kind = one.name.splitn(3, '.').nth(2).unwrap_or("").to_string();
            kinds.entry(kind).or_default().push((at, rms));
        }
    }
    // A layer whose matrix is much larger or smaller than the same matrix of the other layers.
    let mut odd = Vec::new();
    for (kind, list) in &kinds {
        if list.len() < 5 {
            continue;
        }
        let mut sizes: Vec<f64> = list.iter().map(|one| one.1).collect();
        sizes.sort_by(f64::total_cmp);
        let middle = sizes[sizes.len() / 2];
        for (at, rms) in list {
            if middle > 0.0 && (*rms > 3.0 * middle || *rms < middle / 3.0) {
                odd.push(json!({ "name": all[*at].name, "kind": kind, "rms": rms, "usual": middle, "times": round(rms / middle) }));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut lines = Vec::new();
    let most: Vec<_> = found.iter().filter(|one| one.0 >= times).take(40).collect();
    for (n, (ratio, at, rms, biggest, zeros)) in most.iter().enumerate() {
        let one = all[*at];
        run.at(0.8 + 0.2 * n as f64 / most.len() as f64, &format!("Where they are in {}", one.name))?;
        let told = ask("/search", &json!({ "name": one.name, "where": [{ "is": "abs_greater", "a": rms * times }], "limit": 12 }))?;
        lines.push(json!({ "name": one.name, "times": round(*ratio), "largest": biggest, "rms": rms, "zeros": zeros, "count": told["total"], "hits": told["hits"] }));
        run.so_far(json!({ "lines": lines, "odd": odd, "times": times }));
    }
    let summary = format!("{} of {} matrices hold numbers {times} times their usual size or more", found.iter().filter(|one| one.0 >= times).count(), all.len());
    Ok(json!({ "lines": lines, "odd": odd, "times": times, "looked": all.len(), "summary": summary }))
}

// ---- states

/// Texts as points, for each layer: near one another when their states are alike.
fn state_map(body: &Value, run: &Run) -> Result<Value, String> {
    let all = needed(texts(body, "texts"), 3, "texts")?;
    if all.len() > 200 {
        return Err("A map takes 200 texts at most".into());
    }
    let mut read = Vec::new();
    for (at, text) in all.iter().enumerate() {
        run.at(0.95 * at as f64 / all.len() as f64, &format!("Reading text {} of {}", at + 1, all.len()))?;
        read.push(trace(text, &[], None, true)?);
    }
    run.at(0.95, "Drawing the map")?;
    let layers: Vec<Value> = (0..read[0].layers.len())
        .map(|at| {
            let states: Vec<&[f32]> = read.iter().map(|one| one.layers[at].state.as_slice()).collect();
            let middle = mean(&states);
            let moved: Vec<Vec<f32>> = states.iter().map(|one| one.iter().zip(&middle).map(|(x, m)| x - m).collect()).collect();
            let products: Vec<Vec<f64>> = moved.iter().map(|a| moved.iter().map(|b| dot(a, b)).collect()).collect();
            let (points, kept) = flat(&products);
            // The nearest text of each, by the whole state and not by the map.
            let nearest: Vec<Value> = (0..states.len())
                .map(|one| {
                    let best = (0..states.len()).filter(|other| *other != one).map(|other| (alike(&moved[one], &moved[other]), other)).max_by(|a, b| a.0.total_cmp(&b.0));
                    best.map_or(Value::Null, |(how, other)| json!([other, round(how)]))
                })
                .collect();
            json!({ "layer": read[0].layers[at].layer, "points": points, "shown": round(kept), "nearest": nearest })
        })
        .collect();
    Ok(json!({ "texts": all, "layers": layers, "summary": format!("{} texts over {} layers", all.len(), read[0].layers.len()) }))
}

// The two directions in which points differ most, from their products with one another: the places of the points, and
// how much of all their differences the two show.
fn flat(products: &[Vec<f64>]) -> (Vec<[f64; 2]>, f64) {
    let n = products.len();
    let all: f64 = (0..n).map(|at| products[at][at]).sum();
    let mut left = products.to_vec();
    let mut out = vec![[0.0; 2]; n];
    let mut kept = 0.0;
    for axis in 0..2 {
        let mut way: Vec<f64> = (0..n).map(|at| 1.0 + ((at * 7 + axis * 3) % 5) as f64).collect();
        let mut value = 0.0;
        for _ in 0..300 {
            let next: Vec<f64> = left.iter().map(|row| row.iter().zip(&way).map(|(a, b)| a * b).sum()).collect();
            value = next.iter().map(|x| x * x).sum::<f64>().sqrt();
            if value <= 1e-12 * all.max(1e-300) {
                value = 0.0;
                break;
            }
            way = next.iter().map(|x| x / value).collect();
        }
        if value == 0.0 {
            break;
        }
        for at in 0..n {
            out[at][axis] = round(way[at] * value.sqrt());
            for other in 0..n {
                left[at][other] -= value * way[at] * way[other];
            }
        }
        kept += value;
    }
    (out, if all > 0.0 { (kept / all).min(1.0) } else { 0.0 })
}

/// Two texts, or one text before and after the changes, layer by layer.
fn compare_traces(body: &Value, run: &Run) -> Result<Value, String> {
    let one = body["one"].as_str().unwrap_or("").trim().to_string();
    let with_file = body["file"] == true;
    let other = if with_file { one.clone() } else { body["other"].as_str().unwrap_or("").trim().to_string() };
    if one.is_empty() || other.is_empty() {
        return Err(if with_file { "This needs a text" } else { "This needs two texts" }.into());
    }
    if with_file && changed().rows == 0 && changed().directions == 0 {
        return Err("Nothing is changed in the model, so both would be the same".into());
    }
    run.at(0.0, "Reading the first")?;
    let a = trace(&one, &[], None, true)?;
    run.at(0.5, "Reading the second")?;
    let b = {
        let _file = if with_file { Some(Original::show()?) } else { None };
        trace(&other, &[], None, true)?
    };
    let lines: Vec<Value> = a
        .layers
        .iter()
        .zip(&b.layers)
        .map(|(x, y)| {
            let shared = x.experts.iter().filter(|(expert, _)| y.experts.iter().any(|(also, _)| also == expert)).count();
            json!({ "layer": x.layer, "alike": round(alike(&x.state, &y.state)), "sizes": [round(x.size), round(y.size)], "said": [x.said.first(), y.said.first()],
                "apart": round(apart(&x.said, &y.said)), "experts": if x.experts.is_empty() { Value::Null } else { json!([shared, x.experts.len(), y.experts.len()]) } })
        })
        .collect();
    let parting = a.layers.iter().zip(&b.layers).find(|(x, y)| x.said.words.first().map(|word| word.id) != y.said.words.first().map(|word| word.id)).map(|(x, _)| x.layer);
    let summary = match parting {
        Some(layer) => format!("They would say different words from layer {layer} on, and end {} apart", round(apart(&a.said, &b.said))),
        None => "Both would say the same word after every layer".to_string(),
    };
    Ok(json!({ "lines": lines, "answers": [a.said.first(), b.said.first()], "apart": round(apart(&a.said, &b.said)), "parting": parting, "with_file": with_file, "summary": summary }))
}

/// The verdict on two runs over the same tasks: who won how often, and how rarely chance would do it.
pub fn duel(before: &[bool], after: &[bool]) -> (u64, u64, f64) {
    let lost = before.iter().zip(after).filter(|(was, is)| **was && !**is).count() as u64;
    let won = before.iter().zip(after).filter(|(was, is)| !**was && **is).count() as u64;
    (lost, won, mcnemar(lost, won))
}

// ---- edits that are made up from a few numbers

/// The steps of a ready-made edit. Nothing is changed here: the page shows them, and runs them when the user says so.
pub fn preset(asked: &Value) -> Result<Value, String> {
    let weights = Weights::read()?;
    let kind = asked["kind"].as_str().unwrap_or("");
    let last = weights.layers.saturating_sub(1) as f64;
    let from = number(asked, "from", 0.0, 0.0, last) as usize;
    let to = number(asked, "to", from as f64, from as f64, last) as usize;
    let value = number(asked, "value", 1.0, -100.0, 100.0);
    let families: &[Family] = match asked["part"].as_str().unwrap_or("both") {
        "attention" => &[Family::Attention],
        "mlp" => &[Family::Mlp],
        _ => &[Family::Attention, Family::Mlp],
    };
    let writers = || (from..=to).flat_map(|layer| families.iter().flat_map(move |family| [(layer, *family)])).flat_map(|(layer, family)| weights.writers(layer, family));
    let step = |body: Value| Step { what: "change".into(), body };
    let steps: Vec<Step> = match kind {
        // What the layers add to the state, times a number: 0 turns them off.
        "layers" => writers().map(|one| step(json!({ "name": one.name, "op": "multiply", "value": value }))).collect(),
        "noise" => writers().map(|one| step(json!({ "name": one.name, "op": "noise", "value": value, "seed": asked["seed"].as_u64().unwrap_or(1) }))).collect(),
        // The logits times a number: surer of its words above 1, less sure below.
        "surer" => vec![step(json!({ "name": weights.about["output"], "op": "multiply", "value": value.max(0.01) }))],
        // The row of a word, so that it is found less or more likely wherever it could come next.
        "word" => {
            let word = asked["word"].as_str().unwrap_or("").trim().to_string();
            if word.is_empty() {
                return Err("This needs a word".into());
            }
            let told = said("Hello", &[&word])?;
            let id = told.follow.first().ok_or_else(|| format!("\u{201c}{word}\u{201d} is no word of this model"))?.id;
            vec![step(json!({ "name": weights.about["output"], "first": id, "count": 1, "op": "multiply", "value": value }))]
        }
        _ => return Err(format!("There is no ready-made edit named {kind}")),
    };
    if steps.is_empty() {
        return Err("This model has no such matrices in those layers".into());
    }
    Ok(json!({ "steps": steps, "words": steps.iter().map(super::edits::words).collect::<Vec<_>>() }))
}

#[cfg(test)]
mod tests {
    use super::super::{self as live, jobs, played, record};
    use super::*;

    // Run an experiment to its end. Whatever it did, the model is as it was before.
    fn done(kind: &str, body: Value) -> Result<Value, String> {
        let before = (live::changed(), record::words());
        jobs::start(kind, body)?;
        jobs::wait();
        let told = jobs::value(None);
        if kind != "steps" {
            assert_eq!((live::changed(), record::words()), before, "{kind} left something behind");
        }
        match told["problem"].as_str() {
            Some(problem) => Err(problem.to_string()),
            None => Ok(told["result"].clone()),
        }
    }

    fn change_a_row(factor: f64) {
        live::change("change", &json!({ "name": "output.weight", "first": 2, "count": 1, "op": "multiply", "value": factor })).unwrap();
    }

    #[test]
    fn answers_are_compared_with_the_model_of_the_file() {
        let (_data, _play) = (crate::config::test_turn(), played::play());
        let told = done("answers", json!({ "questions": "Who?\n\nWhat is it?" })).unwrap();
        assert_eq!(told["compared"], false);
        assert_eq!(told["answers"].as_array().unwrap().len(), 2);
        // Word 2 is far ahead now, so every answer is that word.
        live::change("change", &json!({ "name": "output.weight", "op": "set", "value": 0 })).unwrap();
        let told = done("answers", json!({ "questions": ["Who?"] })).unwrap();
        assert_eq!(told["compared"], true);
        assert_eq!(told["answers"][0]["now"], "aaa");
        assert!(done("answers", json!({ "questions": [] })).is_err());
    }

    #[test]
    fn steps_that_fail_are_taken_back() {
        let (_data, _play) = (crate::config::test_turn(), played::play());
        change_a_row(2.0);
        let before = live::rows("output.weight", 0, 16, "now").unwrap();
        let good = json!({ "what": "change", "body": { "name": "output.weight", "op": "add", "value": 1 } });
        let direction = json!({ "what": "direction", "body": { "layer": 1, "scale": 1, "direction": packed(&[1.0; played::WIDTH]) } });
        let problem = done("steps", json!({ "steps": [good, direction, { "what": "change", "body": { "name": "x", "op": "add", "value": 1 } }] })).unwrap_err();
        assert_eq!(problem, "there is no x. The steps before it were taken back");
        assert_eq!(live::rows("output.weight", 0, 16, "now").unwrap(), before);
        assert_eq!(record::words().len(), 1);
        assert!(done("steps", json!({ "steps": [{ "what": "aside", "body": {} }] })).is_err());
        done("steps", json!({ "steps": [good, direction] })).unwrap();
        assert_eq!(record::words().len(), 3);
        assert_eq!(live::changed().directions, 1);
    }

    #[test]
    fn a_test_of_an_edit_tells_what_it_did() {
        let (_data, _play) = (crate::config::test_turn(), played::play());
        let first = |question: &str| said(question, &[]).unwrap().first().to_string();
        let cases = |right: &str| {
            let mut all: Vec<Value> = (0..12).map(|n| json!({ "question": format!("Is it {n}?"), "right": right, "kind": "change" })).collect();
            all.extend((0..6).map(|n| json!({ "question": format!("other {n}"), "kind": "general" })));
            json!({ "cases": all })
        };
        assert!(done("validate", cases("c")).unwrap_err().contains("Nothing is changed"));
        // A row that points along the state of the questions puts its word first everywhere, so the others change too.
        let state = trace("Is it 1?", &[], Some(&[]), true).unwrap().last;
        let row: Vec<f32> = state.iter().map(|x| x * 3.0).collect();
        live::change("write", &json!({ "name": "output.weight", "first": 2, "count": 1, "values": packed(&row) })).unwrap();
        assert_eq!(first("Is it 1?"), "c");
        let told = done("validate", cases("c")).unwrap();
        assert_eq!(told["verdicts"][0]["good"], 12, "{told}");
        assert_eq!(told["verdicts"][0]["passed"], true);
        assert_eq!(told["passed"], told["verdicts"][1]["passed"]);
        assert_eq!(told["complete"], false);
        assert_eq!(told["lines"].as_array().unwrap().len(), 18);
    }

    #[test]
    fn a_pulse_finds_a_place_and_takes_everything_back() {
        let (_data, play) = (crate::config::test_turn(), played::play());
        let told = done("pulse", json!({ "cases": [{ "question": "Who?", "right": "b", "wrong": "c" }], "side": "What?", "strength": 20, "controls": 5 })).unwrap();
        assert_eq!(told["scan"].as_array().unwrap().len(), 2 * played::LAYERS);
        assert_eq!(told["controls"].as_array().unwrap().len(), 5);
        assert_eq!(told["side"].as_array().unwrap().len(), 1);
        // The change that is offered pushes the right word ahead.
        let push = || said("Who?", &["b", "c"]).unwrap().push();
        let was = push();
        done("steps", json!({ "steps": told["steps"] })).unwrap();
        assert!(push() > was);
        drop(play);
    }

    #[test]
    fn a_piece_is_halved_by_experts_and_then_by_columns() {
        let whole = Part { name: "blk.3.ffn_down_exps.weight".into(), layer: 3, first: 0, count: 3 * 8, each: 8, from: 0, to: 64 };
        let [a, b] = whole.halves().unwrap();
        assert_eq!((a.first, a.count, b.first, b.count), (0, 8, 8, 16));
        let [c, d] = a.halves().unwrap();
        assert_eq!((c.from, c.to, d.from, d.to), (0, 32, 32, 64));
        assert!(c.halves().unwrap()[0].halves().is_none());
        assert_eq!(b.words(), "blk.3.ffn_down_exps.weight, experts 1 to 2, columns 0 to 63");
        assert_eq!(d.words(), "blk.3.ffn_down_exps.weight, columns 32 to 63");
    }

    #[test]
    fn a_direction_is_set_against_directions_of_chance() {
        let (_data, _play) = (crate::config::test_turn(), played::play());
        let body = |way: &str| json!({ "more": ["aaaa", "aaaaaa", "aaaaa"], "less": ["bbbb", "bbbbbb", "bbbbb"], "word": "d", "questions": ["w", "x", "y", "z"], "way": way });
        let told = done("direction", body("add")).unwrap();
        assert_eq!(told["layers"].as_array().unwrap().len(), played::LAYERS);
        assert_eq!(told["controls"].as_array().unwrap().len(), 6);
        assert_eq!(told["steps"][0]["what"], "direction");
        assert_eq!(told["examples"].as_array().unwrap().len(), 3);
        // Taken out of the weights, no matrix writes along it any more.
        let told = done("direction", body("remove")).unwrap();
        assert_eq!(told["steps"].as_array().unwrap().len(), 3 * played::LAYERS);
        let numbers = live::unpacked(told["steps"][0]["body"]["direction"].as_str().unwrap());
        done("steps", json!({ "steps": told["steps"] })).unwrap();
        let matrix = live::rows("blk.2.ffn_down.weight", 0, played::WIDTH as u64, "now").unwrap();
        for col in 0..played::WIDTH {
            let along: f64 = (0..played::WIDTH).map(|row| f64::from(numbers[row]) * f64::from(matrix[row * played::WIDTH + col])).sum();
            assert!(along.abs() < 1e-4 * size(&numbers).max(1.0), "{along}");
        }
        assert!(done("direction", json!({ "more": ["a", "b"], "less": ["c", "d"], "word": "d", "questions": ["x"] })).unwrap_err().contains("at least 4"));
    }

    #[test]
    fn one_answer_is_changed_and_the_controls_stay() {
        let (_data, _play) = (crate::config::test_turn(), played::play());
        let was = said("Who?", &[]).unwrap();
        let word = was.words[4].text.clone();
        let controls = ["xy", "a long control", "what now", "zz top"];
        let told = done("answer_edit", json!({ "cases": [{ "question": "Who?", "right": word }], "controls": controls, "rewordings": ["Who"], "ahead": 1 })).unwrap();
        assert_eq!(told["lines"][0]["now"], word.as_str(), "{told}");
        assert_eq!(told["lines"][0]["good"], true);
        for one in told["controls"].as_array().unwrap() {
            assert_eq!(one["same"], true, "{one}");
            assert!(one["apart"].as_f64().unwrap() < 0.01, "{one}");
        }
        done("steps", json!({ "steps": told["steps"] })).unwrap();
        let now = said("Who?", &[&word]).unwrap();
        assert!(now.leads());
        assert!((now.push() - 1.0).abs() < 0.05, "{}", now.push());
        assert_eq!(live::changed().rows, 1);
        assert!(done("answer_edit", json!({ "cases": [{ "question": "Who?", "right": word }], "controls": controls, "ahead": 0.5 })).unwrap_err().contains("already"));
    }

    #[test]
    fn a_row_that_cannot_hold_the_edit_is_corrected() {
        // Written once, the word would be 2.2 and 2.4 ahead in place of 1.
        let (_data, play) = (crate::config::test_turn(), played::play());
        let word = said("Who?", &[]).unwrap().words[4].text.clone();
        for grain in [0.5f32, 0.7] {
            play.model.lock().unwrap().grain = grain;
            let told = done("answer_edit", json!({ "cases": [{ "question": "Who?", "right": word }], "controls": ["xy", "a long control", "what now", "zz top"], "ahead": 1 })).unwrap();
            done("steps", json!({ "steps": told["steps"] })).unwrap();
            let push = said("Who?", &[&word]).unwrap().push();
            assert!((push - 1.0).abs() < 0.4, "{grain}: {push} and not 1");
            live::change("undo", &json!({})).unwrap();
        }
    }

    #[test]
    fn experts_are_counted_and_turned_off() {
        let (_data, _play) = (crate::config::test_turn(), played::play());
        // The second expert goes by the length of the text.
        let told = done("experts", json!({ "more": ["aaaa", "bbbbbbbb"], "less": ["a", "ccccc"] })).unwrap();
        assert_eq!(told["layers"][0]["of"], played::EXPERTS);
        assert_eq!((told["stand_out"][0]["layer"].clone(), told["stand_out"][0]["expert"].clone()), (json!(0), json!(4)));
        let told = done("prune", json!({ "questions": ["aaaa", "bbbb", "cccc", "dddd", "eeee", "ffff", "gggg", "hhhh"], "share": 50 })).unwrap();
        // Questions of one length use two experts, so nothing they need is among the four of eight that go.
        assert_eq!(told["moved"], 0.0, "{told}");
        assert_eq!(told["same"], told["tested"]);
        assert_eq!(told["layers"][0]["of_those_used"], 0);
        let steps = off(&Matrix { name: "x".into(), layer: 0, family: None, rows: 64, cols: 8, mats: 8 }, vec![5, 1, 2]);
        assert_eq!(steps.iter().map(|one| (one.body["first"].as_u64().unwrap(), one.body["count"].as_u64().unwrap())).collect::<Vec<_>>(), [(8, 16), (40, 8)]);
    }

    #[test]
    fn numbers_that_stand_out_are_found() {
        let (_data, _play) = (crate::config::test_turn(), played::play());
        live::change("change", &json!({ "name": "blk.1.ffn_down_exps.weight", "first": 9, "count": 1, "from_col": 3, "to_col": 4, "op": "set", "value": 40 })).unwrap();
        let told = done("outliers", json!({ "times": 10 })).unwrap();
        assert_eq!(told["lines"].as_array().unwrap().len(), 1, "{told}");
        assert_eq!(told["lines"][0]["hits"][0]["row"], 9);
        assert_eq!(told["lines"][0]["hits"][0]["col"], 3);
    }

    #[test]
    fn texts_are_put_on_a_map() {
        let (_data, _play) = (crate::config::test_turn(), played::play());
        let told = done("state_map", json!({ "texts": ["aaaa", "aaaaa", "zz", "zzz"] })).unwrap();
        assert_eq!(told["layers"].as_array().unwrap().len(), played::LAYERS);
        assert_eq!(told["layers"][0]["points"].as_array().unwrap().len(), 4);
        // Points on a line keep their distances, and one axis shows all of it.
        let line = [0.0f64, 1.0, 5.0];
        let middle = 2.0;
        let products: Vec<Vec<f64>> = line.iter().map(|a| line.iter().map(|b| (a - middle) * (b - middle)).collect()).collect();
        let (points, kept) = flat(&products);
        assert!((kept - 1.0).abs() < 1e-9);
        assert!(((points[0][0] - points[2][0]).abs() - 5.0).abs() < 1e-3, "{points:?}");
        assert!(done("state_map", json!({ "texts": ["a", "b"] })).is_err());
    }

    #[test]
    fn two_traces_are_laid_side_by_side() {
        let (_data, _play) = (crate::config::test_turn(), played::play());
        let told = done("compare_traces", json!({ "one": "Who?", "other": "Who?" })).unwrap();
        assert_eq!(told["apart"], 0.0);
        assert_eq!(told["parting"], Value::Null);
        assert!(told["lines"].as_array().unwrap().iter().all(|one| one["alike"] == 1.0));
        assert!(done("compare_traces", json!({ "one": "Who?", "file": true })).is_err());
        live::change("change", &json!({ "name": "blk.2.ffn_down.weight", "op": "multiply", "value": -1 })).unwrap();
        let told = done("compare_traces", json!({ "one": "Who?", "file": true })).unwrap();
        // The change is in layer 2, so nothing differs before it.
        let alikes: Vec<f64> = told["lines"].as_array().unwrap().iter().map(|one| one["alike"].as_f64().unwrap()).collect();
        assert!(alikes[1] == 1.0 && alikes[2] < 1.0, "{alikes:?}");
    }

    #[test]
    fn ready_made_edits_are_steps() {
        let _play = played::play();
        let told = live::call(&json!({ "op": "preset", "body": { "kind": "layers", "from": 1, "to": 2, "part": "mlp", "value": 0 } })).unwrap();
        assert_eq!(told["steps"].as_array().unwrap().len(), 4);
        assert_eq!(told["words"][0], "blk.1.ffn_down.weight: times 0");
        let word = preset(&json!({ "kind": "word", "word": "c", "value": 0 })).unwrap();
        assert_eq!(word["steps"][0]["body"]["first"], 2);
        assert!(preset(&json!({ "kind": "word" })).is_err());
        assert!(preset(&json!({ "kind": "melt" })).is_err());
        // Nothing was changed by asking.
        assert_eq!(live::get("").unwrap()["changed_rows"], 0);
    }
}
