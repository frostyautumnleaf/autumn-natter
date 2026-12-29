//! The pictures over a Wayland desktop that knows layer surfaces (KDE, Sway, Hyprland, COSMIC, …).
//!
//! Every screen gets one empty surface over everything; the pictures are small surfaces inside it.
//! Place and picture change in the same moment, and nothing has to be drawn a screen large.

use super::letters::{Letters, Pressed};
use super::{bgra, Overlay, Sheet, Typed};
use crate::computer::picture::linux::Memory;
use std::collections::HashMap;
use std::io::Read as _;
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_compositor::WlCompositor,
    wl_data_device::{self, WlDataDevice},
    wl_data_device_manager::WlDataDeviceManager,
    wl_data_offer::{self, WlDataOffer},
    wl_keyboard::{self, WlKeyboard},
    wl_output::{self, WlOutput},
    wl_pointer::{self, WlPointer},
    wl_region::WlRegion,
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
    wl_shm::{self, WlShm},
    wl_shm_pool::WlShmPool,
    wl_subcompositor::WlSubcompositor,
    wl_subsurface::WlSubsurface,
    wl_surface::WlSurface,
    wl_touch::{self, WlTouch},
};
use wayland_client::{delegate_noop, event_created_child, Connection, Dispatch, EventQueue, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

/// The name of the surfaces, by which rules for windows can find them.
const NAME: &str = "autumn-natter-pointer";

struct Buffer {
    memory: Memory,
    buffer: WlBuffer,
    size: (u32, u32),
    busy: Arc<AtomicBool>,
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

struct Leaf {
    screen: String,
    layer: u8,
    surface: WlSurface,
    held: By,
    view: WpViewport,
    buffers: Vec<Buffer>,
    place: (i32, i32),
    button: Option<(i32, i32, i32, i32)>,
}

/// What a picture is part of.
enum By {
    /// The empty surface over its screen.
    Ground(WlSubsurface),
    /// Nothing else: only so it can have the keyboard, and only it has it.
    Itself(ZwlrLayerSurfaceV1, (i32, i32)),
}

impl Leaf {
    fn close(&self) {
        self.view.destroy();
        match &self.held {
            By::Ground(sub) => sub.destroy(),
            By::Itself(layer, _) => layer.destroy(),
        }
        self.surface.destroy();
    }
}

struct Ground {
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    view: WpViewport,
    ready: bool,
    changed: bool,
}

#[derive(Default)]
struct State {
    outputs: Vec<(WlOutput, String)>,
    /// Grounds the desktop has given a size, by their surface, and those it took away.
    sized: Vec<(ZwlrLayerSurfaceV1, u32, u32, u32)>,
    closed: Vec<ZwlrLayerSurfaceV1>,
    hover: Option<WlSurface>,
    presses: Vec<WlSurface>,
    touches: Vec<WlSurface>,
    pointer: Option<WlPointer>,
    touch: Option<WlTouch>,
    seat: Option<WlSeat>,
    keyboard: Option<WlKeyboard>,
    letters: Option<Letters>,
    /// The box, while there is one, and whether it has the keyboard.
    own: Option<WlSurface>,
    typing: Option<WlSurface>,
    typed: Vec<Typed>,
    /// How often a key that is held comes again in a second, and after how many milliseconds.
    pace: (u32, u64),
    again: Option<(u32, Instant)>,
    /// Ctrl+V was pressed.
    paste: bool,
    copied: Option<WlDataOffer>,
    /// The kinds of text the offers have, by their numbers.
    offers: Vec<(WlDataOffer, Vec<String>)>,
    shapes: Option<WpCursorShapeManagerV1>,
    shape: Option<WpCursorShapeDeviceV1>,
}

impl State {
    fn press(&mut self, symbol: u32) {
        let Some(letters) = &mut self.letters else { return };
        match letters.typed(symbol) {
            Pressed::Key(what) => self.typed.push(what),
            Pressed::Paste => self.paste = true,
            Pressed::Nothing => {}
        }
    }
}

pub struct Wayland {
    connection: Connection,
    queue: EventQueue<State>,
    state: State,
    compositor: WlCompositor,
    subs: WlSubcompositor,
    shm: WlShm,
    viewer: WpViewporter,
    shell: ZwlrLayerShellV1,
    grounds: HashMap<String, Ground>,
    leaves: HashMap<u64, Leaf>,
    /// One see-through pixel, for the grounds.
    clear: Option<Buffer>,
    /// The pictures are away for a moment only.
    held: bool,
    copies: Option<(WlDataDeviceManager, Option<WlDataDevice>)>,
    /// Since when the box may lose the keyboard to a window the user presses on.
    loose: Option<Instant>,
    /// This desktop takes the keyboard away at once then, so the box keeps it to itself.
    strict: bool,
}

impl Wayland {
    pub fn open(display: Option<&Path>) -> Result<Wayland, String> {
        let connection = crate::computer::desk::linux::connect(display)?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection).map_err(|e| e.to_string())?;
        let hand = queue.handle();
        let no = |what: &str| format!("the desktop has no {what}");
        let shell: ZwlrLayerShellV1 = globals.bind(&hand, 1..=4, ()).map_err(|_| no("surfaces over everything"))?;
        let compositor = globals.bind(&hand, 4..=6, ()).map_err(|_| no("compositor"))?;
        let subs = globals.bind(&hand, 1..=1, ()).map_err(|_| no("subsurfaces"))?;
        let shm = globals.bind(&hand, 1..=1, ()).map_err(|_| no("shared memory"))?;
        let viewer = globals.bind(&hand, 1..=1, ()).map_err(|_| no("viewports"))?;
        let mut state = State { letters: Letters::open(), pace: (25, 500), ..State::default() };
        state.shapes = globals.bind(&hand, 1..=1, ()).ok();
        let copies = globals.bind(&hand, 1..=3, ()).ok().map(|manager| (manager, None));
        let listed = globals.contents().clone_list();
        for global in listed {
            match global.interface.as_str() {
                "wl_output" => {
                    let output: WlOutput = globals.registry().bind(global.name, global.version.min(4), &hand, ());
                    state.outputs.push((output, String::new()));
                }
                "wl_seat" => {
                    let _: WlSeat = globals.registry().bind(global.name, global.version.min(5), &hand, ());
                }
                _ => {}
            }
        }
        queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        Ok(Wayland { connection, queue, state, compositor, subs, shm, viewer, shell, grounds: HashMap::new(), leaves: HashMap::new(), clear: None, held: false, copies, loose: None, strict: false })
    }

    fn buffer(&self, size: (u32, u32)) -> Result<Buffer, String> {
        let bytes = size.0 as usize * size.1 as usize * 4;
        let memory = Memory::new(bytes)?;
        let hand = self.queue.handle();
        let pool = self.shm.create_pool(memory.file.as_fd(), bytes as i32, &hand, ());
        let busy = Arc::new(AtomicBool::new(false));
        let buffer = pool.create_buffer(0, size.0 as i32, size.1 as i32, size.0 as i32 * 4, wl_shm::Format::Argb8888, &hand, busy.clone());
        pool.destroy();
        Ok(Buffer { memory, buffer, size, busy })
    }

    fn region(&self, rect: Option<(i32, i32, i32, i32)>) -> WlRegion {
        let region = self.compositor.create_region(&self.queue.handle(), ());
        if let Some((x, y, w, h)) = rect {
            region.add(x, y, w, h);
        }
        region
    }

    /// The empty surface over a screen.
    fn ground(&mut self, screen: &str) -> Result<(), String> {
        if self.grounds.contains_key(screen) {
            return Ok(());
        }
        let output = self.state.outputs.iter().find(|(_, name)| name == screen).or(if self.state.outputs.len() == 1 { self.state.outputs.first() } else { None }).map(|(o, _)| o.clone()).ok_or_else(|| format!("the screen {screen} is gone"))?;
        let hand = self.queue.handle();
        let surface = self.compositor.create_surface(&hand, ());
        let region = self.region(None);
        surface.set_input_region(Some(&region));
        region.destroy();
        let layer = self.shell.get_layer_surface(&surface, Some(&output), Layer::Overlay, NAME.into(), &hand, ());
        layer.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
        layer.set_size(0, 0);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        let view = self.viewer.get_viewport(&surface, &hand, ());
        surface.commit();
        self.grounds.insert(screen.to_string(), Ground { surface, layer, view, ready: false, changed: false });
        for _ in 0..4 {
            self.queue.roundtrip(&mut self.state).map_err(|e| e.to_string())?;
            self.settle()?;
            if self.grounds.get(screen).is_some_and(|g| g.ready) {
                return Ok(());
            }
        }
        Err(format!("the desktop gave the pictures no place on {screen}"))
    }

    /// Answers the sizes the desktop gives.
    fn settle(&mut self) -> Result<(), String> {
        for (layer, serial, w, h) in std::mem::take(&mut self.state.sized) {
            if self.clear.is_none() {
                self.clear = Some(self.buffer((1, 1))?);
            }
            let clear = self.clear.as_ref().expect("made above");
            if self.leaves.values().any(|l| matches!(&l.held, By::Itself(own, _) if *own == layer)) {
                layer.ack_configure(serial);
                continue;
            }
            if let Some(ground) = self.grounds.values_mut().find(|g| g.layer == layer) {
                layer.ack_configure(serial);
                ground.view.set_destination(w.max(1) as i32, h.max(1) as i32);
                ground.surface.attach(Some(&clear.buffer), 0, 0);
                ground.surface.damage_buffer(0, 0, 1, 1);
                ground.surface.commit();
                (ground.ready, ground.changed) = (true, false);
            }
        }
        for layer in std::mem::take(&mut self.state.closed) {
            if self.leaves.values().any(|l| matches!(&l.held, By::Itself(own, _) if *own == layer)) {
                self.state.typed.push(Typed::Left);
            }
            let gone: Vec<String> = self.grounds.iter().filter(|(_, g)| g.layer == layer).map(|(n, _)| n.clone()).collect();
            for name in gone {
                self.close_ground(&name);
            }
        }
        Ok(())
    }

    fn close_ground(&mut self, name: &str) {
        self.leaves.retain(|_, leaf| {
            if leaf.screen == name {
                leaf.close();
            }
            leaf.screen != name
        });
        if let Some(ground) = self.grounds.remove(name) {
            ground.view.destroy();
            ground.layer.destroy();
            ground.surface.destroy();
        }
    }

    /// Whose surfaces these are.
    fn keys(&self, surfaces: &[WlSurface]) -> Vec<u64> {
        surfaces.iter().filter_map(|s| self.leaves.iter().find(|(_, l)| l.surface == *s).map(|(k, _)| *k)).collect()
    }

    /// A surface of its own, which has the keyboard as long as it is there.
    fn typing(&mut self, sheet: &Sheet, place: (i32, i32)) -> Result<Leaf, String> {
        let screen = &sheet.screen.name;
        let output = self.state.outputs.iter().find(|(_, name)| name == screen).or(self.state.outputs.first()).map(|(o, _)| o.clone()).ok_or("no screen for the box")?;
        let hand = self.queue.handle();
        let seat = self.state.seat.clone().ok_or("no keyboard")?;
        if self.state.keyboard.is_none() {
            self.state.keyboard = Some(seat.get_keyboard(&hand, ()));
        }
        if let Some((manager, device @ None)) = &mut self.copies {
            *device = Some(manager.get_data_device(&seat, &hand, ()));
        }
        let surface = self.compositor.create_surface(&hand, ());
        let layer = self.shell.get_layer_surface(&surface, Some(&output), Layer::Overlay, NAME.into(), &hand, ());
        let size = (sheet.place.w.round().max(1.0) as i32, sheet.place.h.round().max(1.0) as i32);
        layer.set_anchor(Anchor::Top | Anchor::Left);
        layer.set_size(size.0 as u32, size.1 as u32);
        layer.set_margin(place.1, 0, 0, place.0);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        let view = self.viewer.get_viewport(&surface, &hand, ());
        surface.commit();
        (self.loose, self.state.again, self.state.own) = (None, None, Some(surface.clone()));
        self.state.typed.clear();
        for _ in 0..4 {
            self.queue.roundtrip(&mut self.state).map_err(|e| e.to_string())?;
            if let Some(at) = self.state.sized.iter().position(|(l, ..)| *l == layer) {
                layer.ack_configure(self.state.sized.remove(at).1);
                return Ok(Leaf { screen: screen.clone(), layer: sheet.layer, surface, held: By::Itself(layer, size), view, buffers: Vec::new(), place, button: None });
            }
        }
        self.state.own = None;
        view.destroy();
        layer.destroy();
        surface.destroy();
        Err(format!("the desktop gave the box no place on {screen}"))
    }

    /// The box took the keyboard; from now on a press on another window may take it away again.
    /// Desktops that would take it away at once keep giving it.
    fn loosen(&mut self) {
        let Some((leaf, layer)) = self.leaves.values().find_map(|l| if let By::Itself(layer, _) = &l.held { Some((l, layer)) } else { None }) else { return };
        let has = self.state.typing.as_ref() == Some(&leaf.surface);
        if has && self.loose.is_none() && !self.strict && wayland_client::Proxy::version(&self.shell) >= 4 {
            layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
            leaf.surface.commit();
            self.loose = Some(Instant::now());
        } else if !has && self.loose.is_some_and(|since| since.elapsed() < Duration::from_millis(400)) {
            (self.strict, self.loose) = (true, None);
            self.state.typed.retain(|t| *t != Typed::Left);
            layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            leaf.surface.commit();
        }
    }

    /// What was copied last, in whatever program.
    fn copied(&mut self) -> Option<String> {
        const KINDS: [&str; 4] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "TEXT"];
        let offer = self.state.copied.clone()?;
        let has = &self.state.offers.iter().find(|(o, _)| *o == offer)?.1;
        let kind = KINDS.iter().find(|kind| has.iter().any(|h| h == *kind))?;
        let (from, to) = pipe()?;
        offer.receive((*kind).to_string(), to.as_fd());
        self.connection.flush().ok()?;
        drop(to);
        let mut file = std::fs::File::from(from);
        let (mut all, mut part, since) = (Vec::new(), [0u8; 16 * 1024], Instant::now());
        // The other program may be busy, or say nothing at all.
        while since.elapsed() < Duration::from_millis(900) && all.len() < 1_000_000 {
            let mut poll = libc::pollfd { fd: std::os::fd::AsRawFd::as_raw_fd(&file), events: libc::POLLIN, revents: 0 };
            // SAFETY: one entry, which lives as long as the call.
            if unsafe { libc::poll(&mut poll, 1, 100) } > 0 {
                match file.read(&mut part) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => all.extend_from_slice(&part[..n]),
                }
            }
        }
        Some(String::from_utf8_lossy(&all).into_owned()).filter(|t| !t.is_empty())
    }

    /// Takes in what the desktop has sent, without waiting for it.
    fn hear(&mut self) -> Result<(), String> {
        let lost = |e: String| format!("the desktop closed the connection for the pointer: {e}");
        // A desktop that is busy takes the rest a moment later.
        let later = |e: &wayland_client::backend::WaylandError| matches!(e, wayland_client::backend::WaylandError::Io(e) if e.kind() == std::io::ErrorKind::WouldBlock);
        self.connection.flush().or_else(|e| if later(&e) { Ok(()) } else { Err(lost(e.to_string())) })?;
        if let Some(reader) = self.queue.prepare_read() {
            let mut poll = libc::pollfd { fd: std::os::fd::AsRawFd::as_raw_fd(&reader.connection_fd()), events: libc::POLLIN, revents: 0 };
            if unsafe { libc::poll(&mut poll, 1, 0) } > 0 {
                reader.read().map(|_| ()).or_else(|e| if later(&e) { Ok(()) } else { Err(lost(e.to_string())) })?;
            }
        }
        self.queue.dispatch_pending(&mut self.state).map_err(|e| lost(e.to_string()))?;
        self.settle()
    }
}

