//! The private workspace: a small invisible desktop for one chat, with a pointer, a keyboard and a
//! list of elements of its own. Nothing in it reaches the user's screen, pointer or programs, and
//! everything in it ends with it. It is a sway without a screen, so it needs Linux.

use super::desk::linux::sway_socket_in;
use crate::tether::{self, Tethered};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub const WIDTH: u32 = 1440;
pub const HEIGHT: u32 = 900;

const NAME: &str = "autumn-room-";

/// Folders of a program that was ended before it could tidy up.
fn sweep(base: &Path, start: &str) {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: only asks for a number.
    let me = unsafe { libc::getuid() };
    for entry in fs::read_dir(base).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(pid) = name.strip_prefix(start).and_then(|n| n.split('-').next()).and_then(|n| n.parse::<u32>().ok()) else { continue };
        let mine = entry.metadata().is_ok_and(|m| m.is_dir() && m.uid() == me);
        if mine && pid != std::process::id() && !Path::new(&format!("/proc/{pid}")).exists() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// A folder that goes with the workspace. Only the user may look into it.
pub(crate) struct Folder(pub(crate) PathBuf);

impl Folder {
    /// A new one in `base`, whose name begins with `start`.
    pub(crate) fn made(base: &Path, start: &str) -> Result<Folder, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        sweep(base, start);
        // Sockets need a short path.
        let path = base.join(format!("{start}{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::DirBuilder::new().mode(0o700).create(&path).map_err(|e| format!("a private folder cannot be made: {e}"))?;
        Ok(Folder(path))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Programs that are just ending may still write into it.
        for _ in 0..20 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// A session bus without a folder of services.
const BUS_RULES: &str = r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#;

pub struct Room {
    apps: Vec<Child>,
    /// The bus for the programs, the bus for their elements, its registry, the desktop.
    parts: Vec<Tethered>,
    folder: Folder,
    env: Vec<(&'static str, OsString)>,
    pub display: PathBuf,
    pub ipc: PathBuf,
    /// None: this computer has no accessibility service; programs are read from their picture.
    pub bus: Option<String>,
    /// The commands of the chat run in a sandbox, so a window for commands is not opened here.
    pub sandboxed: bool,
}

fn quiet(command: &mut Command) -> &mut Command {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

fn found(places: &[&str]) -> Option<PathBuf> {
    places.iter().map(PathBuf::from).find(|p| p.is_file())
}

/// Waits until a socket takes connections.
fn listens(socket: &Path, most: Duration) -> bool {
    let until = Instant::now() + most;
    while Instant::now() < until {
        if UnixStream::connect(socket).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    false
}

impl Room {
    pub fn open(size: (u32, u32), stopped: impl Fn() -> bool) -> Result<Room, String> {
        let folder = Folder::made(&std::env::temp_dir(), NAME)?;
        let at = folder.0.clone();
        let mut env: Vec<(&'static str, OsString)> = vec![
            ("XDG_RUNTIME_DIR", at.clone().into()),
            ("XDG_SESSION_TYPE", "wayland".into()),
            ("XDG_CURRENT_DESKTOP", "sway".into()),
            ("GDK_BACKEND", "wayland".into()),
            ("QT_QPA_PLATFORM", "wayland;xcb".into()),
            ("ELECTRON_OZONE_PLATFORM_HINT", "wayland".into()),
            ("MOZ_ENABLE_WAYLAND", "1".into()),
            // Every kind of program is told that somebody wants its list of elements.
            ("ACCESSIBILITY_ENABLED", "1".into()),
            ("GNOME_ACCESSIBILITY", "1".into()),
            ("NO_AT_BRIDGE", "0".into()),
            ("QT_ACCESSIBILITY", "1".into()),
            ("QT_LINUX_ACCESSIBILITY_ALWAYS_ON", "1".into()),
        ];
        // Settings of its own as well: what is changed in here changes nothing for the user, and what
        // they opened last is not told. Data stays theirs: the trash is in it.
        let (config, state) = (at.join("config"), at.join("state"));
        fs::create_dir_all(&config).and_then(|()| fs::create_dir_all(&state)).map_err(|e| e.to_string())?;
        if let Some(dirs) = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).map(|c| c.join("user-dirs.dirs")) {
            let _ = fs::copy(dirs, config.join("user-dirs.dirs"));
        }
        env.push(("XDG_CONFIG_HOME", config.into()));
        env.push(("XDG_STATE_HOME", state.into()));
        let mut parts = Vec::new();

        // A bus of its own: a program that runs on the user's desktop already must not be asked to
        // open its next window there.
        let session = at.join("bus");
        let address = format!("unix:path={}", session.display());
        // It starts no services. The installed ones run outside of every sandbox, and one of them
        // (org.freedesktop.Flatpak) runs any command it is given: a command in a sandbox that may talk
        // to this bus would get out through it.
        let rules = at.join("bus.conf");
        fs::write(&rules, BUS_RULES).map_err(|e| e.to_string())?;
        let mut command = Command::new("dbus-daemon");
        command.arg(format!("--config-file={}", rules.display())).args(["--nofork", "--nopidfile"]).arg(format!("--address={address}")).envs(env.iter().map(|(k, v)| (*k, v))).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
        let has_bus = tether::spawn(quiet(&mut command), Duration::from_millis(300)).map(|t| parts.push(t)).is_ok() && listens(&session, Duration::from_secs(3));
        // Without one, better none than the user's.
        env.push(("DBUS_SESSION_BUS_ADDRESS", if has_bus { address.clone().into() } else { format!("unix:path={}/none", at.display()).into() }));

        let mut bus = None;
        let rules = found(&["/usr/share/defaults/at-spi2/accessibility.conf", "/etc/at-spi2/accessibility.conf"]);
        if let Some(rules) = rules.filter(|_| has_bus) {
            let socket = at.join("a11y");
            let own = format!("unix:path={}", socket.display());
            let mut command = Command::new("dbus-daemon");
            command.arg(format!("--config-file={}", rules.display())).args(["--nofork", "--nopidfile"]).arg(format!("--address={own}")).envs(env.iter().map(|(k, v)| (*k, v))).env("AT_SPI_BUS_ADDRESS", &own).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
            if tether::spawn(quiet(&mut command), Duration::from_millis(300)).map(|t| parts.push(t)).is_ok() && listens(&socket, Duration::from_secs(3)) {
                env.push(("AT_SPI_BUS_ADDRESS", own.clone().into()));
                if let Some(registry) = found(&["/usr/lib/at-spi2-registryd", "/usr/libexec/at-spi2-registryd", "/usr/lib/at-spi2-core/at-spi2-registryd", "/usr/lib/at-spi2/at-spi2-registryd"]) {
                    let mut command = Command::new(registry);
                    command.envs(env.iter().map(|(k, v)| (*k, v))).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
                    if let Ok(registry) = tether::spawn(quiet(&mut command), Duration::from_millis(300)) {
                        parts.push(registry);
                    }
                }
                bus = Some(own);
            }
        }

        // One window fills the workspace; the next one lies over it and has a tab, as nobody can
        // move windows apart here. The first window of a program keeps its own size when it is small.
        let x11 = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("Xwayland").is_file()));
        let config = at.join("sway.conf");
        fs::write(
            &config,
            format!(
                "xwayland {}\noutput * mode {}x{} scale 1\noutput * bg #3b2a22 solid_color\ndefault_border none\ndefault_floating_border none\nfocus_follows_mouse no\nfocus_on_window_activation focus\nworkspace_layout tabbed\nfont pango:sans 10\nexec sh -c 'printf %s \"$DISPLAY\" > \"{}/x11.new\" && mv \"{}/x11.new\" \"{}/x11\"'\n",
                if x11 { "enable" } else { "disable" },
                size.0,
                size.1,
                at.display(),
                at.display(),
                at.display()
            ),
        )
        .map_err(|e| e.to_string())?;
        let log = fs::File::create(at.join("sway.log")).map_err(|e| e.to_string())?;
        let mut command = Command::new("sway");
        command
            .args(["--unsupported-gpu", "--config"])
            .arg(&config)
            .envs(env.iter().filter(|(k, _)| !k.starts_with("QT") && !k.starts_with("GDK")).map(|(k, v)| (*k, v)))
            .envs([("WLR_BACKENDS", "headless"), ("WLR_HEADLESS_OUTPUTS", "1"), ("WLR_RENDERER", "pixman"), ("WLR_LIBINPUT_NO_DEVICES", "1")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log);
        for name in ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY", "SWAYSOCK", "I3SOCK"] {
            command.env_remove(name);
        }
        let sway = tether::spawn(&mut command, Duration::from_millis(500)).map_err(|e| {
            if e.kind() == ErrorKind::NotFound {
                String::from("The private workspace needs the program sway. Install the package sway, then try again.")
            } else {
                format!("The private workspace did not start: {e}")
            }
        })?;
        parts.push(sway);
        let mut room = Room { apps: Vec::new(), parts, folder, env, display: PathBuf::new(), ipc: PathBuf::new(), bus, sandboxed: false };
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if stopped() || Instant::now() > until {
                return Err(String::from("The private workspace did not start in time."));
            }
            if room.parts.last_mut().is_some_and(Tethered::ended) {
                let log = fs::read_to_string(at.join("sway.log")).unwrap_or_default();
                let lines: Vec<&str> = log.lines().rev().take(3).collect();
                return Err(format!("The private workspace did not start. sway says: {}", lines.into_iter().rev().collect::<Vec<_>>().join(" ")));
            }
            let display = fs::read_dir(&at).ok().and_then(|all| all.flatten().map(|e| e.path()).find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("wayland-") && !n.ends_with(".lock"))));
            if let (Some(display), Some(ipc), true) = (display, sway_socket_in(&at), at.join("x11").exists()) {
                if UnixStream::connect(&display).is_ok() && UnixStream::connect(&ipc).is_ok() {
                    room.env.push(("WAYLAND_DISPLAY", display.clone().into()));
                    room.env.push(("SWAYSOCK", ipc.clone().into()));
                    if let Ok(x) = fs::read_to_string(at.join("x11")).map(|x| x.trim().to_string()) {
                        if !x.is_empty() {
                            room.env.push(("DISPLAY", x.into()));
                        }
                    }
                    (room.display, room.ipc) = (display, ipc);
                    return Ok(room);
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// What a program has to be told to open its windows here.
    pub fn env(&self) -> &[(&'static str, OsString)] {
        &self.env
    }

    /// The same for commands of the chat's terminal, which keep the user's settings. The way to give
    /// orders to the desktop itself is left out: through it a command would get out of its sandbox.
    pub fn env_for_commands(&self) -> Vec<(String, OsString)> {
        self.env.iter().filter(|(k, _)| !matches!(*k, "XDG_CONFIG_HOME" | "XDG_STATE_HOME" | "XDG_CURRENT_DESKTOP" | "SWAYSOCK")).map(|(k, v)| ((*k).to_string(), v.clone())).collect()
    }

    /// The files such a command has to reach: the screen and the two buses.
    pub fn doors(&self) -> Vec<PathBuf> {
        let mut doors = vec![self.display.clone(), self.folder.0.join("bus"), self.folder.0.join("a11y")];
        if let Some((_, x)) = self.env.iter().find(|(k, _)| *k == "DISPLAY") {
            let number: String = x.to_string_lossy().trim_start_matches(':').chars().take_while(char::is_ascii_digit).collect();
            doors.push(PathBuf::from(format!("/tmp/.X11-unix/X{number}")));
        }
        doors.retain(|d| d.exists());
        doors
    }

    /// What must not reach a program from the user's desktop.
    pub fn without(&self) -> impl Iterator<Item = &'static str> + '_ {
        ["DISPLAY", "WAYLAND_SOCKET", "SWAYSOCK", "I3SOCK", "XAUTHORITY"].into_iter().filter(|name| !self.env.iter().any(|(k, _)| k == name))
    }

    /// Everything a command needs so that the windows it opens are in here.
    pub fn door(&self) -> super::Doorway {
        super::Doorway { set: self.env_for_commands(), without: self.without().map(str::to_string).collect(), doors: self.doors(), devices: Vec::new() }
    }

    /// Whether the desktop still runs.
    pub fn alive(&mut self) -> bool {
        self.parts.last_mut().is_some_and(|sway| !sway.ended())
    }

    /// Starts an installed program in here; its full name.
    pub fn start(&mut self, name: &str) -> Result<String, String> {
        let entry = super::programs::find(name).ok_or_else(|| format!("No program called “{name}” is installed."))?;
        if self.sandboxed && entry.terminal {
            return Err(format!("{} is not opened here, because the commands of this chat run in a sandbox. Use the terminal tool; windows of programs started there open in this workspace.", entry.shown));
        }
        let mut words = super::programs::words(&entry.command);
        if words.is_empty() {
            return Err(format!("{} has no command.", entry.shown));
        }
        self.own_profile(&mut words)?;
        self.apps.retain_mut(|a| matches!(a.try_wait(), Ok(None)));
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).envs(self.env.iter().map(|(k, v)| (*k, v)));
        for name in self.without() {
            command.env_remove(name);
        }
        if let Some(home) = std::env::var_os("HOME") {
            command.current_dir(home);
        }
        let mut child = quiet(&mut command).process_group(0).spawn().map_err(|e| format!("{} could not be started: {e}.", entry.shown))?;
        // One that fails at once is told; one that hands over to another process is fine.
        let until = Instant::now() + Duration::from_millis(250);
        while Instant::now() < until {
            match child.try_wait() {
                Ok(Some(status)) if !status.success() => return Err(format!("{} ended at once ({status}).", entry.shown)),
                Ok(Some(_)) => return Ok(entry.shown),
                _ => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        self.apps.push(child);
        Ok(entry.shown)
    }

    /// A browser gets a profile of its own: the user's is in use, and its logins are none of the
    /// model's business.
    fn own_profile(&self, words: &mut Vec<String>) -> Result<(), String> {
        const FOXES: [&str; 6] = ["firefox", "librewolf", "waterfox", "floorp", "zen-browser", "zen"];
        const CHROMES: [&str; 6] = ["chromium", "chrome", "brave", "vivaldi", "opera", "microsoft-edge"];
        let program = words[0].rsplit('/').next().unwrap_or("").to_lowercase();
        let fox = FOXES.iter().any(|f| program == *f || program.starts_with(&format!("{f}-")));
        let chrome = CHROMES.iter().any(|c| program.contains(c));
        if !fox && !chrome {
            return Ok(());
        }
        let folder = self.folder.0.join(format!("profile-{program}"));
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let shown = folder.display().to_string();
        if fox {
            let settings = [
                ("browser.aboutwelcome.enabled", "false"),
                ("browser.shell.checkDefaultBrowser", "false"),
                ("datareporting.policy.dataSubmissionEnabled", "false"),
                ("datareporting.policy.dataSubmissionPolicyBypassNotification", "true"),
                ("toolkit.telemetry.reportingpolicy.firstRun", "false"),
                ("browser.startup.homepage_override.mstone", "\"ignore\""),
                ("termsofuse.bypassNotification", "true"),
                ("browser.sessionstore.resume_from_crash", "false"),
            ];
            let text: String = settings.iter().map(|(k, v)| format!("user_pref(\"{k}\", {v});\n")).collect();
            fs::write(folder.join("user.js"), text).map_err(|e| e.to_string())?;
            words.splice(1..1, ["--profile".to_string(), shown, "--no-remote".to_string()]);
        } else {
            words.splice(1..1, [format!("--user-data-dir={shown}"), "--no-first-run".into(), "--no-default-browser-check".into(), "--force-renderer-accessibility".into(), "--ozone-platform-hint=auto".into()]);
        }
        Ok(())
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        for app in &mut self.apps {
            // SAFETY: the program was not waited for, so the group is still its own.
            unsafe {
                libc::kill(-(app.id() as libc::pid_t), libc::SIGTERM);
            }
        }
        // The desktop goes first: programs that lose it end by themselves.
        for part in self.parts.iter_mut().rev() {
            // SAFETY: as above.
            unsafe {
                libc::kill(-(part.id() as libc::pid_t), libc::SIGTERM);
            }
        }
        let until = Instant::now() + Duration::from_millis(600);
        while Instant::now() < until && (self.apps.iter_mut().any(|a| matches!(a.try_wait(), Ok(None))) || self.parts.iter_mut().any(|p| !p.ended())) {
            std::thread::sleep(Duration::from_millis(15));
        }
        for app in &mut self.apps {
            if matches!(app.try_wait(), Ok(None)) {
                // SAFETY: as above.
                unsafe {
                    libc::kill(-(app.id() as libc::pid_t), libc::SIGKILL);
                }
                let _ = app.wait();
            }
        }
        for part in &mut self.parts {
            let _ = part.kill();
            let _ = part.wait();
        }
    }
}

/// How many workspaces may be open at once.
pub const MOST: usize = 4;

/// Whether this computer has what a workspace needs.
pub fn problem() -> Option<String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    (!std::env::split_paths(&path).any(|d| d.join("sway").is_file())).then(|| String::from("The private workspace needs the program sway (package “sway”)."))
}
