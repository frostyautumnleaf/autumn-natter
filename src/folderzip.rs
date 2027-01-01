//! A whole folder as one zip archive, written as it is read.
//!
//! The archive goes straight to a file or to the browser that asked for it, so a folder may be
//! larger than the memory. Its folders, its empty folders, the times of its files and the mark of a
//! file that can be run are kept. What is not in it stands in a list at the end of it: a link that
//! leads out of the folder, and a file that could not be read. The records of git are left out, as
//! the list of files in the sidebar leaves them out.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::util::Real;

// From this size on a file is written with the numbers of the large form of the archive. It is
// below 4 GB, for a file that cannot be made smaller grows a little.
const LARGE: u64 = 0xF000_0000;
const FULL32: u32 = u32::MAX;
// The name of the list of what was left out.
const LEFT_OUT: &str = "Not in this archive.txt";

// Files that are packed already. They are stored as they are, which is much faster.
const PACKED: [&str; 34] = [
    "7z", "aac", "apk", "avif", "br", "bz2", "docx", "epub", "flac", "gguf", "gif", "gz", "heic", "jar", "jpeg", "jpg", "m4a", "m4v",
    "mkv", "mov", "mp3", "mp4", "ogg", "opus", "png", "pptx", "rar", "safetensors", "tgz", "webm", "webp", "xlsx", "xz", "zip",
];

struct Entry {
    name: String,
    method: u16,
    time: (u16, u16),
    crc: u32,
    packed: u64,
    size: u64,
    at: u64,
    mode: u32,
}

// Counts what goes through, for the places of the files in the archive.
struct Counted<W> {
    to: W,
    at: u64,
}

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let done = self.to.write(bytes)?;
        self.at += done as u64;
        Ok(done)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.to.flush()
    }
}

fn numbers(out: &mut Vec<u8>, short: &[u16]) {
    short.iter().for_each(|one| out.extend_from_slice(&one.to_le_bytes()));
}

fn longs(out: &mut Vec<u8>, long: &[u32]) {
    long.iter().for_each(|one| out.extend_from_slice(&one.to_le_bytes()));
}

fn larges(out: &mut Vec<u8>, large: &[u64]) {
    large.iter().for_each(|one| out.extend_from_slice(&one.to_le_bytes()));
}

// The clock time of this computer as an archive writes it: the time and the day.
fn clock(when: Option<SystemTime>) -> (u16, u16) {
    const FIRST: (u16, u16) = (0, 0x21);
    let Some(secs) = when.and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map(|at| at.as_secs() as i64) else { return FIRST };
    #[cfg(unix)]
    let (year, month, day, hour, minute, second) = {
        let moment = secs as libc::time_t;
        let mut local: libc::tm = unsafe { std::mem::zeroed() };
        // SAFETY: localtime_r fills the struct it is given.
        if unsafe { libc::localtime_r(&moment, &mut local) }.is_null() {
            return FIRST;
        }
        (i64::from(local.tm_year) + 1900, i64::from(local.tm_mon) + 1, i64::from(local.tm_mday), i64::from(local.tm_hour), i64::from(local.tm_min), i64::from(local.tm_sec))
    };
    #[cfg(not(unix))]
    let (year, month, day, hour, minute, second) = {
        // The day of the calendar from the days since 1970.
        let days = secs.div_euclid(86_400) + 719_468;
        let era = days.div_euclid(146_097);
        let of_era = days.rem_euclid(146_097);
        let years = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * years + years / 4 - years / 100);
        let shifted = (5 * of_year + 2) / 153;
        let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
        let left = secs.rem_euclid(86_400);
        (years + era * 400 + i64::from(month <= 2), month, of_year - (153 * shifted + 2) / 5 + 1, left / 3600, left / 60 % 60, left % 60)
    };
    if !(1980..=2107).contains(&year) {
        return FIRST;
    }
    ((hour << 11 | minute << 5 | second.min(59) / 2) as u16, ((year - 1980) << 9 | month << 5 | day) as u16)
}

