// Read strings from the header of a GGUF model file. The file is opened read-only, and the
// header is scanned until the wanted key is found. The tensor data is never touched, so a big
// model costs a few reads only.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

// The magic of a GGUF file, read as a little-endian number.
const MAGIC: u32 = 0x46_55_47_47;
// A key length above this means a corrupt file, not a key.
const MAX_KEY: u64 = 1 << 20;
// A string length above this means a corrupt file, not a string.
const MAX_STRING: u64 = 1 << 30;
// An array count above this means a corrupt file, not a count.
const MAX_ARRAY: u64 = 1 << 30;

// The size of a fixed-size value, in bytes. None means the type is not fixed size, so the value
// cannot be skipped.
fn fixed_size(vtype: u32) -> Option<u64> {
    match vtype {
        0 | 1 | 7 => Some(1),
        2 | 3 => Some(2),
        4..=6 => Some(4),
        10..=12 => Some(8),
        _ => None,
    }
}

fn read_u64<F: Read + Seek>(file: &mut F) -> Option<u64> {
    let mut raw = [0u8; 8];
    file.read_exact(&mut raw).ok()?;
    Some(u64::from_le_bytes(raw))
}

fn read_u32<F: Read + Seek>(file: &mut F) -> Option<u32> {
    let mut raw = [0u8; 4];
    file.read_exact(&mut raw).ok()?;
    Some(u32::from_le_bytes(raw))
}

// Read a string value: a length and the bytes.
fn read_string_value<F: Read + Seek>(file: &mut F) -> Option<String> {
    let len = read_u64(file)?;
    if len > MAX_STRING {
        return None;
    }
    let mut raw = vec![0u8; len as usize];
    file.read_exact(&mut raw).ok()?;
    Some(String::from_utf8_lossy(&raw).into_owned())
}

// Move the file past one value of the given type.
fn skip_value<F: Read + Seek>(file: &mut F, vtype: u32) -> bool {
    match vtype {
        8 => {
            let len = match read_u64(file) {
                Some(len) => len,
                None => return false,
            };
            if len > MAX_STRING {
                return false;
            }
            file.seek(SeekFrom::Current(len as i64)).is_ok()
        }
        9 => {
            let atype = match read_u32(file) {
                Some(atype) => atype,
                None => return false,
            };
            let count = match read_u64(file) {
                Some(count) => count,
                None => return false,
            };
            if count > MAX_ARRAY {
                return false;
            }
            if atype == 8 {
                for _ in 0..count {
                    let len = match read_u64(file) {
                        Some(len) => len,
                        None => return false,
                    };
                    if len > MAX_STRING {
                        return false;
                    }
                    if file.seek(SeekFrom::Current(len as i64)).is_err() {
                        return false;
                    }
                }
                true
            } else {
                let size = match fixed_size(atype) {
                    Some(size) => size,
                    None => return false,
                };
                file.seek(SeekFrom::Current((size * count) as i64)).is_ok()
            }
        }
        other => {
            let size = match fixed_size(other) {
                Some(size) => size,
                None => return false,
            };
            file.seek(SeekFrom::Current(size as i64)).is_ok()
        }
    }
}

// Read one string value from the header of a GGUF file.
//
// The header holds the magic, the version, the tensor count, the count of key value pairs, and
// the pairs. A pair is a key string, a value type, and the value. Strings carry a length in
// front. Arrays carry the type of the element and the count.
pub fn read_string(path: &Path, key: &str) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut head = [0u8; 24];
    file.read_exact(&mut head).ok()?;
    let magic = u32::from_le_bytes(head[0..4].try_into().ok()?);
    if magic != MAGIC {
        return None;
    }
    // Bytes 4 to 8 hold the version, and the walk does not need it.
    let kv_count = u64::from_le_bytes(head[16..24].try_into().ok()?);
    for _ in 0..kv_count {
        let klen = read_u64(&mut file)?;
        if klen > MAX_KEY {
            return None;
        }
        let mut raw = vec![0u8; klen as usize];
        file.read_exact(&mut raw).ok()?;
        let name = String::from_utf8_lossy(&raw).into_owned();
        let vtype = read_u32(&mut file)?;
        if name == key {
            if vtype == 8 {
                return read_string_value(&mut file);
            }
            return None;
        }
        if !skip_value(&mut file, vtype) {
            return None;
        }
    }
    None
}