impl Overlay for Wayland {
    fn show(&mut self, sheet: &Sheet) -> Result<(), String> {
        let screen = &sheet.screen.name;
        if !sheet.keys {
            self.ground(screen)?;
        }
        if self.leaves.get(&sheet.key).is_some_and(|l| l.screen != *screen) {
            self.remove(sheet.key);
        }
        let place = ((sheet.place.x - sheet.screen.area.x).round() as i32, (sheet.place.y - sheet.screen.area.y).round() as i32);
        let hand = self.queue.handle();
        let there = self.leaves.contains_key(&sheet.key);
        if !there && sheet.picture.is_none() {
            return Ok(());
        }
        if !there && sheet.keys {
            let leaf = self.typing(sheet, place)?;
            self.leaves.insert(sheet.key, leaf);
        } else if !there {
            let ground = self.grounds.get(screen).ok_or("no ground")?.surface.clone();
            let surface = self.compositor.create_surface(&hand, ());
            let sub = self.subs.get_subsurface(&surface, &ground, &hand, ());
            if let Some(over) = self.leaves.values().filter(|l| l.screen == *screen && l.layer > sheet.layer && matches!(l.held, By::Ground(_))).min_by_key(|l| l.layer) {
                sub.place_below(&over.surface);
            }
            sub.set_position(place.0, place.1);
            let view = self.viewer.get_viewport(&surface, &hand, ());
            let region = self.region(None);
            surface.set_input_region(Some(&region));
            region.destroy();
            self.leaves.insert(sheet.key, Leaf { screen: screen.clone(), layer: sheet.layer, surface, held: By::Ground(sub), view, buffers: Vec::new(), place, button: None });
        }
        let button = sheet.button.map(|r| (r.x.round() as i32, r.y.round() as i32, r.w.round() as i32, r.h.round() as i32));
        let region = (self.leaves[&sheet.key].button != button).then(|| self.region(button));
        // A buffer the desktop has done with, else a new one; a little larger, so that a pointer
        // that stretches does not need a new one every time.
        let mut new = None;
        if let Some(picture) = sheet.picture {
            let (w, h) = (picture.width(), picture.height());
            let leaf = self.leaves.get_mut(&sheet.key).expect("made above");
            leaf.buffers.retain(|b| b.busy.load(Ordering::Acquire) || (b.size.0 >= w && b.size.1 >= h && b.size.0 * b.size.1 <= (w + 128) * (h + 128) * 2));
            let free = leaf.buffers.iter().position(|b| !b.busy.load(Ordering::Acquire) && b.size.0 >= w && b.size.1 >= h);
            if free.is_none() {
                if leaf.buffers.len() >= 6 {
                    // The desktop is behind: this picture is left out, the next one comes soon.
                    return Ok(());
                }
                new = Some(self.buffer((w.next_multiple_of(64), h.next_multiple_of(64)))?);
            }
        }
        let leaf = self.leaves.get_mut(&sheet.key).expect("made above");
        if let Some(region) = region {
            leaf.button = button;
            leaf.surface.set_input_region(Some(&region));
            region.destroy();
        }
        let moved = std::mem::replace(&mut leaf.place, place) != place;
        match &mut leaf.held {
            By::Ground(sub) if moved => sub.set_position(place.0, place.1),
            By::Ground(_) => {}
            By::Itself(layer, size) => {
                let now = (sheet.place.w.round().max(1.0) as i32, sheet.place.h.round().max(1.0) as i32);
                if std::mem::replace(size, now) != now {
                    layer.set_size(now.0 as u32, now.1 as u32);
                }
                if moved {
                    layer.set_margin(place.1, 0, 0, place.0);
                }
            }
        }
        if let Some(picture) = sheet.picture {
            leaf.buffers.extend(new);
            let (w, h) = (picture.width(), picture.height());
            let Some(buffer) = leaf.buffers.iter_mut().find(|b| !b.busy.load(Ordering::Acquire) && b.size.0 >= w && b.size.1 >= h) else { return Ok(()) };
            let (from, wide) = (picture.data(), buffer.size.0 as usize * 4);
            let to = buffer.memory.bytes_mut();
            for (y, row) in from.chunks_exact(w as usize * 4).enumerate() {
                bgra(row, &mut to[y * wide..y * wide + w as usize * 4]);
            }
            buffer.busy.store(true, Ordering::Release);
            leaf.view.set_source(0.0, 0.0, f64::from(w), f64::from(h));
            leaf.view.set_destination(sheet.place.w.round().max(1.0) as i32, sheet.place.h.round().max(1.0) as i32);
            leaf.surface.attach(Some(&buffer.buffer), 0, 0);
            leaf.surface.damage_buffer(0, 0, w as i32, h as i32);
        }
        leaf.surface.commit();
        if let Some(ground) = self.grounds.get_mut(screen) {
            ground.changed = true;
        }
        Ok(())
    }

