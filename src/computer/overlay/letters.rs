//! Which letters the user's keys give, for the box they type in. The library every Linux desktop
//! has for it does the work: it knows all layouts and the keys that put an accent on the next
//! letter. It is opened when it is needed, so the program also starts without it.

use super::Typed;
use std::ffi::{c_char, c_int, c_void, CString};
use std::ptr::null_mut;

type Ptr = *mut c_void;

/// The functions of libxkbcommon that are used here.
struct Lib {
    context_new: unsafe extern "C" fn(c_int) -> Ptr,
    context_unref: unsafe extern "C" fn(Ptr),
    keymap_new: unsafe extern "C" fn(Ptr, *const c_char, c_int, c_int) -> Ptr,
    keymap_unref: unsafe extern "C" fn(Ptr),
    repeats: unsafe extern "C" fn(Ptr, u32) -> c_int,
    state_new: unsafe extern "C" fn(Ptr) -> Ptr,
    state_unref: unsafe extern "C" fn(Ptr),
    update: unsafe extern "C" fn(Ptr, u32, u32, u32, u32, u32, u32) -> c_int,
    symbol: unsafe extern "C" fn(Ptr, u32) -> u32,
    letter: unsafe extern "C" fn(u32) -> u32,
    table_new: unsafe extern "C" fn(Ptr, *const c_char, c_int) -> Ptr,
    table_unref: unsafe extern "C" fn(Ptr),
    compose_new: unsafe extern "C" fn(Ptr, c_int) -> Ptr,
    compose_unref: unsafe extern "C" fn(Ptr),
    feed: unsafe extern "C" fn(Ptr, u32) -> c_int,
    status: unsafe extern "C" fn(Ptr) -> c_int,
    composed: unsafe extern "C" fn(Ptr, *mut c_char, usize) -> c_int,
    reset: unsafe extern "C" fn(Ptr),
}

