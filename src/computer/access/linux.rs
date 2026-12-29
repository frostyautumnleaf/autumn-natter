//! The element list of Linux programs, read over AT-SPI: the way screen readers see GTK, Qt,
//! Firefox, Chromium, LibreOffice, Java and others.
//!
//! Every thing has to be asked for by a message of its own, so all questions of one level go out
//! together and the answers are waited for together: some 300 things in 50 to 150 ms. What is not
//! shown is not walked into: a hidden page, a closed menu, the rows of a table out of sight.
//!
//! On Wayland a program does not know where its window is. It tells places inside its window, and
//! the desktop tells where the window is (`desk`); both together give the place on the desktop.

use super::super::element::{Element, Kind, Role, Silent, States, Tick, Told, Window};
use super::super::geometry::Rect;
use super::{amount, readable, visible};
use futures::future::{join, join4, join_all};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::names::OwnedBusName;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Type};
use zbus::{Connection, MatchRule, MessageStream};

/// A thing on the bus: the program's name there, and the path of the thing.
type Ref = (String, OwnedObjectPath);

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
const TEXT: &str = "org.a11y.atspi.Text";
const VALUE: &str = "org.a11y.atspi.Value";
const ACTION: &str = "org.a11y.atspi.Action";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const NOTHING: &str = "/org/a11y/atspi/null";

/// More things than this in one window are not read; the rest is counted as "beyond".
const MOST: usize = 1800;
/// A list with more children than this is asked for the ones in sight only.
const MANY: i32 = 160;
const DEEPEST: usize = 64;
const ANYWHERE: Rect = Rect::new(-1e6, -1e6, 2e6, 2e6);
const PATIENCE: Duration = Duration::from_millis(2500);
const ANSWER: Duration = Duration::from_millis(1500);

/// Numbers of AT-SPI's states.
mod state {
    pub const ACTIVE: u32 = 1;
    pub const BUSY: u32 = 3;
    pub const CHECKED: u32 = 4;
    pub const COLLAPSED: u32 = 5;
    pub const DEFUNCT: u32 = 6;
    pub const EDITABLE: u32 = 7;
    pub const ENABLED: u32 = 8;
    pub const EXPANDABLE: u32 = 9;
    pub const EXPANDED: u32 = 10;
    pub const FOCUSABLE: u32 = 11;
    pub const FOCUSED: u32 = 12;
    pub const ICONIFIED: u32 = 15;
    pub const MULTI_LINE: u32 = 17;
    pub const PRESSED: u32 = 20;
    pub const SELECTED: u32 = 23;
    pub const SENSITIVE: u32 = 24;
    pub const SHOWING: u32 = 25;
    pub const VISIBLE: u32 = 30;
    pub const MANAGES: u32 = 31;
    pub const PARTLY: u32 = 32;
    pub const REQUIRED: u32 = 33;
    pub const WRONG: u32 = 36;
    pub const DEFAULT: u32 = 39;
    pub const CHECKABLE: u32 = 41;
    pub const READ_ONLY: u32 = 43;
}

#[derive(Clone, Copy, Debug, Default)]
struct Bits(u64);

impl Bits {
    fn has(self, at: u32) -> bool {
        self.0 & (1 << at) != 0
    }
}

/// What the programs reported lately: when, and which of them.
#[derive(Default)]
pub struct Changes {
    last: Mutex<HashMap<String, Instant>>,
}

impl Changes {
    fn note(&self, who: &str) {
        if let Ok(mut last) = self.last.lock() {
            last.insert(who.to_string(), Instant::now());
        }
    }
    /// How long ago the last change of any program was told.
    pub fn since(&self) -> Option<Duration> {
        self.last.lock().ok()?.values().max().map(Instant::elapsed)
    }
}

pub struct Reader {
    bus: Connection,
    pub changes: Arc<Changes>,
    /// Programs that did not answer lately, and since when: they are not waited for every time.
    deaf: Mutex<HashMap<String, Instant>>,
    pids: Mutex<HashMap<String, u32>>,
    /// What the programs are made with, and what they are called.
    kits: Mutex<HashMap<String, (String, String)>>,
    /// Programs told already that somebody wants their contents (Chromium builds its list only then).
    woken: Mutex<HashSet<String>>,
    /// Places are asked for on the screen (X11), not in the window (Wayland).
    on_screen: bool,
}

/// The address of the bus the desktop's programs report on.
pub fn session_address() -> Result<String, String> {
    if let Some(given) = std::env::var_os("AT_SPI_BUS_ADDRESS").filter(|a| !a.is_empty()) {
        return Ok(given.to_string_lossy().into_owned());
    }
    futures::executor::block_on(async {
        let session = zbus::connection::Builder::session()
            .map_err(|e| e.to_string())?
            .method_timeout(Duration::from_secs(3))
            .build()
            .await
            .map_err(|e| format!("no session bus: {e}"))?;
        let answer = session
            .call_method(Some("org.a11y.Bus"), "/org/a11y/bus", Some("org.a11y.Bus"), "GetAddress", &())
            .await
            .map_err(|e| format!("the accessibility service is missing (package at-spi2-core): {e}"))?;
        answer.body().deserialize::<String>().map_err(|e| e.to_string())
    })
}

