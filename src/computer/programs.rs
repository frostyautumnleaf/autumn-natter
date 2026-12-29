//! The programs of this computer by the names people use, and starting them.

/// Names a model or a user gives are matched against the shown name, the file and the command.
#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    const FOLDERS: [&str; 6] = [
        "~/.local/share/applications",
        "/usr/local/share/applications",
        "/usr/share/applications",
        "/var/lib/flatpak/exports/share/applications",
        "~/.local/share/flatpak/exports/share/applications",
        "/var/lib/snapd/desktop/applications",
    ];

    #[derive(Clone, Debug)]
    pub struct Entry {
        pub path: PathBuf,
        pub stem: String,
        pub shown: String,
        pub command: String,
        /// The class its windows have, when it says so.
        class: String,
        hidden: bool,
        /// A window for commands.
        pub terminal: bool,
        /// Starting it again brings its window to the front instead of opening another one.
        single: bool,
    }

    fn read(path: PathBuf, stem: &str) -> Option<Entry> {
        let text = std::fs::read_to_string(&path).ok()?;
        let mut entry = Entry { path, stem: stem.to_string(), shown: String::new(), command: String::new(), class: String::new(), hidden: false, terminal: false, single: false };
        let mut section = String::new();
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                section = line.to_string();
            } else if section != "[Desktop Entry]" {
                continue;
            } else if let Some(value) = line.strip_prefix("Name=").filter(|_| entry.shown.is_empty()) {
                entry.shown = value.to_string();
            } else if let Some(value) = line.strip_prefix("Exec=").filter(|_| entry.command.is_empty()) {
                entry.command = value.to_string();
            } else if let Some(value) = line.strip_prefix("StartupWMClass=") {
                entry.class = value.to_lowercase();
            } else if let Some(kinds) = line.strip_prefix("Categories=") {
                entry.terminal = kinds.split(';').any(|k| k.trim() == "TerminalEmulator");
            } else if line == "NoDisplay=true" || line == "Hidden=true" {
                entry.hidden = true;
            } else if line == "DBusActivatable=true" || line == "SingleMainWindow=true" || line == "X-GNOME-SingleWindow=true" {
                entry.single = true;
            }
        }
        (!entry.shown.is_empty()).then_some(entry)
    }

    /// All entries, read anew every half minute at most.
    fn entries() -> Vec<Entry> {
        static HELD: OnceLock<Mutex<Option<(Instant, Vec<Entry>)>>> = OnceLock::new();
        let mut held = HELD.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, all)) = held.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(30)) {
            return all.clone();
        }
        let mut found = Vec::new();
        for folder in FOLDERS {
            let folder = match folder.strip_prefix("~/") {
                Some(rest) => match std::env::var_os("HOME") {
                    Some(home) => PathBuf::from(home).join(rest),
                    None => continue,
                },
                None => PathBuf::from(folder),
            };
            let Ok(listing) = std::fs::read_dir(&folder) else { continue };
            let mut names: Vec<String> = listing.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            found.extend(names.iter().filter_map(|name| read(folder.join(name), name.strip_suffix(".desktop")?)));
        }
        *held = Some((Instant::now(), found.clone()));
        found
    }

    /// The program a command starts: "eog" for "env A=1 /usr/bin/eog %U".
    fn program(command: &str) -> String {
        command
            .split_whitespace()
            .find(|word| *word != "env" && !word.contains('='))
            .map(|word| word.trim_matches('"').rsplit('/').next().unwrap_or("").to_lowercase())
            .unwrap_or_default()
    }

    /// Whether starting this program again shows the window it has.
    pub fn comes_forward(name: &str) -> bool {
        find(name).is_some_and(|e| e.single)
    }

    /// Whether a program is called so to the letter.
    pub fn named(name: &str) -> bool {
        let wanted = name.trim().to_lowercase();
        find(name).is_some_and(|e| e.shown.to_lowercase() == wanted || e.stem.to_lowercase() == wanted || e.stem.to_lowercase().rsplit('.').next() == Some(&wanted) || program(&e.command) == wanted)
    }

    pub fn find(name: &str) -> Option<Entry> {
        let wanted = name.trim().to_lowercase();
        if wanted.is_empty() || wanted.contains('/') || wanted.starts_with(['-', '.']) {
            return None;
        }
        let mut best: Option<(usize, Entry)> = None;
        for entry in entries().into_iter().filter(|e| !e.hidden && !e.command.is_empty()) {
            let (shown, stem) = (entry.shown.to_lowercase(), entry.stem.to_lowercase());
            let rank = if shown == wanted || stem == wanted {
                0
            } else if wanted == stem.rsplit('.').next().unwrap_or("") || wanted == program(&entry.command) {
                1
            } else if shown.contains(&wanted) {
                2 + shown.len()
            } else if wanted.contains(&shown) && shown.len() >= 4 {
                100 + wanted.len() - shown.len()
            } else {
                continue;
            };
            if best.as_ref().is_none_or(|(at, _)| rank < *at) {
                best = Some((rank, entry));
            }
        }
        best.map(|(_, entry)| entry)
    }

    /// What people call the program a window belongs to.
    pub fn called(id: &str) -> Option<String> {
        static KNOWN: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
        if id.is_empty() {
            return None;
        }
        let mut known = KNOWN.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
        if let Some(name) = known.get(id) {
            return name.clone();
        }
        let low = id.to_lowercase();
        let all = entries();
        let name = all
            .iter()
            .find(|e| e.stem.to_lowercase() == low)
            .or_else(|| all.iter().find(|e| e.class == low))
            .or_else(|| all.iter().find(|e| program(&e.command) == low && !e.hidden))
            .map(|e| e.shown.clone())
            // "org.gnome.TextEditor" without an entry: its last word.
            .or_else(|| low.contains('.').then(|| id.rsplit('.').next().unwrap_or(id).to_string()).filter(|n| n.len() > 2));
        known.insert(id.to_string(), name.clone());
        name
    }

    /// The words of a command without the places for files.
    pub fn words(command: &str) -> Vec<String> {
        let mut words = Vec::new();
        let (mut word, mut quoted, mut any) = (String::new(), false, false);
        let mut chars = command.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => (quoted, any) = (!quoted, true),
                '\\' if quoted => word.extend(chars.next()),
                c if c.is_whitespace() && !quoted => {
                    if any || !word.is_empty() {
                        words.push(std::mem::take(&mut word));
                    }
                    any = false;
                }
                c => word.push(c),
            }
        }
        if any || !word.is_empty() {
            words.push(word);
        }
        words.retain(|w| !(w.len() == 2 && w.starts_with('%') && w != "%%"));
        words.into_iter().map(|w| w.replace("%%", "%")).collect()
    }

    /// Start it on the user's desktop; the name it is shown with.
    pub fn open(name: &str) -> Result<String, String> {
        use std::os::unix::process::CommandExt;
        let entry = find(name).ok_or_else(|| format!("No program called “{name}” is installed."))?;
        let gio = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join("gio")).find(|c| c.is_file()));
        let mut command = match gio {
            Some(gio) => {
                let mut command = std::process::Command::new(gio);
                command.arg("launch").arg(&entry.path);
                command
            }
            None => {
                let words = words(&entry.command);
                let (first, rest) = words.split_first().ok_or("This program has no command.")?;
                let mut command = std::process::Command::new(first);
                command.args(rest);
                command
            }
        };
        // Chromium programs list their elements only when they are told at their start.
        command.env("ACCESSIBILITY_ENABLED", "1").env_remove("NO_AT_BRIDGE");
        let null = std::process::Stdio::null;
        let mut child = command.stdin(null()).stdout(null()).stderr(null()).process_group(0).spawn().map_err(|_| format!("{} could not be started.", entry.shown))?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(entry.shown)
    }
}

