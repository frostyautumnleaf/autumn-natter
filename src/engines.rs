//! The engines a model can run on that Autumn Natter installs for itself.
//!
//! Two are installed: llama.cpp, from the newest ready-made build of its releases, and Strata,
//! compiled on this computer from the strata-autumn-edition sources. Both live under `engines` in the
//! data folder. A llama.cpp of the user's own is used instead when the settings say so.
//!
//! Only program code is fetched here. No model is ever downloaded: Strata is built without one,
//! and a start of it is first rehearsed and refused if it would fetch anything.

use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::config::{self, Config};
use crate::strata_args::{Translated, QWEN36};

pub const LLAMA_RELEASES: &str = "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=15";
pub const STRATA_REPO: &str = "https://github.com/frostyautumnleaf/strata-autumn-edition";
/// The engine word of the settings of a model that runs on Strata.
pub const STRATA: &str = "strata";
const AGENT: &str = "autumn-natter";
const SUPERVISOR: &str = include_str!("strata_supervisor.py");
const Q4_BUILD: &str = include_str!("strata_build_q4.py");
// Compiles the engine with Strata's own setup, which asks nothing and fetches no model.
const BUILD_SCRIPT: &str = r#"
import sys
sys.path.insert(0, sys.argv[1])
import setup
gpu = setup.gpu_info()
if gpu:
    # The picture reader is compiled for the card as well: without it, pictures are read on the processor, many
    # times slower, whatever the settings say.
    setup.build_engine(gpu, "gpu", False, None)
    print("NATTER_BACKEND=cuda", flush=True)
else:
    cards = setup.amd_gpus()
    if not cards:
        sys.exit("No NVIDIA or AMD graphics card was found")
    setup.build_engine_hip(max(cards, key=lambda card: card.get("vram_gb", 0)), None, "cpu")
    print("NATTER_BACKEND=hip", flush=True)
"#;

/// Where the engines are installed.
pub fn root() -> PathBuf {
    config::paths().data.join("engines")
}

// ------------------------------------------------------------ the one installation at a time

/// What the installation that runs, or ran last, has to say.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Job {
    /// `llama` or `strata`, empty when nothing was installed in this run of the program.
    pub engine: String,
    pub running: bool,
    pub phase: String,
    /// Bytes of the download that is under way, and of the whole of it.
    pub done: u64,
    pub total: u64,
    /// The last lines the tools of the installation wrote.
    pub lines: VecDeque<String>,
    pub error: String,
}

static JOB: Mutex<Job> = Mutex::new(Job {
    engine: String::new(),
    running: false,
    phase: String::new(),
    done: 0,
    total: 0,
    lines: VecDeque::new(),
    error: String::new(),
});
static CANCEL: AtomicBool = AtomicBool::new(false);
static LATEST: Mutex<Option<String>> = Mutex::new(None);
static STRATA_NEWEST: Mutex<Option<String>> = Mutex::new(None);
const CANCELLED: &str = "The installation was cancelled";

fn with_job<T>(read: impl FnOnce(&mut Job) -> T) -> T {
    read(&mut JOB.lock().unwrap_or_else(|held| held.into_inner()))
}

pub fn job() -> Job {
    with_job(|job| job.clone())
}

/// Take the place of the one installation. It is given back by `finish`.
pub fn begin(engine: &str) -> Result<(), String> {
    with_job(|job| {
        if job.running {
            return Err("Another installation is still running".to_string());
        }
        *job = Job { engine: engine.to_string(), running: true, ..Job::default() };
        CANCEL.store(false, Ordering::SeqCst);
        Ok(())
    })
}

pub fn finish(result: &Result<(), String>) {
    with_job(|job| {
        job.running = false;
        job.done = 0;
        job.total = 0;
        match result {
            Ok(()) => job.phase = "Installed".into(),
            Err(problem) => {
                job.phase = String::new();
                job.error = problem.clone();
            }
        }
    });
}

pub fn cancel() {
    if with_job(|job| job.running) {
        CANCEL.store(true, Ordering::SeqCst);
    }
}

fn cancelled() -> Result<(), String> {
    if CANCEL.load(Ordering::SeqCst) {
        return Err(CANCELLED.into());
    }
    Ok(())
}

pub(crate) fn phase(words: &str) {
    with_job(|job| {
        job.phase = words.to_string();
        job.done = 0;
        job.total = 0;
    });
}

pub(crate) fn say(line: &str) {
    with_job(|job| {
        job.lines.push_back(line.chars().take(400).collect());
        while job.lines.len() > 60 {
            job.lines.pop_front();
        }
    });
}

// Run one tool of an installation, quietly: it is given nothing to read, runs behind the other
// programs of the computer, and its lines are kept for the settings. A cancel ends it and all
// it started.
pub(crate) fn step(mut command: Command, what: &str) -> Result<Vec<String>, String> {
    cancelled()?;
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
        // SAFETY: setpriority is safe to call between fork and exec.
        unsafe {
            command.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, 10);
                Ok(())
            });
        }
    }
    let mut child = command.spawn().map_err(|problem| format!("{what} could not be started: {problem}"))?;
    let (send, lines) = std::sync::mpsc::channel::<String>();
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|pipe| Box::new(pipe) as _),
        child.stderr.take().map(|pipe| Box::new(pipe) as _),
    ];
    for pipe in pipes.into_iter().flatten() {
        let send = send.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
                let _ = send.send(String::from_utf8_lossy(&line).trim_end().to_string());
            }
        });
    }
    drop(send);
    let mut kept = Vec::new();
    let status = loop {
        match lines.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
                say(&line);
                kept.push(line);
                if kept.len() > 400 {
                    kept.drain(..200);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                break child.wait().map_err(|problem| problem.to_string())?;
            }
        }
        if CANCEL.load(Ordering::SeqCst) {
            #[cfg(unix)]
            // SAFETY: the group was made for this child, which has not been waited for.
            unsafe {
                libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err(CANCELLED.into());
        }
    };
    if status.success() {
        return Ok(kept);
    }
    let tail: Vec<&str> =
        kept.iter().rev().filter(|line| !line.trim().is_empty()).take(4).map(String::as_str).collect();
    Err(format!("{what} failed: {}", tail.into_iter().rev().collect::<Vec<_>>().join(" | ")))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .user_agent(AGENT)
        .build()
}

