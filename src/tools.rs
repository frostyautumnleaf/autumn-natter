// The terminal tool, and the bubblewrap sandbox around it.
//
// The file tools, the search and the image live in modules of their own, and every tool answers
// with one of the two forms here: `Outcome` for a command that ran as a program of the
// computer, and `Report` for a call the program did itself.
//
// The sandbox starts from an empty root, so a command sees nothing of this computer. Three
// items are put into it: the programs of the system, read only; the working directory of the
// chat, read and write; and the few files of /etc that a shell requests. The network is off,
// the process list is a new one, and a file outside the working directory is simply not there.
//
// The sandbox before this one bound the whole root of the host read only. That stopped a
// command from writing outside its folder, but every private file of the computer could still
// be read from inside, so the sandbox did not keep what its name promised. The empty root is
// the fix.
//
// A run that requests the sandbox and cannot get it does not run at all. The program never
// falls back to a plain run behind the back of the chat.

use crate::util::Real;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use crate::util;

// Name the model uses to request a terminal run.
pub const TOOL_NAME: &str = "run_terminal";

// The shell every system has. The check of the sandbox runs in it, and the commands of a model
// where there is no bash.
const SHELL: &str = "/bin/sh";

// Where bash is looked for, before the path of the programs. The bash of macOS itself is from
// 2007, so one the user installed is taken before it.
const BASH_PATHS: [&str; 6] = if cfg!(target_os = "macos") {
    ["/opt/homebrew/bin/bash", "/usr/local/bin/bash", "/opt/local/bin/bash", "/run/current-system/sw/bin/bash", "/bin/bash", "/usr/bin/bash"]
} else {
    ["/bin/bash", "/usr/bin/bash", "/usr/local/bin/bash", "/run/current-system/sw/bin/bash", "/opt/homebrew/bin/bash", "/opt/local/bin/bash"]
};

// The longest command that is handed to the shell as an argument. Linux takes no argument of more
// than 128 KiB, so a longer one is written into a file.
#[cfg(unix)]
const LONGEST_ARGUMENT: usize = 100_000;

// The path of the programs inside the sandbox. It holds the usual places and nothing of the
// user, for The environment of the host is removed inside the sandbox.
const JAIL_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

// The directory `/tmp` of the sandbox maps to. It is a directory of the working
// directory of the chat, so what a command writes there is kept with the working directory of the
// chat, is seen by the next command of that chat, and is seen by a command of the chat from
// outside the sandbox under the name `tmp`. A directory of its own for every command
// was the old way, and a model could not leave a file for the next command in it.
pub(crate) const TMP_ROOM: &str = "tmp";

// The name the sandbox gives its own computer. The name of the host is not wanted in there, and
// a command has no business reading it.
const JAIL_HOSTNAME: &str = "natter";

// The folders the programs of the system live in. They go into the sandbox read only, so a
// command can run what the computer has without changing it.
const PROGRAM_PATHS: [&str; 7] = ["/usr", "/bin", "/lib", "/lib64", "/lib32", "/libx32", "/sbin"];

// A system that keeps its programs outside those folders, such as NixOS or GNU System, gets
// those folders too. They hold programs and nothing else.
const EXTRA_PROGRAM_PATHS: [&str; 2] = ["/nix", "/gnu"];

// The files of /etc a shell and its tools request. They are put in one by one, and never the
// whole folder, so a private file of the computer stays out of reach: /etc/shadow, /etc/ssh,
// /etc/computer-id and the rest are not proposed.
const ETC_PATHS: [&str; 12] = [
    "/etc/passwd",
    "/etc/group",
    "/etc/shells",
    "/etc/nsswitch.conf",
    "/etc/resolv.conf",
    "/etc/hosts",
    "/etc/localtime",
    "/etc/timezone",
    "/etc/alternatives",
    "/etc/terminfo",
    "/etc/ssl/certs",
    "/etc/pki/tls/certs",
];

// The markers of the trust a command requests when it fetches a page of the web: the bundle of
// certificates, the file that shows where the bundle remains and how it is to be read, and the
// store of the markers themselves. Only the two folders of the certificates went in before. A
// bundle that is a marker for a file kept elsewhere, which is how several systems write it,
// then came to nothing inside the sandbox: `curl` and `wget` answered with a broken CA bundle,
// and the only way out the command was left with was `--insecure`, which is no way out at all.
// A file goes in by its name, and where the name is a marker for an item kept elsewhere the
// item itself goes in under its own name, so the bundle is whole whichever way a system keeps
// it, and the sandbox starts whichever way the marker is written.
const CA_PATHS: [&str; 8] = [
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/ssl/certs/ca-bundle.crt",
    "/etc/ssl/cert.pem",
    "/etc/ssl/openssl.cnf",
    "/etc/ca-certificates.conf",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/pki/tls/openssl.cnf",
    "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
];

// The folders a system writes its bundle into, when the file under /etc is a marker for one of
// them. They hold nothing but the markers that say who may be trusted, which is what the
// directory of the certificates holds as well.
const CA_ROOMS: [&str; 1] = ["/var/lib/ca-certificates"];

// What a command of the sandbox may reach beyond its own folder. Every part of it remains off,
// so a command sees nothing of the computer and reaches nothing beyond the working directory of
// the chat until the user opens it in the menu of the sandbox badge. The three remain off for a
// new chat, and for a chat written before they existed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Access {
    // A command may reach the network.
    pub network: bool,
    // `pip install` works. The chat gets a Python environment of its own to install into, and
    // the network to fetch from.
    pub pip: bool,
    // The commands that fetch a file of the web, `wget`, `curl` and `fetch`, may run.
    pub fetch: bool,
}

impl Access {
    // True when a command of this chat may reach the network at all. An install and a fetch
    // both need it, so either of them lets it through.
    pub fn net(&self) -> bool {
        self.network || self.pip || self.fetch
    }
}

// The tool description handed to the model. The call is requested one item: the command. No
// reason for the command is requested, for a model informed to say why it runs something spends
// its text on a line the user can work out from the command itself. A model that gives a reason
// of its own is still read, and the user still sees it, so a chat written before this change
// keeps what it had.
//
// The text follows the state of the sandbox, which is the only setting that can sandbox a
// command. A chat with the sandbox on is told the boundaries of the sandbox and what the chat
// lets a command reach beyond its own folder, so the model is not told a command has no
// network where the user opened the network, and is not left to find out by running something
// that fails. A chat with the sandbox off is told the command and the folder it starts in,
// and nothing else: the command of such a chat runs under the same eye as the file tools, and a
// line about a sandbox that is not there has turned a model away from a command it should have
// run.
pub fn definition(sandbox: bool, access: Access) -> Value {
    let mut reach = String::from(shell(sandbox).said());
    if sandbox {
        reach.push_str(
            "The sandbox shows a command only this directory and the installed programs. `/tmp/` is `./tmp/`, and is kept for later commands. ",
        );
        reach.push_str(if access.net() {
            "The command may reach the network. "
        } else {
            "There is no network access. "
        });
        if access.pip {
            reach.push_str(
                "pip is on the PATH and installs into this chat's `.venv`. ",
            );
        }
        if access.fetch {
            reach.push_str("Web downloads with wget, curl and fetch are enabled. ");
        } else if access.net() {
            reach.push_str("Web downloads with wget, curl and fetch are turned off. ");
        }
    }
    if sandbox {
        reach.push_str(ALONE_RULE);
        if !access.net() {
            reach.push_str(ALONE_NET_RULE);
        }
    }
    let reach = format!("{}{BESIDE_RULE}", reach.trim_end());
    json!({
        "type": "function",
        "function": {
            "name": TOOL_NAME,
            "description": reach,
            "parameters": {
                "type": "object",
                "properties": {
                    "command": {
                        "type": "string",
                        "description": "The command or the script."
                    },
                    "background": {
                        "type": "boolean",
                        "description": "true: the command goes on beside your work and its result comes to you by itself when it ends. For all that may take more than a few seconds, and for all that never ends by itself. false: you stand still until it ends. Only for a quick command."
                    },
                    "input": {
                        "type": "boolean",
                        "description": "true, with background: you will type into the command later, with terminal_task. Without it a command has no input to read."
                    }
                },
                "required": ["command", "background"]
            }
        }
    })
}

// How a command is run: what is waited for, what runs beside the work, and how a command is written so
// that its end says something. A model that is only told it can put a command in the background waits for
// nearly all of them, and stands still through every build and every test. Words alone changed little: it
// is the choice it has to make with every call that does, and examples it can copy. A call without the
// choice, as older chats make them, is waited for. What is done with a task that runs is told by
// `terminal_task`, see `crate::background`.
const BESIDE_RULE: &str = r#"

WAIT OR BACKGROUND. Decide it anew for every command, by how long it may take:
- A few seconds at most (list, search, read, git status, a small check): `background` false.
- Longer, or you cannot tell (build, test suite, install, download, conversion, render, training, a long script): `background` true. Then go on at once with work that does not need its result. The result comes to you by itself.
- It never ends by itself (server, watcher, `tail -f`, a program with a window): always `background` true. Waited for, it would hold you for ever.
- It is long and nothing at all can be done without it: still `background` true, and then one `wait` with terminal_task. So the user can reach you and you can stop it.

SEVERAL AT ONCE. Commands that do not need each other and do not write the same files run side by side: make one call for each, all in the same answer. Commands that need each other belong in one call, joined with `&&`. Look at the machine before you start more than two or three heavy ones: they share its processor and memory.

WRITE A COMMAND SO THAT ITS END TELLS YOU EVERYTHING.
- Let it end with the answer: `make -j8 > build.log 2>&1; code=$?; tail -n 30 build.log; exit $code`. The whole log stays in a file for you to search, the end is what you are given, and the exit code is the true one. A pipe into `tail` alone hides a failure: put `set -o pipefail` before it.
- Let it end at all: give a limit to what may hang, `timeout 600 ...`, and pass the switch that answers questions, such as `--yes` or `--no-input`. Nobody answers a question unless you started it with `input`.
- Split long work into parts that end on their own, such as one call for each group of tests, so the first failure reaches you early.
- Try a long job small first: one file, one frame, one step. Start the whole only when that is right.
- Give each run its own output file or folder when an older one may still be read.

NEVER put a command in the background yourself with `&`, nohup, setsid or disown: nobody tells you when it ends. Never write `sleep` to wait for a command of your own, and never run the same look again and again: that is what background tasks and terminal_task are for."#;

// A command in the sandbox sees no other, which a model finds out only by looking in vain.
const ALONE_RULE: &str = "Every command has a process list of its own: pgrep, ps and kill do not find what another call started, only terminal_task does. ";
const ALONE_NET_RULE: &str = "No other call reaches a server you start, either: start it, use it and end it within one command. ";

// The rule every tool is proposed under. A model reads the list of tools at the header of every
// ask, and a model that has been asked to call a tool on every query spends its first turn of a
// chat trying to answer a message that requested nothing: it writes to itself that no real
// question is there, that the rule it was given cannot be met, and that it will answer briefly
// after all. That text come out as thinking before an answer that goes on as if none of it had
// been stated. The rule is the same one a person works under already, and saying it once takes
// the argument out of the model's way.
//
// It is said once, at the head of the conversation, and not on every tool: on each of them it was
// a tenth of all the text about the tools.
pub const CALL_RULE: &str = "Answer a greeting, thanks, or a question you know the answer to in text, with no tool call at all. Otherwise call a tool only for what the user asked, or for what the request needs. A tool or a tool group whose own text says when to use it follows that text.";

// What one call of a tool the program does itself produced: the text the model is given back,
// and whether the call went well.
pub struct Report {
    pub ok: bool,
    pub output: String,
}

// What one run produced.
pub struct Outcome {
    pub ok: bool,
    pub output: String,
    // True when bubblewrap really wrapped the command and the command ran.
    pub sandboxed: bool,
    pub timed_out: bool,
}

impl Outcome {
    // Text for the tool block in the chat window.
    pub fn summary(&self) -> String {
        if self.timed_out {
            // Whatever the command printed before it was stopped is kept. A model that is
            // informed a call ran out of time still has to know what the call had to say up to
            // that moment, and throwing the text away loses the one item the run managed to do.
            if self.output.trim().is_empty() {
                return String::from(
                    "The call ran out of time and was stopped. It had printed nothing by then.",
                );
            }
            return format!(
                "The call ran out of time and was stopped. Everything it had printed by then remains below.\n{}",
                self.output
            );
        }
        self.output.clone()
    }
}

// The shell the commands of a model run in.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Shell {
    path: String,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Bash,
    // A bash before version 4, as macOS has it.
    OldBash,
    // The plain shell of the system, whichever that is.
    Plain,
    Cmd,
}

impl Shell {
    // The head of the text of the tool. It says what the shell can do and what it cannot, because
    // a model writes bash unless it is told otherwise.
    fn said(&self) -> &'static str {
        match self.kind {
            Kind::Bash => "Run one shell command or a whole bash script in the working directory of the chat and return its output. Loops, conditions, functions and several lines are fine. ",
            Kind::OldBash => "Run one shell command or a whole bash script in the working directory of the chat and return its output. Loops, conditions, functions and several lines are fine. This is bash 3.2: no `declare -A`, `mapfile` or `${x,,}`. ",
            Kind::Plain => "Run one shell command or a whole sh script in the working directory of the chat and return its output. Loops, conditions, functions and several lines are fine. This is plain sh, not bash: no arrays, `[[ ]]` or `{1..9}`. ",
            Kind::Cmd => "Run one shell command in the working directory of the chat and return its output. The shell is cmd.exe. For loops and conditions, use `powershell -NoProfile -Command`. ",
        }
    }

    // The name the shell gives itself in its messages.
    #[cfg(unix)]
    fn name(&self) -> &'static str {
        if self.kind == Kind::Plain { "sh" } else { "bash" }
    }
}

// The shell of a chat, with the sandbox or without it. The computer is asked once.
fn shell(sandbox: bool) -> &'static Shell {
    static PLAIN: OnceLock<Shell> = OnceLock::new();
    static JAILED: OnceLock<Shell> = OnceLock::new();
    if cfg!(windows) {
        return PLAIN.get_or_init(|| Shell { path: "cmd.exe".into(), kind: Kind::Cmd });
    }
    (if sandbox { &JAILED } else { &PLAIN }).get_or_init(|| {
        let named = std::env::var_os("PATH").unwrap_or_default();
        let places = BASH_PATHS.iter().map(PathBuf::from).chain(std::env::split_paths(&named).map(|one| one.join("bash")));
        find_shell(places, sandbox)
    })
}

