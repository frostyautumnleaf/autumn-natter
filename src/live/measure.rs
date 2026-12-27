//! Questions put to the loaded model, and how likely it finds a word.
//!
//! What the experiments go by is how likely the first word of an answer is, read straight from the model, and not
//! what the model says about itself. A question is put with the thinking off, as a message of the user alone.

use std::io::Read;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{ask, place, unpacked};

// The words the engine is asked for: as many as it gives. What is left of the chance is taken as one word more.
const WORDS: u64 = 50;

/// A question with the word the answer should begin with, and the one it should not.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Case {
    pub question: String,
    #[serde(default)]
    pub right: String,
    #[serde(default)]
    pub wrong: String,
    /// `change`, `similar` or `general`, for a test of what an edit does and does not do.
    #[serde(default)]
    pub kind: String,
}

/// A word that could come next. `rank` is its place, the likeliest being 1.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Word {
    pub id: u64,
    #[serde(default)]
    pub text: String,
    pub p: f64,
    #[serde(default)]
    pub logit: f64,
    #[serde(default)]
    pub rank: u64,
}

/// What the model would say next: the likeliest words, and the ones that were asked about.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Said {
    #[serde(default)]
    pub words: Vec<Word>,
    #[serde(default)]
    pub follow: Vec<Word>,
}

impl Said {
    pub fn first(&self) -> &str {
        self.words.first().map_or("", |word| word.text.as_str())
    }

    /// How far the right word is ahead of the wrong one, or of the likeliest other word when none is named. In
    /// logits: 1 more is about 2.7 times as likely.
    pub fn push(&self) -> f64 {
        let Some(right) = self.follow.first() else { return 0.0 };
        let other = self
            .follow
            .get(1)
            .map(|word| word.logit)
            .or_else(|| self.words.iter().find(|word| word.id != right.id).map(|word| word.logit))
            .unwrap_or(right.logit);
        right.logit - other
    }

    /// Whether the word asked about is the likeliest.
    pub fn leads(&self) -> bool {
        self.follow.first().is_some_and(|word| word.rank == 1)
    }
}

/// How far two answers are from one another: the relative entropy of the first to the second, in nats. Only the likeliest
/// words of each are known, so this is the least it can be: a word the second does not name is no likelier than the last one
/// it names, nor than all it does not name together. The words the first does not name count as one.
pub fn apart(was: &Said, now: &Said) -> f64 {
    let named: Vec<(f64, Option<f64>)> = was.words.iter().map(|word| (word.p, now.words.iter().find(|other| other.id == word.id).map(|same| same.p))).collect();
    let left = 1.0 - named.iter().map(|(p, _)| p).sum::<f64>();
    let left_now = (1.0 - named.iter().filter_map(|(_, same)| *same).sum::<f64>()).max(1e-9);
    let unnamed = 1.0 - now.words.iter().map(|word| word.p).sum::<f64>();
    let most = now.words.iter().map(|word| word.p).fold(unnamed, f64::min).max(1e-12);
    let mut sum: f64 = named.iter().filter(|(p, _)| *p > 0.0).map(|(p, same)| p * (p / same.map_or(most, |same| same.max(1e-12))).ln()).sum();
    if left > 1e-9 {
        sum += left * (left / left_now).ln();
    }
    sum.max(0.0)
}