struct Writer<W: Write> {
    out: Counted<W>,
    book: Vec<Entry>,
}

impl<W: Write> Writer<W> {
    // One file or, with nothing to read, one folder. `length` is the size the file had when it was
    // looked at: a file that grows meanwhile is taken up to there. What goes wrong with the file
    // itself comes back as its own words, and what goes wrong with the archive as an error.
    fn add(&mut self, name: String, from: Option<(&mut dyn Read, u64)>, when: Option<SystemTime>, mode: u32) -> io::Result<Option<String>> {
        let large = from.as_ref().is_some_and(|(_, length)| *length >= LARGE);
        let ending = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        let method = if from.is_none() || PACKED.contains(&ending.as_str()) { 0 } else { 8 };
        // The sizes follow the file, for they are not known before it is read. A folder has none.
        let follows = if from.is_some() { 0x0808 } else { 0x0800 };
        let time = clock(when);
        let at = self.out.at;
        let mut head = b"PK\x03\x04".to_vec();
        numbers(&mut head, &[if large { 45 } else { 20 }, follows, method, time.0, time.1]);
        longs(&mut head, &[0, if large { FULL32 } else { 0 }, if large { FULL32 } else { 0 }]);
        numbers(&mut head, &[name.len() as u16, if large { 20 } else { 0 }]);
        head.extend_from_slice(name.as_bytes());
        if large {
            numbers(&mut head, &[1, 16]);
            larges(&mut head, &[0, 0]);
        }
        self.out.write_all(&head)?;
        let mut entry = Entry { name, method, time, crc: 0, packed: 0, size: 0, at, mode };
        let mut problem = None;
        if let Some((from, length)) = from {
            let begun = self.out.at;
            let mut sum = flate2::Crc::new();
            let mut from = from.take(length);
            let mut piece = vec![0u8; 128 * 1024];
            let mut pass = |to: &mut dyn Write| -> io::Result<()> {
                loop {
                    let read = match from.read(&mut piece) {
                        Ok(0) => return Ok(()),
                        Ok(read) => read,
                        Err(fault) if fault.kind() == io::ErrorKind::Interrupted => continue,
                        Err(fault) => {
                            problem = Some(format!("only its beginning is here: {fault}"));
                            return Ok(());
                        }
                    };
                    sum.update(&piece[..read]);
                    entry.size += read as u64;
                    to.write_all(&piece[..read])?;
                }
            };
            if method == 8 {
                let mut packer = flate2::write::DeflateEncoder::new(&mut self.out, flate2::Compression::fast());
                pass(&mut packer)?;
                packer.finish()?;
            } else {
                pass(&mut self.out)?;
            }
            entry.crc = sum.sum();
            entry.packed = self.out.at - begun;
            let mut tail = b"PK\x07\x08".to_vec();
            longs(&mut tail, &[entry.crc]);
            if large {
                larges(&mut tail, &[entry.packed, entry.size]);
            } else {
                longs(&mut tail, &[entry.packed as u32, entry.size as u32]);
            }
            self.out.write_all(&tail)?;
        }
        self.book.push(entry);
        Ok(problem)
    }

