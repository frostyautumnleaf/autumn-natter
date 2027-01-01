// Remote mode. It runs the same engine as the desktop window, and serves one web page for the
// other computers of the local network.
//
// The page requests the state with a short poll. Nothing is pushed to the browser: the text of
// an answer arrives with the next poll. This keeps the server small, and a local network
// answers fast enough for it.
//
// Only a computer of the local network may open the page. A stranger on the internet is
// refused, even when the router maps the port.
//
// Everything between the browser and this program is encrypted: TLS 1.3 with AES-256 and a key
// exchange that a quantum computer does not break (see `secure.rs`). The web server itself
// listens on this computer only; the door in front of it (`front.rs`) is what the network
// reaches. The page has no password. A browser that is new to this program is shown a code, and
// the user types that code here, in the terminal of the program (see `access.rs`).

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tiny_http::{Header, Request, Response, Server};

use crate::access::{self, Access};
use crate::config::Config;
use crate::engine::Engine;
use crate::front::Front;
use crate::link;
use crate::secure;
use crate::upnp;
use crate::util;
use crate::web;

// How long one wait for a request lasts. After every wait the loop checks whether the program was
// asked to end, so Ctrl-C, SIGTERM and the closing of the terminal end the run in an orderly way.
const WAIT: Duration = Duration::from_millis(200);

// The page, and the icon of the program, which the page requests once. The same file is the
// marker of the tab: the page names it with `<link rel="icon">`, and a browser that does not
// read that requests `/favicon.ico` on its own. The file is a marker of lines, so one file
// serves every size of tab.
const ICON: &[u8] = include_bytes!("../assets/icons/autumn-natter.svg");

// Serve the page until the program is asked to stop.
pub fn start(cfg: Config) -> Result<(), String> {
    let port = cfg.remote_port;
    let upnp_enabled = cfg.upnp_enabled;
    // The engine is the same one the desktop window drives.
    let mut engine = Engine::start(cfg);
    engine.set_computer_use_available(false);
    engine.keep_llama_current();

    let lan = util::lan_address();
    let bind = lan.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    // The web server listens on this computer only. The network reaches the door in front of it.
    let server = Server::http("127.0.0.1:0").map_err(|e| format!("Cannot start the web server: {}", e))?;
    let inner = server.server_addr().to_ip().ok_or_else(|| String::from("The web server has no address"))?;
    let folder = crate::config::paths().data.join("tls");
    let identity = secure::Identity::open(&folder, &secure::names_of(bind))?;
    let print = identity.fingerprint();
    let listener = TcpListener::bind((bind, port)).map_err(|e| format!("Cannot listen on port {}: {}", port, e))?;
    let front = Front::start(listener, identity.server_config()?, inner);
    let door = Door {
        access: Arc::new(Access::open(folder.join("browsers.json"))),
        cookie: format!("natter_browser_{port}"),
    };
    listen_for_codes(door.access.clone());

    println!("Autumn Natter serves the page on https://{}:{}", bind, port);
    println!("Open that address in a browser on another computer.");
    println!("Everything that crosses the network is encrypted: TLS 1.3, AES-256, post-quantum key exchange.");
    println!("The certificate is made by this computer, so a browser warns about it once. Its SHA-256 fingerprint is:");
    println!("  {}", secure::written(&print));
    println!("A browser that opens the page for the first time shows a code. Type that code here, and press Enter, to let it in.");
    if lan.is_none() {
        println!("No local network address was found, so only this machine can connect.");
    }
    // The router is only asked when the user switched this on in the settings.
    let mapping = if upnp_enabled {
        match upnp::open(port) {
            Ok(guard) => {
                println!("The router maps port {} to this computer.", port);
                Some(guard)
            }
            Err(problem) => {
                println!("The router did not map the port: {}", problem);
                None
            }
        }
    } else {
        None
    };

    // What asks the program to end leaves the loop below, so the model is taken out of the memory and the router
    // removes the mapping. A router drops a mapping by itself when the program does not answer.
    util::watch_for_end();

    loop {
        if util::end_asked() {
            break;
        }
        match server.recv_timeout(WAIT) {
            // The link answers on threads of its own: loading a model takes minutes, and an answer is
            // streamed for as long as the model writes it.
            Ok(Some(request)) => {
                // Only what came through the door is answered, and it is known who it came from.
                let Some(caller) = front.caller(request.remote_addr()) else {
                    let _ = request.respond(text_response("This address is only reached through the encrypted port.", 403));
                    continue;
                };
                if link::is_link(request.url().split('?').next().unwrap_or("")) {
                    if !link::lan_only(Some(caller)) {
                        let _ = request.respond(text_response("Only a computer on the local network may use the models of this one.", 403));
                        continue;
                    }
                    let host = engine.link_host();
                    std::thread::spawn(move || link::handle(&host, request, Some(caller), &print));
                } else {
                    handle(&engine, request, caller, &door);
                }
            }
            Ok(None) => {}
            Err(problem) => eprintln!("autumn-natter: the web server had a problem: {}", problem),
        }
    }

    // The terminal may be what was closed, and `println` ends the program when it cannot write.
    let _ = writeln!(std::io::stdout(), "autumn-natter: the page is closed, the model is leaving the memory");
    engine.shutdown();
    // Dropping the guard asks the router to take the mapping away again.
    drop(mapping);
    Ok(())
}