// ------------------------------------------------------------ llama.cpp

/// One installed build of llama.cpp.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Build {
    pub tag: String,
    /// `cuda`, `rocm`, `vulkan` or `cpu`.
    pub variant: String,
    /// The folder that holds llama-server.
    pub dir: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Installed {
    pub current: Option<Build>,
    pub previous: Option<Build>,
}

fn llama_root() -> PathBuf {
    root().join("llama.cpp")
}

pub fn installed_llama() -> Installed {
    fs::read_to_string(llama_root().join("installed.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let part = path.with_extension("part");
    fs::write(&part, text)
        .and_then(|()| fs::rename(&part, path))
        .map_err(|problem| format!("{} could not be written: {problem}", path.display()))
}

fn keep_marker(installed: &Installed) -> Result<(), String> {
    let text = serde_json::to_string_pretty(installed).map_err(|problem| problem.to_string())?;
    write_atomic(&llama_root().join("installed.json"), &text)
}

/// Whether the llama.cpp in use is the one installed here. Settings from before there was a
/// choice keep the folder they name, when llama-server is in it.
pub fn llama_managed(cfg: &Config) -> bool {
    match cfg.llama_source.as_str() {
        "managed" => true,
        "custom" => false,
        _ => cfg.llama_dir.trim().is_empty() || config::server_in(Path::new(&cfg.llama_dir)).is_none(),
    }
}

/// The folder llama-server is run from. Empty when there is none yet.
pub fn llama_dir(cfg: &Config) -> String {
    if llama_managed(cfg) {
        return installed_llama().current.map(|build| build.dir).unwrap_or_default();
    }
    cfg.llama_dir.clone()
}

/// A program of an installed build looks for its libraries beside itself.
pub fn with_own_libraries(command: &mut Command, binary: &Path) {
    let Some(dir) = binary.parent() else { return };
    if !dir.starts_with(root()) {
        return;
    }
    let name = if cfg!(target_os = "macos") { "DYLD_LIBRARY_PATH" } else { "LD_LIBRARY_PATH" };
    let mut paths = vec![dir.to_path_buf()];
    if let Some(held) = std::env::var_os(name) {
        paths.extend(std::env::split_paths(&held));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        command.env(name, joined);
    }
}

// What decides which build of a release fits this computer.
#[derive(Clone, Debug, Default)]
pub struct Host {
    pub os: &'static str,
    pub arch: &'static str,
    /// The main number of the NVIDIA driver, when there is an NVIDIA card.
    pub nvidia: Option<u32>,
    pub amd: bool,
    pub intel: bool,
    pub rocm: bool,
}

pub fn host() -> Host {
    let nvidia = crate::util::capture(
        "nvidia-smi",
        &["--query-gpu=driver_version", "--format=csv,noheader"],
        Duration::from_secs(15),
    );
    let nvidia = nvidia
        .ok
        .then(|| nvidia.out.split(['.', '\n']).next().and_then(|n| n.trim().parse().ok()))
        .flatten();
    let vendors: Vec<String> = fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|card| fs::read_to_string(card.path().join("device/vendor")).ok())
        .map(|vendor| vendor.trim().to_string())
        .collect();
    Host {
        os: if cfg!(windows) {
            "win"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else {
            "ubuntu"
        },
        arch: if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" },
        nvidia,
        amd: vendors.iter().any(|v| v == "0x1002"),
        intel: vendors.iter().any(|v| v == "0x8086"),
        rocm: Path::new("/opt/rocm").is_dir() || std::env::var_os("ROCM_PATH").is_some(),
    }
}

/// The builds worth installing on a computer, best first.
pub fn variants(host: &Host, asked: &str) -> Vec<&'static str> {
    if let Some(one) = ["cuda", "rocm", "vulkan", "cpu"].into_iter().find(|one| *one == asked) {
        return vec![one];
    }
    if host.os == "macos" {
        // The macOS builds draw on the graphics card by themselves.
        return vec!["cpu"];
    }
    if host.nvidia.is_some() {
        vec!["cuda", "vulkan", "cpu"]
    } else if host.amd && host.rocm {
        vec!["rocm", "vulkan", "cpu"]
    } else if host.amd || host.intel {
        vec!["vulkan", "cpu"]
    } else {
        vec!["cpu"]
    }
}

// The numbers in a version, for comparing builds made for different toolkits.
fn numbers(text: &str) -> Vec<u32> {
    text.split('.').filter_map(|part| part.parse().ok()).collect()
}

/// The file of one release that holds a variant for a computer, among the names it has.
pub fn asset_for(host: &Host, variant: &str, tag: &str, names: &[&str]) -> Option<String> {
    let (os, arch) = (host.os, host.arch);
    let end = if os == "win" { "zip" } else { "tar.gz" };
    let exact = |middle: &str| {
        let name = format!("llama-{tag}-bin-{middle}.{end}");
        names.contains(&name.as_str()).then_some(name)
    };
    // Builds named after the toolkit they were made with: the newest the computer can run.
    let versioned = |kind: &str, fits: &dyn Fn(&[u32]) -> bool| {
        let head = format!("llama-{tag}-bin-{os}-{kind}-");
        let tail = format!("-{arch}.{end}");
        names
            .iter()
            .filter_map(|name| {
                let version = numbers(name.strip_prefix(&head)?.strip_suffix(&tail)?);
                (!version.is_empty() && fits(&version)).then_some((version, name.to_string()))
            })
            .max()
            .map(|(_, name)| name)
    };
    match (os, variant) {
        ("macos", "cpu") => exact(&format!("macos-{arch}")),
        ("macos", _) => None,
        ("win", "cpu") => exact(&format!("win-cpu-{arch}")),
        (_, "cpu") => exact(&format!("{os}-{arch}")),
        (_, "vulkan") => exact(&format!("{os}-vulkan-{arch}")),
        (_, "cuda") => {
            let driver = host.nvidia?;
            // CUDA 13 needs a 580 driver, CUDA 12 a 525 one.
            versioned("cuda", &|version| {
                if version[0] >= 13 { driver >= 580 } else { driver >= 525 }
            })
        }
        (_, "rocm") => versioned("rocm", &|_| true),
        _ => None,
    }
}

#[derive(Clone, Debug)]
struct Asset {
    name: String,
    url: String,
    size: u64,
    sha256: String,
}

struct Release {
    tag: String,
    variant: &'static str,
    app: Asset,
    /// The CUDA libraries that go with a CUDA build, for a computer that has none.
    runtime: Option<Asset>,
}

// A release that holds builds: llama.cpp also publishes releases that only point at one.
fn is_build_tag(tag: &str) -> bool {
    tag.strip_prefix('b').is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

fn pick_release(listing: &Value, host: &Host, asked: &str) -> Option<Release> {
    for release in listing.as_array()? {
        let tag = release["tag_name"].as_str().unwrap_or("");
        if !is_build_tag(tag) || release["draft"] == true {
            continue;
        }
        let assets: Vec<Asset> = release["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|one| one["state"].as_str().unwrap_or("uploaded") == "uploaded")
            .filter_map(|one| {
                Some(Asset {
                    name: one["name"].as_str()?.to_string(),
                    url: one["browser_download_url"].as_str()?.to_string(),
                    size: one["size"].as_u64().unwrap_or(0),
                    sha256: one["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase(),
                })
            })
            .collect();
        let names: Vec<&str> = assets.iter().map(|one| one.name.as_str()).collect();
        for variant in variants(host, asked) {
            let Some(name) = asset_for(host, variant, tag, &names) else { continue };
            let runtime = (variant == "cuda")
                .then(|| {
                    let beside = if host.os == "win" {
                        format!("cudart-{}", name.replace(&format!("{tag}-"), ""))
                    } else {
                        format!("cudart-{name}")
                    };
                    assets.iter().find(|one| one.name == beside).cloned()
                })
                .flatten();
            let app = assets.iter().find(|one| one.name == name)?.clone();
            return Some(Release { tag: tag.to_string(), variant, app, runtime });
        }
        // A release still being filled has no build for this computer yet.
    }
    None
}

fn latest_release(asked: &str) -> Result<Release, String> {
    let listing: Value = agent()
        .get(LLAMA_RELEASES)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|problem| format!("The llama.cpp releases could not be read: {problem}"))?
        .into_json()
        .map_err(|problem| format!("The llama.cpp releases could not be read: {problem}"))?;
    let release = pick_release(&listing, &host(), asked)
        .ok_or("No recent llama.cpp release has a build for this computer")?;
    *LATEST.lock().unwrap_or_else(|held| held.into_inner()) = Some(release.tag.clone());
    Ok(release)
}

// Fetch one file and hold it to the SHA-256 its release publishes.
fn fetch(asset: &Asset, into: &Path) -> Result<PathBuf, String> {
    let name = Path::new(&asset.name).file_name().ok_or("A release names a file badly")?;
    let part = into.join(name).with_extension("part");
    let place = into.join(name);
    phase(&format!("Downloading {}", asset.name));
    let answer = agent()
        .get(&asset.url)
        .call()
        .map_err(|problem| format!("{} could not be downloaded: {problem}", asset.name))?;
    let mut reader = answer.into_reader();
    let mut file = fs::File::create(&part).map_err(|problem| problem.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        cancelled()?;
        let read = reader
            .read(&mut buffer)
            .map_err(|problem| format!("The download of {} stopped: {problem}", asset.name))?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
        file.write_all(&buffer[..read]).map_err(|problem| problem.to_string())?;
        done += read as u64;
        with_job(|job| {
            job.done = done;
            job.total = asset.size;
        });
    }
    let got: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    if got != asset.sha256 {
        let _ = fs::remove_file(&part);
        return Err(format!("{} does not match the SHA-256 of its release", asset.name));
    }
    fs::rename(&part, &place).map_err(|problem| problem.to_string())?;
    Ok(place)
}

fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    fs::create_dir_all(into).map_err(|problem| problem.to_string())?;
    let mut tar = Command::new("tar");
    tar.arg("-xf").arg(archive).arg("-C").arg(into);
    step(tar, "Unpacking").map(|_| ())
}

// Every file under a folder, links among them.
fn files_under(dir: &Path, deep: usize, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            if deep > 0 {
                files_under(&path, deep - 1, found);
            }
        } else {
            found.push(path);
        }
    }
}

