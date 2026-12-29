//! The user speaks and the computer use reads it: the microphone, what tells speech from silence, and
//! Whisper on the processor. Ported from Autumn Air (Apache-2.0), with Whisper in Rust and the
//! microphone of Linux through the program every desktop has for it.
//!
//! Off by default. The microphone is open only between two presses of its button in the window, nothing
//! is recorded to a file, and nothing leaves the computer.

mod mic;
pub mod whisper;

use super::files;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use whisper::{Whisper, RATE};

/// Twenty thousandths of a second.
const FRAME: usize = 320;
/// Whisper takes in half a minute at a time.
const LONGEST: usize = RATE * 25;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Now {
    #[default]
    Off,
    /// The model is being read into memory.
    Loading,
    Listening,
    /// Someone speaks.
    Hearing,
    /// What was said is being written down.
    Writing,
    Failed(String),
}

impl Now {
    pub fn told(&self) -> Value {
        match self {
            Now::Off => json!({ "state": "off" }),
            Now::Loading => json!({ "state": "loading" }),
            Now::Listening => json!({ "state": "listening" }),
            Now::Hearing => json!({ "state": "hearing" }),
            Now::Writing => json!({ "state": "writing" }),
            Now::Failed(why) => json!({ "state": "failed", "why": why }),
        }
    }
}

/// Finds where someone begins and stops speaking, by how loud it is against the noise of the room.
struct Ear {
    before: VecDeque<f32>,
    said: Vec<f32>,
    speaking: bool,
    loud: u32,
    quiet: u32,
    floor: f32,
}

enum Heard {
    Nothing,
    Begun,
    /// It was too short to be a word.
    Dropped,
    Whole(Vec<f32>),
}

impl Ear {
    fn new() -> Ear {
        Ear { before: VecDeque::new(), said: Vec::new(), speaking: false, loud: 0, quiet: 0, floor: 0.004 }
    }

    fn take(&mut self, frame: &[f32]) -> Heard {
        let loudness = (frame.iter().map(|x| x * x).sum::<f32>() / frame.len().max(1) as f32).sqrt();
        let (on, off) = ((self.floor * 3.5).max(0.016), (self.floor * 2.0).max(0.010));
        if !self.speaking {
            if loudness < on {
                self.floor = self.floor * 0.995 + loudness.min(self.floor * 2.0 + 0.001) * 0.005;
            }
            // The first sound of a word is softer than the rest of it.
            self.before.extend(frame);
            let over = self.before.len().saturating_sub(RATE * 3 / 10);
            self.before.drain(..over);
            self.loud = if loudness > on { self.loud + 1 } else { 0 };
            if self.loud < 4 {
                return Heard::Nothing;
            }
            (self.speaking, self.quiet) = (true, 0);
            self.said = self.before.drain(..).collect();
            return Heard::Begun;
        }
        self.said.extend(frame);
        self.quiet = if loudness < off { self.quiet + 1 } else { 0 };
        if self.quiet < 36 && self.said.len() < LONGEST {
            return Heard::Nothing;
        }
        (self.speaking, self.loud) = (false, 0);
        let said = std::mem::take(&mut self.said);
        let spoken = said.len().saturating_sub(self.quiet as usize * FRAME);
        if spoken < RATE * 35 / 100 { Heard::Dropped } else { Heard::Whole(said) }
    }
}

/// The open microphone. Dropping it closes it.
pub struct Voice {
    stop: Arc<AtomicBool>,
    now: Arc<Mutex<Now>>,
}

impl Voice {
    /// `said` gets every stretch of speech as text, `changed` is called when `now` is another.
    pub fn open(said: impl Fn(String) + Send + 'static, changed: impl Fn(&Now) + Send + 'static) -> Voice {
        let (stop, now) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Now::Loading)));
        let voice = Voice { stop: stop.clone(), now: now.clone() };
        std::thread::spawn(move || {
            let tell = |to: Now| {
                let other = now.lock().map(|mut now| std::mem::replace(&mut *now, to.clone()) != to).unwrap_or(false);
                // One the user closed says nothing any more: another may be open already.
                if other && !stop.load(Ordering::Relaxed) {
                    changed(&to);
                }
            };
            let done = || stop.load(Ordering::Relaxed);
            let ran = (|| {
                let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).div_ceil(2).clamp(1, 4);
                let whisper = Whisper::load(&files::voice(), threads)?;
                if done() {
                    return Ok(());
                }
                let (send, sound) = channel();
                let _open = mic::open(send, stop.clone())?;
                tell(Now::Listening);
                hear(&whisper, &sound, &done, &tell, &said)
            })();
            tell(ran.map_or_else(Now::Failed, |()| Now::Off));
        });
        voice
    }

    pub fn now(&self) -> Now {
        self.now.lock().map(|now| now.clone()).unwrap_or_default()
    }

    pub fn close(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.close();
    }
}

