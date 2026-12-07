// The Blender and Godot servers that come with the program.
//
// Both are servers of an application on this computer, so they are never started by the
// program on its own and a server of them is only added when the user asks for it in the MCP
// tab of the settings.
//
// * Godot answers over HTTP, at the address its own MCP plugin gives (`/mcp` on port 9080). The
//   program only needs the address, so a Godot server is an ordinary `http` server whose address
//   is made from the port.
//
// * Blender is spoken to through the official Blender Lab MCP server, which is a Python program
//   that talks to the add-on in Blender over a local port (9876 at first). Nothing of it is in the
//   program or in the data folder until the user asks for Blender: then a pinned revision of its
//   source is downloaded once, its SHA-256 is checked before a byte of it is opened, only the
//   `.py` files the server needs are taken out of the archive, and a private virtual
//   environment of the data folder gets the Python packages the server imports. Everything
//   is kept in `<data>/mcp/blender`, and a second start reads the cache and downloads nothing.
//   The program never installs or launches Blender.
//
// The server is reached the way every other server is: one look, one process, then let go.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::config;
use crate::util;

// The names of the two servers, which are also their ids and the part of the name of their tools.
pub const BLENDER: &str = "blender";
pub const GODOT: &str = "godot";

// The port each of them listens on at first.
pub const BLENDER_PORT: u32 = 9876;
pub const GODOT_PORT: u32 = 9080;

// The pinned source of the Blender MCP server: the revision, the checksum of its archive, and
// where it is. A download that does not have this checksum is thrown away.
pub const REVISION: &str = "4309a39646e644261624bfcd2bca669b343b7621";
pub const ARCHIVE_SHA256: &str = "acb68eb4beff27a84ba751931745e62f03ad51b7be50b3a924624153b6c38197";

// The most bytes of the archive that are read.
const GREATEST_ARCHIVE: usize = 32 * 1024 * 1024;
// The most bytes of one file taken out of it.
const GREATEST_FILE: usize = 1024 * 1024;

// The five files of the offline documentation, which are large and are of no use to a model that
// has no way to read them.
const EXCLUDED: [&str; 5] = [
    "get_python_api_docs.py",
    "search_api_docs.py",
    "search_manual_docs.py",
    "rst_doc_search.py",
    "rst_parse_docs.py",
];

// The Python packages the server imports, installed into the private environment.
const PACKAGES: [&str; 2] = ["mcp", "pyyaml"];

pub fn archive_url() -> String {
    format!("https://projects.blender.org/api/v1/repos/lab/blender_mcp/archive/{REVISION}.tar.gz")
}

// Whether a name is one of the two built-in servers.
pub fn is_builtin(name: &str) -> bool {
    name == BLENDER || name == GODOT
}

// The name the server wears in the settings and the menu.
pub fn display_name(name: &str) -> &'static str {
    if name == BLENDER { "Blender" } else { "Godot" }
}

// The port the server listens on at first.
pub fn default_port(name: &str) -> u32 {
    if name == BLENDER { BLENDER_PORT } else { GODOT_PORT }
}

// Where Godot is reached: the computer it runs on, which is this one unless an address was given, and
// its port. An IPv6 address goes in brackets, as an address of the web wants.
pub fn godot_address(host: &str, port: u32) -> String {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    let host = if host.is_empty() { LOCAL_HOST } else { host };
    if host.contains(':') {
        format!("http://[{}]:{}/mcp", host, port)
    } else {
        format!("http://{}:{}/mcp", host, port)
    }
}

// ------------------------------------------------------------------ the cache

fn base() -> PathBuf {
    config::paths().data.join("mcp").join("blender")
}

// The folder of the runtime of this revision. The name carries the revision, so a newer one
// never reads the files of an older one.
pub fn runtime_dir() -> PathBuf {
    base().join(format!("{REVISION}-runtime-v1"))
}

fn venv_dir() -> PathBuf {
    base().join("venv")
}

pub fn venv_python() -> PathBuf {
    if cfg!(windows) {
        venv_dir().join("Scripts").join("python.exe")
    } else {
        venv_dir().join("bin").join("python")
    }
}