fn server_name() -> &'static str {
    if cfg!(windows) { "llama-server.exe" } else { "llama-server" }
}

// Whether the CUDA build finds the CUDA libraries of this computer.
fn lacks_cuda(dir: &Path) -> bool {
    if cfg!(windows) {
        return true;
    }
    let mut files = Vec::new();
    files_under(dir, 0, &mut files);
    files
        .iter()
        .filter(|path| {
            path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("libggml-cuda"))
        })
        .any(|library| {
            let mut ldd = Command::new("ldd");
            ldd.arg(library);
            with_own_libraries(&mut ldd, library);
            ldd.output().is_ok_and(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .any(|line| line.contains("not found") && line.contains("libcu"))
            })
        })
}

/// Install the newest build of llama.cpp for this computer. The build in use before is kept, so
/// it can be gone back to.
pub fn install_llama(asked: &str) -> Result<(), String> {
    phase("Looking for the newest llama.cpp");
    let release = latest_release(asked)?;
    let mut installed = installed_llama();
    if installed.current.as_ref().is_some_and(|build| {
        build.tag == release.tag
            && build.variant == release.variant
            && config::server_in(Path::new(&build.dir)).is_some()
    }) {
        say(&format!("llama.cpp {} is already installed", release.tag));
        return Ok(());
    }
    let home = llama_root();
    let work = home.join(".work");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|problem| problem.to_string())?;
    let result = (|| {
        let archive = fetch(&release.app, &work)?;
        phase("Unpacking");
        let staged = work.join("app");
        unpack(&archive, &staged)?;
        let mut files = Vec::new();
        files_under(&staged, 4, &mut files);
        let server = files
            .iter()
            .find(|path| path.file_name().is_some_and(|name| name == server_name()))
            .ok_or("The download holds no llama-server")?;
        let dir = server.parent().ok_or("The download holds no llama-server")?.to_path_buf();
        if release.variant == "cuda" && lacks_cuda(&dir) {
            let runtime =
                release.runtime.as_ref().ok_or("This computer has no CUDA libraries and the release none")?;
            let archive = fetch(runtime, &work)?;
            let libraries = work.join("cuda");
            unpack(&archive, &libraries)?;
            let mut found = Vec::new();
            files_under(&libraries, 4, &mut found);
            for file in found {
                if let Some(name) = file.file_name() {
                    fs::rename(&file, dir.join(name)).map_err(|problem| problem.to_string())?;
                }
            }
        }
        phase("Checking that it runs");
        // The folder is where the program will be, so its libraries are named for the check.
        let mut check = Command::new(dir.join(server_name()));
        check.arg("--version");
        let name = if cfg!(target_os = "macos") { "DYLD_LIBRARY_PATH" } else { "LD_LIBRARY_PATH" };
        check.env(name, &dir);
        step(check, "The new llama-server")?;
        let mut dest = home.join(format!("{}-{}", release.tag, release.variant));
        if dest.exists() {
            dest = home.join(format!("{}-{}-{}", release.tag, release.variant, std::process::id()));
            let _ = fs::remove_dir_all(&dest);
        }
        let inside = dir.strip_prefix(&staged).map_err(|problem| problem.to_string())?.to_path_buf();
        fs::rename(&staged, &dest).map_err(|problem| problem.to_string())?;
        let build = Build {
            tag: release.tag.clone(),
            variant: release.variant.to_string(),
            dir: dest.join(inside).display().to_string(),
        };
        installed.previous = installed.current.take();
        installed.current = Some(build);
        keep_marker(&installed)?;
        prune(&installed);
        Ok(())
    })();
    let _ = fs::remove_dir_all(&work);
    result
}

