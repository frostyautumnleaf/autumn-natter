//! Speech to text: OpenAI's Whisper, run on the processor in plain Rust.
//!
//! It reads the model file of whisper.cpp (`ggml-base.en-q5_1.bin`, the one Autumn Air uses), which
//! carries the filters of the ear and the words as well as the weights. The arithmetic is that of
//! `rten`, which the text recognition uses too, so the program needs no C++ to be built or shipped.

use rten::ThreadPool;
use rten_gemm::{GemmExecutor, GemmInputA, GemmInputB, GemmOptions};
use rten_simd::{SimdOp, SimdUnaryOp};
use rten_tensor::{Matrix, NdTensorView};
use rten_vecmath::{Gelu, Softmax};
use std::collections::HashMap;
use std::path::Path;

pub const RATE: usize = 16_000;
/// It listens to half a minute at a time.
const SECONDS: usize = 30;
const WINDOW: usize = 400;
const HOP: usize = 160;
const FRAMES: usize = SECONDS * RATE / HOP;
/// The most words of one stretch of speech.
const WORDS: usize = 200;

/// The English models: so many tokens, and the number of the end of a text. The other signs come after it.
const TOKENS: usize = 51_864;
const END: usize = 50_256;

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if n > self.0.len() {
            return Err(String::from("the speech model is cut off"));
        }
        let (now, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(now)
    }
    fn int(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap_or_default()))
    }
    fn count(&mut self, most: usize) -> Result<usize, String> {
        usize::try_from(self.int()?).ok().filter(|n| *n <= most).ok_or_else(|| String::from("this is no speech model"))
    }
    fn floats(&mut self, n: usize) -> Result<Vec<f32>, String> {
        Ok(self.take(n * 4)?.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
    }
}

fn half(bytes: &[u8]) -> f32 {
    let bits = u32::from(u16::from_le_bytes([bytes[0], bytes[1]]));
    let (sign, power, rest) = (bits >> 15, (bits >> 10) & 31, bits & 1023);
    let size = match power {
        0 => rest as f32 * 2f32.powi(-24),
        31 => f32::INFINITY,
        _ => (1.0 + rest as f32 / 1024.0) * 2f32.powi(power as i32 - 15),
    };
    if sign == 1 { -size } else { size }
}

/// The numbers of a tensor. The kinds are those of ggml: 0 and 1 are plain and half floats, 7 is five
/// bits with a scale and a lowest value for every 32 numbers.
fn numbers(kind: i32, count: usize, from: &mut Bytes) -> Result<Vec<f32>, String> {
    match kind {
        0 => from.floats(count),
        1 => Ok(from.take(count * 2)?.chunks_exact(2).map(half).collect()),
        7 => {
            let mut out = Vec::with_capacity(count);
            for block in from.take(count.div_ceil(32) * 24)?.chunks_exact(24) {
                let (scale, low) = (half(block), half(&block[2..]));
                let fifth = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
                for n in 0..32 {
                    // The first sixteen lie in the lower halves of the bytes.
                    let byte = block[8 + n % 16];
                    let four = if n < 16 { byte & 15 } else { byte >> 4 };
                    out.push(scale * f32::from(four | (((fifth >> n) & 1) as u8) << 4) + low);
                }
            }
            out.truncate(count);
            Ok(out)
        }
        _ => Err(format!("the speech model has numbers of an unknown kind ({kind})")),
    }
}

/// Weights and bias of one layer: `outs` rows of `ins` numbers.
struct Linear {
    weight: Vec<f32>,
    bias: Vec<f32>,
    ins: usize,
    outs: usize,
}

struct Norm {
    scale: Vec<f32>,
    shift: Vec<f32>,
}

struct Attention {
    query: Linear,
    key: Linear,
    value: Linear,
    out: Linear,
}

struct Block {
    attention_norm: Norm,
    attention: Attention,
    /// What was heard, looked at by the words.
    cross: Option<(Norm, Attention)>,
    norm: Norm,
    wide: Linear,
    narrow: Linear,
}

