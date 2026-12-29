//! The Python of the program: a standalone build of CPython with the packages for maths and plots.
//! It is fetched once, at the first call of the tool, into the folder of the engines, and never
//! touches a Python of the computer.

use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use crate::util;

const RELEASE: &str = "20261215";
const VERSION: &str = "3.13.18";
// Raised when the packages change, so a folder of an older program is made anew.
const PACKAGES: [&str; 3] = ["numpy==2.6.0", "matplotlib==3.11.2", "sympy==1.14.0"];

// The build for this computer and its checksum, from the SHA256SUMS of the release.
fn build() -> Option<(&'static str, &'static str)> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") if cfg!(target_env = "gnu") => ("x86_64-unknown-linux-gnu", "ff74eb4cbfedf13968cb04545b4626bbcd1c05bf976f7dbaa625cb5143ef44b7"),
        ("linux", "aarch64") if cfg!(target_env = "gnu") => ("aarch64-unknown-linux-gnu", "6ba18019c976442543df14609e3c8d32943a85dff417900cea3fc9290a61748d"),
        ("windows", "x86_64") => ("x86_64-pc-windows-msvc", "8eeb270d51cc9cd544cb6c314719f170b251859b61016ec7915494d016ef5932"),
        ("windows", "aarch64") => ("aarch64-pc-windows-msvc", "5c4f730b340221d5513ca9f6490d85e987b7ea295287534bd03a5b4712e0b6db"),
        ("macos", "x86_64") => ("x86_64-apple-darwin", "f42a1c210e73a27dcbecb5bafc0ef6733b5d9f2606c73fc714ecef3e3428cfc0"),
        ("macos", "aarch64") => ("aarch64-apple-darwin", "d48c41b0e03bb060c3a87e18b00e4b1947671fb0286fa6c9066e1637f40c82c8"),
        _ => return None,
    })
}

/// Why this computer cannot have it, if it cannot.
pub fn unsupported() -> Option<String> {
    if build().is_none() {
        return Some(String::from("there is no Python for this kind of computer"));
    }
    super::jail::missing()
}

fn root() -> PathBuf {
    // The tests share one that is made already.
    #[cfg(test)]
    if let Some(place) = std::env::var_os("NATTER_PYTHON") {
        return PathBuf::from(place);
    }
    crate::engines::root().join("python").join(format!("{VERSION}-{RELEASE}-1"))
}

fn python_in(root: &Path) -> PathBuf {
    if cfg!(windows) { root.join("python").join("python.exe") } else { root.join("python").join("bin").join("python3") }
}

pub fn python() -> PathBuf {
    python_in(&root())
}

/// The folder with the list of the fonts, which takes seconds to make.
pub fn fonts() -> PathBuf {
    root().join("fonts")
}

pub fn ready() -> bool {
    root().join(".ready").is_file()
}

/// The program that runs inside, written beside the Python.
pub fn runner() -> Result<PathBuf, String> {
    const RUNNER: &str = include_str!("runner.py");
    let place = root().join("runner.py");
    if fs::read_to_string(&place).ok().as_deref() != Some(RUNNER) {
        let made = root().join(format!(".runner-{}", crate::store::new_id()));
        fs::write(&made, RUNNER).and_then(|_| fs::rename(&made, &place)).map_err(|fault| format!("The runner of Python could not be written: {fault}"))?;
    }
    Ok(place)
}

/// Fetch it and set it up. `tell` is given lines for the user, and `stop` ends the work.
pub fn install(tell: &dyn Fn(&str), stop: &dyn Fn() -> bool) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    // Two chats may ask for it at once; the second finds it there.
    let _one = ONE.lock().unwrap_or_else(|held| held.into_inner());
    if ready() {
        return Ok(());
    }
    let (target, sum) = build().ok_or("there is no Python for this kind of computer")?;
    let root = root();
    let over = root.parent().ok_or("it has no folder")?;
    fs::create_dir_all(over).map_err(|fault| fault.to_string())?;
    // What an earlier try left behind, and the Python of an older program.
    for old in fs::read_dir(over).into_iter().flatten().flatten() {
        let _ = fs::remove_dir_all(old.path());
    }
    let staged = over.join(format!(".install-{}", std::process::id()));
    fs::create_dir_all(&staged).map_err(|fault| fault.to_string())?;
    let made = fetch(target, sum, &staged, tell, stop).and_then(|archive| fill(&archive, &staged, tell, stop));
    if let Err(why) = made.and_then(|_| fs::rename(&staged, &root).map_err(|fault| fault.to_string())) {
        let _ = fs::remove_dir_all(&staged);
        return Err(why);
    }
    tell("Python is ready.\n");
    Ok(())
}

