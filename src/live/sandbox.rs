//! The model works on itself: it reads how its layers did, proposes a change of its weights with a forecast, and plain
//! code decides what came of it. Nothing the model says about itself counts, only its answers to tasks with one right
//! answer each, which code makes up and code checks.
//!
//! The tasks are first made as hard as the model needs them: with nearly all right or nearly all wrong, no change could
//! show. Then there are three sets with different tasks: the work set, by which a change is chosen; the check set, which
//! a change must pass to stay; and the sealed set, which is opened once, at the end, for the verdict. A change is kept
//! only if it beats the same change at layers of chance as well.

use serde::Deserialize;
use serde_json::{json, Value};

use super::edits::Step;
use super::jobs::{Run, Temporary};
use super::measure::{self, answer_to, holm, Chance};
use super::trials::{duel, Family, Weights};

pub const TASKS: &[(&str, &str)] = &[
    ("sums", "Sums of several numbers"),
    ("letters", "How often a letter is in a word"),
    ("order", "Numbers in order"),
    ("days", "Days of the week"),
    ("follow", "Following steps"),
];

/// One question with the one answer that is right.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub question: String,
    pub answer: String,
}

/// Make up a task. `level` from 1 on: the higher, the harder.
pub fn task(kind: &str, level: usize, chance: &mut Chance) -> Task {
    let only = "Answer with the result only.";
    match kind {
        "letters" => {
            let letters = b"abcdeilmnorst";
            let word: String = (0..4 + 3 * level).map(|_| char::from(letters[chance.below(letters.len())])).collect();
            let at = chance.below(word.len());
            let letter = &word[at..=at];
            Task { question: format!("How many times is the letter \"{letter}\" in \"{word}\"? Answer with the number only."), answer: word.matches(letter).count().to_string() }
        }
        "order" => {
            let mut numbers: Vec<usize> = Vec::new();
            while numbers.len() < 3 + 2 * level {
                let one = 10 + chance.below(if level > 2 { 990 } else { 90 });
                if !numbers.contains(&one) {
                    numbers.push(one);
                }
            }
            let words = |all: &[usize]| all.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
            let question = format!("Sort these numbers from the smallest to the largest: {}. Answer with the numbers only, with commas between them.", words(&numbers));
            numbers.sort_unstable();
            Task { question, answer: words(&numbers) }
        }
        "days" => {
            const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
            let from = chance.below(7);
            let days = 2 + chance.below(6 * level * level + 5);
            Task { question: format!("Today is {}. Which day of the week is it in {days} days? Answer with the day only.", DAYS[from]), answer: DAYS[(from + days) % 7].into() }
        }
        "follow" => {
            let mut value = 1 + chance.below(20) as i64;
            let mut words = format!("Start with {value}.");
            for _ in 0..1 + 2 * level {
                let by = 2 + chance.below(8) as i64;
                match chance.below(3) {
                    0 => {
                        value += by;
                        words += &format!(" Add {by}.");
                    }
                    1 => {
                        value -= by;
                        words += &format!(" Take away {by}.");
                    }
                    // Doubling keeps the numbers from running away.
                    _ => {
                        value *= 2;
                        words += " Double it.";
                    }
                }
            }
            Task { question: format!("{words} {only}"), answer: value.to_string() }
        }
        _ => {
            let most = [9, 40, 99, 499, 999][level.clamp(1, 5) - 1];
            let numbers: Vec<usize> = (0..2 + level).map(|_| 1 + chance.below(most)).collect();
            let words = numbers.iter().map(usize::to_string).collect::<Vec<_>>().join(" + ");
            Task { question: format!("What is {words}? {only}"), answer: numbers.iter().sum::<usize>().to_string() }
        }
    }
}

/// Whether an answer is the right one: the same words, or for a number the last one that was written.
pub fn right(task: &Task, said: &str) -> bool {
    let plain = |text: &str| text.to_lowercase().chars().filter(|one| one.is_alphanumeric() || matches!(one, ',' | '-')).collect::<String>();
    let said = said.trim().trim_end_matches('.');
    if task.answer.parse::<i64>().is_err() {
        return plain(said) == plain(&task.answer);
    }
    // "17 + 4 = 21" is right as well. A sign belongs to a number only when no other number is before it.
    let mut last = String::new();
    let mut now = String::new();
    for one in said.chars().chain([' ']) {
        if one.is_ascii_digit() || (one == '-' && now.is_empty()) {
            now.push(one);
        } else if one != ',' && !now.is_empty() {
            if now != "-" {
                last = std::mem::take(&mut now);
            }
            now.clear();
        }
    }
    last == task.answer
}

