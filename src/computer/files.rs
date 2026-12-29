//! The two models of the text recognition and the one of the voice: fetched once, at the first use, into the folder of the
//! engines, and checked against the sums written here.

use super::ocr::Reader;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

struct File {
    name: &'static str,
    at: &'static str,
    size: u64,
    sum: &'static str,
}

const FIND: File = File {
    name: "find.onnx",
    at: "PP-OCRv5_mobile_det_onnx/resolve/e6f4fa85f00e168c862bc462aebca69eef9b3d3d/inference.onnx",
    size: 4_826_518,
    sum: "a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d",
};

/// What can be read, with the words for the user.
pub const LETTERS: [(&str, &str); 2] = [("latin", "Latin letters (English and most of Europe)"), ("main", "Chinese, Japanese and English")];

fn read_files(letters: &str) -> [File; 2] {
    match letters {
        "main" => [
            File { name: "main.onnx", at: "PP-OCRv5_mobile_rec_onnx/resolve/ed152b8b495f84de93cda5709d768548a9127622/inference.onnx", size: 16_534_782, sum: "da72dc72ca4dc220df0dfde68c1dedc31c58d3e76a25871122e5056227d50092" },
            File { name: "main.yml", at: "PP-OCRv5_mobile_rec_onnx/resolve/ed152b8b495f84de93cda5709d768548a9127622/inference.yml", size: 148_345, sum: "5dfeb2777f6d0db8177d8128a8acfcf6e6276dc4ac73ea3bf0dc06d6a5e85d8e" },
        ],
        _ => [
            File { name: "latin.onnx", at: "latin_PP-OCRv5_mobile_rec_onnx/resolve/89d3a50e2c27e2e7cceeab0e944c25c807d5db4f/inference.onnx", size: 8_042_023, sum: "7888113072263cb471b93f66dd5e2ad70548dc526fa1ace760d0d973dd121498" },
            File { name: "latin.yml", at: "latin_PP-OCRv5_mobile_rec_onnx/resolve/89d3a50e2c27e2e7cceeab0e944c25c807d5db4f/inference.yml", size: 6_817, sum: "0bbe984570f597af3638e50bdf2e8276f3ab26a61966096538b3b0d1849f5c84" },
        ],
    }
}

/// What the user says is written down with this one: Whisper for English, as Autumn Air has it.
pub const VOICE: &str = "voice";
const SPEECH: File = File {
    name: "ggml-base.en-q5_1.bin",
    at: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en-q5_1.bin",
    size: 59_721_011,
    sum: "4baf70dd0d7c4247ba2b81fafd9c01005ac77c2f9ef064e00dcf195d0e2fdd2f",
};

/// Where the model of the voice is, or will be.
pub fn voice() -> PathBuf {
    folder().join(SPEECH.name)
}

/// The files of one kind of letters, or of the voice.
fn files_of(kind: &str) -> Vec<File> {
    if kind == VOICE { vec![SPEECH] } else { std::iter::once(FIND).chain(read_files(kind)).collect() }
}

fn known(letters: &str) -> &'static str {
    if letters == VOICE {
        return VOICE;
    }
    LETTERS.iter().find(|(name, _)| *name == letters).map_or(LETTERS[0].0, |(name, _)| name)
}

pub fn folder() -> PathBuf {
    // The tests and the hand tool share one that is there already.
    if let Some(place) = std::env::var_os("NATTER_RECOGNITION") {
        return PathBuf::from(place);
    }
    crate::engines::root().join("recognition")
}

/// Where the recognition stands.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum State {
    #[default]
    Missing,
    /// Fetched so far, of all, in bytes.
    Coming(u64, u64),
    Ready,
    Failed(String),
}

#[derive(Default)]
struct Held {
    readers: HashMap<&'static str, Arc<Reader>>,
    coming: HashMap<&'static str, (u64, u64)>,
    failed: HashMap<&'static str, String>,
}

fn held() -> MutexGuard<'static, Held> {
    static HELD: std::sync::OnceLock<Mutex<Held>> = std::sync::OnceLock::new();
    HELD.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn there(letters: &str) -> bool {
    let folder = folder();
    let whole = |file: &File| fs::metadata(folder.join(file.name)).is_ok_and(|m| m.len() == file.size);
    files_of(letters).iter().all(whole)
}

pub fn state(letters: &str) -> State {
    let letters = known(letters);
    let held = held();
    if let Some((done, whole)) = held.coming.get(letters) {
        return State::Coming(*done, *whole);
    }
    if held.readers.contains_key(letters) || there(letters) {
        return State::Ready;
    }
    held.failed.get(letters).map_or(State::Missing, |why| State::Failed(why.clone()))
}

