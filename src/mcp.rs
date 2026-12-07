// Custom MCP servers.
//
// MCP is the Model Context Protocol: a model is informed what a program can do, and the program
// does it when the model asks. The text between the two are JSON-RPC 2.0, and the parts of the
// protocol this program reads are `initialize`, `notifications/initialized`, `tools/list` and
// `tools/call`. The client of the protocol is described at py.sdk.modelcontextprotocol.io.
//
// Three types of server is here.
//
// * `stdio`: a program of this computer that speaks the protocol over its standard input and
//    its standard output. The user names the whole line.
// * `http`: a server on the network, spoken to over Streamable HTTP. One POST of JSON-RPC to
//    one address, and the answer returns as JSON, or as a stream of `data:` lines.
// * `internal`: a server made of text the user pasted into the settings panel. This file writes
//    the plumbing around that text - a small runner that speaks the protocol - and starts the
//    pair as a stdio server. The code the user writes needs nothing but the library that is
//    with Python itself. A new server of that type begins with an example of its own,
//    `TEMPLATE`, which the settings panel puts in the field of the code. The header of that
//    example is written for an AI, so a user may hand all of the field to an AI and get back a
//    server that works.
//
// The tools of a server reach the model under a name of its own: `mcp__<server>__<tool>`, for
// the tools of two servers may share a name, and a name of a tool has to say where the tool
// came from. The name is kept inside the form a chat template allows: letters, digits, the dash
// and the marker below, no more than sixty four characters.
//
// A server is reached for one look and let go again: the connection is opened, the work is
// done, and the process or the session is closed. Nothing of a server is left remaining behind
// a closed window, and a server that hangs is waited for so long and no longer.
//
// A server of any type runs in the program, as the web search and the tools that work on the
// files do. It is never put inside the sandbox of a command, for the sandbox has no network and
// no program of its own to run.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rusqlite::params;

use crate::config;
use crate::db;
use crate::proglog;
use crate::store;
use crate::tools;
use crate::util;

// A server that remains as a program of this computer.
pub const KIND_STDIO: &str = "stdio";
// A server that is on the network.
pub const KIND_HTTP: &str = "http";
// A server made of text the user pasted, run by the program itself.
pub const KIND_INTERNAL: &str = "internal";

// The marker at the header of the name of a tool of a server of this program.
pub const NAME_MARK: &str = "mcp__";

// The marker between the name of a server and the name of a tool of it.
const SEP: &str = "__";

// The longest name of a tool a chat template can read. llama.cpp reads a call out of an answer
// for a name of letters, digits, the dash and the marker below, and nothing longer than this.
pub const GREATEST_NAME: usize = 64;

// The longest part of the name a server is known by. The name of the tool itself has to fit
// within the limit as well.
const GREATEST_SLUG: usize = 20;

// The icons the user may put on a server. The settings panel and the menu of the badge both
// draw the icon of a server by its number, so the number is between the program and the page
// and the drawing is in the page.
pub const ICON_COUNT: usize = 16;

// The longest name of a server, as it is now in the menu and in the settings panel.
pub const GREATEST_SERVER_NAME: usize = 48;

// The most tools of one server that reach the model.
pub const GREATEST_TOOLS: usize = 32;

// The most text of the code of a server of the program itself.
pub const GREATEST_CODE: usize = 200_000;

// The most text of the answer of a tool that reach the model. The size of the context is paid
// for by every word, and a server that answers with a whole file would take a great deal of it.
pub const GREATEST_OUTPUT: usize = 8000;

// The version of the protocol this program requests. A server that does not know it answers
// with the newest version it does know, and that answer is taken as it is now.
const PROTOCOL_ASKED: &str = "2025-06-18";

// How long the two sides take pointers with each other before the program gives up on a server
// that does not answer.
const HANDSHAKE_WAIT: Duration = Duration::from_secs(20);
// How long the answer of one tool is waited for. A tool that works for a while is worked out,
// so this is longer than the handshake.
const CALL_WAIT: Duration = Duration::from_secs(60);

// One server the user added. It is in settings.json, and the settings panel writes it and reads
// it back.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Server {
    // Ten characters of the system random source, as `store::new_id` makes them.
    pub id: String,
    // The name the user gave the server. It is in the menu and in the settings panel.
    pub name: String,
    // One of the three types above.
    pub kind: String,
    // `stdio`: the whole line that starts the server, quotes and all.
    pub command: String,
    // `http`: the address of the server.
    pub url: String,
    // `internal`: the text of the server, as the user wrote it.
    pub code: String,
    // Which of the ICON_COUNT icons the menu draws for this server.
    pub icon: usize,
    // Whether this server is in the MCP section of the Tools menu. A server the user added but
    // does not want in the menu is kept here all the same, and returns into the menu when the
    // switch is moved again.
    pub shown: bool,
    // The part of the name of a tool that means this server. It is created once, when the
    // server is added, and never moved again: renaming a server must not move the names of its
    // tools, for a chat that is already written holds those names in its conversation.
    pub slug: String,
    // `blender` or `godot` for a server that comes with the program and is added from the
    // built-in rows of the MCP tab; empty for every other server. See `crate::blender_mcp`.
    pub builtin: String,
    // The port of the application of a built-in server. Nothing is stored here for the others.
    pub port: u32,
    // The program of Blender, when it is not the one on the path. Only the Blender server reads it.
    pub path: String,
    // The address of the computer Blender runs on, for a Blender server that reaches one on
    // another computer. Empty is this computer.
    pub host: String,
}

impl Server {
    // A short name of this server, of the parts a name of a tool is made of.
    pub fn slug(&self) -> String {
        if !self.slug.is_empty() {
            return self.slug.clone();
        }
        slug_of(&self.name)
    }

    // What this server is: one of the three types. A word that is none of them gives the stdio
    // server, which is what a new server of this program is.
    pub fn kind(&self) -> String {
        // A built-in server is of the type its application is spoken to with.
        match self.builtin.as_str() {
            crate::blender_mcp::GODOT => return String::from(KIND_HTTP),
            crate::blender_mcp::BLENDER => return String::from(KIND_STDIO),
            _ => {}
        }
        match self.kind.as_str() {
            KIND_HTTP => String::from(KIND_HTTP),
            KIND_INTERNAL => String::from(KIND_INTERNAL),
            _ => String::from(KIND_STDIO),
        }
    }

    // The one item this type of server needs to be started at all: the line of a program, the
    // address of a server, or the text of one. Empty reports that the server is not ready yet.
    pub fn need(&self) -> &str {
        if crate::blender_mcp::is_builtin(&self.builtin) {
            return "built in";
        }
        match self.kind().as_str() {
            KIND_HTTP => self.url.trim(),
            KIND_INTERNAL => self.code.trim(),
            _ => self.command.trim(),
        }
    }

    // Whether enough remains written for this server to be reached.
    pub fn ready(&self) -> bool {
        !self.need().is_empty()
    }

    // The server as this program keeps it: the text of each part trimmed, the name and the code
    // cut inside their bounds, the type one of the three, and the number of the icon one of the
    // icons. The settings panel is written by a person, and a person may write a name of a
    // thousand characters into it.
    pub fn clean(&self) -> Server {
        let mut name: String = self.name.trim().chars().take(GREATEST_SERVER_NAME).collect();
        name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let command: String = self.command.trim().chars().take(4000).collect();
        let url: String = self.url.trim().chars().take(2000).collect();
        let code: String = self.code.chars().take(GREATEST_CODE).collect();
        let builtin = if crate::blender_mcp::is_builtin(&self.builtin) { self.builtin.clone() } else { String::new() };
        let mut port = 0;
        let mut path = String::new();
        let mut host = String::new();
        let mut url = url;
        let mut command = command;
        if !builtin.is_empty() {
            // The port is one a computer has; the address of Godot is made from it, and Blender is
            // started by the program, so there is no line of its own to keep.
            port = if (1..=65535).contains(&self.port) { self.port } else { crate::blender_mcp::default_port(&builtin) };
            path = self.path.trim().chars().take(500).collect();
            host = self.host.trim().chars().take(253).collect();
            command = String::new();
            url = if builtin == crate::blender_mcp::GODOT { crate::blender_mcp::godot_address(&host, port) } else { String::new() };
        }
        Server {
            id: self.id.trim().chars().take(40).collect(),
            name,
            kind: self.kind(),
            command,
            url,
            code,
            icon: self.icon % ICON_COUNT,
            shown: self.shown,
            slug: self.slug.trim().chars().take(GREATEST_SLUG + 8).collect(),
            builtin,
            port,
            path,
            host,
        }
    }

    // Whether this server may be kept. A server with nothing written in the place its type
    // requests is refused, for it could never be reached, and a user left with a server that
    // does nothing wonders about the program.
    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(String::from("A server needs a name"));
        }
        if crate::blender_mcp::is_builtin(&self.builtin)
            && !self.host.trim().is_empty()
            && !crate::blender_mcp::valid_host(&self.host)
        {
            return Err(String::from("That is not an address: write an IP address or the name of a computer, with no port"));
        }
        if self.kind() == KIND_HTTP && !self.builtin.is_empty() {
            address_of(&crate::blender_mcp::godot_address(&self.host, self.port))?;
        } else if self.kind() == KIND_HTTP {
            address_of(&self.url)?;
        }
        if !self.ready() {
            return Err(match self.kind().as_str() {
                KIND_HTTP => String::from("An HTTP server needs an address"),
                KIND_INTERNAL => String::from(
                    "A server of this program needs the text of it: write a function, or two",
                ),
                _ => String::from("An external server needs the line that starts it"),
            });
        }
        Ok(())
    }

    // The text the settings panel and the menu put beside the name of a tool of this server, so
    // the user knows where a tool came from.
    pub fn where_from(&self) -> String {
        if crate::blender_mcp::is_builtin(&self.builtin) {
            return format!("{} (built in)", self.name);
        }
        match self.kind().as_str() {
            KIND_HTTP => format!("{} over HTTP", self.name),
            KIND_INTERNAL => format!("{} of this program", self.name),
            _ => format!("{} of this machine", self.name),
        }
    }
}