fn launcher_path() -> PathBuf {
    base().join("launcher.py")
}

pub fn runtime_ready() -> bool {
    runtime_dir().join(".ready").is_file()
}

fn venv_ready() -> bool {
    venv_dir().join(".ready").is_file() && venv_python().is_file()
}

// Whether everything the server needs is on disk.
pub fn ready() -> bool {
    runtime_ready() && venv_ready()
}

// The line that starts the Blender server, and what it is told in its environment. The two are
// only right once `ensure` has made the cache.
pub fn launch_line() -> (String, Vec<String>) {
    (
        venv_python().display().to_string(),
        vec![
            launcher_path().display().to_string(),
            runtime_dir().display().to_string(),
        ],
    )
}

// The address the bridge of the add-on is reached at when none was given: this computer.
pub const LOCAL_HOST: &str = "127.0.0.1";

// Whether an address is a computer's own, which the add-on bridge may be trusted on.
pub fn is_local(host: &str) -> bool {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
    host.is_empty() || host == "localhost" || host == "::1" || host.starts_with("127.")
}

// Whether text is an address a bridge can be reached at: an IP address, or a name of a computer.
// A link, a path, a port written into it and anything with a space are refused.
pub fn valid_host(host: &str) -> bool {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    host.split('.').all(|part| {
        !part.is_empty()
            && part.len() <= 63
            && !part.starts_with('-')
            && !part.ends_with('-')
            && part.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    })
}

// What the Blender server is told in its environment: where the bridge is, which port, and the
// program of Blender for the tools that start one on this computer. An address that was not given
// is this computer's.
pub fn blender_env(host: &str, port: u32, path: &str) -> Vec<(String, String)> {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    vec![
        (String::from("BLENDER_MCP_HOST"), if host.is_empty() { String::from(LOCAL_HOST) } else { host.to_string() }),
        (String::from("BLENDER_MCP_PORT"), port.to_string()),
        (
            String::from("BLENDER_PATH"),
            if path.trim().is_empty() { String::from("blender") } else { path.trim().to_string() },
        ),
    ]
}

// ------------------------------------------------------------------ the download

// Make the cache, or find it made. Nothing is downloaded when it is there.
pub fn ensure() -> Result<(), String> {
    std::fs::create_dir_all(base())
        .map_err(|problem| format!("The folder of the Blender server could not be made: {}", problem))?;
    if !runtime_ready() {
        let data = download(&archive_url())?;
        install_runtime(&data, ARCHIVE_SHA256, &runtime_dir())?;
    }
    if !venv_ready() {
        make_venv()?;
    }
    std::fs::write(launcher_path(), LAUNCHER.as_bytes())
        .map_err(|problem| format!("The launcher of the Blender server could not be written: {}", problem))?;
    Ok(())
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build();
    let response = agent.get(url).call().map_err(|problem| {
        format!("The Blender server could not be downloaded ({}). Check the internet connection and press Check again", problem)
    })?;
    let mut data = Vec::new();
    response
        .into_reader()
        .take(GREATEST_ARCHIVE as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|problem| format!("The Blender server download was cut: {}", problem))?;
    if data.len() > GREATEST_ARCHIVE {
        return Err(String::from("The Blender server download is larger than the limit"));
    }
    Ok(data)
}