    // The list of everything in the archive, which is the end of it.
    fn close(mut self) -> io::Result<()> {
        let begin = self.out.at;
        for one in &self.book {
            let folder = one.name.ends_with('/');
            let large = one.size >= LARGE || one.packed >= LARGE;
            let far = one.at >= u64::from(FULL32);
            let mut more = Vec::new();
            if large {
                larges(&mut more, &[one.size, one.packed]);
            }
            if far {
                larges(&mut more, &[one.at]);
            }
            let mut line = b"PK\x01\x02".to_vec();
            let needs = if large || far { 45 } else { 20 };
            // Written by a Unix, which is what the mark of a file that can be run belongs to.
            numbers(&mut line, &[3 << 8 | 45, needs, if folder { 0x0800 } else { 0x0808 }, one.method, one.time.0, one.time.1]);
            longs(&mut line, &[one.crc, if large { FULL32 } else { one.packed as u32 }, if large { FULL32 } else { one.size as u32 }]);
            numbers(&mut line, &[one.name.len() as u16, if more.is_empty() { 0 } else { more.len() as u16 + 4 }, 0, 0, 0]);
            longs(&mut line, &[one.mode << 16 | if folder { 0x10 } else { 0 }, if far { FULL32 } else { one.at as u32 }]);
            line.extend_from_slice(one.name.as_bytes());
            if !more.is_empty() {
                numbers(&mut line, &[1, more.len() as u16]);
                line.extend_from_slice(&more);
            }
            self.out.write_all(&line)?;
        }
        let end = self.out.at;
        let count = self.book.len() as u64;
        let mut last = Vec::new();
        if count >= 0xFFFF || end >= u64::from(FULL32) {
            last.extend_from_slice(b"PK\x06\x06");
            larges(&mut last, &[44]);
            numbers(&mut last, &[3 << 8 | 45, 45]);
            longs(&mut last, &[0, 0]);
            larges(&mut last, &[count, count, end - begin, begin]);
            last.extend_from_slice(b"PK\x06\x07");
            longs(&mut last, &[0]);
            larges(&mut last, &[end]);
            longs(&mut last, &[1]);
        }
        last.extend_from_slice(b"PK\x05\x06");
        let few = count.min(0xFFFF) as u16;
        numbers(&mut last, &[0, 0, few, few]);
        longs(&mut last, &[(end - begin).min(u64::from(FULL32)) as u32, begin.min(u64::from(FULL32)) as u32]);
        numbers(&mut last, &[0]);
        self.out.write_all(&last)?;
        self.out.flush()
    }
}

#[cfg(unix)]
fn mode_of(about: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    about.permissions().mode() & 0o100_777 | 0o100_000
}
#[cfg(not(unix))]
fn mode_of(_: &fs::Metadata) -> u32 {
    0o100_644
}

/// Write `folder` into `to` as an archive in which it is called `name`, and give back how many
/// things were left out. Links are followed to files inside `root` only. `itself` is the archive,
/// when it is written to a file, which may be inside the folder.
pub fn write(root: &Path, folder: &Path, name: &str, to: impl Write, itself: Option<&Path>) -> io::Result<usize> {
    let root = root.real()?;
    let itself = itself.and_then(|one| one.real().ok());
    let mut made = Writer { out: Counted { to, at: 0 }, book: Vec::new() };
    let mut left: Vec<String> = Vec::new();
    // The folders still to be gone through, with what each is called in the archive.
    let mut waiting: Vec<(PathBuf, String)> = vec![(folder.to_path_buf(), format!("{name}/"))];
    while let Some((folder, called)) = waiting.pop() {
        made.add(called.clone(), None, fs::metadata(&folder).and_then(|about| about.modified()).ok(), 0o40_755)?;
        let mut entries: Vec<fs::DirEntry> = match fs::read_dir(&folder) {
            Ok(read) => read.flatten().collect(),
            Err(fault) => {
                left.push(format!("{called}: {fault}"));
                continue;
            }
        };
        entries.sort_by_key(|entry| entry.file_name());
        let mut folders = Vec::new();
        for entry in entries {
            let plain = entry.file_name().to_string_lossy().into_owned();
            if plain == ".git" {
                continue;
            }
            // A backslash in a name would be read as a folder on Windows.
            let called = format!("{called}{}", plain.replace('\\', "_"));
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                left.push(format!("{called}: it could not be looked at"));
                continue;
            };
            if kind.is_dir() {
                folders.push((path, format!("{called}/")));
                continue;
            }
            let path = if kind.is_symlink() {
                match path.real() {
                    Ok(real) if real.starts_with(&root) && real.is_file() => real,
                    Ok(real) if real.starts_with(&root) => {
                        left.push(format!("{called}: a link to a folder"));
                        continue;
                    }
                    Ok(_) => {
                        left.push(format!("{called}: a link that leads out of the folder"));
                        continue;
                    }
                    Err(_) => {
                        left.push(format!("{called}: a link that leads nowhere"));
                        continue;
                    }
                }
            } else {
                path
            };
            if itself.is_some() && path.real().ok() == itself {
                continue;
            }
            // A pipe or a device would be waited for without end.
            if !fs::metadata(&path).is_ok_and(|about| about.is_file()) {
                left.push(format!("{called}: not a file that can be read"));
                continue;
            }
            if called.len() > usize::from(u16::MAX) {
                left.push(format!("{called}: its path is too long for an archive"));
                continue;
            }
            match File::open(&path).and_then(|file| Ok((file.metadata()?, file))) {
                Ok((about, mut file)) => {
                    if let Some(why) = made.add(called.clone(), Some((&mut file, about.len())), about.modified().ok(), mode_of(&about))? {
                        left.push(format!("{called}: {why}"));
                    }
                }
                Err(fault) => left.push(format!("{called}: {fault}")),
            }
        }
        // The last to be put in is the first to be gone through.
        waiting.extend(folders.into_iter().rev());
    }
    if !left.is_empty() {
        let words = format!("These could not be put into the archive whole:\n\n{}\n", left.join("\n"));
        made.add(LEFT_OUT.to_string(), Some((&mut words.as_bytes(), words.len() as u64)), Some(SystemTime::now()), 0o100_644)?;
    }
    made.close()?;
    Ok(left.len())
}