/// What a layer leaves behind of a text.
#[derive(Clone, Debug, Default)]
pub struct Layer {
    pub layer: usize,
    pub size: f64,
    pub said: Said,
    /// The experts it used, and how often.
    pub experts: Vec<(usize, u64)>,
    pub state: Vec<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct Trace {
    pub tokens: u64,
    pub said: Said,
    /// What the output matrix was multiplied with, when the states were asked for.
    pub last: Vec<f32>,
    pub layers: Vec<Layer>,
}

fn message(question: &str) -> Value {
    json!([{ "role": "user", "content": question }])
}

fn read(told: &Value) -> Said {
    serde_json::from_value(told.clone()).unwrap_or_default()
}

fn trace_with(mut body: Value, follow: &[&str], layers: Value, states: bool) -> Result<Trace, String> {
    body["words"] = json!(WORDS);
    body["follow"] = json!(follow.iter().filter(|word| !word.is_empty()).collect::<Vec<_>>());
    body["layers"] = layers;
    body["states"] = json!(states);
    let told = ask("/trace", &body)?;
    Ok(Trace {
        tokens: told["tokens"].as_u64().unwrap_or(0),
        said: read(&told["answer"]),
        last: unpacked(told["last"].as_str().unwrap_or("")),
        layers: told["layers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|one| Layer {
                layer: one["layer"].as_u64().unwrap_or(0) as usize,
                size: one["size"].as_f64().unwrap_or(0.0),
                said: read(one),
                experts: one["experts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|pair| Some((pair[0].as_u64()? as usize, pair[1].as_u64()?)))
                    .collect(),
                state: unpacked(one["state"].as_str().unwrap_or("")),
            })
            .collect(),
    })
}

/// How the answer to a question would begin.
pub fn said(question: &str, follow: &[&str]) -> Result<Said, String> {
    Ok(trace(question, follow, Some(&[]), false)?.said)
}

/// The same for a case: its right word, and its wrong one if it has one.
pub fn said_of(case: &Case) -> Result<Said, String> {
    said(&case.question, &[&case.right, &case.wrong])
}

/// What the layers leave behind of a question: all of them, or the ones named.
pub fn trace(question: &str, follow: &[&str], layers: Option<&[usize]>, states: bool) -> Result<Trace, String> {
    let which = match layers {
        None => json!(true),
        Some([]) => json!(false),
        Some(some) => json!(some),
    };
    trace_with(json!({ "messages": message(question), "enable_thinking": false }), follow, which, states)
}

/// The model's whole answer to a question, always the same one for the same weights.
pub fn answer(question: &str, tokens: u64, thinking: bool) -> Result<String, String> {
    answer_to(message(question), tokens, thinking)
}

pub fn answer_to(messages: Value, tokens: u64, thinking: bool) -> Result<String, String> {
    let place = place().ok_or("No model is loaded with live weights")?;
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(5)).timeout_read(Duration::from_secs(1800)).build();
    let body = json!({
        "messages": messages,
        "max_tokens": tokens,
        "temperature": 0,
        "seed": 1,
        "stream": false,
        "enable_thinking": thinking,
        "chat_template_kwargs": { "enable_thinking": thinking },
        // Strata need not keep a question that nobody goes on from.
        "strata_checkpoint": false,
    });
    let told: Value = match agent.post(&format!("{}/v1/chat/completions", place.url)).send_json(body) {
        Ok(response) => response.into_json().map_err(|problem| format!("The model's answer broke off: {problem}"))?,
        Err(ureq::Error::Status(status, response)) => {
            let mut text = String::new();
            let _ = response.into_reader().take(4000).read_to_string(&mut text);
            return Err(format!("The model did not answer ({status}): {}", text.trim()));
        }
        Err(other) => return Err(format!("The model does not answer: {other}")),
    };
    Ok(told["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string())
}

// ---- arithmetic with states

pub fn dot(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum()
}

pub fn size(a: &[f32]) -> f64 {
    dot(a, a).sqrt()
}

/// How alike two states are: 1 the same way, 0 at right angles.
pub fn alike(a: &[f32], b: &[f32]) -> f64 {
    let both = size(a) * size(b);
    if both > 0.0 { dot(a, b) / both } else { 0.0 }
}

pub fn mean(all: &[&[f32]]) -> Vec<f32> {
    let Some(first) = all.first() else { return Vec::new() };
    let mut sum = vec![0f64; first.len()];
    for one in all {
        sum.iter_mut().zip(*one).for_each(|(to, x)| *to += f64::from(*x));
    }
    sum.iter().map(|x| (x / all.len() as f64) as f32).collect()
}

/// A state of several streams as one of `width` numbers: their mean. The engines add a direction to every stream
/// alike, and the matrices write rows of that width.
pub fn one_stream(state: &[f32], width: usize) -> Vec<f32> {
    if width == 0 || state.len() == width || state.len() % width != 0 {
        return state.to_vec();
    }
    mean(&state.chunks(width).collect::<Vec<_>>())
}

/// Numbers that look like chance and are the same for the same seed: the controls of the experiments.
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Chance {
        Chance(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x2545_f491_4f6c_dd1d)
    }

    // Splitmix64.
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    pub fn below(&mut self, most: usize) -> usize {
        (self.next() % most.max(1) as u64) as usize
    }

    pub fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A direction of a given size that means nothing.
    pub fn direction(&mut self, width: usize, length: f64) -> Vec<f32> {
        // Sums of evenly spread numbers are near enough to a bell.
        let raw: Vec<f32> = (0..width).map(|_| ((0..12).map(|_| self.part()).sum::<f64>() - 6.0) as f32).collect();
        let by = length / size(&raw).max(1e-12);
        raw.iter().map(|x| (f64::from(*x) * by) as f32).collect()
    }
}

/// Whether a line of a test is held back until the edit is chosen: about three in ten, always the same ones for the
/// same words, so nobody picks them.
pub fn held_back(question: &str) -> bool {
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    for byte in question.trim().bytes() {
        sum = (sum ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    Chance::new(sum).below(10) < 3
}

/// Solve a set of equations of the size of a test: `a` is a square of `y.len()` rows. None when it has no one answer.
pub fn solve(mut a: Vec<Vec<f64>>, mut y: Vec<f64>) -> Option<Vec<f64>> {
    let n = y.len();
    for col in 0..n {
        let best = (col..n).max_by(|i, j| a[*i][col].abs().total_cmp(&a[*j][col].abs()))?;
        if a[best][col].abs() < 1e-30 {
            return None;
        }
        a.swap(col, best);
        y.swap(col, best);
        for row in col + 1..n {
            let by = a[row][col] / a[col][col];
            for k in col..n {
                a[row][k] -= by * a[col][k];
            }
            y[row] -= by * y[col];
        }
    }
    for col in (0..n).rev() {
        let rest: f64 = (col + 1..n).map(|k| a[col][k] * y[k]).sum();
        y[col] = (y[col] - rest) / a[col][col];
    }
    Some(y)
}

/// How likely it is that chance alone made one side win this often (McNemar's exact test, both ways): `lost` were right
/// before and wrong after, `won` the other way round.
pub fn mcnemar(lost: u64, won: u64) -> f64 {
    let n = lost + won;
    if n == 0 {
        return 1.0;
    }
    let (mut term, mut sum) = (0.5f64.powi(n as i32), 0.0);
    for k in 0..=lost.min(won) {
        sum += term;
        term *= (n - k) as f64 / (k + 1) as f64;
    }
    (2.0 * sum).min(1.0)
}

/// The same figures when several edits were tried (Holm): the more tries, the more each has to show.
pub fn holm(p: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..p.len()).collect();
    order.sort_by(|a, b| p[*a].total_cmp(&p[*b]));
    let mut out = vec![1.0; p.len()];
    let mut most = 0.0f64;
    for (place, at) in order.iter().enumerate() {
        most = most.max(((p.len() - place) as f64 * p[*at]).min(1.0));
        out[*at] = most;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::played;
    use super::*;

    #[test]
    fn the_first_word_of_an_answer_is_measured() {
        let _play = played::play();
        let one = said("Who is it?", &["b", "c"]).unwrap();
        assert_eq!(one.words.len(), played::WORDS);
        assert_eq!(one.follow.len(), 2);
        assert_eq!(one.follow[0].text, "b");
        assert!((one.words.iter().map(|word| word.p).sum::<f64>() - 1.0).abs() < 1e-5);
        assert!((one.push() - (one.follow[0].logit - one.follow[1].logit)).abs() < 1e-9);
        // Without a wrong word the right one is weighed against the likeliest other.
        let first = one.first().to_string();
        let alone = said("Who is it?", &[&first]).unwrap();
        assert!(alone.leads());
        assert!(alone.push() > 0.0);
        assert_eq!(answer("Who is it?", 8, false).unwrap(), first.repeat(3));
    }

    #[test]
    fn a_trace_gives_the_layers_that_were_asked_for() {
        let _play = played::play();
        let all = trace("Who?", &[], None, true).unwrap();
        assert_eq!(all.layers.len(), played::LAYERS);
        assert_eq!(all.last, all.layers[played::LAYERS - 1].state);
        assert!((size(&all.layers[1].state) - all.layers[1].size).abs() < 1e-4);
        assert_eq!(all.layers[2].experts[0], (2, 1));
        let some = trace("Who?", &[], Some(&[2]), false).unwrap();
        assert_eq!(some.layers.len(), 1);
        assert_eq!(some.layers[0].layer, 2);
        assert!(some.layers[0].state.is_empty());
    }

    #[test]
    fn answers_are_apart_by_as_much_as_they_differ() {
        let word = |id, p| Word { id, p, ..Word::default() };
        let a = Said { words: vec![word(1, 0.7), word(2, 0.2)], follow: Vec::new() };
        let b = Said { words: vec![word(2, 0.7), word(1, 0.2)], follow: Vec::new() };
        assert_eq!(apart(&a, &a), 0.0);
        assert!((apart(&a, &b) - (0.7 * 3.5f64.ln() - 0.2 * 3.5f64.ln())).abs() < 1e-9);
        // A word the second does not name has at most what it leaves unnamed.
        let c = Said { words: vec![word(1, 0.7), word(9, 0.2)], follow: Vec::new() };
        assert!((apart(&a, &c) - (0.2 * 2f64.ln() + 0.1 * (1.0f64 / 3.0).ln())).abs() < 1e-9);
        // Two answers with nothing in common are far apart, and not near because both are "another word".
        let paris = Said { words: vec![word(1, 0.95), word(2, 0.01)], follow: Vec::new() };
        let rome = Said { words: vec![word(3, 0.95), word(4, 0.01)], follow: Vec::new() };
        assert!(apart(&paris, &rome) > 4.0);
    }

    #[test]
    fn the_sums_behind_the_verdicts() {
        assert_eq!(mcnemar(0, 0), 1.0);
        assert!((mcnemar(0, 5) - 0.0625).abs() < 1e-12);
        assert!((mcnemar(5, 0) - 0.0625).abs() < 1e-12);
        assert!((mcnemar(1, 8) - 2.0 * 10.0 / 512.0).abs() < 1e-12);
        assert_eq!(mcnemar(4, 4), 1.0);
        assert_eq!(holm(&[0.01, 0.04, 0.03]), [0.03, 0.06, 0.06]);
        let x = solve(vec![vec![0.0, 2.0], vec![3.0, 1.0]], vec![4.0, 5.0]).unwrap();
        assert!((x[0] - 1.0).abs() < 1e-12 && (x[1] - 2.0).abs() < 1e-12);
        assert!(solve(vec![vec![1.0, 1.0], vec![1.0, 1.0]], vec![1.0, 2.0]).is_none());
    }

    #[test]
    fn chance_is_the_same_each_time() {
        let (mut one, mut other) = (Chance::new(5), Chance::new(5));
        assert_eq!(one.next(), other.next());
        let direction = one.direction(64, 3.0);
        assert!((size(&direction) - 3.0).abs() < 1e-4);
        assert!(alike(&direction, &one.direction(64, 3.0)).abs() < 0.5);
        let back = (0..1000).filter(|n| held_back(&format!("question {n}"))).count();
        assert!((250..350).contains(&back), "{back}");
    }

    #[test]
    fn streams_become_one() {
        assert_eq!(one_stream(&[1.0, 2.0, 3.0, 4.0], 2), [2.0, 3.0]);
        assert_eq!(one_stream(&[1.0, 2.0, 3.0], 3), [1.0, 2.0, 3.0]);
        assert_eq!(one_stream(&[1.0, 2.0, 3.0], 2), [1.0, 2.0, 3.0]);
    }
}
