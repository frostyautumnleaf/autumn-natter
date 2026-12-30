//! What the user's computer is, for the head of the chat: the system, its desktop, and the shortcuts
//! that desktop has for windows. Without it a model tries the keys of other systems.
//!
//! KDE and GNOME are asked for what is really set, since the user can change it. Where nothing can
//! be asked, only the name is told.

use super::keys::{chord_text, parse_keys};
use super::rules::keys_allowed;
use serde_json::json;
#[cfg(not(target_os = "windows"))]
use std::{sync::OnceLock, time::Duration};

const SYSTEM: &str = if cfg!(target_os = "macos") {
    "macOS"
} else if cfg!(target_os = "windows") {
    "Windows"
} else {
    "Linux"
};

#[derive(Clone, Debug, PartialEq)]
pub struct About {
    /// Linux, Windows or macOS.
    pub system: &'static str,
    /// The same with everything that is known: "Linux (CachyOS) with KDE Plasma 6".
    pub name: String,
    /// What a shortcut does, and the shortcut with the names of this desktop, which `pc_key` takes.
    pub keys: Vec<(&'static str, String)>,
}

impl Default for About {
    fn default() -> About {
        About { system: SYSTEM, name: SYSTEM.into(), keys: Vec::new() }
    }
}

const MINIMIZE: &str = "minimize the window";
const MAXIMIZE: &str = "maximize it";
const LEFT: &str = "put it on the left half";
const RIGHT: &str = "put it on the right half";
const DESKTOP: &str = "show the desktop";
const OTHER: &str = "go to another window";
/// These are told where there are several screens.
pub const NEXT_SCREEN: &str = "move it to the next screen";
pub const LEFT_SCREEN: &str = "move it to the screen on the left";
pub const RIGHT_SCREEN: &str = "move it to the screen on the right";

/// What the key beside the space bar is called on this desktop. "cmd" is only told on a Mac: elsewhere a
/// small model takes it for a mistake and presses ctrl (measured: 8 of 24 right with cmd, 23 with meta).
pub fn logo_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "cmd"
    } else if cfg!(target_os = "windows") {
        "win"
    } else if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|names| names.to_lowercase().contains("kde")) {
        "meta"
    } else {
        "super"
    }
}

/// A shortcut with that name for the key which is "cmd" in this program.
pub fn called(chord: &str, logo: &str) -> String {
    chord.split('+').map(|key| if key == "cmd" { logo } else { key }).collect::<Vec<_>>().join("+")
}