// Remove the builds that are neither in use nor kept to go back to.
fn prune(installed: &Installed) {
    let home = llama_root();
    let kept: Vec<PathBuf> = [&installed.current, &installed.previous]
        .into_iter()
        .flatten()
        .filter_map(|build| {
            let inside = Path::new(&build.dir).strip_prefix(&home).ok()?;
            Some(home.join(inside.components().next()?))
        })
        .collect();
    for entry in fs::read_dir(&home).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() && name.starts_with('b') && !kept.contains(&entry.path()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Go back to the build that was in use before the last installation.
pub fn restore_llama() -> Result<(), String> {
    let mut installed = installed_llama();
    let back = installed
        .previous
        .take()
        .filter(|build| config::server_in(Path::new(&build.dir)).is_some())
        .ok_or("There is no earlier llama.cpp to go back to")?;
    installed.previous = installed.current.replace(back);
    keep_marker(&installed)
}

/// Ask which builds are the newest, for the settings to say whether there is an update.
pub fn check_latest(asked: &str) {
    let _ = latest_release(asked);
    if installed_strata().is_some() {
        let out = Command::new("git")
            .args(["ls-remote", STRATA_REPO, "HEAD"])
            .stdin(Stdio::null())
            .env("GIT_TERMINAL_PROMPT", "0")
            .output();
        if let Ok(out) = out {
            let head = String::from_utf8_lossy(&out.stdout).split_whitespace().next().map(str::to_string);
            *STRATA_NEWEST.lock().unwrap_or_else(|held| held.into_inner()) = head;
        }
    }
}

// ------------------------------------------------------------ Strata

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Strata {
    pub commit: String,
    pub backend: String,
    /// The model shapes an engine was compiled for beside the main one.
    #[serde(default)]
    pub shapes: Vec<String>,
}

fn strata_root() -> PathBuf {
    root().join("strata")
}

fn strata_source() -> PathBuf {
    strata_root().join("src")
}

pub(crate) fn strata_python() -> PathBuf {
    strata_root().join("venv/bin/python")
}

/// The folder of Strata's programs and tools.
pub(crate) fn strata_terminal() -> PathBuf {
    strata_source().join("terminal")
}

fn strata_command() -> PathBuf {
    strata_source().join("terminal/bin/strata")
}

pub fn installed_strata() -> Option<Strata> {
    let text = fs::read_to_string(strata_root().join("installed.json")).ok()?;
    let held: Strata = serde_json::from_str(&text).ok()?;
    (strata_python().exists() && strata_command().exists()).then_some(held)
}

/// Where Strata keeps what it prepares from a model: its own folder, or the one of the settings.
pub fn strata_data(cfg: &Config) -> PathBuf {
    match cfg.strata_data_dir.trim() {
        "" => strata_root().join("data"),
        named => PathBuf::from(named),
    }
}

/// Why Strata cannot run on this computer, or nothing when it can.
pub fn strata_unsupported() -> Option<&'static str> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Some("Strata is installed on Linux x86_64 only");
    }
    let found = host();
    if found.nvidia.is_none() && !found.amd {
        return Some("Strata needs an NVIDIA or AMD graphics card");
    }
    None
}

pub(crate) fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

// The CUDA compiler, on the path or where the toolkit is put.
fn has_nvcc() -> bool {
    on_path("nvcc")
        || ["/opt", "/usr/local"].iter().any(|place| {
            fs::read_dir(place).into_iter().flatten().flatten().any(|entry| {
                entry.file_name().to_string_lossy().starts_with("cuda")
                    && entry.path().join("bin/nvcc").is_file()
            })
        })
}