/// The same as something to read from, for an answer that is sent while the archive is written.
/// The writing ends when nobody reads any more.
pub fn read(root: PathBuf, folder: PathBuf, name: String) -> io::Result<impl Read + Send + 'static> {
    let (from, to) = io::pipe()?;
    std::thread::spawn(move || write(&root, &folder, &name, io::BufWriter::with_capacity(64 * 1024, to), None));
    Ok(from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn room(name: &str) -> PathBuf {
        let room = std::env::temp_dir().join(format!("natter-folderzip-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&room);
        fs::create_dir_all(&room).unwrap();
        room
    }

    // What a reader that is not ours makes of the archive: each name with its size, its mode and
    // the text of the small ones. Nothing where there is no Python.
    fn read_back(archive: &Path) -> Option<serde_json::Value> {
        const LOOK: &str = "import sys,json,zipfile\nz=zipfile.ZipFile(sys.argv[1])\nassert z.testzip() is None\nprint(json.dumps({i.filename:[i.file_size,i.external_attr>>16,z.read(i).decode('utf-8','replace') if i.file_size<2000 else '',i.date_time[0]] for i in z.infolist()}))";
        let made = Command::new("python3").args(["-I", "-c", LOOK]).arg(archive).output().ok()?;
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        serde_json::from_slice(&made.stdout).ok()
    }

    #[test]
    fn a_folder_is_packed_with_all_that_is_in_it() {
        let room = room("whole");
        let root = room.join("root");
        let folder = root.join("work");
        fs::create_dir_all(folder.join("inner/deep")).unwrap();
        fs::create_dir_all(folder.join("empty")).unwrap();
        fs::create_dir_all(folder.join(".git")).unwrap();
        fs::write(folder.join(".git/config"), "secret").unwrap();
        fs::write(folder.join(".hidden"), "dot").unwrap();
        fs::write(folder.join("Möwe €.txt"), "gull").unwrap();
        fs::write(folder.join("nothing.txt"), "").unwrap();
        fs::write(folder.join("inner/deep/long.txt"), "abc ".repeat(200_000)).unwrap();
        fs::write(folder.join("picture.png"), vec![7u8; 300_000]).unwrap();
        fs::write(room.join("outside.txt"), "not yours").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{symlink, PermissionsExt};
            fs::write(folder.join("run.sh"), "#!/bin/sh\n").unwrap();
            fs::set_permissions(folder.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
            symlink(room.join("outside.txt"), folder.join("out")).unwrap();
            symlink("nothing.txt", folder.join("in")).unwrap();
            symlink("..", folder.join("inner/round")).unwrap();
        }
        // The archive is written into the folder itself, and is not in it.
        let archive = folder.join("work.zip");
        let left = write(&root, &folder, "work", File::create(&archive).unwrap(), Some(&archive)).unwrap();
        assert_eq!(left, if cfg!(unix) { 2 } else { 0 });
        assert!(fs::metadata(&archive).unwrap().len() < 400_000, "text is made smaller");
        let Some(found) = read_back(&archive) else { return };
        assert_eq!(found["work/Möwe €.txt"][2], "gull");
        assert_eq!(found["work/.hidden"][2], "dot");
        assert_eq!(found["work/nothing.txt"][0], 0);
        assert_eq!(found["work/inner/deep/long.txt"][0], 800_000);
        assert_eq!(found["work/picture.png"][0], 300_000);
        assert!(found["work/empty/"].is_array() && found["work/inner/deep/"].is_array());
        assert!(found["work/.hidden"][3].as_i64().unwrap() >= 2024, "{found}");
        assert!(!found.to_string().contains("secret") && !found.to_string().contains("not yours") && found["work/work.zip"].is_null());
        if cfg!(unix) {
            assert_eq!(found["work/run.sh"][1].as_u64().unwrap() & 0o777, 0o755);
            assert!(found["work/in"].is_array());
            let said = found[LEFT_OUT][2].as_str().unwrap();
            assert!(said.contains("work/out: a link that leads out") && said.contains("work/inner/round: a link to a folder"), "{said}");
        }
        let _ = fs::remove_dir_all(&room);
    }

    // More than 65 535 files need the large form of the end.
    #[test]
    fn very_many_files_are_all_listed() {
        let room = room("many");
        let mut made = Writer { out: Counted { to: File::create(room.join("many.zip")).map(io::BufWriter::new).unwrap(), at: 0 }, book: Vec::new() };
        for n in 0..66_000 {
            made.add(format!("many/{n}"), Some((&mut &b"x"[..], 1)), None, 0o100_644).unwrap();
        }
        made.close().unwrap();
        if let Some(found) = read_back(&room.join("many.zip")) {
            assert_eq!(found.as_object().unwrap().len(), 66_000);
        }
        let _ = fs::remove_dir_all(&room);
    }

    // A file over 4 GB and one behind it. It is all nothing, but writing it takes disk and time.
    #[test]
    #[ignore = "writes 5 GB"]
    fn a_very_large_file_is_packed() {
        let room = room("large");
        let folder = room.join("large");
        fs::create_dir_all(&folder).unwrap();
        File::create(folder.join("a.mp4")).unwrap().set_len(5 << 30).unwrap();
        fs::write(folder.join("b.txt"), "behind it").unwrap();
        let archive = room.join("large.zip");
        write(&room, &folder, "large", io::BufWriter::new(File::create(&archive).unwrap()), None).unwrap();
        if let Some(found) = read_back(&archive) {
            assert_eq!(found["large/a.mp4"][0], 5u64 << 30);
            assert_eq!(found["large/b.txt"][2], "behind it");
        }
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn an_archive_that_nobody_reads_is_given_up() {
        let room = room("unread");
        fs::write(room.join("a.png"), vec![1u8; 4_000_000]).unwrap();
        let mut from = read(room.clone(), room.clone(), String::from("unread")).unwrap();
        let mut first = [0u8; 4];
        from.read_exact(&mut first).unwrap();
        assert_eq!(&first, b"PK\x03\x04");
        drop(from);
        let _ = fs::remove_dir_all(&room);
    }
}