fn fetch(target: &str, sum: &str, into: &Path, tell: &dyn Fn(&str), stop: &dyn Fn() -> bool) -> Result<PathBuf, String> {
    let address = format!(
        "https://github.com/astral-sh/python-build-standalone/releases/download/{RELEASE}/cpython-{VERSION}%2B{RELEASE}-{target}-install_only_stripped.tar.gz"
    );
    tell("Python is set up for the first time (about 80 MB to download).\n");
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(60)).build();
    let answer = agent.get(&address).call().map_err(|fault| format!("the download failed ({fault}). It needs the internet once"))?;
    let whole: u64 = answer.header("Content-Length").and_then(|size| size.parse().ok()).unwrap_or(0);
    let archive = into.join("python.tar.gz");
    let mut file = fs::File::create(&archive).map_err(|fault| fault.to_string())?;
    let (mut reader, mut hash, mut buffer) = (answer.into_reader(), Sha256::new(), vec![0u8; 1 << 16]);
    let (mut done, mut told) = (0u64, 0u64);
    loop {
        if stop() {
            return Err(String::from("it was stopped"));
        }
        let read = reader.read(&mut buffer).map_err(|fault| format!("the download broke off: {fault}"))?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
        file.write_all(&buffer[..read]).map_err(|fault| fault.to_string())?;
        done += read as u64;
        if whole > 0 && done * 4 / whole > told {
            told = done * 4 / whole;
            tell(&format!("Downloaded {}%\n", told * 25));
        }
    }
    let got: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    if got != sum {
        return Err(String::from("the download does not have the expected checksum, so it was thrown away"));
    }
    Ok(archive)
}

// Unpack it, add the packages, and leave out what no call can use.
fn fill(archive: &Path, into: &Path, tell: &dyn Fn(&str), stop: &dyn Fn() -> bool) -> Result<(), String> {
    let step = |program: &str, args: &[String], what: &str| -> Result<(), String> {
        let mut command = Command::new(program);
        command.args(args).env("PYTHONNOUSERSITE", "1").env("PIP_CONFIG_FILE", if cfg!(windows) { "nul" } else { "/dev/null" });
        let watch = util::Watch::new(Duration::from_secs(900));
        let clock = watch.clone();
        let run = std::thread::spawn(move || util::capture_command(command, &watch));
        while !run.is_finished() {
            if stop() {
                clock.stop_now();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let made = run.join().map_err(|_| format!("{what} broke off"))?;
        if stop() {
            return Err(String::from("it was stopped"));
        }
        if !made.ok {
            let said = made.all();
            let last: Vec<&str> = said.lines().filter(|line| !line.trim().is_empty()).rev().take(3).collect();
            return Err(format!("{what} failed: {}", last.into_iter().rev().collect::<Vec<_>>().join(" | ")));
        }
        Ok(())
    };
    let words = |all: &[&str]| all.iter().map(|one| one.to_string()).collect::<Vec<_>>();
    step("tar", &words(&["-xzf", &archive.display().to_string(), "-C", &into.display().to_string()]), "unpacking")?;
    let _ = fs::remove_file(archive);
    let python = python_in(into).display().to_string();
    tell("Adding numpy, sympy and matplotlib\n");
    let mut args = words(&["-I", "-m", "pip", "install", "--disable-pip-version-check", "--no-input", "--quiet", "--no-warn-script-location", "--only-binary", ":all:"]);
    args.extend(PACKAGES.iter().map(|one| one.to_string()));
    step(&python, &args, "adding the packages")?;
    // What is needed for installing, for windows with Tk, and for the tests of the packages is a
    // quarter of the whole. Loading everything once leaves the compiled files and the list of the
    // fonts behind, which the sandbox could not write.
    let fonts = into.join("fonts");
    let last = format!(
        r#"
import os, pathlib, shutil, sys, sysconfig
room = pathlib.Path(sysconfig.get_path("purelib"))
library = pathlib.Path(sysconfig.get_path("stdlib"))
for one in [*room.glob("pip*"), *room.glob("*/tests"), *room.glob("*/*/tests"), *room.glob("matplotlib/mpl-data/sample_data"),
            *(library / name for name in ("idlelib", "ensurepip", "test", "turtledemo", "tkinter", "lib2to3")),
            *library.parent.glob("tcl*"), *library.parent.glob("tk*"), *library.parent.glob("itcl*"), *library.parent.glob("thread*"),
            *library.parent.glob("libtcl*"), pathlib.Path(sys.prefix) / "share", pathlib.Path(sys.prefix) / "include", pathlib.Path(sys.prefix) / "tcl"]:
    if one.is_dir() and not one.is_symlink(): shutil.rmtree(one, ignore_errors=True)
    elif one.exists(): one.unlink()
os.environ["MPLCONFIGDIR"], os.environ["MPLBACKEND"] = {fonts:?}, "Agg"
import csv, statistics, random, fractions, decimal, datetime, glob, textwrap, cmath, traceback, codecs, queue, linecache, base64, subprocess, sqlite3
import numpy, numpy.linalg, numpy.random, numpy.fft, sympy, mpmath, matplotlib.pyplot as plt, PIL.Image, PIL.PngImagePlugin
from mpl_toolkits import mplot3d
plt.plot([1, 2]); plt.savefig(os.path.join({fonts:?}, "try.png"), bbox_inches="tight")
"#,
        fonts = fonts.display().to_string()
    );
    step(&python, &words(&["-I", "-c", &last]), "trying it out")?;
    fs::write(into.join(".ready"), PACKAGES.join(" ")).map_err(|fault| fault.to_string())
}