// The first bash of these places that starts, or the plain shell. The sandbox shows only the
// folders of the programs, so for it the program itself has to be in one of them.
fn find_shell(places: impl Iterator<Item = PathBuf>, sandbox: bool) -> Shell {
    let inside = |place: &Path| PROGRAM_PATHS.iter().chain(&EXTRA_PROGRAM_PATHS).any(|root| place.starts_with(root));
    for place in places.filter(|place| place.is_absolute()) {
        let Ok(real) = place.real() else { continue };
        if sandbox && !inside(&real) {
            continue;
        }
        let path = if sandbox && !inside(&place) { real } else { place }.display().to_string();
        let made = util::capture(&path, &["-c", "echo \"$BASH_VERSINFO\""], Duration::from_secs(5));
        if let Some(version) = made.out.lines().last().and_then(|line| line.trim().parse::<u32>().ok()) {
            return Shell { path, kind: if version < 4 { Kind::OldBash } else { Kind::Bash } };
        }
    }
    Shell { path: SHELL.into(), kind: Kind::Plain }
}

// Where bwrap is. None means the sandbox cannot be used. The answer is kept, so the computer is
// not searched again for every command.
pub fn bwrap_path() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            for candidate in [
                "/usr/bin/bwrap",
                "/usr/local/bin/bwrap",
                "/run/current-system/sw/bin/bwrap",
            ] {
                let path = PathBuf::from(candidate);
                if path.is_file() {
                    return Some(path);
                }
            }
            // Ask the PATH of the computer, so a folder outside the usual ones works.
            let found = Command::new("bwrap")
                .arg("--version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            match found {
                Ok(_) => Some(PathBuf::from("bwrap")),
                Err(_) => None,
            }
        })
        .as_deref()
}

// True when bwrap is on this computer. A computer without it cannot sandbox anything, and the
// window records it.
pub fn installed() -> bool {
    bwrap_path().is_some()
}

// The folder `/tmp` of the sandbox means: `tmp` inside the working directory of the chat. It is
// created here, because the sandbox cannot start without it.
fn jail_tmp(workdir: &Path) -> String {
    let room = workdir.join(TMP_ROOM);
    let _ = std::fs::create_dir_all(&room);
    room.display().to_string()
}

// The path of the working directory as the sandbox sees it. Links are followed, so the place
// that is mounted and the place the command starts in are one place.
fn jail_workdir(workdir: &Path) -> String {
    workdir
        .real()
        .unwrap_or_else(|_| workdir.to_path_buf())
        .display()
        .to_string()
}

// One of the program folders of the system, put into the sandbox. A folder that is a link, as
// /bin is on a system where everything lives under /usr, is created a link in the sandbox too,
// so the paths the programs know keep working.
fn push_program_path(args: &mut Vec<String>, path: &Path) {
    let text = path.display().to_string();
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if meta.is_symlink() {
        // The target is kept as it is written, so a relative link stays relative and an
        // absolute one stays absolute.
        let target = std::fs::read_link(path)
            .map(|t| t.display().to_string())
            .unwrap_or_else(|_| String::from("/usr"));
        args.push("--symlink".into());
        args.push(target);
        args.push(text);
        return;
    }
    if meta.is_dir() {
        args.push("--ro-bind-try".into());
        args.push(text.clone());
        args.push(text);
    }
}

// Put one file or folder of the computer into the sandbox read only. A name that means nothing
// is passed over, which is how a list of files that a system may or may not have is worked
// through.
//
// A name that is a marker for a file kept elsewhere is mounted under its own name only while
// the folder it is in is out of the sandbox. The directory of the certificates is mounted whole,
// so the marker comes with it, and bubblewrap will not mount on a marker: the whole sandbox
// cannot start. That is how a certificate bundle that is a marker, which is how Arch and Fedora
// write it, kept every command of the sandbox from running on those systems. Where the marker is
// in the sandbox already, the target of the marker is mounted under its own name, so the marker
// still leads somewhere and a command that fetches a web page reads the bundle whole.
fn push_read_only(args: &mut Vec<String>, path: &str) {
    if !stands_as_a_mark(Path::new(path)) || !folder_in_the_jail(args, path) {
        args.push("--ro-bind-try".into());
        args.push(path.into());
        args.push(path.into());
        return;
    }
    // The marker leads nowhere that can be named from here, so it is passed over: a marker that
    // hangs in the environment inside the sandbox is better than a sandbox that never starts.
    let Ok(whole) = Path::new(path).real() else {
        return;
    };
    let stood = whole.display().to_string();
    // The target of the marker came into the sandbox with its own folder, so nothing is
    // added.
    if folder_in_the_jail(args, &stood) {
        return;
    }
    args.push("--ro-bind-try".into());
    args.push(stood.clone());
    args.push(stood);
}

// The markers that put a directory of the computer into the sandbox. After one of them come the
// place on the computer and the place in the sandbox.
const FOLDER_MARKS: [&str; 4] = ["--ro-bind", "--ro-bind-try", "--bind", "--bind-try"];

// True when the folder that holds the name is in the sandbox already, because a directory of
// the computer was put in over it. The text of such a folder come from the computer, markers
// and all, so the name is in the sandbox whatever it is.
fn folder_in_the_jail(args: &[String], path: &str) -> bool {
    let Some(folder) = Path::new(path).parent() else {
        return false;
    };
    let mut at = 0;
    while at < args.len() {
        if !FOLDER_MARKS.contains(&args[at].as_str()) {
            at += 1;
            continue;
        }
        // The marker, the place on the computer, and the place in the sandbox.
        let Some(inside) = args.get(at + 2) else { break };
        if folder.starts_with(Path::new(inside)) {
            return true;
        }
        at += 3;
    }
    false
}

// True when the name is a marker for a file kept elsewhere, and not the file itself.
fn stands_as_a_mark(place: &Path) -> bool {
    std::fs::symlink_metadata(place)
        .map(|made| made.is_symlink())
        .unwrap_or(false)
}

// True when the name means a directory of itself, and not for a marker that points somewhere
// else. A marker is passed over, because the place it leads to cannot be named from here.
fn stands_as_a_folder(place: &Path) -> bool {
    std::fs::symlink_metadata(place).map(|made| made.is_dir()).unwrap_or(false)
}

// True when the name means a file of the rules of a program: text that the program reads, or
// the settings of it. A marker that points somewhere else is not such a file, whatever its name
// reports.
fn stands_as_a_rule_file(place: &Path) -> bool {
    if !std::fs::symlink_metadata(place).map(|made| made.is_file()).unwrap_or(false) {
        return false;
    }
    let Some(end) = place.extension().and_then(|one| one.to_str()) else {
        return false;
    };
    end == "properties" || end == "cfg"
}

// The name of the folder that holds the way in to the console of a running Java program, and
// the text that let one in. It is kept out of the sandbox.
const JAVA_MANAGEMENT: &str = "management";

// The rules Java works under. A system that puts the programs of Java under /usr often puts
// their rules under /etc, and builds the programs to read them there. The empty root of the
// sandbox has none of them, so a run of `java` inside came to its rules and found nothing: the
// markers of the computer, the list of what may not be trusted, and the settings of the network
// were all removed, and the program went on with its own least rules. The `security` folder of
// every Java under /etc goes in read only, with the files of text and of settings that are
// beside it. A Java that is a marker for a place elsewhere is passed over, and so is
// `management/`.
fn java_paths() -> Vec<String> {
    java_rules(Path::new("/etc")).iter().map(|one| one.display().to_string()).collect()
}

// The rules of the Java programs that are under one root. The root is an item of the check as
// well, so the two of them can be checked without a computer of the type that keeps Java under
// /etc.
fn java_rules(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return found;
    };
    let mut homes: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let place = entry.path();
        let stands = place.file_name().and_then(|one| one.to_str()).unwrap_or("");
        if !stands.starts_with("java") || !stands_as_a_folder(&place) {
            continue;
        }
        homes.push(place);
    }
    homes.sort();
    for home in homes {
        let security = home.join("security");
        if stands_as_a_folder(&security) {
            found.push(security);
        }
        let Ok(inner) = std::fs::read_dir(&home) else { continue };
        for one in inner.flatten() {
            let place = one.path();
            if place.file_name().and_then(|name| name.to_str()) == Some(JAVA_MANAGEMENT) {
                continue;
            }
            if stands_as_a_rule_file(&place) {
                found.push(place);
            }
        }
    }
    found.sort();
    found
}

// Build the argument list of the sandbox, up to the two markers that end it. The working
// directory is the only place a command may write.
pub(crate) fn jail_args(workdir: &Path, access: Access) -> Vec<String> {
    let wd = jail_workdir(workdir);
    let mut args: Vec<String> = vec![
        // No other processes, no other users, no other names, no other control groups, and no
        // network unless the chat opened it.
        if access.net() {
            // bwrap has no "all of them but the network", so the namespaces are named one by
            // one and the network namespace is the one left out.
            "--unshare-user".into()
        } else {
            "--unshare-all".into()
        },
    ];
    if access.net() {
        for part in ["--unshare-ipc", "--unshare-pid", "--unshare-uts", "--unshare-cgroup"] {
            args.push(part.into());
        }
    }
    args.extend_from_slice(&[
        // The user namespace is requested on its own as well, so the next option is honoured
        // and not quietly skipped.
        "--unshare-user".into(),
        // A command inside cannot build a sandbox of its own to climb out of.
        "--disable-userns".into(),
        // The sandbox is removed with the program, so no command is left remaining behind a
        // closed window.
        "--die-with-parent".into(),
        // A terminal session of its own, so a signal sent to the session of the program cannot
        // reach a command inside.
        "--new-session".into(),
        "--hostname".into(),
        JAIL_HOSTNAME.into(),
        // The empty root. Nothing of this computer is there until it is put in.
        "--tmpfs".into(),
        "/".into(),
    ]);
    // The programs of the computer, read only.
    for path in PROGRAM_PATHS.iter().chain(EXTRA_PROGRAM_PATHS.iter()) {
        push_program_path(&mut args, Path::new(path));
    }
    // The space `/tmp` of the sandbox, which is `tmp` of the working directory. The sandbox
    // cannot start without it, so it is created here, and not by the command.
    let tmp = jail_tmp(workdir);
    // The parts of a root a command still needs to run at all. /dev holds the few nodes a
    // program requests, and no node of the host. /proc is a new one, so the processes of the
    // computer are not to be seen. /tmp is the `tmp` folder of the working directory, so a file
    // written there is kept with the working directory of the chat and seen by the commands that
    // come after it.
    args.extend_from_slice(&[
        "--dev".into(),
        "/dev".into(),
        "--proc".into(),
        "/proc".into(),
        "--dir".into(),
        "/etc".into(),
    ]);
    // The few files of /etc, one by one. A missing one is passed over.
    for file in ETC_PATHS {
        args.push("--ro-bind-try".into());
        args.push(file.into());
        args.push(file.into());
    }
    // The bundle of the certificates and the file that shows how to read it, by their names, so
    // a bundle that is a marker for a file kept elsewhere still comes whole. The space the
    // bundle is written into goes in as well, for the markers of the certificates are searched
    // for there on such a system.
    for file in CA_PATHS {
        push_read_only(&mut args, file);
    }
    for room in CA_ROOMS {
        push_read_only(&mut args, room);
    }
    // Which font stands for which name. Without it a program that draws text, a browser first of
    // all, puts whatever font it finds in place of every one asked for.
    push_read_only(&mut args, "/etc/fonts");
    // The rules of Java, which the programs of the computer are built to read under /etc.
    for rule in java_paths() {
        push_read_only(&mut args, &rule);
    }
    // The directory `/tmp` maps to, which is a directory of the working directory. It is mounted before
    // the working directory itself, so a working directory that is under `/tmp` of the host
    // keeps its own place in the sandbox: the mount of the working directory is then put over
    // this one, where it belongs.
    args.push("--bind".into());
    args.push(tmp.clone());
    args.push("/tmp".into());
    // The files of the skills, to copy from: see `crate::skills`.
    let ready = crate::skills::files_dir().display().to_string();
    args.extend(["--ro-bind-try".into(), ready.clone(), ready]);
    // The working directory of the chat: the one place that may be written.
    args.push("--bind".into());
    args.push(wd.clone());
    args.push(wd.clone());
    // A copy of a project stands in the place of the project as well, so every path in it stays right.
    let copied = crate::safecopy::real_of(Path::new(&wd)).map(|real| real.display().to_string());
    if let Some(real) = &copied {
        args.extend(["--bind".into(), wd.clone(), real.clone()]);
    }
    let wd = copied.unwrap_or(wd);
    // The environment of the host is removed inside the sandbox, so no variable of the user can
    // point a command at a place of the computer.
    args.push("--clearenv".into());
    // An install goes into the Python environment of the chat, so that directory is at the
    // header of the path of the programs and `pip` is the pip of it.
    let mut path = String::from(JAIL_PATH);
    let room = venv_room(workdir, access.pip);
    if let Some(bin) = room.paths {
        path = format!("{}:{}", bin, path);
    }
    args.extend_from_slice(&[
        "--setenv".into(),
        "PATH".into(),
        path,
        "--setenv".into(),
        "HOME".into(),
        wd.clone(),
        "--setenv".into(),
        "TMPDIR".into(),
        "/tmp".into(),
        "--setenv".into(),
        "SHELL".into(),
        shell(true).path.clone(),
        "--setenv".into(),
        "LANG".into(),
        "C.UTF-8".into(),
        "--setenv".into(),
        "TERM".into(),
        "dumb".into(),
        "--setenv".into(),
        "PAGER".into(),
        "cat".into(),
        "--setenv".into(),
        "GIT_PAGER".into(),
        "cat".into(),
    ]);
    if let Some(env) = room.env {
        // `pip install` has to write somewhere, and every folder of the computer is read only
        // in here. The environment of the chat is that place. A system that keeps its own
        // Python packages out of the reach of a program is answered as well, or it refuses the
        // install of itself.
        args.extend_from_slice(&[
            "--setenv".into(),
            "VIRTUAL_ENV".into(),
            env,
            "--setenv".into(),
            "PIP_BREAK_SYSTEM_PACKAGES".into(),
            "1".into(),
        ]);
    }
    args.extend_from_slice(&["--chdir".into(), wd]);
    args
}

