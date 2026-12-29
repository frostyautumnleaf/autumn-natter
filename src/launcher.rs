//! The entry of the program in the menus and the taskbar of a Linux desktop.
//!
//! On Wayland a window cannot hand over an icon of its own: the desktop looks for a `.desktop`
//! file named as the window names itself, and takes the icon from there. A program built and run
//! from its folder has no installer to place one, so the window places it, for this user only.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// The name the window gives the desktop, which is the name of the program file.
pub const APP_NAME: &str = "autumn-natter";

// The line that records an entry as written here. One without it is the user's, and is left.
const OURS: &str = "X-AutumnNatter-Managed=true";

const ICON: &str = include_str!("../assets/icons/autumn-natter.svg");

/// Where the desktop looks for the entries and icons of one user.
pub fn data_home() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".local/share")))
}

// One argument of the `Exec` line, quoted as the desktop entry rules ask.
fn quoted(path: &str) -> String {
    let mut out = String::from("\"");
    for one in path.chars() {
        match one {
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(one);
            }
            '\\' => out.push_str("\\\\\\\\"),
            '%' => out.push_str("%%"),
            _ => out.push(one),
        }
    }
    out.push('"');
    out
}

// KDE lets only programs that say so here take pictures of the desktop and move a pointer: the
// computer use.
const KDE: &str = "X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2\nX-KDE-Wayland-Interfaces=org_kde_kwin_fake_input";

// The icon is given by its place, not by its name. A desktop already running when the icon
// folder is first made does not look in it, and shows no icon for the name until the next login.
fn entry(program: &Path, icon: &Path) -> String {
    let icon = icon.display().to_string().replace('\\', "\\\\");
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Autumn Natter\n\
         Comment=Chat with models that run on this computer\n\
         Exec={}\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories=Utility;\n\
         StartupWMClass={APP_NAME}\n\
         {KDE}\n\
         {OURS}\n",
        quoted(&program.display().to_string())
    )
}

// Write a file only when it does not already read so, for the desktop reads its lists anew at
// every change.
fn put(path: &Path, text: &str) -> io::Result<bool> {
    if fs::read_to_string(path).is_ok_and(|held| held == text) {
        return Ok(false);
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, text)?;
    Ok(true)
}

/// Place the icon and the entry under `data`, for the program at `program`. True when anything
/// was written. An entry of this name that the user wrote or changed to be theirs is kept.
pub fn install(data: &Path, program: &Path) -> io::Result<bool> {
    let picture = data.join("icons/hicolor/scalable/apps").join(format!("{APP_NAME}.svg"));
    let icon = put(&picture, ICON)?;
    let desktop = data.join("applications").join(format!("{APP_NAME}.desktop"));
    if fs::read_to_string(&desktop).is_ok_and(|held| !held.contains(OURS)) {
        return Ok(icon);
    }
    Ok(put(&desktop, &entry(program, &picture))? || icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_and_the_icon_are_placed_once_and_a_users_own_entry_is_kept() {
        let room = env::temp_dir().join(format!("natter-launcher-{}", std::process::id()));
        let _ = fs::remove_dir_all(&room);
        let program = Path::new("/opt/my apps/$new/autumn-natter");
        assert!(install(&room, program).unwrap());
        assert!(!install(&room, program).unwrap(), "nothing changed the second time");
        let desktop = room.join("applications/autumn-natter.desktop");
        let held = fs::read_to_string(&desktop).unwrap();
        assert!(held.contains("Exec=\"/opt/my apps/\\\\$new/autumn-natter\"\n"), "{held}");
        let picture = room.join("icons/hicolor/scalable/apps/autumn-natter.svg");
        assert!(held.contains(&format!("Icon={}\n", picture.display())), "{held}");
        assert!(picture.is_file());
        // A program moved elsewhere is recorded where it now is.
        assert!(install(&room, Path::new("/usr/bin/autumn-natter")).unwrap());
        assert!(fs::read_to_string(&desktop).unwrap().contains("Exec=\"/usr/bin/autumn-natter\""));
        fs::write(&desktop, "[Desktop Entry]\nName=Mine\n").unwrap();
        assert!(!install(&room, program).unwrap());
        assert_eq!(fs::read_to_string(&desktop).unwrap(), "[Desktop Entry]\nName=Mine\n");
        let _ = fs::remove_dir_all(&room);
    }
}