// Check the archive, take the files of the server out of it into a staging folder, and put the
// folder in its place. A folder that is there but was never finished is refused, so the files of
// a half made runtime are never run.
pub fn install_runtime(data: &[u8], sha256: &str, target: &Path) -> Result<(), String> {
    let found = format!("{:x}", Sha256::digest(data));
    if !found.eq_ignore_ascii_case(sha256) {
        return Err(String::from("The Blender server download does not have the expected checksum, so it was thrown away"));
    }
    if target.join(".ready").is_file() {
        return Ok(());
    }
    if target.exists() {
        return Err(format!(
            "A half made Blender server is at {}; remove that folder and press Check again",
            target.display()
        ));
    }
    let parent = target.parent().ok_or_else(|| String::from("The runtime has no folder"))?;
    std::fs::create_dir_all(parent).map_err(|problem| problem.to_string())?;
    let staged = parent.join(format!(".install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staged);
    std::fs::create_dir_all(&staged).map_err(|problem| problem.to_string())?;
    let made = extract(data, &staged).and_then(|_| {
        std::fs::write(staged.join(".ready"), sha256.as_bytes()).map_err(|problem| problem.to_string())
    });
    if let Err(problem) = made {
        let _ = std::fs::remove_dir_all(&staged);
        return Err(problem);
    }
    std::fs::rename(&staged, target).map_err(|problem| {
        let _ = std::fs::remove_dir_all(&staged);
        format!("The Blender server could not be put in place: {}", problem)
    })
}

// One entry of a tar file: its name, what kind it is, and its bytes.
struct Entry {
    name: String,
    kind: u8,
    body: Vec<u8>,
}

// Read the entries of an uncompressed tar file: ustar names with their prefix, and the long
// names that a pax (`x`) or GNU (`L`) header carries ahead of the entry they belong to.
fn tar_entries(raw: &[u8]) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    let mut at = 0usize;
    let mut long: Option<String> = None;
    let text = |bytes: &[u8]| -> String {
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).to_string()
    };
    while at + 512 <= raw.len() {
        let head = &raw[at..at + 512];
        if head.iter().all(|b| *b == 0) {
            break;
        }
        let size = usize::from_str_radix(text(&head[124..136]).trim(), 8)
            .map_err(|_| String::from("The archive is damaged: a size is unreadable"))?;
        let kind = head[156];
        let mut name = text(&head[0..100]);
        let prefix = text(&head[345..500]);
        if !prefix.is_empty() {
            name = format!("{}/{}", prefix, name);
        }
        let start = at + 512;
        let end = start.checked_add(size).filter(|e| *e <= raw.len())
            .ok_or_else(|| String::from("The archive is damaged: an entry is cut"))?;
        let body = raw[start..end].to_vec();
        at = start + size.div_ceil(512) * 512;
        match kind {
            b'x' => {
                // Records of the form "<length> <key>=<value>\n".
                for line in String::from_utf8_lossy(&body).lines() {
                    if let Some((_, rest)) = line.split_once(' ') {
                        if let Some(path) = rest.strip_prefix("path=") {
                            long = Some(path.to_string());
                        }
                    }
                }
            }
            b'L' => long = Some(text(&body)),
            b'g' => {}
            _ => {
                if let Some(found) = long.take() {
                    name = found;
                }
                out.push(Entry { name, kind, body });
            }
        }
    }
    Ok(out)
}

// The files of the runtime out of the archive: `blmcp` of the `mcp` folder of the repository, the
// python files and the prompts, with the documentation tools left out and the section of the
// prompts that speaks of them replaced.
fn extract(data: &[u8], target: &Path) -> Result<(), String> {
    let mut raw = Vec::new();
    flate2::read::MultiGzDecoder::new(data)
        .take(GREATEST_ARCHIVE as u64 * 4)
        .read_to_end(&mut raw)
        .map_err(|problem| format!("The Blender server archive could not be read: {}", problem))?;
    for entry in tar_entries(&raw)? {
        let parts: Vec<&str> = entry.name.split('/').filter(|part| !part.is_empty()).collect();
        // <top>/mcp/blmcp/<...>
        if parts.len() < 4 || parts[1] != "mcp" || parts[2] != "blmcp" {
            continue;
        }
        if entry.kind == b'5' {
            continue;
        }
        if parts.contains(&"..") || entry.name.contains('\\') || entry.name.contains(':') || (entry.kind != b'0' && entry.kind != 0) {
            return Err(String::from("The Blender server archive holds an unsafe entry"));
        }
        let relative = parts[2..].join("/");
        let file_name = parts[parts.len() - 1];
        if EXCLUDED.contains(&file_name) {
            continue;
        }
        if !file_name.ends_with(".py") && relative != "blmcp/data/prompts.yml" {
            continue;
        }
        if entry.body.len() > GREATEST_FILE {
            return Err(String::from("A file of the Blender server archive is larger than the limit"));
        }
        let destination = target.join(&relative);
        if let Some(folder) = destination.parent() {
            std::fs::create_dir_all(folder).map_err(|problem| problem.to_string())?;
        }
        std::fs::write(&destination, &entry.body).map_err(|problem| problem.to_string())?;
    }
    if !target.join("blmcp").join("__init__.py").is_file() {
        return Err(String::from("The Blender server archive is incomplete"));
    }
    let prompts = target.join("blmcp").join("data").join("prompts.yml");
    if let Ok(text) = std::fs::read_to_string(&prompts) {
        if let (Some(start), Some(end)) = (text.find("  # Bundled Manuals"), text.find("  # Executing Code")) {
            if start < end {
                let made = format!(
                    "{}  # Documentation\n\n  Offline documentation tools are not installed.\n\n{}",
                    &text[..start],
                    &text[end..]
                );
                std::fs::write(&prompts, made).map_err(|problem| problem.to_string())?;
            }
        }
    }
    Ok(())
}