/// Read one whole number from the header of a GGUF file.
pub fn read_number(path: &Path, key: &str) -> Option<u64> {
    let mut file = std::io::BufReader::new(File::open(path).ok()?);
    if read_u32(&mut file)? != MAGIC {
        return None;
    }
    read_u32(&mut file)?;
    read_u64(&mut file)?;
    let keys = read_u64(&mut file)?;
    for _ in 0..keys.min(MAX_ARRAY) {
        let name = read_string_value(&mut file)?;
        let kind = read_u32(&mut file)?;
        if name == key {
            return match kind {
                4 => read_u32(&mut file).map(u64::from),
                10 => read_u64(&mut file),
                _ => None,
            };
        }
        if !skip_value(&mut file, kind) {
            return None;
        }
    }
    None
}

/// Read one true-or-false value from the header of a GGUF file.
pub fn read_flag(path: &Path, key: &str) -> Option<bool> {
    let mut file = std::io::BufReader::new(File::open(path).ok()?);
    if read_u32(&mut file)? != MAGIC {
        return None;
    }
    read_u32(&mut file)?;
    read_u64(&mut file)?;
    let keys = read_u64(&mut file)?;
    for _ in 0..keys.min(MAX_ARRAY) {
        let name = read_string_value(&mut file)?;
        let kind = read_u32(&mut file)?;
        if name == key {
            if kind != 7 {
                return None;
            }
            let mut raw = [0u8; 1];
            file.read_exact(&mut raw).ok()?;
            return Some(raw[0] != 0);
        }
        if !skip_value(&mut file, kind) {
            return None;
        }
    }
    None
}

/// Whether a file is an Unsloth shared MTP head: a head that has no token embedding or output
/// of its own and takes both from the model it drafts for (`nextn_shared_target_tensors`).
/// Strata makes its draft layer from such a file where it sits beside the model, so nothing is
/// fetched for it.
pub fn is_shared_mtp_head(path: &Path) -> bool {
    is_mtp_head(path) && read_flag(path, "qwen4exp.nextn_shared_target_tensors") == Some(true)
}

/// The shape of a model that needs a Strata engine of its own: `q4_lite` for the qwen4exp
/// models of 2048 values wide with 256 experts, as Qwen4-35B-A3B is. Strata's main engine is
/// compiled for the wider Flash-Next of the same architecture name.
pub fn model_shape(path: &Path) -> Option<&'static str> {
    (read_string(path, "general.architecture")? == "qwen4exp"
        && read_number(path, "qwen4exp.embedding_length")? == 2048
        && read_number(path, "qwen4exp.expert_count")? == 256)
        .then_some("q4_lite")
}

/// The bytes of the largest expert of a mixture of experts: the three matrices one expert has
/// in one layer. Only the headers of the model's files are read, and the answer is kept, for
/// it is asked for again with every key of the settings.
pub fn largest_expert_bytes(path: &Path) -> Option<u64> {
    static KEPT: std::sync::Mutex<Vec<(std::path::PathBuf, Option<u64>)>> =
        std::sync::Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(|held| held.into_inner());
    if let Some((_, answer)) = kept.iter().find(|(one, _)| one == path) {
        return *answer;
    }
    let mut layers = std::collections::BTreeMap::new();
    let mut experts = 0;
    for file in shards(path) {
        for (name, dims, bytes) in tensors(&file)? {
            if !name.contains("_exps") || dims.len() != 3 {
                continue;
            }
            experts = dims[2];
            let layer = name.split('.').nth(1).unwrap_or("").to_string();
            *layers.entry(layer).or_insert(0u64) += bytes;
        }
    }
    let answer = layers.values().max().filter(|_| experts > 0).map(|most| most / experts);
    kept.push((path.to_path_buf(), answer));
    answer
}