    fn hold(&mut self, on: bool) {
        self.held = on;
    }

    fn remove(&mut self, key: u64) {
        if let Some(leaf) = self.leaves.remove(&key) {
            leaf.close();
            if matches!(leaf.held, By::Itself(..)) {
                (self.state.own, self.state.typing, self.state.again, self.state.paste) = (None, None, None, false);
                self.state.typed.clear();
            }
            if let Some(ground) = self.grounds.get_mut(&leaf.screen) {
                ground.changed = true;
            }
        }
    }

    fn flush(&mut self) -> Result<(), String> {
        for ground in self.grounds.values_mut().filter(|g| g.changed) {
            ground.changed = false;
            ground.surface.commit();
        }
        // An empty surface over a screen would keep games from having it for themselves.
        let empty: Vec<String> = self.grounds.keys().filter(|n| !self.held && !self.leaves.values().any(|l| l.screen == **n)).cloned().collect();
        for name in empty {
            self.close_ground(&name);
        }
        self.hear()
    }

    fn pressed(&mut self) -> Vec<u64> {
        let _ = self.hear();
        let presses = std::mem::take(&mut self.state.presses);
        self.keys(&presses)
    }

    fn touched(&mut self) -> Vec<u64> {
        let _ = self.hear();
        let touches = std::mem::take(&mut self.state.touches);
        self.keys(&touches)
    }