pub struct Whisper {
    gemm: GemmExecutor,
    threads: ThreadPool,
    heads: usize,
    size: usize,
    heard: usize,
    filters: Vec<f32>,
    bands: usize,
    words: Vec<Vec<u8>>,
    ear: [Linear; 2],
    ear_places: Vec<f32>,
    ear_blocks: Vec<Block>,
    ear_norm: Norm,
    tokens: Vec<f32>,
    places: Vec<f32>,
    blocks: Vec<Block>,
    norm: Norm,
}

/// What the words so far were turned into, so that each is worked out once.
#[derive(Default)]
struct Kept {
    keys: Vec<f32>,
    values: Vec<f32>,
}

fn view(data: &[f32], rows: usize, cols: usize) -> Matrix<'_, f32> {
    NdTensorView::from_data([rows, cols], &data[..rows * cols])
}

impl Whisper {
    pub fn load(path: &Path, threads: usize) -> Result<Whisper, String> {
        let file = std::fs::read(path).map_err(|e| format!("the speech model cannot be read: {e}"))?;
        let mut from = Bytes(&file);
        if from.int()? != 0x6767_6d6c {
            return Err(String::from("this is no speech model"));
        }
        let mut read = || from.count(1 << 20);
        let (token_count, heard, size, heads, ear_layers) = (read()?, read()?, read()?, read()?, read()?);
        let (word_places, word_size, _, layers, bands, _) = (read()?, read()?, read()?, read()?, read()?, read()?);
        if token_count != TOKENS || size != word_size || heads == 0 || size % heads != 0 {
            return Err(String::from("this speech model is built in another way"));
        }
        let (rows, cols) = (from.count(1000)?, from.count(10_000)?);
        if rows != bands || cols != WINDOW / 2 + 1 {
            return Err(String::from("this speech model listens in another way"));
        }
        let filters = from.floats(rows * cols)?;
        let mut words = Vec::new();
        for _ in 0..from.count(1 << 20)? {
            let long = from.count(1 << 16)?;
            words.push(from.take(long)?.to_vec());
        }
        let mut all: HashMap<String, Vec<f32>> = HashMap::new();
        while !from.0.is_empty() {
            let (dims, long, kind) = (from.count(4)?, from.count(200)?, from.int()?);
            let mut count = 1usize;
            for _ in 0..dims {
                count = count.checked_mul(from.count(1 << 28)?).filter(|n| *n <= 1 << 28).ok_or("this is no speech model")?;
            }
            let name = String::from_utf8_lossy(from.take(long)?).into_owned();
            all.insert(name, numbers(kind, count, &mut from)?);
        }
        let mut one = |name: String, count: usize| all.remove(&name).filter(|w| w.len() == count).ok_or_else(|| format!("the speech model has no fitting “{name}”"));
        let mut linear = |name: String, ins: usize, outs: usize, bias: bool| -> Result<Linear, String> {
            Ok(Linear { weight: one(format!("{name}.weight"), ins * outs)?, bias: if bias { one(format!("{name}.bias"), outs)? } else { Vec::new() }, ins, outs })
        };
        let ear = [linear("encoder.conv1".into(), bands * 3, size, true)?, linear("encoder.conv2".into(), size * 3, size, true)?];
        let mut block = |at: String, cross: bool| -> Result<Block, String> {
            let mut norm = |name: &str| -> Result<Norm, String> {
                let Linear { weight, bias, .. } = linear(format!("{at}.{name}"), 1, size, true)?;
                Ok(Norm { scale: weight, shift: bias })
            };
            let (attention_norm, last) = (norm("attn_ln")?, norm("mlp_ln")?);
            let cross_norm = if cross { Some(norm("cross_attn_ln")?) } else { None };
            let mut attention = |name: &str| -> Result<Attention, String> {
                let mut part = |which: &str, bias: bool| linear(format!("{at}.{name}.{which}"), size, size, bias);
                Ok(Attention { query: part("query", true)?, key: part("key", false)?, value: part("value", true)?, out: part("out", true)? })
            };
            let own = attention("attn")?;
            let cross = match cross_norm {
                Some(norm) => Some((norm, attention("cross_attn")?)),
                None => None,
            };
            Ok(Block { attention_norm, attention: own, cross, norm: last, wide: linear(format!("{at}.mlp.0"), size, size * 4, true)?, narrow: linear(format!("{at}.mlp.2"), size * 4, size, true)? })
        };
        let ear_blocks = (0..ear_layers).map(|n| block(format!("encoder.blocks.{n}"), false)).collect::<Result<_, _>>()?;
        let blocks = (0..layers).map(|n| block(format!("decoder.blocks.{n}"), true)).collect::<Result<_, _>>()?;
        let mut norm = |name: &str| -> Result<Norm, String> {
            let Linear { weight, bias, .. } = linear(name.into(), 1, size, true)?;
            Ok(Norm { scale: weight, shift: bias })
        };
        let (ear_norm, last) = (norm("encoder.ln_post")?, norm("decoder.ln")?);
        Ok(Whisper {
            gemm: GemmExecutor::new(),
            threads: ThreadPool::with_num_threads(threads.max(1)),
            heads,
            size,
            heard,
            filters,
            bands,
            words,
            ear,
            ear_places: one("encoder.positional_embedding".into(), heard * size)?,
            ear_blocks,
            ear_norm,
            tokens: one("decoder.token_embedding.weight".into(), token_count * size)?,
            places: one("decoder.positional_embedding".into(), word_places * size)?,
            blocks,
            norm: last,
        })
    }

