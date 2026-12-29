//! Files and folders by the names people use, and opening them the way a double click does.

use super::programs;
use super::settings::user_folder;
use std::path::{Path, PathBuf};

/// Where a name without a path is looked for.
pub struct Places {
    home: PathBuf,
    /// The desktop first.
    folders: Vec<PathBuf>,
}

/// So many names are told when none fits.
const TOLD: usize = 30;

impl Places {
    pub fn of_user() -> Places {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
        let mut folders = vec![user_folder("Desktop")];
        // Windows moves the desktop and the documents there when the user lets it.
        if let Some(cloud) = std::env::var_os("OneDrive").map(PathBuf::from).filter(|_| cfg!(windows)) {
            folders.extend([cloud.join("Desktop"), cloud.join("Documents")]);
        }
        folders.push(home.clone());
        folders.extend(["Documents", "Downloads", "Pictures", "Music", "Videos"].map(user_folder));
        Places { home, folders }
    }

    /// The file or folder of this name or path. A name without its ending is enough.
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        let name = bare(name);
        if name.is_empty() {
            return None;
        }
        if !is_path(name) {
            return self.folders.iter().find_map(|folder| called(folder, name));
        }
        let name = name.strip_prefix("file://").unwrap_or(name);
        let rest = name.strip_prefix("~/").or_else(|| name.strip_prefix("$HOME/")).or(if name == "~" { Some("") } else { None });
        let path = rest.map_or_else(|| PathBuf::from(name), |rest| self.home.join(rest));
        if path.is_absolute() {
            return there(&path);
        }
        // "Desktop/list.txt", also where that folder has another name.
        let mut parts = path.components();
        let first = parts.next()?.as_os_str().to_string_lossy().to_lowercase();
        let below = parts.as_path();
        let desktop = (first == "desktop").then(|| there(&self.folders.first()?.join(below))).flatten();
        desktop.or_else(|| there(&self.home.join(&path))).or_else(|| there(&self.folders.first()?.join(&path)))
    }

    /// What lies on the desktop, by name.
    fn on_desktop(&self) -> Vec<String> {
        let mut names = self.folders.first().map(|f| names(f)).unwrap_or_default();
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    fn nothing(&self, name: &str) -> String {
        let lie = self.on_desktop();
        let mut said = format!("No program, file or folder called “{name}” was found.");
        if !lie.is_empty() {
            let more = if lie.len() > TOLD { format!(" and {} more", lie.len() - TOLD) } else { String::new() };
            said.push_str(&format!(" On the desktop are: {}{more}.", lie.iter().take(TOLD).map(|n| format!("“{}”", super::element::one_line(n, 60))).collect::<Vec<_>>().join(", ")));
        }
        said + " A file elsewhere is opened with its whole path."
    }
}

fn bare(name: &str) -> &str {
    let name = name.trim().trim_matches(['"', '“', '”', '\'']).trim();
    if name.len() > 1 { name.trim_end_matches(['/', '\\']) } else { name }
}

fn is_path(name: &str) -> bool {
    name.contains('/') || name.starts_with('~') || (cfg!(windows) && name.contains('\\'))
}

fn names(folder: &Path) -> Vec<String> {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
    all.map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.') && !n.eq_ignore_ascii_case("desktop.ini")).collect()
}

/// In this folder: the very name, then in other letters, then without its ending.
fn called(folder: &Path, name: &str) -> Option<PathBuf> {
    let wanted = name.to_lowercase();
    let mut all = names(folder);
    all.sort();
    let stem = |n: &String| Path::new(n).file_stem().map(|s| s.to_string_lossy().to_lowercase());
    all.iter().find(|n| *n == name).or_else(|| all.iter().find(|n| n.to_lowercase() == wanted)).or_else(|| all.iter().find(|n| stem(n).as_ref() == Some(&wanted))).map(|n| folder.join(n))
}

fn there(path: &Path) -> Option<PathBuf> {
    if path.exists() {
        return Some(path.to_path_buf());
    }
    called(path.parent()?, &path.file_name()?.to_string_lossy())
}

/// The names of what lies on the user's desktop.
pub fn on_desktop() -> Vec<String> {
    // macOS asks the user whether a program may look into that folder: only when a file is asked for.
    if cfg!(target_os = "macos") { Vec::new() } else { Places::of_user().on_desktop() }
}

/// The file this name can only mean: it is a path, or a file with its ending. Whatever else is a
/// name of a program as well.
pub fn surely(name: &str) -> Option<PathBuf> {
    surely_in(&Places::of_user(), name)
}

fn surely_in(places: &Places, name: &str) -> Option<PathBuf> {
    let name = bare(name);
    if !is_path(name) && !name.contains('.') {
        return None;
    }
    let found = places.find(name)?;
    let whole = found.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == name.to_lowercase());
    (is_path(name) || whole).then_some(found)
}