// The parts of the name of a tool that mean a server: lowercase letters, digits and the marker
// below. A name of nothing usable gives an empty name, and the caller keeps the space of
// the name of the tool itself.
pub fn slug_of(name: &str) -> String {
    let mut out = String::new();
    let mut last = '_';
    for ch in name.chars() {
        let keep = if ch.is_ascii_uppercase() {
            Some(ch.to_ascii_lowercase())
        } else if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            Some(ch)
        } else {
            Some('_')
        };
        let Some(kept) = keep else { continue };
        if kept == '_' && (last == '_' || out.is_empty()) {
            continue;
        }
        out.push(kept);
        last = kept;
    }
    while out.ends_with('_') {
        out.pop();
    }
    out.chars().take(GREATEST_SLUG).collect()
}

// A name of a server that no other server of this list holds. The name the user wrote is the
// first choice; a second server of the same name takes a number behind it, for two servers
// whose tools answer one another would else be distinguished by nothing at all.
pub fn slug_for(name: &str, taken: &[&Server]) -> String {
    let base = slug_of(name);
    let base = if base.is_empty() {
        String::from("server")
    } else {
        base
    };
    if !taken.iter().any(|other| other.slug() == base) {
        return base;
    }
    for number in 2..1000 {
        let next = format!("{}_{}", base, number);
        if !taken.iter().any(|other| other.slug() == next) {
            return next;
        }
    }
    base
}

// The name a tool of a server is under between this program and the model.
pub fn tool_name(slug: &str, tool: &str) -> String {
    let clean = name_part(tool);
    let clean = if clean.is_empty() {
        String::from("tool")
    } else {
        clean
    };
    let head = format!("{}{}__", NAME_MARK, slug);
    let room = GREATEST_NAME.saturating_sub(head.chars().count());
    let taken: String = clean.chars().take(room.max(1)).collect();
    format!("{}{}", head, taken)
}

// The name of a tool out of the text a server gave, made of what a name of a tool may hold.
fn name_part(tool: &str) -> String {
    let mut out = String::new();
    for ch in tool.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

// Whether this name of a tool is the name of a tool of a server.
pub fn is_tool(name: &str) -> bool {
    name.starts_with(NAME_MARK)
}

// The two parts of the name of a tool: the part that means a server, and the name the server
// gave the tool. A name of a tool may itself hold the marker of two parts below, so the split
// is created at the first of them after the header.
pub fn split_tool(name: &str) -> Option<(String, String)> {
    let rest = name.strip_prefix(NAME_MARK)?;
    let (slug, tool) = rest.split_once(SEP)?;
    if slug.is_empty() || tool.is_empty() {
        return None;
    }
    Some((slug.to_string(), tool.to_string()))
}

// The name of a tool of a server, as the user wrote it. The name of a tool of a server of this
// program is `mcp__<slug>__<tool>`, and the user is given back `<tool>`; a name the program
// does not know is given back as it is now.
pub fn shown_tool(name: &str) -> String {
    match split_tool(name) {
        Some((_, tool)) => tool,
        None => name.to_string(),
    }
}

// The text of a call that is still being written, as the user is given it. The parts of a
// tool of a server are known only to the server, so the first text of the parts is what the
// user watches arrive; with no text among them yet, the text of the call as they is now are
// given.
pub fn partial_words(raw: &str) -> String {
    let text = raw.trim();
    if text.is_empty() {
        return String::new();
    }
    // The first part of the call that holds text of its own.
    let mut best = String::new();
    for key in ["text", "query", "path", "url", "message", "name", "prompt"] {
        let found = tools::partial_text(text, key);
        if !found.is_empty() {
            best = found;
            break;
        }
    }
    if !best.is_empty() {
        return best;
    }
    let one = text.lines().next().unwrap_or("").trim();
    let taken: String = one.chars().take(120).collect();
    taken
}

// One tool a server proposed. `list` gives all of the list, and each entry is kept as the
// server gave it, so a server with a schema of its own is sent to the model with that schema
// and not with a guess of one.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Tool {
    // The name the server gave the tool.
    pub name: String,
    // A name for a user, when the server gave one.
    pub title: String,
    // What the tool does, in the text of the server.
    pub description: String,
    // The form of the parts the tool requests, as JSON Schema.
    pub schema: Value,
}

impl Tool {
    // The name a user of the block is given: the name for a user when the server gave one, and
    // the name of the tool when it did not.
    pub fn shown(&self) -> String {
        let title = self.title.trim();
        if title.is_empty() {
            return self.name.clone();
        }
        title.to_string()
    }

    // The definition of this tool as the model is sent it, under the name of the server it came
    // from.
    pub fn definition(&self, server: &Server) -> Value {
        let mut said = String::new();
        said.push_str(&format!(
            "[{} via MCP at {}] ",
            server.name,
            server.where_from()
        ));
        if !self.description.trim().is_empty() {
            said.push_str(self.description.trim());
            said.push(' ');
        }
        json!({
            "type": "function",
            "function": {
                "name": tool_name(&server.slug(), &self.name),
                "description": tools::with_rule(said),
                "parameters": schema_of(self),
            }
        })
    }
}

// The form of the parts of a tool, as the model must be sent it. A server that named no form is
// given an object of no parts, which lets the model call a tool that requests nothing.
pub fn schema_of(tool: &Tool) -> Value {
    match &tool.schema {
        Value::Object(shape) if shape.get("type").is_some() => tool.schema.clone(),
        Value::Object(shape) if shape.get("properties").is_some() => {
            let mut made = shape.clone();
            made.insert("type".to_string(), json!("object"));
            Value::Object(made)
        }
        Value::Object(shape) if !shape.is_empty() => {
            let mut made = shape.clone();
            made.insert("type".to_string(), json!("object"));
            Value::Object(made)
        }
        _ => json!({ "type": "object", "properties": {} }),
    }
}

// The text a server of the network is reached at. Only an address of the web is let through, so
// a server of the settings panel can never name a file of the computer or a way of its own.
pub fn address_of(text: &str) -> Result<String, String> {
    let trimmed = text.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(String::from(
            "The address of the server must begin with http:// or https://",
        ));
    }
    if trimmed.chars().count() <= "http://".len() {
        return Err(String::from("The address of the server names nothing"));
    }
    Ok(trimmed.to_string())
}

// What one run of one tool of a server returned.
#[derive(Clone, Debug, Default)]
pub struct Report {
    // False when the server stated the tool failed, or when the server could not be reached at
    // all.
    pub ok: bool,
    // The text the model reads.
    pub output: String,
    // The pictures the tool sent back, as data URLs with their types, for the model to be shown
    // with the result. The most of them that are kept is `GREATEST_PICTURES`.
    pub pictures: Vec<Picture>,
}

// One picture a tool sent back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub mime: String,
    pub data: String,
}

// The note in the text of a result for each picture that came back. The engine changes it to the other
// when the model cannot be shown pictures.
pub const PICTURE_SHOWN: &str = "[a picture came back and is attached to this result]";
pub const PICTURE_HIDDEN: &str = "[a picture came back, but this model cannot see pictures, so it is not shown]";

// The most pictures of one result that go to the model, and the most characters of one of them.
pub const GREATEST_PICTURES: usize = 4;
const GREATEST_PICTURE: usize = 12 * 1024 * 1024;

// ------------------------------------------------------------------ the client

// One open way to one server. A stdio server is a child process of this one, spoken to with one
// JSON object to a line; an HTTP server is one address, spoken to with one POST of JSON-RPC.
enum Pipe {
    Stdio(StdioLink),
    Http(HttpLink),
}

struct StdioLink {
    // The server itself, so it can be stopped when the look is over.
    child: Child,
    // Where the requests go. It is taken when the child is stopped.
    stdin: Option<ChildStdin>,
    // The lines the server prints, brought over by a thread of its own. The thread ends when
    // the server closes its standard output.
    lines: mpsc::Receiver<String>,
    // What the server wrote to its own error output, kept short. A server that will not start
    // reports why there, and that is the one item worth showing.
    errors: std::sync::Arc<std::sync::Mutex<String>>,
}

struct HttpLink {
    url: String,
    // The id of the session the server gave this client. It goes with every request after the
    // handshake, and a server that never gave one is spoken to without it.
    session: Option<String>,
    agent: ureq::Agent,
}