    /// What was said in at most half a minute of sound; nothing when nobody spoke.
    pub fn hear(&self, sound: &[f32]) -> Result<Option<String>, String> {
        self.threads.run(|| {
            let sound = &sound[..sound.len().min(SECONDS * RATE)];
            let heard = self.listen(self.bands_of(sound))?;
            self.write(&heard, sound.len() as f32 / RATE as f32)
        })
    }

    fn times(&self, a: Matrix<'_, f32>, b: Matrix<'_, f32>, scale: f32, out: &mut [f32]) -> Result<(), String> {
        self.gemm.gemm(out, GemmInputA::Unpacked(a), GemmInputB::Unpacked(b), GemmOptions { alpha: scale, ..Default::default() }).map_err(|e| e.to_string())
    }

    fn through(&self, layer: &Linear, x: &[f32]) -> Result<Vec<f32>, String> {
        let rows = x.len() / layer.ins;
        let mut out = vec![0.0; rows * layer.outs];
        self.times(view(x, rows, layer.ins), view(&layer.weight, layer.outs, layer.ins).transposed(), 1.0, &mut out)?;
        if !layer.bias.is_empty() {
            for row in out.chunks_exact_mut(layer.outs) {
                row.iter_mut().zip(&layer.bias).for_each(|(x, b)| *x += b);
            }
        }
        Ok(out)
    }

    /// The sound as the ear has it: how loud each of 80 bands is, every hundredth of a second.
    fn bands_of(&self, sound: &[f32]) -> Vec<f32> {
        let edge = WINDOW / 2;
        let mut padded: Vec<f32> = (0..edge).map(|n| sound.get(edge - n).copied().unwrap_or(0.0)).collect();
        padded.extend_from_slice(sound);
        padded.resize(edge + SECONDS * RATE + WINDOW, 0.0);
        let turn = |n: usize| 2.0 * std::f64::consts::PI * n as f64 / WINDOW as f64;
        let window: Vec<f32> = (0..WINDOW).map(|n| (0.5 - 0.5 * turn(n).cos()) as f32).collect();
        let high = WINDOW / 2 + 1;
        // Beyond the sound there is only silence, which has one value.
        let busy = FRAMES.min((sound.len() + WINDOW) / HOP + 1);
        let mut frames = vec![0.0; busy * WINDOW];
        for (n, frame) in frames.chunks_exact_mut(WINDOW).enumerate() {
            frame.iter_mut().zip(&padded[n * HOP..]).zip(&window).for_each(|((out, x), w)| *out = x * w);
        }
        let waves = |of: fn(f64) -> f64| -> Vec<f32> { (0..high * WINDOW).map(|at| of(turn((at / WINDOW) * (at % WINDOW) % WINDOW)) as f32).collect() };
        let (mut power, mut other) = (vec![0.0; busy * high], vec![0.0; busy * high]);
        let _ = self.times(view(&frames, busy, WINDOW), view(&waves(f64::cos), high, WINDOW).transposed(), 1.0, &mut power);
        let _ = self.times(view(&frames, busy, WINDOW), view(&waves(f64::sin), high, WINDOW).transposed(), 1.0, &mut other);
        power.iter_mut().zip(&other).for_each(|(a, b)| *a = *a * *a + b * b);
        let mut out = vec![1e-10f32; FRAMES * self.bands];
        let _ = self.times(view(&power, busy, high), view(&self.filters, self.bands, high).transposed(), 1.0, &mut out[..busy * self.bands]);
        out.iter_mut().for_each(|x| *x = x.max(1e-10).log10());
        let floor = out.iter().copied().fold(f32::MIN, f32::max) - 8.0;
        out.iter_mut().for_each(|x| *x = (x.max(floor) + 4.0) / 4.0);
        out
    }