impl Lib {
    fn open() -> Option<Lib> {
        // SAFETY: the names and what they take are those of xkbcommon.h, which has kept them since 0.5.
        unsafe {
            let library = libc::dlopen(c"libxkbcommon.so.0".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if library.is_null() {
                return None;
            }
            macro_rules! get {
                ($name:literal) => {{
                    let found = libc::dlsym(library, $name.as_ptr());
                    if found.is_null() {
                        return None;
                    }
                    std::mem::transmute::<Ptr, _>(found)
                }};
            }
            Some(Lib {
                context_new: get!(c"xkb_context_new"),
                context_unref: get!(c"xkb_context_unref"),
                keymap_new: get!(c"xkb_keymap_new_from_string"),
                keymap_unref: get!(c"xkb_keymap_unref"),
                repeats: get!(c"xkb_keymap_key_repeats"),
                state_new: get!(c"xkb_state_new"),
                state_unref: get!(c"xkb_state_unref"),
                update: get!(c"xkb_state_update_mask"),
                symbol: get!(c"xkb_state_key_get_one_sym"),
                letter: get!(c"xkb_keysym_to_utf32"),
                table_new: get!(c"xkb_compose_table_new_from_locale"),
                table_unref: get!(c"xkb_compose_table_unref"),
                compose_new: get!(c"xkb_compose_state_new"),
                compose_unref: get!(c"xkb_compose_state_unref"),
                feed: get!(c"xkb_compose_state_feed"),
                status: get!(c"xkb_compose_state_get_status"),
                composed: get!(c"xkb_compose_state_get_utf8"),
                reset: get!(c"xkb_compose_state_reset"),
            })
        }
    }
}

pub struct Letters {
    lib: Lib,
    context: Ptr,
    keymap: Ptr,
    state: Ptr,
    compose: Ptr,
    held: u32,
    /// A letter by its number, as GTK has it: Ctrl+Shift+U, the number, space.
    number: Option<String>,
}

const SHIFT: u32 = 1;
const CTRL: u32 = 4;
/// Alt and the key with the logo: together with them a key is a shortcut and no letter.
const OTHERS: u32 = 8 | 64;

impl Letters {
    pub fn open() -> Option<Letters> {
        let lib = Lib::open()?;
        // SAFETY: every function gets what it asks for, and nothing is used after it was given back.
        unsafe {
            let context = (lib.context_new)(0);
            if context.is_null() {
                return None;
            }
            let locale = ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty())).unwrap_or_else(|| "en_US.UTF-8".into());
            let named = |name: &str| CString::new(name).map_or(null_mut(), |name| (lib.table_new)(context, name.as_ptr(), 0));
            let mut table = named(&locale);
            if table.is_null() {
                table = named("en_US.UTF-8");
            }
            let compose = if table.is_null() { null_mut() } else { (lib.compose_new)(table, 0) };
            if !table.is_null() {
                (lib.table_unref)(table);
            }
            Some(Letters { lib, context, keymap: null_mut(), state: null_mut(), compose, held: 0, number: None })
        }
    }

    /// The user's layout, as the desktop hands it out.
    pub fn layout(&mut self, text: &str) {
        let Ok(text) = CString::new(text.trim_end_matches('\0')) else { return };
        // SAFETY: as above.
        unsafe {
            let keymap = (self.lib.keymap_new)(self.context, text.as_ptr(), 1, 0);
            if keymap.is_null() {
                return;
            }
            self.drop_layout();
            (self.keymap, self.state) = (keymap, (self.lib.state_new)(keymap));
        }
    }

    fn drop_layout(&mut self) {
        // SAFETY: as above.
        unsafe {
            if !self.state.is_null() {
                (self.lib.state_unref)(self.state);
            }
            if !self.keymap.is_null() {
                (self.lib.keymap_unref)(self.keymap);
            }
        }
        (self.state, self.keymap) = (null_mut(), null_mut());
    }

    /// Which of the keys that change others are down, and the layout that is chosen.
    pub fn held(&mut self, down: u32, latched: u32, locked: u32, group: u32) {
        self.held = down | latched;
        if !self.state.is_null() {
            // SAFETY: as above.
            unsafe { (self.lib.update)(self.state, down, latched, locked, 0, 0, group) };
        }
    }

    /// The symbol of a key, by the kernel's number.
    pub fn symbol(&self, code: u32) -> u32 {
        if self.state.is_null() {
            return 0;
        }
        // SAFETY: as above.
        unsafe { (self.lib.symbol)(self.state, code + 8) }
    }

    pub fn repeats(&self, code: u32) -> bool {
        // SAFETY: as above.
        !self.keymap.is_null() && unsafe { (self.lib.repeats)(self.keymap, code + 8) } != 0
    }

    pub fn typed(&mut self, symbol: u32) -> Pressed {
        self.typed_with(symbol, self.held)
    }

    /// What a key means in a text box. `held`: Shift, Ctrl and the like, as X11 counts them.
    pub fn typed_with(&mut self, symbol: u32, held: u32) -> Pressed {
        if held & (CTRL | SHIFT) == CTRL | SHIFT && matches!(symbol, 0x55 | 0x75) {
            self.forget();
            self.number = Some(String::new());
            return Pressed::Nothing;
        }
        if let Some(number) = &mut self.number {
            match symbol {
                // The keys that only change others.
                0xffe1..=0xffee => {}
                0x30..=0x39 | 0x41..=0x46 | 0x61..=0x66 if number.len() < 6 => number.extend(char::from_u32(symbol)),
                0xff08 if !number.is_empty() => drop(number.pop()),
                0x20 | 0xff0d | 0xff8d => {
                    let letter = u32::from_str_radix(number, 16).ok().and_then(char::from_u32).filter(|c| !c.is_control());
                    self.number = None;
                    return letter.map_or(Pressed::Nothing, |c| Pressed::Key(Typed::Text(c.to_string())));
                }
                _ => self.number = None,
            }
            return Pressed::Nothing;
        }
        if let Some(name) = name(symbol) {
            self.forget();
            return Pressed::Key(Typed::Key { name, word: held & CTRL != 0, shift: held & SHIFT != 0 });
        }
        if held & CTRL != 0 {
            // On other layouts the letter is another one, but Ctrl and these two go by the Latin one.
            return match symbol {
                0x76 | 0x56 | 0x6cd | 0x6ed => Pressed::Paste,
                0x61 | 0x41 | 0x6c6 | 0x6e6 => Pressed::Key(Typed::All),
                _ => Pressed::Nothing,
            };
        }
        if held & OTHERS != 0 {
            return Pressed::Nothing;
        }
        if !self.compose.is_null() {
            // SAFETY: as above; the letters are written into our own memory, with its length.
            unsafe {
                // 1: it was taken in, and not one of the keys that only change others.
                if (self.lib.feed)(self.compose, symbol) == 1 {
                    match (self.lib.status)(self.compose) {
                        1 => return Pressed::Nothing,
                        2 => {
                            let mut out = [0u8; 64];
                            let long = (self.lib.composed)(self.compose, out.as_mut_ptr().cast(), out.len());
                            (self.lib.reset)(self.compose);
                            let text = String::from_utf8_lossy(&out[..(long.max(0) as usize).min(63)]).into_owned();
                            return Pressed::Key(Typed::Text(text));
                        }
                        3 => {
                            (self.lib.reset)(self.compose);
                            return Pressed::Nothing;
                        }
                        _ => {}
                    }
                }
            }
        }
        // SAFETY: as above.
        match char::from_u32(unsafe { (self.lib.letter)(symbol) }).filter(|c| !c.is_control()) {
            Some(c) => Pressed::Key(Typed::Text(c.to_string())),
            None => Pressed::Nothing,
        }
    }

    /// An accent that waits for its letter waits no longer.
    pub fn forget(&mut self) {
        self.number = None;
        if !self.compose.is_null() {
            // SAFETY: as above.
            unsafe { (self.lib.reset)(self.compose) };
        }
    }
}

