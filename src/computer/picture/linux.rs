//! Pictures of the screens on Linux.
//!
//! sway, Hyprland and their relatives hand out a screen directly (`zwlr_screencopy_manager_v1`).
//! KWin does over D-Bus for programs whose desktop file asks for it. X11 lets everybody read.
//! Every other Wayland desktop asks the user first, through the screen sharing portal.

use super::super::desk::linux::{connect, Source};
use super::super::geometry::{Rect, Screen};
use image::RgbaImage;
use std::collections::HashMap;
use std::io::Read;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use wayland_client::{
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool},
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
};

/// The way that worked; found out with the first picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Direct,
    Kwin,
    X11,
    Portal,
}

pub struct Camera {
    source: Source,
    display: Option<PathBuf>,
    way: Mutex<Option<Way>>,
    direct: Mutex<Option<Direct>>,
}

impl Camera {
    pub fn new(source: Source, display: Option<PathBuf>) -> Camera {
        Camera { source, display, way: Mutex::new(None), direct: Mutex::new(None) }
    }

    /// The model's own pointer and the companion are left out of these pictures by the desktop.
    pub fn leaves_out_own(&self) -> bool {
        self.way.lock().is_ok_and(|w| *w == Some(Way::Kwin))
    }

    /// Whether the user is asked before the first picture.
    pub fn asks(&self) -> bool {
        self.way.lock().is_ok_and(|w| *w == Some(Way::Portal))
    }

    pub fn screen(&self, screen: &Screen) -> Result<RgbaImage, String> {
        let known = self.way.lock().ok().and_then(|w| *w);
        let ways: Vec<Way> = match (known, &self.source) {
            (Some(way), _) => vec![way],
            (None, Source::X11) => vec![Way::X11],
            (None, Source::Kde) => vec![Way::Kwin, Way::Portal],
            (None, _) if self.display.is_some() => vec![Way::Direct],
            (None, _) => vec![Way::Direct, Way::Portal],
        };
        let mut reasons: Vec<String> = Vec::new();
        for way in ways {
            let taken = match way {
                Way::Direct => self.direct(screen),
                Way::Kwin => kwin(&screen.area),
                Way::X11 => crate::desktop::capture_area(&screen.area),
                Way::Portal => crate::desktop::capture_shared(screen),
            };
            match taken {
                Ok(image) => {
                    if let Ok(mut held) = self.way.lock() {
                        *held = Some(way);
                    }
                    return Ok(image);
                }
                Err(problem) => reasons.push(problem),
            }
        }
        Err(if reasons.is_empty() { String::from("no way to take a picture") } else { reasons.join("; ") })
    }

    fn direct(&self, screen: &Screen) -> Result<RgbaImage, String> {
        let mut held = self.direct.lock().map_err(|_| "the camera is busy")?;
        for again in [false, true] {
            if held.is_none() || again {
                *held = Some(Direct::open(self.display.as_deref())?);
            }
            match held.as_mut().expect("opened above").take(&screen.name) {
                Ok(image) => return Ok(image),
                // Screens come and go: ask for them once more.
                Err(problem) if again => return Err(problem),
                Err(_) => {}
            }
        }
        Err(String::from("no picture"))
    }
}

// ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct Shot {
    names: Vec<String>,
    turns: Vec<u32>,
    format: Option<(wl_shm::Format, u32, u32, u32)>,
    flipped: bool,
    done: Option<bool>,
}