    /// Three neighbours in time at once, every `step`-th.
    fn folded(&self, layer: &Linear, x: &[f32], step: usize) -> Result<Vec<f32>, String> {
        let wide = layer.ins / 3;
        let (long, count) = (x.len() / wide, x.len() / wide / step);
        let mut near = vec![0.0; count * layer.ins];
        for (n, row) in near.chunks_exact_mut(layer.ins).enumerate() {
            for k in 0..3 {
                // One silent neighbour on each side.
                let Some(at) = (n * step + k).checked_sub(1).filter(|at| *at < long) else { continue };
                // The weights have the three neighbours of a band beside one another.
                for (band, value) in x[at * wide..(at + 1) * wide].iter().enumerate() {
                    row[band * 3 + k] = *value;
                }
            }
        }
        let mut out = self.through(layer, &near)?;
        Gelu {}.map_mut(&mut out);
        Ok(out)
    }

    fn listen(&self, bands: Vec<f32>) -> Result<Vec<f32>, String> {
        let first = self.folded(&self.ear[0], &bands, 1)?;
        let mut x = self.folded(&self.ear[1], &first, 2)?;
        if x.len() != self.heard * self.size {
            return Err(String::from("this speech model listens in another way"));
        }
        x.iter_mut().zip(&self.ear_places).for_each(|(x, p)| *x += p);
        for block in &self.ear_blocks {
            let near = normed(&block.attention_norm, &x);
            let (keys, values) = (self.through(&block.attention.key, &near)?, self.through(&block.attention.value, &near)?);
            add(&mut x, &self.look(&block.attention, &near, &keys, &values)?);
            self.think(block, &mut x)?;
        }
        Ok(normed(&self.ear_norm, &x))
    }

    fn think(&self, block: &Block, x: &mut [f32]) -> Result<(), String> {
        let mut wide = self.through(&block.wide, &normed(&block.norm, x))?;
        Gelu {}.map_mut(&mut wide);
        add(x, &self.through(&block.narrow, &wide)?);
        Ok(())
    }

    /// Every row of `x` looks for what fits it among the keys and takes their values.
    fn look(&self, with: &Attention, x: &[f32], keys: &[f32], values: &[f32]) -> Result<Vec<f32>, String> {
        let (rows, there, part) = (x.len() / self.size, keys.len() / self.size, self.size / self.heads);
        let queries = self.through(&with.query, x)?;
        let mut out = vec![0.0; x.len()];
        let mut fits = vec![0.0; rows * there];
        let mut seen = vec![0.0; rows * part];
        let whole = |data: &'_ [f32], rows: usize| -> Vec<f32> { data[..rows * self.size].to_vec() };
        let (queries, keys, values) = (whole(&queries, rows), whole(keys, there), whole(values, there));
        for head in 0..self.heads {
            let of = |data: &[f32]| -> Vec<f32> { data.chunks_exact(self.size).flat_map(|row| &row[head * part..(head + 1) * part]).copied().collect() };
            let (q, k, v) = (of(&queries), of(&keys), of(&values));
            self.times(view(&q, rows, part), view(&k, there, part).transposed(), (part as f32).powf(-0.5), &mut fits)?;
            for row in fits.chunks_exact_mut(there) {
                Softmax::new_mut(row).dispatch();
            }
            self.times(view(&fits, rows, there), view(&v, there, part), 1.0, &mut seen)?;
            for (row, from) in out.chunks_exact_mut(self.size).zip(seen.chunks_exact(part)) {
                row[head * part..(head + 1) * part].copy_from_slice(from);
            }
        }
        self.through(&with.out, &out)
    }