/// Whether opening it runs something. Then it is a program, and not opened as a document.
fn runs(path: &Path) -> bool {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let kind = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    const EVERYWHERE: [&str; 12] = ["desktop", "exe", "bat", "cmd", "com", "msi", "scr", "lnk", "appimage", "run", "jar", "app"];
    const WINDOWS: [&str; 13] = ["ps1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "py", "pyw", "reg", "cpl", "url"];
    const MACOS: [&str; 6] = ["command", "tool", "pkg", "workflow", "action", "scpt"];
    if EVERYWHERE.contains(&kind.as_str()) || (cfg!(windows) && WINDOWS.contains(&kind.as_str())) || (cfg!(target_os = "macos") && MACOS.contains(&kind.as_str())) {
        return true;
    }
    #[cfg(unix)]
    {
        use std::io::Read;
        use std::os::unix::fs::PermissionsExt;
        // On a disk of Windows every file may be run, so its first letters say whether it is a program.
        if path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) {
            let mut head = [0u8; 4];
            let read = std::fs::File::open(&path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
            return head[..read].starts_with(b"#!") || &head == b"\x7fELF" || matches!(head, [0xCF | 0xCE, 0xFA, 0xED, 0xFE] | [0xCA, 0xFE, 0xBA, 0xBE]);
        }
    }
    false
}

/// Starts the program of this name, or opens the file or folder; what was done, like "Started
/// KWrite" or "Opened “list.txt”".
pub fn start(name: &str) -> Result<String, String> {
    let places = Places::of_user();
    if let Some(path) = surely_in(&places, name) {
        return open(&path);
    }
    let name = bare(name);
    if is_path(name) {
        return Err(format!("There is no file or folder “{name}”."));
    }
    for (name, kind) in ways(name) {
        let file = places.find(&name).filter(|path| match kind {
            Kind::Any => true,
            Kind::Folder => path.is_dir(),
            Kind::File => !path.is_dir(),
            Kind::Program => false,
        });
        if matches!(kind, Kind::Folder | Kind::File) {
            if let Some(path) = file {
                return open(&path);
            }
            continue;
        }
        // A folder "Music" and a program "Music Player": what is called so to the letter comes first.
        if let Some(path) = file.as_ref().filter(|_| !programs::named(&name)) {
            return open(path);
        }
        if let Ok(shown) = programs::open(&name) {
            return Ok(format!("Started {shown}"));
        }
        if let Some(path) = file {
            return open(&path);
        }
    }
    Err(places.nothing(name))
}

/// What a name may stand for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Any,
    Folder,
    File,
    Program,
}