struct Direct {
    _link: Connection,
    queue: EventQueue<Shot>,
    state: Shot,
    outputs: Vec<wl_output::WlOutput>,
    shm: wl_shm::WlShm,
    manager: ZwlrScreencopyManagerV1,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Shot {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
macro_rules! quiet {
    ($($t:ty),*) => { $(impl Dispatch<$t, ()> for Shot {
        fn event(_: &mut Self, _: &$t, _: <$t as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    })* };
}
quiet!(wl_shm::WlShm, wl_shm_pool::WlShmPool, wl_buffer::WlBuffer, ZwlrScreencopyManagerV1);
impl Dispatch<wl_output::WlOutput, usize> for Shot {
    fn event(state: &mut Self, _: &wl_output::WlOutput, event: wl_output::Event, at: &usize, _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_output::Event::Name { name } => state.names[*at] = name,
            wl_output::Event::Geometry { transform: WEnum::Value(t), .. } => state.turns[*at] = t as u32,
            _ => {}
        }
    }
}
impl Dispatch<ZwlrScreencopyFrameV1, ()> for Shot {
    fn event(state: &mut Self, _: &ZwlrScreencopyFrameV1, event: zwlr_screencopy_frame_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use zwlr_screencopy_frame_v1::{Event, Flags};
        match event {
            Event::Buffer { format: WEnum::Value(format), width, height, stride } => state.format = Some((format, width, height, stride)),
            Event::Flags { flags: WEnum::Value(flags) } => state.flipped = flags.contains(Flags::YInvert),
            Event::Ready { .. } => state.done = Some(true),
            Event::Failed => state.done = Some(false),
            _ => {}
        }
    }
}

impl Direct {
    fn open(display: Option<&Path>) -> Result<Direct, String> {
        let link = connect(display)?;
        let (globals, mut queue) = registry_queue_init::<Shot>(&link).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        let manager = globals.bind(&qh, 1..=3, ()).map_err(|_| "this desktop does not hand out its screens")?;
        let shm = globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?;
        let mut state = Shot::default();
        let mut outputs = Vec::new();
        for global in globals.contents().clone_list() {
            if global.interface == "wl_output" {
                state.names.push(String::new());
                state.turns.push(0);
                outputs.push(globals.registry().bind::<wl_output::WlOutput, _, _>(global.name, global.version.min(4), &qh, state.names.len() - 1));
            }
        }
        queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        Ok(Direct { _link: link, queue, state, outputs, shm, manager })
    }

    fn take(&mut self, name: &str) -> Result<RgbaImage, String> {
        let at = self.state.names.iter().position(|n| n == name).ok_or("this screen is gone")?;
        let qh = self.queue.handle();
        (self.state.format, self.state.done, self.state.flipped) = (None, None, false);
        let frame = self.manager.capture_output(0, &self.outputs[at], &qh, ());
        while self.state.format.is_none() && self.state.done.is_none() {
            self.queue.blocking_dispatch(&mut self.state).map_err(|e| e.to_string())?;
        }
        let (format, w, h, stride) = self.state.format.ok_or("the screen gave no picture")?;
        let size = (stride * h) as usize;
        let memory = Memory::new(size)?;
        let pool = self.shm.create_pool(memory.file.as_fd(), size as i32, &qh, ());
        let buffer = pool.create_buffer(0, w as i32, h as i32, stride as i32, format, &qh, ());
        frame.copy(&buffer);
        while self.state.done.is_none() {
            self.queue.blocking_dispatch(&mut self.state).map_err(|e| e.to_string())?;
        }
        let taken = self.state.done == Some(true);
        frame.destroy();
        buffer.destroy();
        pool.destroy();
        let _ = self.queue.flush();
        if !taken {
            return Err(String::from("the screen gave no picture"));
        }
        let red_first = matches!(format, wl_shm::Format::Abgr8888 | wl_shm::Format::Xbgr8888);
        if !red_first && !matches!(format, wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888) {
            return Err(format!("unknown kind of picture: {format:?}"));
        }
        let image = rgba(memory.bytes(), w, h, stride as usize, red_first)?;
        let image = if self.state.flipped { image::imageops::flip_vertical(&image) } else { image };
        Ok(turned(image, self.state.turns[at]))
    }
}

/// The picture of a turned screen comes as the screen is built; turn it the way the user sees it.
fn turned(image: RgbaImage, turn: u32) -> RgbaImage {
    use image::imageops::{flip_horizontal, rotate180, rotate270, rotate90};
    match turn {
        1 => rotate270(&image),
        2 => rotate180(&image),
        3 => rotate90(&image),
        4 => flip_horizontal(&image),
        5 => rotate270(&flip_horizontal(&image)),
        6 => rotate180(&flip_horizontal(&image)),
        7 => rotate90(&flip_horizontal(&image)),
        _ => image,
    }
}

fn rgba(bytes: &[u8], w: u32, h: u32, stride: usize, red_first: bool) -> Result<RgbaImage, String> {
    let line = w as usize * 4;
    if stride < line || bytes.len() < stride * h as usize {
        return Err(String::from("the picture is not complete"));
    }
    let mut out = Vec::with_capacity(line * h as usize);
    for row in bytes.chunks_exact(stride).take(h as usize) {
        for p in row[..line].chunks_exact(4) {
            out.extend_from_slice(&if red_first { [p[0], p[1], p[2], 255] } else { [p[2], p[1], p[0], 255] });
        }
    }
    RgbaImage::from_raw(w, h, out).ok_or_else(|| String::from("the picture is not complete"))
}

/// The text in a file the desktop handed over, such as the layout of the keyboard.
pub fn text_of(file: OwnedFd, size: usize) -> Option<String> {
    use std::io::{Read, Seek};
    let mut file = std::fs::File::from(file);
    let mut bytes = Vec::new();
    file.rewind().ok()?;
    file.take(size as u64).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Memory both this program and the desktop can write to.
pub struct Memory {
    pub file: OwnedFd,
    at: *mut libc::c_void,
    size: usize,
}

// The mapping belongs to this value alone.
unsafe impl Send for Memory {}

impl Memory {
    pub fn new(size: usize) -> Result<Memory, String> {
        unsafe {
            let file = libc::memfd_create(c"autumn-natter".as_ptr(), libc::MFD_CLOEXEC);
            if file < 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let file = OwnedFd::from_raw_fd(file);
            use std::os::fd::AsRawFd;
            if libc::ftruncate(file.as_raw_fd(), size as libc::off_t) != 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let at = libc::mmap(std::ptr::null_mut(), size, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, file.as_raw_fd(), 0);
            if at == libc::MAP_FAILED {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(Memory { file, at, size })
        }
    }
    pub fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.at.cast(), self.size) }
    }
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.at.cast(), self.size) }
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.at, self.size);
        }
    }
}