    /// The next word, one after another, until the text ends.
    fn write(&self, heard: &[f32], seconds: f32) -> Result<Option<String>, String> {
        let end = END;
        // Behind the end come the start, the languages and the tasks, then "nobody speaks" and "no times".
        let silent = end + 105;
        let begin = [end + 1, end + 106];
        let across: Vec<Kept> = self
            .blocks
            .iter()
            .map(|block| {
                let (_, cross) = block.cross.as_ref().ok_or("a block that does not listen")?;
                Ok(Kept { keys: self.through(&cross.key, heard)?, values: self.through(&cross.value, heard)? })
            })
            .collect::<Result<_, String>>()?;
        let mut kept: Vec<Kept> = self.blocks.iter().map(|_| Kept::default()).collect();
        let (mut text, mut said, mut sure): (Vec<u8>, Vec<usize>, f32) = (Vec::new(), Vec::new(), 0.0);
        let mut quiet = 0.0;
        // Nobody says more than some eight words' parts in a second.
        let most = WORDS.min(12 + (seconds * 9.0) as usize);
        let mut next = begin[0];
        for at in 0..begin.len() + most {
            let mut scores = self.step(next, at, &across, &mut kept)?;
            if at == 0 {
                let mut all = scores.clone();
                Softmax::new_mut(&mut all).dispatch();
                quiet = all[silent];
            }
            if at + 1 < begin.len() {
                next = begin[at + 1];
                continue;
            }
            scores[end + 1..].fill(f32::NEG_INFINITY);
            if said.is_empty() {
                // It does not begin with nothing.
                scores[end] = f32::NEG_INFINITY;
                if let Some(blank) = self.words.iter().position(|w| w == b" ") {
                    scores[blank] = f32::NEG_INFINITY;
                }
            }
            Softmax::new_mut(&mut scores).dispatch();
            let (best, sureness) = scores.iter().copied().enumerate().fold((end, 0.0), |a, b| if b.1 > a.1 { b } else { a });
            sure += sureness.max(1e-9).ln();
            if best == end {
                break;
            }
            said.push(best);
            text.extend_from_slice(self.words.get(best).map_or(&[][..], Vec::as_slice));
            // A sound it cannot make out sends it round in circles.
            let circles = (1..=8).any(|long| said.len() >= long * 4 && (1..4).all(|n| said[said.len() - long..] == said[said.len() - long * (n + 1)..said.len() - long * n]));
            if circles {
                return Ok(None);
            }
            next = best;
        }
        let doubtful = sure / (said.len() + 1) as f32 <= -1.0;
        if quiet > 0.8 || (quiet > 0.6 && doubtful) {
            return Ok(None);
        }
        Ok(clean(&String::from_utf8_lossy(&text)))
    }

    /// Takes in one word and says how likely each could follow it.
    fn step(&self, word: usize, at: usize, across: &[Kept], kept: &mut [Kept]) -> Result<Vec<f32>, String> {
        let size = self.size;
        let place = self.places.get(at * size..(at + 1) * size).ok_or("the text is too long")?;
        let mut x: Vec<f32> = self.tokens[word * size..(word + 1) * size].iter().zip(place).map(|(a, b)| a + b).collect();
        for ((block, across), kept) in self.blocks.iter().zip(across).zip(kept) {
            let near = normed(&block.attention_norm, &x);
            kept.keys.extend(self.through(&block.attention.key, &near)?);
            kept.values.extend(self.through(&block.attention.value, &near)?);
            add(&mut x, &self.look(&block.attention, &near, &kept.keys, &kept.values)?);
            if let Some((norm, cross)) = &block.cross {
                let near = normed(norm, &x);
                add(&mut x, &self.look(cross, &near, &across.keys, &across.values)?);
            }
            self.think(block, &mut x)?;
        }
        let x = normed(&self.norm, &x);
        let mut out = vec![0.0; TOKENS];
        self.times(view(&x, 1, size), view(&self.tokens, TOKENS, size).transposed(), 1.0, &mut out)?;
        Ok(out)
    }
}