/// The name as it was given, then as it is probably meant: "system-settings" with a blank, and
/// "holiday folder" without the word that only says what it is.
fn ways(name: &str) -> Vec<(String, Kind)> {
    let mut all = vec![(name.to_string(), Kind::Any)];
    let spaced = name.replace(['-', '_'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let kinds = [("folder", Kind::Folder), ("directory", Kind::Folder), ("file", Kind::File), ("document", Kind::File), ("app", Kind::Program), ("application", Kind::Program), ("program", Kind::Program)];
    if let Some((rest, last)) = spaced.rsplit_once(' ') {
        if let Some((_, kind)) = kinds.iter().find(|(word, _)| last.eq_ignore_ascii_case(word)) {
            // Signs inside the name itself stay as they were given: "my-notes folder".
            let whole = name.trim_end();
            let cut = whole[..whole.len() - last.len()].trim_end_matches([' ', '-', '_']);
            all.push((cut.to_string(), *kind));
            all.push((rest.to_string(), *kind));
        }
    }
    all.push((spaced, Kind::Any));
    let mut seen: Vec<(String, Kind)> = Vec::new();
    for way in all {
        if !way.0.is_empty() && !seen.iter().any(|s| s.0 == way.0) {
            seen.push(way);
        }
    }
    seen
}

fn open(path: &Path) -> Result<String, String> {
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    if runs(path) {
        return Err(format!("“{name}” is a program or a script: opening it would run it. Only when the user asked for exactly that, start it with a double click in its folder."));
    }
    let mut child = opener(path)?.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map_err(|_| format!("“{name}” could not be opened: this desktop has no way to open files."))?;
    // Nothing that can open it: that is told at once. Explorer says nothing with how it ends.
    let until = std::time::Instant::now() + std::time::Duration::from_millis(1200);
    while std::time::Instant::now() < until {
        match child.try_wait() {
            Ok(Some(end)) if !end.success() => return Err(format!("“{name}” could not be opened: no program here opens this kind of file.")),
            Ok(Some(_)) => break,
            _ => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    std::thread::spawn(move || child.wait());
    Ok(format!("Opened “{name}”"))
}

#[cfg(target_os = "linux")]
fn opener(path: &Path) -> Result<std::process::Command, String> {
    use std::os::unix::process::CommandExt;
    let have = |program: &str| std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()));
    let mut command = if have("xdg-open") {
        std::process::Command::new("xdg-open")
    } else if have("gio") {
        let mut command = std::process::Command::new("gio");
        command.arg("open");
        command
    } else {
        return Err(String::from("This desktop has no way to open files: xdg-open is missing."));
    };
    // Chromium programs list their elements only when they are told at their start.
    command.arg(path).env("ACCESSIBILITY_ENABLED", "1").env_remove("NO_AT_BRIDGE").process_group(0);
    Ok(command)
}

#[cfg(target_os = "macos")]
fn opener(path: &Path) -> Result<std::process::Command, String> {
    let mut command = std::process::Command::new("/usr/bin/open");
    command.arg(path);
    Ok(command)
}

#[cfg(windows)]
fn opener(path: &Path) -> Result<std::process::Command, String> {
    use std::os::windows::process::CommandExt;
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| String::from("C:\\Windows"));
    let shell = Path::new(&root).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    let mut command = std::process::Command::new(shell);
    // The path travels in the environment, never in the script text.
    command.args(["-NoProfile", "-NonInteractive", "-Command", "Invoke-Item -LiteralPath $env:AUTUMN_COMPUTER_USE_FILE -ErrorAction Stop"]).env("AUTUMN_COMPUTER_USE_FILE", path).creation_flags(0x0800_0000);
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(name: &str) -> (Places, PathBuf) {
        let home = std::env::temp_dir().join(format!("natter-documents-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for folder in ["Schreibtisch/Photos", "Documents", "work"] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        for file in ["Schreibtisch/pears idea.txt", "Schreibtisch/.hidden", "Schreibtisch/start.desktop", "Documents/Letter.odt", "Documents/pears idea.txt", "work/plan.md"] {
            std::fs::write(home.join(file), "x").unwrap();
        }
        (Places { home: home.clone(), folders: vec![home.join("Schreibtisch"), home.clone(), home.join("Documents")] }, home)
    }

    #[test]
    fn a_file_is_found_by_the_name_people_use() {
        let (places, home) = places("found");
        let desk = home.join("Schreibtisch");
        for (asked, found) in [
            ("pears idea.txt", Some(desk.join("pears idea.txt"))),
            ("“Pears Idea.TXT”", Some(desk.join("pears idea.txt"))),
            ("pears idea", Some(desk.join("pears idea.txt"))),
            ("photos/", Some(desk.join("Photos"))),
            ("letter", Some(home.join("Documents/Letter.odt"))),
            ("Desktop/pears idea.txt", Some(desk.join("pears idea.txt"))),
            ("~/work/plan.md", Some(home.join("work/plan.md"))),
            ("work/Plan.md", Some(home.join("work/plan.md"))),
            ("pears", None),
            (".hidden", None),
            ("~/work/none.md", None),
            ("", None),
        ] {
            // Windows and macOS find a file under any spelling, so the name comes back as it was asked for.
            let real = |path: Option<PathBuf>| path.map(|p| p.canonicalize().unwrap());
            assert_eq!(real(places.find(asked)), real(found), "{asked}");
        }
        // What may be a program as well is left open.
        assert!(surely_in(&places, "photos").is_none() && surely_in(&places, "pears idea").is_none());
        assert!(surely_in(&places, "pears idea.txt").is_some() && surely_in(&places, "~/work").is_some());
        let said = places.nothing("peers");
        assert!(said.contains("“pears idea.txt”, “Photos”, “start.desktop”") && !said.contains("hidden"), "{said}");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_name_is_also_tried_as_it_is_probably_meant() {
        let of = |name: &str| ways(name).into_iter().map(|(n, k)| format!("{n}|{k:?}")).collect::<Vec<_>>();
        assert_eq!(of("kwrite"), ["kwrite|Any"]);
        assert_eq!(of("system-settings"), ["system-settings|Any", "system settings|Any"]);
        assert_eq!(of("holiday folder"), ["holiday folder|Any", "holiday|Folder"]);
        assert_eq!(of("my-notes File"), ["my-notes File|Any", "my-notes|File", "my notes|File", "my notes File|Any"]);
        assert_eq!(of("Spotify app"), ["Spotify app|Any", "Spotify|Program"]);
        assert_eq!(of("folder"), ["folder|Any"]);
        assert_eq!(of("Ünal-Ordner_file"), ["Ünal-Ordner_file|Any", "Ünal-Ordner|File", "Ünal Ordner|File", "Ünal Ordner file|Any"]);
    }

    #[test]
    fn what_would_run_is_not_opened() {
        let (_, home) = places("runs");
        let desk = home.join("Schreibtisch");
        assert!(runs(&desk.join("start.desktop")) && !runs(&desk.join("pears idea.txt")) && !runs(&desk.join("Photos")));
        assert!(open(&desk.join("start.desktop")).unwrap_err().contains("would run it"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let script = desk.join("tidy");
            std::fs::write(&script, "#!/bin/sh\n").unwrap();
            assert!(!runs(&script));
            for one in [&script, &desk.join("pears idea.txt")] {
                std::fs::set_permissions(one, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            assert!(runs(&script) && !runs(&desk.join("pears idea.txt")));
            std::os::unix::fs::symlink(&script, desk.join("notes.txt")).unwrap();
            assert!(runs(&desk.join("notes.txt")), "a link is what it leads to");
        }
        let _ = std::fs::remove_dir_all(home);
    }
}