fn hear(whisper: &Whisper, sound: &Receiver<Vec<f32>>, done: &dyn Fn() -> bool, tell: &dyn Fn(Now), said: &dyn Fn(String)) -> Result<(), String> {
    let (mut ear, mut waiting) = (Ear::new(), Vec::new());
    while !done() {
        match sound.recv_timeout(Duration::from_millis(200)) {
            Ok(more) => waiting.extend(more),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return if done() { Ok(()) } else { Err(String::from("The microphone stopped.")) },
        }
        let whole = waiting.len() / FRAME * FRAME;
        for frame in waiting.drain(..whole).collect::<Vec<_>>().chunks_exact(FRAME) {
            match ear.take(frame) {
                Heard::Nothing => {}
                Heard::Begun => tell(Now::Hearing),
                Heard::Dropped => tell(Now::Listening),
                Heard::Whole(speech) => {
                    tell(Now::Writing);
                    let text = whisper.hear(&speech)?;
                    // What was said before the button was pressed again still counts.
                    if let Some(text) = text {
                        said(text);
                    }
                    tell(Now::Listening);
                }
            }
        }
    }
    Ok(())
}

/// Another speed of the sound: 16,000 numbers a second are wanted.
struct Resampler {
    step: f64,
    place: f64,
    before: Option<f32>,
}

impl Resampler {
    fn new(from: usize) -> Resampler {
        Resampler { step: from as f64 / RATE as f64, place: 0.0, before: None }
    }
    fn run(&mut self, sound: &[f32]) -> Vec<f32> {
        let mut out = Vec::with_capacity((sound.len() as f64 / self.step) as usize + 1);
        for &x in sound {
            let Some(before) = self.before.replace(x) else { continue };
            while self.place < 1.0 {
                out.push(before + (x - before) * self.place as f32);
                self.place += self.step;
            }
            self.place -= 1.0;
        }
        out
    }
}

/// The sound of a WAV file with 16 bits, for the tests and for `NATTER_VOICE_FILE`.
pub fn wav(bytes: &[u8]) -> Result<Vec<f32>, String> {
    if bytes.len() < 44 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(String::from("not a WAV file"));
    }
    let (mut at, mut channels, mut rate) = (12, 1, RATE);
    while at + 8 <= bytes.len() {
        let long = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]) as usize;
        let part = &bytes[at + 8..at.saturating_add(8 + long).min(bytes.len())];
        match &bytes[at..at + 4] {
            b"fmt " if part.len() >= 16 => {
                channels = usize::from(part[2]).max(1);
                rate = u32::from_le_bytes([part[4], part[5], part[6], part[7]]) as usize;
                if (part[0], part[14]) != (1, 16) {
                    return Err(String::from("only WAV files with 16 bits are read"));
                }
            }
            b"data" => {
                let one: Vec<f32> = part.chunks_exact(2 * channels).map(|f| f.chunks_exact(2).map(|s| f32::from(i16::from_le_bytes([s[0], s[1]])) / 32768.0).sum::<f32>() / channels as f32).collect();
                return Ok(if rate == RATE { one } else { Resampler::new(rate).run(&one) });
            }
            _ => {}
        }
        at = at.saturating_add(8 + long + long % 2);
    }
    Err(String::from("no sound in the WAV file"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f32, loud: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize).map(|n| (n as f32 * 0.2).sin() * loud).collect()
    }

    fn stretches(sound: &[f32]) -> Vec<f32> {
        let mut ear = Ear::new();
        sound.chunks_exact(FRAME).filter_map(|frame| match ear.take(frame) { Heard::Whole(said) => Some(said.len() as f32 / RATE as f32), _ => None }).collect()
    }

    #[test]
    fn speech_is_told_from_silence_and_from_a_knock() {
        let sound = [tone(1.0, 0.003), tone(1.2, 0.2), tone(1.5, 0.003), tone(0.12, 0.4), tone(1.5, 0.003), tone(0.9, 0.1), tone(1.0, 0.003)].concat();
        let found = stretches(&sound);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!((1.9..2.4).contains(&found[0]) && (1.6..2.1).contains(&found[1]), "{found:?}");
        // Someone who never stops is written down in parts.
        assert_eq!(stretches(&tone(60.0, 0.2)).len(), 2);
    }

    #[test]
    fn sound_of_another_speed_keeps_its_length() {
        let made = Resampler::new(48_000).run(&tone(1.0, 0.5).repeat(3));
        assert!((15_990..=16_010).contains(&made.len()), "{}", made.len());
        assert!(wav(b"RIFF").is_err());
    }
}