impl Drop for Letters {
    fn drop(&mut self) {
        self.drop_layout();
        // SAFETY: as above.
        unsafe {
            if !self.compose.is_null() {
                (self.lib.compose_unref)(self.compose);
            }
            (self.lib.context_unref)(self.context);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pressed {
    Nothing,
    /// Ctrl+V: what was copied has to be fetched first.
    Paste,
    Key(Typed),
}

/// The keys that are no letters, those of the number pad as well.
fn name(symbol: u32) -> Option<&'static str> {
    Some(match symbol {
        0xff0d | 0xff8d => "enter",
        0xff1b => "escape",
        0xff08 => "backspace",
        0xffff | 0xff9f => "delete",
        0xff51 | 0xff96 => "left",
        0xff53 | 0xff98 => "right",
        0xff52 | 0xff97 => "up",
        0xff54 | 0xff99 => "down",
        0xff50 | 0xff95 => "home",
        0xff57 | 0xff9c => "end",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_letters_accents_and_commands() {
        // A computer without a desktop may not have the library.
        let Some(mut letters) = Letters::open() else { return };
        let text = |t: &str| Pressed::Key(Typed::Text(t.into()));
        assert_eq!((letters.typed_with(0x61, 0), letters.typed_with(0x41, SHIFT)), (text("a"), text("A")));
        // The euro sign, a Cyrillic letter, a digit of the number pad.
        assert_eq!((letters.typed_with(0x20ac, 0), letters.typed_with(0x6c1, 0), letters.typed_with(0xffb7, 0)), (text("€"), text("а"), text("7")));
        assert_eq!((letters.typed_with(0x76, CTRL), letters.typed_with(0x61, CTRL), letters.typed_with(0x61, 8)), (Pressed::Paste, Pressed::Key(Typed::All), Pressed::Nothing));
        assert_eq!(letters.typed_with(0xff08, CTRL), Pressed::Key(Typed::Key { name: "backspace", word: true, shift: false }));
        assert_eq!(letters.typed_with(0xffe1, 0), Pressed::Nothing, "Shift by itself");
        // A letter by its number, and one that was given up.
        let mut all = |keys: &[(u32, u32)]| keys.iter().map(|(symbol, held)| letters.typed_with(*symbol, *held)).filter(|p| *p != Pressed::Nothing).collect::<Vec<_>>();
        assert_eq!(all(&[(0x55, CTRL | SHIFT), (0xffe1, SHIFT), (0x46, 0), (0x36, 0), (0x20, 0), (0x31, 0)]), [text("ö"), text("1")]);
        assert_eq!(all(&[(0x55, CTRL | SHIFT), (0x66, 0), (0xff1b, 0), (0x36, 0)]), [text("6")]);
        if !letters.compose.is_null() {
            // The key for ´, then e.
            assert_eq!((letters.typed_with(0xfe51, 0), letters.typed_with(0x65, 0)), (Pressed::Nothing, text("é")));
        }
        letters.layout("xkb_keymap {\nxkb_keycodes { include \"evdev+aliases(qwerty)\" };\nxkb_types { include \"complete\" };\nxkb_compatibility { include \"complete\" };\nxkb_symbols { include \"pc+us\" };\n};\0");
        // The layouts themselves are a package of their own.
        if !letters.keymap.is_null() {
            assert_eq!((letters.symbol(30), letters.repeats(30), letters.repeats(42)), (0x61, true, false));
            letters.held(SHIFT, 0, 0, 0);
            let symbol = letters.symbol(30);
            assert_eq!(letters.typed(symbol), text("A"));
        }
    }
}
