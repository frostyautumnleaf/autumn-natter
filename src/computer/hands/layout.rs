//! Which key of the user's keyboard types which character. Older versions of KWin (before Plasma
//! 6.4) only take key numbers, so the layout they hand out has to be read. It comes as text with
//! everything written out; only the keys and their first two levels are of interest.

use std::collections::{HashMap, HashSet};

/// character → (key number of the kernel, with Shift)
#[derive(Debug, Default)]
pub struct Layout {
    keys: HashMap<char, (u32, bool)>,
    /// What lies on a key together with AltGr.
    third: HashSet<char>,
}

impl Layout {
    pub fn read(text: &str) -> Layout {
        let mut codes: HashMap<&str, u32> = HashMap::new();
        let mut layout = Layout::default();
        for line in text.lines() {
            let line = line.trim();
            // <AD01> = 24; with any number of spaces between, newer versions line them up.
            if let Some((name, code)) = line.strip_prefix('<').and_then(|l| l.split_once('>')) {
                if let Ok(code) = code.trim().trim_start_matches('=').trim_end_matches(';').trim().parse() {
                    codes.insert(name, code);
                }
            }
        }
        // key <AD01> { [ q, Q, at ] };   or over several lines, with symbols[Group1] = [ … ]
        let mut rest = text;
        while let Some(at) = rest.find("key <") {
            rest = &rest[at + 5..];
            let Some((name, body)) = rest.split_once('>') else { break };
            let end = body.find("};").unwrap_or(body.len());
            let body = &body[..end];
            rest = &rest[name.len()..];
            let Some(code) = codes.get(name).and_then(|c| c.checked_sub(8)) else { continue };
            // The first list of names that are symbols: skip "type[Group1]=", in newer versions "type[1]=".
            let mut lists = body.match_indices('[').filter_map(|(at, _)| body[at + 1..].split_once(']'));
            let Some((list, _)) = lists.find(|(_, after)| !after.trim_start().starts_with('=')) else { continue };
            for (level, symbol) in list.split(',').take(3).enumerate() {
                let Some(c) = character(symbol.trim()) else { continue };
                if level == 2 {
                    layout.third.insert(c);
                    continue;
                }
                let entry = layout.keys.entry(c).or_insert((code, level == 1));
                if entry.1 && level == 0 {
                    *entry = (code, false);
                }
            }
        }
        layout
    }

    pub fn find(&self, c: char) -> Option<(u32, bool)> {
        self.keys.get(&c).copied()
    }

    /// Whether some key gives this letter, with Shift or AltGr if need be.
    pub fn has(&self, c: char) -> bool {
        self.keys.contains_key(&c) || self.third.contains(&c)
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

/// The character of a symbol's name in a keyboard layout.
fn character(name: &str) -> Option<char> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(c);
    }
    if let Some(code) = name.strip_prefix('U').and_then(|h| u32::from_str_radix(h, 16).ok()) {
        return char::from_u32(code);
    }
    const NAMES: &str = "exclam! quotedbl\" numbersign# dollar$ percent% ampersand& apostrophe' parenleft( parenright) \
        asterisk* plus+ comma, minus- period. slash/ colon: semicolon; less< equal= greater> question? at@ bracketleft[ \
        backslash\\ bracketright] asciicircum^ underscore_ grave` braceleft{ bar| braceright} asciitilde~ exclamdown¡ cent¢ \
        sterling£ currency¤ yen¥ brokenbar¦ section§ diaeresis¨ copyright© ordfeminine\u{aa} guillemotleft« notsign¬ registered® \
        macron¯ degree° plusminus± twosuperior² threesuperior³ acute´ mu\u{b5} paragraph¶ periodcentered· cedilla¸ onesuperior¹ \
        masculineº guillemotright» onequarter¼ onehalf½ threequarters¾ questiondown¿ Agrave\u{c0} Aacute\u{c1} Aring\u{c5} \
        Adiaeresis\u{c4} AEÆ Ccedilla\u{c7} Odiaeresis\u{d6} Udiaeresis\u{dc} ssharpß agraveà aacuteá acircumflexâ atildeã adiaeresisä aringå aeæ \
        ccedillaç egraveè eacuteé ecircumflexê ediaeresisë igraveì iacuteí icircumflexî idiaeresisï ethð ntildeñ ograveò \
        oacuteó ocircumflexô otildeõ odiaeresisö oslashø ugraveù uacuteú ucircumflexû udiaeresisü yacuteý thornþ ydiaeresisÿ \
        Oslash\u{d8} Ntilde\u{d1} Eacute\u{c9} EuroSign€";
    if name == "space" {
        return Some(' ');
    }
    NAMES.split_whitespace().find_map(|pair| {
        let c = pair.chars().next_back()?;
        (&pair[..pair.len() - c.len_utf8()] == name).then_some(c)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GERMAN: &str = r#"xkb_keymap {
xkb_keycodes "evdev+aliases(qwertz)" {
	minimum = 8;
	<AE01> = 10;
	<AE07> = 16;
	<AD01> = 24;
	<AD06> = 29;
	<AC11> = 48;
	<SPCE> = 65;
	<AD03> = 26;
};
xkb_symbols "pc+de" {
	name[Group1]="German";
	key <AE01>               {	[               1,          exclam,     onesuperior,      exclamdown ] };
	key <AE07>               {	[               7,           slash,       braceleft ] };
	key <AD01>               {
		type= "FOUR_LEVEL_ALPHABETIC",
		symbols[Group1]= [               q,               Q,              at,     Greek_OMEGA ]
	};
	key <AD06>               {	[               z,               Z ] };
	key <AC11>               {	[      adiaeresis,      Adiaeresis,   dead_circumflex ] };
	key <SPCE>               {	[           space ] };
	key <AD03>               {	[               e,               E,        EuroSign ] };
};
};"#;

    #[test]
    fn newer_keymaps_are_lined_up() {
        let text = GERMAN.replace("> = ", ">               = ");
        assert_eq!(Layout::read(&text).find('Q'), Some((16, true)));
        assert!(Layout::read(&text).has('€') && Layout::read(&text).find('€').is_none());
    }

    #[test]
    fn newer_keymaps_only_count_their_groups() {
        let text = GERMAN.replace("type= \"FOUR", "type[1]= \"FOUR").replace("[Group1]= [", "[1]= [");
        assert!(text.contains("symbols[1]= [ "));
        let layout = Layout::read(&text);
        assert_eq!((layout.find('q'), layout.find('Q'), layout.find('1')), (Some((16, false)), Some((16, true)), Some((2, false))));
    }

    #[test]
    fn a_german_keyboard_is_read() {
        let layout = Layout::read(GERMAN);
        assert_eq!(layout.find('q'), Some((16, false)));
        assert_eq!(layout.find('Q'), Some((16, true)));
        assert_eq!(layout.find('z'), Some((21, false)));
        assert_eq!(layout.find('/'), Some((8, true)));
        assert_eq!(layout.find('!'), Some((2, true)));
        assert_eq!(layout.find('ä'), Some((40, false)));
        assert_eq!(layout.find(' '), Some((57, false)));
        // On the third level only: not typed this way.
        assert_eq!(layout.find('@'), None);
    }
}