// ---------------------------------------------------------------------------------------------

/// KWin's own screenshots: no question to the user, and this program's pointer is left out. Only
/// for programs whose desktop file names the interface; others are refused.
fn kwin(area: &Rect) -> Result<RgbaImage, String> {
    use zbus::zvariant::{Fd, OwnedValue, Value};
    let (read, write) = {
        let mut ends = [0i32; 2];
        if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) }
    };
    // The pipe is smaller than the picture: read while KWin writes.
    let reading = std::thread::spawn(move || {
        let mut data = Vec::new();
        std::fs::File::from(read).read_to_end(&mut data).map(|_| data)
    });
    let answer: Result<HashMap<String, OwnedValue>, String> = futures::executor::block_on(async {
        let session = zbus::connection::Builder::session()
            .map_err(|e| e.to_string())?
            .method_timeout(std::time::Duration::from_secs(4))
            .build()
            .await
            .map_err(|e| e.to_string())?;
        // KWin 6.8 crashes, and the whole session with it, when it is asked for a picture while it
        // draws without OpenGL. Even the question how it draws does it then, so another comes first.
        let ask = async |what: &str| -> Result<zbus::zvariant::OwnedValue, String> {
            session
                .call_method(Some("org.kde.KWin"), "/Compositor", Some("org.freedesktop.DBus.Properties"), "Get", &("org.kde.kwin.Compositing", what))
                .await
                .map_err(|e| format!("KWin does not say how it draws: {e}"))?
                .body()
                .deserialize()
                .map_err(|e| e.to_string())
        };
        if !bool::try_from(ask("active").await?).unwrap_or(false) {
            return Err(String::from("KWin draws without OpenGL and can give no picture"));
        }
        let kind: String = ask("compositingType").await?.try_into().unwrap_or_default();
        if !kind.starts_with("gl") {
            return Err(format!("KWin draws without OpenGL ({kind}) and can give no picture"));
        }
        let options: HashMap<&str, Value<'_>> = [("include-cursor", Value::from(false)), ("native-resolution", Value::from(true)), ("hide-caller-windows", Value::from(true))].into();
        let body = (area.x as i32, area.y as i32, area.w as u32, area.h as u32, options, Fd::from(write.as_fd()));
        let answer = session
            .call_method(Some("org.kde.KWin"), "/org/kde/KWin/ScreenShot2", Some("org.kde.KWin.ScreenShot2"), "CaptureArea", &body)
            .await
            .map_err(|e| format!("KWin gives no picture: {e}"))?;
        answer.body().deserialize().map_err(|e| e.to_string())
    });
    drop(write);
    let data = reading.join().map_err(|_| "the picture could not be read")?.map_err(|e| e.to_string())?;
    let answer = answer?;
    let number = |name: &str| -> u32 { answer.get(name).and_then(|v| v.downcast_ref::<u32>().ok()).unwrap_or(0) };
    let (w, h, stride) = (number("width"), number("height"), number("stride"));
    // QImage's kinds 4 to 6 are blue first, 16 to 18 red first.
    rgba(&data, w, h, stride as usize, matches!(number("format"), 16..=18))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_screen_is_put_upright() {
        // Two by one pixels, red then green, on a screen turned by 90 degrees.
        let image = RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]).unwrap();
        for turn in 0..8 {
            let out = turned(image.clone(), turn);
            let expected = if matches!(turn, 1 | 3 | 5 | 7) { (1, 2) } else { (2, 1) };
            assert_eq!(out.dimensions(), expected, "{turn}");
        }
    }

    #[test]
    fn rows_with_room_at_their_end_are_read_right() {
        let bytes = [3u8, 2, 1, 0, 9, 9, 9, 9, 6, 5, 4, 0, 9, 9, 9, 9];
        let image = rgba(&bytes, 1, 2, 8, false).unwrap();
        assert_eq!(image.as_raw(), &[1, 2, 3, 255, 4, 5, 6, 255]);
        assert!(rgba(&bytes, 4, 2, 8, false).is_err());
    }
}