// The way to the private workspace of the chat: the sockets of its screen and its buses, and the
// variables that name them. Nothing else of the folder they are in is to be seen.
fn door_args(args: &mut Vec<String>, door: Option<&crate::computer::Doorway>) {
    let Some(door) = door else { return };
    let mut rooms: Vec<&Path> = Vec::new();
    for socket in &door.doors {
        let Some(room) = socket.parent().filter(|_| socket.to_str().is_some()) else { continue };
        if !rooms.contains(&room) {
            rooms.push(room);
            // `/tmp` is a folder of the working directory, where a socket would leave a file behind.
            if room.starts_with("/tmp/.X11-unix") {
                args.extend(["--tmpfs".into(), room.display().to_string()]);
            } else {
                args.extend(["--perms".into(), "0700".into(), "--dir".into(), room.display().to_string()]);
            }
        }
        let socket = socket.display().to_string();
        args.extend(["--bind-try".into(), socket.clone(), socket]);
    }
    for device in door.devices.iter().filter_map(|one| one.to_str()) {
        // What is only read about a device is in /sys.
        let how = if device.starts_with("/sys/") { "--ro-bind-try" } else { "--dev-bind-try" };
        args.extend([how.into(), device.into(), device.into()]);
    }
    for (name, value) in &door.set {
        args.extend(["--setenv".into(), name.clone(), value.to_string_lossy().into_owned()]);
    }
}

// What the Python environment of a chat gave the sandbox: the directory of its programs, put at
// the header of the path, and the directory of the environment itself.
#[derive(Default)]
struct VenvRoom {
    paths: Option<String>,
    env: Option<String>,
}

// The folder the programs of the Python environment of a chat are in. It is in the working
// directory of the chat, so what is installed is kept with the working directory of the chat, and
// reaches nothing else.
fn venv_dir(workdir: &Path) -> PathBuf {
    workdir.join(".venv")
}

// Where the programs of the environment remain, of the two forms the two types of system use.
// Nothing when the environment is not there.
fn venv_bin(venv: &Path) -> Option<String> {
    for name in ["bin", "Scripts"] {
        let room = venv.join(name);
        if room.join("pip").is_file() || room.join("pip.exe").is_file() {
            return Some(room.display().to_string());
        }
    }
    None
}

// Make the Python environment of the chat when the chat may install packages, and say what it
// gives the sandbox. An environment that remains already is taken as it is now. One that cannot
// be made is requested once and not again, and the command is then served the pip of the
// computer, which shows its own trouble.
fn venv_room(workdir: &Path, wanted: bool) -> VenvRoom {
    if !wanted {
        return VenvRoom::default();
    }
    let venv = venv_dir(workdir);
    if venv_bin(&venv).is_none() {
        // A computer that cannot make an environment is asked once, and not again for every
        // command of the chat.
        let key = venv.display().to_string();
        let mut ask = false;
        if let Ok(mut set) = venv_tried().lock() {
            ask = set.insert(key);
        }
        if ask {
            make_venv(&venv);
        }
    }
    // Without an environment the sandbox keeps the path of the programs it always had, and
    // reports nothing of pip.
    let Some(bin) = venv_bin(&venv) else {
        return VenvRoom::default();
    };
    let seen = |place: &Path| crate::safecopy::shown(place).display().to_string();
    VenvRoom { paths: Some(seen(Path::new(&bin))), env: Some(seen(&venv)) }
}

// The environments this run of the program has been asked to make.
fn venv_tried() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static TRIED: OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    TRIED.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

// Ask the interpreter of the computer for an environment of the chat. The packages of the
// computer are left in sight, so the chat gains a place to install into and loses nothing it
// could read before.
fn make_venv(venv: &Path) {
    let room = venv.parent().unwrap_or_else(|| Path::new("/"));
    let place = venv.display().to_string();
    for name in ["python3", "python"] {
        let capture = util::capture_in(
            name,
            &["-m", "venv", "--system-site-packages", &place],
            Some(room),
            Duration::from_secs(120),
        );
        if capture.ok && venv_bin(venv).is_some() {
            return;
        }
    }
    // A half environment is worse than none at all, for it is on the path of the programs with
    // no pip in it.
    if venv_bin(venv).is_none() {
        let _ = std::fs::remove_dir_all(venv);
    }
}

// bubblewrap writes its own trouble at the start of the error output and leaves the command
// unrun. A command that ran and failed is another item, and it is distinguished by having
// printed something, or by ending on a signal of its own.
fn jail_failure(capture: &util::Capture) -> Option<String> {
    if capture.timed_out || !capture.out.trim().is_empty() || capture.code == 0 {
        return None;
    }
    let line = capture.err.lines().find(|line| !line.trim().is_empty())?;
    if !line.trim().starts_with("bwrap:") {
        return None;
    }
    Some(capture.err.trim().to_string())
}

// The commands that fetch a file of the web by name. They are kept out of the reach of a
// command until the user lets them, for fetching a page is the usual first step of a command
// that reaches further than the chat should.
const FETCH_NAMES: [&str; 3] = ["wget", "curl", "fetch"];

// True when the command requests one of the programs that fetch a page of the web, wherever in a
// script that stands.
pub fn uses_fetch(command: &str) -> bool {
    crate::destructive::runs(command, &|name, _| FETCH_NAMES.contains(&name))
}

// True when the part names pip: the program of that name, or `-m pip` of an interpreter.
fn names_pip(words: &[String], head: &str) -> bool {
    // `pip3.12` is the pip of one Python.
    if head.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').ends_with("pip") {
        return true;
    }
    words
        .windows(2)
        .any(|pair| pair[0] == "-m" && (pair[1] == "pip" || pair[1] == "pip3"))
}

// True when the command asks pip to write: to install, to remove, or to build a wheel. `pip
// list` and `pip freeze` read and are skipped.
pub fn uses_pip(command: &str) -> bool {
    crate::destructive::runs(command, &|name, words| {
        names_pip(words, name)
            && words.iter().any(|word| matches!(word.as_str(), "install" | "uninstall" | "wheel" | "download"))
    })
}

// Why a command is refused before it runs, or nothing when the chat allows it. The two are only
// asked of a sandboxed chat: a chat that runs its commands free has already been informed that
// they reach the whole computer.
pub fn refused(command: &str, access: Access) -> Option<String> {
    if !access.fetch && uses_fetch(command) {
        return Some(format!(
            "The command was not run: fetching with {} is off for this chat, and only the user can turn it on in the menu of the Sandbox badge. Do not try the command again, and do not search for another way to the web. State in your reply that this chat does not let a command reach the web, and go on without it.",
            FETCH_NAMES.join(", ")
        ));
    }
    if !access.pip && uses_pip(command) {
        return Some(
            "The command was not run: Python package installs are off for this chat, and only the user can turn them on. Do not try the command again, and do not search for another way to install. State in your reply that this chat does not let a command install packages, and go on without them.".to_string(),
        );
    }
    None
}

// Run one command. sandbox is true when the chat keeps the sandbox on. workdir is the directory
// the command starts in. access is what the chat lets a command reach beyond its own folder.
pub fn run(
    command: &str,
    workdir: &Path,
    sandbox: bool,
    access: Access,
    timeout: Duration,
) -> Outcome {
    run_watched(
        command,
        workdir,
        sandbox,
        access,
        &util::Watch::new(timeout),
    )
}

// The same, with the clock of the call itself. The time a command is given may be lengthened
// while it runs, and the user may cut it short; either way the command is stopped and all it
// had printed returns.
pub fn run_watched(
    command: &str,
    workdir: &Path,
    sandbox: bool,
    access: Access,
    watch: &util::Watch,
) -> Outcome {
    run_beside(command, workdir, sandbox, access, None, watch)
}

// The same, beside the private workspace of the chat: windows of what the command starts open there.
pub fn run_beside(
    command: &str,
    workdir: &Path,
    sandbox: bool,
    access: Access,
    door: Option<&crate::computer::Doorway>,
    watch: &util::Watch,
) -> Outcome {
    if command.trim().is_empty() {
        return Outcome {
            ok: false,
            output: "The call held no command that could be read. Send it as {\"command\": \"...\"}, with each line break written as \\n and each quote as \\\".".to_string(),
            // Nothing ran, so there is nothing to say of a sandbox that was not used.
            sandboxed: sandbox,
            timed_out: false,
        };
    }
    let _ = std::fs::create_dir_all(workdir);
    // Very destructive deletions run in no chat, sandbox or not: see `destructive`.
    let refused_here = crate::destructive::refusal(command, workdir);
    let refused_there = || crate::safecopy::real_of(workdir).and_then(|real| crate::destructive::refusal(command, &real));
    // Only the `pgrep` of Linux finds the shell it was started from, and only a command that stands
    // on that shell's command line, which a long one does not.
    #[cfg(target_os = "linux")]
    let endless = || (command.len() <= LONGEST_ARGUMENT).then(|| crate::selfwait::refusal(command)).flatten();
    #[cfg(not(target_os = "linux"))]
    let endless = || None;
    if let Some(reason) = refused_here.or_else(refused_there).or_else(endless) {
        return Outcome {
            ok: false,
            output: reason,
            // Nothing ran, so there is nothing to say of a sandbox that was not used.
            sandboxed: sandbox,
            timed_out: false,
        };
    }
    if sandbox {
        if let Some(reason) = refused(command, access) {
            return Outcome {
                ok: false,
                output: reason,
                sandboxed: true,
                timed_out: false,
            };
        }
    }

    #[cfg(unix)]
    {
        if sandbox {
            return run_jailed(command, workdir, access, door, watch);
        }
        run_plain(shell(false), command, workdir, door, watch)
    }
    #[cfg(not(unix))]
    {
        // There is no bubblewrap outside Linux and macOS. A chat that requested the sandbox is
        // not served a plain run behind its back, even when a chat file from another computer
        // carries the marker. The window keeps the badge off in that case, and reports why.
        if sandbox {
            let reason = jail_check()
                .err()
                .unwrap_or_else(|| String::from("bubblewrap is not available on this system"));
            return Outcome {
                ok: false,
                output: format!("The sandbox did not run this command: {}", reason),
                sandboxed: false,
                timed_out: false,
            };
        }
        #[cfg(windows)]
        {
            // Windows has no sandbox. The command runs in the working directory with cmd.exe,
            // and the window shows that the sandbox is unavailable.
            let capture = util::capture_watch_in("cmd.exe", &["/C", command], Some(workdir), watch);
            finish(capture, false)
        }
        #[cfg(not(windows))]
        {
            let _ = watch;
            Outcome {
                ok: false,
                output: "No shell is available on this system".to_string(),
                sandboxed: false,
                timed_out: false,
            }
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        Outcome {
            ok: false,
            output: "No shell is available on this system".to_string(),
            sandboxed: false,
            timed_out: false,
        }
    }
}

// A command that is too long for an argument, written into a file. The file goes when the command
// is over.
#[cfg(unix)]
struct ScriptFile(PathBuf);

#[cfg(unix)]
impl Drop for ScriptFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

// What `SHELL` is told so that the errors of a command stand in its output where they happened, and
// not behind everything else. What bwrap has to say of itself remains apart from it.
#[cfg(unix)]
const TOGETHER: &str = "exec \"$@\" 2>&1";

// The arguments that make `SHELL` hand a command to a shell. `room` is the folder a long one is
// written into, and `seen` is the name the shell knows that folder by.
#[cfg(unix)]
fn shell_args(shell: &Shell, command: &str, room: &Path, seen: &str) -> Result<(Vec<String>, Option<ScriptFile>), String> {
    let mut args: Vec<String> = vec!["-c".into(), TOGETHER.into(), "sh".into(), shell.path.clone()];
    if command.len() <= LONGEST_ARGUMENT {
        args.extend(["-c".into(), command.into(), shell.name().into()]);
        return Ok((args, None));
    }
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let name = format!(".natter-{}.sh", crate::store::new_id());
    let place = room.join(&name);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&place)
        .and_then(|mut file| file.write_all(command.as_bytes()))
        .map_err(|problem| format!("The command did not run: it is too long, and could not be written into a file: {problem}"))?;
    args.push(format!("{seen}/{name}"));
    Ok((args, Some(ScriptFile(place))))
}

// What keeps a command without the sandbox out of the project while the chat works in a copy of it. On
// Linux the copy stands in the place of the project, on macOS nothing there may be written. Everything
// else of the computer is as it is. Nothing returns when there is no copy, or no way to do it.
#[cfg(unix)]
fn shield(workdir: &Path) -> Option<Command> {
    let real = crate::safecopy::real_of(workdir)?;
    #[cfg(target_os = "macos")]
    {
        let keeper = Path::new("/usr/bin/sandbox-exec");
        let mut command = Command::new(keeper.is_file().then_some(keeper)?);
        command
            .arg("-D").arg(format!("REAL={}", real.real().unwrap_or(real).display()))
            .args(["-p", "(version 1)(allow default)(deny file-write* (subpath (param \"REAL\")))", SHELL]);
        Some(command)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut command = Command::new(bwrap_path()?);
        command
            .args(["--dev-bind", "/", "/", "--bind"]).arg(workdir).arg(&real)
            .args(["--die-with-parent", "--chdir"]).arg(&real)
            .args(["--", SHELL]);
        Some(command)
    }
}

/// Whether a command of a chat that works in a copy is kept out of the project itself.
pub fn is_guarded(sandbox: bool) -> bool {
    if cfg!(target_os = "macos") {
        return Path::new("/usr/bin/sandbox-exec").is_file();
    }
    cfg!(unix) && (sandbox || bwrap_path().is_some())
}

// Run one command with no sandbox around it.
#[cfg(unix)]
fn run_plain(shell: &Shell, command: &str, workdir: &Path, door: Option<&crate::computer::Doorway>, watch: &util::Watch) -> Outcome {
    let room = std::env::temp_dir();
    let (args, _file) = match shell_args(shell, command, &room, &room.display().to_string()) {
        Ok(made) => made,
        Err(output) => return Outcome { ok: false, output, sandboxed: false, timed_out: false },
    };
    let mut program = match shield(workdir) {
        Some(shield) => shield,
        None => Command::new(SHELL),
    };
    // A bash that is handed a command reads the file this names first, which is the user's own.
    program.args(args).current_dir(workdir).env_remove("BASH_ENV");
    if let Some(door) = door {
        door.without.iter().for_each(|name| { program.env_remove(name); });
        program.envs(door.set.iter().map(|(name, value)| (name, value)));
    }
    finish(util::capture_command(program, watch), false)
}