// What the compile needs of the computer. Nothing of it is installed from here, for that takes
// the password of the administrator.
fn strata_needs() -> Result<(), String> {
    if let Some(why) = strata_unsupported() {
        return Err(why.into());
    }
    let mut missing = Vec::new();
    if !on_path("git") {
        missing.push("git");
    }
    if !on_path("g++") && !on_path("c++") {
        missing.push("a C++ compiler");
    }
    let python = Command::new("python3")
        .args(["-c", "import sys, venv, ensurepip; sys.exit(0 if sys.version_info >= (3, 10) else 1)"])
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|out| out.status.success());
    if !python {
        missing.push("Python 3.10 or newer with venv");
    }
    if host().nvidia.is_some() && !has_nvcc() {
        missing.push("the NVIDIA CUDA toolkit");
    }
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!("Install these first, then try again: {}", missing.join(", ")))
}

/// The folders of Strata, so it touches no other Strata of this computer.
pub fn strata_homes() -> Vec<(&'static str, PathBuf)> {
    let home = strata_root().join("home");
    vec![
        ("STRATA_DATA_DIR", home.join("share/strata")),
        ("STRATA_BIN_DIR", home.join("bin")),
        ("XDG_DATA_HOME", home.join("share")),
        ("XDG_CONFIG_HOME", home.join("config")),
        ("XDG_STATE_HOME", home.join("state")),
        ("XDG_CACHE_HOME", home.join("cache")),
    ]
}

/// What a start of Strata is told so that it cannot download: every address of the outside is
/// one that answers nothing. The computer itself is still reached.
pub fn strata_offline() -> Vec<(&'static str, String)> {
    let nowhere = "http://127.0.0.1:9".to_string();
    let empty = strata_root().join("no-downloads").display().to_string();
    let mut env: Vec<(&'static str, String)> = ["http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "all_proxy"]
        .into_iter()
        .map(|name| (name, nowhere.clone()))
        .collect();
    env.extend([
        ("no_proxy", "127.0.0.1,localhost,::1".to_string()),
        ("NO_PROXY", "127.0.0.1,localhost,::1".to_string()),
        ("HF_ENDPOINT", nowhere.clone()),
        ("HF_HUB_OFFLINE", "1".to_string()),
        ("STRATA_PREBUILT_URL", nowhere.clone()),
        ("STRATA_UPDATE_FEED", empty),
    ]);
    env
}

/// What a start of Strata is told of the expert tier that the PCIe share fills (`STRATA_ADAPT_FETCH`). It is 2 unless the user's own
/// environment already says something, which is then left alone: Strata sets the same default only for some cards and only in a run of
/// one card, and this program asks for it everywhere. An evaluation chat is told 0, because the tier follows timing and the chat has to
/// be repeatable (`docs/DETERMINISTIC.md` of Strata).
pub(crate) fn adapt_fetch_for(repeatable: bool) -> Option<&'static str> {
    if repeatable {
        Some("0")
    } else if std::env::var_os("STRATA_ADAPT_FETCH").is_some() {
        None
    } else {
        Some("2")
    }
}

/// Whether the ask is the one of an evaluation chat.
pub(crate) fn asks_repeatable(ask: &StrataAsk) -> bool {
    ask.settings.options.iter().chain(&ask.settings.extra).any(|word| word == "--deterministic")
}

pub(crate) fn strata_environment(command: &mut Command) {
    for (name, path) in strata_homes() {
        command.env(name, path);
    }
    command.env("STRATA_PYTHON", strata_python());
    command.env("PYTHONDONTWRITEBYTECODE", "1");
    command.env_remove("PYTHONPATH");
    command.env_remove("PYTHONHOME");
}

/// The command that prints the options of `strata launch`, on lines too wide to be broken.
pub(crate) fn strata_help() -> Command {
    let mut command = Command::new(strata_command());
    command.args(["launch", "--help"]);
    strata_environment(&mut command);
    command.envs(strata_offline()).env("COLUMNS", "4000").env("NO_COLOR", "1");
    command
}

/// Fetch the strata-autumn-edition sources and compile its engine. Only code is fetched: no model,
/// and nothing is measured or tuned.
pub fn install_strata() -> Result<(), String> {
    strata_needs()?;
    let home = strata_root();
    fs::create_dir_all(&home).map_err(|problem| problem.to_string())?;
    // An installation that stops half way is not taken for a whole one.
    let _ = fs::remove_file(home.join("installed.json"));
    let source = strata_source();
    phase("Fetching strata-autumn-edition");
    let git = |args: &[&str]| {
        let mut command = Command::new("git");
        command.args(args).env("GIT_TERMINAL_PROMPT", "0");
        command
    };
    let at = source.display().to_string();
    if source.join(".git").is_dir() {
        step(git(&["-C", &at, "fetch", "--depth", "1", STRATA_REPO, "HEAD"]), "git fetch")?;
        step(git(&["-C", &at, "reset", "--hard", "FETCH_HEAD"]), "git reset")?;
    } else {
        let _ = fs::remove_dir_all(&source);
        step(git(&["clone", "--depth", "1", STRATA_REPO, &at]), "git clone")?;
    }
    phase("Preparing its Python");
    if !strata_python().exists() {
        let mut venv = Command::new("python3");
        venv.args(["-m", "venv"]).arg(home.join("venv"));
        step(venv, "Making the Python environment")?;
    }
    let mut pip = Command::new(strata_python());
    pip.args(["-m", "pip", "install", "--disable-pip-version-check", "-r"])
        .arg(source.join("terminal/requirements.txt"));
    let screens = source.join("terminal/requirements-monitor.txt");
    if screens.is_file() {
        pip.arg("-r").arg(screens);
    }
    step(pip, "Installing its Python packages")?;
    phase("Compiling the engine (10 to 20 minutes the first time)");
    let mut build = Command::new(strata_python());
    build.args(["-I", "-u", "-c", BUILD_SCRIPT]).arg(source.join("terminal"));
    build.current_dir(source.join("terminal"));
    let lines = step(build, "Compiling Strata")?;
    let backend = lines
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix("NATTER_BACKEND="))
        .ok_or("The compile did not say what it was made for")?
        .to_string();
    phase("Adding the engine");
    // An engine added before is replaced.
    let _ = fs::remove_dir_all(home.join("home/share/strata/components/engine"));
    let mut add = Command::new(strata_command());
    add.args(["components", "add-build"]).arg(source.join("terminal/engine")).args(["--backend", &backend]);
    strata_environment(&mut add);
    for (name, value) in strata_offline() {
        add.env(name, value);
    }
    step(add, "Adding the compiled engine")?;
    let mut head = git(&["-C", &at, "rev-parse", "HEAD"]);
    head.stdin(Stdio::null());
    let commit = head.output().map_err(|problem| problem.to_string())?;
    let commit = String::from_utf8_lossy(&commit.stdout).trim().to_string();
    *STRATA_NEWEST.lock().unwrap_or_else(|held| held.into_inner()) = Some(commit.clone());
    let mut installed = Strata { commit, backend, shapes: Vec::new() };
    let keep = |installed: &Strata| {
        let text = serde_json::to_string_pretty(installed).map_err(|p| p.to_string())?;
        write_atomic(&home.join("installed.json"), &text)
    };
    // The main engine is whole from here on, whatever becomes of the next one.
    keep(&installed)?;
    if installed.backend == "cuda" {
        phase("Compiling the engine for Qwen4-35B-A3B (a further 10 to 20 minutes)");
        let script = home.join("build_q4.py");
        write_atomic(&script, Q4_BUILD)?;
        let mut build = Command::new(strata_python());
        build.args(["-I", "-u"]).arg(script).arg(strata_terminal()).current_dir(strata_terminal());
        let lines = step(build, "Compiling the engine for Qwen4-35B-A3B").map_err(|problem| {
            format!("{problem}. Strata itself is installed; only models of that shape need this engine")
        })?;
        installed.shapes = lines
            .iter()
            .filter_map(|line| line.strip_prefix("NATTER_SHAPE=").map(str::to_string))
            .collect();
        keep(&installed)?;
    }
    Ok(())
}

