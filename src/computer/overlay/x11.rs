//! The pictures over an X11 desktop, and over GNOME, where only windows of X11 programs may lie
//! over everything. Every picture is a small window the window manager does not touch.

use super::letters::{Letters, Pressed};
use super::{bgra, Overlay, Sheet, Typed};
use crate::computer::geometry::{Rect, Screen};
use std::collections::HashMap;
use x11rb::connection::{Connection, RequestConnection as _};
use x11rb::properties::{WmHints, WmSizeHints, WmSizeHintsSpecification};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

type Error = Box<dyn std::error::Error>;

struct Leaf {
    window: xproto::Window,
    layer: u8,
    at: (i32, i32, u32, u32),
    button: Option<(i32, i32, i32, i32)>,
}

pub struct X11 {
    connection: RustConnection,
    root: xproto::Window,
    visual: xproto::Visualid,
    colors: xproto::Colormap,
    /// Something puts half-transparent windows together; else the windows are cut to their shape.
    glass: bool,
    /// The desktop's screens and where X11 has them.
    outputs: Vec<(String, Rect)>,
    leaves: HashMap<u64, Leaf>,
    pressed: Vec<u64>,
    touched: Vec<u64>,
    title: xproto::Atom,
    /// Inside a Wayland desktop only a window like any other gets the keyboard.
    inside: bool,
    letters: Option<Letters>,
    /// The first key, how many symbols each has, and all of them; None: read them anew.
    keys: Option<(u8, usize, Vec<u32>)>,
    typed: Vec<Typed>,
    /// The window of the box, whether it has the keyboard, and who had it before.
    typing: Option<(xproto::Window, bool, xproto::Window)>,
    /// When the user last pressed on one of the pictures.
    when: xproto::Timestamp,
}

impl X11 {
    /// `inside`: this X11 only lives inside a Wayland desktop.
    pub fn open(inside: bool) -> Result<X11, String> {
        Self::start(inside).map_err(|e| format!("the pictures over the desktop need an X11 display: {e}"))
    }

    fn start(inside: bool) -> Result<X11, Error> {
        let (connection, number) = x11rb::connect(None)?;
        let screen = &connection.setup().roots[number];
        let root = screen.root;
        let visual = screen
            .allowed_depths
            .iter()
            .filter(|d| d.depth == 32)
            .flat_map(|d| &d.visuals)
            .find(|v| v.class == xproto::VisualClass::TRUE_COLOR && v.red_mask == 0xFF_0000 && v.blue_mask == 0xFF)
            .ok_or("it cannot show see-through windows")?
            .visual_id;
        let colors = connection.generate_id()?;
        connection.create_colormap(xproto::ColormapAlloc::NONE, colors, root, visual)?.check()?;
        let manager = connection.intern_atom(false, format!("_NET_WM_CM_S{number}").as_bytes())?.reply()?.atom;
        let glass = inside || connection.get_selection_owner(manager)?.reply()?.owner != x11rb::NONE;
        let title = connection.intern_atom(false, b"_NET_WM_NAME")?.reply()?.atom;
        let mut new = X11 { connection, root, visual, colors, glass, outputs: Vec::new(), leaves: HashMap::new(), pressed: Vec::new(), touched: Vec::new(), title, inside, letters: Letters::open(), keys: None, typed: Vec::new(), typing: None, when: x11rb::CURRENT_TIME };
        new.outputs = new.outputs()?;
        Ok(new)
    }

    fn outputs(&self) -> Result<Vec<(String, Rect)>, Error> {
        let monitors = self.connection.randr_get_monitors(self.root, true)?.reply()?.monitors;
        let mut out = Vec::new();
        for m in monitors {
            let name = self.connection.get_atom_name(m.name)?.reply()?.name;
            out.push((String::from_utf8_lossy(&name).into_owned(), Rect::new(f64::from(m.x), f64::from(m.y), f64::from(m.width), f64::from(m.height))));
        }
        Ok(out)
    }

    /// Where X11 has a screen of the desktop.
    fn output(&self, screen: &Screen) -> Rect {
        self.outputs
            .iter()
            .find(|(name, _)| *name == screen.name)
            .or_else(|| self.outputs.iter().find(|(_, r)| (r.x - screen.area.x).abs() < 2.0 && (r.y - screen.area.y).abs() < 2.0))
            .map_or(screen.area, |(_, r)| *r)
    }

