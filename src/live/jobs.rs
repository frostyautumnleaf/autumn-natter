//! The experiments of the Live weights window: one at a time, on a thread of its own, with a line that says how far it is.
//!
//! An experiment that changes the model takes every change back when it ends, however it ends. The changes the
//! user made before it stay as they are: the engine keeps its changes in order, and only the newest are undone.
//! What came of it is kept in `live-weights/runs`, with what was asked, so that a number can be looked up later.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{ask, edits, get, lock, moved, packed, place, record, trials};

// So many runs are kept; the oldest go.
const MOST_RUNS: usize = 200;
/// What a stopped experiment ends with.
pub const STOPPED: &str = "Stopped";

#[derive(Clone, Debug, Default)]
struct Job {
    id: String,
    kind: String,
    model_id: String,
    begun: i64,
    ended: Option<i64>,
    part: f64,
    line: String,
    result: Value,
    problem: Option<String>,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

/// The weights are the experiment's while one runs.
pub fn none_runs() -> Result<(), String> {
    if running() {
        return Err("An experiment is running, and it changes the weights itself. Stop it first".into());
    }
    Ok(())
}

/// How an experiment says where it is, and hears that it is to stop.
pub struct Run;

impl Run {
    pub fn at(&self, part: f64, line: &str) -> Result<(), String> {
        if STOP.load(Ordering::SeqCst) {
            return Err(STOPPED.into());
        }
        if let Some(job) = lock(&JOB).as_mut() {
            job.part = part.clamp(0.0, 1.0);
            job.line = line.to_string();
        }
        Ok(())
    }

    /// What is known so far, for the page to draw before the end.
    pub fn so_far(&self, result: Value) {
        if let Some(job) = lock(&JOB).as_mut() {
            job.result = result;
        }
    }
}

/// Begin an experiment.
pub fn start(kind: &str, body: Value) -> Result<Value, String> {
    if !trials::KINDS.contains(&kind) {
        return Err(format!("There is no experiment named {kind}"));
    }
    let model_id = place().ok_or("No model is loaded with live weights")?.model_id;
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("An experiment is running already. Wait for it, or stop it".into());
    }
    STOP.store(false, Ordering::SeqCst);
    moved();
    let job = Job {
        id: crate::store::new_id(),
        kind: kind.into(),
        model_id,
        begun: crate::store::now_secs(),
        line: "Beginning".into(),
        ..Job::default()
    };
    *lock(&JOB) = Some(job);
    let kind = kind.to_string();
    std::thread::spawn(move || {
        // The flag falls when this thread ends, whatever ended it.
        struct Over;
        impl Drop for Over {
            fn drop(&mut self) {
                RUNNING.store(false, Ordering::SeqCst);
                moved();
            }
        }
        let _over = Over;
        let came = std::panic::catch_unwind(|| trials::run(&kind, &body, &Run))
            .unwrap_or_else(|_| Err("The experiment ended on a fault of the program".into()));
        // The mark of the chat follows the weights as they are now.
        let _ = get("");
        if let Some((id, _)) = current() {
            record::over(&id);
        }
        let done = {
            let mut held = lock(&JOB);
            let Some(job) = held.as_mut() else { return };
            job.ended = Some(crate::store::now_secs());
            match came {
                Ok(result) => {
                    job.part = 1.0;
                    job.line = "Done".into();
                    job.result = result;
                }
                Err(problem) => {
                    job.line = problem.clone();
                    job.problem = Some(problem);
                }
            }
            job.clone()
        };
        if done.problem.is_none() && done.kind != "steps" {
            keep_run(&done, &body);
        }
    });
    Ok(value(None))
}

// The experiment that is running, and its kind.
fn current() -> Option<(String, String)> {
    lock(&JOB).as_ref().filter(|job| job.ended.is_none()).map(|job| (job.id.clone(), job.kind.clone()))
}

pub fn stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// The experiment that runs or ran last. `seen` is the time its end was drawn, so that a result is sent once.
pub fn value(seen: Option<u64>) -> Value {
    let held = lock(&JOB);
    let Some(job) = held.as_ref() else { return json!({ "running": false }) };
    let mut out = json!({
        "running": running(), "id": job.id, "kind": job.kind, "model": job.model_id, "begun": job.begun, "ended": job.ended,
        "part": job.part, "line": job.line, "problem": job.problem,
    });
    if job.ended.is_none() || job.ended.map(|at| at as u64) != seen {
        out["result"] = job.result.clone();
    }
    out
}

