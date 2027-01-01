//! The screen itself, as an X server without a monitor, and the hand of the model on it.

use super::{command_in, number, refused, yes, Around, Step, HEIGHT, IDLE_MINUTES, WIDTH};
use crate::background::{self, Run};
use crate::computer::hands::{keysym, letter, x11::Keyboard};
use crate::computer::room::Folder;
use crate::computer::Doorway;
use crate::tether::{self, Tethered};
use crate::tools;
use crate::util::{self, Watch};
use crate::viewimage::{Opening, Picture};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::{DefaultStream, RustConnection};
use x11rb::wrapper::ConnectionExt as _;

type Problem = Box<dyn std::error::Error>;

const NAME: &str = "autumn-screen-";
const MOST_SCREENS: usize = 4;
/// A program gets so long to show a window.
const WINDOW: Duration = Duration::from_secs(if cfg!(test) { 8 } else { 25 });
/// A program that works hard behind a picture that stands still is loading: a game on the processor
/// shows its logo for many seconds while it prepares its graphics. So long it is waited for.
const LOADING: Duration = Duration::from_secs(if cfg!(test) { 6 } else { 12 });
/// What the model reads of one program in one call.
const MOST_PRINTED: usize = 6000;
/// Games look at the keyboard once a frame, and a frame drawn by the processor takes its time.
const PRESSED: Duration = Duration::from_millis(60);

enum Slot {
    Open(Arc<Mutex<Screen>>),
    /// Closed because nobody used it, which the model has not been told yet.
    Idle,
}

fn slots() -> MutexGuard<'static, HashMap<String, Slot>> {
    static SLOTS: OnceLock<Mutex<HashMap<String, Slot>>> = OnceLock::new();
    SLOTS.get_or_init(Default::default).lock().unwrap_or_else(|held| held.into_inner())
}

pub fn end(chat: &str) {
    let gone = slots().remove(chat);
    // Ending the programs takes a moment, and the caller may hold the state of the engine.
    if let Some(Slot::Open(screen)) = gone {
        std::thread::spawn(move || drop(screen));
    }
}

pub fn end_all() {
    let all: Vec<Slot> = slots().drain().map(|(_, slot)| slot).collect();
    let ending: Vec<_> = all.into_iter().map(|slot| std::thread::spawn(move || drop(slot))).collect();
    for one in ending {
        let _ = one.join();
    }
}

struct Program {
    number: usize,
    command: String,
    jailed: bool,
    run: Run,
    read: [usize; 2],
    /// The model knows that it ended.
    told: bool,
}

struct Screen {
    programs: Vec<Program>,
    started: usize,
    server: Tethered,
    link: RustConnection,
    root: xproto::Window,
    size: (u32, u32),
    display: String,
    folder: Folder,
    /// The window that was given the keyboard last.
    front: xproto::Window,
    /// Letters this keyboard does not have, and the keys they were put on.
    lent: Vec<(u32, u8)>,
    used: Instant,
}

/// What a program of the screen has to show who it is: without it nobody else's program gets in.
fn write_key(at: &Path, cookie: &[u8]) -> std::io::Result<()> {
    let mut made = Vec::new();
    // For every address and every display.
    made.extend(0xffff_u16.to_be_bytes());
    for part in [&b""[..], b"", KEY_KIND, cookie] {
        made.extend((part.len() as u16).to_be_bytes());
        made.extend(part);
    }
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(at)?.write_all(&made)
}

const KEY_KIND: &[u8] = b"MIT-MAGIC-COOKIE-1";

struct Window {
    id: xproto::Window,
    name: String,
    at: (i32, i32),
    size: (u32, u32),
    /// A menu or a hint, which looks after itself.
    popup: bool,
}