// Run one command inside the sandbox. When the sandbox cannot be had, the command does not run
// at all: a chat that requested the sandbox is never given a plain run behind its back.
#[cfg(unix)]
fn run_jailed(command: &str, workdir: &Path, access: Access, door: Option<&crate::computer::Doorway>, watch: &util::Watch) -> Outcome {
    let failed = |reason: String| Outcome {
        ok: false,
        output: format!("The sandbox did not run this command: {}", reason),
        sandboxed: false,
        timed_out: false,
    };
    // A sandbox with the network allowed is a different sandbox, so it is asked the same question
    // for itself.
    if let Err(problem) = jail_check_of(access) {
        return failed(problem);
    }
    let Some(bwrap) = bwrap_path() else {
        return failed(String::from("bubblewrap (bwrap) was not found"));
    };
    let mut args = jail_args(workdir, access);
    door_args(&mut args, door);
    let shell = shell(true);
    let (run, _file) = match shell_args(shell, command, Path::new(&jail_tmp(workdir)), "/tmp") {
        Ok(made) => made,
        Err(output) => return Outcome { ok: false, output, sandboxed: true, timed_out: false },
    };
    args.push("--".into());
    args.push(SHELL.into());
    args.extend(run);
    let program = bwrap.display().to_string();
    let capture = util::capture_watch_in(&program, &args, Some(workdir), watch);
    if let Some(problem) = jail_failure(&capture) {
        return failed(problem);
    }
    finish(capture, true)
}

fn finish(capture: util::Capture, sandboxed: bool) -> Outcome {
    let mut output = capture.all();
    if capture.timed_out {
        return Outcome {
            ok: false,
            output,
            sandboxed,
            timed_out: true,
        };
    }
    // The code stands behind the output as well: the output alone does not say that the command
    // failed when the last line of it reads like any other.
    let code = match capture.code {
        134 => "134, aborted".to_string(),
        137 => "137, killed".to_string(),
        139 => "139, segmentation fault".to_string(),
        143 => "143, terminated".to_string(),
        code => code.to_string(),
    };
    if output.trim().is_empty() {
        output = if capture.ok {
            "(no output)".to_string()
        } else {
            format!("The command failed with exit code {code}")
        };
    } else if !capture.ok && capture.code >= 0 {
        output.push_str(&format!("\n(exit code {code})"));
    }
    Outcome {
        ok: capture.ok,
        output,
        sandboxed,
        timed_out: false,
    }
}

// A place put into a line of the shell. A marker of quoting inside a folder name is created
// safe, so a folder named with one cannot break the line of the check.
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

// Whether the sandbox of this computer keeps what it promises. Everything is checked by the
// sandbox itself, in a directory of the test alone: that bubblewrap starts, that a file outside
// the working directory cannot be read, that the working directory can be written, that two
// parts of the root of the computer are not there, and that the network is cut off. The answer
// is kept, so the computer is asked once.
pub fn jail_check() -> Result<(), String> {
    jail_check_of(Access::default())
}

// The same question of the form of the sandbox the chat requests: a sandbox with the network
// allowed keeps its other restrictions, but they are different restrictions and are tested on their own. The
// answer is kept, so the computer is asked once of each of the two forms.
pub fn jail_check_of(access: Access) -> Result<(), String> {
    static PLAIN: OnceLock<Result<(), String>> = OnceLock::new();
    static OPEN: OnceLock<Result<(), String>> = OnceLock::new();
    if access.net() {
        return OPEN
            .get_or_init(|| probe_the_jail(Access { network: true, pip: false, fetch: false }))
            .clone();
    }
    PLAIN.get_or_init(|| probe_the_jail(Access::default())).clone()
}

// The five lines the sandbox is asked to write. The directory belongs to the check alone, so a chat is
// never touched.
#[cfg(unix)]
fn probe_the_jail(access: Access) -> Result<(), String> {
    let Some(bwrap) = bwrap_path() else {
        return Err(String::from(
            "bubblewrap (bwrap) was not found. Install it to run terminal commands in the sandbox.",
        ));
    };
    static TURN: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "autumn-natter-jail-check-{}-{}",
        std::process::id(),
        TURN.fetch_add(1, Ordering::SeqCst)
    ));
    let workdir = root.join("work");
    if std::fs::create_dir_all(&workdir).is_err() {
        return Err(String::from(
            "the sandbox check could not create a working directory",
        ));
    }
    // A file beside the working directory, which no command inside may read.
    let secret = root.join("secret");
    let _ = std::fs::write(&secret, "AUTUMN-NATTER-JAIL-CHECK");
    let secret_text = secret.display().to_string();
    let work_text = jail_workdir(&workdir);
    // Two parts of the root of the computer that are never put into the sandbox: the file that
    // holds the secret text of the accounts, and the folder the computer writes its logs into.
    // Both are on every system of the type this program runs on, so either of them seen inside
    // means the root of the computer got in. The home folder is not checked, for the working
    // directory of a chat may well are inside it.
    let accounts_file = Path::new("/etc").join("shadow");
    let logs_folder = Path::new("/var").join("log");
    // The lines of /proc/net/dev are counted instead of read with a tool, so the check needs
    // nothing but the shell. A new network namespace holds the loop device alone, which is two
    // lines of header and one line of device.
    let mut script = format!(
        "if [ -r {secret} ]; then echo hidden=no; else echo hidden=yes; fi; \
         if : > {work}/probe 2>/dev/null; then echo writable=yes; else echo writable=no; fi; \
         if [ -e {accounts} ]; then echo accounts=seen; else echo accounts=hidden; fi; \
         if [ -e {logs} ]; then echo logs=seen; else echo logs=hidden; fi;",
        secret = shell_quote(&secret_text),
        work = shell_quote(&work_text),
        accounts = shell_quote(&accounts_file.display().to_string()),
        logs = shell_quote(&logs_folder.display().to_string())
    );
    // The network is only asked of a sandbox that promised to cut it off.
    if !access.net() {
        script.push_str(
            " lines=0; while IFS= read -r row; do lines=$((lines+1)); done < /proc/net/dev 2>/dev/null; \
             if [ \"$lines\" = '3' ]; then echo net=off; else echo \"net=on:$lines\"; fi",
        );
    }
    let mut args = jail_args(&workdir, access);
    args.push("--".into());
    args.push(SHELL.into());
    args.push("-c".into());
    args.push(script);
    let program = bwrap.display().to_string();
    let capture = util::capture_in(&program, &args, Some(&workdir), Duration::from_secs(20));
    let _ = std::fs::remove_dir_all(&root);
    if capture.timed_out {
        return Err(String::from("bubblewrap did not answer the sandbox check"));
    }
    if let Some(problem) = jail_failure(&capture) {
        return Err(format!("bubblewrap could not start the sandbox: {}", problem));
    }
    let problems = check_lines(&capture.all(), access.net());
    if problems.is_empty() {
        return Ok(());
    }
    Err(problems.join(". "))
}

// Nothing to check where bubblewrap cannot run at all.
#[cfg(not(unix))]
fn probe_the_jail(_access: Access) -> Result<(), String> {
    Err(String::from(
        "bubblewrap is not available on this system, so commands cannot be sandboxed",
    ))
}

// What the answer of the sandbox reports is wrong. An empty answer means the sandbox keeps
// everything it promises.
fn check_lines(text: &str, wants_net: bool) -> Vec<String> {
    let holds = |line: &str| text.lines().any(|seen| seen.trim() == line);
    let mut problems = Vec::new();
    // A file beside the working directory that can still be read is the worst of them: keeping
    // it out is what the sandbox is there for.
    if !holds("hidden=yes") {
        problems.push(String::from(
            "a file outside the working directory was readable inside the sandbox",
        ));
    }
    if !holds("writable=yes") {
        problems.push(String::from(
            "the working directory was not writable inside the sandbox",
        ));
    }
    // Either of the two parts of the host root remaining inside reports the same: the root of
    // the computer was let in. The text is kept as one so the window reports it once.
    if !holds("accounts=hidden") || !holds("logs=hidden") {
        problems.push(String::from(
            "the root of the computer is visible inside the sandbox",
        ));
    }
    if !wants_net && !holds("net=off") {
        problems.push(String::from("the network is not blocked inside the sandbox"));
    }
    problems
}

// Read the arguments of a tool call. The model sometimes writes no JSON at all, so a plain line
// is taken as the command. The second half of the answer is the reason the model gave for the
// command. That reason is no longer requested, but it is still read here, so a model that gives
// one of its own, and a chat written before the change, are shown as they were.
pub fn parse_arguments(raw: &str) -> (String, String) {
    let text = raw.trim();
    if text.is_empty() {
        return (String::new(), String::new());
    }
    // Cut a JSON object out of a fenced block, if the model added one.
    let cleaned = extract_object(text).unwrap_or(text);
    let read = serde_json::from_str::<Value>(cleaned).ok().or_else(|| serde_json::from_str(&mended(cleaned)).ok());
    if let Some(value) = read {
        let command = value
            .get("command")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string();
        let purpose = value
            .get("purpose")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string();
        if !command.trim().is_empty() {
            return (command, purpose);
        }
        // Some models use "cmd" or "shell" instead.
        for key in ["cmd", "shell", "script"] {
            if let Some(alt) = value.get(key).and_then(|c| c.as_str()) {
                if !alt.trim().is_empty() {
                    return (alt.to_string(), purpose);
                }
            }
        }
    }
    // An object that is broken or was cut off is no command. A part of a script must never run as
    // if it were all of it.
    if text.strip_prefix('{').is_some_and(|rest| rest.trim_start().starts_with(['"', '}']) || rest.trim().is_empty()) {
        return (String::new(), String::new());
    }
    // Not JSON. Take the text itself, without a code fence.
    (without_fence(text), String::new())
}

// The text without the code fence a model put around it.
fn without_fence(text: &str) -> String {
    let mut plain = text.trim();
    for fence in ["```json", "```bash", "```shell", "```sh", "```", "~~~"] {
        plain = plain.strip_prefix(fence).unwrap_or(plain).trim_start();
        plain = plain.strip_suffix(fence).unwrap_or(plain).trim_end();
    }
    plain.to_string()
}

// The text of an object with what small models get wrong in a script put right: a line break or a
// tab that stands in a text as it is, and a backslash of the shell that was not doubled.
fn mended(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(one) = chars.next() {
        match one {
            '"' => {
                quoted = !quoted;
                out.push(one);
            }
            '\n' if quoted => out.push_str("\\n"),
            '\r' if quoted => out.push_str("\\r"),
            '\t' if quoted => out.push_str("\\t"),
            '\\' if quoted => {
                out.push('\\');
                match chars.peek() {
                    Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't' | 'u') => out.extend(chars.next()),
                    _ => out.push('\\'),
                }
            }
            _ => out.push(one),
        }
    }
    out
}

// Read the arguments of a call that is still being written. The model sends them piece by
// piece, so the object is often not finished, a quote is left open, and the last marker of an
// escape has no word behind it yet. What is there of a text is given back, and nothing is
// created up of what is not there. The answer is the command and the purpose, as
// `parse_arguments` gives them.
pub fn partial_arguments(raw: &str) -> (String, String) {
    let text = raw.trim_start();
    let command = partial_text(text, "command");
    let purpose = partial_text(text, "purpose");
    if !command.is_empty() || !purpose.is_empty() {
        return (command, purpose);
    }
    // Nothing of a named part has come. A model that writes the command with no markers of JSON
    // at all is answered with the line so far. Text that open an object is no command, and say
    // nothing of one yet.
    if text.is_empty() || text.starts_with('{') {
        return (String::new(), String::new());
    }
    (without_fence(text), String::new())
}

// The text of one named part of an object that may not be finished. The name is searched for,
// and the text behind it is read to the closing marker, or to the end of what has arrive so
// far. A part this page does not know, or a number where a text was searched for, gives
// nothing. Every tool that lets the user watch a call being written reads its own part out with
// this.
pub fn partial_text(text: &str, wanted: &str) -> String {
    let key = format!("\"{}\"", wanted);
    let Some(at) = text.find(&key) else {
        return String::new();
    };
    let head = text[at + key.len()..].trim_start();
    // The name of a part is worth nothing without the marker of a value behind it, and a value
    // of no quotes is no text.
    let Some(after) = head.strip_prefix(':') else {
        return String::new();
    };
    let Some(value) = after.trim_start().strip_prefix('"') else {
        return String::new();
    };
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            // The part is finished.
            break;
        }
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        // A marker of something the model meant to finish. Without the character behind it
        // there is nothing to give back, and what comes after it cannot be read either, so the
        // rest is left for the next look.
        let Some(next) = chars.next() else { break };
        match next {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' | 'f' => {}
            'u' => {
                let mut hex = String::new();
                for _ in 0..4 {
                    match chars.next() {
                        Some(digit) if digit.is_ascii_hexdigit() => hex.push(digit),
                        _ => return out,
                    }
                }
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(letter) => out.push(letter),
                    None => return out,
                }
            }
            // The markers of a quote, a backslash and a slash mean the character itself.
            '"' | '\\' | '/' => out.push(next),
            // No marker of JSON, so the backslash is one of the text.
            other => out.extend(['\\', other]),
        }
    }
    out
}

// All of a call that is being written, shown part by part. Every part of the object that has
// arrive is on a line of its own under the name of it, and a part that is still open gives what
// has come so far. A part that holds a list or another object is given as the JSON of it so
// far, so the user watches the call grow instead of watching an empty block.
//
// This is the back of the live writing of the tool blocks. A tool whose text is worth showing
// in another form, such as the command of a terminal run or the text of a new file, records it
// itself; every other tool is shown with this.
pub fn live_arguments(raw: &str) -> String {
    let letters: Vec<char> = raw.trim_start().chars().collect();
    let mut at = match letters.iter().position(|one| *one == '{') {
        Some(place) => place + 1,
        None => return String::new(),
    };
    let mut out: Vec<String> = Vec::new();
    loop {
        at = rest_of_space(&letters, at);
        if at >= letters.len() {
            break;
        }
        match letters[at] {
            '}' => break,
            ',' => {
                at += 1;
                continue;
            }
            _ => {}
        }
        if letters[at] != '"' {
            break;
        }
        let (name, after) = match read_quoted(&letters, at) {
            Some(made) => made,
            None => break,
        };
        let colon = rest_of_space(&letters, after);
        if colon >= letters.len() {
            out.push(format!("{}:", name));
            break;
        }
        if letters[colon] != ':' {
            at = after;
            continue;
        }
        let place = rest_of_space(&letters, colon + 1);
        if place >= letters.len() {
            out.push(format!("{}:", name));
            break;
        }
        let (value, next) = read_value(&letters, place);
        out.push(format!("{}: {}", name, value));
        if next <= place {
            break;
        }
        at = next;
    }
    out.join("\n")
}

// The place the text go on from, past the spaces of the JSON.
fn rest_of_space(letters: &[char], mut at: usize) -> usize {
    while at < letters.len() && letters[at].is_whitespace() {
        at += 1;
    }
    at
}

