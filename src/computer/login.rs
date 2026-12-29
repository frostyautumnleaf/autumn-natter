//! Chrome, Electron programs and the like decide once, when they start, whether they tell what they
//! show. On Linux a line in the user's login settings makes them do it always.

#[cfg(target_os = "linux")]
mod system {
    use std::path::{Path, PathBuf};

    const NAME: &str = "90-autumn-natter-accessibility.conf";
    const WORDS: &str = "# Written by Autumn Natter: Chrome and Electron programs tell what they show, for the computer use.\n# Delete this file, or switch it off in the window \"Computer use\", to undo it.\nACCESSIBILITY_ENABLED=1\n";

    fn folder() -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(config.join("environment.d"))
    }

    pub fn is_on() -> Option<bool> {
        if std::env::var("ACCESSIBILITY_ENABLED").is_ok_and(|v| v == "1") {
            return Some(true);
        }
        // Only desktops started by systemd read the folder.
        if !Path::new("/run/systemd/system").is_dir() {
            return None;
        }
        folder().map(|f| f.join(NAME).is_file())
    }

    pub fn set(on: bool) -> Result<(), String> {
        set_in(&folder().ok_or("There is no folder for your settings")?, on)
    }

    pub fn set_in(folder: &Path, on: bool) -> Result<(), String> {
        let file = folder.join(NAME);
        if on {
            std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&file, WORDS)).map_err(|e| format!("The file was not written: {e}"))
        } else if file.exists() {
            std::fs::remove_file(&file).map_err(|e| format!("The file was not removed: {e}"))
        } else {
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn the_line_is_written_and_taken_away_again() {
            let folder = std::env::temp_dir().join(format!("natter-login-{}", std::process::id()));
            super::set_in(&folder, true).unwrap();
            let file = folder.join(super::NAME);
            assert!(std::fs::read_to_string(&file).unwrap().lines().any(|l| l == "ACCESSIBILITY_ENABLED=1"));
            super::set_in(&folder, false).unwrap();
            super::set_in(&folder, false).unwrap();
            assert!(!file.exists());
            let _ = std::fs::remove_dir(&folder);
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod system {
    /// Nothing has to be set here.
    pub fn is_on() -> Option<bool> {
        None
    }
    pub fn set(_: bool) -> Result<(), String> {
        Err(String::from("This is only needed on Linux"))
    }
}

pub use system::{is_on, set};
