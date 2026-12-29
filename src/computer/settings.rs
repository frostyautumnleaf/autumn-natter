//! What the user set in the window "Computer use".

use super::session::Wishes;
use super::stage::{Corner, Taste};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The look of the pointer: autumn, maple or blue.
    pub pointer: String,
    /// 1 is the normal size.
    pub size: f32,
    /// auto: a pointer of its own where the desktop has a way, else the user's; own; shared.
    pub hand: String,
    /// mistral, drift, or nothing for no companion.
    pub companion: String,
    /// Where it stands: top, bottom_right, bottom_left, top_right or top_left. (It was "corner" when
    /// it stood at the lower right unless told otherwise.)
    pub place: String,
    /// Shortcuts that close programs or end the session may be pressed.
    pub dangerous: bool,
    /// Pictures go to the model in the size of the screen.
    pub full_pictures: bool,
    /// The model may search the web while it works on the desktop.
    pub search: bool,
    /// Text recognition for what programs draw and do not tell.
    pub recognition: bool,
    /// Which letters it reads: see `files::LETTERS`.
    pub letters: String,
    /// Where pictures for the user are saved. Empty: "Autumn Natter" in the folder of the pictures.
    pub pictures: String,
    /// The microphone in the box of the message.
    pub voice: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            pointer: "autumn".into(),
            size: 1.0,
            hand: "auto".into(),
            companion: "mistral".into(),
            place: "top".into(),
            dangerous: false,
            full_pictures: false,
            search: false,
            recognition: true,
            letters: "latin".into(),
            pictures: String::new(),
            voice: false,
        }
    }
}

pub(super) fn user_folder(name: &str) -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    // The folder has another name on a desktop in another language.
    #[cfg(target_os = "linux")]
    {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
        let key = format!("XDG_{}_DIR=", name.to_uppercase());
        let named = std::fs::read_to_string(config.join("user-dirs.dirs")).ok().and_then(|text| {
            let line = text.lines().find_map(|l| l.trim().strip_prefix(&key))?.trim_matches('"').to_string();
            Some(line.strip_prefix("$HOME/").map_or_else(|| PathBuf::from(&line), |rest| home.join(rest)))
        });
        if let Some(named) = named.filter(|n| n.is_absolute()) {
            return named;
        }
    }
    home.join(name)
}

impl Settings {
    /// Puts right what is not one of the choices.
    pub fn tidy(mut self) -> Settings {
        let one_of = |value: &str, all: &[&str]| if all.contains(&value) { value.to_string() } else { all[0].to_string() };
        self.pointer = one_of(&self.pointer, &["autumn", "maple", "blue"]);
        self.hand = one_of(&self.hand, &["auto", "own", "shared"]);
        self.companion = one_of(&self.companion, &["mistral", "drift", ""]);
        self.place = one_of(&self.place, &["top", "bottom_right", "bottom_left", "top_right", "top_left"]);
        self.letters = one_of(&self.letters, &["latin", "main"]);
        self.size = if self.size.is_finite() { self.size.clamp(0.6, 2.5) } else { 1.0 };
        self.pictures = self.pictures.trim().to_string();
        self
    }

    pub fn picture_folder(&self) -> PathBuf {
        if self.pictures.is_empty() { user_folder("Pictures").join("Autumn Natter") } else { PathBuf::from(&self.pictures) }
    }

    pub fn wishes(&self) -> Wishes {
        Wishes {
            taste: Taste {
                pointer: self.pointer.clone(),
                size: self.size,
                companion: Some(self.companion.clone()).filter(|c| !c.is_empty()),
                corner: Corner::named(&self.place),
            },
            dangerous: self.dangerous,
            pictures: self.picture_folder(),
            full: self.full_pictures,
            pixels: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_nonsense_or_nothing_gives_the_normal_settings() {
        let read: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(read, Settings::default());
        let odd: Settings = serde_json::from_str(r#"{"pointer":"pink","size":90,"hand":"foot","companion":"","corner":"bottom_right","place":"x","letters":"runes"}"#).unwrap();
        let tidy = odd.tidy();
        assert_eq!((tidy.pointer.as_str(), tidy.size, tidy.hand.as_str(), tidy.companion.as_str(), tidy.place.as_str(), tidy.letters.as_str()), ("autumn", 2.5, "auto", "", "top", "latin"));
        assert_eq!(tidy.wishes().taste.companion, None);
        assert!(Settings::default().picture_folder().ends_with("Autumn Natter"));
    }
}