// The private environment with the packages the server imports. Python 3.10 or newer is
// needed, as the server itself needs it.
fn make_venv() -> Result<(), String> {
    let python = crate::mcp::python();
    let new_enough = util::capture(
        &python,
        &["-c", "import sys; sys.exit(0 if sys.version_info >= (3, 10) else 1)"],
        Duration::from_secs(10),
    );
    if !new_enough.ok {
        return Err(String::from("The Blender server needs Python 3.10 or newer, and this computer has none"));
    }
    let venv = venv_dir();
    let _ = std::fs::remove_dir_all(&venv);
    let made = util::capture(&python, &["-m", "venv", &venv.display().to_string()], Duration::from_secs(120));
    if !made.ok {
        return Err(format!("The environment of the Blender server could not be made: {}", first_line(&made.err)));
    }
    let mut args: Vec<String> = ["-m", "pip", "install", "--disable-pip-version-check", "--quiet"]
        .iter()
        .map(|one| one.to_string())
        .collect();
    args.extend(PACKAGES.iter().map(|one| one.to_string()));
    let installed = util::capture(&venv_python().display().to_string(), &args, Duration::from_secs(600));
    if !installed.ok {
        let _ = std::fs::remove_dir_all(&venv);
        return Err(format!(
            "The packages of the Blender server could not be installed: {}",
            first_line(if installed.err.trim().is_empty() { &installed.out } else { &installed.err })
        ));
    }
    std::fs::write(venv.join(".ready"), PACKAGES.join(" ").as_bytes()).map_err(|problem| problem.to_string())
}

fn first_line(text: &str) -> String {
    text.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("").trim().chars().take(240).collect()
}

// The program that starts the Blender server from the cache, written beside it. It puts the
// runtime on the path and calls the server in the form of a stdio server. The server was written
// for the first line of the `mcp` package; with the second line of it the name of the old module
// is given back by a shim, and the text of a failure is sent to the model as it was.
pub const LAUNCHER: &str = r#"import functools
import sys
import types
from pathlib import Path


def alias_fastmcp():
    try:
        import mcp.server.fastmcp  # noqa: F401
    except ModuleNotFoundError:
        from mcp.server import mcpserver
        from mcp.server.mcpserver.exceptions import ToolError

        class FastMCP(mcpserver.MCPServer):
            def tool(self, *args, **kwargs):
                register = super().tool(*args, **kwargs)

                def decorator(fn):
                    @functools.wraps(fn)
                    def call(*call_args, **call_kwargs):
                        try:
                            return fn(*call_args, **call_kwargs)
                        except Exception as exc:
                            raise ToolError(str(exc)) from exc

                    register(call)
                    return fn

                return decorator

        shim = types.ModuleType("mcp.server.fastmcp")
        shim.FastMCP = FastMCP
        shim.__getattr__ = lambda name: getattr(mcpserver, name)
        sys.modules["mcp.server.fastmcp"] = shim