    fn put(&mut self, sheet: &Sheet) -> Result<(), Error> {
        let (output, scale) = (self.output(sheet.screen), self.scale(sheet.screen));
        let x = (output.x + (sheet.place.x - sheet.screen.area.x) * scale).round() as i32;
        let y = (output.y + (sheet.place.y - sheet.screen.area.y) * scale).round() as i32;
        let known = self.leaves.get(&sheet.key).map(|l| l.at);
        let Some((w, h)) = sheet.picture.map(|p| (p.width(), p.height())).or(known.map(|k| (k.2, k.3))) else { return Ok(()) };
        let c = &self.connection;
        if known.is_none() {
            let window = c.generate_id()?;
            let mut events = xproto::EventMask::BUTTON_PRESS | xproto::EventMask::ENTER_WINDOW;
            if sheet.keys {
                events |= xproto::EventMask::KEY_PRESS | xproto::EventMask::FOCUS_CHANGE;
            }
            let look = xproto::CreateWindowAux::new().override_redirect(u32::from(!(sheet.keys && self.inside))).border_pixel(0).background_pixel(0).colormap(self.colors).event_mask(events);
            c.create_window(32, window, self.root, x as i16, y as i16, w as u16, h as u16, 0, xproto::WindowClass::INPUT_OUTPUT, self.visual, &look)?;
            c.change_property8(xproto::PropMode::REPLACE, window, self.title, xproto::AtomEnum::STRING, crate::computer::desk::OVERLAY.as_bytes())?;
            c.shape_rectangles(shape::SO::SET, shape::SK::INPUT, xproto::ClipOrdering::UNSORTED, window, 0, 0, &[])?;
            if sheet.keys && self.inside {
                self.like_any_other(window, (x, y), (w, h))?;
            }
            self.leaves.insert(sheet.key, Leaf { window, layer: sheet.layer, at: (x, y, w, h), button: None });
        }
        let window = self.leaves[&sheet.key].window;
        if let Some(picture) = sheet.picture {
            let mut bytes = vec![0; picture.data().len()];
            bgra(picture.data(), &mut bytes);
            let (drawn, gc) = (c.generate_id()?, c.generate_id()?);
            c.create_pixmap(32, drawn, window, w as u16, h as u16)?;
            c.create_gc(gc, drawn, &xproto::CreateGCAux::new())?;
            // A request may not be longer than the server allows: in stripes.
            let stripe = ((c.maximum_request_bytes().min(4_000_000) - 64) / (w as usize * 4)).max(1);
            for (n, part) in bytes.chunks(stripe * w as usize * 4).enumerate() {
                c.put_image(xproto::ImageFormat::Z_PIXMAP, drawn, gc, w as u16, (part.len() / (w as usize * 4)) as u16, 0, (n * stripe) as i16, 0, 32, part)?;
            }
            // As the ground of the window it is there again by itself after something lay over it.
            c.change_window_attributes(window, &xproto::ChangeWindowAttributesAux::new().background_pixmap(drawn))?;
            c.free_gc(gc)?;
            c.free_pixmap(drawn)?;
            if !self.glass {
                c.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, xproto::ClipOrdering::UNSORTED, window, 0, 0, &solid(picture.data(), w))?;
            }
        }
        if known.is_none_or(|k| k != (x, y, w, h)) {
            c.configure_window(window, &xproto::ConfigureWindowAux::new().x(x).y(y).width(w).height(h))?;
        }
        if sheet.picture.is_some() {
            c.clear_area(false, window, 0, 0, 0, 0)?;
        }
        if known.is_none() && sheet.keys && self.inside {
            c.map_window(window)?;
        } else if known.is_none() {
            let above = self.leaves.values().filter(|l| l.window != window && l.layer > sheet.layer).min_by_key(|l| l.layer);
            let order = match above {
                Some(over) => xproto::ConfigureWindowAux::new().sibling(over.window).stack_mode(xproto::StackMode::BELOW),
                None => xproto::ConfigureWindowAux::new().stack_mode(xproto::StackMode::ABOVE),
            };
            c.configure_window(window, &order)?;
            c.map_window(window)?;
        }
        let button = sheet.button.map(|r| ((r.x * scale) as i32, (r.y * scale) as i32, (r.w * scale) as i32, (r.h * scale) as i32));
        let leaf = self.leaves.get_mut(&sheet.key).expect("made above");
        leaf.at = (x, y, w, h);
        if leaf.button != button {
            leaf.button = button;
            let rects: Vec<xproto::Rectangle> = button.iter().map(|b| xproto::Rectangle { x: b.0 as i16, y: b.1 as i16, width: b.2 as u16, height: b.3 as u16 }).collect();
            c.shape_rectangles(shape::SO::SET, shape::SK::INPUT, xproto::ClipOrdering::UNSORTED, window, 0, 0, &rects)?;
        }
        if known.is_none() && sheet.keys {
            self.take_keyboard(window)?;
        }
        Ok(())
    }

    fn atom(&self, name: &str) -> Result<xproto::Atom, Error> {
        Ok(self.connection.intern_atom(false, name.as_bytes())?.reply()?.atom)
    }

    /// A window the desktop looks after, without a frame and over the others.
    fn like_any_other(&self, window: xproto::Window, at: (i32, i32), size: (u32, u32)) -> Result<(), Error> {
        let c = &self.connection;
        let user = WmSizeHintsSpecification::UserSpecified;
        WmSizeHints { position: Some((user, at.0, at.1)), size: Some((user, size.0 as i32, size.1 as i32)), ..WmSizeHints::default() }.set_normal_hints(c, window)?;
        WmHints { input: Some(true), ..WmHints::default() }.set(c, window)?;
        let bare = self.atom("_MOTIF_WM_HINTS")?;
        c.change_property32(xproto::PropMode::REPLACE, window, bare, bare, &[2, 0, 0, 0, 0])?;
        let kind = self.atom("_NET_WM_WINDOW_TYPE_UTILITY")?;
        c.change_property32(xproto::PropMode::REPLACE, window, self.atom("_NET_WM_WINDOW_TYPE")?, xproto::AtomEnum::ATOM, &[kind])?;
        let state = [self.atom("_NET_WM_STATE_ABOVE")?, self.atom("_NET_WM_STATE_SKIP_TASKBAR")?, self.atom("_NET_WM_STATE_SKIP_PAGER")?];
        c.change_property32(xproto::PropMode::REPLACE, window, self.atom("_NET_WM_STATE")?, xproto::AtomEnum::ATOM, &state)?;
        if self.when != x11rb::CURRENT_TIME {
            c.change_property32(xproto::PropMode::REPLACE, window, self.atom("_NET_WM_USER_TIME")?, xproto::AtomEnum::CARDINAL, &[self.when])?;
        }
        Ok(())
    }

    fn take_keyboard(&mut self, window: xproto::Window) -> Result<(), Error> {
        let c = &self.connection;
        let before = c.get_input_focus()?.reply()?.focus;
        if self.inside {
            let kind = self.atom("_NET_ACTIVE_WINDOW")?;
            let ask = xproto::ClientMessageEvent::new(32, window, kind, [2, self.when, 0, 0, 0]);
            c.send_event(false, self.root, xproto::EventMask::SUBSTRUCTURE_NOTIFY | xproto::EventMask::SUBSTRUCTURE_REDIRECT, ask)?;
        } else {
            c.set_input_focus(xproto::InputFocus::PARENT, window, x11rb::CURRENT_TIME)?;
        }
        self.typing = Some((window, false, before));
        Ok(())
    }

    /// The symbol of a key. X11 tells with every key which others are held, and which layout is on.
    fn symbol(&mut self, code: u8, state: u16) -> Option<u32> {
        if self.keys.is_none() {
            let c = &self.connection;
            let (first, last) = (c.setup().min_keycode, c.setup().max_keycode);
            let told = c.get_keyboard_mapping(first, last - first + 1).ok()?.reply().ok()?;
            self.keys = Some((first, usize::from(told.keysyms_per_keycode).max(1), told.keysyms));
        }
        let (first, width, all) = self.keys.as_ref()?;
        let row = all.chunks(*width).nth(usize::from(code.checked_sub(*first)?))?;
        symbol_of(row, state)
    }

    fn key(&mut self, code: u8, state: u16) {
        let Some(symbol) = self.symbol(code, state) else { return };
        let Some(letters) = &mut self.letters else { return };
        match letters.typed_with(symbol, u32::from(state & 0xff)) {
            Pressed::Key(what) => self.typed.push(what),
            Pressed::Nothing => {}
            Pressed::Paste => {
                let _ = self.ask_for_copied();
            }
        }
    }

    fn ask_for_copied(&self) -> Result<(), Error> {
        let Some((window, ..)) = self.typing else { return Ok(()) };
        let place = self.atom("AUTUMN_NATTER_PASTE")?;
        self.connection.convert_selection(window, self.atom("CLIPBOARD")?, self.atom("UTF8_STRING")?, place, x11rb::CURRENT_TIME)?;
        Ok(self.connection.flush()?)
    }

    fn copied(&self, window: xproto::Window, place: xproto::Atom) -> Result<String, Error> {
        let told = self.connection.get_property(true, window, place, xproto::AtomEnum::ANY, 0, 100_000)?.reply()?;
        // A very long one would come in parts, and in another form.
        Ok(if told.format == 8 { String::from_utf8_lossy(&told.value).into_owned() } else { String::new() })
    }
}