struct Sets {
    work: Vec<Task>,
    check: Vec<Task>,
    sealed: Vec<Task>,
}

// Different tasks for the three sets: a question is in one of them only.
fn sets(kinds: &[String], level: usize, each: usize, seed: u64) -> Result<Sets, String> {
    let mut chance = Chance::new(seed);
    let mut seen = std::collections::HashSet::new();
    let mut make = |number: usize| -> Result<Vec<Task>, String> {
        let mut out = Vec::new();
        let mut tries = 0;
        while out.len() < number {
            let one = task(&kinds[out.len() % kinds.len()], level, &mut chance);
            tries += 1;
            if seen.insert(one.question.clone()) {
                out.push(one);
            } else if tries > 200 * number {
                return Err("There are not enough different tasks of this kind. Choose more kinds, or fewer tasks".into());
            }
        }
        Ok(out)
    };
    Ok(Sets { work: make(each)?, check: make(each)?, sealed: make(2 * each)? })
}

fn marks(tasks: &[Task], run: &Run, from: f64, to: f64, line: &str) -> Result<Vec<bool>, String> {
    tasks
        .iter()
        .enumerate()
        .map(|(at, one)| {
            run.at(from + (to - from) * at as f64 / tasks.len() as f64, &format!("{line}: task {} of {}", at + 1, tasks.len()))?;
            Ok(right(one, &measure::answer(&one.question, 48, false)?))
        })
        .collect()
}

fn score(marks: &[bool]) -> usize {
    marks.iter().filter(|one| **one).count()
}

/// What the model proposes.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Idea {
    #[serde(default)]
    why: String,
    from: usize,
    to: usize,
    part: String,
    factor: f64,
    /// How sure it is that more tasks will be right, from 0 to 1.
    #[serde(default)]
    sure: f64,
}

// The first record in an answer that reads as an idea. A model likes to write words around it.
fn idea_in(text: &str, layers: usize) -> Option<Idea> {
    for (at, _) in text.match_indices('{') {
        let mut stream = serde_json::Deserializer::from_str(&text[at..]).into_iter::<Idea>();
        if let Some(Ok(one)) = stream.next() {
            let good = one.from <= one.to && one.to < layers && one.to - one.from < layers.div_ceil(4).max(1) && matches!(one.part.as_str(), "attention" | "mlp" | "both") && one.factor.is_finite();
            if good && (0.5..=1.5).contains(&one.factor) && (one.factor - 1.0).abs() >= 0.01 {
                return Some(Idea { sure: one.sure.clamp(0.0, 1.0), why: one.why.chars().take(400).collect(), ..one });
            }
        }
    }
    None
}

fn steps_of(idea: &Idea, weights: &Weights) -> Vec<Step> {
    let families: &[Family] = match idea.part.as_str() {
        "attention" => &[Family::Attention],
        "mlp" => &[Family::Mlp],
        _ => &[Family::Attention, Family::Mlp],
    };
    (idea.from..=idea.to)
        .flat_map(|layer| families.iter().flat_map(move |family| weights.writers(layer, *family)))
        .map(|one| Step { what: "change".into(), body: json!({ "name": one.name, "op": "multiply", "value": idea.factor }) })
        .collect()
}

fn question(weights: &Weights, kinds: &[String], tasks: usize, base: usize, history: &[Value], notes: &[(Task, String)]) -> String {
    let layers = weights.layers;
    let names: Vec<&str> = TASKS.iter().filter(|(kind, _)| kinds.iter().any(|one| one == kind)).map(|(_, words)| *words).collect();
    let mut text = format!(
        "You are a language model with {layers} layers, numbered 0 to {}. You can change your own weights. What the attention or the MLP of a layer adds to your state can be multiplied by a factor: above 1 makes it louder, below 1 quieter.\n\n\
         The goal is to get more tasks right. The tasks: {}. You get {base} of {tasks} right now.\n",
        layers - 1,
        names.join("; ").to_lowercase()
    );
    if !notes.is_empty() {
        text += "\nSome you got wrong:\n";
        for (one, said) in notes {
            text += &format!("- {} You said: {}. Right is: {}.\n", one.question, said.chars().take(60).collect::<String>().replace('\n', " "), one.answer);
        }
    }
    if !history.is_empty() {
        text += "\nWhat was tried so far, and how many were right:\n";
        for one in history {
            text += &format!("- layers {} to {}, {}, factor {}: {} of {tasks}\n", one["from"], one["to"], one["part"].as_str().unwrap_or(""), one["factor"], one["work"]);
        }
        text += "Do not repeat one of these.\n";
    }
    text += &format!(
        "\nPropose one change. Take {} neighbouring layers at most and a factor between 0.5 and 1.5. Answer with one JSON object and nothing else, with your own values:\n\
         {{\"why\": \"your guess in one sentence\", \"from\": first layer, \"to\": last layer, \"part\": \"attention\" or \"mlp\" or \"both\", \"factor\": number, \"sure\": number from 0 to 1, how sure you are that more tasks will be right}}",
        layers.div_ceil(4).max(1)
    );
    text
}