/// Bytes to fetch for these letters.
pub fn size(letters: &str) -> u64 {
    files_of(known(letters)).iter().map(|f| f.size).sum::<u64>()
}

/// Begins to fetch what is missing. `done` is called at every step.
pub fn fetch(letters: &str, done: impl Fn() + Send + 'static) {
    let letters = known(letters);
    {
        let mut held = held();
        if held.coming.contains_key(letters) || there(letters) {
            return;
        }
        held.failed.remove(letters);
        held.coming.insert(letters, (0, size(letters)));
    }
    std::thread::spawn(move || {
        let folder = folder();
        let files = files_of(letters);
        let mut before = 0;
        let mut told = Instant::now();
        let mut made = Ok(());
        for file in &files {
            made = one(&folder, file, &mut |bytes| {
                if let Some(coming) = self::held().coming.get_mut(letters) {
                    coming.0 = before + bytes;
                }
                if told.elapsed() > Duration::from_millis(250) {
                    told = Instant::now();
                    done();
                }
            });
            if made.is_err() {
                break;
            }
            before += file.size;
        }
        {
            let mut held = held();
            held.coming.remove(letters);
            if let Err(why) = made {
                held.failed.insert(letters, why);
            }
        }
        done();
    });
}

fn one(folder: &Path, file: &File, tell: &mut dyn FnMut(u64)) -> Result<(), String> {
    let place = folder.join(file.name);
    if fs::metadata(&place).is_ok_and(|m| m.len() == file.size) {
        return Ok(());
    }
    fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(60)).build();
    let answer = agent.get(&if file.at.contains("://") { file.at.to_string() } else { format!("https://huggingface.co/PaddlePaddle/{}", file.at) }).call().map_err(|e| format!("the download failed ({e}). It needs the internet once"))?;
    let part = folder.join(format!(".{}-{}", file.name, crate::store::new_id()));
    let made = (|| {
        let mut out = fs::File::create(&part).map_err(|e| e.to_string())?;
        // A little more than expected is enough to know that it is not the file.
        let (mut from, mut sum, mut buffer, mut bytes) = (answer.into_reader().take(file.size + 1), Sha256::new(), vec![0u8; 1 << 16], 0);
        loop {
            let read = from.read(&mut buffer).map_err(|e| format!("the download broke off: {e}"))?;
            if read == 0 {
                break;
            }
            sum.update(&buffer[..read]);
            out.write_all(&buffer[..read]).map_err(|e| e.to_string())?;
            bytes += read as u64;
            tell(bytes);
        }
        let got: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != file.sum {
            return Err(String::from("the download does not have the expected checksum, so it was thrown away"));
        }
        drop(out);
        fs::rename(&part, &place).map_err(|e| e.to_string())
    })();
    if made.is_err() {
        let _ = fs::remove_file(&part);
    }
    made
}

/// The reader, when its files are there. Loading takes a moment the first time.
pub fn reader(letters: &str) -> Option<Arc<Reader>> {
    let letters = known(letters);
    if letters == VOICE {
        return None;
    }
    if let Some(reader) = held().readers.get(letters) {
        return Some(reader.clone());
    }
    if !there(letters) {
        return None;
    }
    let folder = folder();
    let [model, words] = read_files(letters);
    // Half of the processor, for the model may be written on it at the same time.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).div_ceil(2).clamp(2, 8);
    match Reader::load(&folder.join(FIND.name), &folder.join(model.name), &folder.join(words.name), threads) {
        Ok(reader) => {
            let reader = Arc::new(reader);
            held().readers.insert(letters, reader.clone());
            Some(reader)
        }
        Err(why) => {
            held().failed.insert(letters, why);
            None
        }
    }
}

/// Waits a while for a download that is on its way.
pub fn wait(letters: &str, most: Duration, stopped: impl Fn() -> bool) -> Option<Arc<Reader>> {
    let until = Instant::now() + most;
    while matches!(state(letters), State::Coming(..)) && Instant::now() < until && !stopped() {
        std::thread::sleep(Duration::from_millis(80));
    }
    reader(letters)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_letters_has_its_files() {
        assert_eq!(size("latin"), 4_826_518 + 8_042_023 + 6_817);
        assert_eq!(size("nonsense"), size("latin"));
        for (letters, _) in LETTERS {
            for file in read_files(letters).iter().chain([&FIND]) {
                assert!(file.sum.len() == 64 && file.at.contains("/resolve/") && !file.at.contains("/main/"), "{}", file.name);
            }
        }
    }
}