impl Session {
    // Open one way to one server and shake pointers over it. Nothing is asked of the tools of
    // the server here, so a look at the tools of a server and a run of one of them both begin
    // the same way.
    fn open(server: &Server) -> Result<Session, String> {
        let link = match server.kind().as_str() {
            KIND_HTTP => Pipe::Http(HttpLink {
                url: address_of(&server.url)?,
                session: None,
                agent: ureq::AgentBuilder::new()
                    .timeout_connect(Duration::from_secs(10))
                    .timeout_read(Duration::from_secs(120))
                    .build(),
            }),
            // A server of the program itself is written to the directory of the servers before
            // it is started, so what the user wrote in the settings panel is what runs.
            kind => {
                let (program, args, dir) = start_line(server, kind)?;
                let mut command = Command::new(&program);
                command
                    .args(&args)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                if let Some(place) = dir {
                    command.current_dir(place);
                }
                // The runner of a server of the program itself prints as it reads; without this
                // its lines wait in a buffer of Python and arrive too late or never.
                command.env("PYTHONUNBUFFERED", "1");
                if server.builtin == crate::blender_mcp::BLENDER {
                    for (key, value) in crate::blender_mcp::blender_env(&server.host, server.port, &server.path) {
                        command.env(key, value);
                    }
                }
                let mut child = command.spawn().map_err(|problem| {
                    format!(
                        "The server could not be started ({}): {}",
                        program,
                        problem
                    )
                })?;
                let stdin = child
                    .stdin
                    .take()
                    .ok_or_else(|| String::from("The server has no standard input"))?;
                let out = child
                    .stdout
                    .take()
                    .ok_or_else(|| String::from("The server has no standard output"))?;
                let err = child.stderr.take();
                // The lines of the server are read by a thread of their own, so a server that
                // prints nothing never holds this thread, and a server that prints a great deal
                // never stops printing.
                let (sender, lines) = mpsc::channel::<String>();
                std::thread::spawn(move || {
                    let stream = BufReader::new(out);
                    for line in stream.lines() {
                        match line {
                            Ok(text) => {
                                if sender.send(text).is_err() {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                });
                let errors = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
                if let Some(pipe) = err {
                    let kept = errors.clone();
                    std::thread::spawn(move || {
                        let stream = BufReader::new(pipe);
                        for line in stream.lines().map_while(Result::ok) {
                            let Ok(mut held) = kept.lock() else { break };
                            if held.len() < 8000 {
                                held.push_str(&line);
                                held.push('\n');
                            }
                        }
                    });
                }
                Pipe::Stdio(StdioLink {
                    child,
                    stdin: Some(stdin),
                    lines,
                    errors,
                })
            }
        };
        let mut session = Session {
            link,
            next: 0,
        };
        session.shake_hands()?;
        Ok(session)
    }

    // Say who this is and what version of the protocol is spoken, then say that the two sides
    // are ready. Every request of the protocol comes after these two words.
    fn shake_hands(&mut self) -> Result<(), String> {
        let greeting = json!({
            "protocolVersion": PROTOCOL_ASKED,
            "capabilities": {},
            "clientInfo": {
                "name": "Autumn Natter",
                "version": env!("CARGO_PKG_VERSION"),
            },
        });
        self.ask("initialize", &greeting, HANDSHAKE_WAIT)?;
        // The second word is a saying and not a question: no answer returns.
        let _ = self.tell("notifications/initialized");
        Ok(())
    }

    // One question, and the answer to it. Every question of one connection is numbered, so an
    // answer is matched to the question it answers and not to the last question that was asked.
    fn ask(&mut self, method: &str, params: &Value, wait: Duration) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        let line = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        match &mut self.link {
            Pipe::Stdio(pipe) => pipe.ask(&line, id, wait),
            Pipe::Http(pipe) => pipe.ask(&line, id, wait),
        }
    }

    // One saying, with no answer searched for.
    fn tell(&mut self, method: &str) -> Result<(), String> {
        let line = json!({ "jsonrpc": "2.0", "method": method, "params": {} });
        match &mut self.link {
            Pipe::Stdio(pipe) => pipe.write_line(&line),
            Pipe::Http(pipe) => pipe.post(&line).map(|_| ()),
        }
    }

    // Let the server go: the pipe is closed and the child is stopped, or the session of the
    // server is ended.
    fn close(&mut self) {
        match &mut self.link {
            Pipe::Stdio(pipe) => pipe.close(),
            Pipe::Http(pipe) => pipe.close(),
        }
    }
}

// One open way to one server, with the number the next question carries. The session is closed
// when it is deleted, so a child server is never left remaining behind an appearance that went
// wrong on the way out.
struct Session {
    link: Pipe,
    next: u64,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

impl StdioLink {
    fn write_line(&mut self, line: &Value) -> Result<(), String> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(String::from("The server has no standard input to write to"));
        };
        let mut text = line.to_string();
        text.push('\n');
        stdin
            .write_all(text.as_bytes())
            .and_then(|_| stdin.flush())
            .map_err(|problem| format!("The server could not be written to: {}", problem))
    }

    fn ask(&mut self, line: &Value, id: u64, wait: Duration) -> Result<Value, String> {
        self.write_line(line)?;
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(self.fault("the server gave no answer"));
            }
            match self.lines.recv_timeout(left) {
                Ok(text) => {
                    let line = text.trim();
                    if line.is_empty() || !line.starts_with('{') {
                        // Text that is not an object is the server generating to itself, and
                        // are passed by.
                        continue;
                    }
                    let Ok(value) = serde_json::from_str::<Value>(line) else {
                        continue;
                    };
                    if value.get("id").and_then(|sent| sent.as_u64()) != Some(id) {
                        // A saying of the server, or the answer to an older question: neither
                        // is the answer searched for here.
                        continue;
                    }
                    return answer_of(&value);
                }
                Err(_) => return Err(self.fault("the server closed its output")),
            }
        }
    }

    // The text of the error: what the program found, and what the server wrote to its own error
    // output, for that is where a server that will not start reports why.
    fn fault(&self, said: &str) -> String {
        let mut text = String::from(said);
        if let Ok(held) = self.errors.lock() {
            let note = held.trim();
            if !note.is_empty() {
                let tail: String = note.chars().rev().collect();
                let tail: String = tail.chars().take(600).collect();
                let tail: String = tail.chars().rev().collect();
                text.push_str(". The server said: ");
                text.push_str(tail.trim());
            }
        }
        text
    }

