//! Keeps the desktops that are in use: the user's own one, and a private workspace for every chat
//! that wants one. Opened at the first call, closed when nobody has used them for a while.

use super::files;
use super::hands::Pointer;
use super::machine::Wanted;
use super::session::Session;
use super::settings::Settings;
use super::stage::Said;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use super::room::{self, Room};
#[cfg(target_os = "linux")]
use std::collections::HashMap;

/// After this long without work the companion goes from the screen.
const REST: Duration = Duration::from_secs(8);
/// After this long the desktop is let go of.
const LEAVE: Duration = Duration::from_secs(15 * 60);
/// How long the first use waits for the text recognition to be fetched.
const FETCH: Duration = Duration::from_secs(25);

/// A desktop that is open. Whoever wants to use it locks the session.
#[derive(Clone)]
pub struct Held {
    pub session: Arc<Mutex<Session>>,
    pub stop: Arc<AtomicBool>,
    /// Which conversation was told what is on it, and how often that was summarised since.
    told: Arc<Mutex<(String, usize)>>,
    /// What the page was last told of it, for the times a call has the session to itself.
    seen: Arc<Mutex<Seen>>,
}

struct Real {
    held: Held,
    hand: String,
    used: Instant,
    working: bool,
    resting: bool,
}

#[cfg(target_os = "linux")]
struct Den {
    held: Held,
    room: Arc<Mutex<Room>>,
    viewer: Arc<Mutex<super::machine::Viewer>>,
    spot: super::session::Spot,
    used: Instant,
    /// Something is in it, so the user is shown it.
    shown: bool,
}

#[derive(Default)]
struct Inner {
    real: Option<Real>,
    #[cfg(target_os = "linux")]
    dens: HashMap<String, Den>,
    minded: bool,
}

#[derive(Default)]
pub struct Keeper {
    inner: Mutex<Inner>,
    /// Only one desktop is opened at a time, and `inner` stays free meanwhile.
    opening: Mutex<()>,
    count: AtomicU64,
    /// The microphone of the window is open.
    hears: AtomicBool,
    /// When a page last asked for the state of the window "Computer use"; None: it is closed.
    window: Mutex<Option<Instant>>,
    /// Takes what the user types at the companion.
    said: Mutex<Option<Said>>,
}

/// What the page shows of the user's desktop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub open: bool,
    pub working: bool,
    pub objective: String,
    pub input: String,
    pub own_pointer: bool,
    pub problem: Option<String>,
    pub windows: usize,
}

/// What a call needs to know to open a desktop.
pub struct Ask<'a> {
    pub settings: &'a Settings,
    /// The conversation, and how many summaries it has.
    pub chat: &'a str,
    pub summaries: usize,
    /// The commands of the conversation run in a sandbox.
    pub sandbox: bool,
    /// The model counts places in a picture in its pixels.
    pub pixels: bool,
    /// Tells the user what is waited for.
    pub tell: &'a dyn Fn(&str),
    /// The user wants it to end; called from the button on the desktop.
    pub ended: Arc<dyn Fn() + Send + Sync>,
    pub cancelled: &'a dyn Fn() -> bool,
}

impl Held {
    pub fn lock(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Notes down what the page shows of the session, which the caller has.
    pub fn note(&self, session: &Session) -> Seen {
        let seen = Seen {
            open: true,
            working: false,
            objective: session.objective.clone(),
            input: session.hands_name().to_string(),
            own_pointer: session.own_pointer(),
            problem: session.stage_problem(),
            windows: session.watcher.scene.count(),
        };
        self.seen.lock().unwrap_or_else(|e| e.into_inner()).clone_from(&seen);
        seen
    }

    fn seen(&self) -> Seen {
        match self.session.try_lock() {
            Ok(session) => self.note(&session),
            Err(_) => self.seen.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        }
    }
}

impl Keeper {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn reader(ask: &Ask) -> Option<Arc<super::ocr::Reader>> {
        if !ask.settings.recognition {
            return None;
        }
        let letters = &ask.settings.letters;
        if let Some(reader) = files::reader(letters) {
            return Some(reader);
        }
        // A failed download is tried again with the next message, not with every call.
        if files::state(letters) == files::State::Missing {
            files::fetch(letters, || {});
        }
        if matches!(files::state(letters), files::State::Coming(..)) {
            (ask.tell)("Getting text recognition");
        }
        files::wait(letters, FETCH, || (ask.cancelled)())
    }