/// The shortcut as the model is told it; none where it is switched off, has a key that `pc_key` does
/// not know, or would be refused.
fn pressable(text: &str, logo: &str) -> Option<String> {
    let chords = parse_keys(&json!(text.trim())).ok()?;
    (chords.len() == 1 && chords[0].key.is_some() && keys_allowed(&chords, false).is_ok()).then(|| called(&chord_text(&chords[0]), logo))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod read {
    use super::*;

    /// KDE's names, and what they are set to when the file does not say.
    const KDE: [(&str, &str, &str); 8] = [
        (MINIMIZE, "Window Minimize", "Meta+PgDown"),
        (MAXIMIZE, "Window Maximize", "Meta+PgUp"),
        (LEFT, "Window Quick Tile Left", "Meta+Left"),
        (RIGHT, "Window Quick Tile Right", "Meta+Right"),
        (NEXT_SCREEN, "Window to Next Screen", "Meta+Shift+Right"),
        (DESKTOP, "Show Desktop", "Meta+D"),
        (OTHER, "Walk Through Windows", "Alt+Tab"),
        ("see all windows", "Overview", "Meta+W"),
    ];

    /// From kglobalshortcutsrc: `Window Minimize=Meta+PgDown,Meta+PgDown,Minimise Window`. First what
    /// is set (several with a written \t between them, or none), then what it was, then its name.
    pub fn kde(file: &str) -> Vec<(&'static str, String)> {
        let lines: Vec<&str> = file.lines().skip_while(|l| l.trim() != "[kwin]").skip(1).take_while(|l| !l.starts_with('[')).collect();
        let set = |name: &str| lines.iter().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == name)).map(|(_, v)| v);
        KDE.iter()
            .filter_map(|(what, name, usual)| {
                let all = set(name).map_or(*usual, |v| v.split(',').next().unwrap_or(""));
                all.split("\\t").find_map(|one| pressable(one, "meta")).map(|keys| (*what, keys))
            })
            .collect()
    }

    /// From `gsettings list-recursively`: `org.gnome.desktop.wm.keybindings minimize ['<Super>h']`.
    pub fn gnome(list: &str) -> Vec<(&'static str, String)> {
        let set = |name: &str| {
            let value = list.lines().find_map(|l| l.split_once(' ')?.1.split_once(' ').filter(|(k, _)| *k == name))?.1;
            // Every second part between the marks is one of the shortcuts.
            value.split('\'').skip(1).step_by(2).find_map(|one| pressable(&one.replace("<Primary>", "ctrl+").replace("<Control>", "ctrl+").replace('<', "").replace('>', "+"), "super"))
        };
        [
            (MINIMIZE, vec!["minimize"]),
            (MAXIMIZE, vec!["maximize", "toggle-maximized"]),
            (LEFT, vec!["toggle-tiled-left", "push-tile-left"]),
            (RIGHT, vec!["toggle-tiled-right", "push-tile-right"]),
            (LEFT_SCREEN, vec!["move-to-monitor-left"]),
            (RIGHT_SCREEN, vec!["move-to-monitor-right"]),
            (DESKTOP, vec!["show-desktop"]),
            (OTHER, vec!["switch-windows", "switch-applications"]),
        ]
        .into_iter()
        .filter_map(|(what, names)| names.into_iter().find_map(set).map(|keys| (what, keys)))
        .collect()
    }

    /// The name of the distribution, from /etc/os-release.
    pub fn distribution(file: &str) -> Option<String> {
        let name = file.lines().find_map(|l| l.strip_prefix("NAME="))?.trim().trim_matches(['"', '\'']);
        let short = name.strip_suffix(" GNU/Linux").or_else(|| name.strip_suffix(" Linux")).unwrap_or(name).trim();
        (!short.is_empty() && short != "Linux" && short.len() < 40).then(|| short.to_string())
    }

    /// From XDG_CURRENT_DESKTOP, which has several names for some: "ubuntu:GNOME", "Budgie:GNOME".
    pub fn desktop(names: &str, version: &str) -> Option<String> {
        const KNOWN: [(&str, &str); 16] = [
            ("kde", "KDE Plasma"),
            ("budgie", "Budgie"),
            ("x-cinnamon", "Cinnamon"),
            ("cinnamon", "Cinnamon"),
            ("xfce", "Xfce"),
            ("mate", "MATE"),
            ("lxqt", "LXQt"),
            ("lxde", "LXDE"),
            ("cosmic", "COSMIC"),
            ("pantheon", "Pantheon"),
            ("deepin", "Deepin"),
            ("sway", "Sway"),
            ("hyprland", "Hyprland"),
            ("niri", "niri"),
            ("unity", "Unity"),
            ("gnome", "GNOME"),
        ];
        let lower = names.to_lowercase();
        let (_, name) = KNOWN.iter().find(|(key, _)| lower.split(':').any(|one| one == *key))?;
        let version = version.trim();
        Some(if *name == "KDE Plasma" && !version.is_empty() && version.len() < 6 && version.chars().all(|c| c.is_ascii_digit() || c == '.') { format!("{name} {version}") } else { (*name).to_string() })
    }
}

#[cfg(target_os = "linux")]
fn find() -> About {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    static DISTRIBUTION: OnceLock<Option<String>> = OnceLock::new();
    let distribution = DISTRIBUTION.get_or_init(|| std::fs::read_to_string("/etc/os-release").ok().as_deref().and_then(read::distribution));
    let desktop = read::desktop(&var("XDG_CURRENT_DESKTOP"), &var("KDE_SESSION_VERSION"));
    let mut name = String::from("Linux");
    if let Some(one) = distribution {
        name.push_str(&format!(" ({one})"));
    }
    if let Some(one) = &desktop {
        name.push_str(&format!(" with {one}"));
    }
    let settings = |schema: &str| crate::util::capture("gsettings", &["list-recursively", schema], Duration::from_secs(1)).out;
    let keys = match desktop.as_deref() {
        Some(one) if one.starts_with("KDE") => {
            let folder = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config")));
            read::kde(&folder.and_then(|f| std::fs::read_to_string(f.join("kglobalshortcutsrc")).ok()).unwrap_or_default())
        }
        Some("GNOME" | "Budgie") => read::gnome(&(settings("org.gnome.desktop.wm.keybindings") + "\n" + &settings("org.gnome.mutter.keybindings"))),
        Some("Cinnamon") => read::gnome(&settings("org.cinnamon.desktop.keybindings.wm")),
        _ => Vec::new(),
    };
    About { system: SYSTEM, name, keys }
}

/// Fixed on these: the user cannot set them otherwise.
#[cfg(not(target_os = "linux"))]
fn fixed(all: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    all.iter().filter_map(|(what, keys)| pressable(keys, logo_key()).map(|keys| (*what, keys))).collect()
}