/// The symbol of a key out of all it has: two of the first layout, two of the second, then those
/// with AltGr in the same order.
fn symbol_of(row: &[u32], state: u16) -> Option<u32> {
    let get = |n: usize| row.get(n).copied().filter(|s| *s != 0);
    let (shift, caps, num, third) = (state & 1 != 0, state & 2 != 0, state & 0x10 != 0, state & 0x80 != 0);
    let second = usize::from(state >> 13 & 3 == 1 && (get(2).is_some() || get(3).is_some())) * 2;
    let from = if third && (get(4 + second).is_some() || get(5 + second).is_some()) { 4 + second } else { second };
    let low = get(from).or(get(from + 1))?;
    let high = get(from + 1).unwrap_or(low);
    // The number pad gives digits while its lock is on.
    if (0xff80..=0xffbd).contains(&high) && high != low {
        return Some(if num != shift { high } else { low });
    }
    let letters = |s: u32| char::from_u32(if s >= 0x0100_0000 { s & 0x00ff_ffff } else { s });
    let pair = matches!(low, 0x5a1..=0x7f9) && high != low || letters(low).zip(letters(high)).is_some_and(|(a, b)| a != b && a.is_alphabetic() && a.to_uppercase().eq([b]));
    Some(if shift != (caps && pair) { high } else { low })
}