    fn types(&self) -> bool {
        self.state.letters.is_some() && self.state.seat.is_some()
    }

    fn listens(&self) -> bool {
        self.state.typing.is_some()
    }

    fn typed(&mut self) -> Vec<Typed> {
        let _ = self.hear();
        self.loosen();
        while let Some((code, at)) = self.state.again.filter(|(_, at)| *at <= Instant::now()) {
            self.state.again = Some((code, at + Duration::from_millis(1000 / u64::from(self.state.pace.0.max(1)))));
            let symbol = self.state.letters.as_ref().map_or(0, |l| l.symbol(code));
            self.state.press(symbol);
        }
        if std::mem::take(&mut self.state.paste) {
            if let Some(text) = self.copied() {
                self.state.typed.push(Typed::Text(text));
            }
        }
        std::mem::take(&mut self.state.typed)
    }
}

fn pipe() -> Option<(OwnedFd, OwnedFd)> {
    let mut ends = [0; 2];
    // SAFETY: both ends are new and belong to nobody else.
    unsafe {
        (libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) == 0).then(|| (std::os::fd::FromRawFd::from_raw_fd(ends[0]), std::os::fd::FromRawFd::from_raw_fd(ends[1])))
    }
}

impl Drop for Wayland {
    fn drop(&mut self) {
        for name in self.grounds.keys().cloned().collect::<Vec<_>>() {
            self.close_ground(&name);
        }
        let _ = self.connection.flush();
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(state: &mut State, registry: &WlRegistry, event: wl_registry::Event, _: &GlobalListContents, _: &Connection, hand: &QueueHandle<State>) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            if interface == "wl_output" {
                let output: WlOutput = registry.bind(name, version.min(4), hand, ());
                state.outputs.push((output, String::new()));
            }
        }
    }
}