// The text of a quoted part, and the place after its closing marker. A part the model has not
// shut yet gives what has come.
fn read_quoted(letters: &[char], at: usize) -> Option<(String, usize)> {
    let mut read = at + 1;
    let mut out = String::new();
    while read < letters.len() {
        let ch = letters[read];
        if ch == '"' {
            return Some((out, read + 1));
        }
        if ch != '\\' {
            out.push(ch);
            read += 1;
            continue;
        }
        let Some(next) = letters.get(read + 1) else {
            return Some((out, read + 1));
        };
        match next {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' | 'f' => {}
            other => out.push(*other),
        }
        read += 2;
    }
    Some((out, read))
}

// The value that is at a place, and the place after it. Text give their own text; a list or an
// object gives the JSON of it as far as it has come, and the rest gives what is there.
fn read_value(letters: &[char], at: usize) -> (String, usize) {
    match letters[at] {
        '"' => match read_quoted(letters, at) {
            Some((words, next)) => (words, next),
            None => (String::new(), at + 1),
        },
        open @ ('{' | '[') => {
            let close = match open {
                '{' => '}',
                _ => ']',
            };
            let mut depth = 0usize;
            let mut read = at;
            let mut inside = false;
            while read < letters.len() {
                let ch = letters[read];
                if inside {
                    if ch == '\\' {
                        read += 1;
                    } else if ch == '"' {
                        inside = false;
                    }
                    read += 1;
                    continue;
                }
                match ch {
                    '"' => inside = true,
                    one if one == open => depth += 1,
                    one if one == close => {
                        depth -= 1;
                        if depth == 0 {
                            return (slice(&letters, at, read + 1), read + 1);
                        }
                    }
                    _ => {}
                }
                read += 1;
            }
            // The model has not shut it yet. Everything from here is the part.
            (slice(&letters, at, letters.len()), letters.len())
        }
        _ => {
            let mut read = at;
            while read < letters.len() && !matches!(letters[read], ',' | '}' | ']') {
                read += 1;
            }
            (slice(&letters, at, read).trim().to_string(), read)
        }
    }
}

// The text of a place in the characters of the call.
fn slice(letters: &[char], from: usize, to: usize) -> String {
    letters[from..to.max(from)].iter().collect()
}