/// The switch that tells programs somebody reads their elements. KDE keeps it off until a screen
/// reader starts. Gives back how it was.
pub fn switch(on: bool) -> Result<bool, String> {
    futures::executor::block_on(async {
        let session = Connection::session().await.map_err(|e| e.to_string())?;
        let status = zbus::Proxy::new(&session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Status").await.map_err(|e| e.to_string())?;
        let before: bool = status.get_property("IsEnabled").await.map_err(|e| e.to_string())?;
        if before != on {
            status.set_property("IsEnabled", on).await.map_err(|e| e.to_string())?;
        }
        Ok(before)
    })
}

impl Reader {
    pub fn connect(address: &str, on_screen: bool) -> Result<Reader, String> {
        let bus = futures::executor::block_on(async {
            zbus::connection::Builder::address(address)
                .map_err(|e| e.to_string())?
                .method_timeout(ANSWER)
                .build()
                .await
                .map_err(|e| format!("the accessibility bus does not answer: {e}"))
        })?;
        let changes = Arc::new(Changes::default());
        listen(&bus, &changes);
        Ok(Reader { bus, changes, deaf: Mutex::default(), pids: Mutex::default(), kits: Mutex::default(), woken: Mutex::default(), on_screen })
    }

    async fn ask<B, R>(&self, thing: &Ref, face: &str, what: &str, body: &B) -> Option<R>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
        R: serde::de::DeserializeOwned + Type,
    {
        let answer = self.bus.call_method(Some(thing.0.as_str()), &thing.1, Some(face), what, body).await.ok()?;
        answer.body().deserialize::<R>().ok()
    }

    async fn property<T: TryFrom<OwnedValue>>(&self, thing: &Ref, face: &str, name: &str) -> Option<T> {
        let value: OwnedValue = self.ask(thing, PROPERTIES, "Get", &(face, name)).await?;
        T::try_from(value).ok()
    }

    async fn children(&self, thing: &Ref) -> Vec<Ref> {
        let list: Vec<Ref> = self.ask(thing, ACCESSIBLE, "GetChildren", &()).await.unwrap_or_default();
        list.into_iter().filter(|(_, path)| path.as_str() != NOTHING).collect()
    }

    async fn states(&self, thing: &Ref) -> Bits {
        let words: Vec<u32> = self.ask(thing, ACCESSIBLE, "GetState", &()).await.unwrap_or_default();
        Bits(words.first().copied().unwrap_or(0) as u64 | (words.get(1).copied().unwrap_or(0) as u64) << 32)
    }

    async fn extents(&self, thing: &Ref, screen: bool) -> Rect {
        let kind: u32 = if screen { 0 } else { 1 };
        let ((x, y, w, h),): ((i32, i32, i32, i32),) = self.ask(thing, COMPONENT, "GetExtents", &(kind,)).await.unwrap_or_default();
        // Things without a place answer with the smallest number there is.
        if x <= i32::MIN + 1 || w < 0 || h < 0 {
            return Rect::default();
        }
        Rect::new(f64::from(x), f64::from(y), f64::from(w), f64::from(h))
    }

    async fn pid(&self, name: &str) -> u32 {
        if let Some(known) = self.pids.lock().ok().and_then(|p| p.get(name).copied()) {
            return known;
        }
        let Ok(service) = OwnedBusName::try_from(name) else { return 0 };
        let pid = match zbus::fdo::DBusProxy::new(&self.bus).await {
            Ok(proxy) => proxy.get_connection_unix_process_id(service.into_inner()).await.unwrap_or(0),
            Err(_) => 0,
        };
        if let Ok(mut pids) = self.pids.lock() {
            pids.insert(name.to_string(), pid);
        }
        pid
    }

    fn is_deaf(&self, name: &str) -> bool {
        self.deaf.lock().is_ok_and(|d| d.get(name).is_some_and(|at| at.elapsed() < Duration::from_secs(5)))
    }

    /// The top windows every program reports: (program, its process, frames).
    async fn frames(&self) -> Vec<Frame> {
        let root: Ref = (REGISTRY.to_string(), OwnedObjectPath::try_from(ROOT).expect("a fixed path"));
        let programs = self.children(&root).await;
        let one = |program: Ref| async move {
            if self.is_deaf(&program.0) {
                return Vec::new();
            }
            let asked = Instant::now();
            let (pid, tops) = join(self.pid(&program.0), self.children(&program)).await;
            if tops.is_empty() && asked.elapsed() >= ANSWER {
                if let Ok(mut deaf) = self.deaf.lock() {
                    deaf.insert(program.0.clone(), Instant::now());
                }
                return vec![Frame { thing: program, pid, name: String::new(), role: 0, states: Bits::default(), at: Rect::default(), deaf: true }];
            }
            join_all(tops.into_iter().map(|top| async move {
                let (name, role, states, at) = join4(
                    self.property::<String>(&top, ACCESSIBLE, "Name"),
                    self.ask::<_, u32>(&top, ACCESSIBLE, "GetRole", &()),
                    self.states(&top),
                    self.extents(&top, self.on_screen),
                )
                .await;
                Frame { thing: top, pid, name: name.unwrap_or_default(), role: role.unwrap_or(0), states, at, deaf: false }
            }))
            .await
        };
        join_all(programs.into_iter().map(one)).await.into_iter().flatten().collect()
    }

    /// (its toolkit with the version, its own name)
    async fn kit(&self, name: &str) -> (String, String) {
        if let Some(known) = self.kits.lock().ok().and_then(|k| k.get(name).cloned()) {
            return known;
        }
        let root: Ref = (name.to_string(), OwnedObjectPath::try_from(ROOT).expect("a fixed path"));
        let (kit, version, called, _) = join4(
            self.property::<String>(&root, "org.a11y.atspi.Application", "ToolkitName"),
            self.property::<String>(&root, "org.a11y.atspi.Application", "Version"),
            self.property::<String>(&root, ACCESSIBLE, "Name"),
            async {},
        )
        .await;
        let known = (format!("{} {}", kit.unwrap_or_default(), version.unwrap_or_default()), called.unwrap_or_default());
        if let Ok(mut kits) = self.kits.lock() {
            kits.insert(name.to_string(), known.clone());
        }
        known
    }

    /// Where GNOME draws every window, from the bottom up. No program is told, but it stands in the
    /// list of the desktop itself. Empty: an older GNOME, or another desktop.
    async fn drawn(&self, stage: &Ref) -> Vec<Drawn> {
        let named = |things: Vec<Ref>| async move {
            let names = join_all(things.iter().map(|thing| self.property::<String>(thing, ACCESSIBLE, "Name"))).await;
            things.into_iter().zip(names.into_iter().map(Option::unwrap_or_default)).collect::<Vec<_>>()
        };
        let mut group = None;
        for part in self.children(stage).await {
            group = group.or(named(self.children(&part).await).await.into_iter().find(|(_, name)| name == GROUPS[0]));
        }
        let Some((group, _)) = group else { return Vec::new() };
        let windows = named(self.children(&group).await).await.into_iter().filter(|(_, name)| name.ends_with(" window"));
        join_all(windows.map(|(window, _)| async move {
            let (states, mut level) = join(self.states(&window), self.children(&window)).await;
            let mut parts = Vec::new();
            for _ in 0..3 {
                let found = named(std::mem::take(&mut level)).await;
                for (thing, name) in found {
                    if name.ends_with(" surface") {
                        parts.push(self.extents(&thing, false).await);
                    }
                    level.extend(self.children(&thing).await);
                }
            }
            parts.retain(|part| !part.is_empty());
            Drawn { key: format!("{}{}", window.0, window.1.as_str()), shown: states.has(state::SHOWING), parts }
        }))
        .await
    }

    /// The windows as the programs themselves report them, for desktops that tell nobody. Their places
    /// come from GNOME's own list or are found in the picture. The desktop's own parts know theirs.
    pub fn windows(&self) -> Vec<Window> {
        futures::executor::block_on(async {
            let frames = self.frames().await;
            let mut out: Vec<Window> = join_all(frames.iter().filter(|f| !f.deaf && !f.is_popup() || f.role == 69).map(|frame| async move {
                let (_, called) = self.kit(&frame.thing.0).await;
                let shell = matches!(called.as_str(), "gnome-shell" | "mutter-x11-frames");
                let kind = match frame.role {
                    _ if shell => Kind::Panel,
                    16 | 9 | 19 | 22 | 36 | 2 => Kind::Dialog,
                    // A list or a menu that folded out.
                    69 if frame.name.is_empty() => Kind::Popup,
                    _ => Kind::Normal,
                };
                let size = Rect::new(0.0, 0.0, frame.at.w, frame.at.h);
                // GNOME gives its stage a size that means nothing; what lies on it has the right one.
                let whole = match self.children(&frame.thing).await.first() {
                    Some(part) if called == "gnome-shell" => self.extents(part, false).await,
                    _ => Rect::default(),
                };
                let own = if whole.is_empty() { frame.at } else { whole };
                Window {
                    key: format!("{}{}", frame.thing.0, frame.thing.1.as_str()),
                    app: called.clone(),
                    app_id: called,
                    title: frame.name.clone(),
                    pid: frame.pid,
                    frame: if shell { own } else { size },
                    inside: if shell { own } else { size },
                    kind,
                    front: frame.states.has(state::ACTIVE) && !shell,
                    minimized: !frame.states.has(state::SHOWING) || frame.states.has(state::ICONIFIED),
                    lost: !shell,
                    shadowed: Rect::default(),
                }
            }))
            .await;
            out.retain(|w| w.app != "mutter-x11-frames" && (w.kind == Kind::Panel || w.frame.area() > 400.0));
            // The one in use first; the desktop's own parts lie behind all.
            out.sort_by_key(|w| (w.kind == Kind::Panel, !w.front, w.kind != Kind::Dialog));
            let mut drawn = Vec::new();
            for window in out.iter().filter(|w| w.app == "gnome-shell") {
                if let Some(frame) = frames.iter().find(|f| f.key() == window.key) {
                    drawn.extend(self.drawn(&frame.thing).await);
                }
            }
            let popups: Vec<Rect> = frames.iter().filter(|f| f.is_popup() && f.states.has(state::SHOWING)).map(|f| f.at).collect();
            laid_out(out, &drawn, &popups)
        })
    }

    /// Read what these windows show.
    pub fn read(&self, windows: &[Window]) -> Vec<Told> {
        futures::executor::block_on(async {
            let frames = self.frames().await;
            let mut taken = HashSet::new();
            let mut pairs: Vec<(usize, Option<usize>)> = Vec::new();
            for (at, window) in windows.iter().enumerate() {
                let best = frames
                    .iter()
                    .enumerate()
                    .filter(|(n, _)| !taken.contains(n))
                    .map(|(n, frame)| (frame.fits(window), n))
                    .filter(|(marks, _)| *marks > 0)
                    .max_by_key(|(marks, n)| (*marks, std::cmp::Reverse(*n)));
                if let Some((_, n)) = best {
                    taken.insert(n);
                }
                pairs.push((at, best.map(|(_, n)| n)));
            }
            // A menu that folds out is often no window for the desktop, but the program reports it.
            let mut loose: HashMap<usize, Vec<usize>> = HashMap::new();
            for (n, frame) in frames.iter().enumerate() {
                if taken.contains(&n) || frame.deaf || !frame.states.has(state::SHOWING) || !frame.is_popup() {
                    continue;
                }
                let owner = pairs.iter().find(|(_, f)| f.is_some_and(|f| frames[f].thing.0 == frame.thing.0)).map(|(at, _)| *at);
                if let Some(owner) = owner {
                    loose.entry(owner).or_default().push(n);
                }
            }
            let mut told = join_all(pairs.into_iter().map(|(at, frame)| {
                let extra: Vec<&Frame> = loose.get(&at).map(|l| l.iter().map(|n| &frames[*n]).collect()).unwrap_or_default();
                let frame = frame.map(|n| &frames[n]);
                let window = &windows[at];
                async move {
                    match frame {
                        None => Told { silent: Some(Silent::Mute), ..Told::default() },
                        Some(frame) if frame.deaf => Told { silent: Some(Silent::NoAnswer), ..Told::default() },
                        Some(frame) => self.window(window, frame, &extra).await,
                    }
                }
            }))
            .await;
            menus_to_their_windows(windows, &mut told);
            told
        })
    }

    async fn window(&self, window: &Window, frame: &Frame, popups: &[&Frame]) -> Told {
        let until = Instant::now() + PATIENCE;
        let mut told = self.walk(window, frame, popups, until).await;
        if told.elements.len() <= 3 && self.woken.lock().is_ok_and(|mut w| w.insert(frame.thing.0.clone())) {
            // A Chromium program lists its contents only after somebody asked for more than names.
            self.wake(&frame.thing).await;
            for _ in 0..6 {
                pause(Duration::from_millis(120)).await;
                let again = self.walk(window, frame, popups, until + Duration::from_secs(1)).await;
                let grown = again.elements.len() > told.elements.len();
                told = again;
                if grown && told.elements.len() > 3 {
                    break;
                }
            }
        }
        let (kit, _) = self.kit(&frame.thing.0).await;
        // A menu whose place is known only with its shadow: the picture tells the rest.
        let rough = window.kind == Kind::Popup && window.shadowed.w > window.frame.w + 1.0 && window.key == frame.key();
        told.skewed = kit.to_lowercase().starts_with("gtk 4") || rough;
        if told.elements.is_empty() {
            told.silent = Some(if chromium(window.pid) { Silent::NeedsRestart } else { Silent::Mute });
        }
        told
    }

    async fn wake(&self, top: &Ref) {
        let mut level = vec![top.clone()];
        for _ in 0..4 {
            let next = join_all(level.iter().map(|thing| async move {
                let _: Option<HashMap<String, String>> = self.ask(thing, ACCESSIBLE, "GetAttributes", &()).await;
                let _: Option<Vec<(u32, Vec<Ref>)>> = self.ask(thing, ACCESSIBLE, "GetRelationSet", &()).await;
                self.children(thing).await
            }))
            .await;
            level = next.into_iter().flatten().take(40).collect();
        }
    }

    /// Everything in sight below a window, level by level.
    async fn walk(&self, window: &Window, frame: &Frame, popups: &[&Frame], until: Instant) -> Told {
        // How the program's own counting of places lies on the desktop.
        let shell = self.kit(&frame.thing.0).await.1 == "gnome-shell";
        let place = if shell { Place::same() } else { Place::of(window, frame, self.on_screen) };
        let mut told = Told::default();
        // GTK 3 counts what an open menu shows from the corner of the menu, and only its "screen"
        // places from the window.
        let menus = if !self.kit(&frame.thing.0).await.0.starts_with("gtk 3") {
            None
        } else if self.on_screen {
            Some(place)
        } else {
            let origin = self.extents(&frame.thing, true).await;
            Some(Place { from: (origin.x, origin.y), ..place })
        };
        // The menus that are open now: the word they hang on, and their own place in the list.
        let mut unfolded: HashMap<usize, usize> = HashMap::new();
        let mut level: Vec<Step> = self
            .children(&frame.thing)
            .await
            .into_iter()
            .map(|thing| Step { thing, parent: None, over: None, popup: false, hangs: false, in_bar: false, clip: window.inside, cut: false, screen: self.on_screen, place })
            .collect();
        for popup in popups {
            // Popups count from the window they belong to, but only in "screen" places.
            let origin = if self.on_screen { Rect::default() } else { self.extents(&frame.thing, true).await };
            let place = Place { from: (origin.x, origin.y), ..place };
            level.push(Step {
                thing: popup.thing.clone(),
                parent: None,
                over: None,
                popup: true,
                hangs: false,
                in_bar: false,
                clip: ANYWHERE,
                cut: false,
                screen: true,
                place: if self.on_screen { Place::same() } else { place },
            });
        }
        let mut seen: HashSet<Ref> = HashSet::new();
        for _ in 0..DEEPEST {
            level.retain(|step| seen.insert(step.thing.clone()));
            if level.is_empty() {
                break;
            }
            if told.elements.len() >= MOST || Instant::now() >= until {
                told.beyond += level.len();
                break;
            }
            level.truncate(MOST);
            let answers = join_all(level.iter().map(|step| self.look(step))).await;
            let mut below = Vec::new();
            for (step, answer) in level.iter().zip(answers) {
                let Some(found) = answer else { continue };
                if found.beyond {
                    told.beyond += 1;
                    if let Some(parent) = step.parent {
                        told.elements[parent].away += 1;
                    }
                    continue;
                }
                let mut element = found.element;
                if shell && GROUPS.contains(&element.name.as_str()) {
                    // The windows themselves.
                    continue;
                }
                element.parent = step.parent;
                if let Some(word) = step.parent.filter(|_| step.hangs) {
                    // GTK 3 has nothing for the menu itself, only for what is in it.
                    let menu = *unfolded.entry(word).or_insert_with(|| {
                        told.elements.push(Element { key: format!("{} open", told.elements[word].key), parent: Some(word), role: Role::Menu, popup: true, ..Element::default() });
                        told.elements.len() - 1
                    });
                    told.elements[menu].at = told.elements[menu].at.join(&element.at);
                    element.parent = Some(menu);
                }
                let index = told.elements.len();
                // Only parts that scroll cut off what lies in them; everything else may stick out.
                let clip = if element.popup {
                    if element.at.is_empty() { ANYWHERE } else { element.at }
                } else if found.cuts && !element.at.is_empty() { element.at.cut(&step.clip).unwrap_or(step.clip) } else { step.clip };
                let cut = !element.popup && (found.cuts && !element.at.is_empty() || step.cut);
                let over = matches!(element.role, Role::Choice | Role::Toggle | Role::Button | Role::MenuItem | Role::Menu | Role::TextBox).then_some(element.at).filter(|r| !r.is_empty());
                let in_bar = element.role == Role::MenuBar;
                let menu = menus.filter(|_| element.role == Role::Menu && !element.popup && !element.at.is_empty());
                told.elements.push(element);
                for child in found.children {
                    let step = Step { thing: child, parent: Some(index), over, popup: false, hangs: false, in_bar, clip, cut, screen: step.screen, place: step.place };
                    below.push(match menu {
                        Some(place) => Step { hangs: true, clip: ANYWHERE, cut: false, screen: true, place, ..step },
                        None => step,
                    });
                }
            }
            level = below;
        }
        told
    }

    /// One thing and what lies in it. None: not in sight, or gone.
    async fn look(&self, step: &Step) -> Option<Looked> {
        let thing = &step.thing;
        let ((role, states, name, count), (raw, faces)) = join(
            join4(
                self.ask::<_, u32>(thing, ACCESSIBLE, "GetRole", &()),
                self.states(thing),
                self.property::<String>(thing, ACCESSIBLE, "Name"),
                self.property::<i32>(thing, ACCESSIBLE, "ChildCount"),
            ),
            join(self.extents(thing, step.screen), self.ask::<_, Vec<String>>(thing, ACCESSIBLE, "GetInterfaces", &())),
        )
        .await;
        let number = role?;
        if states.has(state::DEFUNCT) {
            return None;
        }
        let count = count.unwrap_or(0);
        let faces = faces.unwrap_or_default();
        let has = |face: &str| faces.iter().any(|f| f == face);
        let shown = states.has(state::SHOWING);
        let at = step.place.on_desktop(&raw);
        // GTK 4 hangs a folded-out list below its button; it lies over everything.
        let popup = step.popup || step.over.is_some_and(|over| !at.is_empty() && at.share_in(&over.grow(4.0)) < 0.5 && over.share_in(&at) < 0.5 && matches!(number, 98 | 33 | 41 | 39 | 31 | 64))
            || (matches!(number, 33 | 41) && !step.in_bar && at.h > 44.0);
        let whole = at;
        let part = if step.cut { visible(&at, &step.clip, false) } else { at.cut(&step.clip).map(|_| at) };
        let inside = popup || at.is_empty() || part.is_some();
        if !shown || !inside {
            // Hidden pages and closed menus are not there for the user. What is only scrolled away is.
            let scrolled = states.has(state::VISIBLE) && !at.is_empty() && !inside;
            return scrolled.then(|| Looked { element: Element::default(), children: Vec::new(), beyond: true, cuts: false });
        }
        let at = part.filter(|_| !popup).unwrap_or(at);
        let mut role = role_of(number, states);
        let mut element = Element { key: format!("{}{}", thing.0, thing.1.as_str()), at, popup, ..Element::default() };
        element.name = name.unwrap_or_default();
        element.states = states_of(number, states);
        self.details(thing, number, &mut role, &mut element, &has, states).await;
        element.role = role;
        let children = if count == 0 || matches!(role, Role::Password) {
            Vec::new()
        } else if count > MANY || states.has(state::MANAGES) {
            self.in_sight(step, &raw, &whole).await
        } else {
            self.children(thing).await
        };
        // scroll pane, viewport, list, table, tree, pages
        let cuts = popup || matches!(number, 49 | 68 | 31 | 98 | 55 | 66 | 65 | 95 | 28);
        Some(Looked { element, children, beyond: false, cuts })
    }

    /// What is worth asking only of some things: contents, explanations, shortcuts.
    async fn details(&self, thing: &Ref, number: u32, role: &mut Role, element: &mut Element, has: &impl Fn(&str) -> bool, states: Bits) {
        let texts = has(TEXT) && *role != Role::Password;
        if role.takes_text() || *role == Role::Document {
            if texts {
                element.value = self.text(thing, 2000).await.filter(|t| !t.is_empty());
            }
            let marks: HashMap<String, String> = self.ask(thing, ACCESSIBLE, "GetAttributes", &()).await.unwrap_or_default();
            if let Some(hint) = marks.get("placeholder-text").or_else(|| marks.get("placeholder")) {
                element.hint = hint.clone();
            }
            if marks.get("text-input-type").is_some_and(|t| t == "password") {
                *role = Role::Password;
                element.value = None;
            }
        } else if element.name.is_empty() && texts && !matches!(*role, Role::Table | Role::List | Role::Tree) {
            element.name = self.text(thing, 1200).await.unwrap_or_default();
        }
        if has(VALUE) && matches!(*role, Role::Slider | Role::Progress | Role::Number) && element.value.is_none() {
            let (now, most) = join(self.property::<f64>(thing, VALUE, "CurrentValue"), self.property::<f64>(thing, VALUE, "MaximumValue")).await;
            if let Some(now) = now {
                element.value = Some(amount(*role, now, 0.0, most.unwrap_or(0.0)));
            }
        }
        if *role == Role::Choice && element.value.is_none() {
            // What is chosen: the program says it itself, or its folded list does.
            let marks: HashMap<String, String> = self.ask(thing, ACCESSIBLE, "GetAttributes", &()).await.unwrap_or_default();
            element.value = marks.get("valuetext").filter(|v| !v.trim().is_empty()).cloned();
            for at in [Some(thing.clone()), None].into_iter().filter(|_| element.value.is_none()).collect::<Vec<_>>() {
                let holder = match at {
                    Some(at) => Some(at),
                    None => self.children(thing).await.into_iter().next(),
                };
                let Some(holder) = holder else { break };
                if let Some(chosen) = self.ask::<_, Ref>(&holder, "org.a11y.atspi.Selection", "GetSelectedChild", &(0i32,)).await.filter(|(_, p)| p.as_str() != NOTHING) {
                    let name = self.property::<String>(&chosen, ACCESSIBLE, "Name").await.unwrap_or_default();
                    if !name.trim().is_empty() {
                        element.value = Some(name);
                        break;
                    }
                }
            }
        }
        if *role == Role::Heading {
            let marks: HashMap<String, String> = self.ask(thing, ACCESSIBLE, "GetAttributes", &()).await.unwrap_or_default();
            element.level = marks.get("level").and_then(|l| l.parse().ok()).unwrap_or(0);
        }
        if (role.works() || role.drawn()) && element.hint.is_empty() {
            element.hint = self.property::<String>(thing, ACCESSIBLE, "Description").await.unwrap_or_default();
            if element.name.is_empty() && element.hint.is_empty() {
                // Qt names its parts for the programmer: "MainWindow.centralWidget.previewLabel".
                let id = self.property::<String>(thing, ACCESSIBLE, "AccessibleId").await.unwrap_or_default();
                element.hint = readable(&id);
            }
        }
        if *role == Role::MenuItem && has(ACTION) {
            let keys: String = self.ask(thing, ACTION, "GetKeyBinding", &(0i32,)).await.unwrap_or_default();
            element.keys = keys.rsplit(';').next().unwrap_or("").replace('<', "").replace('>', "+").replace("Primary", "Ctrl").replace("Control", "Ctrl");
        }
        // Pages make buttons of anything that can be clicked.
        if *role == Role::Plain && has(ACTION) && states.has(state::FOCUSABLE) && !element.name.is_empty() && !matches!(number, 23 | 69 | 95) {
            // One that only takes the keyboard is a part that scrolls, with a name for its heading.
            let does = self.property::<i32>(thing, ACTION, "NActions").await.unwrap_or(1) > 0;
            *role = if does { Role::Button } else { Role::Panel };
        }
    }

    async fn text(&self, thing: &Ref, most: i32) -> Option<String> {
        let count = self.property::<i32>(thing, TEXT, "CharacterCount").await?;
        if count <= 0 {
            return Some(String::new());
        }
        self.ask::<_, String>(thing, TEXT, "GetText", &(0i32, count.min(most))).await
    }

    /// How often what a list says to be at a place really is there, when places are counted so.
    async fn asked_right(&self, step: &Step, area: &Rect, kind: u32, by: f64) -> i32 {
        let places = [(0.12, 0.2), (0.12, 0.5), (0.12, 0.8), (0.5, 0.35), (0.5, 0.65)].map(|(x, y)| (area.x + area.w * x, area.y + area.h * y));
        let right = join_all(places.iter().map(|(x, y)| async move {
            let hit: Ref = self.ask(&step.thing, COMPONENT, "GetAccessibleAtPoint", &((x * by) as i32, (y * by) as i32, kind)).await?;
            if hit.1.as_str() == NOTHING || hit == step.thing {
                return None;
            }
            let at = self.extents(&hit, step.screen).await.grow(2.0);
            Some(if *x >= at.x && *x <= at.right() && *y >= at.y && *y <= at.bottom() { 1 } else { -2 })
        }))
        .await;
        right.into_iter().flatten().sum()
    }

    /// The rows of a long list that are in sight: asked by place, so a table of a million rows
    /// costs no more than one of forty.
    async fn in_sight(&self, step: &Step, raw: &Rect, at: &Rect) -> Vec<Ref> {
        let Some(shown) = at.cut(&step.clip) else { return Vec::new() };
        let area = step.place.in_program(&shown, raw, at);
        let kind: u32 = if step.screen { 0 } else { 1 };
        // Firefox tells places in points and wants to be asked in the pixels of the screen, which are
        // finer on a sharp one.
        let mut by = 1.0;
        let mut best = self.asked_right(step, &area, kind, 1.0).await;
        if best <= 0 {
            let others = [1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0];
            for (other, right) in others.iter().zip(join_all(others.iter().map(|other| self.asked_right(step, &area, kind, *other))).await) {
                if right > best.max(0) {
                    (by, best) = (*other, right);
                }
            }
        }
        let mut found: Vec<Ref> = Vec::new();
        let mut held: HashSet<Ref> = HashSet::new();
        let (across, down) = ((area.w / 60.0).ceil().clamp(1.0, 24.0) as usize, (area.h / 12.0).ceil().clamp(1.0, 90.0) as usize);
        let places: Vec<(i32, i32)> = (0..down)
            .flat_map(|row| (0..across).map(move |column| (column, row)))
            .map(|(c, r)| {
                let x = area.x + (c as f64 + 0.5) * area.w / across as f64;
                let y = area.y + (r as f64 + 0.5) * area.h / down as f64;
                ((x * by) as i32, (y * by) as i32)
            })
            .collect();
        for part in places.chunks(256) {
            let hits = join_all(part.iter().map(|(x, y)| async move { self.ask::<_, Ref>(&step.thing, COMPONENT, "GetAccessibleAtPoint", &(*x, *y, kind)).await })).await;
            for hit in hits.into_iter().flatten() {
                if hit.1.as_str() != NOTHING && hit != step.thing && held.insert(hit.clone()) {
                    found.push(hit);
                }
            }
        }
        // Asked by place it names the innermost thing, here the link in a row and there the row itself.
        // Wanted are the rows, so the way is followed up to them.
        for _ in 0..8 {
            let above = join_all(found.iter().map(|one| self.property::<Ref>(one, ACCESSIBLE, "Parent"))).await;
            let mut rows: Vec<Ref> = Vec::with_capacity(found.len());
            let mut climbed = false;
            for (one, above) in found.iter().zip(above) {
                let row = match above {
                    Some(above) if above != step.thing && above.1.as_str() != NOTHING && above.0 == step.thing.0 => {
                        climbed = true;
                        above
                    }
                    _ => one.clone(),
                };
                if !rows.contains(&row) {
                    rows.push(row);
                }
            }
            if !climbed {
                break;
            }
            found = rows;
        }
        if found.is_empty() {
            // It cannot be asked by place: take the first ones.
            let first = join_all((0..MANY).map(|n| async move { self.ask::<_, Ref>(&step.thing, ACCESSIBLE, "GetChildAtIndex", &(n,)).await })).await;
            found = first.into_iter().flatten().filter(|(_, path)| path.as_str() != NOTHING).collect();
        }
        found
    }
}

struct Step {
    thing: Ref,
    parent: Option<usize>,
    /// The button it hangs below.
    over: Option<Rect>,
    popup: bool,
    /// It is part of an open menu that the program has no thing for.
    hangs: bool,
    /// It lies in a menu bar, where a menu is only its word.
    in_bar: bool,
    /// What is in sight of the thing around it.
    clip: Rect,
    /// That is a part that scrolls, not only the window.
    cut: bool,
    screen: bool,
    place: Place,
}

struct Looked {
    /// What lies in it is cut off at its edge.
    cuts: bool,
    element: Element,
    children: Vec<Ref>,
    beyond: bool,
}

/// How places inside a program become places on the desktop.
#[derive(Clone, Copy, Debug)]
struct Place {
    from: (f64, f64),
    to: (f64, f64),
    by: f64,
}

impl Place {
    fn same() -> Place {
        Place { from: (0.0, 0.0), to: (0.0, 0.0), by: 1.0 }
    }

    fn of(window: &Window, frame: &Frame, on_screen: bool) -> Place {
        if on_screen && window.inside.is_empty() {
            return Place::same();
        }
        // GTK draws its shadow and title bar itself: then the frame is as large as the whole window.
        // Qt under a desktop that draws title bars fills only the inside.
        let near = |a: &Rect, b: &Rect| (a.w - b.w).abs() + (a.h - b.h).abs();
        let target = [window.inside, window.frame, window.shadowed].into_iter().filter(|r| !r.is_empty()).min_by(|a, b| near(&frame.at, a).total_cmp(&near(&frame.at, b))).unwrap_or(window.inside);
        // Its own shadow makes this one larger, and so nearer to the frame than it is.
        let shaded = near(&frame.at, &target) > 4.0 && !window.lost && chromium(frame.pid);
        let target = if shaded { window.inside } else { target };
        // A program drawn larger by the desktop (old X11 programs on a sharp screen) counts smaller,
        // across as much as down. One that does not fit into its place is only cut off: Firefox in a
        // narrow tile.
        let (by, down) = if frame.at.w > 50.0 && frame.at.h > 50.0 { (target.w / frame.at.w, target.h / frame.at.h) } else { (1.0, 1.0) };
        let by = if (by - 1.0).abs() < 0.04 || (by / down - 1.0).abs() > 0.05 { 1.0 } else { by };
        let (left, top) = if by == 1.0 && shaded { shadow((frame.at.w - target.w, frame.at.h - target.h)) } else { (0.0, 0.0) };
        Place { from: (frame.at.x + left, frame.at.y + top), to: (target.x, target.y), by }
    }

    fn on_desktop(&self, raw: &Rect) -> Rect {
        if raw.is_empty() {
            return Rect::default();
        }
        Rect::new((raw.x - self.from.0) * self.by + self.to.0, (raw.y - self.from.1) * self.by + self.to.1, raw.w * self.by, raw.h * self.by)
    }

    /// The other way: a part of a thing on the desktop, in the program's own counting.
    fn in_program(&self, part: &Rect, raw: &Rect, at: &Rect) -> Rect {
        let by = if self.by == 0.0 { 1.0 } else { self.by };
        Rect::new(raw.x + (part.x - at.x) / by, raw.y + (part.y - at.y) / by, part.w / by, part.h / by)
    }
}

/// Chromium counts from the corner of the shadow it draws around its window, and not every desktop
/// says how large that is. By how much its window is larger tells: ten all around when it is
/// tiled, else more at the sides and below, and never more than ten above.
fn shadow(larger: (f64, f64)) -> (f64, f64) {
    let some = |by: f64| (4.0..=70.0).contains(&by);
    match (some(larger.0), some(larger.1)) {
        (false, false) => (0.0, 0.0),
        // Too narrow or too low for it: cut off there.
        (across, down) => (if across { larger.0 / 2.0 } else { 10.0 }, if down { (larger.1 / 2.0).min(10.0) } else { 10.0 }),
    }
}

/// What GNOME calls the parts of its stage where windows and what lies over them are drawn.
const GROUPS: [&str; 3] = ["Window group", "Top window group", "Feedback group"];

/// A window as GNOME draws it, with the parts it is made of.
struct Drawn {
    key: String,
    shown: bool,
    parts: Vec<Rect>,
}

/// Gives the windows of the programs the places where the desktop draws them, told by their sizes, and
/// their order. What no program knows of is a window that tells nothing, a game for example.
fn laid_out(mut windows: Vec<Window>, drawn: &[Drawn], popups: &[Rect]) -> Vec<Window> {
    if drawn.is_empty() {
        return windows;
    }
    let same = |a: &Rect, b: &Rect| (a.w - b.w).abs() < 2.5 && (a.h - b.h).abs() < 2.5;
    let mut ranks: Vec<Option<usize>> = vec![None; windows.len()];
    // From the top down: the window in use is the first of the list and the topmost of its size.
    let above: Vec<&Drawn> = drawn.iter().rev().collect();
    let mut left: Vec<usize> = Vec::new();
    for (rank, one) in above.iter().enumerate() {
        let part_of = |w: &Window| one.parts.iter().copied().find(|part| same(part, &w.frame));
        let fitting: Vec<usize> = (0..windows.len()).filter(|n| windows[*n].lost && ranks[*n].is_none() && part_of(&windows[*n]).is_some()).collect();
        let Some(first) = fitting.first().copied() else {
            left.push(rank);
            continue;
        };
        let place = part_of(&windows[first]).unwrap_or_default();
        // Two of one size at different places: only their words tell which is which.
        let elsewhere = above.iter().any(|other| other.parts.iter().any(|part| same(part, &place) && (part.x != place.x || part.y != place.y)));
        if fitting.len() > 1 && elsewhere && !(windows[first].front && one.shown) {
            continue;
        }
        let window = &mut windows[first];
        (window.frame, window.inside, window.lost, window.minimized) = (place, place, false, !one.shown);
        ranks[first] = Some(rank);
    }
    left.retain(|rank| {
        // A menu is told without the shadow it is drawn with.
        let Some(whole) = above[*rank].parts.iter().copied().reduce(|a, b| if b.area() > a.area() { b } else { a }) else { return true };
        let own = |w: &Window| w.lost && w.kind == Kind::Popup && (0.0..90.0).contains(&(whole.w - w.frame.w)) && (0.0..90.0).contains(&(whole.h - w.frame.h));
        let Some(found) = (0..windows.len()).find(|n| ranks[*n].is_none() && own(&windows[*n])) else { return true };
        let window = &mut windows[found];
        let place = Rect::new(whole.x + (whole.w - window.frame.w) / 2.0, whole.y + (whole.h - window.frame.h) / 2.0, window.frame.w, window.frame.h);
        (window.frame, window.inside, window.shadowed, window.lost, window.minimized) = (place, place, whole, false, !above[*rank].shown);
        ranks[found] = Some(*rank);
        false
    });
    for rank in left {
        let Some(whole) = above[rank].parts.iter().copied().reduce(|a, b| if b.area() > a.area() { b } else { a }) else { continue };
        if !above[rank].shown || whole.w < 60.0 || whole.h < 24.0 || popups.iter().any(|popup| same(popup, &whole)) {
            continue;
        }
        // Something small over the window of a program is its menu; the program may tell of it.
        let owner = (0..windows.len()).filter(|n| ranks[*n].is_some_and(|r| r > rank) && whole.cut(&windows[*n].frame).is_some()).min_by_key(|n| ranks[*n]);
        let menu = owner.filter(|_| whole.area() < 160_000.0);
        let (pid, app) = menu.map_or((0, "a program".to_string()), |n| (windows[n].pid, windows[n].app.clone()));
        windows.push(Window { key: above[rank].key.clone(), app, pid, frame: whole, inside: whole, kind: if menu.is_some() { Kind::Popup } else { Kind::Normal }, ..Window::default() });
        ranks.push(Some(rank));
    }
    let mut all: Vec<(Option<usize>, Window)> = ranks.into_iter().zip(windows).collect();
    all.sort_by_key(|(rank, w)| (w.kind == Kind::Panel, rank.is_none(), *rank));
    let mut all: Vec<Window> = all.into_iter().map(|(_, window)| window).collect();
    // An open menu has the keyboard for its window.
    if let Some(menu) = all.iter().position(|w| w.front && w.kind == Kind::Popup) {
        let pid = all[menu].pid;
        if let Some(owner) = all.iter_mut().find(|w| w.pid == pid && matches!(w.kind, Kind::Normal | Kind::Dialog)) {
            owner.front = true;
            all[menu].front = false;
        }
    }
    all
}

/// GTK 3 tells the entries of a menu as if it lay in the corner of its window. Where the desktop lists
/// the menu as a window of its own, that is where they are; and what the menu tells itself is not told
/// a second time.
fn menus_to_their_windows(windows: &[Window], told: &mut [Told]) {
    for menu in (0..windows.len()).filter(|n| windows[*n].kind == Kind::Popup && !windows[*n].lost && !windows[*n].frame.is_empty()) {
        let place = windows[menu].frame;
        let speaks = !told[menu].elements.is_empty();
        for owner in (0..windows.len()).filter(|n| *n != menu && windows[*n].pid == windows[menu].pid && windows[*n].kind != Kind::Popup) {
            let elements = &mut told[owner].elements;
            for top in (0..elements.len()).filter(|n| elements[*n].popup).collect::<Vec<_>>() {
                let mut inside = vec![false; elements.len()];
                inside[top] = true;
                // What lies in something comes after it.
                for at in top + 1..elements.len() {
                    inside[at] = elements[at].parent.is_some_and(|parent| inside[parent]);
                }
                let entries = (top + 1..elements.len()).filter(|n| inside[*n] && !elements[*n].at.is_empty()).map(|n| elements[n].at);
                let Some(area) = entries.reduce(|a, b| a.join(&b)) else { continue };
                let larger = (place.w - area.w, place.h - area.h);
                if !(-3.0..90.0).contains(&larger.0) || !(-3.0..90.0).contains(&larger.1) {
                    continue;
                }
                if speaks {
                    let keep: Vec<bool> = inside.iter().map(|inside| !inside).collect();
                    *elements = super::super::element::kept(std::mem::take(elements), &keep);
                    break;
                }
                let (x, y) = (place.x + larger.0 / 2.0 - area.x, place.y + larger.1 / 2.0 - area.y);
                if x.abs() > 3.0 || y.abs() > 3.0 {
                    for (element, _) in elements.iter_mut().zip(&inside).filter(|(element, inside)| **inside && !element.at.is_empty()) {
                        element.at = element.at.shift(x, y);
                    }
                    told[owner].skewed = true;
                }
                break;
            }
        }
    }
}

/// A top window as its program reports it.
struct Frame {
    thing: Ref,
    pid: u32,
    name: String,
    role: u32,
    states: Bits,
    at: Rect,
    deaf: bool,
}

impl Frame {
    fn key(&self) -> String {
        format!("{}{}", self.thing.0, self.thing.1.as_str())
    }

    fn is_popup(&self) -> bool {
        // popup-menu, tool-tip, window, menu, list, alert
        matches!(self.role, 41 | 64 | 69 | 33 | 31 | 98 | 2)
    }

    /// How well it fits a window of the desktop; 0: not at all.
    fn fits(&self, window: &Window) -> u32 {
        // Where the list of windows came from here.
        if window.key == self.key() {
            return 1000;
        }
        let same_program = self.pid != 0 && self.pid == window.pid;
        // The desktops of Plasma have no title for KWin; their place is in the name: "Desktop @ QRect(1920,0 …".
        let same_place = window.kind == Kind::Back && self.name.contains(&format!("QRect({:.0},{:.0} ", window.frame.x, window.frame.y));
        let same_title = same_place || !self.name.is_empty() && !window.title.is_empty() && self.name == window.title;
        if self.deaf {
            return u32::from(same_program);
        }
        if !same_program && !same_title {
            return 0;
        }
        let size = |r: &Rect| (self.at.w - r.w).abs() < 3.0 && (self.at.h - r.h).abs() < 3.0;
        let same_size = !self.at.is_empty() && (size(&window.frame) || size(&window.inside) || size(&window.shadowed));
        let popup = matches!(window.kind, Kind::Popup | Kind::Notice);
        if popup && !same_size {
            return 0;
        }
        let mut marks = 1;
        marks += if same_program { 8 } else { 0 };
        marks += if same_title { 16 } else { 0 };
        marks += if same_size { 8 } else { 0 };
        marks += if self.states.has(state::SHOWING) { 4 } else { 0 };
        marks += if window.front && self.states.has(state::ACTIVE) { 2 } else { 0 };
        // Two programs in different sandboxes can have a window of the same name: the size decides.
        if !same_program && !same_size {
            return 0;
        }
        if !popup && self.is_popup() && !same_title {
            return 0;
        }
        marks
    }
}

fn role_of(number: u32, states: Bits) -> Role {
    let editable = states.has(state::EDITABLE) && !states.has(state::READ_ONLY);
    match number {
        16 | 9 | 19 | 22 | 36 => Role::Dialog,
        2 | 102 => Role::Alert,
        101 => Role::Notice,
        23 | 69 | 28 => Role::Window,
        43 | 129 | 59 => {
            if states.has(state::CHECKABLE) {
                Role::Toggle
            } else {
                Role::Button
            }
        }
        62 => Role::Toggle,
        130 => Role::Switch,
        7 | 8 => Role::Checkbox,
        44 | 45 => Role::Radio,
        11 if editable => Role::TextBox,
        11 => Role::Choice,
        52 => Role::Number,
        51 | 15 | 114 => Role::Slider,
        42 | 103 => Role::Progress,
        40 => Role::Password,
        79 | 76 | 77 | 12 => Role::TextBox,
        60 => Role::Document,
        61 | 73 | 85 | 116 | 29 | 81 | 105 | 119 | 120 | 122 | 123 | 124 | 97 => {
            if editable {
                Role::TextBox
            } else if number == 61 && states.has(state::MULTI_LINE) {
                Role::Document
            } else if number == 85 {
                Role::Plain
            } else {
                Role::Text
            }
        }
        83 => Role::Heading,
        88 => Role::Link,
        27 | 26 | 13 => Role::Image,
        6 | 18 => Role::Canvas,
        80 | 100 => Role::Image,
        107 | 3 => Role::Video,
        34 => Role::MenuBar,
        33 | 41 => Role::Menu,
        35 => Role::MenuItem,
        38 => Role::TabList,
        37 => Role::Tab,
        31 | 98 | 121 => Role::List,
        32 => Role::Item,
        65 => Role::Tree,
        91 => Role::TreeItem,
        55 | 66 | 5 => Role::Table,
        90 => Role::Row,
        56 => Role::Cell,
        57 | 10 | 58 | 47 => Role::Header,
        63 => Role::Toolbar,
        54 => Role::StatusBar,
        64 => Role::Tooltip,
        39 | 99 | 87 | 110 | 109 => Role::Panel,
        82 | 92 | 93 | 94 | 95 | 96 => {
            if editable && number != 95 && number != 82 {
                Role::TextBox
            } else {
                Role::Document
            }
        }
        _ => Role::Plain,
    }
}

fn states_of(number: u32, s: Bits) -> States {
    let ticks = matches!(number, 7 | 8 | 44 | 45 | 62 | 130) || s.has(state::CHECKABLE);
    States {
        focused: s.has(state::FOCUSED),
        focusable: s.has(state::FOCUSABLE),
        selected: s.has(state::SELECTED),
        tick: ticks.then(|| {
            if s.has(state::PARTLY) {
                Tick::Partly
            } else if s.has(state::CHECKED) || (number == 62 && s.has(state::PRESSED)) {
                Tick::On
            } else {
                Tick::Off
            }
        }),
        open: if s.has(state::EXPANDED) {
            Some(true)
        } else if s.has(state::EXPANDABLE) || s.has(state::COLLAPSED) {
            Some(false)
        } else {
            None
        },
        disabled: !s.has(state::ENABLED) && !s.has(state::SENSITIVE),
        read_only: s.has(state::READ_ONLY),
        busy: s.has(state::BUSY),
        required: s.has(state::REQUIRED),
        wrong: s.has(state::WRONG),
        default: s.has(state::DEFAULT),
        many_lines: s.has(state::MULTI_LINE),
    }
}

/// A program with a Chromium inside: those list their elements only when the switch was on at their start.
pub fn chromium(pid: u32) -> bool {
    let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe")) else { return false };
    let name = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ["chrome", "chromium", "electron", "brave", "vivaldi", "opera", "msedge", "spotify", "discord", "slack", "code"].iter().any(|n| name.contains(n)) {
        return true;
    }
    let Some(folder) = exe.parent() else { return false };
    // One in a container has its files somewhere else.
    let inside = std::path::PathBuf::from(format!("/proc/{pid}/root{}", folder.display()));
    [folder, &inside].iter().any(|folder| folder.join("libcef.so").exists() || folder.join("chrome_100_percent.pak").exists())
}

async fn pause(time: Duration) {
    // A short rest without a timer of its own: the bus answers in the meantime.
    let (send, wait) = futures::channel::oneshot::channel::<()>();
    std::thread::spawn(move || {
        std::thread::sleep(time);
        let _ = send.send(());
    });
    let _ = wait.await;
}

/// Hear what changes. The registry passes on only what somebody asked for.
fn listen(bus: &Connection, changes: &Arc<Changes>) {
    let (bus, changes) = (bus.clone(), changes.clone());
    let _ = std::thread::Builder::new().name(String::from("elements")).spawn(move || {
        futures::executor::block_on(async move {
            for event in [
                "object:children-changed",
                "object:state-changed",
                "object:text-changed",
                "object:property-change",
                "object:selection-changed",
                "object:visible-data-changed",
                "object:active-descendant-changed",
                "window:create",
                "window:destroy",
                "window:activate",
                "document:load-complete",
            ] {
                let _ = bus.call_method(Some(REGISTRY), "/org/a11y/atspi/registry", Some(REGISTRY), "RegisterEvent", &(event,)).await;
            }
            let mut streams = Vec::new();
            for face in ["org.a11y.atspi.Event.Object", "org.a11y.atspi.Event.Window", "org.a11y.atspi.Event.Document"] {
                let rule = MatchRule::builder().msg_type(zbus::message::Type::Signal).interface(face);
                if let Ok(rule) = rule {
                    if let Ok(stream) = MessageStream::for_match_rule(rule.build(), &bus, Some(512)).await {
                        streams.push(stream);
                    }
                }
            }
            let mut all = futures::stream::select_all(streams);
            while let Some(message) = futures::StreamExt::next(&mut all).await {
                let Ok(message) = message else { continue };
                if let Some(who) = message.header().sender() {
                    changes.note(who.as_str());
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_lies_where_the_desktop_draws_it() {
        let window = |key: &str, kind: Kind, at: [f64; 4]| Window { key: key.into(), pid: 7, kind, frame: Rect::new(at[0], at[1], at[2], at[3]), ..Window::default() };
        let element = |parent: Option<usize>, role: Role, name: &str, at: [f64; 4]| Element { parent, role, name: name.into(), at: Rect::new(at[0], at[1], at[2], at[3]), popup: role == Role::Menu, ..Element::default() };
        let windows = [window("menu", Kind::Popup, [535.0, 270.0, 90.0, 72.0]), window("main", Kind::Normal, [514.0, 185.0, 572.0, 569.0])];
        let list = vec![element(None, Role::Button, "Tools", [540.0, 245.0, 54.0, 27.0]), element(Some(0), Role::Menu, "", [520.0, 190.0, 70.0, 62.0]), element(Some(1), Role::MenuItem, "Clear", [520.0, 190.0, 70.0, 31.0]), element(Some(1), Role::MenuItem, "Print", [520.0, 221.0, 70.0, 31.0]), element(None, Role::Button, "Book", [646.0, 349.0, 70.0, 34.0])];
        let mut told = [Told::default(), Told { elements: list.clone(), ..Told::default() }];
        menus_to_their_windows(&windows, &mut told);
        assert_eq!((told[1].elements[2].at, told[1].elements[4].at.x, told[1].skewed), (Rect::new(545.0, 275.0, 70.0, 31.0), 646.0, true));
        // The menu tells its entries itself: once is enough.
        let mut told = [Told { elements: vec![element(None, Role::MenuItem, "Clear", [545.0, 275.0, 70.0, 31.0])], ..Told::default() }, Told { elements: list, ..Told::default() }];
        menus_to_their_windows(&windows, &mut told);
        assert_eq!(told[1].elements.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Tools", "Book"]);
    }

    #[test]
    fn gnome_lists_where_the_windows_lie() {
        let window = |title: &str, w: f64, h: f64, front: bool| Window { key: title.into(), title: title.into(), app: title.into(), pid: 7, frame: Rect::new(0.0, 0.0, w, h), inside: Rect::new(0.0, 0.0, w, h), front, lost: true, ..Window::default() };
        let stage = Window { key: "stage".into(), kind: Kind::Panel, frame: Rect::new(0.0, 0.0, 2880.0, 1024.0), ..Window::default() };
        let drawn = |key: &str, parts: &[[f64; 4]]| Drawn { key: key.into(), shown: true, parts: parts.iter().map(|p| Rect::new(p[0], p[1], p[2], p[3])).collect() };
        // From the bottom up: a browser with its shadow, a dialog, a game that tells nothing, a menu of the browser.
        let all = [drawn("a", &[[134.0, 38.0, 1332.0, 862.0], [160.0, 61.0, 1280.0, 810.0]]), drawn("b", &[[514.0, 182.0, 572.0, 569.0]]), drawn("c", &[[1700.0, 100.0, 800.0, 600.0]]), drawn("d", &[[200.0, 300.0, 120.0, 90.0]])];
        let out = laid_out(vec![window("dialog", 572.0, 569.0, false), window("browser", 1280.0, 810.0, false), stage.clone()], &all, &[]);
        let told: Vec<(&str, Kind, f64, f64, bool)> = out.iter().map(|w| (w.key.as_str(), w.kind, w.frame.x, w.frame.y, w.lost)).collect();
        assert_eq!(told, [("d", Kind::Popup, 200.0, 300.0, false), ("c", Kind::Normal, 1700.0, 100.0, false), ("dialog", Kind::Normal, 514.0, 182.0, false), ("browser", Kind::Normal, 160.0, 61.0, false), ("stage", Kind::Panel, 0.0, 0.0, false)]);
        assert_eq!(out[0].pid, 7);
        // A menu, told without its shadow, has the keyboard for its window.
        let menu = Window { title: String::new(), kind: Kind::Popup, ..window("menu", 60.0, 90.0, true) };
        let out = laid_out(vec![menu, window("browser", 1280.0, 810.0, false)], &[drawn("a", &[[160.0, 61.0, 1280.0, 810.0]]), drawn("m", &[[500.0, 300.0, 80.0, 110.0]])], &[]);
        assert_eq!((out.len(), out[0].key.as_str(), out[0].front, out[0].frame, out[0].shadowed.w), (2, "menu", false, Rect::new(510.0, 310.0, 60.0, 90.0), 80.0));
        assert!(out[1].front);
        // Two of the same size at two places: the one in use lies on top, the other is what remains.
        let twins = [drawn("a", &[[0.0, 0.0, 500.0, 400.0]]), drawn("b", &[[600.0, 0.0, 500.0, 400.0]])];
        let out = laid_out(vec![window("used", 500.0, 400.0, true), window("other", 500.0, 400.0, false)], &twins, &[]);
        assert_eq!((out[0].key.as_str(), out[0].frame.x, out[1].frame.x, out[1].lost), ("used", 600.0, 0.0, false));
        let out = laid_out(vec![window("one", 500.0, 400.0, false), window("other", 500.0, 400.0, false)], &twins, &[]);
        assert!(out.iter().all(|w| w.lost) && out.len() == 2);
        // An older GNOME says nothing.
        assert!(laid_out(vec![window("one", 500.0, 400.0, true)], &[], &[])[0].lost);
    }

    #[test]
    fn the_shadow_of_chromium_is_told_by_its_size() {
        assert_eq!(shadow((20.0, 20.0)), (10.0, 10.0));
        assert_eq!(shadow((32.0, 42.0)), (16.0, 10.0));
        assert_eq!(shadow((93.0, 20.0)), (10.0, 10.0));
        assert_eq!(shadow((0.0, 1.0)), (0.0, 0.0));
    }

    #[test]
    fn places_in_a_program_become_places_on_the_desktop() {
        let frame = |x: f64, y: f64, w: f64, h: f64| Frame {
            thing: (String::new(), OwnedObjectPath::try_from("/a").unwrap()),
            pid: 1,
            name: String::new(),
            role: 23,
            states: Bits::default(),
            at: Rect::new(x, y, w, h),
            deaf: false,
        };
        let window = Window { frame: Rect::new(1920.0, 100.0, 800.0, 630.0), inside: Rect::new(1920.0, 130.0, 800.0, 600.0), ..Window::default() };
        // Qt fills the inside, on a second screen.
        let place = Place::of(&window, &frame(0.0, 0.0, 800.0, 600.0), false);
        assert_eq!(place.on_desktop(&Rect::new(10.0, 20.0, 30.0, 40.0)), Rect::new(1930.0, 150.0, 30.0, 40.0));
        // Firefox draws its title bar itself and counts its shadow.
        let own = Window { frame: Rect::new(-500.0, 40.0, 800.0, 600.0), inside: Rect::new(-500.0, 40.0, 800.0, 600.0), ..Window::default() };
        let place = Place::of(&own, &frame(26.0, 23.0, 800.0, 600.0), false);
        assert_eq!(place.on_desktop(&Rect::new(126.0, 123.0, 10.0, 10.0)), Rect::new(-400.0, 140.0, 10.0, 10.0));
        // An old X11 program that the desktop draws twice as large.
        let large = Window { frame: Rect::new(0.0, 0.0, 800.0, 600.0), inside: Rect::new(0.0, 0.0, 800.0, 600.0), ..Window::default() };
        let place = Place::of(&large, &frame(0.0, 0.0, 1600.0, 1200.0), true);
        assert_eq!(place.on_desktop(&Rect::new(100.0, 100.0, 20.0, 20.0)), Rect::new(50.0, 50.0, 10.0, 10.0));
        // One that is too wide for its place.
        let narrow = Window { frame: Rect::new(100.0, 0.0, 426.0, 960.0), inside: Rect::new(100.0, 0.0, 426.0, 960.0), ..Window::default() };
        assert_eq!(Place::of(&narrow, &frame(0.0, 0.0, 500.0, 960.0), false).on_desktop(&Rect::new(100.0, 100.0, 20.0, 20.0)), Rect::new(200.0, 100.0, 20.0, 20.0));
        let (raw, at) = (Rect::new(100.0, 100.0, 200.0, 200.0), Rect::new(50.0, 50.0, 100.0, 100.0));
        assert_eq!(place.in_program(&Rect::new(60.0, 60.0, 10.0, 10.0), &raw, &at), Rect::new(120.0, 120.0, 20.0, 20.0));
    }
}