/// The parts of a picture that are more than half there, as rows.
fn solid(rgba: &[u8], wide: u32) -> Vec<xproto::Rectangle> {
    let mut out = Vec::new();
    for (y, row) in rgba.chunks_exact(wide as usize * 4).enumerate() {
        let mut from = None;
        for x in 0..=wide as usize {
            let there = row.get(x * 4 + 3).is_some_and(|a| *a > 127);
            match (there, from) {
                (true, None) => from = Some(x),
                (false, Some(start)) => {
                    out.push(xproto::Rectangle { x: start as i16, y: y as i16, width: (x - start) as u16, height: 1 });
                    from = None;
                }
                _ => {}
            }
        }
    }
    out
}

impl Overlay for X11 {
    fn scale(&self, screen: &Screen) -> f64 {
        let output = self.output(screen);
        if screen.area.w > 0.0 { output.w / screen.area.w } else { screen.scale }
    }

    fn show(&mut self, sheet: &Sheet) -> Result<(), String> {
        self.put(sheet).map_err(|e| format!("a picture over the desktop could not be shown: {e}"))
    }

    fn remove(&mut self, key: u64) {
        if let Some(leaf) = self.leaves.remove(&key) {
            if let Some((_, has, before)) = self.typing.take_if(|(window, ..)| *window == leaf.window) {
                if has && !self.inside && before > 1 {
                    let _ = self.connection.set_input_focus(xproto::InputFocus::PARENT, before, x11rb::CURRENT_TIME);
                }
                self.typed.clear();
            }
            let _ = self.connection.destroy_window(leaf.window);
        }
    }