/// Wait for the end of the experiment.
#[cfg(test)]
pub fn wait() {
    let until = Instant::now() + Duration::from_secs(60);
    while running() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The model goes, so the experiment has to: it is asked to end and given a moment to take its changes back.
pub fn end_for_unload() {
    if !running() {
        return;
    }
    stop();
    let until = Instant::now() + Duration::from_secs(20);
    while running() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
}

// ---- changes that are taken back

/// Changes of an experiment. They are undone when this goes, the newest first. Each is recorded with the experiment.
#[derive(Default)]
pub struct Temporary {
    changes: usize,
    directions: Vec<u64>,
    recorded: Vec<record::Trying>,
}

impl Temporary {
    fn recorded(&mut self, what: &str, body: &Value) -> Result<Value, String> {
        let (run, kind) = current().unwrap_or_default();
        let trying = record::trying(&run, &kind, what, body)?;
        let told = ask(&format!("/{what}"), body);
        if let Some(trying) = trying {
            trying.did(told.as_ref().map_err(|why| why.text.as_str()));
            if told.is_ok() {
                self.recorded.push(trying);
            }
        }
        Ok(told?)
    }

    pub fn change(&mut self, what: &str, body: &Value) -> Result<Value, String> {
        let told = self.recorded(what, body)?;
        // The id 0 says that no number changed: there is nothing to take back.
        if told["id"].as_u64().unwrap_or(0) != 0 {
            self.changes += 1;
        }
        Ok(told)
    }

    pub fn direction(&mut self, layer: usize, scale: f64, numbers: &[f32]) -> Result<(), String> {
        self.recorded("direction", &json!({ "layer": layer, "scale": scale, "direction": packed(numbers) }))?;
        if !self.directions.contains(&(layer as u64)) {
            self.directions.push(layer as u64);
        }
        Ok(())
    }

    pub fn back(&mut self) -> Result<(), String> {
        while self.changes > 0 {
            ask("/undo", &json!({}))?;
            self.changes -= 1;
        }
        while let Some(layer) = self.directions.pop() {
            // A direction the user has at that layer comes back.
            let mine = record::steps()?.into_iter().rev().find(|step| step.what == "direction" && step.body["layer"] == layer);
            ask("/direction", &mine.map_or_else(|| json!({ "layer": layer, "scale": 0 }), |step| step.body))?;
        }
        self.recorded.drain(..).for_each(|one| one.back());
        Ok(())
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        // An engine that ended has nothing to take back.
        let _ = self.back();
    }
}

/// The model of the file for as long as this is held; what was changed is back after it, byte for byte.
pub struct Original(());

impl Original {
    pub fn show() -> Result<Original, String> {
        ask("/aside", &json!({ "on": true }))?;
        Ok(Original(()))
    }
}

impl Drop for Original {
    fn drop(&mut self) {
        let _ = ask("/aside", &json!({ "on": false }));
    }
}

// ---- what came of them

fn folder() -> PathBuf {
    super::folder("runs")
}

fn keep_run(job: &Job, body: &Value) {
    // Which edits were in the model, so that the record can show what was tested with an edit.
    let (book, edits) = record::stands();
    let record = json!({ "id": job.id, "record": book, "edits": edits, "kind": job.kind, "model": job.model_id, "begun": job.begun, "ended": job.ended,
        "asked": body, "result": job.result });
    if fs::create_dir_all(folder()).is_err() {
        return;
    }
    // The time is at the head of the name, so the names are in order.
    let _ = fs::write(folder().join(format!("{:012}-{}.json", job.begun, job.id)), record.to_string());
    let mut names = run_files();
    names.sort();
    for old in names.iter().take(names.len().saturating_sub(MOST_RUNS)) {
        let _ = fs::remove_file(old);
    }
}

fn run_files() -> Vec<PathBuf> {
    fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|end| end == "json"))
        .collect()
}

fn file_of(id: &str) -> Result<PathBuf, String> {
    let gone = || "That experiment is not kept any more".to_string();
    if !edits::good_id(id) {
        return Err(gone());
    }
    let end = format!("-{id}.json");
    run_files().into_iter().find(|path| path.to_string_lossy().ends_with(&end)).ok_or_else(gone)
}