/// Whether a file is only the MTP head of another model, which is no model to chat with. A
/// full model may carry `MTP` in its name too, so the name alone settles it only for the
/// `mtp-` prefix llama.cpp gives a head. Otherwise the header is read: a head is of a draft
/// architecture, or holds the layers past the model's own and not the first one. A file that
/// cannot be read is taken for a model.
pub fn is_mtp_head(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !name.ends_with(".gguf") || !name.contains("mtp") {
        return false;
    }
    if name.starts_with("mtp-") || name.starts_with("mtp_") {
        return true;
    }
    let arch = read_string(path, "general.architecture").unwrap_or_default();
    if arch.contains("assistant") || arch.contains("mtp") {
        return true;
    }
    let mut layers = false;
    for file in shards(path) {
        let Some(all) = tensors(&file) else {
            return false;
        };
        for (tensor, _, _) in all {
            if tensor.starts_with("blk.0.") {
                return false;
            }
            layers |= tensor.starts_with("blk.");
        }
    }
    layers
}

// The files of a model that is in several, the one named first among them.
pub(crate) fn shards(path: &Path) -> Vec<std::path::PathBuf> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let split = name.strip_suffix(".gguf").and_then(|stem| {
        let (head, count) = stem.rsplit_once("-of-")?;
        let (base, first) = head.rsplit_once('-')?;
        first.parse::<u32>().ok()?;
        Some((base.to_string(), count.to_string(), count.parse::<u32>().ok()?))
    });
    match split {
        Some((base, count, many)) if many <= 1000 => (1..=many)
            .map(|n| path.with_file_name(format!("{base}-{n:05}-of-{count}.gguf")))
            .collect(),
        _ => vec![path.to_path_buf()],
    }
}