// Return the part between the first brace and the matching one.
pub fn extract_object(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, byte) in bytes.iter().enumerate().skip(start) {
        if in_string {
            if escaped {
                escaped = false;
            } else if *byte == b'\\' {
                escaped = true;
            } else if *byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start..=index]);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_loop_that_would_wait_for_itself_does_not_run() {
        let room = std::env::temp_dir().join(format!("natter-selfwait-{}", std::process::id()));
        let made = run("touch ran; while pgrep -f \"embed-head\" >/dev/null; do sleep 1; done", &room, false, Access::default(), Duration::from_secs(20));
        assert!(!made.ok && !made.timed_out && made.output.contains("would find itself"), "{}", made.output);
        assert!(!room.join("ran").exists());
        let _ = std::fs::remove_dir_all(&room);
    }

    // The arguments are checked without running anything, so the form of the sandbox is watched
    // even on a computer without bubblewrap.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_jail_starts_from_an_empty_root() {
        let args = jail_args(Path::new("/work/somewhere"), Access::default());
        let text = args.join("\n");
        // The root of the sandbox is its own empty space, and the root of the host is never
        // put in.
        assert!(text.contains("--tmpfs\n/\n"));
        assert!(!text.contains("--ro-bind\n/\n/\n"));
        assert!(!text.contains("--bind\n/\n/\n"));
        // The sandbox boundaries of the sandbox.
        for mark in [
            "--unshare-all",
            "--unshare-user",
            "--disable-userns",
            "--die-with-parent",
            "--new-session",
        ] {
            assert!(text.contains(mark), "the sandbox lost {}", mark);
        }
        // The working directory is the one place that may be written, and it is the place the
        // command starts in.
        assert!(text.contains("--bind\n/work/somewhere\n/work/somewhere\n"));
        assert!(text.contains("--chdir\n/work/somewhere"));
        // `/tmp` is a directory of the working directory and not a space of the sandbox, so
        // no `tmpfs` is above it.
        assert!(text.contains("--bind\n/work/somewhere/tmp\n/tmp\n"));
        assert!(!text.contains("--tmpfs\n/tmp\n"));
        // No private file of the computer is proposed. The one place outside that is shown, and
        // to read only, holds the files of the skills, and it may lie below the home folder.
        let ready = crate::skills::files_dir().display().to_string();
        let shown = format!("--ro-bind-try\n{ready}\n{ready}\n");
        assert_eq!(text.matches(&ready).count(), 2, "the files of the skills are shown once, and to read only");
        let text = text.replace(&shown, "");
        assert!(!text.contains(&ready));
        for forbidden in ["/etc/shadow", "/etc/ssh", "/etc/machine-id", "/home"] {
            assert!(!text.contains(forbidden), "the sandbox proposes {}", forbidden);
        }
    }

    // A command that fetches a page has to read the bundle of the certificates, and the file
    // that shows how to read it, or it answers with a broken bundle and nothing is left to it
    // but to trust nothing. A bundle that is a marker for a file kept elsewhere, which is how
    // Arch and Fedora write it, is proposed under the name of the file it leads to, so the
    // marker in the sandbox still leads somewhere.
    #[test]
    fn the_jail_offers_the_bundle_of_the_certificates() {
        let args = jail_args(Path::new("/work/somewhere"), Access::default());
        let text = args.join("\n");
        for part in [
            "/etc/ssl/certs/ca-certificates.crt",
            "/etc/ssl/cert.pem",
            "/etc/ssl/openssl.cnf",
            "/etc/pki/tls/certs/ca-bundle.crt",
            "/var/lib/ca-certificates",
        ] {
            let place = Path::new(part);
            if !stands_as_a_mark(place) {
                assert!(
                    text.contains(&format!("--ro-bind-try\n{}\n{}\n", part, part)),
                    "the sandbox keeps {} out",
                    part
                );
                continue;
            }
            let Ok(whole) = place.real() else { continue };
            let stood = whole.display().to_string();
            assert!(
                text.contains(&format!("--ro-bind-try\n{}\n{}\n", stood, stood)),
                "the sandbox keeps the target of {} out: {}",
                part,
                stood
            );
        }
    }

    // No mount of the sandbox may be made on a marker that is inside a directory of the
    // sandbox, for bubblewrap refuses it and the whole sandbox cannot start. That is how the
    // sandbox of this branch came to nothing on the systems that write their bundle of the
    // certificates as a marker.
    #[test]
    fn no_mount_of_the_jail_is_made_on_a_mark() {
        let args = jail_args(Path::new("/work/somewhere"), Access::default());
        let mut at = 0;
        while at < args.len() {
            if !FOLDER_MARKS.contains(&args[at].as_str()) {
                at += 1;
                continue;
            }
            let dest = args[at + 2].clone();
            assert!(
                !(stands_as_a_mark(Path::new(&dest)) && folder_in_the_jail(&args[..at], &dest)),
                "the sandbox was set to mount on the marker {}",
                dest
            );
            at += 3;
        }
    }

    // The directories of the computer that are in the sandbox are extracted from the arguments
    // built so far, so a name is known to be there already. A folder that is a marker in the
    // sandbox, as `/bin` is, and the empty `/etc` made manually are not folders of the
    // computer, and hold nothing of it.
    #[test]
    fn the_folders_of_the_jail_are_read_out_of_the_arguments() {
        let args: Vec<String> = [
            "--unshare-all",
            "--tmpfs",
            "/",
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/bin",
            "/bin",
            "--dir",
            "/etc",
            "--ro-bind-try",
            "/etc/ssl/certs",
            "/etc/ssl/certs",
            "--ro-bind-try",
            "/etc/passwd",
            "/etc/passwd",
        ]
        .iter()
        .map(|one| String::from(*one))
        .collect();
        assert!(folder_in_the_jail(&args, "/etc/ssl/certs/ca-certificates.crt"));
        assert!(folder_in_the_jail(&args, "/usr/share/ca-certificates/ca.p12"));
        assert!(!folder_in_the_jail(&args, "/etc/ssl/openssl.cnf"));
        assert!(!folder_in_the_jail(&args, "/etc/passwd"));
        assert!(!folder_in_the_jail(&args, "/bin/sh"));
    }

    // A bundle that is a marker for a file kept elsewhere is not put into the sandbox under the
    // name of the marker when the directory of the marker is in the sandbox, for the marker
    // came into the sandbox with its folder and bubblewrap will not mount on it. The target of
    // the marker is mounted under its own name instead.
    #[cfg(unix)]
    #[test]
    fn the_jail_never_mounts_on_a_mark() {
        let room = room_of("mark").real().expect("the room of the test");
        let certs = room.join("certs");
        let kept = room.join("kept");
        std::fs::create_dir_all(&certs).unwrap();
        std::fs::create_dir_all(&kept).unwrap();
        let bundle = kept.join("ca-bundle.trust.crt");
        std::fs::write(&bundle, "TRUSTED").unwrap();
        let mark = certs.join("ca-certificates.crt");
        std::os::unix::fs::symlink(&bundle, &mark).unwrap();
        let mark = mark.display().to_string();
        let bundle = bundle.display().to_string();
        let certs = certs.display().to_string();
        let kept = kept.display().to_string();

        // The directory of the marker is out of the sandbox, so nothing is in the way of the
        // name and bubblewrap follows the marker to the bytes.
        let mut out: Vec<String> = Vec::new();
        push_read_only(&mut out, &mark);
        assert_eq!(
            out,
            [String::from("--ro-bind-try"), mark.clone(), mark.clone()],
            "a marker outside a directory of the sandbox goes in under its own name"
        );

        // The directory of the marker is in the sandbox, and the marker is in it: no argument
        // names the marker, and the target of the marker is mounted as a whole.
        let mut out: Vec<String> =
            vec![String::from("--ro-bind-try"), certs.clone(), certs.clone()];
        push_read_only(&mut out, &mark);
        assert!(
            !out.iter().any(|one| one == &mark),
            "the sandbox was set to mount on the marker: {:?}",
            out
        );
        assert_eq!(
            out[3..],
            [String::from("--ro-bind-try"), bundle.clone(), bundle.clone()],
            "the target of the marker was not mounted under its own name"
        );

        // The item the marker leads to came into the sandbox with its own folder, so nothing at
        // all is added for it.
        let mut out: Vec<String> = vec![
            String::from("--ro-bind-try"),
            certs.clone(),
            certs.clone(),
            String::from("--ro-bind-try"),
            kept.clone(),
            kept,
        ];
        let before = out.len();
        push_read_only(&mut out, &mark);
        assert_eq!(out.len(), before, "an item of the sandbox was mounted again");
        let _ = std::fs::remove_dir_all(&room);
    }

    // The sandbox of a chat whose bundle of the certificates is a marker for a file kept
    // elsewhere, which is how Arch and Fedora write it. The sandbox starts, and the bytes of
    // the bundle come through the marker. On those systems the sandbox could not start at all,
    // and no command of the sandbox ran.
    #[cfg(unix)]
    #[test]
    fn the_jail_starts_when_the_bundle_is_a_mark() {
        if let Err(problem) = jail_check() {
            eprintln!("the sandbox of this box is not usable: {}", problem);
            return;
        }
        let room = room_of("bundle").real().expect("the room of the test");
        let certs = room.join("etc/ssl/certs");
        let kept = room.join("etc/ca-certificates/extracted");
        std::fs::create_dir_all(&certs).unwrap();
        std::fs::create_dir_all(&kept).unwrap();
        let bundle = kept.join("ca-bundle.trust.crt");
        std::fs::write(&bundle, "TRUSTED-BYTES\n").unwrap();
        let mark = certs.join("ca-certificates.crt");
        std::os::unix::fs::symlink(&bundle, &mark).unwrap();
        // The arguments of the sandbox of a chat, with the directories of the test put in as
        // the sandbox puts in the directories of a computer: the directory of the certificates
        // first, and the bundle by its name after it.
        let mut args: Vec<String> = [
            "--unshare-all",
            "--unshare-user",
            "--disable-userns",
            "--die-with-parent",
            "--new-session",
            "--hostname",
            JAIL_HOSTNAME,
            "--tmpfs",
            "/",
        ]
        .iter()
        .map(|one| String::from(*one))
        .collect();
        for path in PROGRAM_PATHS.iter().chain(EXTRA_PROGRAM_PATHS.iter()) {
            push_program_path(&mut args, Path::new(path));
        }
        args.extend_from_slice(&[
            String::from("--dev"),
            String::from("/dev"),
            String::from("--dir"),
            String::from("/etc"),
        ]);
        push_read_only(&mut args, &certs.display().to_string());
        push_read_only(&mut args, &mark.display().to_string());
        args.extend_from_slice(&[
            String::from("--"),
            String::from(SHELL),
            String::from("-c"),
            format!("cat '{}'", mark.display()),
        ]);
        let bwrap = bwrap_path().expect("bubblewrap stands on this box");
        let made = util::capture(&bwrap.display().to_string(), &args, Duration::from_secs(20));
        let _ = std::fs::remove_dir_all(&room);
        assert!(made.ok, "the sandbox did not start: {}", made.err);
        assert!(
            made.out.contains("TRUSTED-BYTES"),
            "the bundle did not come through the marker: {} / {}",
            made.out,
            made.err
        );
    }

    // The rules of Java are under /etc on the systems that put their programs under /usr. They
    // are extracted from that root, and three items are left out: a program that is a marker
    // for a place elsewhere, a `security` folder that is such a marker, and `management/`,
    // which holds the text of the console.
    #[cfg(unix)]
    #[test]
    fn the_rules_of_java_are_read_out_of_their_root() {
        static TURN: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "autumn-natter-java-rules-{}-{}",
            std::process::id(),
            TURN.fetch_add(1, Ordering::SeqCst)
        ));
        let home = root.join("java-21-openjdk");
        std::fs::create_dir_all(home.join("security/policy")).unwrap();
        std::fs::write(home.join("security/java.security"), "rules").unwrap();
        std::fs::write(home.join("net.properties"), "network").unwrap();
        std::fs::write(home.join("jvm-amd64.cfg"), "flags").unwrap();
        std::fs::write(home.join("psfont.properties.ja"), "fonts").unwrap();
        std::fs::write(home.join("notes.txt"), "words").unwrap();
        std::fs::create_dir_all(home.join("management")).unwrap();
        std::fs::write(home.join("management/jmxremote.password"), "SECRET").unwrap();
        // A Java that is a marker for a place elsewhere, and a `security` folder that is such a
        // marker.
        std::fs::create_dir_all(root.join("elsewhere/thing")).unwrap();
        std::fs::create_dir_all(root.join("java-mock")).unwrap();
        std::os::unix::fs::symlink("../elsewhere/thing", root.join("java-mark")).unwrap();
        std::os::unix::fs::symlink("../elsewhere", root.join("java-mock/security")).unwrap();
        // A program of another type, with a directory of rules of its own.
        std::fs::create_dir_all(root.join("python-3/security")).unwrap();
        let found: Vec<String> = java_rules(&root)
            .iter()
            .map(|one| one.strip_prefix(&root).unwrap().display().to_string())
            .collect();
        assert_eq!(
            found,
            vec![
                "java-21-openjdk/jvm-amd64.cfg",
                "java-21-openjdk/net.properties",
                "java-21-openjdk/security",
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    // bubblewrap leaves the command unrun when the sandbox cannot be made. That is
    // distinguished from a command that ran and failed.
    #[test]
    fn the_failure_of_a_jail_is_told_from_a_failing_command() {
        let made = |out: &str, err: &str, code: i32| util::Capture {
            ok: code == 0,
            code,
            out: out.to_string(),
            err: err.to_string(),
            timed_out: false,
        };
        // A sandbox that could not be made.
        let unmade = made("", "bwrap: Creating new namespace failed: Operation not permitted", 1);
        assert!(jail_failure(&unmade).is_some());
        // A command that ran and failed. Its own text is in the output.
        let failed = made("nothing here", "", 2);
        assert!(jail_failure(&failed).is_none());
        // A command that printed a line to the error output and nothing else.
        let noisy = made("", "cat: no such file", 1);
        assert!(jail_failure(&noisy).is_none());
        // A command that ran out of time is never a sandbox that failed to start.
        let late = util::Capture {
            ok: false,
            code: -1,
            out: String::new(),
            err: String::from("bwrap: something"),
            timed_out: true,
        };
        assert!(jail_failure(&late).is_none());
    }

    // The places of the check are named in a line of the shell, and a directory of the computer
    // may carry a marker of quoting in its name.
    #[test]
    fn a_place_of_the_check_is_named_safely() {
        assert_eq!(shell_quote("/tmp/work"), "'/tmp/work'");
        assert_eq!(shell_quote("/home/o'brien/work"), r#"'/home/o'\''brien/work'"#);
        // The text of the check keeps their form when a name holds a space.
        let line = format!("if [ -r {} ]; then echo yes; fi", shell_quote("/tmp/a b/c"));
        assert_eq!(line, "if [ -r '/tmp/a b/c' ]; then echo yes; fi");
    }

    // The text the sandbox writes back are read for what is wrong with it.
    #[test]
    fn the_answer_of_the_check_is_read() {
        let good = "hidden=yes\nwritable=yes\naccounts=hidden\nlogs=hidden\nnet=off\n";
        assert!(check_lines(good, false).is_empty());
        // A file outside the working directory that can be read is the worst of them.
        let bad = good.replace("hidden=yes", "hidden=no");
        let problems = check_lines(&bad, false);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("outside the working directory"));
        // The root of the computer got in, and the network was left on. Two of the five lines
        // remain wrong, and they are informed as two errors.
        let worse = good
            .replace("logs=hidden", "logs=seen")
            .replace("net=off", "net=on:7");
        assert_eq!(check_lines(&worse, false).len(), 2);
        // The root seen in both halves is still one error of one type.
        let both = good.replace("logs=hidden", "logs=seen").replace(
            "accounts=hidden",
            "accounts=seen",
        );
        assert_eq!(check_lines(&both, false).len(), 1);
        // Nothing at all is not a good sandbox.
        assert_eq!(check_lines("", false).len(), 4);
        // A sandbox that was requested the network is not faulted for having it.
        let open = "hidden=yes\nwritable=yes\naccounts=hidden\nlogs=hidden\n";
        assert!(check_lines(open, true).is_empty());
        assert_eq!(check_lines(open, false).len(), 1);
    }

    // The three settings of the sandbox remain off, and the network is opened by an install or
    // a fetch as much as by its own switch.
    #[test]
    fn every_part_of_the_access_stands_off() {
        let off = Access::default();
        assert!(!off.network && !off.pip && !off.fetch);
        assert!(!off.net());
        // Either of the two that need the network lets it through.
        assert!(Access { pip: true, ..Access::default() }.net());
        assert!(Access { fetch: true, ..Access::default() }.net());
        assert!(Access { network: true, ..Access::default() }.net());
    }

    // The sandbox of a chat that may reach the web keeps every other sandbox boundary, and the
    // network namespace is the one it does not unshare.
    #[test]
    fn a_jail_with_the_network_names_the_walls_one_by_one() {
        let open = jail_args(
            Path::new("/work/somewhere"),
            Access { network: true, pip: true, fetch: false },
        );
        let text = open.join("\n");
        assert!(!text.contains("--unshare-all"), "the network must be skipped");
        for mark in [
            "--unshare-user",
            "--unshare-ipc",
            "--unshare-pid",
            "--unshare-uts",
            "--unshare-cgroup",
            "--disable-userns",
        ] {
            assert!(text.contains(mark), "the sandbox lost {}", mark);
        }
        // Without the install the path is the path it always was, and pip is given nothing.
        let plain = jail_args(Path::new("/work/somewhere"), Access::default());
        let words = plain.join("\n");
        assert!(!words.contains(".venv"));
        assert!(!words.contains("PIP_BREAK_SYSTEM_PACKAGES"));
        assert!(words.contains("--unshare-all"));
    }

    // An install goes into the Python environment of the chat, so the path of the programs
    // starts in that environment and pip is informed where it is. The program makes the
    // environment itself, so this test plants one and asks that the sandbox is informed of it.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_install_goes_into_the_environment_of_the_chat() {
        let room = std::env::temp_dir().join(format!(
            "autumn-natter-venv-{}-{}",
            std::process::id(),
            TURN_OF_TEST.fetch_add(1, Ordering::SeqCst)
        ));
        let workdir = room.join("work");
        let programs = venv_dir(&workdir).join("bin");
        std::fs::create_dir_all(&programs).unwrap();
        std::fs::write(programs.join("pip"), "").unwrap();
        let pip = Access { pip: true, ..Access::default() };
        let text = jail_args(&workdir, pip).join("\n");
        let bin = venv_dir(&workdir).display().to_string();
        let stood = format!("{}/bin:{}", bin, JAIL_PATH);
        assert!(text.contains(&stood), "MISSING {}", stood);
        assert!(text.contains("PIP_BREAK_SYSTEM_PACKAGES\n1"));
        assert!(text.contains(&format!("VIRTUAL_ENV\n{}\n", bin)));
        let _ = std::fs::remove_dir_all(&room);
    }

    // The commands that fetch, and the commands that install, are known by what they name, and
    // not by all of the line.
    #[test]
    fn a_fetch_and_an_install_are_known_by_their_names() {
        assert!(uses_fetch("wget https://example.com/a.tar"));
        assert!(uses_fetch("curl -sS https://example.com"));
        assert!(uses_fetch("fetch -o out https://example.com"));
        assert!(uses_fetch("ls -la; wget https://example.com"));
        assert!(uses_fetch("cd notes && curl https://example.com > page.html"));
        assert!(uses_fetch("sudo /usr/bin/wget https://example.com"));
        assert!(uses_fetch("echo hello | curl -T - https://example.com"));
        // A note about another command is not the program of one.
        assert!(!uses_fetch("echo wget"));
        assert!(!uses_fetch("grep curl notes.md"));
        assert!(!uses_fetch("cat curling.txt"));
        assert!(!uses_fetch("ls"));

        assert!(uses_pip("pip install requests"));
        assert!(uses_pip("pip3 install --user rich"));
        assert!(uses_pip("python3 -m pip install rich"));
        assert!(uses_pip("PIP_NO_INPUT=1 pip install rich"));
        assert!(uses_pip(".venv/bin/pip install rich"));
        // A read of pip does not write anything.
        assert!(!uses_pip("pip list"));
        assert!(!uses_pip("pip show requests"));
        assert!(!uses_pip("python3 -m pip freeze"));
        assert!(!uses_pip("ls .venv/bin/pip"));
    }

    // A command the chat does not allow is answered before it runs, and the answer reports what
    // to open.
    #[test]
    fn a_command_the_chat_does_not_allow_is_answered_without_running() {
        let off = Access::default();
        let fetch = refused("wget https://example.com", off).expect("the fetch is refused");
        assert!(fetch.contains("wget"));
        // The user is informed what to open, and the model is informed plainly not to try again
        // or to search for another way round it: a refusal that only names the error is read by
        // a model as an item to work round.
        assert!(fetch.contains("menu of the Sandbox badge"));
        assert!(fetch.contains("Do not try the command again"));
        assert!(fetch.contains("only the user can turn it on"));
        let pip = refused("pip install requests", off).expect("the install is refused");
        assert!(pip.contains("Python package installs"));
        assert!(pip.contains("Do not try the command again"));
        // The same commands go through when the chat opened them.
        let open = Access { network: true, pip: true, fetch: true };
        assert!(refused("wget https://example.com", open).is_none());
        assert!(refused("pip install requests", open).is_none());
        // An install does not open the fetch, and a fetch does not open an install.
        let only_fetch = Access { fetch: true, ..Access::default() };
        assert!(refused("pip install requests", only_fetch).is_some());
        let only_pip = Access { pip: true, ..Access::default() };
        assert!(refused("wget https://example.com", only_pip).is_some());
        // A command that needs neither goes through whatever remains off.
        assert!(refused("ls -la", off).is_none());
    }

    // The text handed to the model follow what the chat allows, so the model is not informed
    // there is no network where the user opened one.
    #[test]
    fn the_tool_says_what_the_chat_allows() {
        let off = definition(true, Access::default());
        let said = off["function"]["description"].as_str().unwrap_or("").to_string();
        assert!(said.contains("There is no network access."));
        // With no network at all there is nothing to say of the programs that fetch from it.
        assert!(!said.contains("wget"));
        let online = definition(true, Access { network: true, pip: false, fetch: false });
        assert!(online["function"]["description"].as_str().unwrap_or("").contains("turned off"));
        assert!(!said.contains("pip is on the PATH"));
        // A command in the sandbox finds no other process, and without the network no server of another call.
        assert!(said.contains("only terminal_task does") && said.contains("within one command"));
        let open = definition(true, Access { network: true, pip: true, fetch: true });
        let words = open["function"]["description"].as_str().unwrap_or("").to_string();
        assert!(words.contains("The command may reach the network."));
        assert!(words.contains("pip is on the PATH"));
        assert!(words.contains("only terminal_task does") && !words.contains("within one command"));
        assert!(words.contains("Web downloads with wget, curl and fetch are enabled."));
        assert!(!words.contains("There is no network access."));
    }

    // A chat with the sandbox off runs its commands under the same eye as the tools of the
    // files, with nothing restricted about the folder it starts in. The text handed to the model
    // say the command and the folder, and nothing of a sandbox, of a network or of a program
    // that remains off: such a chat has none of those items to tell, and a model once informed
    // that fetching was turned off left a command it should have run alone.
    #[test]
    fn a_chat_without_the_sandbox_is_told_nothing_of_it() {
        for access in [
            Access::default(),
            Access { network: true, pip: true, fetch: true },
        ] {
            let said = definition(false, access)["function"]["description"]
                .as_str()
                .unwrap_or("")
                .to_string();
            assert!(said.contains("Run one shell command"), "{}", said);
            assert!(said.contains("the working directory of the chat"), "{}", said);
            for forbidden in ["sandbox", "network", "wget", "curl", "pip"] {
                assert!(
                    !said.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|word| word == forbidden),
                    "a chat with no sandbox is informed of {}: {}",
                    forbidden,
                    said
                );
            }
        }
    }

    static TURN_OF_TEST: AtomicUsize = AtomicUsize::new(0);

    // The directory of a test, made under the temp folder of the computer and removed again.
    // The tests take turns from a counter, so two of them never work in one directory.
    fn room_of(name: &str) -> PathBuf {
        let place = std::env::temp_dir().join(format!(
            "autumn-natter-ca-{}-{}-{}",
            std::process::id(),
            TURN_OF_TEST.fetch_add(1, Ordering::SeqCst),
            name
        ));
        let _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(&place).expect("the room of the test could not be made");
        place
    }

    // The sandbox of this computer, run for real. A box without bubblewrap, or with user
    // namespaces switched off, reports what it found and passes at once.
    #[cfg(unix)]
    #[test]
    fn the_jail_hides_the_machine() {
        if let Err(problem) = jail_check() {
            eprintln!("the sandbox of this box is not usable: {}", problem);
            return;
        }
        let room = std::env::temp_dir().join(format!(
            "autumn-natter-jail-test-{}-{}",
            std::process::id(),
            TURN_OF_TEST.fetch_add(1, Ordering::SeqCst)
        ));
        let workdir = room.join("work");
        std::fs::create_dir_all(&workdir).unwrap();
        std::fs::write(room.join("secret"), "NOT-FOR-A-SANDBOX").unwrap();
        // A file beside the working directory of the chat, and the directory above it, and the
        // logs of the computer: none of them may be read from inside. The path to the working
        // directory of the chat is empty in the sandbox, so only a directory of the computer that no
        // chat is ever filed in is checked here.
        let out = run(
            &format!(
                "cat '{}'; cat ../secret 2>&1; if [ -e /var/log ]; then echo LOGS-THERE; fi",
                room.join("secret").display()
            ),
            &workdir,
            true,

            Access::default(),

            Duration::from_secs(20),
        );
        assert!(out.sandboxed, "the run said it was not wrapped");
        for hidden in ["NOT-FOR-A-SANDBOX", "LOGS-THERE"] {
            assert!(!out.output.contains(hidden), "{}", out.output);
        }
        // The working directory of the chat may be written, and what is written stays.
        let wrote = run("echo kept > note.txt", &workdir, true, Access::default(), Duration::from_secs(20));
        assert!(wrote.ok, "{}", wrote.output);
        assert_eq!(
            std::fs::read_to_string(workdir.join("note.txt")).unwrap().trim(),
            "kept"
        );
        // The programs of the computer remain read only, so a command cannot put a file among
        // them.
        let system = run(
            "test -w /usr && echo WRITABLE || echo READONLY",
            &workdir,
            true,

            Access::default(),

            Duration::from_secs(20),
        );
        assert!(system.output.contains("READONLY"), "{}", system.output);
        // A command starts in the working directory of the chat. What it writes beside that
        // directory is written in the sandbox, and never on the computer.
        let place = run("pwd", &workdir, true, Access::default(), Duration::from_secs(20));
        assert_eq!(place.output.trim(), jail_workdir(&workdir));
        let beside = run(
            "echo nope > ../secret 2>/dev/null; echo tried",
            &workdir,
            true,

            Access::default(),

            Duration::from_secs(20),
        );
        assert!(beside.ok, "{}", beside.output);
        assert_eq!(
            std::fs::read_to_string(room.join("secret")).unwrap(),
            "NOT-FOR-A-SANDBOX"
        );
        // `/tmp` is a directory of the working directory of the chat. The path inside the sandbox is
        // `/tmp`, the file is in `tmp` of the working directory of the chat, and what one command
        // leaves there is seen by the next.
        let left = run(
            "echo gone > \"$TMPDIR/left\"; echo \"$TMPDIR\"",
            &workdir,
            true,

            Access::default(),

            Duration::from_secs(20),
        );
        assert_eq!(left.output.trim(), "/tmp");
        let kept = run(
            "test -e \"$TMPDIR/left\" && echo KEPT || echo GONE",
            &workdir,
            true,

            Access::default(),

            Duration::from_secs(20),
        );
        assert!(kept.output.contains("KEPT"), "{}", kept.output);
        assert!(
            workdir.join("tmp").join("left").is_file(),
            "the file of /tmp was not in the working directory of the chat"
        );
        // A command that is not wrapped records it plainly, and is flagged as not sandboxed, so
        // the window can tell the user.
        let plain = run("cat ../secret 2>&1", &workdir, false, Access::default(), Duration::from_secs(20));
        assert!(!plain.sandboxed);
        assert!(plain.output.contains("NOT-FOR-A-SANDBOX"), "{}", plain.output);
        let _ = std::fs::remove_dir_all(&room);
    }

    // A command that is given less time than it takes is stopped, wrapped and plain. The shell
    // forks the command it was given, and that child holds the output pipes open, so a signal
    // to the shell alone leaves the call waiting for the run to end by itself. The text the
    // command printed before it was stopped return with the answer, and nothing of the run is
    // left going.
    #[cfg(unix)]
    #[test]
    fn a_command_out_of_time_is_stopped_wrapped_and_plain() {
        let workdir = room_of("watch");
        for jailed in [false, true] {
            let kind = if jailed { "wrapped" } else { "plain" };
            if jailed {
                if let Err(problem) = jail_check() {
                    eprintln!("the sandbox of this box is not usable: {}", problem);
                    continue;
                }
            }
            let began = std::time::Instant::now();
            let made = run_watched(
                "echo one; sleep 35; echo two",
                &workdir,
                jailed,
                Access::default(),
                &util::Watch::new(Duration::from_millis(600)),
            );
            let gone = began.elapsed();
            assert!(
                made.timed_out,
                "a {kind} command was not stopped when its time was gone"
            );
            assert!(
                made.output.contains("one"),
                "the words before the end were lost, {kind}: {}",
                made.output
            );
            assert!(
                !made.output.contains("two"),
                "words printed after the end came back, {kind}: {}",
                made.output
            );
            assert!(
                gone < Duration::from_secs(5),
                "a {kind} call was held for {} ms",
                gone.as_millis()
            );
        }
        let _ = std::fs::remove_dir_all(&workdir);
    }

    // The call is requested one item: the command. No reason for the command is requested, so a
    // model may run a command without first writing a line about it, and the text of the
    // definition lead it nowhere near such a line.
    #[test]
    fn the_tool_asks_for_no_reason_of_the_command() {
        let made = definition(true, Access::default());
        let call = made.get("function").expect("the tool is a function");
        assert_eq!(
            call.get("name").and_then(|v| v.as_str()),
            Some(TOOL_NAME),
            "the name of the tool is the one the engine runs"
        );
        let mut keys: Vec<String> = call
            .get("parameters")
            .and_then(|p| p.get("properties"))
            .and_then(|p| p.as_object())
            .expect("the parts of a call are listed")
            .keys()
            .cloned()
            .collect();
        keys.sort();
        assert_eq!(keys, ["background", "command", "input"]);
        let want = call
            .get("parameters")
            .and_then(|p| p.get("required"))
            .and_then(|r| r.as_array())
            .expect("the parts that must come are listed");
        assert_eq!(want, &[json!("command"), json!("background")]);
        // Nothing of a reason is in the text handed to the model.
        let words = made.to_string().to_lowercase();
        assert!(
            !words.contains("purpose"),
            "the definition still requests a purpose: {}",
            made
        );
    }

    // The text of a command is extracted from an object that is not finished, for the model
    // writes it one piece at a time. Nothing is created up of what has not come.
    #[test]
    fn the_words_of_a_command_are_read_while_the_call_is_written() {
        // Nothing has come, and the marker of an object alone is no command.
        assert_eq!(partial_arguments(""), (String::new(), String::new()));
        assert_eq!(partial_arguments("{"), (String::new(), String::new()));
        assert_eq!(
            partial_arguments("{\"comm"),
            (String::new(), String::new())
        );
        // The quote of the command is left open, and the text of it is reads as far as they
        // have come.
        assert_eq!(partial_arguments("{\"command\":\"ls"), ("ls".into(), String::new()));
        assert_eq!(
            partial_arguments("{\"command\":\"ls -la\",\"purpose\":\"see what is"),
            (String::from("ls -la"), String::from("see what is"))
        );
        // All of the call, which is what parse_arguments is given when the answer is over. Both
        // readings answer the same.
        let whole = "{\"command\":\"ls -la\",\"purpose\":\"see what is here\"}";
        assert_eq!(
            partial_arguments(whole),
            parse_arguments(whole)
        );
        assert_eq!(
            partial_arguments(whole),
            (String::from("ls -la"), String::from("see what is here"))
        );
    }

    // The markers a model puts inside the text of a command is reads the same way as
    // `parse_arguments` reads them, and a marker with nothing behind it is left for the next
    // look.
    #[test]
    fn the_marks_inside_a_command_are_read_while_it_is_written() {
        // A quote of the shell, held by a marker. The quote that closes the text of the command
        // has not come yet, and the two markers inside it mean the quotes of the command.
        assert_eq!(
            partial_arguments(r#"{"command":"echo \"hi\""#),
            (String::from("echo \"hi\""), String::new())
        );
        // The same command with the quote of it closed, which is what the model sends a moment
        // later.
        assert_eq!(
            partial_arguments(r#"{"command":"echo \"hi\""}"#),
            (String::from("echo \"hi\""), String::new())
        );
        // A new line inside the command.
        assert_eq!(
            partial_arguments("{\"command\":\"echo a\\nb"),
            (String::from("echo a\nb"), String::new())
        );
        // The marker of a new line came last of all, so the word it brings has not come yet.
        assert_eq!(
            partial_arguments("{\"command\":\"echo a\\"),
            (String::from("echo a"), String::new())
        );
        // Four hexadecimal characters make one letter. Without all four the letter is not
        // known, and what is behind it cannot be read either.
        assert_eq!(
            partial_arguments("{\"command\":\"arrow \\u2192 done"),
            (String::from("arrow \u{2192} done"), String::new())
        );
        assert_eq!(
            partial_arguments("{\"command\":\"arrow \\u21"),
            (String::from("arrow "), String::new())
        );
        // All of the call reads the same as the part of it.
        let whole = r#"{"command":"echo \"hi\""}"#;
        assert_eq!(partial_arguments(whole), parse_arguments(whole));
        assert_eq!(partial_arguments(whole).0, "echo \"hi\"");
    }

    // A model that writes the command with no markers of JSON at all is answered with the line
    // so far, and not with nothing.
    #[test]
    fn a_command_with_no_marks_of_json_is_read_as_a_line() {
        assert_eq!(
            partial_arguments("ls -la"),
            (String::from("ls -la"), String::new())
        );
        assert_eq!(
            partial_arguments("ls -l"),
            (String::from("ls -l"), String::new())
        );
        assert_eq!(
            partial_arguments("```json\ncargo test\n"),
            (String::from("cargo test"), String::new())
        );
        // A number where a text was searched for is no command.
        assert_eq!(
            partial_arguments("{\"command\":5}"),
            (String::new(), String::new())
        );
    }

    // A model that reads a large file with one command is given the whole of what the command
    // printed. The output used to be cut to a few thousand characters, the start of it and the
    // end of it with a line between saying the middle was gone, which left a model reading a
    // file it believed it had read whole. Nothing of a result is cut now: the size of the
    // conversation is dealt with by the handoff summary, which is what it is for.
    #[test]
    fn the_whole_output_of_a_command_comes_back() {
        let workdir = room_of("whole-output");
        // Four thousand lines is near 19 kB of text: twice what the cut kept, and more than the
        // start of it and the end of it put together.
        let made = run_watched(
            if cfg!(windows) { "for /L %i in (1,1,4000) do @echo %i" } else { "seq 1 4000" },
            &workdir,
            false,
            Access::default(),
            &util::Watch::new(Duration::from_secs(30)),
        );
        assert!(made.ok, "the command did not run: {}", made.output);
        assert!(
            !made.output.contains("truncated"),
            "the output was cut: {}",
            made.output
        );
        let lines: Vec<&str> = made.output.lines().collect();
        assert_eq!(lines.len(), 4000, "the output came back part of the way");
        assert_eq!(lines.first().copied(), Some("1"));
        assert_eq!(lines.last().copied(), Some("4000"));
        // The end of a file is what a model is most likely to want after a read of it, so the
        // tail of the output stands where the command put it.
        assert!(
            made.output.trim_end().ends_with("4000"),
            "the end of the output is not there"
        );
        let _ = std::fs::remove_dir_all(&workdir);
    }

    // A command that fetches or installs is found wherever a script keeps it, just as it is
    // found on its own.
    #[test]
    fn a_fetch_and_an_install_are_found_inside_a_script() {
        for command in [
            "if true; then curl https://example.com; fi",
            "if false; then :; elif curl -f https://example.com; then ls; else wget x; fi",
            "if ! curl -sf https://example.com; then echo down; fi",
            "for u in a b; do curl \"$u\"; done",
            "for ((i=0;i<3;i++)); do wget \"x$i\"; done",
            "while ! wget -q x; do sleep 1; done",
            "until curl -s x; do sleep 1; done",
            "case $1 in get) curl x;; esac",
            "case $1 in\n  get)\n    curl x\n    ;;\nesac",
            "get() { curl \"$1\"; }; get https://example.com",
            "function get {\n  wget x\n}\nget",
            "{ curl x; }",
            "( curl x )",
            "x=$(curl x)",
            "echo \"$(curl x)\"",
            "echo \"`curl x`\"",
            "diff <(curl a) b",
            "while read -r l; do echo $l; done < <(curl x)",
            "cat <<EOF\n$(curl x)\nEOF",
            "bash <<'EOF'\ncurl x\nEOF",
            "cat > get.sh <<'EOF'\ncurl x\nEOF\nbash get.sh",
            "bash -c 'curl x'",
            "sh -c \"if true; then curl x; fi\"",
            "eval 'curl x'",
            "nice -n 5 curl x",
            "timeout 5 curl x",
            "echo a | xargs -n1 curl",
            "cmd=curl; $cmd x",
            "cmd=(curl -s x); \"${cmd[@]}\"",
            "for c in 'curl x' ls; do $c; done",
            "find . -name x -exec curl {} \\;",
            "(( 1 << 2 ))\ncurl x",
            "trap 'curl x' EXIT",
            "[[ -f x ]] || curl -o x y",
            "exec curl x",
            "python3 -c \"import os; os.system('curl x')\"",
        ] {
            assert!(uses_fetch(command), "not found: {command}");
        }
        for command in [
            "if ! python3 -c 'import rich'; then pip install rich; fi",
            "for p in rich requests; do pip install \"$p\"; done",
            "for p in rich; do python3 -m pip install $p; done",
            "need() { pip install \"$1\"; }; need rich",
            "case $x in a) pip3 install x;; esac",
            "x=$(pip install y)",
            "bash -c 'pip install x'",
            "xargs pip install < requirements.txt",
            "act=install; pip $act x",
            "bash <<EOF\npip install x\nEOF",
        ] {
            assert!(uses_pip(command), "not found: {command}");
        }
    }

    // Naming one of the programs is no use of it, in a script either.
    #[test]
    fn a_script_that_only_names_a_program_is_let_through() {
        for command in [
            "for t in curl wget git; do command -v \"$t\" >/dev/null && echo \"$t\"; done",
            "tools=(curl wget)\nfor t in \"${tools[@]}\"; do which \"$t\"; done",
            "if command -v curl >/dev/null; then echo yes; fi",
            "case \"$tool\" in\n  curl) echo one ;;\n  wget|fetch) echo two ;;\nesac",
            "for t in curl; do if [[ $t == curl ]]; then echo yes; fi; done",
            "echo \"use:\ncurl x\"",
            "cat > README.md <<'EOF'\nRun this:\n\ncurl https://example.com\npip install x\nEOF",
            "for f in *.txt; do grep -c curl \"$f\"; done",
            "x=curl; echo \"$x\"",
            "# curl x\nls",
        ] {
            assert!(!uses_fetch(command), "found: {command}");
            assert!(!uses_pip(command), "found: {command}");
        }
        assert!(!uses_pip("for p in a b; do pip show \"$p\"; done"));
        assert!(!uses_pip("if pip list | grep -q rich; then echo yes; fi"));
    }

    // Every way of a shell to repeat, to choose and to name something, with what it has to print.
    // The first list is for every shell, the second for bash.
    #[cfg(unix)]
    const SCRIPTS: [(&str, &str); 22] = [
        ("if [ 1 -gt 2 ]; then echo a; elif [ 2 -gt 1 ]; then echo b; else echo c; fi", "b"),
        ("if false\nthen\n  echo a\nelse\n  echo c\nfi", "c"),
        ("case apple.txt in *.md) echo md;; *.txt|*.log) echo text;; *) echo other;; esac", "text"),
        ("case x in\n  y)\n    echo y\n    ;;\n  *)\n    echo rest\n    ;;\nesac", "rest"),
        ("for i in 1 2 3; do echo $i; done", "1\n2\n3"),
        ("for i in 1 2 3 4\ndo\n  [ $i = 2 ] && continue\n  [ $i = 4 ] && break\n  echo $i\ndone", "1\n3"),
        ("i=0; while [ $i -lt 3 ]; do i=$((i+1)); echo $i; done", "1\n2\n3"),
        ("i=3\nuntil [ $i -eq 0 ]\ndo\n  echo $i\n  i=$((i-1))\ndone", "3\n2\n1"),
        ("greet() { echo \"hello $1\"; return 3; }; greet world; echo $?", "hello world\n3"),
        ("twice() {\n  echo $(( $1 * 2 ))\n}\nx=$(twice 21)\necho \"$x\"", "42"),
        ("printf 'a\\nb\\n' | while read -r l; do echo \"<$l>\"; done", "<a>\n<b>"),
        ("while IFS=: read -r a b; do echo \"$b-$a\"; done <<EOF\n1:2\n3:4\nEOF", "2-1\n4-3"),
        ("x=5\ncat <<EOF\n$x $((x+1))\nEOF", "5 6"),
        ("cat <<'EOF'\n$x `ls` \"q\" 'r' \\n\nEOF", "$x `ls` \"q\" 'r' \\n"),
        ("echo \"it's\" 'a \"b\"' \\$HOME 'c\\d' \"\\\"e\\\"\" ä€", "it's a \"b\" $HOME c\\d \"e\" ä€"),
        ("echo $(( (3 + 4) * 2 % 5 ))", "4"),
        ("for a in 1 2; do for b in x y; do if [ $b = x ]; then echo $a$b; fi; done; done", "1x\n2x"),
        ("touch 'one two.tmp' three.tmp; for f in *.tmp; do echo \"[$f]\"; rm \"$f\"; done", "[one two.tmp]\n[three.tmp]"),
        ("x=a.tar.gz; echo ${x%%.*} ${x#*.} ${y:-none}", "a tar.gz none"),
        ("(cd / && pwd); { echo a; echo b; } | sort -r", "/\nb\na"),
        ("set -e; trap 'echo end' EXIT; echo start", "start\nend"),
        ("# a comment, isn't it\necho a # b\n\n\necho c", "a\nc"),
    ];

    #[cfg(unix)]
    const BASH_SCRIPTS: [(&str, &str); 14] = [
        ("for ((i=0; i<3; i++)); do echo $i; done", "0\n1\n2"),
        ("for i in {1..3}; do echo -n $i; done; echo", "123"),
        ("a=(x \"y z\" w); a+=(v); for e in \"${a[@]}\"; do echo \"$e\"; done; echo ${#a[@]}", "x\ny z\nw\nv\n4"),
        ("[[ abc == a* && 5 -gt 3 ]] && echo yes", "yes"),
        ("if [[ v12 =~ ^v([0-9]+)$ ]]; then echo ${BASH_REMATCH[1]}; fi", "12"),
        ("while read -r l; do n=$((n+1)); done < <(printf '1\\n2\\n'); echo $n", "2"),
        ("paste -d- <(printf 'a\\nb\\n') <(printf 'c\\nd\\n')", "a-c\nb-d"),
        ("function f { local x=1; ((x+=2)); echo $x; }; f", "3"),
        ("cat <<< \"here ${HOME:+there}\"", "here there"),
        ("n=0; while true; do ((n++)); ((n==2)) && continue; ((n>4)) && break; echo $n; done", "1\n3\n4"),
        ("x=hello; echo ${x:1:3} ${x/l/L} ${x//l/L}", "ell heLlo heLLo"),
        ("set -o pipefail; false | true; echo $?", "1"),
        ("echo $'a\\tb'; echo \"$0\"", "a\tb\nbash"),
        ("select x in a b; do echo $x; break; done <<< 2 2>/dev/null", "b"),
    ];

    // The shells of this computer that a script is tried in, and whether the sandbox is around it.
    #[cfg(unix)]
    fn tried(command: &str, workdir: &Path, time: Duration, in_sh: bool) -> Vec<(String, Outcome)> {
        let mut out = Vec::new();
        for jailed in [false, true] {
            if jailed && jail_check().is_err() {
                eprintln!("the sandbox of this box is not usable");
                continue;
            }
            let made = run_watched(command, workdir, jailed, Access::default(), &util::Watch::new(time));
            out.push((format!("{} jailed {jailed}", shell(jailed).path), made));
        }
        if in_sh {
            let plain = Shell { path: SHELL.into(), kind: Kind::Plain };
            out.push(("plain sh".into(), run_plain(&plain, command, workdir, None, &util::Watch::new(time))));
        }
        out
    }

    #[cfg(unix)]
    #[test]
    fn a_script_runs_with_its_loops_and_conditions() {
        let workdir = room_of("scripts");
        let mut wrong = Vec::new();
        for (command, wanted) in SCRIPTS.iter().chain(&BASH_SCRIPTS) {
            let for_bash = BASH_SCRIPTS.iter().any(|(one, _)| one == command);
            if for_bash && shell(false).kind == Kind::Plain {
                continue;
            }
            for (kind, made) in tried(command, &workdir, Duration::from_secs(20), !for_bash) {
                if !made.ok || made.output != *wanted {
                    wrong.push(format!("{kind}: {command}\n gave {:?}\n not {wanted:?}", made.output));
                }
            }
        }
        // A list with keys came with bash 4.
        if shell(false).kind == Kind::Bash {
            let made = run("declare -A m=([a]=1 [b]=2)\nfor k in \"${!m[@]}\"; do echo $k=${m[$k]}; done | sort", &workdir, false, Access::default(), Duration::from_secs(20));
            if made.output != "a=1\nb=2" {
                wrong.push(made.output);
            }
        }
        let _ = std::fs::remove_dir_all(&workdir);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    // What went wrong is told with the line it went wrong in, the output up to there and the code.
    #[cfg(unix)]
    #[test]
    fn a_script_that_fails_says_where_and_how() {
        let workdir = room_of("failures");
        let time = Duration::from_secs(20);
        for (kind, made) in tried("echo one\necho two\nif true; then\n  echo three\ndone\necho four", &workdir, time, true) {
            assert!(!made.ok, "{kind}");
            assert!(made.output.starts_with("one\ntwo\n"), "{kind}: {}", made.output);
            // An old bash, as on macOS, counts one less.
            assert!((made.output.contains('5') || made.output.contains("line 4")) && made.output.to_lowercase().contains("syntax error"), "{kind}: {}", made.output);
            assert!(made.output.ends_with("\n(exit code 2)"), "{kind}: {}", made.output);
        }
        for (kind, made) in tried("set -e\nfor i in 1 2 3; do\n  echo $i\n  [ $i -lt 2 ]\ndone", &workdir, time, true) {
            assert_eq!(made.output, "1\n2\n(exit code 1)", "{kind}");
        }
        for (kind, made) in tried("for i in 1 2; do echo $i; done; exit 7", &workdir, time, true) {
            assert_eq!(made.output, "1\n2\n(exit code 7)", "{kind}");
        }
        for (kind, made) in tried("[ 1 = 2 ]", &workdir, time, true) {
            assert_eq!(made.output, "The command failed with exit code 1", "{kind}");
        }
        for (kind, made) in tried("echo a; kill -9 $$; echo b", &workdir, time, true) {
            assert_eq!(made.output, "a\n(exit code 137, killed)", "{kind}");
        }
        for (kind, made) in tried("echo a\nnosuchprogram x\necho b", &workdir, time, true) {
            // The error stands between the two, where it happened.
            let lines: Vec<&str> = made.output.lines().collect();
            assert!(made.ok && lines.len() == 3, "{kind}: {}", made.output);
            assert!(lines[0] == "a" && lines[1].contains("nosuchprogram") && lines[2] == "b", "{kind}: {}", made.output);
        }
        let _ = std::fs::remove_dir_all(&workdir);
    }

    // A loop with no end is stopped with what it printed, and nothing it started is left, whatever
    // group the shell put that into.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_loop_with_no_end_leaves_nothing_behind() {
        let workdir = room_of("endless");
        let scripts = [
            "echo start; while true; do sleep SECONDS; done",
            "echo start\nwhile :\ndo\n  :\ndone",
            "echo start; set -m; sleep SECONDS & sleep SECONDS & while :; do sleep 0.01; done",
            "echo start; (while :; do sleep SECONDS; done) & until false; do sleep SECONDS; done",
            "echo start; f() { sleep SECONDS | cat; f; }; f",
        ];
        std::thread::scope(|scope| {
            for (n, script) in scripts.iter().enumerate() {
                let workdir = &workdir;
                scope.spawn(move || {
                    // The number makes the programs of this test known among all of the computer.
                    let mark = format!("{}{n}", 7_000_000 + std::process::id());
                    let command = script.replace("SECONDS", &mark);
                    for (kind, made) in tried(&command, workdir, Duration::from_millis(700), true) {
                        assert!(made.timed_out && !made.ok, "{kind}: {script}");
                        assert!(made.output.starts_with("start"), "{kind}: {script}: {}", made.output);
                        std::thread::sleep(Duration::from_millis(100));
                        let left: Vec<String> = std::fs::read_dir("/proc")
                            .unwrap()
                            .flatten()
                            .filter_map(|one| std::fs::read(one.path().join("cmdline")).ok())
                            .map(|line| String::from_utf8_lossy(&line).replace('\0', " "))
                            .filter(|line| line.contains(&mark))
                            .collect();
                        assert!(left.is_empty(), "{kind}: {script} left {left:?}");
                    }
                });
            }
        });
        let _ = std::fs::remove_dir_all(&workdir);
    }

    // A script longer than the system takes as one argument runs from a file, which is removed.
    #[cfg(unix)]
    #[test]
    fn a_long_script_runs_as_well() {
        let workdir = room_of("long");
        let lines: String = (0..6_000).map(|n| format!("x=$((x+{n}))\n")).collect();
        let script = format!("x=0\n{lines}if [ $x -gt 5 ]; then echo $x; fi\ncat > made.txt <<'EOF'\n{}\nEOF\nwc -c < made.txt | tr -d ' '", "é".repeat(90_000));
        assert!(script.len() > 200_000);
        for (kind, made) in tried(&script, &workdir, Duration::from_secs(60), true) {
            assert_eq!(made.output, "17997000\n180001", "{kind}");
        }
        for (kind, made) in tried(&format!("{lines}\nfi"), &workdir, Duration::from_secs(60), true) {
            // An old bash, as on macOS, counts one less.
            assert!((made.output.contains("6002") || made.output.contains("6001")) && made.output.ends_with("(exit code 2)"), "{kind}: {}", made.output);
        }
        // Only files count: the sandbox leaves an empty folder there when the working folder is in /tmp.
        let left = std::fs::read_dir(workdir.join("tmp"))
            .map(|all| all.flatten().filter(|one| one.path().is_file()).count())
            .unwrap_or(0);
        assert_eq!(left, 0, "the file of the script is still there");
        let _ = std::fs::remove_dir_all(&workdir);
    }

    // The bash that is there is found, and without one the shell of the system is taken and named.
    #[cfg(unix)]
    #[test]
    fn the_shell_is_the_one_the_model_is_told_of() {
        let none = find_shell([PathBuf::from("/nowhere/bash"), PathBuf::from("bash")].into_iter(), false);
        assert_eq!(none, Shell { path: "/bin/sh".into(), kind: Kind::Plain });
        assert!(none.said().contains("plain sh"));
        let room = room_of("shells");
        let fake = |name: &str, says: &str| {
            use std::os::unix::fs::PermissionsExt;
            let place = room.join(name);
            std::fs::write(&place, format!("#!/bin/sh\necho {says}\n")).unwrap();
            std::fs::set_permissions(&place, std::fs::Permissions::from_mode(0o755)).unwrap();
            place
        };
        let (broken, old, new) = (fake("broken", "''"), fake("old", "3"), fake("new", "5"));
        assert_eq!(find_shell([broken.clone(), old.clone()].into_iter(), false).kind, Kind::OldBash);
        assert_eq!(find_shell([broken.clone(), new.clone(), old.clone()].into_iter(), false).kind, Kind::Bash);
        // The sandbox does not show this folder, so a bash in it is of no use there.
        assert_eq!(find_shell([new, old].into_iter(), true).kind, Kind::Plain);
        let _ = std::fs::remove_dir_all(&room);
        for sandbox in [false, true] {
            let said = definition(sandbox, Access::default())["function"]["description"].as_str().unwrap().to_string();
            assert!(said.starts_with("Run one shell command or a whole ") && said.contains("oops, conditions, functions"), "{said}");
            assert_eq!(said.contains("bash script"), shell(sandbox).name() == "bash", "{said}");
        }
    }

    // A small model writes the line breaks and the backslashes of a script as they are. The script
    // is read all the same, and one that was cut off is not run at all.
    #[test]
    fn a_script_is_read_out_of_a_call_with_mistakes_in_it() {
        let command = |raw: &str| parse_arguments(raw).0;
        let script = "for i in 1 2; do\n\techo \"$i\"\ndone";
        assert_eq!(command(&json!({ "command": script }).to_string()), script);
        assert_eq!(command("{\"command\": \"for i in 1 2; do\n\techo \\\"$i\\\"\ndone\"}"), script);
        assert_eq!(command(r#"{"command": "echo \$x \(a\) \\d \n"}"#), "echo \\$x \\(a\\) \\d \n");
        assert_eq!(partial_arguments(r#"{"command": "echo \$x \(a\) \\d"#).0, "echo \\$x \\(a\\) \\d");
        // A script that came without an object around it is taken whole.
        assert_eq!(command(script), script);
        assert_eq!(command(&format!("```bash\n{script}\n```")), script);
        assert_eq!(command("{ echo a; echo b; } | sort"), "{ echo a; echo b; } | sort");
        for cut in ["{\"command\": \"rm -rf a\nls", "{\"command\": \"for i in 1 2; do", "{", "{\"comm", "{}", "{\"command\": \"echo \"hi\"\"}"] {
            assert_eq!(command(cut), "", "{cut}");
        }
    }

    // The start and the end of an endless output are kept, and never more than fits.
    #[cfg(unix)]
    #[test]
    fn an_endless_output_does_not_fill_the_memory() {
        let workdir = room_of("flood");
        let made = run_watched("i=0; echo first; yes 0123456789012345678901234567890123456789 | head -c 60000000; echo last", &workdir, false, Access::default(), &util::Watch::new(Duration::from_secs(60)));
        assert!(made.ok && made.output.starts_with("first\n") && made.output.ends_with("last"));
        assert!(made.output.contains("MB are left out here.)"));
        assert!(made.output.len() < 45_000_000, "{}", made.output.len());
        let _ = std::fs::remove_dir_all(&workdir);
    }
}