/// Remove Strata. The folder of what it prepared from models stays.
pub fn remove_strata() -> Result<(), String> {
    let home = strata_root();
    let _ = fs::remove_file(home.join("installed.json"));
    let _ = fs::remove_file(home.join("supervisor.py"));
    let _ = fs::remove_file(home.join("build_q4.py"));
    for part in ["src", "venv", "home", "no-downloads"] {
        let path = home.join(part);
        if path.exists() {
            fs::remove_dir_all(&path).map_err(|problem| format!("{}: {problem}", path.display()))?;
        }
    }
    Ok(())
}

/// What Strata is asked to run.
pub struct StrataAsk<'a> {
    pub model: &'a Path,
    pub port: u16,
    pub data: PathBuf,
    /// The architecture the model file names.
    pub arch: String,
    /// The shape that needs an engine of its own, for a model that has one.
    pub shape: Option<&'static str>,
    /// The settings of the model, in the words of Strata.
    pub settings: Translated,
}

pub struct StrataStart {
    pub command: Command,
    pub notes: Vec<String>,
}

// What every start is told, whatever the settings say.
fn launch_arguments(ask: &StrataAsk) -> Vec<String> {
    vec![
        "--model-path".into(),
        ask.model.display().to_string(),
        "--port".into(),
        ask.port.to_string(),
        "--data-dir".into(),
        ask.data.display().to_string(),
        "--access".into(),
        "local".into(),
        // No tuning: nothing is measured.
        "--tune".into(),
        "skip".into(),
        "--no-tui".into(),
    ]
}

/// One way of starting a model: the options, and whether it reads pictures and drafts.
#[derive(Clone, Debug)]
pub struct Choice {
    pub args: Vec<String>,
    pub sees: bool,
    pub drafts: bool,
}

/// The ways of starting a model to try, the fullest first. Each is rehearsed, and the first
/// that would fetch nothing is taken. Drafting with the draft layer is only offered when the
/// layer is here already: in the model file, or prepared in the data folder.
pub fn strata_choices(ask: &StrataAsk) -> Vec<Choice> {
    let words = |words: &[&str]| words.iter().map(|word| word.to_string()).collect::<Vec<_>>();
    let no_sight = words(&["--vision", "off"]);
    let no_drafts = words(&["--drafting", "off", "--mtp", "off"]);
    let settings = &ask.settings;
    let mut all = Vec::new();
    if !settings.defaults {
        // Nothing of the Model tab is told. Only where Strata left to itself would fetch a
        // file is that part of it switched off.
        for args in [
            Vec::new(),
            no_sight.clone(),
            no_drafts.clone(),
            [no_sight, no_drafts].concat(),
        ] {
            all.push(Choice { args, sees: true, drafts: true });
        }
        return all;
    }
    // The draft layer is here when Strata keeps it prepared, or when a shared MTP head sits beside
    // the model: Strata makes the layer from that file, and fetches nothing.
    let layer_here = ask.arch == QWEN36
        || fs::read_dir(ask.data.join("mtp")).is_ok_and(|mut held| held.next().is_some())
        || crate::llama::find_shared_mtp(ask.model).is_some();
    let drafting = settings.drafting.as_ref().filter(|(kind, _)| *kind != "mtp" || layer_here);
    let sights: &[bool] = if settings.pictures.is_some() { &[true, false] } else { &[false] };
    for &sees in sights {
        for draft in [drafting, None] {
            let mut args = match (sees, settings.pictures) {
                (true, Some(place)) => words(&["--vision", place]),
                _ => no_sight.clone(),
            };
            match draft {
                Some((kind, own)) => {
                    args.extend(words(&["--drafting", kind]));
                    args.extend(own.iter().cloned());
                }
                None => args.extend(no_drafts.clone()),
            }
            all.push(Choice { args, sees, drafts: draft.is_some() });
            if drafting.is_none() {
                break;
            }
        }
    }
    all
}

/// The whole of the options of one choice. The extra arguments of the user go last, so they
/// win.
pub fn strata_line(ask: &StrataAsk, choice: &Choice) -> Vec<String> {
    [launch_arguments(ask), ask.settings.options.clone(), choice.args.clone(), ask.settings.extra.clone()]
        .concat()
}

/// Whether the rehearsal of a start says that nothing would be fetched.
pub fn fetches_nothing(plan: &str) -> bool {
    plan.lines()
        .any(|line| line.trim_start().starts_with("download") && line.contains("Nothing to download"))
        && !plan.contains("engine for your graphics card is downloaded")
}