// Every tensor of one file: its name, its dimensions and the bytes it takes. The bytes are the
// space to the next tensor, so no table of the types of numbers is needed.
fn tensors(path: &Path) -> Option<Vec<(String, Vec<u64>, u64)>> {
    let mut file = std::io::BufReader::new(File::open(path).ok()?);
    if read_u32(&mut file)? != MAGIC {
        return None;
    }
    read_u32(&mut file)?;
    let count = read_u64(&mut file)?;
    let keys = read_u64(&mut file)?;
    if count > MAX_ARRAY || keys > MAX_ARRAY {
        return None;
    }
    let mut alignment = 32;
    for _ in 0..keys {
        let key = read_string_value(&mut file)?;
        let kind = read_u32(&mut file)?;
        if key == "general.alignment" && kind == 4 {
            alignment = u64::from(read_u32(&mut file)?).max(1);
        } else if !skip_value(&mut file, kind) {
            return None;
        }
    }
    let mut all = Vec::new();
    for _ in 0..count {
        let name = read_string_value(&mut file)?;
        let rank = read_u32(&mut file)?;
        if rank > 8 {
            return None;
        }
        let dims = (0..rank).map(|_| read_u64(&mut file)).collect::<Option<Vec<_>>>()?;
        read_u32(&mut file)?;
        let offset = read_u64(&mut file)?;
        all.push((name, dims, offset));
    }
    let data = file.stream_position().ok()?.div_ceil(alignment) * alignment;
    let end = file.seek(SeekFrom::End(0)).ok()?.checked_sub(data)?;
    let mut offsets: Vec<u64> = all.iter().map(|(_, _, offset)| *offset).collect();
    offsets.sort_unstable();
    Some(
        all.into_iter()
            .map(|(name, dims, offset)| {
                let next = offsets.get(offsets.partition_point(|one| *one <= offset)).copied().unwrap_or(end);
                (name, dims, next.saturating_sub(offset))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn push_key(file: &mut Vec<u8>, key: &str) {
        file.extend_from_slice(&(key.len() as u64).to_le_bytes());
        file.extend_from_slice(key.as_bytes());
    }

    fn push_string(file: &mut Vec<u8>, text: &str) {
        file.extend_from_slice(&(text.len() as u64).to_le_bytes());
        file.extend_from_slice(text.as_bytes());
    }

    // A file with a number, the wanted string, and a string array after it.
    fn write_gguf(dir: &Path, name: &str) -> PathBuf {
        let mut file = Vec::new();
        file.extend_from_slice(b"GGUF");
        file.extend_from_slice(&3u32.to_le_bytes());
        file.extend_from_slice(&0u64.to_le_bytes());
        file.extend_from_slice(&3u64.to_le_bytes());
        push_key(&mut file, "general.architecture");
        file.extend_from_slice(&4u32.to_le_bytes());
        file.extend_from_slice(&7u32.to_le_bytes());
        push_key(&mut file, "tokenizer.chat_template");
        file.extend_from_slice(&8u32.to_le_bytes());
        push_string(&mut file, "{%- if enable_thinking %}X{% endif %}");
        push_key(&mut file, "tokenizer.ggml.tokens");
        file.extend_from_slice(&9u32.to_le_bytes());
        file.extend_from_slice(&8u32.to_le_bytes());
        file.extend_from_slice(&2u64.to_le_bytes());
        push_string(&mut file, "a");
        push_string(&mut file, "bb");
        let path = dir.join(name);
        std::fs::write(&path, &file).unwrap();
        path
    }

    // A head with the keys named, `shared` being the key of Unsloth's shared head when it is some.
    fn write_head(dir: &Path, name: &str, shared: Option<bool>) -> PathBuf {
        let mut file = Vec::new();
        file.extend_from_slice(b"GGUF");
        file.extend_from_slice(&3u32.to_le_bytes());
        file.extend_from_slice(&0u64.to_le_bytes());
        file.extend_from_slice(&(1 + shared.is_some() as u64).to_le_bytes());
        push_key(&mut file, "general.architecture");
        file.extend_from_slice(&8u32.to_le_bytes());
        push_string(&mut file, "qwen4exp");
        if let Some(flag) = shared {
            push_key(&mut file, "qwen4exp.nextn_shared_target_tensors");
            file.extend_from_slice(&7u32.to_le_bytes());
            file.push(flag as u8);
        }
        let path = dir.join(name);
        std::fs::write(&path, &file).unwrap();
        path
    }

    #[test]
    fn a_shared_head_is_told_from_a_head_with_its_own_embedding() {
        let dir = Path::new("uidata/gguf-tests");
        let _ = std::fs::create_dir_all(dir);
        let shared = write_head(dir, "mtp-Flash-shared-Q8_0.gguf", Some(true));
        let own = write_head(dir, "mtp-Flash-Q8_0.gguf", None);
        let off = write_head(dir, "mtp-Flash-unshared-Q8_0.gguf", Some(false));
        assert_eq!(read_flag(&shared, "qwen4exp.nextn_shared_target_tensors"), Some(true));
        assert_eq!(read_flag(&own, "qwen4exp.nextn_shared_target_tensors"), None);
        assert!(is_shared_mtp_head(&shared));
        assert!(!is_shared_mtp_head(&own));
        assert!(!is_shared_mtp_head(&off));
        assert!(!is_shared_mtp_head(Path::new("uidata/gguf-tests/not-here.gguf")));
    }

    #[test]
    fn a_string_key_is_read_from_a_header() {
        // Each test writes a file of its own. Two tests that write the same file at the same
        // time can leave the other one reading a half written file.
        let dir = Path::new("uidata/gguf-tests");
        let _ = std::fs::create_dir_all(dir);
        let path = write_gguf(dir, "with-template.gguf");
        let text = read_string(&path, "tokenizer.chat_template").expect("the key is in the file");
        assert_eq!(text, "{%- if enable_thinking %}X{% endif %}");
    }

    #[test]
    fn a_missing_key_gives_none() {
        let dir = Path::new("uidata/gguf-tests");
        let _ = std::fs::create_dir_all(dir);
        let path = write_gguf(dir, "without-name.gguf");
        assert!(read_string(&path, "general.name").is_none());
    }

    #[test]
    fn a_file_without_the_magic_gives_none() {
        let dir = Path::new("uidata/gguf-tests");
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join("not.gguf");
        std::fs::write(&path, b"not a model file at all").unwrap();
        assert!(read_string(&path, "tokenizer.chat_template").is_none());
    }

    // The bundled test model carries the stock Qwen template. It has the thinking switch, and
    // it has no effort levels.
    #[test]
    fn the_test_model_carries_the_switch() {
        let path = Path::new("../testing_model/Qwen3.5-0.8B-UD-Q6_K_XL.gguf");
        if !path.exists() {
            return;
        }
        let template =
            read_string(path, "tokenizer.chat_template").expect("the template is in the file");
        let options = crate::markdown::analyze_template(&template);
        assert!(options.has_thinking);
        assert!(!options.has_effort);
    }
}