impl Screen {
    fn open(size: (u32, u32), watch: &Watch) -> Result<Screen, String> {
        let program = crate::viewpage::program(&["Xvfb"]).ok_or("Xvfb was not found")?;
        // In `/tmp` a sandbox would leave an empty folder behind in the working directory.
        let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|one| one.is_dir()).unwrap_or_else(std::env::temp_dir);
        let folder = Folder::made(&base, NAME).or_else(|_| Folder::made(&std::env::temp_dir(), NAME))?;
        let mut cookie = [0u8; 16];
        getrandom::fill(&mut cookie).map_err(|e| e.to_string())?;
        let key = folder.0.join("key");
        write_key(&key, &cookie).map_err(|e| e.to_string())?;
        let log = folder.0.join("xvfb.log");
        let mut command = Command::new(program);
        command
            .args(["-displayfd", "1", "-screen", "0", &format!("{}x{}x24", size.0, size.1), "-dpi", "96"])
            .args(["-nolisten", "tcp", "-noreset"])
            // Memory shared by number: a program in a sandbox has numbers of its own, and the server would
            // show the memory of another program.
            .args(["-extension", "MIT-SHM", "-auth"])
            .arg(&key)
            .envs(software().iter().map(|(name, value)| (*name, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(&log).map_err(|e| e.to_string())?);
        let mut server = tether::spawn(&mut command, Duration::from_secs(1)).map_err(|e| format!("Xvfb did not start: {e}"))?;
        // It looks for a free number itself and says which one it took.
        let out = server.stdout.take().ok_or("Xvfb has no output")?;
        let (told, hears) = mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            let _ = BufReader::new(out).read_line(&mut line);
            let _ = told.send(line.trim().to_string());
        });
        let until = Instant::now() + Duration::from_secs(15);
        let display = loop {
            match hears.recv_timeout(Duration::from_millis(50)) {
                Ok(display) if !display.is_empty() => break display,
                Err(mpsc::RecvTimeoutError::Timeout) if !watch.expired() && Instant::now() < until => {}
                _ => {
                    let _ = server.kill();
                    let _ = server.wait();
                    let said = std::fs::read_to_string(&log).unwrap_or_default();
                    let last: Vec<&str> = said.lines().filter(|line| !line.trim().is_empty()).rev().take(3).collect();
                    return Err(format!("The virtual screen did not start. {}", last.into_iter().rev().collect::<Vec<_>>().join(" ")));
                }
            }
        };
        let link = UnixStream::connect(format!("/tmp/.X11-unix/X{display}"))
            .map_err(Problem::from)
            .and_then(|stream| Ok(DefaultStream::from_unix_stream(stream)?.0))
            .and_then(|stream| Ok(RustConnection::connect_to_stream_with_auth_info(stream, 0, KEY_KIND.to_vec(), cookie.to_vec())?));
        let link = match link {
            Ok(link) => link,
            Err(problem) => {
                let _ = server.kill();
                let _ = server.wait();
                return Err(format!("The virtual screen could not be reached: {problem}"));
            }
        };
        let root = link.setup().roots[0].root;
        Ok(Screen { programs: Vec::new(), started: 0, server, link, root, size, display, folder, front: 0, lent: Vec::new(), used: Instant::now() })
    }

    /// What a command needs so that its windows open here and nowhere else.
    fn door(&self, card: bool) -> Doorway {
        let key = self.folder.0.join("key");
        let own = self.folder.0.display().to_string();
        let set = [
            ("DISPLAY", format!(":{}", self.display)),
            ("XAUTHORITY", key.display().to_string()),
            // Without these a program finds the desktop, the sound and the other programs of the user.
            ("XDG_RUNTIME_DIR", own.clone()),
            ("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={own}/none")),
            ("XDG_SESSION_TYPE", "x11".into()),
            ("GDK_BACKEND", "x11".into()),
            ("QT_QPA_PLATFORM", "xcb".into()),
            ("SDL_VIDEODRIVER", "x11".into()),
            ("SDL_VIDEO_DRIVER", "x11".into()),
            ("SDL_AUDIODRIVER", "dummy".into()),
            ("SDL_AUDIO_DRIVER", "dummy".into()),
            ("ELECTRON_OZONE_PLATFORM_HINT", "x11".into()),
            ("MOZ_ENABLE_WAYLAND", "0".into()),
            ("NO_AT_BRIDGE", "1".into()),
        ];
        let (drawn, devices) = if card { on_the_card() } else { (software().to_vec(), Vec::new()) };
        let mut without: Vec<String> = ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "SWAYSOCK", "I3SOCK", "AT_SPI_BUS_ADDRESS", "PULSE_SERVER", "VK_ADD_DRIVER_FILES", "DESKTOP_STARTUP_ID", "XDG_ACTIVATION_TOKEN"].map(String::from).to_vec();
        if card {
            // This program itself may have been started with them.
            without.extend(software().iter().map(|(name, _)| name.to_string()));
        }
        let set = set.into_iter().chain(drawn);
        Doorway {
            set: set.map(|(name, value)| (name.to_string(), value.into())).collect(),
            without,
            doors: vec![PathBuf::from(format!("/tmp/.X11-unix/X{}", self.display)), key],
            devices,
        }
    }

    // ---- the windows

    fn name_of(&self, window: xproto::Window) -> Result<String, Problem> {
        for atom in [&b"_NET_WM_NAME"[..], b"WM_NAME"] {
            let atom = self.link.intern_atom(false, atom)?.reply()?.atom;
            let told = self.link.get_property(false, window, atom, xproto::AtomEnum::ANY, 0, 256)?.reply()?;
            if !told.value.is_empty() {
                return Ok(String::from_utf8_lossy(&told.value).into_owned());
            }
        }
        Ok(String::new())
    }

    /// The windows that show, the lowest first.
    fn windows(&self) -> Result<Vec<Window>, Problem> {
        let mut all = Vec::new();
        for id in self.link.query_tree(self.root)?.reply()?.children {
            // One that goes in this moment is none.
            let (Ok(how), Ok(form)) = (self.link.get_window_attributes(id)?.reply(), self.link.get_geometry(id)?.reply()) else { continue };
            if how.map_state != xproto::MapState::VIEWABLE || how.class == xproto::WindowClass::INPUT_ONLY || form.width < 4 || form.height < 4 {
                continue;
            }
            let Ok(name) = self.name_of(id) else { continue };
            all.push(Window { id, name, at: (i32::from(form.x), i32::from(form.y)), size: (form.width.into(), form.height.into()), popup: how.override_redirect });
        }
        Ok(all)
    }

    /// What a window manager would do: the newest window is given the keyboard, and one that is larger
    /// than the screen is made to fit.
    fn look_after_windows(&mut self) -> Result<(), Problem> {
        let windows = self.windows()?;
        let Some(top) = windows.iter().rev().find(|one| !one.popup) else { return Ok(()) };
        if top.id != self.front {
            self.front = top.id;
            if top.size.0 > self.size.0 || top.size.1 > self.size.1 || top.at.0 < 0 || top.at.1 < 0 {
                let fit = xproto::ConfigureWindowAux::new().x(0).y(0).width(top.size.0.min(self.size.0)).height(top.size.1.min(self.size.1));
                let _ = self.link.configure_window(top.id, &fit)?.check();
            }
        }
        let has = self.link.get_input_focus()?.reply()?.focus;
        // Nothing, or whatever is under the pointer.
        if has <= 1 || has == self.root || windows.iter().all(|one| one.id != has && !self.is_in(has, one.id)) || (has != top.id && !self.is_in(has, top.id)) {
            let _ = self.link.set_input_focus(xproto::InputFocus::PARENT, top.id, x11rb::CURRENT_TIME)?.check();
        }
        self.link.sync()?;
        Ok(())
    }

    /// Whether a window is a part of another.
    fn is_in(&self, mut window: xproto::Window, whole: xproto::Window) -> bool {
        for _ in 0..32 {
            if window == whole {
                return true;
            }
            let Some(above) = self.link.query_tree(window).ok().and_then(|asked| asked.reply().ok()).map(|told| told.parent) else { return false };
            if above == self.root || above == x11rb::NONE {
                return false;
            }
            window = above;
        }
        false
    }

    // ---- the hand

    fn pixel(&self, at: (f64, f64)) -> (i16, i16) {
        let on = |n: f64, whole: u32| (n / 1000.0 * f64::from(whole)).round().clamp(0.0, f64::from(whole - 1)) as i16;
        (on(at.0, self.size.0), on(at.1, self.size.1))
    }

    fn send(&self, kind: u8, detail: u8, to: (i16, i16)) -> Result<(), Problem> {
        self.link.xtest_fake_input(kind, detail, x11rb::CURRENT_TIME, self.root, to.0, to.1, 0)?.check()?;
        Ok(())
    }

    fn go(&self, to: (i16, i16)) -> Result<(), Problem> {
        self.send(xproto::MOTION_NOTIFY_EVENT, 0, to)
    }

    fn button(&self, button: u8, down: bool) -> Result<(), Problem> {
        self.send(if down { xproto::BUTTON_PRESS_EVENT } else { xproto::BUTTON_RELEASE_EVENT }, button, (0, 0))
    }

    fn key(&self, code: u8, down: bool) -> Result<(), Problem> {
        self.send(if down { xproto::KEY_PRESS_EVENT } else { xproto::KEY_RELEASE_EVENT }, code, (0, 0))
    }

    /// A click brings the window under it to the front, as on any desktop.
    fn raise_under(&mut self, at: (i16, i16)) -> Result<(), Problem> {
        let under = self.windows()?.into_iter().rev().find(|one| {
            let (x, y) = (i32::from(at.0) - one.at.0, i32::from(at.1) - one.at.1);
            x >= 0 && y >= 0 && x < one.size.0 as i32 && y < one.size.1 as i32
        });
        if let Some(window) = under.filter(|one| !one.popup) {
            let _ = self.link.configure_window(window.id, &xproto::ConfigureWindowAux::new().stack_mode(xproto::StackMode::ABOVE))?.check();
            if window.id != self.front {
                self.front = window.id;
                let _ = self.link.set_input_focus(xproto::InputFocus::PARENT, window.id, x11rb::CURRENT_TIME)?.check();
            }
        }
        Ok(())
    }

    fn code_of(&self, name: &str) -> Result<u8, Problem> {
        let sym = keysym(name).ok_or_else(|| format!("there is no key “{name}”"))?;
        let keyboard = Keyboard::read(&self.link)?;
        Ok(keyboard.way(sym, 0, false).ok_or_else(|| format!("there is no key “{name}” here"))?.0)
    }

    fn write(&mut self, text: &str, watch: &Watch) -> Result<(), Problem> {
        let mut keyboard = Keyboard::read(&self.link)?;
        let shift = self.code_of("shift")?;
        for c in text.chars().filter(|c| *c != '\r') {
            if watch.expired() {
                return Err("the time of the call was over in the middle of the text".into());
            }
            let sym = letter(c);
            if keyboard.way(sym, 0, false).is_none() {
                let code = match keyboard.spare().pop() {
                    Some(code) => code,
                    // All are in use: the first one again, once its letter has surely arrived.
                    None if !self.lent.is_empty() => {
                        std::thread::sleep(Duration::from_millis(700));
                        self.lent.remove(0).1
                    }
                    None => return Err(format!("“{c}” cannot be typed here").into()),
                };
                self.link.change_keyboard_mapping(1, code, keyboard.width() as u8, &vec![sym; keyboard.width()])?.check()?;
                self.lent.push((sym, code));
                // Every program is told of it and asks for the new keyboard.
                std::thread::sleep(Duration::from_millis(150));
                keyboard = Keyboard::read(&self.link)?;
            }
            let (code, shifted) = keyboard.way(sym, 0, false).ok_or_else(|| format!("“{c}” cannot be typed here"))?;
            if shifted {
                self.key(shift, true)?;
            }
            let pressed = self.key(code, true).and_then(|()| self.key(code, false));
            if shifted {
                self.key(shift, false)?;
            }
            pressed?;
            std::thread::sleep(Duration::from_millis(12));
        }
        Ok(())
    }

    /// Keys go down one after another and up again in the other order, also when one of them fails.
    fn together(&self, codes: &[u8], held: Duration, watch: &Watch) -> Result<(), Problem> {
        let mut down = Vec::new();
        let mut made = Ok(());
        for code in codes {
            made = self.key(*code, true);
            if made.is_err() {
                break;
            }
            down.push(*code);
        }
        if made.is_ok() {
            rest(held, watch);
        }
        for code in down.iter().rev() {
            let up = self.key(*code, false);
            made = made.and(up);
        }
        made
    }

    fn take(&mut self, step: &Step, watch: &Watch) -> Result<(), Problem> {
        match step {
            Step::Click { at, button, times } => {
                let at = self.pixel(*at);
                self.raise_under(at)?;
                self.go(at)?;
                std::thread::sleep(Duration::from_millis(40));
                for _ in 0..*times {
                    self.button(*button, true)?;
                    std::thread::sleep(PRESSED);
                    self.button(*button, false)?;
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
            Step::Move(at) => self.go(self.pixel(*at))?,
            Step::Drag(from, to) => {
                let (from, to) = (self.pixel(*from), self.pixel(*to));
                self.raise_under(from)?;
                self.go(from)?;
                std::thread::sleep(PRESSED);
                self.button(1, true)?;
                // A program takes it for a drag only when the pointer travels.
                let mut made = Ok(());
                for n in 1..=12_i32 {
                    let on = |a: i16, b: i16| (i32::from(a) + (i32::from(b) - i32::from(a)) * n / 12) as i16;
                    std::thread::sleep(Duration::from_millis(20));
                    made = self.go((on(from.0, to.0), on(from.1, to.1)));
                    if made.is_err() {
                        break;
                    }
                }
                std::thread::sleep(PRESSED);
                self.button(1, false)?;
                made?;
            }
            Step::Scroll(at, amount) => {
                if let Some(at) = at {
                    self.go(self.pixel(*at))?;
                }
                let button = if *amount < 0 { 4 } else { 5 };
                for _ in 0..amount.unsigned_abs() {
                    self.button(button, true)?;
                    self.button(button, false)?;
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
            Step::Type(text) => {
                self.look_after_windows()?;
                self.write(text, watch)?;
            }
            Step::Press(chords) => {
                self.look_after_windows()?;
                for chord in chords {
                    let names = chord.mods.iter().copied().chain(chord.key.as_deref());
                    let codes = names.map(|name| self.code_of(name)).collect::<Result<Vec<u8>, Problem>>()?;
                    self.together(&codes, PRESSED, watch)?;
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
            Step::Hold(keys, ms) => {
                self.look_after_windows()?;
                let codes = keys.iter().map(|name| self.code_of(name)).collect::<Result<Vec<u8>, Problem>>()?;
                self.together(&codes, Duration::from_millis(*ms), watch)?;
            }
            Step::Wait(ms) => rest(Duration::from_millis(*ms), watch),
        }
        Ok(())
    }

    // ---- the picture

    fn picture(&self) -> Result<image::RgbImage, Problem> {
        let (wide, tall) = self.size;
        let told = self.link.get_image(xproto::ImageFormat::Z_PIXMAP, self.root, 0, 0, wide as u16, tall as u16, u32::MAX)?.reply()?;
        let little = self.link.setup().image_byte_order == xproto::ImageOrder::LSB_FIRST;
        let dots: Vec<u8> = told.data.chunks_exact(4).flat_map(|dot| if little { [dot[2], dot[1], dot[0]] } else { [dot[1], dot[2], dot[3]] }).collect();
        image::RgbImage::from_raw(wide, tall, dots).ok_or_else(|| "the picture of the screen is not whole".into())
    }

    // ---- the programs

    fn start(&mut self, command: &str, card: bool, around: &Around) -> Result<Option<String>, Problem> {
        let before: Vec<xproto::Window> = self.windows()?.iter().map(|one| one.id).collect();
        self.started += 1;
        let run = Run::start(command.to_string(), around.workdir.to_path_buf(), around.jailed, around.access, Some(self.door(card)), Watch::unbounded(), || {});
        self.programs.push(Program { number: self.started, command: command.to_string(), jailed: around.jailed, run: run.clone(), read: [0, 0], told: false });
        let until = Instant::now() + WINDOW;
        while Instant::now() < until && !around.watch.expired() {
            if self.windows()?.iter().any(|one| !before.contains(&one.id)) {
                self.look_after_windows()?;
                return self.drawn(&run, around.watch);
            }
            if run.wait(Duration::from_millis(60)).is_some() {
                break;
            }
        }
        Ok(None)
    }

    /// Wait until a new window shows what the program is about: until it draws picture after picture, or
    /// has come to rest. What comes back is a word on one that did neither.
    fn drawn(&self, run: &Run, watch: &Watch) -> Result<Option<String>, Problem> {
        const LOOK: Duration = Duration::from_millis(300);
        rest(Duration::from_millis(600), watch);
        let begun = Instant::now();
        let (mut last, mut since, mut moved, mut idle) = (self.picture()?, begun, 0, 0);
        let (mut spent, mut at) = (self.worked(), begun);
        while begun.elapsed() < WINDOW && !watch.expired() {
            rest(LOOK, watch);
            if run.ended().is_some() {
                break;
            }
            let (picture, now) = (self.picture()?, self.worked());
            // Half of one core.
            let busy = now.saturating_sub(spent) > at.elapsed() / 2;
            (spent, at) = (now, Instant::now());
            if picture != last {
                (last, since, moved) = (picture, at, moved + 1);
            } else {
                moved = 0;
            }
            idle = if busy { 0 } else { idle + 1 };
            // The first picture of a window is often empty, and never what there is to see while the
            // program works on.
            let empty = plain(&last);
            if (moved >= 3 && !empty) || (idle >= 2 && (!empty || begun.elapsed() > Duration::from_secs(5))) {
                return Ok(None);
            }
            if since.elapsed() >= LOADING && !empty {
                break;
            }
        }
        if run.ended().is_none() && !watch.expired() && since.elapsed() >= Duration::from_secs(3) {
            return Ok(Some(format!("The program works hard, but its picture has not changed for {} seconds. If this is not what you expect to see, it is still loading: look again with a wait step before you use it.", since.elapsed().as_secs())));
        }
        Ok(None)
    }

    /// The time the processor spent on the programs of this screen that run now. Their environment tells
    /// them from those of other screens, in the sandbox as well.
    fn worked(&self) -> Duration {
        let key = format!("XAUTHORITY={}", self.folder.0.join("key").display());
        // SAFETY: it only reads a number of the system.
        let second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
        let ticks = |one: &Path| {
            let about = std::fs::read(one.join("environ")).ok()?;
            about.split(|byte| *byte == 0).any(|part| part == key.as_bytes()).then_some(())?;
            let stat = std::fs::read_to_string(one.join("stat")).ok()?;
            // The name is in brackets and may hold anything. The times are the 14th and 15th field.
            let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
            Some(fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?)
        };
        let all: u64 = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|one| ticks(&one.path())).sum();
        Duration::from_millis(all * 1000 / second)
    }

    fn said(&mut self) -> String {
        let mut lines = Vec::new();
        for one in self.programs.iter_mut().filter(|one| !one.told) {
            let name = format!("Program {} ({})", one.number, short(one.command.lines().next().unwrap_or_default(), 80));
            let (head, new) = match one.run.ended() {
                Some(end) => {
                    one.told = true;
                    let mut new = background::rest_of(&one.run.watch, &mut one.read, &end);
                    if one.jailed && !end.sandboxed {
                        new.push_str("\n(It did not run, because the sandbox was not available)");
                    }
                    (format!("{name} ended after {}.", background::span(end.took)), new)
                }
                None => (format!("{name} runs."), one.run.watch.fresh(&mut one.read)),
            };
            let new = new.trim_end();
            lines.push(if new.is_empty() { head } else { format!("{head} It printed:\n{}", tail(new)) });
        }
        self.programs.retain(|one| !one.told);
        lines.join("\n")
    }

    fn shown(&self) -> Result<String, Problem> {
        let windows = self.windows()?;
        if windows.is_empty() {
            return Ok(String::from("No window is open."));
        }
        let per = |n: i32, whole: u32| (f64::from(n) * 1000.0 / f64::from(whole)).round();
        let lines: Vec<String> = windows
            .iter()
            .rev()
            .take(12)
            .map(|one| {
                let name = if one.popup { String::from("a menu or hint") } else if one.name.is_empty() { String::from("a window without a name") } else { format!("“{}”", short(&one.name, 80)) };
                let (right, low) = (one.at.0 + one.size.0 as i32, one.at.1 + one.size.1 as i32);
                format!("- {name}, x {} to {}, y {} to {}", per(one.at.0, self.size.0), per(right, self.size.0), per(one.at.1, self.size.1), per(low, self.size.1))
            })
            .collect();
        Ok(format!("Open windows, the front one first:\n{}", lines.join("\n")))
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        for one in &self.programs {
            one.run.watch.stop_now();
        }
        let until = Instant::now() + Duration::from_millis(1500);
        for one in &self.programs {
            let _ = one.run.wait(until.saturating_duration_since(Instant::now()));
        }
        // Asked to end, it takes its socket and its lock away.
        // SAFETY: the server was not waited for, so the number is still its own.
        unsafe {
            libc::kill(self.server.id() as libc::pid_t, libc::SIGTERM);
        }
        let until = Instant::now() + Duration::from_secs(1);
        while Instant::now() < until && !self.server.ended() {
            std::thread::sleep(Duration::from_millis(15));
        }
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

/// Everything is drawn by the processor: the cards of this computer are in use for the model, and
/// what a card draws does not always reach this screen. OpenGL has a switch for that. Vulkan, which
/// Godot and others take first, is shown only the driver that is a program (lavapipe); without one it
/// finds none, and the program falls back to OpenGL.
fn software() -> &'static [(&'static str, String)] {
    static FOUND: OnceLock<Vec<(&'static str, String)>> = OnceLock::new();
    FOUND.get_or_init(|| {
        let lists = ["/usr/share/vulkan/icd.d", "/usr/local/share/vulkan/icd.d", "/etc/vulkan/icd.d"];
        let drivers = lists.iter().flat_map(|list| std::fs::read_dir(list).into_iter().flatten().flatten());
        let mut drivers: Vec<String> = drivers.map(|one| one.path().display().to_string()).filter(|one| one.contains("/lvp_icd.") && one.ends_with(".json")).collect();
        drivers.sort();
        let drivers = if drivers.is_empty() { String::from("/none") } else { drivers.join(":") };
        vec![
            ("LIBGL_ALWAYS_SOFTWARE", "1".into()),
            ("__GLX_VENDOR_LIBRARY_NAME", "mesa".into()),
            ("VK_DRIVER_FILES", drivers.clone()),
            // The name of older loaders.
            ("VK_ICD_FILENAMES", drivers),
        ]
    })
}

fn nvidia() -> bool {
    Path::new("/proc/driver/nvidia/version").exists() && Path::new("/dev/nvidiactl").exists()
}

/// The settings and the devices for a program that draws with the graphics card. The screen offers
/// OpenGL by the processor only, so the driver of NVIDIA has to be named. Vulkan finds the card itself.
fn on_the_card() -> (Vec<(&'static str, String)>, Vec<PathBuf>) {
    let set = if nvidia() { vec![("__GLX_VENDOR_LIBRARY_NAME", "nvidia".into())] } else { Vec::new() };
    let inside = |folder: &str| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|one| one.path());
    let named = |one: &PathBuf, starts: &str| one.file_name().is_some_and(|name| name.to_string_lossy().starts_with(starts));
    let mut devices: Vec<PathBuf> = inside("/dev").filter(|one| named(one, "nvidia") && !one.is_dir()).collect();
    // Only the part that draws. The other one sets the monitors.
    devices.extend(inside("/dev/dri").filter(|one| named(one, "renderD")));
    // The driver of NVIDIA looks there whether it is loaded.
    devices.extend(inside("/sys/module").filter(|one| named(one, "nvidia")));
    devices.sort();
    (set, devices)
}

fn rest(time: Duration, watch: &Watch) {
    let until = Instant::now() + time;
    while !watch.expired() {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        std::thread::sleep(left.min(Duration::from_millis(50)));
    }
}

/// One colour from edge to edge.
fn plain(picture: &image::RgbImage) -> bool {
    let first = picture.get_pixel(0, 0);
    picture.pixels().all(|one| one == first)
}

fn short(text: &str, most: usize) -> String {
    let cut: String = text.chars().take(most).collect();
    if cut.len() < text.len() { format!("{cut}…") } else { cut }
}

fn tail(text: &str) -> &str {
    let Some(mut from) = text.len().checked_sub(MOST_PRINTED) else { return text };
    while !text.is_char_boundary(from) {
        from += 1;
    }
    &text[from..]
}

/// Closes a screen that nobody uses any more.
fn closes_when_idle(chat: String, screen: &Arc<Mutex<Screen>>, after: Duration) {
    let weak = Arc::downgrade(screen);
    std::thread::spawn(move || loop {
        std::thread::sleep((after / 20).clamp(Duration::from_millis(20), Duration::from_secs(20)));
        let Some(screen) = weak.upgrade() else { return };
        // One that is locked is at work.
        if !screen.try_lock().is_ok_and(|held| held.used.elapsed() >= after) {
            continue;
        }
        let mut slots = slots();
        if matches!(slots.get(&chat), Some(Slot::Open(one)) if Arc::ptr_eq(one, &screen)) {
            slots.insert(chat, Slot::Idle);
        }
        drop(slots);
        return;
    });
}

pub fn run(call: &Value, steps: &[Step], around: &Around) -> Opening {
    run_for(call, steps, around, Duration::from_secs(IDLE_MINUTES * 60))
}

fn run_for(call: &Value, steps: &[Step], around: &Around, idle: Duration) -> Opening {
    let command = command_in(call);
    let mut notes: Vec<String> = Vec::new();
    if yes(call, "close") == Some(true) {
        let had = slots().remove(around.chat);
        let open = matches!(had, Some(Slot::Open(_)));
        drop(had);
        if command.is_none() {
            let output = if open { "The virtual screen and all programs on it are closed." } else { "No virtual screen was open." };
            return Opening { report: tools::Report { ok: true, output: output.into() }, pictures: Vec::new() };
        }
    }
    let held = {
        let mut slots = slots();
        match slots.get(around.chat) {
            Some(Slot::Open(one)) => Some(one.clone()),
            Some(Slot::Idle) => {
                slots.remove(around.chat);
                notes.push(format!("The screen had been closed, because it was not used for {IDLE_MINUTES} minutes, and its programs had ended."));
                None
            }
            None => None,
        }
    };
    let asked = |key: &str, usual: u32, least: f64, most: f64| number(call.get(key)).map_or(usual, |n| n.clamp(least, most) as u32);
    let size = (asked("width", WIDTH, 320.0, 1920.0), asked("height", HEIGHT, 240.0, 1200.0));
    let screen = match held {
        Some(screen) => screen,
        None => {
            if command.is_none() {
                notes.push(String::from("No virtual screen is open. Start a program on it with command."));
                return refused(notes.join(" "));
            }
            if slots().values().filter(|one| matches!(one, Slot::Open(_))).count() >= MOST_SCREENS {
                return refused(format!("{MOST_SCREENS} chats have a virtual screen open already. Nothing was started. One of them has to close its screen first."));
            }
            let screen = match Screen::open(size, around.watch) {
                Ok(made) => Arc::new(Mutex::new(made)),
                Err(why) => return refused(why),
            };
            slots().insert(around.chat.to_string(), Slot::Open(screen.clone()));
            closes_when_idle(around.chat.to_string(), &screen, idle);
            screen
        }
    };
    let Ok(mut screen) = screen.lock() else { return refused("The virtual screen cannot be used any more.") };
    screen.used = Instant::now();
    if (call.get("width").is_some() || call.get("height").is_some()) && screen.size != size {
        notes.push(format!("The screen stays {} by {}: its size is set when it is opened. Use close together with command to open it anew.", screen.size.0, screen.size.1));
    }
    let made = work(&mut screen, call, command.as_deref(), steps, around, &mut notes);
    screen.used = Instant::now();
    match made {
        Ok(made) => made,
        Err(problem) => {
            let over = screen.server.ended();
            drop(screen);
            if over {
                end(around.chat);
                return refused("The virtual screen has ended by itself, and the programs on it with it. Start the program again with command.");
            }
            refused(format!("The virtual screen could not be used: {problem}"))
        }
    }
}

fn work(screen: &mut Screen, call: &Value, command: Option<&str>, steps: &[Step], around: &Around, notes: &mut Vec<String>) -> Result<Opening, Problem> {
    let watch = around.watch;
    let mut ok = true;
    if let Some(command) = command {
        let card = yes(call, "gpu") == Some(true);
        if card && !nvidia() {
            notes.push(String::from("Only NVIDIA cards are known to draw on this screen, and this computer has none that can be used. The program may have been drawn by the processor, or show nothing."));
        }
        notes.extend(screen.start(command, card, around)?);
        // One that failed before it showed anything.
        ok = screen.programs.last().and_then(|one| one.run.ended()).is_none_or(|end| end.ok);
    }
    if command.is_none() && yes(call, "gpu") == Some(true) {
        notes.push(String::from("gpu counts only for a program that is started with command. Those that run draw as before."));
    }
    if ok {
        for (n, step) in steps.iter().enumerate() {
            let made = if watch.expired() { Err("the time of the call was over".into()) } else { screen.take(step, watch) };
            if let Err(problem) = made {
                if screen.server.ended() {
                    return Err(problem);
                }
                ok = false;
                notes.push(format!("Step {} was not done: {problem}. Neither were those after it.", n + 1));
                break;
            }
            std::thread::sleep(Duration::from_millis(60));
            screen.look_after_windows()?;
        }
    } else if !steps.is_empty() {
        notes.push(String::from("The program ended at once, so no step was done."));
    }
    rest(Duration::from_millis(number(call.get("wait_ms")).unwrap_or(700.0).clamp(0.0, 30_000.0) as u64), watch);
    screen.look_after_windows()?;
    let shown = screen.shown()?;
    let wanted = yes(call, "picture") != Some(false);
    let mut pictures = Vec::new();
    if wanted && around.sees {
        let mut bytes = Vec::new();
        screen.picture()?.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)?;
        pictures.push(Picture {
            name: String::from("virtual-screen.png"),
            mime: String::from("image/png"),
            data: format!("data:image/png;base64,{}", util::b64(&bytes)),
            parts: Vec::new(),
        });
    } else if wanted {
        notes.push(String::from("There is no picture, because this model has no vision."));
    }
    let said = screen.said();
    let output: Vec<String> = [notes.join("\n"), said, shown].into_iter().filter(|one| !one.is_empty()).collect();
    Ok(Opening { report: tools::Report { ok, output: output.join("\n") }, pictures })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
