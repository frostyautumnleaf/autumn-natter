//! Joins the parts for the computer the program runs on: which eyes, which hands, which pictures
//! over the desktop.

use super::element::Window;
use super::hands::Pointer;
use super::ocr;
use super::rules;
use super::session::{Host, Session, Wishes};
use super::stage::{Said, Stage};
use super::watch::{Eyes, Watcher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct Wanted {
    pub pointer: Pointer,
    pub wishes: Wishes,
    /// Text recognition, when its files are there.
    pub reader: Option<Arc<ocr::Reader>>,
    /// Set by whoever wants everything to end.
    pub stop: Arc<AtomicBool>,
    /// Called when the user presses the button on the desktop that ends it.
    pub ended: Arc<dyn Fn() + Send + Sync>,
    /// Gets what the user types at the companion, and says why when it cannot be sent.
    pub said: Said,
    /// Draw the pointer, the companion and the notes over the desktop.
    pub overlay: bool,
}

#[cfg(target_os = "linux")]
fn never(_: &Window) -> bool {
    false
}

fn finish(wanted: Wanted, eyes: Box<dyn Eyes>, hands: Box<dyn super::hands::Hands>, host: Box<dyn Host>, stage: Option<Stage>, own: fn(&Window) -> bool) -> Result<Session, String> {
    let watcher = Watcher::new(eyes, wanted.reader, own);
    let mut session = Session::new(watcher, hands, host, stage, wanted.wishes, wanted.stop);
    session.wake()?;
    Ok(session)
}

pub use system::{eyes, real};
#[cfg(target_os = "linux")]
pub use system::{private, Viewer};

/// Everything the programs tell, as it comes: for looking into a program that is told wrongly.
pub fn print_elements() {
    let mut eyes = match eyes() {
        Ok(eyes) => eyes,
        Err(problem) => return println!("{problem}"),
    };
    println!("{:#?}", eyes.screens());
    let windows = eyes.windows().unwrap_or_default();
    let told = eyes.read(&windows);
    for (window, told) in windows.iter().zip(&told) {
        println!("== {:?} {} “{}” pid {} frame {:?} inside {:?}{}{} {:?}", window.kind, window.app_id, window.title, window.pid, window.frame, window.inside, if window.front { " front" } else { "" }, if window.minimized { " minimized" } else { "" }, told.silent);
        for (at, e) in told.elements.iter().enumerate() {
            println!("{at} in {:?}: {:?} “{}” = {:?} ({}) {} {:?}{}", e.parent, e.role, super::element::one_line(&e.name, 80), e.value.as_ref().map(|v| super::element::one_line(v, 60)), e.hint, e.keys, e.at, if e.states.focused { " keyboard" } else { "" });
        }
    }
}

/// A picture of every screen.
pub fn screen_pictures() -> Vec<(String, Result<image::RgbaImage, String>)> {
    let Ok(mut eyes) = eyes() else { return Vec::new() };
    let screens = eyes.screens().unwrap_or_default();
    screens.iter().map(|s| (format!("screen-{}", s.number), eyes.picture(s))).collect()
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;
    use crate::computer::access::linux::{session_address, Reader};
    use crate::computer::desk::linux::{self as desk, Source};
    use crate::computer::element::{Silent, Told};
    use crate::computer::geometry::Screen;
    use crate::computer::overlay::{wayland::Wayland, x11::X11, Overlay};
    use crate::computer::picture::linux::Camera;
    use crate::computer::room::Room;
    use crate::computer::{documents, hands};
    use image::RgbaImage;
    use std::path::PathBuf;
    use std::sync::{Mutex, Weak};
    use std::time::Duration;

    struct Sight {
        source: Source,
        display: Option<PathBuf>,
        reader: Option<Reader>,
        camera: Camera,
    }

    impl Eyes for Sight {
        fn screens(&mut self) -> Result<Vec<Screen>, String> {
            desk::screens(&self.source, self.display.as_deref())
        }
        fn windows(&mut self) -> Result<Vec<Window>, String> {
            match (desk::windows(&self.source), &self.reader) {
                (Some(windows), _) => Ok(windows),
                (None, Some(reader)) => Ok(reader.windows()),
                (None, None) => Err(String::from("This desktop does not say which windows are open.")),
            }
        }
        fn read(&mut self, windows: &[Window]) -> Vec<Told> {
            match &self.reader {
                Some(reader) => reader.read(windows),
                None => windows.iter().map(|_| Told { silent: Some(Silent::Mute), ..Told::default() }).collect(),
            }
        }
        fn picture(&mut self, screen: &Screen) -> Result<RgbaImage, String> {
            self.camera.screen(screen)
        }
        fn without_own(&self) -> bool {
            self.camera.leaves_out_own()
        }
        fn still(&self) -> Option<Duration> {
            self.reader.as_ref()?.changes.since()
        }
    }

    struct Desktop(Source);

    impl Host for Desktop {
        fn open(&mut self, name: &str) -> Result<String, String> {
            documents::start(name)
        }
        fn on_desktop(&mut self) -> Vec<String> {
            documents::on_desktop()
        }
        fn raise(&mut self, window: &Window) -> bool {
            desk::raise(&self.0, window)
        }
        fn pointer(&mut self) -> Option<(f64, f64)> {
            desk::pointer(&self.0)
        }
    }

    fn sight(source: &Source) -> Sight {
        // Without the service the pictures are still there to be read.
        let reader = session_address().and_then(|address| Reader::connect(&address, *source == Source::X11)).ok();
        Sight { camera: Camera::new(source.clone(), None), source: source.clone(), display: None, reader }
    }

    /// Only looking.
    pub fn eyes() -> Result<Box<dyn Eyes>, String> {
        Ok(Box::new(sight(&desk::source())))
    }

    /// The user's own desktop.
    pub fn real(wanted: Wanted) -> Result<Session, String> {
        crate::desktop::may_ask_again();
        let source = desk::source();
        let screens = desk::screens(&source, None)?;
        let sight = sight(&source);
        if sight.reader.is_none() && source == Source::Closed {
            return Err(String::from("This desktop tells nothing about its windows without the accessibility service (package at-spi2-core)."));
        }
        let hands = hands::linux::open(&source, None, &screens, wanted.pointer)?;
        let stage = if wanted.overlay {
            let x11 = source == Source::X11;
            // KDE and X11 can be asked where the user's pointer is.
            let silent = !matches!(source, Source::X11 | Source::Kde);
            let (stop, ended) = (wanted.stop.clone(), wanted.ended.clone());
            let stage = Stage::open(
                move || -> Result<Box<dyn Overlay>, String> {
                    if x11 {
                        return Ok(Box::new(X11::open(false)?));
                    }
                    // GNOME has no layer for others; an X11 window without a frame lies over everything there.
                    match Wayland::open(None) {
                        Ok(way) => Ok(Box::new(way)),
                        Err(problem) => X11::open(true).map(|x| Box::new(x) as Box<dyn Overlay>).map_err(|e| format!("{problem}; {e}")),
                    }
                },
                wanted.wishes.taste.clone(),
                screens,
                move || {
                    stop.store(true, Ordering::Relaxed);
                    ended();
                },
                wanted.said.clone(),
            )?;
            if silent {
                stage.watch_corners();
            }
            Some(stage)
        } else {
            None
        };
        finish(wanted, Box::new(sight), hands, Box::new(Desktop(source)), stage, rules::is_own)
    }

    struct Inside(Weak<Mutex<Room>>, Source);

    impl Host for Inside {
        fn open(&mut self, name: &str) -> Result<String, String> {
            let room = self.0.upgrade().ok_or("The private workspace is closed.")?;
            let mut room = room.lock().map_err(|_| "The private workspace is busy.")?;
            room.start(name).map(|shown| format!("Started {shown}"))
        }
        fn raise(&mut self, window: &Window) -> bool {
            desk::raise(&self.1, window)
        }
    }

    /// Pictures of a workspace for the user, taken without waiting for the model.
    pub struct Viewer {
        camera: Camera,
        screens: Vec<Screen>,
    }

    impl Viewer {
        pub fn open(room: &Arc<Mutex<Room>>) -> Result<Viewer, String> {
            let room = room.lock().map_err(|_| "The private workspace is busy.")?;
            let source = Source::Sway(room.ipc.clone());
            let screens = desk::screens(&source, Some(&room.display))?;
            Ok(Viewer { camera: Camera::new(source, Some(room.display.clone())), screens })
        }
        pub fn picture(&mut self) -> Result<RgbaImage, String> {
            self.camera.screen(self.screens.first().ok_or("The workspace has no screen.")?)
        }
    }

    /// A desktop of the chat's own that nobody sees.
    pub fn private(room: &Arc<Mutex<Room>>, wanted: Wanted) -> Result<Session, String> {
        let (source, display, bus) = {
            let room = room.lock().map_err(|_| "The private workspace is busy.")?;
            (Source::Sway(room.ipc.clone()), room.display.clone(), room.bus.clone())
        };
        let screens = desk::screens(&source, Some(&display))?;
        let reader = bus.and_then(|address| Reader::connect(&address, false).ok());
        let hands = hands::linux::open(&source, Some(&display), &screens, Pointer::Own)?;
        let sight = Sight { camera: Camera::new(source.clone(), Some(display.clone())), source: source.clone(), display: Some(display), reader };
        finish(Wanted { overlay: false, ..wanted }, Box::new(sight), hands, Box::new(Inside(Arc::downgrade(room), source)), None, never)
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod system {
    use super::*;
    #[cfg(target_os = "macos")]
    use crate::computer::{access::macos::Reader, desk::macos as desk, hands::macos as hand, overlay::macos::Desktop as Pictures, picture::macos as camera};
    #[cfg(windows)]
    use crate::computer::{access::windows::Reader, desk::windows as desk, hands::windows as hand, overlay::windows::Desktop as Pictures, picture::windows as camera};
    use crate::computer::{documents, element::Told, geometry::Screen, overlay::Overlay};
    use image::RgbaImage;

    struct Sight(Reader);

    impl Eyes for Sight {
        fn screens(&mut self) -> Result<Vec<Screen>, String> {
            desk::screens()
        }
        fn windows(&mut self) -> Result<Vec<Window>, String> {
            Ok(desk::windows())
        }
        fn read(&mut self, windows: &[Window]) -> Vec<Told> {
            self.0.read(windows)
        }
        fn picture(&mut self, screen: &Screen) -> Result<RgbaImage, String> {
            camera::screen(screen)
        }
        fn without_own(&self) -> bool {
            desk::can_leave_out()
        }
    }

    struct Desktop;

    impl Host for Desktop {
        fn open(&mut self, name: &str) -> Result<String, String> {
            documents::start(name)
        }
        fn on_desktop(&mut self) -> Vec<String> {
            documents::on_desktop()
        }
        fn raise(&mut self, window: &Window) -> bool {
            desk::raise(window)
        }
        fn pointer(&mut self) -> Option<(f64, f64)> {
            desk::pointer()
        }
    }

    /// Only looking.
    pub fn eyes() -> Result<Box<dyn Eyes>, String> {
        Ok(Box::new(Sight(Reader::open()?)))
    }

    /// The user's own desktop.
    pub fn real(wanted: Wanted) -> Result<Session, String> {
        let screens = desk::screens()?;
        let eyes = eyes()?;
        let hands = hand::open(wanted.pointer)?;
        let stage = if wanted.overlay {
            let (stop, ended) = (wanted.stop.clone(), wanted.ended.clone());
            Some(Stage::open(
                || Pictures::open().map(|d| Box::new(d) as Box<dyn Overlay>),
                wanted.wishes.taste.clone(),
                screens,
                move || {
                    stop.store(true, Ordering::Relaxed);
                    ended();
                },
                wanted.said.clone(),
            )?)
        } else {
            None
        };
        finish(wanted, eyes, hands, Box::new(Desktop), stage, rules::is_own)
    }
}