def main():
    if sys.version_info < (3, 10):
        print("Blender MCP requires Python 3.10 or newer.", file=sys.stderr)
        return 1
    if len(sys.argv) != 2:
        print("Expected the Blender MCP runtime path.", file=sys.stderr)
        return 2
    runtime = Path(sys.argv[1])
    if not (runtime / ".ready").is_file():
        print("The Blender MCP runtime is not downloaded yet.", file=sys.stderr)
        return 1
    sys.path.insert(0, str(runtime))
    alias_fastmcp()
    from blmcp import main as upstream_main

    sys.argv = [str(Path(__file__).resolve()), "--transport", "stdio"]
    return upstream_main()


if __name__ == "__main__":
    raise SystemExit(main())
"#;

#[cfg(test)]
mod tests {
    use super::*;

    // A tar file of the shapes the archive of the server has, made by hand.
    fn tar_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, body) in files {
            let mut head = [0u8; 512];
            head[..name.len()].copy_from_slice(name.as_bytes());
            head[100..107].copy_from_slice(b"0000644");
            let size = format!("{:011o}", body.len());
            head[124..135].copy_from_slice(size.as_bytes());
            head[156] = b'0';
            out.extend_from_slice(&head);
            out.extend_from_slice(body);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
        out.extend_from_slice(&[0u8; 1024]);
        out
    }

    fn gz(raw: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut writer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        writer.write_all(raw).unwrap();
        writer.finish().unwrap()
    }

    fn place(what: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("an-blender-{}-{}", what, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // The runtime takes the python files of `blmcp` and the prompts, leaves the documentation
    // tools and everything else out, and swaps the section of the manuals in the prompts.
    #[test]
    fn the_runtime_is_the_files_of_the_server_and_nothing_more() {
        let prompts = b"head\n  # Bundled Manuals\nbig manual text\n  # Executing Code\nrun it\n";
        let data = gz(&tar_of(&[
            ("blender_mcp/mcp/blmcp/__init__.py", b"def main(): pass\n"),
            ("blender_mcp/mcp/blmcp/tools/run.py", b"x = 1\n"),
            ("blender_mcp/mcp/blmcp/tools/search_api_docs.py", b"docs\n"),
            ("blender_mcp/mcp/blmcp/data/prompts.yml", prompts),
            ("blender_mcp/mcp/blmcp/data/big.bin", b"binary"),
            ("blender_mcp/README.md", b"readme"),
        ]));
        let sha = format!("{:x}", Sha256::digest(&data));
        let target = place("runtime").join("rt");
        install_runtime(&data, &sha, &target).unwrap();
        assert!(target.join(".ready").is_file());
        assert!(target.join("blmcp/__init__.py").is_file());
        assert!(target.join("blmcp/tools/run.py").is_file());
        assert!(!target.join("blmcp/tools/search_api_docs.py").exists());
        assert!(!target.join("blmcp/data/big.bin").exists());
        assert!(!target.join("README.md").exists());
        let text = std::fs::read_to_string(target.join("blmcp/data/prompts.yml")).unwrap();
        assert!(!text.contains("big manual text"), "{text}");
        assert!(text.contains("Offline documentation tools are not installed"), "{text}");
        assert!(text.contains("run it"), "{text}");
        // A second install finds it made.
        install_runtime(&data, &sha, &target).unwrap();
    }

    // A download whose checksum is not the pinned one is refused before anything is written.
    #[test]
    fn a_download_with_another_checksum_is_refused() {
        let data = gz(&tar_of(&[("blender_mcp/mcp/blmcp/__init__.py", b"x")]));
        let target = place("sum").join("rt");
        let problem = install_runtime(&data, ARCHIVE_SHA256, &target).unwrap_err();
        assert!(problem.contains("checksum"), "{problem}");
        assert!(!target.exists());
    }

    // A path that climbs out of the folder is no part of the runtime.
    #[test]
    fn an_unsafe_entry_stops_the_install() {
        let data = gz(&tar_of(&[
            ("blender_mcp/mcp/blmcp/__init__.py", b"x"),
            ("blender_mcp/mcp/blmcp/../../evil.py", b"y"),
        ]));
        let sha = format!("{:x}", Sha256::digest(&data));
        let target = place("evil").join("rt");
        assert!(install_runtime(&data, &sha, &target).is_err());
        assert!(!target.exists(), "nothing is left half made");
    }

    // A long name that sits in a pax header is read as the entry's name.
    #[test]
    fn a_long_name_in_a_pax_header_is_read() {
        let long = format!("blender_mcp/mcp/blmcp/{}/deep.py", "d".repeat(120));
        let record = format!(" path={long}\n");
        let record = format!("{}{}", record.len() + 3, record);
        let mut raw = Vec::new();
        let mut head = [0u8; 512];
        head[..5].copy_from_slice(b"pax.x");
        head[124..135].copy_from_slice(format!("{:011o}", record.len()).as_bytes());
        head[156] = b'x';
        raw.extend_from_slice(&head);
        raw.extend_from_slice(record.as_bytes());
        raw.resize(raw.len().div_ceil(512) * 512, 0);
        raw.extend_from_slice(&tar_of(&[("short.py", b"z = 1")]));
        let entries = tar_entries(&raw).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, long);
    }

    #[test]
    fn the_environment_names_the_bridge() {
        let env = blender_env("", 9999, "  ");
        assert!(env.contains(&(String::from("BLENDER_MCP_HOST"), String::from("127.0.0.1"))));
        assert!(env.contains(&(String::from("BLENDER_MCP_PORT"), String::from("9999"))));
        assert!(env.contains(&(String::from("BLENDER_PATH"), String::from("blender"))));
        assert_eq!(godot_address("", 9080), "http://127.0.0.1:9080/mcp");
        assert_eq!(godot_address("192.168.1.20", 9080), "http://192.168.1.20:9080/mcp");
        assert_eq!(godot_address(" [fd00::5] ", 9080), "http://[fd00::5]:9080/mcp");
        let far = blender_env(" [fd00::5] ", 9876, "");
        assert!(far.contains(&(String::from("BLENDER_MCP_HOST"), String::from("fd00::5"))));
    }

    // Which text is an address a bridge can be at, and which of them are this computer.
    #[test]
    fn an_address_is_an_ip_or_a_name_and_nothing_else() {
        for good in ["192.168.1.20", "10.0.0.5", "fd00::5", "[fe80::1]", "studio-pc", "render.lan", "localhost"] {
            assert!(valid_host(good), "{good}");
        }
        for bad in ["", "  ", "http://10.0.0.5", "10.0.0.5:9876", "a b", "pc/path", "-bad.lan", "a..b", "x;rm"] {
            assert!(!valid_host(bad), "{bad}");
        }
        for near in ["", "127.0.0.1", "localhost", "::1", "[::1]", "127.1.2.3"] {
            assert!(is_local(near), "{near}");
        }
        assert!(!is_local("192.168.1.20") && !is_local("studio-pc"));
    }

    // The real thing, with the network: download the pinned archive, check it, make the
    // environment, and read the tools of the server with no Blender running. It is not run with
    // the others (`cargo test -- --ignored live_blender`); it works in a folder of its own.
    #[test]
    #[ignore = "downloads the pinned Blender MCP archive and installs the mcp package"]
    fn live_blender_runtime_is_made_and_answers() {
        let held = place("live");
        config::set_data_dir(held.clone());
        let started = std::time::Instant::now();
        ensure().expect("the cache is made");
        println!("first ensure: {:?}", started.elapsed());
        assert!(ready());
        assert!(runtime_dir().join("blmcp").join("__init__.py").is_file());
        assert!(!runtime_dir().join("blmcp").join("tools").join("search_api_docs.py").exists());
        let again = std::time::Instant::now();
        ensure().expect("the cache is read");
        println!("second ensure: {:?}", again.elapsed());
        assert!(again.elapsed() < Duration::from_secs(2), "nothing is downloaded the second time");
        let server = crate::mcp::Server {
            id: String::from("blender"),
            name: String::from("Blender"),
            builtin: String::from("blender"),
            port: 59876,
            ..Default::default()
        }
        .clean();
        let tools = crate::mcp::list(&server).expect("the server answers with no Blender running");
        println!("{} tools: {:?}", tools.len(), tools.iter().map(|one| one.name.clone()).collect::<Vec<_>>());
        assert!(!tools.is_empty());
        let _ = std::fs::remove_dir_all(&held);
    }
}