impl Dispatch<WlOutput, ()> for State {
    fn event(state: &mut State, output: &WlOutput, event: wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<State>) {
        if let wl_output::Event::Name { name } = event {
            // A screen that comes back is a new thing with the old name.
            state.outputs.retain(|(o, n)| o == output || *n != name);
            if let Some(one) = state.outputs.iter_mut().find(|(o, _)| o == output) {
                one.1 = name;
            }
        }
    }
}

impl Dispatch<WlBuffer, Arc<AtomicBool>> for State {
    fn event(_: &mut State, _: &WlBuffer, event: wl_buffer::Event, busy: &Arc<AtomicBool>, _: &Connection, _: &QueueHandle<State>) {
        if let wl_buffer::Event::Release = event {
            busy.store(false, Ordering::Release);
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(state: &mut State, layer: &ZwlrLayerSurfaceV1, event: zwlr_layer_surface_v1::Event, _: &(), _: &Connection, _: &QueueHandle<State>) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => state.sized.push((layer.clone(), serial, width, height)),
            zwlr_layer_surface_v1::Event::Closed => state.closed.push(layer.clone()),
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(state: &mut State, seat: &WlSeat, event: wl_seat::Event, _: &(), _: &Connection, hand: &QueueHandle<State>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(can) } = event {
            if can.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                let pointer = seat.get_pointer(hand, ());
                state.shape = state.shapes.as_ref().map(|shapes| shapes.get_pointer(&pointer, hand, ()));
                state.pointer = Some(pointer);
            }
            // The keyboard itself is only asked for when there is a box to type in.
            if can.contains(wl_seat::Capability::Keyboard) {
                state.seat = Some(seat.clone());
            }
            if can.contains(wl_seat::Capability::Touch) && state.touch.is_none() {
                state.touch = Some(seat.get_touch(hand, ()));
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn event(state: &mut State, _: &WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<State>) {
        match event {
            wl_pointer::Event::Enter { serial, surface, .. } => {
                if let Some(shape) = &state.shape {
                    shape.set_shape(serial, if state.own.as_ref() == Some(&surface) { Shape::Text } else { Shape::Pointer });
                }
                state.touches.push(surface.clone());
                state.hover = Some(surface);
            }
            wl_pointer::Event::Leave { .. } => state.hover = None,
            wl_pointer::Event::Button { state: WEnum::Value(wl_pointer::ButtonState::Pressed), .. } => state.presses.extend(state.hover.clone()),
            _ => {}
        }
    }
}

impl Dispatch<WlTouch, ()> for State {
    fn event(state: &mut State, _: &WlTouch, event: wl_touch::Event, _: &(), _: &Connection, _: &QueueHandle<State>) {
        if let wl_touch::Event::Down { surface, .. } = event {
            state.presses.push(surface);
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn event(state: &mut State, _: &WlKeyboard, event: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<State>) {
        match event {
            wl_keyboard::Event::Keymap { format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1), fd, size } => {
                let (Some(text), Some(letters)) = (crate::computer::picture::linux::text_of(fd, size as usize), &mut state.letters) else { return };
                letters.layout(&text);
            }
            // Some desktops hand it to the empty surface for a moment when the box goes.
            wl_keyboard::Event::Enter { surface, .. } if state.own.as_ref() == Some(&surface) => {
                state.typing = Some(surface);
                if let Some(letters) = &mut state.letters {
                    letters.forget();
                }
            }
            wl_keyboard::Event::Leave { surface, .. } => {
                if state.typing.as_ref() == Some(&surface) {
                    state.typed.push(Typed::Left);
                }
                (state.typing, state.again) = (None, None);
            }
            wl_keyboard::Event::Modifiers { mods_depressed, mods_latched, mods_locked, group, .. } => {
                if let Some(letters) = &mut state.letters {
                    letters.held(mods_depressed, mods_latched, mods_locked, group);
                }
            }
            wl_keyboard::Event::Key { key, state: WEnum::Value(wl_keyboard::KeyState::Pressed), .. } if state.typing.is_some() => {
                let Some((symbol, repeats)) = state.letters.as_ref().map(|l| (l.symbol(key), l.repeats(key))) else { return };
                if repeats && state.pace.0 > 0 {
                    state.again = Some((key, Instant::now() + Duration::from_millis(state.pace.1)));
                }
                state.press(symbol);
            }
            wl_keyboard::Event::Key { key, state: WEnum::Value(wl_keyboard::KeyState::Released), .. } => {
                state.again = state.again.filter(|(code, _)| *code != key);
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => state.pace = (rate.max(0) as u32, delay.max(0) as u64),
            _ => {}
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn event(state: &mut State, _: &WlDataDevice, event: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<State>) {
        match event {
            wl_data_device::Event::DataOffer { id } => state.offers.push((id, Vec::new())),
            wl_data_device::Event::Selection { id } => {
                state.offers.retain(|(offer, _)| {
                    let stays = Some(offer) == id.as_ref();
                    if !stays {
                        offer.destroy();
                    }
                    stays
                });
                state.copied = id;
            }
            _ => {}
        }
    }

    event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

impl Dispatch<WlDataOffer, ()> for State {
    fn event(state: &mut State, offer: &WlDataOffer, event: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<State>) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            if let Some((_, kinds)) = state.offers.iter_mut().find(|(o, _)| o == offer) {
                kinds.push(mime_type);
            }
        }
    }
}

delegate_noop!(State: ignore WlDataDeviceManager);
delegate_noop!(State: ignore WpCursorShapeManagerV1);
delegate_noop!(State: ignore WpCursorShapeDeviceV1);
delegate_noop!(State: ignore WlCompositor);
delegate_noop!(State: ignore WlSubcompositor);
delegate_noop!(State: ignore WlSubsurface);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: ignore WlRegion);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlShmPool);
delegate_noop!(State: ignore WpViewporter);
delegate_noop!(State: ignore WpViewport);
delegate_noop!(State: ignore ZwlrLayerShellV1);