// The program that owns what Strata starts, written where it is run from.
pub(crate) fn write_supervisor() -> Result<PathBuf, String> {
    let script = strata_root().join("supervisor.py");
    write_atomic(&script, SUPERVISOR)?;
    Ok(script)
}

/// The command that starts Strata for one model, which fetches nothing.
pub fn strata_start(ask: &StrataAsk, cancel: Option<&AtomicBool>) -> Result<StrataStart, String> {
    if installed_strata().is_none() {
        return Err("Strata is not installed. Install it under Program in the settings".into());
    }
    if ask.shape == Some(crate::strata_q4::SHAPE) {
        return crate::strata_q4::start(ask, cancel);
    }
    let mut said = String::new();
    for choice in strata_choices(ask) {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(crate::llama::STOPPED_LOAD_WORDS.to_string());
        }
        let line = strata_line(ask, &choice);
        let mut plan = Command::new(strata_command());
        plan.arg("launch").arg("--plan").args(&line).stdin(Stdio::null());
        strata_environment(&mut plan);
        plan.envs(strata_offline());
        let out = plan.output().map_err(|problem| format!("Strata could not be asked: {problem}"))?;
        said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        if !out.status.success() || !fetches_nothing(&said) {
            continue;
        }
        let script = write_supervisor()?;
        let mut command = Command::new(strata_python());
        command.arg("-I").arg("-u").arg(script).arg(strata_command());
        command.args(&line).arg("--yes");
        strata_environment(&mut command);
        command.envs(strata_offline());
        // The switch is the chat's to set (`--deterministic` is in the line of an evaluation chat), never the environment's.
        command.env_remove("STRATA_DETERMINISTIC");
        if let Some(value) = adapt_fetch_for(asks_repeatable(ask)) {
            command.env("STRATA_ADAPT_FETCH", value);
        }
        let mut notes = ask.settings.notes.clone();
        if ask.settings.pictures.is_some() && !choice.sees {
            notes.push(
                "Strata runs without pictures: its picture reader would have to be downloaded".to_string(),
            );
        }
        if ask.settings.drafting.is_some() && !choice.drafts {
            notes.push("Strata runs without drafting, which needs files that are not here".to_string());
        }
        if ask.settings.draft_file.is_some() {
            notes.push("The draft file is left out: Strata takes one only for Qwen4-35B-A3B".to_string());
        }
        return Ok(StrataStart { command, notes });
    }
    let lines: Vec<&str> = said.lines().filter(|line| !line.trim().is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(6)..].join("\n");
    Err(format!(
        "Strata did not take this start. Either it needs a download, which Autumn Natter does not do, or an argument is not one it knows.\n{tail}"
    ))
}

// ------------------------------------------------------------ for the settings