fn add(x: &mut [f32], more: &[f32]) {
    x.iter_mut().zip(more).for_each(|(x, m)| *x += m);
}

fn normed(norm: &Norm, x: &[f32]) -> Vec<f32> {
    let size = norm.scale.len();
    let mut out = Vec::with_capacity(x.len());
    for row in x.chunks_exact(size) {
        let middle = row.iter().sum::<f32>() / size as f32;
        let spread = (row.iter().map(|v| (v - middle) * (v - middle)).sum::<f32>() / size as f32 + 1e-5).sqrt();
        out.extend(row.iter().zip(&norm.scale).zip(&norm.shift).map(|((v, scale), shift)| (v - middle) / spread * scale + shift));
    }
    out
}

/// Without what it writes for noises: "[BLANK_AUDIO]", "(music)", "*coughs*".
pub fn clean(text: &str) -> Option<String> {
    let text = text.trim();
    let noise = [('[', ']'), ('(', ')'), ('*', '*')].iter().any(|(a, b)| text.starts_with(*a) && text.ends_with(*b));
    (text.chars().filter(|c| c.is_alphanumeric()).count() >= 2 && !noise).then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_every_kind_are_read() {
        assert_eq!([half(&[0x00, 0x3c]), half(&[0x00, 0xc0]), half(&[0x00, 0x38])], [1.0, -2.0, 0.5]);
        // Scale 0.5, lowest value -2: the number n is n * 0.5 - 2.
        let mut block = vec![0x00, 0x38, 0x00, 0xc0, 0, 0, 0xff, 0xff];
        block.extend((0..16u8).map(|n| n | n << 4));
        let read = numbers(7, 32, &mut Bytes(&block)).unwrap();
        assert_eq!((read[0], read[15], read[16], read[31]), (-2.0, 5.5, 6.0, 13.5));
        assert!(numbers(7, 64, &mut Bytes(&block)).is_err());
    }

    #[test]
    fn noises_are_no_words() {
        assert_eq!(clean(" [BLANK_AUDIO]"), None);
        assert_eq!(clean(" (upbeat music)"), None);
        assert_eq!(clean(" ."), None);
        assert_eq!(clean(" Open the calculator."), Some("Open the calculator.".into()));
    }

    // With the files of the voice in `NATTER_VOICE`: the recording of whisper.cpp, and silence.
    #[test]
    #[ignore]
    fn a_recording_is_written_down() {
        let folder = std::path::PathBuf::from(std::env::var("NATTER_VOICE").unwrap());
        let begun = std::time::Instant::now();
        let whisper = Whisper::load(&folder.join("ggml-base.en-q5_1.bin"), 8).unwrap();
        eprintln!("loaded in {:?}", begun.elapsed());
        let sound = super::super::wav(&std::fs::read(folder.join("jfk.wav")).unwrap()).unwrap();
        let begun = std::time::Instant::now();
        let text = whisper.hear(&sound).unwrap().unwrap();
        eprintln!("{text}\nin {:?}", begun.elapsed());
        assert_eq!(text, "And so my fellow Americans, ask not what your country can do for you, ask what you can do for your country.");
        assert_eq!(whisper.hear(&vec![0.0; RATE * 3]).unwrap(), None);
        let hiss: Vec<f32> = (0..RATE * 4).map(|n| ((n * 7919 % 1000) as f32 / 1000.0 - 0.5) * 0.02).collect();
        eprintln!("hiss: {:?}", whisper.hear(&hiss).unwrap());
    }
}