    /// The session is about to be used for this conversation. True: it has to be told everything.
    fn settle(held: &Held, ask: &Ask) -> bool {
        let mut told = held.told.lock().unwrap_or_else(|e| e.into_inner());
        let now = (ask.chat.to_string(), ask.summaries);
        if *told == now {
            return false;
        }
        *told = now;
        true
    }

    fn wishes(ask: &Ask) -> super::session::Wishes {
        super::session::Wishes { pixels: ask.pixels, ..ask.settings.wishes() }
    }

    fn wanted(&self, ask: &Ask, stop: &Arc<AtomicBool>, overlay: bool) -> Wanted {
        let ended = ask.ended.clone();
        Wanted {
            pointer: Pointer::named(&ask.settings.hand),
            wishes: Self::wishes(ask),
            reader: Self::reader(ask),
            stop: stop.clone(),
            ended: Arc::new(move || ended()),
            said: self.said.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| Arc::new(|_| Err(String::from("Nobody takes messages here")))),
            overlay,
        }
    }

    /// Opens the box at the companion, as a press on it does.
    #[cfg(test)]
    pub fn type_to_it(&self) {
        let held = self.inner().real.as_ref().map(|r| r.held.clone());
        held.expect("a desktop is open").lock().open_box();
    }

    /// Who gets what the user types at the companion on the desktop.
    pub fn tells(&self, said: Said) {
        *self.said.lock().unwrap_or_else(|e| e.into_inner()) = Some(said);
    }

    /// The user's own desktop. The second value: the conversation was not told what is on it yet.
    pub fn real(self: &Arc<Self>, ask: &Ask) -> Result<(Held, bool), String> {
        let _one = self.opening.lock().unwrap_or_else(|e| e.into_inner());
        let there = {
            let mut inner = self.inner();
            // Another way to move the pointer needs another connection.
            if inner.real.as_ref().is_some_and(|r| r.hand != ask.settings.hand) {
                inner.real = None;
            }
            inner.real.as_mut().map(|real| {
                (real.used, real.resting) = (Instant::now(), false);
                real.held.clone()
            })
        };
        if let Some(held) = there {
            let reader = Self::reader(ask);
            let mut session = held.lock();
            session.wishes = Self::wishes(ask);
            session.watcher.reads_with(reader);
            let anew = Self::settle(&held, ask);
            if anew {
                session.retell();
            }
            drop(session);
            return Ok((held, anew));
        }
        let stop = Arc::new(AtomicBool::new(false));
        lists_on();
        #[cfg(not(test))]
        let made = super::machine::real(self.wanted(ask, &stop, true));
        #[cfg(test)]
        let made = if super::pretend::STAGE.load(Ordering::Relaxed) {
            super::pretend::with_stage(self.wanted(ask, &stop, false)).map(|(session, ..)| session)
        } else {
            super::pretend::session(self.wanted(ask, &stop, false)).map(|(session, _)| session)
        };
        let session = match made {
            Ok(session) => session,
            Err(why) => {
                lists_as_before();
                return Err(why);
            }
        };
        let held = Held { session: Arc::new(Mutex::new(session)), stop, told: Arc::default(), seen: Arc::default() };
        Self::settle(&held, ask);
        self.inner().real = Some(Real { held: held.clone(), hand: ask.settings.hand.clone(), used: Instant::now(), working: false, resting: false });
        self.mind();
        Ok((held, true))
    }

    /// The model begins or ends a stretch of work on the user's desktop.
    pub fn working(&self, on: bool) {
        let held = {
            let mut inner = self.inner();
            let Some(real) = inner.real.as_mut() else { return };
            (real.working, real.used, real.resting) = (on, Instant::now(), false);
            real.held.clone()
        };
        if on {
            held.stop.store(false, Ordering::SeqCst);
        }
        let mut session = held.lock();
        if on {
            session.begin();
            held.note(&session);
            return;
        }
        session.end(self.window_open());
        if self.hears.load(Ordering::Relaxed) {
            session.listen(false);
        }
    }