    fn flush(&mut self) -> Result<(), String> {
        self.connection.flush().map_err(|e| e.to_string())?;
        while let Some(event) = self.connection.poll_for_event().map_err(|e| e.to_string())? {
            let key = |window: xproto::Window| self.leaves.iter().find(|(_, l)| l.window == window).map(|(k, _)| *k);
            match event {
                Event::ButtonPress(press) => {
                    self.when = press.time;
                    self.pressed.extend(key(press.event));
                }
                Event::KeyPress(press) => self.key(press.detail, u16::from(press.state)),
                Event::MappingNotify(_) => self.keys = None,
                Event::FocusIn(news) | Event::FocusOut(news) if ![xproto::NotifyDetail::INFERIOR, xproto::NotifyDetail::POINTER].contains(&news.detail) && ![xproto::NotifyMode::GRAB, xproto::NotifyMode::UNGRAB].contains(&news.mode) => {
                    let has = news.response_type & 0x7f == xproto::FOCUS_IN_EVENT;
                    if let Some(typing) = self.typing.as_mut().filter(|t| t.0 == news.event) {
                        if typing.1 && !has {
                            self.typed.push(Typed::Left);
                        }
                        typing.1 = has;
                    }
                }
                Event::SelectionNotify(news) if news.property != x11rb::NONE => {
                    if let Some(text) = self.copied(news.requestor, news.property).ok().filter(|t| !t.is_empty()) {
                        self.typed.push(Typed::Text(text));
                    }
                }
                Event::EnterNotify(enter) => self.touched.extend(key(enter.event)),
                _ => {}
            }
        }
        Ok(())
    }

    fn pressed(&mut self) -> Vec<u64> {
        let _ = self.flush();
        std::mem::take(&mut self.pressed)
    }

    fn touched(&mut self) -> Vec<u64> {
        let _ = self.flush();
        std::mem::take(&mut self.touched)
    }

    fn types(&self) -> bool {
        self.letters.is_some()
    }

    fn listens(&self) -> bool {
        self.typing.is_some_and(|t| t.1)
    }

    fn typed(&mut self) -> Vec<Typed> {
        let _ = self.flush();
        std::mem::take(&mut self.typed)
    }
}

impl Drop for X11 {
    fn drop(&mut self) {
        for key in self.leaves.keys().copied().collect::<Vec<_>>() {
            self.remove(key);
        }
        let _ = self.connection.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_gives_what_is_held_with_it() {
        // q Q @ of a German layout, with a Russian one behind it; a key of the number pad; ß ? \.
        let q = [0x71, 0x51, 0x6ca, 0x6ea, 0x40, 0x7d9];
        let of = |state: u16| symbol_of(&q, state);
        assert_eq!((of(0), of(1), of(2), of(3), of(0x80)), (Some(0x71), Some(0x51), Some(0x51), Some(0x71), Some(0x40)));
        assert_eq!((of(1 << 13), of(1 << 13 | 1), of(1 << 13 | 2)), (Some(0x6ca), Some(0x6ea), Some(0x6ea)));
        let seven = [0xff95, 0xffb7, 0, 0];
        assert_eq!((symbol_of(&seven, 0), symbol_of(&seven, 0x10), symbol_of(&seven, 0x11)), (Some(0xff95), Some(0xffb7), Some(0xff95)));
        assert_eq!((symbol_of(&[0xdf, 0x3f], 2), symbol_of(&[0xff0d], 1), symbol_of(&[0, 0], 0)), (Some(0xdf), Some(0xff0d), None));
    }

    #[test]
    fn without_glass_only_the_solid_part_is_a_window() {
        let mut rgba = vec![0u8; 4 * 2 * 4];
        for x in [1, 2] {
            rgba[x * 4 + 3] = 255;
        }
        rgba[(4 + 3) * 4 + 3] = 200;
        let rects = solid(&rgba, 4);
        assert_eq!(rects.iter().map(|r| (r.x, r.y, r.width)).collect::<Vec<_>>(), [(1, 0, 2), (3, 1, 1)]);
    }
}
