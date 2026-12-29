//! The pictures over an X11 desktop, and over GNOME, where only windows of X11 programs may lie
//! over everything. Every picture is a small window the window manager does not touch.

use super::{bgra, Overlay, Sheet};
use crate::computer::geometry::{Rect, Screen};
use std::collections::HashMap;
use x11rb::connection::{Connection, RequestConnection as _};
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
        let mut new = X11 { connection, root, visual, colors, glass, outputs: Vec::new(), leaves: HashMap::new(), pressed: Vec::new(), touched: Vec::new(), title };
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
            let look = xproto::CreateWindowAux::new().override_redirect(1).border_pixel(0).background_pixel(0).colormap(self.colors).event_mask(xproto::EventMask::BUTTON_PRESS | xproto::EventMask::ENTER_WINDOW);
            c.create_window(32, window, self.root, x as i16, y as i16, w as u16, h as u16, 0, xproto::WindowClass::INPUT_OUTPUT, self.visual, &look)?;
            c.change_property8(xproto::PropMode::REPLACE, window, self.title, xproto::AtomEnum::STRING, crate::computer::desk::OVERLAY.as_bytes())?;
            c.shape_rectangles(shape::SO::SET, shape::SK::INPUT, xproto::ClipOrdering::UNSORTED, window, 0, 0, &[])?;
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
        if known.is_none() {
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
        Ok(())
    }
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
            let _ = self.connection.destroy_window(leaf.window);
        }
    }

    fn flush(&mut self) -> Result<(), String> {
        self.connection.flush().map_err(|e| e.to_string())?;
        while let Some(event) = self.connection.poll_for_event().map_err(|e| e.to_string())? {
            let key = |window: xproto::Window| self.leaves.iter().find(|(_, l)| l.window == window).map(|(k, _)| *k);
            match event {
                Event::ButtonPress(press) => self.pressed.extend(key(press.event)),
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
