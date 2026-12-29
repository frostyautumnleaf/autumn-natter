//! An invisible desktop for looking at a program for a moment: the safe copy starts the project in one
//! as it was and as it would be, and takes a picture of the window. Nobody clicks in it.

use super::desk::linux::{windows, Source};
use super::machine::Viewer;
use super::room::Room;
use super::Doorway;
use image::RgbaImage;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Showing {
    room: Arc<Mutex<Room>>,
    viewer: Viewer,
    source: Source,
}

/// What was seen of the program.
pub struct Seen {
    pub title: String,
    pub picture: RgbaImage,
}

impl Showing {
    /// None where there is no way to have one, as without sway.
    pub fn open(size: (u32, u32), stopped: impl Fn() -> bool) -> Option<Showing> {
        let room = Room::open(size, stopped).ok()?;
        let source = Source::Sway(room.ipc.clone());
        let room = Arc::new(Mutex::new(room));
        let viewer = Viewer::open(&room).ok()?;
        Some(Showing { room, viewer, source })
    }

    pub fn door(&self) -> Option<Doorway> {
        self.room.lock().ok().map(|room| room.door())
    }

    /// Waits for a window and for it to have drawn everything; until `over`, which is when nothing runs
    /// in here any more.
    pub fn wait(&mut self, over: &AtomicBool) -> Option<Seen> {
        const CALM: Duration = Duration::from_millis(1200);
        // One that moves all the time is taken as it is then.
        const RESTLESS: Duration = Duration::from_secs(8);
        let (mut since, mut calm, mut last): (Option<Instant>, Instant, Option<RgbaImage>) = (None, Instant::now(), None);
        while !over.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
            let Some(title) = windows(&self.source).and_then(|all| all.last().map(|w| w.title.clone())) else {
                (since, last) = (None, None);
                continue;
            };
            let begun = *since.get_or_insert_with(Instant::now);
            let Ok(picture) = self.viewer.picture() else { continue };
            if last.as_ref() != Some(&picture) {
                (calm, last) = (Instant::now(), Some(picture));
            }
            if begun.elapsed() > CALM && (calm.elapsed() > CALM || begun.elapsed() > RESTLESS) {
                return last.map(|picture| Seen { title, picture });
            }
        }
        None
    }
}