// Send an answer. This thread answers everybody, and an answer is sent at the speed of the one who reads it: a large one goes out
// on a thread of its own, so that a download does not hold up all the rest of the page.
const SENT_AT_ONCE: usize = 64 * 1024;

fn send<R: Read + Send + 'static>(request: Request, response: Response<R>) {
    if response.data_length().is_some_and(|length| length <= SENT_AT_ONCE) {
        let _ = request.respond(response);
    } else {
        std::thread::spawn(move || request.respond(response));
    }
}

// Answer one request.
fn handle(engine: &Engine, mut request: Request, caller: SocketAddr, door: &Door) {
    let url = request.url().to_string();
    let (path, query) = split_url(&url);
    let method = request.method().as_str().to_string();

    if !link::lan_only(Some(caller)) {
        let text = "Only a computer on the local network may open this page.";
        send(request, text_response(text, 403));
        return;
    }
    // A browser that was not let in is told how to be, and shown nothing else.
    let secret = cookie_of(&request, &door.cookie);
    let known = door.access.allows(secret.as_deref());
    if !known && !matches!((method.as_str(), path.as_str()), ("GET", "/autumn-natter.svg") | ("GET", "/favicon.ico")) {
        ask_to_be_let_in(request, &method, &path, secret, caller, door);
        return;
    }

    match (method.as_str(), path.as_str()) {
        ("GET", "/") => {
            send(request, 
                Response::from_string(web::page())
                    .with_header(content_type("text/html; charset=utf-8"))
                    .with_header(header("cache-control", "no-store")),
            );
        }
        ("GET", "/frontend/markdown.js") => {
            send(request, Response::from_string(include_str!("../frontend/markdown.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/frontend/corporate.js") => {
            send(request, Response::from_string(include_str!("../frontend/corporate.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/agentic-browser.js") => {
            send(request, Response::from_string(include_str!("../frontend/agentic-browser.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/page-agent.js") => {
            send(request, Response::from_string(include_str!("../frontend/page-agent.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/agent-pointer.js") => {
            send(request, Response::from_string(include_str!("../frontend/agent-pointer.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/autumn-natter.svg") | ("GET", "/favicon.ico") => {
            send(request, 
                Response::from_data(ICON)
                    .with_header(content_type("image/svg+xml"))
                    // The icon never changes while the program runs.
                    .with_header(header("cache-control", "public, max-age=86400")),
            );
        }
        ("GET", "/api/access") => {
            send(request, json_response(&json!({ "allowed": true })).with_header(header("cache-control", "no-store")));
        }
        ("GET", "/api/state") => {
            let snap = engine.snapshot();
            let value = web::state(&snap, query_u64(&query, "since"));
            send(request, json_response(&value));
        }
        ("GET", "/api/browser_page") => {
            let tab = query_value(&query, "tab").parse::<u64>().unwrap_or(0);
            match engine.browser_page(tab) {
                Some((url, html)) => {
                    // Modules that stand alone are written into the page: the frame's origin is opaque.
                    let html = crate::page_proxy::prepare(&html, &url);
                    send(request, json_response(&serde_json::json!({"url":url,"html":html}))
                        .with_header(header("cache-control", "no-store")));
                }
                None => {
                    send(request, json_status(404, "That browser page is no longer available."));
                }
            }
        }
        // One attachment of a message, for the block the page draws. The text of a file and the
        // bytes of an image return under the same three words: name, type, data.
        ("GET", "/api/attachment") => {
            let id = query_value(&query, "id");
            match engine.attachment(&id) {
                Some(record) => {
                    let value = json!({
                        "name": record.name,
                        "mime": record.mime,
                        "data": record.data,
                        "text": record.text,
                    });
                    send(request, json_response(&value));
                }
                None => {
                    send(request, json_status(404, "That attachment is not here"));
                }
            }
        }
        // All of the plan of the open chat, for the window that reads it at a click on the
        // heading over the conversation.
        ("GET", "/api/plan") => match engine.plan() {
            Some(words) => {
                send(request, json_response(&json!({ "words": words })));
            }
            None => {
                send(request, json_status(404, "This chat has no plan"));
            }
        },
        // The settings panel. The page of the remote mode reads the same settings the window of
        // the program reads, and writes them back with a call of its own.
        ("GET", "/api/config") => {
            send(request, json_response(&web::config_value(engine)));
        }
        ("GET", "/api/engines") => {
            send(request, json_response(&web::engines_value(engine)));
        }
        ("GET", "/api/repositories") => {
            send(request, json_response(&web::repositories_value(engine)));
        }
        // The pre-written prompts of the Program tab. Without an id the call gives the lines of
        // the table; with one it gives the text of that prompt, for the user asked to read it.
        ("GET", "/api/prompts") => {
            let id = query_value(&query, "id");
            send(request, json_response(&web::prompts_value(&id)));
        }
        ("GET", "/api/model_settings") => {
            let id = query_value(&query, "id");
            send(request, json_response(&web::model_settings_value(engine, &id)));
        }
        // The logs, for the Logs tab: the output of llama-server, and the log the program
        // writes of its own work. The list is requested on its own, and one log with it, for a
        // log is far too big to come with the state of the page. The type of the log comes with
        // the request, and a word that is neither type is read as the log of llama-server. The
        // servers of the user's own, whole, for the MCP tab of the settings. The state carries
        // their names and their tools, and nothing of the text a server of the program itself
        // is made of.
        ("GET", "/api/mcp") => {
            send(request, json_response(&web::mcp_value(engine)));
        }
        // The embedding model of the sources, for the section at the top of the Program tab, and
        // the sources of the open chat, for their pop-up. Both are read again while a download or
        // a counting is going on, and neither comes with the state of the page.
        ("GET", "/api/embed_state") => {
            send(request, json_response(&engine.embedding_state()));
        }
        ("GET", "/api/sources_list") => {
            send(request, json_response(&engine.sources_value()));
        }
        // The two addresses of the Logs tab do not hold the word "log": content blockers refuse
        // an address with `/log?id=` in it, taking it for a tracker, and the tab was then empty.
        ("GET", "/api/journals") => {
            let kind = crate::logs::Kind::of_word(&query_value(&query, "kind"));
            send(request, log_json_response(&web::logs_value(kind)));
        }
        ("GET", "/api/journal") => {
            let kind = crate::logs::Kind::of_word(&query_value(&query, "kind"));
            let id = query_value(&query, "id");
            let value = web::log_value(kind, &id, query_u64(&query, "tail"));
            // A log that is not here answers with the text of an error, and with the number
            // that records it as well.
            let answer = log_json_response(&value);
            send(request, 
                if value.get("ok").and_then(|v| v.as_bool()) == Some(false) {
                    answer.with_status_code(404)
                } else {
                    answer
                },
            );
        }
        // A file the user was proposed by the download tool. The name is the one the block
        // carries, and only the working directory of the open chat is opened for it: the rule of the
        // sandbox lies over a download as it lies over a command. The bytes return as an
        // attachment, so the browser keeps the name the block showed rather than the type it
        // guessed.
        ("GET", "/api/gift") => {
            let asked = query_value(&query, "path");
            match engine.gift(&asked) {
                Some((name, kind, bytes)) => {
                    send(request, bytes_response(&name, &kind, bytes));
                }
                None => {
                    send(request, json_status(404, "That file is not of this chat"));
                }
            }
        }
        // All of an propose at once, wound into one archive in the memory. The names come as
        // several `path` text of the query, and the archive is never written out to the
        // working directory of the chat.
        ("GET", "/api/gift_zip") => {
            let asked = query_values(&query, "path");
            match engine.gift_zip(&asked) {
                Some((name, bytes)) => {
                    send(request, bytes_response(&name, "application/zip", bytes));
                }
                None => {
                    send(request, json_status(404, "None of those files is here"));
                }
            }
        }
        // The contents of one file of a show. The window over the contents of a file requests
        // it by the name the block of the show carries. The rule of the working directory follows the
        // state of the sandbox of the chat that is open, and a type the window has no way of
        // showing is refused, so the route reads no more than the tool would have put in the
        // window.
        // The files of the folder of a chat, for the general sidebar.
        ("GET", "/api/workspace") => {
            let value = web::workspace_value(
                engine,
                &query_value(&query, "what"),
                &query_value(&query, "chat"),
                &query_value(&query, "path"),
                false,
            );
            send(request, json_response(&value).with_header(header("cache-control", "no-store")));
        }
        // A board of a design, as a page or a picture to keep. The picture takes a browser some seconds, in which the other calls
        // of the page go on.
        ("GET", "/api/mockup_file") => {
            let saver = engine.mockup_saver(&query_value(&query, "chat"));
            let asked: Vec<String> = ["design", "board", "kind"].iter().map(|key| query_value(&query, key)).collect();
            std::thread::spawn(move || {
                let _ = match saver.and_then(|saver| saver.file(&asked[0], &asked[1], &asked[2])) {
                    Ok((name, kind, bytes)) => request.respond(Response::from_data(bytes)
                        .with_header(content_type(kind))
                        .with_header(header("content-disposition", &attachment(&name)))
                        .with_header(header("cache-control", "no-store"))),
                    Err(why) => request.respond(json_status(409, &why)),
                };
            });
        }
        // One of those files as it is, to be opened with a program of the other computer. It is
        // sent as it is read, so its size does not matter.
        ("GET", "/api/workspace_file") => {
            let asked = query_value(&query, "path");
            let found = engine.handed_out(&query_value(&query, "chat"), &asked, false).ok();
            match found {
                // The size of an archive is not known before it is written, so it goes out as it is made.
                Some((root, path, name)) if path.is_dir() => {
                    let called = attachment(&format!("{name}.zip"));
                    match crate::folderzip::read(root, path, name) {
                        Ok(archive) => send(request, Response::new(tiny_http::StatusCode(200), Vec::new(), archive, None, None)
                            .with_header(content_type("application/zip"))
                            .with_header(header("content-disposition", &called))
                            .with_header(header("cache-control", "no-store"))),
                        Err(problem) => send(request, json_status(500, &problem.to_string())),
                    }
                }
                Some((_, path, name)) if path.is_file() => match std::fs::File::open(&path) {
                    Ok(file) => send(request, Response::from_file(file)
                        .with_header(content_type("application/octet-stream"))
                        .with_header(header("content-disposition", &attachment(&name)))
                        .with_header(header("cache-control", "no-store"))),
                    Err(_) => send(request, json_status(404, "That file cannot be read")),
                },
                _ => send(request, json_status(404, "That file is not there")),
            }
        }
        ("GET", "/tasks-panel.js") => {
            send(request, Response::from_string(include_str!("../frontend/tasks-panel.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/safe-copy.js") => {
            send(request, Response::from_string(include_str!("../frontend/safe-copy.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/board.js") => {
            send(request, Response::from_string(include_str!("../frontend/board.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/image-tools.js") => {
            send(request, Response::from_string(include_str!("../frontend/image-tools.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/link-panel.js") => {
            send(request, Response::from_string(include_str!("../frontend/link-panel.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/computer-use.js") => {
            send(request, Response::from_string(include_str!("../frontend/computer-use.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/live-weights.js") => {
            send(request, Response::from_string(include_str!("../frontend/live-weights.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/welcome.js") => {
            send(request, Response::from_string(include_str!("../frontend/welcome.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/subchat-panel.js") => {
            send(request, Response::from_string(include_str!("../frontend/subchat-panel.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/progress-list.js") => {
            send(request, Response::from_string(include_str!("../frontend/progress-list.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/changed-files.js") => {
            send(request, Response::from_string(include_str!("../frontend/changed-files.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/viewed-images.js") => {
            send(request, Response::from_string(include_str!("../frontend/viewed-images.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/reading-status.js") => {
            send(request, Response::from_string(include_str!("../frontend/reading-status.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/send-message.js") => {
            send(request, Response::from_string(include_str!("../frontend/send-message.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/players-panel.js") => {
            send(request, Response::from_string(include_str!("../frontend/players-panel.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-cache")));
        }
        ("GET", "/mockup-canvas.js") => {
            send(request, Response::from_string(include_str!("../frontend/mockup-canvas.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/files-panel.js") => {
            send(request, Response::from_string(include_str!("../frontend/files-panel.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/engines-panel.js") => {
            send(request, Response::from_string(include_str!("../frontend/engines-panel.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/chat-search.js") => {
            send(request, Response::from_string(include_str!("../frontend/chat-search.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/message-heading.js") => {
            send(request, Response::from_string(include_str!("../frontend/message-heading.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/markdown-copy.js") => {
            send(request, Response::from_string(include_str!("../frontend/markdown-copy.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/draft-markdown.js") => {
            send(request, Response::from_string(include_str!("../frontend/draft-markdown.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/commands.js") => {
            send(request, Response::from_string(include_str!("../frontend/commands.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/skills.js") => {
            send(request, Response::from_string(include_str!("../frontend/skills.js"))
                .with_header(content_type("text/javascript; charset=utf-8"))
                .with_header(header("cache-control", "no-store")));
        }
        ("GET", "/api/display") => {
            let asked = query_value(&query, "path");
            match engine.display_of(&asked) {
                Some((name, kind, bytes)) => {
                    send(request, bytes_response(&name, &kind, bytes));
                }
                None => {
                    send(request, json_status(
                        404,
                        "That file is not here, or it is not a type the window shows",
                    ));
                }
            }
        }
        ("POST", _) => {
            let mut body = String::new();
            // A call with no body is allowed, so a read error is not a problem.
            let _ = request.as_reader().read_to_string(&mut body);
            // The calls of the Live weights window wait for the engine of the model, and this thread answers everybody.
            if let Some(asked) = web::live_waits(path.as_str(), &body) {
                std::thread::spawn(move || {
                    send(request, json_response(&web::live_told(crate::live::call(&asked))));
                });
                return;
            }
            let value = web::action(engine, path.as_str(), &body);
            send(request, json_response(&value));
        }
        _ => {
            send(request, json_status(404, "There is nothing at that address"));
        }
    }
}

// What the door of the web server holds: the browsers let in, and the name of the cookie a browser proves it by.
struct Door {
    access: Arc<Access>,
    cookie: String,
}

// The value of one cookie of the request.
fn cookie_of(request: &Request, name: &str) -> Option<String> {
    request
        .headers()
        .iter()
        .filter(|one| one.field.as_str().as_str().eq_ignore_ascii_case("cookie"))
        .flat_map(|one| one.value.as_str().split(';').map(str::trim).map(str::to_string).collect::<Vec<_>>())
        .find_map(|pair| pair.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')).map(str::to_string))
        .filter(|value| !value.is_empty() && value.len() <= 128 && value.chars().all(|c| c.is_ascii_alphanumeric()))
}

// A browser the user of this program has not let in. The page it is shown holds a code, and the user types that code
// in the terminal of the program.
fn ask_to_be_let_in(request: Request, method: &str, path: &str, secret: Option<String>, caller: SocketAddr, door: &Door) {
    match (method, path) {
        ("GET", "/") => {
            let address = caller.ip().to_string();
            let Some(asked) = door.access.ask(secret.as_deref(), &address) else {
                let _ = request.respond(text_response("Too many browsers wait to be let in. Try again later.", 429));
                return;
            };
            if asked.first {
                let spaced = format!("{} {}", &asked.code[..3], &asked.code[3..]);
                println!("autumn-natter: a browser at {address} asks to open the page. Its code is {spaced}. Type the code here and press Enter to let it in.");
            }
            let mut answer = Response::from_string(access::waiting_page(&asked.code))
                .with_header(content_type("text/html; charset=utf-8"))
                .with_header(header("cache-control", "no-store"));
            if let Some(secret) = asked.secret {
                answer = answer.with_header(header(
                    "set-cookie",
                    &format!("{}={}; Path=/; Max-Age=31536000; Secure; HttpOnly; SameSite=Strict", door.cookie, secret),
                ));
            }
            let _ = request.respond(answer);
        }
        ("GET", "/api/access") => {
            let code = secret.as_deref().and_then(|secret| door.access.code_of(secret));
            let _ = request.respond(json_response(&json!({ "allowed": false, "code": code })).with_header(header("cache-control", "no-store")));
        }
        _ => {
            let _ = request.respond(json_status(401, "This browser has not been let in yet").with_header(header("cache-control", "no-store")));
        }
    }
}

// The user types the code a browser shows, here, to let that browser in.
fn listen_for_codes(access: Arc<Access>) {
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            let Ok(line) = line else { break };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if line.eq_ignore_ascii_case("forget") {
                access.forget();
                println!("autumn-natter: every browser has to be let in again.");
            } else if let Some(address) = access.let_in(line) {
                println!("autumn-natter: the browser at {address} is let in.");
            } else {
                println!("autumn-natter: no browser waits with that code. Type forget to take every browser out.");
            }
        }
    });
}

// Split "a/b?x=1" into the path and the query.
fn split_url(url: &str) -> (String, String) {
    match url.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (url.to_string(), String::new()),
    }
}

// A text from the query of the page, for example id=ab12cd34ef. A missing text gives an empty
// string, and the code behind it answers for that.
fn query_value(query: &str, key: &str) -> String {
    for pair in query.split('&') {
        let mut parts = pair.splitn(2, '=');
        if parts.next() == Some(key) {
            return parts
                .next()
                .map(|value| urlencoding::decode(value).unwrap_or_default().into_owned())
                .unwrap_or_default();
        }
    }
    String::new()
}

// Every value a note about the query carries. The button that takes all of an propose at once
// sends one `path` word for each file of it, so the same name returns several times.
fn query_values(query: &str, key: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for pair in query.split('&') {
        let mut parts = pair.splitn(2, '=');
        if parts.next() == Some(key) {
            if let Some(value) = parts.next() {
                out.push(urlencoding::decode(value).unwrap_or_default().into_owned());
            }
        }
    }
    out
}

// A number from the query of the page, for example since=41.
fn query_u64(query: &str, key: &str) -> Option<u64> {
    for pair in query.split('&') {
        let mut parts = pair.splitn(2, '=');
        if parts.next() == Some(key) {
            if let Some(value) = parts.next() {
                if let Ok(number) = value.parse::<u64>() {
                    return Some(number);
                }
            }
        }
    }
    None
}

fn json_response(value: &serde_json::Value) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(value.to_string())
        .with_header(content_type("application/json; charset=utf-8"))
}

// The log list and its text change while the browser keeps the tab open. Do not let a browser
// or a proxy reuse an earlier empty list or an older read of a log for the next request.
fn log_json_response(value: &serde_json::Value) -> Response<std::io::Cursor<Vec<u8>>> {
    json_response(value).with_header(header("cache-control", "no-store"))
}

// The bytes of a file the user was proposed. The name goes into the answer as an attachment, so
// the browser keeps the name the block showed instead of the type it guessed, and the file is
// never opened in the page. A name of another alphabet is written twice over: once the plain
// way, for a browser that reads only that, and once as the bytes of UTF-8 with the awkward
// letters written as numbers.
fn bytes_response(
    name: &str,
    kind: &str,
    bytes: Vec<u8>,
) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_data(bytes)
        .with_header(content_type(kind))
        .with_header(header("content-disposition", &attachment(name)))
        // The file is of this chat and of this moment: a page that kept an old copy of it would
        // hand out text that is no longer the work.
        .with_header(header("cache-control", "no-store"))
}

// The header that has a browser keep a file under this name.
fn attachment(name: &str) -> String {
    format!("attachment; filename=\"{}\"; filename*=UTF-8''{}", plain_name(name), percent_of(name))
}

// A name the plain way round in a header: the quotes and the markers that end a line are taken
// out, for they would end the header itself.
fn plain_name(name: &str) -> String {
    name.chars()
        .map(|ch| match ch {
            '"' | '\\' | '\n' | '\r' => '-',
            other => other,
        })
        .collect()
}

// The letters a header cannot carry written as numbers, which is how a name of another alphabet
// reaches the browser whole.
fn percent_of(name: &str) -> String {
    let mut out = String::new();
    for byte in name.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' | b'(' | b')' => {
                out.push(*byte as char);
            }
            other => out.push_str(&format!("%{:02X}", other)),
        }
    }
    out
}

// A JSON answer with a status number that is not 200.
fn json_status(code: u16, text: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    json_response(&web::refused(text)).with_status_code(code)
}

fn text_response(text: &str, code: u16) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(text.to_string())
        .with_header(content_type("text/plain; charset=utf-8"))
        .with_status_code(code)
}

// A header of the answers. The two names are the only ones that are needed.
fn content_type(value: &str) -> Header {
    header("content-type", value)
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes())
        .unwrap_or_else(|_| Header::from_bytes("content-type", "text/plain").unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    // A file on its way to a slow reader: the folders of the general sidebar open meanwhile.
    #[test]
    fn a_download_does_not_hold_up_the_page() {
        let _guard = crate::config::test_turn();
        crate::config::set_data_dir(std::path::PathBuf::from("uidata/web-tests"));
        let _ = crate::config::ensure_dirs();
        let home = std::env::current_dir().unwrap().join("uidata/web-tests/big-download");
        let folder = home.join("repository-ab12cd34ef");
        std::fs::create_dir_all(folder.join("inner")).unwrap();
        std::fs::write(folder.join("inner/note.txt"), "a note").unwrap();
        let size = 48 * 1024 * 1024;
        std::fs::File::create(folder.join("big.bin")).unwrap().set_len(size).unwrap();
        let engine = Engine::start(Config { repositories_dir: home.display().to_string(), ..Config::default() });
        let door = Door { access: Arc::new(Access::open(home.join("browsers.json"))), cookie: String::from("natter_test") };
        let asked = door.access.ask(None, "127.0.0.1").unwrap();
        door.access.let_in(&asked.code).unwrap();
        let cookie = format!("natter_test={}", asked.secret.unwrap());
        let server = Server::http("127.0.0.1:0").unwrap();
        let address = server.server_addr().to_ip().unwrap();
        let place = "repo:ab12cd34ef";
        let ask = |path: String| {
            let mut stream = std::net::TcpStream::connect(address).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(stream, "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n").unwrap();
            stream
        };
        let over = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !over.load(std::sync::atomic::Ordering::SeqCst) {
                    if let Ok(Some(request)) = server.recv_timeout(Duration::from_millis(50)) {
                        let caller = *request.remote_addr().unwrap();
                        handle(&engine, request, caller, &door);
                    }
                }
            });
            // The download has begun, and nobody reads on.
            let mut slow = ask(format!("/api/workspace_file?chat={place}&path=big.bin"));
            let mut first = [0u8; 12];
            let begun = slow.read_exact(&mut first);
            let mut listed = String::new();
            let answered = ask(format!("/api/workspace?what=list&chat={place}&path=")).read_to_string(&mut listed);
            let mut rest = Vec::new();
            let all = slow.read_to_end(&mut rest);
            // A folder comes as an archive that is called after it, and the whole repository under its name.
            let mut packed = Vec::new();
            let inner = ask(format!("/api/workspace_file?chat={place}&path=inner")).read_to_end(&mut packed);
            let packed = String::from_utf8_lossy(&packed).into_owned();
            let mut whole = ask(format!("/api/workspace_file?chat={place}&path="));
            let mut start = [0u8; 400];
            let whole = whole.read(&mut start).map(|read| String::from_utf8_lossy(&start[..read]).into_owned()).unwrap_or_default();
            let mut out = String::new();
            let _ = ask(format!("/api/workspace_file?chat={place}&path=../..")).read_to_string(&mut out);
            over.store(true, std::sync::atomic::Ordering::SeqCst);
            assert!(begun.is_ok() && &first == b"HTTP/1.1 200", "{}", String::from_utf8_lossy(&first));
            assert!(answered.is_ok() && listed.contains("\"inner\""), "the folder waited for the download: {answered:?} {listed}");
            assert!(all.is_ok() && rest.len() as u64 > size, "{} bytes of the file came", rest.len());
            assert!(inner.is_ok() && packed.starts_with("HTTP/1.1 200") && packed.contains("filename=\"inner.zip\"") && packed.contains("inner/note.txt") && packed.contains("PK\u{5}\u{6}"), "{packed}");
            assert!(whole.contains("filename=\"repository.zip\""), "{whole}");
            assert!(out.starts_with("HTTP/1.1 404"), "{out}");
        });
        let _ = std::fs::remove_dir_all(&home);
    }
}