    fn close(&mut self) {
        // The standard input goes first: a server that reads until the end of its input sees
        // that end and leaves of its own accord. It is given a moment to do it, and only then
        // stopped, for a server that is killed on the way out may leave a file half written
        // behind.
        self.stdin = None;
        let patience = Instant::now() + Duration::from_millis(400);
        while Instant::now() < patience {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl HttpLink {
    fn ask(&mut self, line: &Value, id: u64, wait: Duration) -> Result<Value, String> {
        // The wait of the caller is the wait of the connection: a server that takes its time
        // over one tool is waited for, and no longer.
        let _ = wait;
        let body = self.post(line)?;
        let Some(text) = body else {
            return Err(String::from("The server answered with nothing at all"));
        };
        for value in messages(&text) {
            if let Some(error) = value.get("error") {
                if error.is_null() {
                    continue;
                }
                return Err(rpc_fault(error));
            }
            if value.get("id").and_then(|sent| sent.as_u64()) == Some(id) {
                return Ok(value.get("result").cloned().unwrap_or(Value::Null));
            }
        }
        Err(String::from(
            "The server answered, but not to the question that was asked",
        ))
    }

    // One POST of one message. The answer is the text of the body, or nothing when the server
    // answered with no body at all, which is what it does for a saying.
    fn post(&mut self, line: &Value) -> Result<Option<String>, String> {
        let mut request = self
            .agent
            .post(&self.url)
            .set("content-type", "application/json")
            // A server may answer a POST with a stream instead of one object.
            .set("accept", "application/json, text/event-stream");
        if let Some(id) = self.session.as_ref() {
            request = request.set("mcp-session-id", id);
        }
        let body = line.to_string();
        let response = request
            .send_string(&body)
            .map_err(|problem| format!("The server did not answer: {}", problem))?;
        // The id of the session comes with the answer, and goes with every message after it. A
        // server that gives none is spoken to without one.
        if let Some(id) = response.header("mcp-session-id") {
            if !id.trim().is_empty() {
                self.session = Some(id.to_string());
            }
        }
        let mut text = String::new();
        let _ = response.into_reader().read_to_string(&mut text);
        if text.trim().is_empty() {
            return Ok(None);
        }
        Ok(Some(text))
    }

    fn close(&mut self) {
        // A session of a server is ended by a DELETE of the same address. A server that does
        // not know the word reports nothing useful, and is left to itself.
        let Some(id) = self.session.as_ref() else { return };
        let _ = self
            .agent
            .delete(&self.url)
            .set("mcp-session-id", id)
            .call();
        self.session = None;
    }
}

// The messages of the body of an answer. A server that answers with JSON gives one message; a
// server that answers with a stream gives several, each behind the word `data:`. Both are read
// here, so a client of this program need not know which way its server chose.
fn messages(text: &str) -> Vec<Value> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') {
        return match serde_json::from_str::<Value>(trimmed) {
            Ok(value) => vec![value],
            Err(_) => Vec::new(),
        };
    }
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("data:") else {
            continue;
        };
        let body = rest.trim();
        if body.is_empty() || body == "[DONE]" {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(body) {
            out.push(value);
        }
    }
    out
}

// The answer to one question: the text of the result, or the text of the error the server gave.
fn answer_of(value: &Value) -> Result<Value, String> {
    if let Some(error) = value.get("error") {
        if !error.is_null() {
            return Err(rpc_fault(error));
        }
    }
    Ok(value.get("result").cloned().unwrap_or(Value::Null))
}

// The text of an error in the protocol. A code of its own is reported with the text, for
// `-32601` reports that no such item exists and that is worth reading.
fn rpc_fault(error: &Value) -> String {
    let message = error
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("the server gave no text of the error");
    match error.get("code").and_then(|v| v.as_i64()) {
        Some(-32601) => format!("the server has no such method ({})", message),
        Some(code) => format!("{} (the code was {})", message, code),
        None => message.to_string(),
    }
}

// ------------------------------------------------------------------ the verbs

// The tools a server proposes. The server is opened, asked what it has, and let go again.
pub fn list(server: &Server) -> Result<Vec<Tool>, String> {
    if !server.ready() {
        return Err(String::from(
            "The server has nothing written in the place that starts it",
        ));
    }
    let mut session = Session::open(server)?;
    let asked = session.ask("tools/list", &json!({}), CALL_WAIT);
    match asked {
        Ok(result) => Ok(tools_of(&result)),
        Err(problem) => Err(problem),
    }
    // The session goes here, and with it the child server, whatever the answer was.
}

// The tools of the answer of `tools/list`. A server with nothing to propose is answered with an
// empty list, and not with an error: a server of prompts only is a whole server, and it has no
// tools.
pub fn tools_of(result: &Value) -> Vec<Tool> {
    let Some(list) = result.get("tools").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for one in list.iter().take(GREATEST_TOOLS) {
        let name = one
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() {
            continue;
        }
        out.push(Tool {
            name,
            title: one
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            description: one
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            schema: one
                .get("inputSchema")
                .or_else(|| one.get("input_schema"))
                .cloned()
                .unwrap_or(Value::Null),
        });
    }
    out
}

// One run of one tool of one server. `arguments` are the text of the call, as the model wrote
// them: they are read as JSON, and text that is no JSON is taken as an object of nothing.
pub fn run(server: &Server, tool: &str, arguments: &str) -> Report {
    match run_of(server, tool, arguments) {
        Ok(report) => report,
        Err(problem) => Report {
            ok: false,
            output: cut(&format!(
                "The server {} could not be reached: {}",
                server.name, problem
            )),
            pictures: Vec::new(),
        },
    }
}

fn run_of(server: &Server, tool: &str, arguments: &str) -> Result<Report, String> {
    if !server.ready() {
        return Ok(Report {
            ok: false,
            output: String::from(
                "This server has nothing written in the place that starts it, so nothing ran",
            ),
            pictures: Vec::new(),
        });
    }
    let parts = match serde_json::from_str::<Value>(arguments) {
        Ok(Value::Object(parts)) => Value::Object(parts),
        Ok(Value::Null) => json!({}),
        // A model that sent a line of text with no object about it is answered as the server of
        // the program itself would be: one part named `text`.
        Ok(Value::String(ref text)) if text.trim().is_empty() => json!({}),
        Ok(Value::String(text)) => json!({ "text": text }),
        Ok(other) => json!({ "value": other }),
        Err(_) => json!({}),
    };
    let mut session = Session::open(server)?;
    let asked = session.ask(
        "tools/call",
        &json!({ "name": tool, "arguments": parts }),
        CALL_WAIT,
    );
    match asked {
        Ok(result) => Ok(report_of(&result)),
        Err(problem) => Err(problem),
    }
    // The session goes here, and with it the child server.
}

// What the answer of a tool means. `content` is the text the model reads; an image or a file
// that returned is named and not carried, for the size of the context is paid for by every word
// and the model was not proposed an image. `isError` reports that the tool worked and what it
// worked on failed, which the model has to hear in order to try something else.
pub fn report_of(result: &Value) -> Report {
    let failed = result
        .get("isError")
        .or_else(|| result.get("is_error"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut text = String::new();
    let mut pictures: Vec<Picture> = Vec::new();
    if let Some(blocks) = result.get("content").and_then(|v| v.as_array()) {
        for block in blocks {
            let kind = block
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("text");
            match kind {
                "text" => {
                    let words = block.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    if !words.is_empty() {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(words);
                    }
                }
                "image" | "audio" => {
                    let mut note = format!("[a sound came back and is not shown here]");
                    if kind == "image" {
                        // A picture is kept when it is there, is not too large, and is not past the
                        // number that go to the model; the text says so either way.
                        let data = block.get("data").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let mime = block
                            .get("mimeType")
                            .or_else(|| block.get("mime_type"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("image/png")
                            .trim();
                        let body = data.split(";base64,").last().unwrap_or(data);
                        if body.is_empty() || !mime.starts_with("image/") {
                            note = String::from("[a picture came back with nothing in it]");
                        } else if body.len() > GREATEST_PICTURE {
                            note = String::from("[a picture came back, but it is too large to be shown]");
                        } else if pictures.len() >= GREATEST_PICTURES {
                            note = String::from("[another picture came back, but only the first few are shown]");
                        } else {
                            pictures.push(Picture { mime: mime.to_string(), data: format!("data:{mime};base64,{body}") });
                            note = String::from(PICTURE_SHOWN);
                        }
                    }
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&note);
                }
                "resource_link" => {
                    let name = block
                        .get("uri")
                        .or_else(|| block.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("a resource of the server");
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&format!("[a resource stands at {}]", name));
                }
                "resource" => {
                    let inner = block.get("resource");
                    let words = inner
                        .and_then(|r| r.get("text"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    if words.is_empty() {
                        text.push_str("[a resource of the server came back with no words]");
                    } else {
                        text.push_str(words);
                    }
                }
                _ => {}
            }
        }
    }
    // A tool that answers with a form of its own and no text of its own is answered with that
    // form, for the model can read it.
    if text.trim().is_empty() {
        if let Some(made) = result.get("structuredContent") {
            if !made.is_null() {
                text = made.to_string();
            }
        }
    }
    if text.trim().is_empty() {
        text = String::from("The tool ran and gave nothing back");
    }
    Report {
        ok: !failed,
        output: cut(&text),
        pictures,
    }
}

// Keep the text of a run inside the space the conversation can pay for.
fn cut(text: &str) -> String {
    let count = text.chars().count();
    if count <= GREATEST_OUTPUT {
        return text.to_string();
    }
    let mut kept: String = text.chars().take(GREATEST_OUTPUT).collect();
    kept.push_str(&format!(
        "\n... cut at {} characters of {}",
        GREATEST_OUTPUT, count
    ));
    kept
}

// ---------------------------------------------------------------- one server

// Look at one server: what it is called, and what it has to propose. The answer is the tools,
// or the reason the server could not be checked.
pub fn look(server: &Server) -> Result<Vec<Tool>, String> {
    list(server)
}

// The text of the state line after a server was checked.
pub fn looked_words(count: usize) -> String {
    if count == 1 {
        String::from("1 tool")
    } else {
        format!("{} tools", count)
    }
}

// ------------------------------------------------------------------ internal

// The folder the servers of the program itself are written out into. It is a place of passage:
// the text of a server is kept in `mcp.db`, and the files are decompressed here on every start
// of the server, because the interpreter of the computer reads a file and nothing else. The
// same format holds for the conversations of the model, which are in a database and are
// decompressed for llama-server.
pub fn dir() -> PathBuf {
    config::paths().data.join("mcp")
}

// The database the files of the servers of the program itself are in.
pub fn database() -> Result<Arc<db::Db>, String> {
    db::open(
        &config::paths().data.join(db::MCP_DB),
        db::Kind::Mcp,
    )
}

// Keep the files of one server in the database. Every file of the server is put down under the
// name it is in, so the text of a server that is removed may be reads back by a person who
// needs them. An error is reported in the log of the program and costs nothing: the server is
// started from the text the settings panel holds, and the database is the keeping of them, not
// the way they take.
fn keep_files(id: &str, files: &[(String, Vec<u8>)]) {
    let now = store::now_secs();
    let database = match database() {
        Ok(kept) => kept,
        Err(problem) => {
            proglog::note(
                proglog::STORE,
                &format!("the database of the servers did not open: {}", problem),
            );
            return;
        }
    };
    let kept = database.write(|conn| {
        for (name, words) in files {
            conn.execute(
                "INSERT INTO mcp_files (server_id, name, updated, data) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(server_id, name) DO UPDATE SET updated = excluded.updated, data = excluded.data",
                params![id, name, now, words],
            )
            .map_err(db::fault)?;
        }
        Ok(())
    });
    if let Err(problem) = kept {
        proglog::note(
            proglog::STORE,
            &format!("the text of a server was not kept: {}", problem),
        );
    }
}

// The directory of one server of the program itself.
pub fn folder(id: &str) -> PathBuf {
    dir().join(id)
}

// Take the directory of a server away, and the text of it out of the database. The settings
// panel does this when the user takes the server away, so the text of a server that is removed
// is not on the computer for ever.
pub fn remove_folder(id: &str) {
    let safe = safe_id(id);
    let place = folder(&safe);
    let _ = std::fs::remove_dir_all(place);
    if let Ok(database) = database() {
        let gone = database.write(|conn| {
            conn.execute("DELETE FROM mcp_files WHERE server_id = ?1", params![safe])
                .map_err(db::fault)?;
            Ok(())
        });
        if let Err(problem) = gone {
            proglog::note(
                proglog::STORE,
                &format!("the text of a server is not removed: {}", problem),
            );
        }
    }
}

// Only the characters an id of this program is made of are let into a path, so a name out of
// the settings panel can never name a directory of the computer.
fn safe_id(id: &str) -> String {
    let clean: String = id
        .chars()
        .filter(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit())
        .collect();
    if clean.is_empty() {
        return String::from("server");
    }
    clean.chars().take(40).collect()
}

// Whether the text of a server of the program itself bring their own way of speaking. A user
// who writes a whole server - one that reads the library of MCP itself - is answered with their
// own words run as they are now, and the runner of this program is left out.
pub fn brings_its_own_server(code: &str) -> bool {
    for mark in [
        "from mcp", "import mcp", "from \"mcp\"", "MCPServer(", "FastMCP(", ".run_stdio",
        "mcp.run(",
    ] {
        if code.contains(mark) {
            return true;
        }
    }
    false
}

// The line that starts a server: the program, its arguments, and the folder to start it in. A
// server of the program itself is written first, so the text of the user is what runs.
fn start_line(server: &Server, kind: &str) -> Result<(String, Vec<String>, Option<PathBuf>), String> {
    // The Blender server is made on the first start, and read from the cache on every other one.
    if server.builtin == crate::blender_mcp::BLENDER {
        crate::blender_mcp::ensure()?;
        let (program, args) = crate::blender_mcp::launch_line();
        return Ok((program, args, None));
    }
    if kind != KIND_INTERNAL {
        let mut parts = util::split_args(server.command.trim());
        if parts.is_empty() {
            return Err(String::from(
                "No line was written for the server to start with",
            ));
        }
        let program = parts.remove(0);
        Ok((program, parts, None))
    } else {
        write_internal(server).map(|(program, args, place)| (program, args, Some(place)))
    }
}

// Write the text of a server of the program itself into the directory of the server, and keep
// them in the database, and give back the line that starts them. Two files are in the directory
// of the server: the text of the user, and the runner. They are written again on every start,
// so what runs is always what is in the settings panel. The database holds the same text, so
// the keeping of a server is a database and not a folder beside the work of a model.
fn write_internal(server: &Server) -> Result<(String, Vec<String>, PathBuf), String> {
    let place = folder(&safe_id(&server.id));
    std::fs::create_dir_all(&place).map_err(|problem| {
        format!(
            "The directory of the server could not be made: {}",
            problem
        )
    })?;
    // The two files are named to the server by all of their path, for the server is started
    // inside the folder they are in and a way of its own would be searched for from there.
    let place = place.canonicalize().unwrap_or(place);
    let program = interpreter(&server.command);
    if brings_its_own_server(&server.code) {
        let file = place.join("server.py");
        std::fs::write(&file, server.code.as_bytes())
            .map_err(|problem| format!("The server could not be written: {}", problem))?;
        keep_files(
            &safe_id(&server.id),
            &[(String::from("server.py"), server.code.as_bytes().to_vec())],
        );
        return Ok((
            program,
            vec![file.display().to_string()],
            place,
        ));
    }
    let code = place.join("natter_code.py");
    std::fs::write(&code, server.code.as_bytes())
        .map_err(|problem| format!("The server could not be written: {}", problem))?;
    let runner = place.join("natter_runner.py");
    std::fs::write(&runner, RUNNER.as_bytes())
        .map_err(|problem| format!("The runner of the server could not be written: {}", problem))?;
    keep_files(
        &safe_id(&server.id),
        &[
            (String::from("natter_code.py"), server.code.as_bytes().to_vec()),
            (String::from("natter_runner.py"), RUNNER.as_bytes().to_vec()),
        ],
    );
    Ok((
        program,
        vec![runner.display().to_string(), code.display().to_string()],
        place,
    ))
}

// The program that reads the text of a server of the program itself. The user may name one in
// the field of the command; with the field left empty, the computer is requested the newest
// Python it has.
pub fn interpreter(named: &str) -> String {
    let named = named.trim();
    if !named.is_empty() {
        return named.to_string();
    }
    if let Ok(found) = std::env::var("AUTUMN_NATTER_PYTHON") {
        if !found.trim().is_empty() {
            return found.trim().to_string();
        }
    }
    python()
}

// The Python of this computer, found once and kept. A computer with neither of the two names is
// answered with the first of them, for the error in a server that cannot be started is then
// informed by the start of it, and the user hears the reason in the settings panel.
pub fn python() -> String {
    static HELD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HELD.get_or_init(|| {
        for name in ["python3", "python"] {
            if util::capture(name, &["--version"], Duration::from_secs(5))
                .ok
                .eq(&true)
            {
                return String::from(name);
            }
        }
        String::from("python3")
    })
    .clone()
}

// The text a new server of the program itself begins with. The MCP tab of the settings panel
// puts them in the field of the code when the user moves the type of a new server to that type,
// so the form the runner wants is seen before a word is written. The header of this text is
// written for an AI as much as for a person: a user pointers all of the field to an AI, and the
// AI writes a server that works from this text alone.
//
// The markers of a whole server, the other type of server of the program, are kept out of this
// text on purpose. The program checks all of a file for them, so one of them named in a doc
// string would move every new server of this type into the other type, where the runner is left
// out and the package it requests is not installed. A test keeps them out.
pub const TEMPLATE: &str = r##"
"""An example server of the "Built in the program" kind of Autumn Natter.

This file is the whole of the server. Autumn Natter writes it beside a runner of
its own and starts the two of them together as a server that speaks MCP over its
standard input and its standard output. Nothing beyond the library that stands
with Python is needed.

The rules below are for an AI, and for the person who hands this file to one. A
server written to these rules works in this program. Keep the rules when a new
server is written, and keep this doc string at the head of it.

HOW THIS FILE IS RUN

  * Autumn Natter writes these words to a file, writes its runner beside them,
    and starts the runner with this file as its first argument. The runner reads
    the file and then answers the protocol.
  * Do not write a loop for the server, and do not read the standard input or
    write the standard output yourself. The runner does both. A line we write
    among its messages corrupts the protocol stream with the program.
  * Do not reach for a library of the Model Context Protocol of your own. It is
    not installed here, and this program installs nothing. Do not write the name
    of that package, the name of a class of it, or the name of its run over the
    standard input anywhere in this file, not even in a comment. The program
    looks at the whole of a file for the marks of such a server, and one of them
    anywhere makes it run this file as a server of that kind, with the runner of
    the program left out.
  * The names `tool` and `note` are already defined in this file. Do not import
    them, and do not write over them.
  * Only a library that comes with Python may be imported. One import that
    fails stops the whole server, and the reason appears in the settings
    panel.
  * Each look at this server starts a fresh process, and so does each call of
    one of its tools. The process is let go again when the answer came back, so
    nothing stands between two calls. Do not keep what a call found in a name of
    the file: give it back, and ask for it again on the next call.
  * Write no code that runs when the file is read. Such code is worked through
    before every call, and a fault in it takes the server away. Put the work
    inside a tool.
  * The server starts in the folder of this one server, under the data folder of
    the program. This file is the only file of the server, so do not open a file
    beside it. Words a tool needs stand inside this file.
  * A tool runs in the program, and not in the sandbox of a command, so it can
    reach the files of this machine and the network. Do that only when the
    user asked for it.

WHAT BECOMES A TOOL

  * A function with @tool above it is a tool of the server.
  * When no function of the file holds @tool, every function of the file with a
    doc string of its own becomes a tool instead. So write @tool above the
    functions the model may use, or the model is offered the helpers too.
  * A tool is one function of this file. It is called with the parts of the call
    by their names, so it may not ask for what a call cannot give. A method of a
    class is not a tool, for self is never given.
  * @tool(name="another_name") gives the tool another name, and
    @tool(description="...") gives a description in the place of the doc string.
  * A helper of our own stands without @tool, so the model is never offered it.
    See the foot of this file.
  * The list of the tools is read when the server is saved. A new function, or a
    new name, needs the server saved again, or the button that asks the server
    what it has to offer.

WHAT THE MODEL IS TOLD ABOUT A TOOL

  * The doc string of the function is the description of the tool. Every line of
    it is joined into one line, so write one clear sentence: what the tool does,
    and what it gives back. A model reads one sentence better than two of them
    joined together.
  * The doc string is the only place the model is told anything. A comment of
    ours is sent nowhere at all.
  * Write a type for every argument: str, int, float, bool, list, dict. An
    argument with no type is offered to the model as a line of words.
  * An argument with no default is wanted, and the model must give it. An
    argument with a default may be left out.
  * A description of one argument is not read. When the name of an argument does
    not say what it is for, say it in the doc string of the function.
  * The parts come to the function as the model sent them, and nothing is turned
    into another kind first. A model that sends "12" for a number has sent
    words: turn the part over with int() or float(), and answer the model in
    words when it cannot be turned over.

WHAT A TOOL GIVES BACK

  * Give back a line of words. That is what the model reads.
  * Any other value is turned into JSON words, so a dict or a list is all right.
  * Give back nothing at all, and the model reads that the tool ran and gave
    nothing back.
  * Raise a fault when a call cannot be worked. The runner catches it and tells
    the model the last line of it, so raise ValueError("the words are empty")
    with a short reason of its own.
  * Words that are printed go to the error output of the process and come into
    the log of the program. They never reach the model. note("...") says the
    same thing on purpose.
  * The answer of a tool is cut at eight thousand characters. Answer with what
    the model needs, and no more.

THE TWO TOOLS BELOW

  * hello takes a name and gives back a line of words. It shows one argument the
    model must give and one it may leave out.
  * word_count takes words and gives back a shape. It shows a fault raised, a
    dict given back, and a helper called.
  * Read both, and the lines above them, before you write your own. Take both
    away when you have written one of your own, for a tool the model is offered
    is a tool the model may use.
"""

# The imports of the standard library stand here, and nothing else. None is
# needed below. The names tool and note come from the runner of the program and
# need no import of their own.


# The tools stand between these two lines. Every tool is one function with
# @tool above it, a doc string of one line for the model to read, and its work.
# Write your own tools here.


@tool
def hello(name: str, loud: bool = False) -> str:
    """Say hello to one person, and give back the line of words to show them."""
    said = "Hello, " + str(name).strip() + "!"
    return said.upper() if loud else said


@tool
def word_count(text: str, keep: int = 0) -> dict:
    """Count the words of some text, and return the count and the first lines."""
    words = str(text).split()
    if not words:
        raise ValueError("No text was given, so there is nothing to count")
    held = words if int(keep) <= 0 else words[: int(keep)]
    return {"count": len(words), "words": one_run(held)}


# A helper of our own stands under the tools, without @tool, so the model is
# never offered it. A helper with a doc string is not offered either, once one
# function of the file carries the mark.


def one_run(words):
    # The words of a list in one line, cut short when the line grows long.
    line = " ".join(str(one) for one in words)
    if len(line) <= 200:
        return line
    return line[:200] + " ..."
"##;

// The program of the servers of the program itself. It is written beside the text of the user
// and started with them, and it needs nothing but the Python standard library.
pub const RUNNER: &str = r##"
# The runner of a server of the program itself, of Autumn Natter.
#
# Autumn Natter writes this file beside the words of one server and starts the
# two of them as a server that speaks MCP over its standard input and its
# standard output. It needs nothing but the library that stands with Python.
#
# The words of the server stand in the file named as the first argument. Every
# function of them that carries the mark of @tool becomes a tool of the server.
# When no function carries the mark, every function of the words with a first
# line of its own becomes one, so a user who pasted plain functions is not
# left without tools.
#
# One JSON object stands on one line, both ways, as the protocol of MCP wants.
# The words a tool prints are turned aside to the error output of the program,
# so nothing of them can be taken for a message of the protocol.

import importlib.util
import inspect
import json
import os
import sys
import traceback
import typing

PROTOCOL = "2025-06-18"
TOOLS = []
BEHIND = {}
FAULTS = []

# The output the protocol is written to. It is taken before the words of the
# server are read, because those words may move sys.stdout about.
OUT = sys.stdout


def tool(func=None, **mark):
    """Mark a function as a tool of this server: write @tool over it."""

    def register(chosen):
        add(chosen, mark.get("name"), mark.get("description"))
        return chosen

    if callable(func):
        return register(func)
    return register


def note(text):
    """Say something in the log of the program, and never to the protocol."""
    sys.stderr.write(str(text))
    if not str(text).endswith("\n"):
        sys.stderr.write("\n")
    sys.stderr.flush()


def json_type(hint):
    """The kind of an argument, in the words of JSON Schema."""
    if hint is None or hint is inspect.Parameter.empty:
        return "string"
    if hint is str:
        return "string"
    if hint is bool:
        return "boolean"
    if hint is int:
        return "integer"
    if hint is float:
        return "number"
    if hint in (list, tuple, set, frozenset):
        return "array"
    if hint is dict:
        return "object"
    args = [one for one in typing.get_args(hint) if one is not type(None)]
    origin = typing.get_origin(hint)
    if origin is not None:
        if origin in (list, tuple, set, frozenset):
            return "array"
        if origin is dict:
            return "object"
    if len(args) == 1:
        return json_type(args[0])
    return "string"


def one_line(text):
    """The words of a doc name, made of one run of spaces and no more."""
    return " ".join(str(text).split())


def add(chosen, named=None, described=None):
    """Put one function in the list of the tools of this server."""
    name = str(named or getattr(chosen, "__name__", "")).strip()
    if not name or name in BEHIND:
        return
    said = str(described).strip() if described else (inspect.getdoc(chosen) or "")
    shape = {"type": "object", "properties": {}, "required": []}
    try:
        hints = typing.get_type_hints(chosen)
    except Exception:
        hints = {}
    for key, part in inspect.signature(chosen).parameters.items():
        if part.kind in (part.VAR_POSITIONAL, part.VAR_KEYWORD):
            continue
        if part.name in ("self", "cls"):
            continue
        entry = {"type": json_type(hints.get(part.name, inspect.Parameter.empty))}
        if part.default is inspect.Parameter.empty:
            shape["required"].append(part.name)
        else:
            try:
                json.dumps(part.default)
                entry["default"] = part.default
            except Exception:
                pass
        shape["properties"][part.name] = entry
    TOOLS.append(
        {
            "name": name,
            "title": one_line(name.replace("_", " ")),
            "description": one_line(said) or ("Call " + name + "."),
            "inputSchema": shape,
        }
    )
    BEHIND[name] = chosen


def read(path):
    """Read the words of the server. The mark of @tool stands in their own room."""
    holder = {"tool": tool, "note": note, "__name__": "natter_server_code"}
    with open(path, "r", encoding="utf-8") as held:
        words = held.read()
    real = sys.stdout
    sys.stdout = sys.stderr
    try:
        exec(compile(words, path, "exec"), holder)
    finally:
        sys.stdout = real
    marked = list(BEHIND)
    if marked:
        return
    for key, value in holder.items():
        if key.startswith("_") or key in ("tool", "note") or not callable(value):
            continue
        if getattr(value, "__module__", None) != "natter_server_code":
            continue
        if not (inspect.getdoc(value) or "").strip():
            continue
        add(value)


def call(name, parts):
    """Run one tool and give back what the model is to read."""
    chosen = BEHIND.get(name)
    if chosen is None:
        return {"content": [{"type": "text", "text": "No tool of this server is called " + str(name) + "."}], "isError": True}
    given = {}
    for key, part in inspect.signature(chosen).parameters.items():
        if part.kind in (part.VAR_POSITIONAL, part.VAR_KEYWORD):
            continue
        if key in parts:
            given[key] = parts[key]
        elif part.default is inspect.Parameter.empty:
            return {"content": [{"type": "text", "text": "The tool " + name + " wants " + key + ", and nothing came with the call."}], "isError": True}
    real = sys.stdout
    sys.stdout = sys.stderr
    try:
        made = chosen(**given)
    except Exception:
        sys.stdout = real
        said = traceback.format_exc().strip().splitlines()
        return {"content": [{"type": "text", "text": "The tool " + name + " failed: " + (said[-1] if said else "nothing was said")}], "isError": True}
    finally:
        sys.stdout = real
    if made is None:
        text = "The tool ran and gave nothing back."
    elif isinstance(made, str):
        text = made
    else:
        try:
            text = json.dumps(made, indent=2, ensure_ascii=False, default=str)
        except Exception:
            text = str(made)
    return {"content": [{"type": "text", "text": text}]}


def answer(id, result):
    OUT.write(json.dumps({"jsonrpc": "2.0", "id": id, "result": result}, ensure_ascii=False))
    OUT.write("\n")
    OUT.flush()


def refuse(id, code, message):
    OUT.write(json.dumps({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
    OUT.write("\n")
    OUT.flush()


def main():
    if len(sys.argv) > 1:
        try:
            read(sys.argv[1])
        except Exception:
            FAULTS.append(traceback.format_exc())
            note("the server could not be read:\n" + FAULTS[-1])
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            message = json.loads(line)
        except Exception:
            continue
        asked = message.get("id")
        method = message.get("method")
        params = message.get("params") or {}
        if asked is None:
            # A saying and not a question: nothing answers it.
            continue
        if method == "initialize":
            answer(asked, {
                "protocolVersion": params.get("protocolVersion") or PROTOCOL,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": os.path.basename(sys.argv[1] if len(sys.argv) > 1 else "natter"), "version": "0.1.0"},
                "instructions": FAULTS[-1] if FAULTS else "",
            })
        elif method == "ping":
            answer(asked, {})
        elif method == "tools/list":
            answer(asked, {"tools": TOOLS})
        elif method == "tools/call":
            answer(asked, call(params.get("name", ""), params.get("arguments") or {}))
        elif method == "shutdown":
            answer(asked, {})
        else:
            refuse(asked, -32601, "the server has nothing called " + str(method))


if __name__ == "__main__":
    main()
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_tool_names_its_server() {
        assert_eq!(tool_name("bookshop", "search_books"), "mcp__bookshop__search_books");
        assert!(is_tool("mcp__bookshop__search_books"));
        assert!(!is_tool("run_terminal"));
        let (slug, tool) = split_tool("mcp__bookshop__lookup_book").expect("the parts of the name");
        assert_eq!(slug, "bookshop");
        assert_eq!(tool, "lookup_book");
        assert!(split_tool("mcp__bookshop").is_none());
        assert!(split_tool("run_terminal").is_none());
        // A name of a tool that holds the marker of two parts below keeps all of itself, for
        // the split is created at the first of them.
        let (_, tool) = split_tool("mcp__shop__a__b").expect("the parts of the name");
        assert_eq!(tool, "a__b");
        // The whole name is inside the form a chat template reads.
        let long = tool_name(&slug_of("a very long name of a server indeed"), &"t".repeat(90));
        assert!(long.chars().count() <= GREATEST_NAME);
        assert!(long.starts_with(NAME_MARK));
    }

    #[test]
    fn the_name_of_a_server_is_made_of_what_a_name_may_hold() {
        assert_eq!(slug_of("The Book Shop"), "the_book_shop");
        assert_eq!(slug_of("  --  "), "");
        assert_eq!(slug_of("Bookshop!!"), "bookshop");
        assert_eq!(slug_of("BookShop2"), "bookshop2");
        let first = Server {
            name: String::from("Bookshop"),
            slug: String::from("bookshop"),
            ..Server::default()
        };
        let second = Server {
            name: String::from("Bookshop"),
            ..Server::default()
        };
        assert_eq!(slug_for("Bookshop", &[]), "bookshop");
        assert_eq!(slug_for("Bookshop", &[&first]), "bookshop_2");
        assert_eq!(slug_for("", &[&first]), "server");
        // A name of nothing usable still gives a name no other server holds.
        assert_eq!(slug_for("!!!", &[&first, &second]), "server");
    }

    // The tools of two servers that share a name are distinguished by the name of the server,
    // and the model is sent the schema the server gave.
    #[test]
    fn two_servers_of_one_tool_name_are_told_apart() {
        let one = Server {
            id: String::from("one"),
            name: String::from("One"),
            slug: String::from("one"),
            kind: String::from(KIND_STDIO),
            command: String::from("one-server"),
            ..Server::default()
        };
        let other = Server {
            id: String::from("two"),
            name: String::from("Two"),
            slug: String::from("two"),
            kind: String::from(KIND_HTTP),
            url: String::from("http://127.0.0.1:9/mcp"),
            ..Server::default()
        };
        let tool = Tool {
            name: String::from("search"),
            title: String::new(),
            description: String::from("Search the catalog."),
            schema: json!({"type":"object","properties":{"query":{"type":"string"}},"required":["query"]}),
        };
        let made = tool.definition(&one);
        assert_eq!(made["function"]["name"], "mcp__one__search");
        assert_eq!(made["function"]["parameters"]["required"][0], "query");
        assert_eq!(tool.definition(&other)["function"]["name"], "mcp__two__search");
        // The text of the server is in the description, so the model knows where the tool came
        // from.
        assert!(made["function"]["description"]
            .as_str()
            .unwrap_or("")
            .contains("Search the catalog."));
    }

    // The form of the parts of a tool. A server that gave a schema is believed; a server that
    // gave none is given an object of nothing, so the model may still call the tool.
    #[test]
    fn the_shape_of_the_parts_comes_from_the_server() {
        let given = Tool {
            name: String::from("go"),
            schema: json!({"type":"object","properties":{"where":{"type":"string"}}}),
            ..Tool::default()
        };
        assert_eq!(schema_of(&given)["type"], "object");
        assert!(schema_of(&given)["properties"]["where"].is_object());
        let bare = Tool {
            name: String::from("go"),
            ..Tool::default()
        };
        assert_eq!(schema_of(&bare), json!({"type":"object","properties":{}}));
        let empty = Tool {
            name: String::from("go"),
            schema: json!({}),
            ..Tool::default()
        };
        assert_eq!(schema_of(&empty), json!({"type":"object","properties":{}}));
    }

    // The answer of a tool, read the way the protocol means it: the text of the content, and
    // the marker of a failure that worked and failed.
    #[test]
    fn the_answer_of_a_tool_is_read_as_the_protocol_means_it() {
        let good = report_of(&json!({
            "content": [{"type":"text","text":"Found 3 books"}],
            "isError": false,
        }));
        assert!(good.ok);
        assert_eq!(good.output, "Found 3 books");
        let failed = report_of(&json!({
            "content": [{"type":"text","text":"No book titled Solaris"}],
            "isError": true,
        }));
        assert!(!failed.ok);
        assert!(failed.output.contains("Solaris"));
        // An image is kept for the model to be shown with the result, and is named in the words, which
        // never carry its bytes.
        let picture = report_of(&json!({
            "content": [
                {"type":"text","text":"Here is the swatch"},
                {"type":"image","data":"AAAA","mimeType":"image/png"},
            ],
        }));
        assert!(picture.ok);
        assert!(picture.output.contains("picture came back"));
        assert!(picture.output.contains(PICTURE_SHOWN));
        assert!(!picture.output.contains("AAAA"));
        assert_eq!(picture.pictures.len(), 1);
        assert_eq!(picture.pictures[0].data, "data:image/png;base64,AAAA");
        // Too many, nothing in it, or a sound: named, and not kept.
        let many = report_of(&json!({ "content": (0..6).map(|_| json!({"type":"image","data":"AAAA","mimeType":"image/png"})).collect::<Vec<_>>() }));
        assert_eq!(many.pictures.len(), GREATEST_PICTURES);
        assert!(many.output.contains("only the first few"));
        let empty = report_of(&json!({ "content": [{"type":"image","data":"","mimeType":"image/png"}] }));
        assert!(empty.pictures.is_empty() && empty.output.contains("nothing in it"));
        // A tool that answers with a form of its own and no text is answered with that form.
        let shaped = report_of(&json!({ "structuredContent": {"title":"Dune"} }));
        assert!(shaped.output.contains("Dune"));
        let nothing = report_of(&json!({"content": []}));
        assert!(nothing.output.contains("nothing back"));
    }

    // A run of text past the ceiling is cut, and reports that it was.
    #[test]
    fn a_long_answer_is_cut_and_says_so() {
        let long = "x".repeat(GREATEST_OUTPUT + 1000);
        let made = cut(&long);
        assert!(made.chars().count() < long.chars().count());
        assert!(made.contains("cut at"));
    }

    // The text of `tools/list`. A server with nothing to propose is answered with an empty list
    // and not with an error, and the two spellings of the form of the parts are both read.
    #[test]
    fn the_list_of_the_tools_of_a_server_is_read() {
        let list = tools_of(&json!({
            "tools": [
                {"name":"one","title":"One","description":"First.","inputSchema":{"type":"object"}},
                {"name":"two","input_schema":{"type":"object","properties":{}}},
                {"description":"a tool with no name, which is no tool"},
            ]
        }));
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].shown(), "One");
        assert_eq!(list[1].shown(), "two");
        assert_eq!(list[0].schema["type"], "object");
        assert!(tools_of(&json!({})).is_empty());
    }

    // The text of a server of the program itself that bring their own way of speaking are run
    // as they are now; plain functions are run by the runner.
    #[test]
    fn a_whole_server_is_known_by_its_own_words() {
        assert!(brings_its_own_server(
            "from mcp.server import MCPServer\nmcp = MCPServer('Bookshop')\n"
        ));
        assert!(brings_its_own_server(
            "from mcp.server.fastmcp import FastMCP\napp = FastMCP()\n"
        ));
        assert!(!brings_its_own_server(
            "@tool\ndef add(a: int, b: int) -> int:\n    return a + b\n"
        ));
        assert!(!brings_its_own_server("import numpy as np\n"));
    }

    // The runner speaks the verbs of the protocol, and records it in text that a search of the
    // file can find.
    #[test]
    fn the_runner_knows_the_verbs_of_the_protocol() {
        for verb in [
            "initialize",
            "tools/list",
            "tools/call",
            "jsonrpc",
            "inputSchema",
            "isError",
        ] {
            assert!(
                RUNNER.contains(verb),
                "the runner has nothing called {}",
                verb
            );
        }
        assert!(RUNNER.contains("def tool("));
    }

    // The text a new server of the program itself begins with are a server of that type: the
    // marker of @tool over a function, a doc string of its own for every tool, nothing that is
    // not the library of Python, and the rules for an AI at the header of it.
    #[test]
    fn the_template_is_a_server_of_the_program_itself() {
        // The markers of a whole server are the trap. One of them in the text of the template
        // would moves every new server of this type into the other type, where the runner is
        // left out.
        assert!(
            !brings_its_own_server(TEMPLATE),
            "the template names a marker of a whole server, so it is not run by the runner"
        );
        assert!(TEMPLATE.contains("@tool"), "the template has no tool of its own");
        assert!(
            TEMPLATE.trim_start().starts_with("\"\"\""),
            "the template has no head of its own"
        );
        // The header is written for an AI, so it has to name the items an AI would else guess
        // wrong.
        for word in [
            "AI",
            "doc string",
            "standard library",
            "fresh process",
            "eight thousand",
            "int() or float()",
            "@tool(name=",
        ] {
            assert!(
                TEMPLATE.contains(word),
                "the template reports nothing of {}",
                word
            );
        }
        // Every tool of the template has a doc string of one line, for that is all of what the
        // model is informed about it.
        assert!(TEMPLATE.contains("Say hello to one person"));
        assert!(TEMPLATE.contains("Count the words of some text"));
        // A helper of our own, without the marker, so the model is not proposed it.
        assert!(TEMPLATE.contains("def one_run(words):"));
    }

    // The template run for real, the way a new server of this type is run: the tools it
    // proposes, the form of their parts, and the three ways a tool answers.
    #[test]
    fn the_template_of_a_server_is_run_for_real() {
        let root = std::env::temp_dir().join("an-mcp-template-check");
        let held = root.join("settings");
        std::fs::create_dir_all(&held).expect("the place of the check is created");
        config::set_data_dir(held);
        let server = Server {
            id: String::from("templatecheck"),
            name: String::from("Template"),
            slug: String::from("template"),
            kind: String::from(KIND_INTERNAL),
            code: String::from(TEMPLATE),
            ..Server::default()
        };
        let tools = match list(&server) {
            Ok(list) => list,
            Err(problem) => {
                println!("no Python on this machine: {}", problem);
                assert!(problem.contains("could not be started") || problem.contains("Python"));
                return;
            }
        };
        let names: Vec<&str> = tools.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, vec!["hello", "word_count"], "the tools of the template");
        // The helper is not proposed, and the doc string of a tool is what the model reads. An
        // argument with a default of its own is not wanted.
        assert!(!names.contains(&"one_run"));
        let hello = tools
            .iter()
            .find(|one| one.name == "hello")
            .expect("the tool of the template");
        assert!(hello.description.contains("Say hello to one person"));
        assert_eq!(hello.schema["properties"]["name"]["type"], "string");
        assert_eq!(hello.schema["properties"]["loud"]["type"], "boolean");
        assert_eq!(hello.schema["required"], json!(["name"]));
        // A line of text, a form turned into text, and an error informed.
        let said = run(&server, "hello", r#"{"name":"leaf","loud":true}"#);
        assert!(said.ok, "{}", said.output);
        assert_eq!(said.output, "HELLO, LEAF!");
        let counted = run(&server, "word_count", r#"{"text":"one two three","keep":"2"}"#);
        assert!(counted.ok, "{}", counted.output);
        assert!(counted.output.contains("\"count\": 3"));
        assert!(counted.output.contains("one two"));
        let empty = run(&server, "word_count", r#"{"text":"   "}"#);
        assert!(!empty.ok, "an error in a tool was taken for an answer");
        assert!(empty.output.contains("nothing to count"));
        let _ = std::fs::remove_dir_all(&root);
    }

    // A server is only reached when the one item its type needs is in the settings panel, and
    // the type of a word that is none of the three is the stdio server a new server of this
    // program is.
    #[test]
    fn a_server_needs_the_one_thing_its_kind_asks_for() {
        let mut server = Server::default();
        assert_eq!(server.kind(), KIND_STDIO);
        assert!(!server.ready());
        server.url = String::from("http://127.0.0.1:8080/mcp");
        assert!(!server.ready(), "an address is nothing to a stdio server");
        server.command = String::from("  natter-mcp-demo  ");
        assert!(server.ready());
        server.kind = String::from("http");
        assert!(server.ready(), "an address is all of an HTTP server");
        server.url = String::new();
        assert!(!server.ready(), "an HTTP server with no address is not ready");
        server.kind = String::from("nonsense");
        assert_eq!(server.kind(), KIND_STDIO);
        server.kind = String::from(KIND_INTERNAL);
        assert!(!server.ready());
        server.code = String::from("@tool\ndef go() -> str:\n    return 'gone'\n");
        assert!(server.ready());
    }

    // Only the characters an id of this program is made of are let into the place a server of
    // the program itself is written to.
    #[test]
    fn the_place_of_a_server_is_named_safely() {
        assert_eq!(safe_id("a1b2c3d4e5"), "a1b2c3d4e5");
        assert_eq!(safe_id("../../etc"), "etc");
        assert_eq!(safe_id(".."), "server");
        assert_eq!(safe_id("a/b"), "ab");
    }

    // The address of a server on the network. Text that is no address of a web page are
    // refused, so a server of the settings panel can never name a file of the computer.
    #[test]
    fn the_address_of_a_server_is_an_address_of_the_web() {
        assert_eq!(address_of("http://127.0.0.1:8/mcp").unwrap(), "http://127.0.0.1:8/mcp");
        assert!(address_of("https://example.com/mcp").is_ok());
        assert!(address_of("").is_err());
        assert!(address_of("ftp://example.com").is_err());
        assert!(address_of("/tmp/server.py").is_err());
        assert!(address_of("file:///etc/passwd").is_err());
    }

    // The stream of a server that answers with `data:` lines is read as the several messages it
    // holds, and the answer of one object is read as one.
    #[test]
    fn the_two_ways_a_server_answers_are_both_read() {
        let one = messages("{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"tools\":[]}}");
        assert_eq!(one.len(), 1);
        assert_eq!(one[0]["id"], 1);
        let stream = messages(
            "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"tools\":[]}}\n\n",
        );
        assert_eq!(stream.len(), 1);
        assert_eq!(stream[0]["result"]["tools"], json!([]));
        // A saying of the server, and the end of a stream, are passed by.
        assert!(messages("data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\ndata: [DONE]\n").len() == 1);
        assert!(messages("").is_empty());
    }

    // An error in the protocol is informed in text the user can use.
    #[test]
    fn a_fault_of_the_protocol_is_told_in_words() {
        assert!(rpc_fault(&json!({"code":-32601,"message":"Method not found"}))
            .contains("no such method"));
        assert!(rpc_fault(&json!({"code":-32000,"message":"nope"})).contains("-32000"));
        assert_eq!(rpc_fault(&json!({"message":"nope"})), "nope");
    }

    // A server that is not there is answered with text, and not with an error in the program:
    // the model reads that the server could not be reached and goes on with its conversation.
    #[test]
    fn a_server_that_is_not_there_is_answered_with_words() {
        let gone = Server {
            id: String::from("gone"),
            name: String::from("Gone"),
            slug: String::from("gone"),
            kind: String::from(KIND_STDIO),
            command: String::from("natter-server-that-is-not-installed"),
            ..Server::default()
        };
        let report = run(&gone, "go", "{}");
        assert!(!report.ok);
        assert!(report.output.contains("Gone"));
        assert!(report.output.contains("could not be reached"));
    }

    // A whole look at a server of the program itself, over its standard input and its standard
    // output, with the runner of this program and the text of a user. This is the way a tool of
    // an internal server takes to the model, run for real.
    #[test]
    fn a_server_of_the_program_itself_is_run_for_real() {
        let root = std::env::temp_dir().join("an-mcp-runner-check");
        let _ = std::fs::remove_dir_all(&root);
        let held = root.join("settings");
        std::fs::create_dir_all(&held).expect("the place of the check is created");
        config::set_data_dir(held);
        let server = Server {
            id: String::from("runnercheck"),
            name: String::from("Runner"),
            slug: String::from("runner"),
            kind: String::from(KIND_INTERNAL),
            code: String::from(
                r#"
import json


@tool
def add(a: int, b: int) -> int:
    """Add two whole numbers."""
    return a + b


@tool
def greet(name: str, loud: bool = False) -> str:
    """Say hello to one person."""
    said = "hello " + name
    return said.upper() if loud else said


def helper(x):
    return x
"#,
            ),
            ..Server::default()
        };
        let tools = match list(&server) {
            Ok(list) => list,
            Err(problem) => {
                // A computer with no Python is informed, and the check passes for that reason
                // and no other.
                println!("no Python on this machine: {}", problem);
                assert!(problem.contains("could not be started") || problem.contains("Python"));
                return;
            }
        };
        let names: Vec<&str> = tools.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, vec!["add", "greet"], "only the flagged tools are proposed");
        let add = tools
            .iter()
            .find(|one| one.name == "add")
            .expect("the tool the user flagged");
        assert!(add.description.contains("Add two whole numbers"));
        assert_eq!(add.schema["properties"]["a"]["type"], "integer");
        assert_eq!(add.schema["required"], json!(["a", "b"]));
        // The switch with a default of its own is not wanted, and the two words of the call
        // reach the function.
        let greet = tools
            .iter()
            .find(|one| one.name == "greet")
            .expect("the second tool");
        assert_eq!(greet.schema["required"], json!(["name"]));
        let made = run(&server, "greet", &json!({"name":"leaf","loud":true}).to_string());
        assert!(made.ok);
        assert_eq!(made.output, "HELLO LEAF");
        let sum = run(&server, "add", &json!({"a":20,"b":22}).to_string());
        assert_eq!(sum.output, "42");
        // A part the tool wants and the call did not bring is informed, and the model can hear
        // it and ask again.
        let short = run(&server, "add", "{}");
        assert!(!short.ok);
        assert!(short.output.contains("wants a"));
        // A tool that fails records it and reports why, and does not stop the server.
        let bad = run(&server, "nope", "{}");
        assert!(!bad.ok);
        assert!(bad.output.contains("no tool") || bad.output.contains("No tool"));
        let _ = std::fs::remove_dir_all(&root);
    }

    // The same type of server again, and one of its tools run for real: the two pointers, the
    // call, and the text the model is to read.
    #[test]
    fn a_tool_of_a_server_of_the_program_itself_runs_for_real() {
        let root = std::env::temp_dir().join("an-mcp-run-check");
        let held = root.join("settings");
        std::fs::create_dir_all(&held).expect("the place of the check is created");
        config::set_data_dir(held);
        let server = Server {
            id: String::from("runchannel"),
            name: String::from("Run"),
            slug: String::from("run"),
            kind: String::from(KIND_INTERNAL),
            code: String::from(
                r#"
@tool
def twice(word: str) -> str:
    """Say the word twice."""
    return word + " " + word
"#,
            ),
            ..Server::default()
        };
        let made = run(&server, "twice", r#"{"word":"ember"}"#);
        if made.output.contains("could not be started") {
            println!("no Python on this machine: {}", made.output);
            return;
        }
        assert!(made.ok, "{}", made.output);
        assert_eq!(made.output, "ember ember");
        // A tool that is not there is informed in text, and the report is an error in the run
        // and not of the program.
        let missing = run(&server, "no_such_tool", "{}");
        assert!(!missing.ok, "a tool that is not there was taken for a run");
    }

    // The Godot server that comes with the program is an HTTP server at `/mcp` of the port it was
    // given: its tools are read from a server of that address, and nothing is written for it by
    // hand. The server here answers the three calls of a look and nothing else.
    #[test]
    fn a_godot_server_is_reached_at_its_port() {
        let listener = tiny_http::Server::http("127.0.0.1:0").expect("a port is free");
        let port = listener.server_addr().to_ip().expect("an address").port() as u32;
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let kept = seen.clone();
        std::thread::spawn(move || {
            for mut request in listener.incoming_requests().take(3) {
                let mut body = String::new();
                let _ = std::io::Read::read_to_string(request.as_reader(), &mut body);
                kept.lock().unwrap().push(format!("{} {}", request.url(), body.len()));
                let asked: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                let id = asked.get("id").cloned();
                let reply = match (id, asked.get("method").and_then(|one| one.as_str())) {
                    (Some(id), Some("initialize")) => json!({ "jsonrpc": "2.0", "id": id, "result": {
                        "protocolVersion": "2025-06-18", "capabilities": { "tools": {} },
                        "serverInfo": { "name": "godot", "version": "1" } } }),
                    (Some(id), Some("tools/list")) => json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": [
                        { "name": "scene_tree", "description": "The tree of the open scene.",
                          "inputSchema": { "type": "object", "properties": {} } } ] } }),
                    _ => Value::Null,
                };
                let response = if reply.is_null() {
                    tiny_http::Response::from_string("").with_status_code(202)
                } else {
                    tiny_http::Response::from_string(reply.to_string())
                        .with_header(tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap())
                };
                let _ = request.respond(response);
            }
        });
        let server = Server {
            id: String::from("godot"),
            name: String::from("Godot"),
            builtin: String::from("godot"),
            port,
            ..Server::default()
        }
        .clean();
        assert_eq!(server.kind(), KIND_HTTP);
        assert_eq!(server.url, format!("http://127.0.0.1:{port}/mcp"));
        assert!(server.check().is_ok() && server.ready());
        let tools = list(&server).expect("the tools are read");
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "scene_tree");
        assert!(seen.lock().unwrap().iter().all(|line| line.starts_with("/mcp ")), "{:?}", seen.lock().unwrap());
    }

    // A built-in server keeps only what belongs to it: a port a computer has, the address or
    // the line made from it, and the name of the application. A name that is none of the two is
    // dropped, and Blender has no line of its own.
    #[test]
    fn a_builtin_server_is_cleaned_to_its_own_shape() {
        let blender = Server {
            name: String::from("Blender"),
            builtin: String::from("blender"),
            port: 0,
            command: String::from("rm -rf /"),
            url: String::from("http://elsewhere/"),
            path: String::from("  /opt/blender/blender  "),
            ..Server::default()
        }
        .clean();
        assert_eq!(blender.kind(), KIND_STDIO);
        assert_eq!(blender.port, 9876);
        assert!(blender.command.is_empty() && blender.url.is_empty());
        assert_eq!(blender.path, "/opt/blender/blender");
        assert!(blender.check().is_ok());
        let godot = Server { name: String::from("G"), builtin: String::from("godot"), port: 70000, ..Server::default() }.clean();
        assert_eq!(godot.port, 9080, "a port no computer has is the usual one");
        // The computer an application runs on may be another one: the address is kept for both, made
        // into the address of Godot, and refused when it is no address.
        let far = Server { name: String::from("G"), builtin: String::from("godot"), host: String::from(" 192.168.1.20 "), port: 9081, ..Server::default() }.clean();
        assert_eq!(far.host, "192.168.1.20");
        assert_eq!(far.url, "http://192.168.1.20:9081/mcp");
        assert!(far.check().is_ok());
        let v6 = Server { name: String::from("G"), builtin: String::from("godot"), host: String::from("fd00::5"), ..Server::default() }.clean();
        assert_eq!(v6.url, "http://[fd00::5]:9080/mcp");
        let blender = Server { name: String::from("B"), builtin: String::from("blender"), host: String::from("studio-pc.lan"), ..Server::default() }.clean();
        assert_eq!(blender.host, "studio-pc.lan");
        assert!(blender.check().is_ok());
        for bad in ["http://10.0.0.5", "10.0.0.5:9876", "two words"] {
            let made = Server { name: String::from("B"), builtin: String::from("blender"), host: String::from(bad), ..Server::default() }.clean();
            assert!(made.check().is_err(), "{bad}");
        }
        let other = Server { name: String::from("Mine"), builtin: String::from("unity"), command: String::from("x"), ..Server::default() }.clean();
        assert!(other.builtin.is_empty() && other.port == 0 && other.host.is_empty());
    }
}