pub fn run(body: &Value, run: &Run) -> Result<Value, String> {
    let mut kinds = super::trials::texts(body, "tasks");
    kinds.retain(|kind| TASKS.iter().any(|(name, _)| name == kind));
    if kinds.is_empty() {
        kinds = TASKS.iter().map(|(name, _)| (*name).to_string()).collect();
    }
    let number = |key: &str, usual: u64, least: u64, most: u64| body[key].as_u64().unwrap_or(usual).clamp(least, most);
    let each = number("each", 30, 10, 300) as usize;
    let rounds = number("rounds", 6, 1, 40) as usize;
    let controls = number("controls", 4, 2, 20) as usize;
    let seed = number("seed", crate::store::now_secs().max(0) as u64, 0, u64::MAX);
    let thinking = body["thinking"] == true;
    let weights = Weights::read()?;
    if weights.layers == 0 || (0..weights.layers).all(|layer| weights.writers(layer, Family::Mlp).is_empty()) {
        return Err("This model has no matrices the sandbox knows as writing into its layers".into());
    }

    // As hard as it needs to be: between a third and two thirds right.
    let mut level = 1;
    let mut tried = Vec::new();
    for one in 1..=5usize {
        let mut chance = Chance::new(seed ^ (one as u64) << 40);
        let some: Vec<Task> = (0..16).map(|at| task(&kinds[at % kinds.len()], one, &mut chance)).collect();
        let good = score(&marks(&some, run, 0.02 * one as f64 - 0.02, 0.02 * one as f64, &format!("Finding how hard the tasks must be, level {one}"))?);
        tried.push((one, good));
        if good <= 10 {
            break;
        }
    }
    if let Some((one, _)) = tried.iter().min_by_key(|(_, good)| good.abs_diff(8)) {
        level = *one;
    }
    let all = sets(&kinds, level, each, seed)?;
    let work = marks(&all.work, run, 0.1, 0.15, "As it is, the work set")?;
    let check = marks(&all.check, run, 0.15, 0.2, "As it is, the check set")?;
    let base = score(&work);

    let mut notes = Vec::new();
    for (one, good) in all.work.iter().zip(&work) {
        if !good && notes.len() < 4 {
            notes.push((one.clone(), measure::answer(&one.question, 48, false)?));
        }
    }
    let mut chance = Chance::new(seed ^ 0x5eed);
    let mut tries: Vec<Value> = Vec::new();
    let mut ideas: Vec<(Idea, Vec<bool>, f64)> = Vec::new();
    for round in 0..rounds {
        let from = 0.2 + 0.4 * round as f64 / rounds as f64;
        run.at(from, &format!("Round {} of {rounds}: the model proposes a change", round + 1))?;
        let asked = question(&weights, &kinds, all.work.len(), base, &tries, &notes);
        let mut talk = vec![json!({ "role": "user", "content": asked })];
        let mut idea = None;
        for _ in 0..2 {
            let said = answer_to(json!(talk), if thinking { 4096 } else { 300 }, thinking)?;
            idea = idea_in(&said, weights.layers).filter(|one| !tries.iter().any(|old| old["from"] == one.from && old["to"] == one.to && old["part"] == one.part.as_str() && old["factor"] == one.factor));
            if idea.is_some() {
                break;
            }
            talk.push(json!({ "role": "assistant", "content": said }));
            talk.push(json!({ "role": "user", "content": "That was not one JSON object with allowed values that were not tried before. Answer with the JSON object only." }));
        }
        // A model that does not find one gets one of chance, marked as such, so that the rounds are used.
        let own = idea.is_some();
        let idea = idea.unwrap_or_else(|| {
            let wide = 1 + chance.below(weights.layers.div_ceil(4).max(1));
            let first = chance.below(weights.layers - wide + 1);
            Idea { why: String::new(), from: first, to: first + wide - 1, part: ["attention", "mlp", "both"][chance.below(3)].into(), factor: (100.0 * (0.7 + 0.6 * chance.part())).round() / 100.0, sure: 0.5 }
        });
        let steps = steps_of(&idea, &weights);
        if steps.is_empty() {
            continue;
        }
        let mut changes = Temporary::default();
        for step in &steps {
            changes.change(&step.what, &step.body)?;
        }
        let now = marks(&all.work, run, from, from + 0.4 / rounds as f64, &format!("Round {}: the work set", round + 1))?;
        changes.back()?;
        let (lost, won, p) = duel(&work, &now);
        tries.push(json!({ "from": idea.from, "to": idea.to, "part": idea.part, "factor": idea.factor, "why": idea.why, "sure": idea.sure, "own": own,
            "work": score(&now), "lost": lost, "won": won, "by_chance": p }));
        ideas.push((idea, now, p));
        run.so_far(json!({ "tries": tries, "tasks": all.work.len(), "before": base, "level": level }));
    }
    if ideas.is_empty() {
        return Err("No change could be tried".into());
    }
    // The more was tried, the more the best of it has to show.
    for (one, p) in tries.iter_mut().zip(holm(&ideas.iter().map(|one| one.2).collect::<Vec<_>>())) {
        one["by_chance_of_all"] = json!(p);
    }
    // How good the forecasts were: 0 is perfect, 0.25 is a coin.
    let own: Vec<&Value> = tries.iter().filter(|one| one["own"] == true).collect();
    let brier = (!own.is_empty()).then(|| own.iter().map(|one| (one["sure"].as_f64().unwrap_or(0.5) - f64::from(u8::from(one["work"].as_u64().unwrap_or(0) > base as u64))).powi(2)).sum::<f64>() / own.len() as f64);

    let (at, (best, best_marks, _)) = ideas.iter().enumerate().max_by_key(|(at, one)| (score(&one.1), std::cmp::Reverse(*at))).expect("an idea");
    let mut out = json!({ "tries": tries, "tasks": all.work.len(), "level": level, "before": base, "best": at, "brier": brier, "seed": seed, "passed": false });
    if score(best_marks) <= base {
        out["summary"] = json!(format!("None of {} changes got more tasks right than the {base} of {} before", tries.len(), all.work.len()));
        return Ok(out);
    }
    let steps = steps_of(best, &weights);
    let with = |steps: &[Step], tasks: &[Task], from: f64, to: f64, line: &str| -> Result<Vec<bool>, String> {
        let mut changes = Temporary::default();
        for step in steps {
            changes.change(&step.what, &step.body)?;
        }
        let now = marks(tasks, run, from, to, line)?;
        changes.back()?;
        Ok(now)
    };
    let check_now = with(&steps, &all.check, 0.6, 0.66, "The best change, the check set")?;
    out["check"] = json!({ "before": score(&check), "after": score(&check_now), "of": all.check.len() });
    if score(&check_now) <= score(&check) {
        out["summary"] = json!(format!("The best change got {} of {} on the work set, up from {base}, but did no better on the check set: it was luck", score(best_marks), all.work.len()));
        return Ok(out);
    }
    // The same change at layers of chance: a change that helps wherever it is made is no finding about these layers.
    let wide = best.to - best.from + 1;
    let mut elsewhere = Vec::new();
    for one in 0..controls {
        let mut first = chance.below(weights.layers - wide + 1);
        if first == best.from {
            first = (first + 1) % (weights.layers - wide + 1);
        }
        let idea = Idea { from: first, to: first + wide - 1, ..best.clone() };
        let span = 0.12 / controls as f64;
        let now = with(&steps_of(&idea, &weights), &all.check, 0.66 + one as f64 * span, 0.66 + (one + 1) as f64 * span, &format!("Control {} of {controls}, layers {} to {}", one + 1, idea.from, idea.to))?;
        elsewhere.push(json!({ "from": idea.from, "to": idea.to, "right": score(&now) }));
    }
    let beaten = elsewhere.iter().filter(|one| one["right"].as_u64().unwrap_or(0) < score(&check_now) as u64).count();
    out["controls"] = json!(elsewhere);
    // The sealed set is opened now, and once.
    let sealed = marks(&all.sealed, run, 0.78, 0.89, "As it is, the sealed set")?;
    let sealed_now = with(&steps, &all.sealed, 0.89, 1.0, "The change, the sealed set")?;
    let (lost, won, p) = duel(&sealed, &sealed_now);
    let passed = won > lost && p < 0.05 && beaten == controls;
    out["sealed"] = json!({ "before": score(&sealed), "after": score(&sealed_now), "of": all.sealed.len(), "lost": lost, "won": won, "by_chance": p });
    out["passed"] = json!(passed);
    out["steps"] = json!(steps);
    let place = format!("Layers {} to {}, {}, times {}", best.from, best.to, best.part, best.factor);
    out["summary"] = json!(if passed {
        format!("{place}: {} of {} sealed tasks right, {} before", score(&sealed_now), all.sealed.len(), score(&sealed))
    } else {
        format!("{place} looked better, but the sealed set does not prove it: {} of {} right, {} before", score(&sealed_now), all.sealed.len(), score(&sealed))
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::{self as live, jobs, played};
    use super::*;

    #[test]
    fn every_task_has_one_answer_and_code_finds_it() {
        let mut chance = Chance::new(3);
        for (kind, _) in TASKS {
            for level in 1..=5 {
                for _ in 0..20 {
                    let one = task(kind, level, &mut chance);
                    assert!(right(&one, &one.answer), "{one:?}");
                    assert!(right(&one, &format!(" {}.\n", one.answer)), "{one:?}");
                    assert!(!right(&one, "I do not know"), "{one:?}");
                    assert!(!right(&one, ""), "{one:?}");
                }
            }
        }
        let sum = Task { question: String::new(), answer: "1021".into() };
        for good in ["1021", "The sum is 1021.", "1,021", "1000 + 21 = 1021"] {
            assert!(right(&sum, good), "{good}");
        }
        for bad in ["1021 or 1022", "-1021", "10210", "102 1"] {
            assert!(!right(&sum, bad), "{bad}");
        }
        assert!(right(&Task { question: String::new(), answer: "-4".into() }, "The result is -4"));
    }

    #[test]
    fn the_sets_share_no_task() {
        let kinds = vec!["sums".to_string(), "days".to_string()];
        let all = sets(&kinds, 2, 20, 9).unwrap();
        let mut every: Vec<&String> = all.work.iter().chain(&all.check).chain(&all.sealed).map(|one| &one.question).collect();
        assert_eq!(every.len(), 80);
        every.sort();
        every.dedup();
        assert_eq!(every.len(), 80);
        // The same number makes the same tasks.
        assert_eq!(sets(&kinds, 2, 20, 9).unwrap().sealed, all.sealed);
        assert!(sets(&["days".to_string()], 1, 300, 9).is_err());
    }

    #[test]
    fn an_idea_is_read_out_of_words() {
        let good = r#"I think {this} helps: {"why":"x","from":2,"to":3,"part":"mlp","factor":1.1,"sure":0.7} - done"#;
        let idea = idea_in(good, 12).unwrap();
        assert_eq!((idea.from, idea.to, idea.factor), (2, 3, 1.1));
        for bad in [
            "no record",
            r#"{"from":3,"to":2,"part":"mlp","factor":1.1}"#,
            r#"{"from":0,"to":12,"part":"mlp","factor":1.1}"#,
            r#"{"from":0,"to":9,"part":"mlp","factor":1.1}"#,
            r#"{"from":0,"to":1,"part":"everything","factor":1.1}"#,
            r#"{"from":0,"to":1,"part":"mlp","factor":50}"#,
            r#"{"from":0,"to":1,"part":"mlp","factor":1.0}"#,
        ] {
            assert_eq!(idea_in(bad, 12), None, "{bad}");
        }
    }

    #[test]
    fn the_whole_way_leaves_the_model_as_it_was() {
        let _data = crate::config::test_turn();
        let play = played::play();
        jobs::start("sandbox", json!({ "each": 10, "rounds": 2, "controls": 2, "seed": 5 })).unwrap();
        jobs::wait();
        let told = jobs::value(None);
        assert_eq!(told["problem"], Value::Null, "{told}");
        // The played model gets nothing right, so nothing passes, and the ideas are those of chance.
        assert_eq!(told["result"]["passed"], false);
        assert_eq!(told["result"]["tries"].as_array().unwrap().len(), 2);
        assert_eq!(told["result"]["tries"][0]["own"], false);
        assert_eq!(live::get("").unwrap()["changed_rows"], 0);
        assert!(live::record::words().is_empty());
        drop(play);
    }
}