/// The experiments that are kept, the newest first, without their results.
pub fn kept_runs() -> Value {
    let mut names = run_files();
    names.sort();
    let runs: Vec<Value> = names
        .iter()
        .rev()
        .filter_map(|path| {
            let mut one: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
            let said = one["result"]["summary"].take();
            let all = one.as_object_mut()?;
            all.remove("result");
            all.remove("asked");
            all.insert("summary".into(), said);
            Some(one)
        })
        .collect();
    json!({ "runs": runs })
}

pub fn kept_run(id: &str) -> Result<Value, String> {
    let bytes = fs::read(file_of(id)?).map_err(|problem| format!("The experiment could not be read: {problem}"))?;
    serde_json::from_slice(&bytes).map_err(|problem| format!("The experiment could not be read: {problem}"))
}

pub fn delete_run(id: &str) -> Result<Value, String> {
    fs::remove_file(file_of(id)?).map_err(|problem| format!("The experiment could not be removed: {problem}"))?;
    Ok(json!({}))
}

#[cfg(test)]
mod tests {
    use super::super::{self as live, played};
    use super::*;

    #[test]
    fn what_an_experiment_changed_is_taken_back() {
        let play = played::play();
        let mine = live::packed(&[0.5; played::WIDTH]);
        live::change("change", &json!({ "name": "output.weight", "first": 1, "count": 1, "op": "multiply", "value": 3 })).unwrap();
        live::change("direction", &json!({ "layer": 1, "scale": 1, "direction": mine })).unwrap();
        let was = lock(&play.model).now.clone();
        let directions = lock(&play.model).directions.clone();
        {
            let mut tried = Temporary::default();
            tried.change("change", &json!({ "name": "output.weight", "op": "set", "value": 0 })).unwrap();
            tried.change("change", &json!({ "name": "blk.0.ffn_down.weight", "op": "add", "value": 1 })).unwrap();
            tried.direction(1, 2.0, &[1.0; played::WIDTH]).unwrap();
            tried.direction(2, 2.0, &[1.0; played::WIDTH]).unwrap();
            assert_ne!(lock(&play.model).now, was);
        }
        assert_eq!(lock(&play.model).now, was);
        assert_eq!(lock(&play.model).directions, directions);
        // None of it is among the steps of the user.
        assert_eq!(record::words().len(), 2);
    }

    #[test]
    fn one_experiment_at_a_time_and_it_can_be_stopped() {
        let _data = crate::config::test_turn();
        let _play = played::play();
        assert!(start("melt", json!({})).is_err());
        let questions: Vec<String> = (0..400).map(|n| format!("question {n}")).collect();
        start("answers", json!({ "questions": questions })).unwrap();
        assert!(start("answers", json!({ "questions": ["x"] })).unwrap_err().contains("already"));
        // The weights are the experiment's while it runs.
        let refused = live::call(&json!({ "op": "change", "what": "undo", "body": {} })).unwrap_err();
        assert!(refused.contains("Stop it first"), "{refused}");
        stop();
        wait();
        let told = value(None);
        assert_eq!(told["running"], false);
        assert_eq!(told["problem"], STOPPED);
        assert_eq!(live::get("").unwrap()["changed_rows"], 0);
    }

    #[test]
    fn a_run_is_kept_and_can_be_read_again() {
        let _data = crate::config::test_turn();
        let _play = played::play();
        start("answers", json!({ "questions": ["Who?"] })).unwrap();
        wait();
        let told = value(None);
        assert_eq!(told["problem"], Value::Null, "{told}");
        // A result that was seen is not sent again.
        assert!(value(told["ended"].as_u64()).get("result").is_none());
        let id = told["id"].as_str().unwrap();
        let kept = kept_run(id).unwrap();
        assert_eq!(kept["asked"]["questions"][0], "Who?");
        assert_eq!(kept["result"], told["result"]);
        assert!(kept_runs()["runs"].as_array().unwrap().iter().any(|one| one["id"] == id && one.get("result").is_none()));
        delete_run(id).unwrap();
        assert!(kept_run(id).is_err());
        assert!(kept_run("../../settings").is_err());
    }
}