#[cfg(target_os = "macos")]
mod system {
    /// Starting a program again shows the window it has.
    pub fn comes_forward(_name: &str) -> bool {
        true
    }

    /// Only the system knows its programs, so it is asked first.
    pub fn named(_name: &str) -> bool {
        true
    }

    pub fn called(_id: &str) -> Option<String> {
        None
    }

    pub fn open(name: &str) -> Result<String, String> {
        // A bare name is looked up among installed programs; a path would run any bundle.
        if name.trim().is_empty() || name.starts_with(['-', '.']) || name.contains(['/', ':']) {
            return Err(String::from("Give the program's name, such as Safari, not a path."));
        }
        let done = std::process::Command::new("/usr/bin/open").arg("-a").arg(name).output().map_err(|_| String::from("The program could not be opened."))?;
        if done.status.success() {
            Ok(name.to_string())
        } else {
            Err(format!("No program called “{name}” is installed on this Mac."))
        }
    }
}

#[cfg(windows)]
mod system {
    /// Starting a program again shows the window it has.
    pub fn comes_forward(_name: &str) -> bool {
        true
    }

    /// Only the system knows its programs, so it is asked first.
    pub fn named(_name: &str) -> bool {
        true
    }

    pub fn called(_id: &str) -> Option<String> {
        None
    }

    /// The program of the Start menu by that name.
    pub fn open(name: &str) -> Result<String, String> {
        use std::os::windows::process::CommandExt;
        if name.trim().is_empty() || name.contains(['\\', '/', ':', '"', '<', '>', '|']) || name.starts_with(['-', '.']) {
            return Err(String::from("Give the program's name as the Start menu shows it, not a path."));
        }
        const SCRIPT: &str = "[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false; \
            $n = $env:AUTUMN_COMPUTER_USE_APP; $apps = Get-StartApps; \
            $a = $apps | Where-Object { $_.Name -eq $n } | Select-Object -First 1; \
            if (-not $a) { $p = '*' + [WildcardPattern]::Escape($n) + '*'; \
            $a = $apps | Where-Object { $_.Name -like $p } | Sort-Object { $_.Name.Length } | Select-Object -First 1 }; \
            if (-not $a) { exit 3 }; \
            Start-Process ('shell:AppsFolder\\' + $a.AppID); Write-Output $a.Name";
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| String::from("C:\\Windows"));
        let shell = std::path::Path::new(&root).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
        // The name travels in the environment, never in the script text.
        let done = std::process::Command::new(shell)
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .env("AUTUMN_COMPUTER_USE_APP", name)
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|_| String::from("The program could not be opened."))?;
        if !done.status.success() {
            return Err(format!("No program called “{name}” was found in the Start menu."));
        }
        let said = String::from_utf8_lossy(&done.stdout);
        Ok(said.trim().lines().last().unwrap_or(name).to_string())
    }
}

#[cfg(target_os = "linux")]
pub use system::{find, words};
pub use system::{called, comes_forward, named, open};

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_cut_into_its_words() {
        assert_eq!(words("\"/opt/my app/run\" --new %U"), ["/opt/my app/run", "--new"]);
        assert_eq!(words("env A=1 eog %f --rate=5%%"), ["env", "A=1", "eog", "--rate=5%"]);
    }

    #[test]
    fn a_path_is_no_program_name() {
        assert!(open("/bin/sh").is_err());
        assert!(open("--help").is_err());
        assert!(find("a program nobody ever made").is_none());
    }
}