    /// The microphone was opened or closed, or the user begins or stops speaking. The companion says so.
    pub fn hears(&self, on: bool, speaking: bool) {
        self.hears.store(on, Ordering::Relaxed);
        let (held, working) = match self.inner().real.as_mut() {
            Some(real) if !real.resting => {
                real.used = Instant::now();
                (real.held.clone(), real.working)
            }
            _ => return,
        };
        let Ok(session) = held.session.try_lock() else { return };
        match (working, on) {
            (true, _) if !speaking => session.mood(super::stage::Mood::Working),
            (false, false) => session.idle(),
            _ => session.listen(working),
        }
    }

    /// Whether the window "Computer use" is open. A page that has gone without a word counts for a while.
    fn window_open(&self) -> bool {
        self.window.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| at.elapsed() < LEAVE)
    }

    /// The window is open, or was closed. The model's pointer stays on the screen as long as it is open.
    /// What it said last goes with it.
    pub fn window(&self, open: bool) {
        let was = self.window_open();
        *self.window.lock().unwrap_or_else(|e| e.into_inner()) = open.then(Instant::now);
        if was == open {
            return;
        }
        let held = self.inner().real.as_mut().filter(|r| !r.working).map(|r| {
            r.resting &= !open;
            r.held.clone()
        });
        let Some(held) = held else { return };
        // A call that is ending may still hold the desktop.
        std::thread::spawn(move || {
            let mut session = held.lock();
            session.show_pointer(open);
            if open {
                session.show_taste();
            } else {
                session.hush();
            }
        });
    }

    pub fn stop_real(&self) {
        if let Some(real) = &self.inner().real {
            real.held.stop.store(true, Ordering::SeqCst);
        }
    }

    /// Lets go of the user's desktop: notes, drawings and the companion go with it.
    pub fn close_real(&self) {
        let real = self.inner().real.take();
        if let Some(real) = real {
            real.held.stop.store(true, Ordering::SeqCst);
            // The last one who holds the session ends it, here as a rule.
            drop(real);
            lists_as_before();
        }
    }

    /// The user cleared what the model put on the screen.
    pub fn clear_marks(&self) {
        let held = self.inner().real.as_ref().map(|r| r.held.clone());
        if let Some(held) = held {
            held.lock().clear_marks();
        }
    }

    /// New settings of the user, in use at once.
    pub fn taste(&self, settings: &Settings) {
        let held = self.inner().real.as_ref().map(|r| (r.held.clone(), r.resting));
        // While a call runs the next one takes them.
        let Some((held, resting)) = held else { return };
        if let Ok(mut session) = held.session.try_lock() {
            session.wishes = super::session::Wishes { pixels: session.wishes.pixels, ..settings.wishes() };
            // The companion has gone, the pointer may still be there.
            if resting { let _ = session.rest(); } else { session.show_taste() }
        };
    }

    /// Another task is shown: what the last one was about is not said beside it.
    pub fn forget_objective(&self) {
        let held = self.inner().real.as_ref().map(|r| r.held.clone());
        let Some(held) = held else { return };
        held.seen.lock().unwrap_or_else(|e| e.into_inner()).objective.clear();
        if let Ok(mut session) = held.session.try_lock() {
            session.objective.clear();
            session.hush();
        };
    }

    /// What the model says on the screen now.
    #[cfg(test)]
    pub fn said(&self) -> Option<String> {
        let held = self.inner().real.as_ref().map(|r| r.held.clone())?;
        let said = held.lock().marks.notes.get("main").map(|n| n.text.clone());
        said
    }

    pub fn seen(&self) -> Seen {
        let (held, working) = match &self.inner().real {
            Some(real) => (real.held.clone(), real.working),
            None => return Seen::default(),
        };
        Seen { open: true, working, ..held.seen() }
    }

    // ---- private workspaces -----------------------------------------------------------------

    /// The workspace of a chat, opened when it has none yet.
    #[cfg(target_os = "linux")]
    pub fn private(self: &Arc<Self>, ask: &Ask) -> Result<(Held, bool), String> {
        let _one = self.opening.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(held) = self.den(ask.chat) {
            self.sandboxed(ask);
            let anew = Self::settle(&held, ask);
            let mut session = held.lock();
            session.wishes = Self::wishes(ask);
            session.watcher.reads_with(Self::reader(ask));
            if anew {
                session.retell();
            }
            drop(session);
            return Ok((held, anew));
        }
        self.make_place();
        let room = Room::open((1440, 900), || (ask.cancelled)())?;
        let room = Arc::new(Mutex::new(room));
        let stop = Arc::new(AtomicBool::new(false));
        let session = super::machine::private(&room, self.wanted(ask, &stop, false))?;
        let viewer = super::machine::Viewer::open(&room)?;
        let spot = session.spot.clone();
        let held = Held { session: Arc::new(Mutex::new(session)), stop, told: Arc::default(), seen: Arc::default() };
        Self::settle(&held, ask);
        let den = Den { held: held.clone(), room, viewer: Arc::new(Mutex::new(viewer)), spot, used: Instant::now(), shown: false };
        self.inner().dens.insert(ask.chat.to_string(), den);
        self.sandboxed(ask);
        Ok((held, true))
    }

    /// The workspace of a chat is worth a look from now on. True: it was not before.
    pub fn show_private(&self, chat: &str) -> bool {
        #[cfg(target_os = "linux")]
        if self.inner().dens.get_mut(chat).is_some_and(|den| !std::mem::replace(&mut den.shown, true)) {
            self.count.fetch_add(1, Ordering::Relaxed);
            return true;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = chat;
        false
    }

    /// Whether a window is in a workspace the user is not shown yet. Nothing when there is no
    /// such workspace.
    #[cfg(target_os = "linux")]
    pub fn window_waits(&self, chat: &str) -> Option<bool> {
        let room = self.inner().dens.get(chat).filter(|den| !den.shown)?.room.clone();
        let ipc = room.lock().ok()?.ipc.clone();
        Some(super::desk::linux::windows(&super::desk::linux::Source::Sway(ipc)).is_some_and(|all| !all.is_empty()))
    }

    #[cfg(target_os = "linux")]
    fn sandboxed(&self, ask: &Ask) {
        let room = self.inner().dens.get(ask.chat).map(|den| den.room.clone());
        if let Some(Ok(mut room)) = room.as_ref().map(|r| r.lock()) {
            room.sandboxed = ask.sandbox;
        };
    }

    /// The open workspace of a chat. One whose desktop has ended is thrown away.
    #[cfg(target_os = "linux")]
    fn den(&self, chat: &str) -> Option<Held> {
        let mut inner = self.inner();
        let den = inner.dens.get_mut(chat)?;
        den.used = Instant::now();
        let alive = den.room.lock().map_or(false, |mut room| room.alive());
        if alive {
            return Some(den.held.clone());
        }
        let gone = inner.dens.remove(chat);
        drop(inner);
        drop(gone);
        None
    }

    /// Closes the workspace that was used longest ago when there are as many as there may be.
    #[cfg(target_os = "linux")]
    fn make_place(&self) {
        let gone = {
            let mut inner = self.inner();
            let oldest = inner.dens.iter().min_by_key(|(_, d)| d.used).map(|(chat, _)| chat.clone());
            oldest.filter(|_| inner.dens.len() >= room::MOST).and_then(|chat| inner.dens.remove(&chat))
        };
        drop(gone);
    }

    /// What a command of this chat needs so that programs with a window open in its workspace.
    /// Nothing while there is no workspace.
    #[cfg(target_os = "linux")]
    pub fn for_commands(&self, chat: &str) -> Option<super::Doorway> {
        self.den(chat)?;
        let room = self.inner().dens.get(chat)?.room.clone();
        let room = room.lock().ok()?;
        Some(room.door())
    }

    /// A picture of the workspace of a chat with the model's pointer in it, for the user.
    #[cfg(target_os = "linux")]
    pub fn picture(&self, chat: &str, design: &str) -> Option<Result<image::RgbaImage, String>> {
        let (viewer, spot) = {
            let inner = self.inner();
            let den = inner.dens.get(chat)?;
            (den.viewer.clone(), den.spot.get())
        };
        let mut viewer = viewer.lock().unwrap_or_else(|e| e.into_inner());
        Some(viewer.picture().map(|mut picture| {
            super::stage::shape::onto(&mut picture, spot, design);
            picture
        }))
    }

    #[cfg(not(target_os = "linux"))]
    pub fn private(self: &Arc<Self>, _: &Ask) -> Result<(Held, bool), String> {
        Err(String::from("Private workspaces are only there on Linux."))
    }
    #[cfg(not(target_os = "linux"))]
    pub fn for_commands(&self, _: &str) -> Option<super::Doorway> {
        None
    }
    #[cfg(not(target_os = "linux"))]
    pub fn picture(&self, _: &str, _: &str) -> Option<Result<image::RgbaImage, String>> {
        None
    }

    /// The chats that have a workspace with something in it, and what the model does in each.
    pub fn rooms(&self) -> Vec<(String, String)> {
        #[cfg(target_os = "linux")]
        {
            let held: Vec<(String, Held)> = self.inner().dens.iter().filter(|(_, den)| den.shown).map(|(chat, den)| (chat.clone(), den.held.clone())).collect();
            return held.into_iter().map(|(chat, held)| (chat, held.seen().objective)).collect();
        }
        #[cfg(not(target_os = "linux"))]
        Vec::new()
    }

    /// Goes up with every workspace that is shown or closes.
    pub fn mark(&self) -> u64 {
        self.count.load(Ordering::Relaxed)
    }

    pub fn stop_private(&self, chat: &str) {
        #[cfg(target_os = "linux")]
        if let Some(den) = self.inner().dens.get(chat) {
            den.held.stop.store(true, Ordering::SeqCst);
        }
        #[cfg(not(target_os = "linux"))]
        let _ = chat;
    }

    pub fn close_private(&self, chat: &str) {
        #[cfg(target_os = "linux")]
        {
            let gone = self.inner().dens.remove(chat);
            if let Some(den) = gone {
                den.held.stop.store(true, Ordering::SeqCst);
                self.count.fetch_add(1, Ordering::Relaxed);
                // Ending the programs takes up to half a second; nobody has to wait for it.
                std::thread::spawn(move || drop(den));
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = chat;
    }

    /// The program ends.
    pub fn close(&self) {
        self.close_real();
        #[cfg(target_os = "linux")]
        {
            let gone = std::mem::take(&mut self.inner().dens);
            let ends: Vec<_> = gone.into_values().map(|den| std::thread::spawn(move || drop(den))).collect();
            for end in ends {
                let _ = end.join();
            }
        }
    }

    /// Looks after the user's desktop: the companion goes after a while, and at last everything.
    fn mind(self: &Arc<Self>) {
        if std::mem::replace(&mut self.inner().minded, true) {
            return;
        }
        let me: Weak<Keeper> = Arc::downgrade(self);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            let Some(keeper) = me.upgrade() else { return };
            let (rest, leave) = {
                let mut inner = keeper.inner();
                let Some(real) = inner.real.as_mut().filter(|r| !r.working && !keeper.hears.load(Ordering::Relaxed)) else { continue };
                let quiet = real.used.elapsed();
                // As long as the window is open the companion waits on the screen to be typed to.
                let rest = quiet >= REST && !real.resting && !keeper.window_open();
                real.resting |= rest;
                (rest.then(|| real.held.clone()), quiet >= LEAVE && !keeper.window_open())
            };
            if let Some(held) = rest {
                if !held.lock().rest() {
                    if let Some(real) = keeper.inner().real.as_mut() {
                        (real.used, real.resting) = (Instant::now(), false);
                    }
                    continue;
                }
            }
            if leave {
                keeper.close_real();
            }
        });
    }
}

// ---- the switch of the accessibility service ----------------------------------------------------

fn was_off() -> PathBuf {
    crate::config::paths().data.join("element-lists-were-off")
}

/// Programs on KDE and GNOME only tell what they show while this is on. It is put back afterwards,
/// also after a crash: see `after_a_crash`.
fn lists_on() {
    #[cfg(all(target_os = "linux", not(test)))]
    if super::access::linux::switch(true) == Ok(false) {
        let _ = std::fs::write(was_off(), "");
        // Programs join within a moment.
        std::thread::sleep(Duration::from_millis(600));
    }
}

fn lists_as_before() {
    #[cfg(target_os = "linux")]
    if was_off().exists() {
        let _ = super::access::linux::switch(false);
        let _ = std::fs::remove_file(was_off());
    }
}

/// The program ended by force while it had the service switched on.
pub fn after_a_crash() {
    if was_off().exists() {
        std::thread::spawn(lists_as_before);
    }
}