pub fn status(cfg: &Config) -> Value {
    let llama = installed_llama();
    let strata = installed_strata();
    let newest = LATEST.lock().unwrap_or_else(|held| held.into_inner()).clone();
    let head = STRATA_NEWEST.lock().unwrap_or_else(|held| held.into_inner()).clone();
    let dir = llama_dir(cfg);
    json!({
        "ok": true,
        "llama": {
            "managed": llama_managed(cfg),
            "installed": llama.current,
            "previous": llama.previous,
            "latest": newest,
            "update": matches!((&newest, &llama.current), (Some(n), Some(c)) if *n != c.tag),
            "found": !dir.is_empty() && config::server_in(Path::new(&dir)).is_some(),
        },
        "strata": {
            "unsupported": strata_unsupported(),
            "installed": strata,
            "folder": strata_root().display().to_string(),
            // An installation from before the engine of a shape was compiled with it.
            "incomplete": strata.as_ref().is_some_and(|s| s.backend == "cuda") && !crate::strata_q4::installed(),
            "update": matches!((&head, &strata), (Some(h), Some(s)) if *h != s.commit),
            "repository": STRATA_REPO,
            "data": strata_data(cfg).display().to_string(),
        },
        "autumn": crate::autumn::status(cfg),
        "job": job(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linux(nvidia: Option<u32>) -> Host {
        Host { os: "ubuntu", arch: "x64", nvidia, ..Host::default() }
    }

    const NAMES: [&str; 6] = [
        "cudart-llama-b9-bin-ubuntu-cuda-13.5-x64.tar.gz",
        "llama-b9-bin-ubuntu-cuda-12.8-x64.tar.gz",
        "llama-b9-bin-ubuntu-cuda-13.5-x64.tar.gz",
        "llama-b9-bin-ubuntu-vulkan-x64.tar.gz",
        "llama-b9-bin-ubuntu-x64.tar.gz",
        "llama-b9-bin-ubuntu-rocm-10.0-x64.tar.gz",
    ];

    #[test]
    fn the_build_follows_the_card_and_its_driver() {
        let new = linux(Some(620));
        assert_eq!(asset_for(&new, "cuda", "b9", &NAMES).unwrap(), "llama-b9-bin-ubuntu-cuda-13.5-x64.tar.gz");
        let old = linux(Some(550));
        assert_eq!(asset_for(&old, "cuda", "b9", &NAMES).unwrap(), "llama-b9-bin-ubuntu-cuda-12.8-x64.tar.gz");
        assert_eq!(asset_for(&linux(Some(470)), "cuda", "b9", &NAMES), None);
        assert_eq!(asset_for(&new, "cpu", "b9", &NAMES).unwrap(), "llama-b9-bin-ubuntu-x64.tar.gz");
        assert_eq!(asset_for(&new, "rocm", "b9", &NAMES).unwrap(), "llama-b9-bin-ubuntu-rocm-10.0-x64.tar.gz");
        assert_eq!(variants(&new, ""), ["cuda", "vulkan", "cpu"]);
        assert_eq!(variants(&new, "vulkan"), ["vulkan"]);
        assert_eq!(variants(&linux(None), "auto"), ["cpu"]);
    }

    #[test]
    fn a_release_that_only_points_at_a_build_is_passed_over() {
        let asset = |name: &str| {
            json!({ "name": name, "browser_download_url": "https://x/y", "size": 1, "digest": "sha256:AB" })
        };
        let listing = json!([
            { "tag_name": "v1.1.1", "assets": [asset("nightly-tag.txt")] },
            { "tag_name": "b10", "assets": [] },
            { "tag_name": "b9", "assets": NAMES.map(asset) },
        ]);
        let found = pick_release(&listing, &linux(Some(620)), "").unwrap();
        assert_eq!((found.tag.as_str(), found.variant), ("b9", "cuda"));
        assert_eq!(found.app.sha256, "ab");
        assert_eq!(found.runtime.unwrap().name, "cudart-llama-b9-bin-ubuntu-cuda-13.5-x64.tar.gz");
    }

    #[test]
    fn strata_is_never_started_in_a_way_that_downloads() {
        assert!(fetches_nothing("Plan:\n  download  Nothing to download: your model files are used.\n"));
        assert!(!fetches_nothing("  download  About 2.1 GB to download: the picture reader.\n"));
        assert!(!fetches_nothing(
            "  download  Nothing to download: x. The engine for your graphics card is downloaded first.\n"
        ));
        assert!(!fetches_nothing(""));
        // Every address outside the computer answers nothing.
        let env = strata_offline();
        assert!(env.iter().any(|(name, value)| *name == "HF_ENDPOINT" && value == "http://127.0.0.1:9"));
    }

    #[test]
    fn a_start_asks_for_what_the_settings_do_and_drafts_only_with_what_is_here() {
        use crate::config::ModelSettings;
        let mut settings = ModelSettings { vision: true, ..ModelSettings::default() };
        settings.spec_index =
            crate::llama::spec_names().iter().position(|name| *name == "draft-mtp").unwrap();
        let ask = |settings: &ModelSettings, arch: &str| StrataAsk {
            model: Path::new("/m.gguf"),
            port: 1,
            data: PathBuf::from("/nowhere"),
            arch: arch.into(),
            shape: None,
            settings: crate::strata_args::translate(settings, arch, &[], true, &|| None),
        };
        // Flash-Next has its draft layer apart, and none is prepared here.
        let flash = strata_choices(&ask(&settings, "qwen4exp"));
        assert_eq!(flash.len(), 2);
        assert!(flash.iter().all(|choice| !choice.drafts && choice.args.join(" ").contains("--mtp off")));
        // A shared MTP head beside the model is the draft layer: Strata makes it from the file, so
        // drafting is tried first and nothing is fetched for it.
        let folder = Path::new("uidata/engines-tests/shared-head");
        let _ = std::fs::create_dir_all(folder);
        let model = folder.join("Flash-Next-Q4.gguf");
        let head = folder.join("mtp-Flash-Next-shared-Q8_0.gguf");
        let mut file = Vec::new();
        file.extend_from_slice(b"GGUF");
        file.extend_from_slice(&3u32.to_le_bytes());
        file.extend_from_slice(&0u64.to_le_bytes());
        file.extend_from_slice(&2u64.to_le_bytes());
        for (key, value) in [("general.architecture", "qwen4exp")] {
            file.extend_from_slice(&(key.len() as u64).to_le_bytes());
            file.extend_from_slice(key.as_bytes());
            file.extend_from_slice(&8u32.to_le_bytes());
            file.extend_from_slice(&(value.len() as u64).to_le_bytes());
            file.extend_from_slice(value.as_bytes());
        }
        let key = "qwen4exp.nextn_shared_target_tensors";
        file.extend_from_slice(&(key.len() as u64).to_le_bytes());
        file.extend_from_slice(key.as_bytes());
        file.extend_from_slice(&7u32.to_le_bytes());
        file.push(1);
        std::fs::write(&head, &file).unwrap();
        std::fs::write(&model, b"not read").unwrap();
        let beside = StrataAsk {
            model: &model,
            port: 1,
            data: PathBuf::from("/nowhere"),
            arch: "qwen4exp".into(),
            shape: None,
            settings: crate::strata_args::translate(&settings, "qwen4exp", &[], true, &|| None),
        };
        let shared = strata_choices(&beside);
        assert_eq!(shared.len(), 4, "drafting is tried first");
        assert!(shared[0].drafts && strata_line(&beside, &shared[0]).join(" ").contains("--drafting mtp"));
        let _ = std::fs::remove_dir_all(folder);
        // Qwen3.6 carries the layer in the model file.
        let q36 = ask(&settings, QWEN36);
        let choices = strata_choices(&q36);
        assert_eq!(choices.len(), 4);
        let first = strata_line(&q36, &choices[0]).join(" ");
        assert!(first.contains("--tune skip") && first.contains("--vision gpu"), "{first}");
        assert!(first.contains("--drafting mtp --set spec="), "{first}");
        // With the default arguments off the first try tells nothing of the tab, and the
        // words of the user are last.
        settings.send_default_args = false;
        settings.extra_args = "--context 64k".into();
        let bare = ask(&settings, "qwen4exp");
        let line = strata_line(&bare, &strata_choices(&bare)[0]).join(" ");
        assert!(line.ends_with("--no-tui --context 64k"), "{line}");
        assert!(line.contains("--tune skip") && !line.contains("--parallel"));
    }

    #[test]
    fn settings_from_before_keep_their_own_llama() {
        let mut cfg = Config::default();
        cfg.llama_source = String::new();
        let room = std::env::temp_dir().join(format!("natter-own-llama-{}", std::process::id()));
        fs::create_dir_all(&room).unwrap();
        fs::write(room.join(server_name()), "").unwrap();
        cfg.llama_dir = room.display().to_string();
        assert!(!llama_managed(&cfg));
        assert_eq!(llama_dir(&cfg), cfg.llama_dir);
        cfg.llama_source = "managed".into();
        assert!(llama_managed(&cfg));
        cfg.llama_source = String::new();
        cfg.llama_dir = String::new();
        assert!(llama_managed(&cfg));
        let _ = fs::remove_dir_all(&room);
    }
}