#[cfg(target_os = "windows")]
fn find() -> About {
    let name = match super::desk::windows::version() {
        (10, build) if build >= 22000 => "Windows 11",
        (10, _) => "Windows 10",
        _ => SYSTEM,
    };
    About { system: SYSTEM, name: name.into(), keys: fixed(&[(MINIMIZE, "cmd+down"), (MAXIMIZE, "cmd+up"), (LEFT, "cmd+left"), (RIGHT, "cmd+right"), (LEFT_SCREEN, "cmd+shift+left"), (RIGHT_SCREEN, "cmd+shift+right"), (DESKTOP, "cmd+d"), (OTHER, "alt+tab")]) }
}

#[cfg(target_os = "macos")]
fn find() -> About {
    static NAME: OnceLock<String> = OnceLock::new();
    let name = NAME.get_or_init(|| {
        let version = crate::util::capture("sw_vers", &["-productVersion"], Duration::from_secs(2)).out;
        format!("{SYSTEM} {}", version.trim()).trim().to_string()
    });
    About { system: SYSTEM, name: name.clone(), keys: fixed(&[(MINIMIZE, "cmd+m"), ("hide the program", "cmd+h"), ("go to another program", "cmd+tab"), ("go to another window of the same program", "cmd+`")]) }
}

/// Asked anew for every task: the user may have changed a shortcut.
pub fn about() -> About {
    find()
}

#[cfg(test)]
mod tests {
    use super::read::*;
    use super::*;

    #[test]
    #[cfg(target_os = "linux")]
    fn the_shortcuts_of_kde_are_those_the_user_has_set() {
        let of = |file: &str, what: &str| kde(file).into_iter().find(|(w, _)| *w == what).map(|(_, keys)| keys);
        let file = "[ksmserver]\nWindow Minimize=Meta+X,none,Not this one\n\n[kwin]\nOverview=none,Meta+W,Toggle Overview\nShow Desktop=Meta+D,Meta+D,Peek at Desktop\nWalk Through Windows=Alt+Tab\\tMeta+Tab,Alt+Tab,Walk\nWindow Minimize=Ctrl+Alt+M,Meta+PgDown,Minimise Window\nWindow Maximize=Launch (2)\\tMeta+PgUp,Meta+PgUp,Maximise\n\n[plasmashell]\nShow Desktop=Meta+Z,,\n";
        assert_eq!(of(file, MINIMIZE).as_deref(), Some("ctrl+alt+m"));
        assert_eq!(of(file, MAXIMIZE).as_deref(), Some("meta+pageup"));
        assert_eq!(of(file, DESKTOP).as_deref(), Some("meta+d"));
        assert_eq!(of(file, OTHER).as_deref(), Some("alt+tab"));
        // Switched off is not told; what the file does not name is as KDE sets it.
        assert_eq!(of(file, "see all windows"), None);
        assert_eq!(of(file, LEFT).as_deref(), Some("meta+left"));
        assert_eq!(of("", MINIMIZE).as_deref(), Some("meta+pagedown"));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_shortcuts_of_gnome_are_read_from_its_settings() {
        let list = "org.gnome.desktop.wm.keybindings maximize ['<Super>Up']\norg.gnome.desktop.wm.keybindings minimize ['<Super>h']\norg.gnome.desktop.wm.keybindings show-desktop @as []\norg.gnome.desktop.wm.keybindings switch-applications ['<Super>Above_Tab', '<Alt>Tab']\norg.gnome.desktop.wm.keybindings switch-windows @as []\norg.gnome.mutter.keybindings toggle-tiled-left ['<Primary><Super>Left']";
        assert_eq!(gnome(list), [(MINIMIZE, "super+h".to_string()), (MAXIMIZE, "super+up".into()), (LEFT, "ctrl+super+left".into()), (OTHER, "alt+tab".into())]);
        assert!(gnome("").is_empty());
    }

    #[test]
    fn systems_are_called_by_their_names() {
        assert_eq!(distribution("NAME=\"CachyOS Linux\"\nID=cachyos\n").as_deref(), Some("CachyOS"));
        assert_eq!(distribution("ID=debian\nNAME=\"Debian GNU/Linux\"\n").as_deref(), Some("Debian"));
        assert_eq!(distribution("NAME=Fedora Linux").as_deref(), Some("Fedora"));
        assert_eq!(distribution("ID=x"), None);
        assert_eq!(desktop("KDE", "6").as_deref(), Some("KDE Plasma 6"));
        assert_eq!(desktop("ubuntu:GNOME", "").as_deref(), Some("GNOME"));
        assert_eq!(desktop("Budgie:GNOME", "6").as_deref(), Some("Budgie"));
        assert_eq!(desktop("something", ""), None);
        assert!(about().name.starts_with(SYSTEM));
    }
}
