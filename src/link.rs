// The link: one computer runs the models, and another computer does all the work.
//
// A computer that runs `--remote` is the HOST. It holds the models and nothing of the user's
// work. A desktop program that is connected to it is the CLIENT. Everything of the user's work
// stays on the client: the chats, the repositories, every tool, every file path, every system
// prompt. The only thing that crosses the link is the thinking itself - the requests to the model
// and its answers - and the model list with the settings of each model, which the host owns.
//
// The steps:
//
// 1. The client asks the host to be let in (`POST /link/pair`). The host shows a window on its page
//    that names the computer and asks the user there to allow it or refuse it. Nothing else is
//    answered until it was allowed. The answer is a token that is good until the host program ends.
// 2. The client reads the models of the host with their settings (`GET /link/models`) and takes
//    them in place of its own list for as long as the link stands.
// 3. When a chat of the client needs a model, the client asks the host to have it loaded
//    (`POST /link/serve`), and the host loads it with its own settings of that model.
// 4. The client opens a bridge on its own computer: a small server at an address of the local
//    machine that hands every request on to the server of the host, with the token on it, and gives
//    the answers back as they come. To the rest of the program it is just a llama-server that is
//    running here, so nothing of the rest has to know that the model is somewhere else.
//
// Everything that crosses the link is TLS 1.3 with AES-256 and a post-quantum key exchange (see `secure.rs`). The host
// makes a certificate of its own, and nobody vouches for it, so the two computers check each other by a code: both
// work it out from the certificate the client was shown and from the request, and the host's window shows its code
// beside Allow. The client holds to the certificate it saw first for as long as the link stands. A computer that
// sits between the two has a certificate of its own, and the two codes then differ.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, StatusCode};

use crate::config::ModelSettings;
use crate::secure::{self, Fingerprint, Pin};

// The port the remote mode listens on when the address names none.
pub const DEFAULT_PORT: u16 = 8723;

// How long the host waits for its user to answer, and how long the client waits for the host.
pub const ANSWER_WAIT: Duration = Duration::from_secs(180);

// One model of the host, as the client is told of it. The client has no files of it: everything it has to
// know to talk to the model is here, read by the host from its own disk.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LinkModel {
    // The id the host knows the model by.
    pub id: String,
    pub name: String,
    // GGUF or Safetensors.
    pub kind: String,
    // Whether the model can be shown pictures: a projector stands beside it on the host.
    pub vision: bool,
    // The chat template the model writes with, from the model or from its settings.
    pub template: String,
    // The settings of the model on the host. They are the ones the model is loaded with there, and the ones the
    // client reads for everything it does that depends on them.
    pub settings: ModelSettings,
}

// What the host says of a model it has loaded for the client.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Served {
    pub ctx_total: u64,
    pub video: bool,
    pub splits_tools: bool,
    pub notes: Vec<String>,
}

// Where a request to be let in stands.
#[derive(Clone, Debug, PartialEq)]
pub enum PairState {
    Waiting,
    Allowed(String),
    Refused,
}

// What the host has to answer with. The host program fills it in out of its engine, and the tests
// out of a few lines.
pub trait Hooks: Send + Sync {
    // A computer asks to be let in. The id of the request goes back. `print` is the fingerprint of the certificate of
    // this host, which the code shown to the user is worked out from.
    fn pair(&self, name: &str, address: &str, print: &Fingerprint) -> String;
    fn pair_state(&self, id: &str) -> Option<PairState>;
    fn token_ok(&self, token: &str) -> bool;
    fn revoke(&self, token: &str);
    fn models(&self) -> Vec<LinkModel>;
    // The cards of the host, which the settings of its models speak of.
    fn gpus(&self) -> Vec<crate::gpu::Gpu>;
    // Have the model loaded, and wait until it is. It may take minutes.
    fn serve(&self, model_id: &str) -> Result<Served, String>;
    // The address of the server the host has up now.
    fn upstream(&self) -> Option<String>;
}

// True when a caller is on this computer or inside the local network, and nowhere else: loopback, the private ranges
// and the link-local ones, for IPv4 and IPv6, and an IPv6 address that only carries one of those. A caller whose address is
// not known is not trusted. The page of the remote mode and the link both use this one rule.
pub fn lan_only(caller: Option<std::net::SocketAddr>) -> bool {
    use std::net::{IpAddr, Ipv4Addr};
    fn v4(ip: Ipv4Addr) -> bool {
        ip.is_loopback() || ip.is_private() || ip.is_link_local()
    }
    match caller.map(|one| one.ip()) {
        Some(IpAddr::V4(ip)) => v4(ip),
        Some(IpAddr::V6(ip)) => match ip.to_ipv4_mapped() {
            Some(inner) => v4(inner),
            // fc00::/7 is the private range, fe80::/10 the link-local range.
            None => ip.is_loopback() || (ip.octets()[0] == 0xfe && (ip.octets()[1] & 0xc0) == 0x80) || (ip.octets()[0] & 0xfe) == 0xfc,
        },
        None => false,
    }
}

// True for a path that belongs to the link.
pub fn is_link(path: &str) -> bool {
    path == "/link" || path.starts_with("/link/")
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes())
        .unwrap_or_else(|_| Header::from_bytes("content-type", "text/plain").unwrap())
}

type Boxed = Response<Box<dyn Read + Send>>;

fn json_answer(code: u16, value: &Value) -> Boxed {
    let bytes = value.to_string().into_bytes();
    let length = bytes.len();
    Response::new(
        StatusCode(code),
        vec![header("content-type", "application/json; charset=utf-8"), header("cache-control", "no-store")],
        Box::new(std::io::Cursor::new(bytes)) as Box<dyn Read + Send>,
        Some(length),
        None,
    )
}

fn refused(code: u16, words: &str) -> Boxed {
    json_answer(code, &json!({ "ok": false, "status": words }))
}

fn bearer(request: &Request) -> String {
    request
        .headers()
        .iter()
        .find(|one| one.field.as_str().as_str().eq_ignore_ascii_case("authorization"))
        .map(|one| one.value.as_str().trim_start_matches("Bearer ").trim().to_string())
        .unwrap_or_default()
}

// Answer one request of the link, on the host. The call blocks for as long as the answer takes, so
// the caller gives each request a thread of its own.
pub fn handle(hooks: &dyn Hooks, mut request: Request, caller: Option<std::net::SocketAddr>, print: &Fingerprint) {
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("").to_string();
    let method = request.method().clone();
    // Only a computer of the local network is answered, whatever the caller of this function checked.
    if !lan_only(caller) {
        let _ = request.respond(refused(403, "Only a computer on the local network may use the models of this one"));
        return;
    }
    // The request to be let in is the one thing answered with no token.
    if method == Method::Post && path == "/link/pair" {
        let mut body = String::new();
        let _ = request.as_reader().read_to_string(&mut body);
        let asked: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let name = asked.get("name").and_then(Value::as_str).unwrap_or("another computer");
        let from = caller.map(|a| a.ip().to_string()).unwrap_or_default();
        let id = hooks.pair(name, &from, print);
        let _ = request.respond(json_answer(200, &json!({ "ok": true, "id": id })));
        return;
    }
    if method == Method::Get && path.starts_with("/link/pair/") {
        let id = path.trim_start_matches("/link/pair/");
        let answer = match hooks.pair_state(id) {
            Some(PairState::Waiting) => json!({ "ok": true, "state": "waiting" }),
            Some(PairState::Allowed(token)) => json!({ "ok": true, "state": "allowed", "token": token }),
            Some(PairState::Refused) => json!({ "ok": true, "state": "refused" }),
            None => json!({ "ok": false, "status": "That request is not known" }),
        };
        let _ = request.respond(json_answer(200, &answer));
        return;
    }
    let token = bearer(&request);
    if token.is_empty() || !hooks.token_ok(&token) {
        let _ = request.respond(refused(401, "This computer was not let in, or the host was started again"));
        return;
    }
    if method == Method::Get && path == "/link/models" {
        let _ = request.respond(json_answer(200, &json!({ "ok": true, "models": hooks.models(), "gpus": hooks.gpus() })));
        return;
    }
    if method == Method::Post && path == "/link/serve" {
        let mut body = String::new();
        let _ = request.as_reader().read_to_string(&mut body);
        let asked: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let id = asked.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let answer = match hooks.serve(&id) {
            Ok(served) => json!({ "ok": true, "served": served }),
            Err(problem) => json!({ "ok": false, "status": problem }),
        };
        let _ = request.respond(json_answer(200, &answer));
        return;
    }
    if method == Method::Post && path == "/link/bye" {
        hooks.revoke(&token);
        let _ = request.respond(json_answer(200, &json!({ "ok": true })));
        return;
    }
    if let Some(rest) = url.strip_prefix("/link/llama") {
        match hooks.upstream() {
            Some(base) => pipe(request, &format!("{}{}", base.trim_end_matches('/'), rest), None, None),
            None => {
                let _ = request.respond(refused(503, "No model is loaded on the host"));
            }
        }
        return;
    }
    let _ = request.respond(refused(404, "There is nothing at that address of the link"));
}

// The one agent every hand-over uses: a long wait for the first word, for a model reads a long prompt in before
// it says one, and no wait at all for the rest.
fn agent(wire: Option<&Wire>) -> ureq::Agent {
    wire.map_or_else(ureq::AgentBuilder::new, Wire::builder)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(3600))
        .timeout_write(Duration::from_secs(600))
        .build()
}

// Hand a request on to `target` and give the answer back as it arrives, so a streamed answer is a streamed
// answer on both sides. `token` goes on the request as the bearer when there is one.
fn pipe(mut request: Request, target: &str, token: Option<&str>, wire: Option<&Wire>) {
    let method = request.method().as_str().to_string();
    let mut body = Vec::new();
    let _ = request.as_reader().read_to_end(&mut body);
    let mut call = agent(wire).request(&method, target);
    for one in request.headers() {
        let name = one.field.as_str().as_str().to_ascii_lowercase();
        if matches!(name.as_str(), "content-type" | "accept") {
            call = call.set(&name, one.value.as_str());
        }
    }
    if let Some(token) = token {
        call = call.set("authorization", &format!("Bearer {token}"));
    }
    let sent = if body.is_empty() && method == "GET" { call.call() } else { call.send_bytes(&body) };
    let reply = match sent {
        Ok(reply) => reply,
        Err(ureq::Error::Status(_, reply)) => reply,
        Err(problem) => {
            let _ = request.respond(refused(502, &format!("The server could not be reached: {problem}")));
            return;
        }
    };
    let code = reply.status();
    let mut headers = Vec::new();
    for name in ["content-type", "cache-control"] {
        if let Some(value) = reply.header(name) {
            headers.push((name, value.to_string()));
        }
    }
    let reason = reply.status_text().to_string();
    // A writer that fails has lost its caller. Dropping the reply then hangs up on the server, which stops the answer.
    let _ = hand_back(request.into_writer(), code, &reason, &headers, reply.into_reader());
}

// The answer written to the caller piece by piece, each sent on as soon as it arrives. It is written here and not
// by `respond`, which holds a streamed answer back until some thousands of bytes of it have gathered: the short
// reports of how far a prompt has been read, and the first words of an answer, then arrive late and in bunches.
fn hand_back(
    mut out: Box<dyn Write + Send>,
    code: u16,
    reason: &str,
    headers: &[(&str, String)],
    mut from: impl Read,
) -> std::io::Result<()> {
    write!(out, "HTTP/1.1 {code} {reason}\r\n")?;
    for (name, value) in headers {
        write!(out, "{name}: {value}\r\n")?;
    }
    write!(out, "transfer-encoding: chunked\r\nconnection: close\r\n\r\n")?;
    out.flush()?;
    let mut piece = [0u8; 16 * 1024];
    loop {
        let held = match from.read(&mut piece) {
            Ok(0) => break,
            Ok(held) => held,
            Err(problem) if problem.kind() == std::io::ErrorKind::Interrupted => continue,
            // Without the closing mark the caller reads the answer as cut off, which it is.
            Err(problem) => return Err(problem),
        };
        write!(out, "{held:x}\r\n")?;
        out.write_all(&piece[..held])?;
        out.write_all(b"\r\n")?;
        out.flush()?;
    }
    out.write_all(b"0\r\n\r\n")?;
    out.flush()
}

// ------------------------------------------------------------------ the client

// Make an address of what the user typed: a host and maybe a port, with or without the scheme. The link is always
// encrypted, so whatever scheme was typed, the address that comes out is an https one.
pub fn base_of(address: &str) -> Result<String, String> {
    let text = address.trim().trim_end_matches('/');
    if text.is_empty() {
        return Err(String::from("Write the address of the computer that runs the models"));
    }
    let bare = text.strip_prefix("http://").or_else(|| text.strip_prefix("https://")).unwrap_or(text);
    if bare.contains('/') || bare.contains(' ') || bare.contains('@') {
        return Err(String::from("Write only the address and the port, such as 192.168.1.20:8723"));
    }
    let with_port = if bare.rsplit_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_ok()) || bare.starts_with('[') && bare.contains("]:") {
        bare.to_string()
    } else {
        format!("{}:{}", bare, DEFAULT_PORT)
    };
    Ok(format!("https://{with_port}"))
}

// A host as the client holds it: where it is, and the encryption settings of every call made to it. The certificate
// the host showed first is kept, and each call after it has to find the same one.
#[derive(Clone)]
pub struct Wire {
    pub base: String,
    config: std::sync::Arc<rustls::ClientConfig>,
    pin: std::sync::Arc<Pin>,
}

impl Wire {
    pub fn new(base: &str) -> Wire {
        let (config, pin) = secure::link_client();
        Wire { base: base.to_string(), config, pin }
    }

    fn builder(&self) -> ureq::AgentBuilder {
        ureq::AgentBuilder::new().tls_config(self.config.clone())
    }

    // The host without the scheme, as the user typed it.
    pub fn name(&self) -> &str {
        self.base.trim_start_matches("https://").trim_start_matches("http://")
    }

    pub fn print(&self) -> Option<Fingerprint> {
        self.pin.seen()
    }
}

fn read_json(reply: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
    match reply {
        Ok(reply) => reply.into_json::<Value>().map_err(|problem| format!("The host answered badly: {problem}")),
        Err(ureq::Error::Status(code, reply)) => {
            let words = reply.into_json::<Value>().ok().and_then(|v| v.get("status").and_then(Value::as_str).map(str::to_string));
            Err(words.unwrap_or_else(|| format!("The host answered with {code}")))
        }
        Err(problem) => Err(format!("The host could not be reached: {problem}")),
    }
}

// Ask to be let in, and wait for the user of the host to answer. `name` is what the host's window calls this computer.
// `shown` is given the code both users are to compare as soon as the host has made the request.
pub fn pair(wire: &Wire, name: &str, stop: &AtomicBool, shown: &dyn Fn(&str)) -> Result<String, String> {
    let base = &wire.base;
    let quick = wire.builder().timeout(Duration::from_secs(15)).build();
    let made = match read_json(quick.post(&format!("{base}/link/pair")).send_json(json!({ "name": name }))) {
        Ok(made) => made,
        Err(problem) if problem.starts_with("The host could not be reached") => {
            return Err(format!("{problem}. If it is an Autumn Natter host, it may be an older version, which has no encryption and is not used any more"));
        }
        Err(problem) => return Err(problem),
    };
    let id = made.get("id").and_then(Value::as_str).ok_or_else(|| String::from("That address did not answer as an Autumn Natter host"))?.to_string();
    let print = wire.print().ok_or_else(|| String::from("The host showed no certificate"))?;
    shown(&secure::link_code(&print, &id));
    let until = Instant::now() + ANSWER_WAIT;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(String::from("The connection was cancelled"));
        }
        let state = read_json(quick.get(&format!("{base}/link/pair/{id}")).call())?;
        match state.get("state").and_then(Value::as_str) {
            Some("allowed") => {
                return state.get("token").and_then(Value::as_str).map(str::to_string).ok_or_else(|| String::from("The host let this computer in without a token"));
            }
            Some("refused") => return Err(String::from("The user of the host refused the connection")),
            _ => {}
        }
        if Instant::now() > until {
            return Err(String::from("Nobody answered on the host in three minutes. Open its page and try again"));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

pub fn models(wire: &Wire, token: &str) -> Result<(Vec<LinkModel>, Vec<crate::gpu::Gpu>), String> {
    let quick = wire.builder().timeout(Duration::from_secs(30)).build();
    let answer = read_json(quick.get(&format!("{}/link/models", wire.base)).set("authorization", &format!("Bearer {token}")).call())?;
    let list = serde_json::from_value(answer.get("models").cloned().unwrap_or(Value::Null)).map_err(|problem| format!("The model list of the host could not be read: {problem}"))?;
    let cards = serde_json::from_value(answer.get("gpus").cloned().unwrap_or(json!([]))).unwrap_or_default();
    Ok((list, cards))
}

// Have the host load a model. Waits as long as the load takes.
pub fn serve(wire: &Wire, token: &str, model_id: &str) -> Result<Served, String> {
    let patient = wire.builder().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(3600)).build();
    let answer = read_json(patient.post(&format!("{}/link/serve", wire.base)).set("authorization", &format!("Bearer {token}")).send_json(json!({ "id": model_id })))?;
    if answer.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(answer.get("status").and_then(Value::as_str).unwrap_or("The host could not load the model").to_string());
    }
    serde_json::from_value(answer.get("served").cloned().unwrap_or(Value::Null)).map_err(|problem| format!("The answer of the host could not be read: {problem}"))
}

pub fn bye(wire: &Wire, token: &str) {
    let quick = wire.builder().timeout(Duration::from_secs(5)).build();
    let _ = quick.post(&format!("{}/link/bye", wire.base)).set("authorization", &format!("Bearer {token}")).send_bytes(&[]);
}

// The address of the bridge now standing, so the parts that talk to a server can tell it from a server of their
// own: a conversation written out of the host's server is not a file of this computer.
static BRIDGE: OnceLock<Mutex<String>> = OnceLock::new();

fn bridge_slot() -> &'static Mutex<String> {
    BRIDGE.get_or_init(|| Mutex::new(String::new()))
}

pub fn is_bridge(url: &str) -> bool {
    let held = bridge_slot().lock().map(|g| g.clone()).unwrap_or_default();
    !held.is_empty() && url.starts_with(&held)
}

// The bridge: a server of this computer that hands every request to the host, with the token. It runs until the
// flag is set.
pub struct Bridge {
    pub url: String,
    stop: std::sync::Arc<AtomicBool>,
}

impl Bridge {
    pub fn start(wire: &Wire, token: &str) -> Result<Bridge, String> {
        let server = tiny_http::Server::http("127.0.0.1:0").map_err(|problem| format!("The bridge could not be opened: {problem}"))?;
        let port = server.server_addr().to_ip().map(|a| a.port()).ok_or_else(|| String::from("The bridge has no port"))?;
        let url = format!("http://127.0.0.1:{port}");
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let (flag, base, token, wire) = (stop.clone(), format!("{}/link/llama", wire.base), token.to_string(), wire.clone());
        std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match server.recv_timeout(Duration::from_millis(200)) {
                    Ok(Some(request)) => {
                        let (base, token, wire) = (base.clone(), token.clone(), wire.clone());
                        std::thread::spawn(move || {
                            let target = format!("{}{}", base, request.url());
                            pipe(request, &target, Some(&token), Some(&wire));
                        });
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
        });
        if let Ok(mut held) = bridge_slot().lock() {
            *held = url.clone();
        }
        Ok(Bridge { url, stop })
    }

    pub fn close(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut held) = bridge_slot().lock() {
            if *held == self.url {
                held.clear();
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn secure_test_host(hooks: std::sync::Arc<dyn Hooks>) -> String {
    let folder = std::env::temp_dir().join(format!("autumn-test-tls-{}", crate::store::new_id()));
    let identity = secure::Identity::open(&folder, &secure::names_of("127.0.0.1".parse().unwrap())).expect("a certificate");
    let print = identity.fingerprint();
    let config = identity.server_config().expect("the settings of the encryption");
    let _ = std::fs::remove_dir_all(&folder);
    let inner = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let inner_at = inner.server_addr().to_ip().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let front = std::sync::Arc::new(crate::front::Front::start(listener, config, inner_at));
    std::thread::spawn(move || {
        for request in inner.incoming_requests() {
            let (hooks, caller) = (hooks.clone(), front.caller(request.remote_addr()));
            std::thread::spawn(move || handle(&*hooks, request, caller, &print));
        }
    });
    format!("https://127.0.0.1:{port}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    struct Fake {
        state: Mutex<Vec<(String, PairState)>>,
        upstream: Mutex<Option<String>>,
        served: Mutex<Vec<String>>,
    }

    impl Hooks for Fake {
        fn pair(&self, name: &str, _address: &str, _print: &Fingerprint) -> String {
            let id = format!("p{}", self.state.lock().unwrap().len());
            self.state.lock().unwrap().push((id.clone(), PairState::Waiting));
            let _ = name;
            id
        }
        fn pair_state(&self, id: &str) -> Option<PairState> {
            self.state.lock().unwrap().iter().find(|(one, _)| one == id).map(|(_, s)| s.clone())
        }
        fn token_ok(&self, token: &str) -> bool {
            token == "good-token"
        }
        fn revoke(&self, _token: &str) {}
        fn models(&self) -> Vec<LinkModel> {
            vec![LinkModel {
                id: String::from("/host/models/a.gguf"),
                name: String::from("a"),
                kind: String::from("GGUF"),
                vision: true,
                template: String::from("{{ messages }}"),
                settings: ModelSettings::default(),
            }]
        }
        fn gpus(&self) -> Vec<crate::gpu::Gpu> {
            vec![crate::gpu::Gpu { device: String::from("CUDA0"), name: String::from("Host card"), memory_mb: 16000, enabled: true, is_offload: false }]
        }
        fn serve(&self, model_id: &str) -> Result<Served, String> {
            self.served.lock().unwrap().push(model_id.to_string());
            Ok(Served { ctx_total: 4096, video: false, splits_tools: true, notes: Vec::new() })
        }
        fn upstream(&self) -> Option<String> {
            self.upstream.lock().unwrap().clone()
        }
    }

    // A host over a socket of its own, behind the encrypted door, as the program runs it.
    fn host(fake: Arc<Fake>) -> Wire {
        Wire::new(&secure_test_host(fake))
    }

    // A server that stands for llama-server: it echoes what it was sent, and streams a few lines.
    fn upstream() -> String {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        std::thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let mut body = String::new();
                let _ = request.as_reader().read_to_string(&mut body);
                let said = format!("{} {} {}", request.method(), request.url(), body);
                let reply = format!("data: one\n\ndata: {said}\n\ndata: [DONE]\n\n");
                let _ = request.respond(Response::from_string(reply).with_header(header("content-type", "text/event-stream")));
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    #[test]
    fn only_the_local_network_is_let_in() {
        let at = |text: &str| Some(format!("{text}:1").parse::<std::net::SocketAddr>().unwrap());
        for good in ["127.0.0.1", "10.1.2.3", "172.16.5.5", "172.31.255.1", "192.168.1.20", "169.254.3.4", "[::1]", "[fd00::5]", "[fe80::1]", "[::ffff:192.168.1.9]", "[::ffff:127.0.0.1]"] {
            assert!(lan_only(at(good)), "{good} is on the network");
        }
        for bad in ["8.8.8.8", "1.1.1.1", "172.32.0.1", "172.15.0.1", "100.64.0.1", "193.168.1.1", "[2001:db8::1]", "[2606:4700::1111]", "[::ffff:8.8.8.8]", "0.0.0.0"] {
            assert!(!lan_only(at(bad)), "{bad} is not");
        }
        assert!(!lan_only(None));
    }

    #[test]
    fn an_address_is_made_of_what_the_user_typed() {
        assert_eq!(base_of("192.168.1.20").unwrap(), "https://192.168.1.20:8723");
        assert_eq!(base_of(" http://pc.lan:9000/ ").unwrap(), "https://pc.lan:9000");
        assert_eq!(base_of("pc.lan:8723").unwrap(), "https://pc.lan:8723");
        assert!(base_of("").is_err());
        assert!(base_of("http://a/b").is_err());
        assert!(base_of("user@pc").is_err());
    }

    #[test]
    fn nothing_but_the_request_to_be_let_in_is_answered_without_a_token() {
        let fake = Arc::new(Fake { state: Mutex::new(Vec::new()), upstream: Mutex::new(None), served: Mutex::new(Vec::new()) });
        let wire = host(fake.clone());
        let quick = wire.builder().timeout(Duration::from_secs(10)).build();
        for path in ["/link/models", "/link/llama/health"] {
            match quick.get(&format!("{}{path}", wire.base)).call() {
                Err(ureq::Error::Status(401, _)) => {}
                other => panic!("{path} was answered: {other:?}"),
            }
        }
        assert!(matches!(quick.get(&format!("{}/link/models", wire.base)).set("authorization", "Bearer wrong").call(), Err(ureq::Error::Status(401, _))));
        // A request to be let in waits until the user answers.
        let stop = AtomicBool::new(false);
        let flag = Arc::new(AtomicBool::new(false));
        let answer = {
            let (fake, flag) = (fake.clone(), flag.clone());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(700));
                fake.state.lock().unwrap()[0].1 = PairState::Allowed(String::from("good-token"));
                flag.store(true, Ordering::Relaxed);
            })
        };
        let shown = Mutex::new(String::new());
        let token = pair(&wire, "a laptop", &stop, &|code| *shown.lock().unwrap() = code.to_string()).expect("let in");
        // Both computers work out the same code from what they saw.
        assert_eq!(shown.lock().unwrap().len(), 19);
        answer.join().unwrap();
        assert_eq!(token, "good-token");
        assert!(flag.load(Ordering::Relaxed));
        // A refused one says so.
        let fake2 = Arc::new(Fake { state: Mutex::new(Vec::new()), upstream: Mutex::new(None), served: Mutex::new(Vec::new()) });
        let wire2 = host(fake2.clone());
        let refuser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            fake2.state.lock().unwrap()[0].1 = PairState::Refused;
        });
        assert!(pair(&wire2, "x", &AtomicBool::new(false), &|_| {}).unwrap_err().contains("refused"));
        refuser.join().unwrap();
    }

    #[test]
    fn the_models_are_read_and_a_model_is_served_with_the_token() {
        let fake = Arc::new(Fake { state: Mutex::new(Vec::new()), upstream: Mutex::new(None), served: Mutex::new(Vec::new()) });
        let wire = host(fake.clone());
        let (list, cards) = models(&wire, "good-token").expect("models");
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].name, "Host card");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "/host/models/a.gguf");
        assert!(list[0].vision);
        let served = serve(&wire, "good-token", "/host/models/a.gguf").expect("served");
        assert_eq!(served.ctx_total, 4096);
        assert_eq!(fake.served.lock().unwrap().as_slice(), ["/host/models/a.gguf"]);
        assert!(serve(&wire, "bad", "x").is_err());
    }

    #[test]
    fn the_bridge_carries_requests_to_the_server_of_the_host_and_streams_the_answer_back() {
        let fake = Arc::new(Fake { state: Mutex::new(Vec::new()), upstream: Mutex::new(Some(upstream())), served: Mutex::new(Vec::new()) });
        let wire = host(fake.clone());
        let bridge = Bridge::start(&wire, "good-token").expect("bridge");
        assert!(is_bridge(&format!("{}/v1/chat/completions", bridge.url)));
        assert!(!is_bridge("http://127.0.0.1:1/v1"));
        let quick = ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).build();
        let reply = quick.post(&format!("{}/v1/chat/completions?x=1", bridge.url)).send_string("{\"hello\":1}").expect("through the bridge");
        assert_eq!(reply.header("content-type"), Some("text/event-stream"));
        let text = reply.into_string().unwrap();
        assert!(text.contains("data: one"), "{text}");
        assert!(text.contains("POST /v1/chat/completions?x=1 {\"hello\":1}"), "{text}");
        assert!(text.contains("[DONE]"));
        // A wrong token gets nothing through.
        let wrong = Bridge::start(&wire, "wrong").expect("bridge");
        assert!(matches!(quick.get(&format!("{}/health", wrong.url)).call(), Err(ureq::Error::Status(401, _))));
        wrong.close();
        bridge.close();
        assert!(!is_bridge(&format!("{}/x", bridge.url)));
    }

    // A report of progress is a few dozen bytes, and the server says nothing more for a long time after it. It has to
    // cross both ends of the link when it is written, not when the answer ends.
    #[test]
    fn a_short_piece_of_a_stream_crosses_the_link_at_once() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let slow = format!("http://127.0.0.1:{}", server.server_addr().to_ip().unwrap().port());
        let (go_on, wait) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            let request = server.recv().unwrap();
            let mut out = request.into_writer();
            let _ = write!(out, "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n");
            let _ = write!(out, "b\r\ndata: one\n\n\r\n");
            let _ = out.flush();
            // The rest only once the first piece was seen on the far side, or after a long wait.
            let _ = wait.recv_timeout(Duration::from_secs(20));
            let _ = write!(out, "e\r\ndata: [DONE]\n\n\r\n0\r\n\r\n");
            let _ = out.flush();
        });
        let fake = Arc::new(Fake { state: Mutex::new(Vec::new()), upstream: Mutex::new(Some(slow)), served: Mutex::new(Vec::new()) });
        let wire = host(fake);
        let bridge = Bridge::start(&wire, "good-token").expect("bridge");
        let quick = ureq::AgentBuilder::new().timeout(Duration::from_secs(60)).build();
        let begun = Instant::now();
        let mut reader = quick.get(&format!("{}/v1/stream", bridge.url)).call().expect("through the bridge").into_reader();
        let mut first = [0u8; 64];
        let held = reader.read(&mut first).unwrap();
        assert_eq!(&first[..held], b"data: one\n\n");
        assert!(begun.elapsed() < Duration::from_secs(10), "the first piece was held back");
        let _ = go_on.send(());
        let mut rest = String::new();
        reader.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "data: [DONE]\n\n");
        bridge.close();
    }

    #[test]
    fn with_no_model_up_the_host_says_so() {
        let fake = Arc::new(Fake { state: Mutex::new(Vec::new()), upstream: Mutex::new(None), served: Mutex::new(Vec::new()) });
        let wire = host(fake);
        let quick = wire.builder().timeout(Duration::from_secs(10)).build();
        let made = quick.get(&format!("{}/link/llama/health", wire.base)).set("authorization", "Bearer good-token").call();
        assert!(matches!(made, Err(ureq::Error::Status(503, _))), "{made:?}");
    }

    // The certificate that was first shown is the only one the client takes after it.
    #[test]
    fn a_host_that_shows_another_certificate_is_not_talked_to() {
        let fake = Arc::new(Fake { state: Mutex::new(Vec::new()), upstream: Mutex::new(None), served: Mutex::new(Vec::new()) });
        let first = host(fake.clone());
        assert!(models(&first, "good-token").is_ok());
        let seen = first.print().expect("a certificate was seen");
        // Another host stands where the first was: the same address, a certificate of its own.
        let other = Wire::new(&secure_test_host(fake));
        let mixed = Wire { base: other.base.clone(), config: first.config.clone(), pin: first.pin.clone() };
        let problem = models(&mixed, "good-token").unwrap_err();
        assert!(problem.contains("could not be reached"), "{problem}");
        assert_eq!(first.print(), Some(seen));
        // And the plain way is not answered at all.
        let plain = ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).redirects(0).build();
        let plain_base = first.base.replacen("https://", "http://", 1);
        match plain.get(&format!("{plain_base}/link/models")).set("authorization", "Bearer good-token").call() {
            // Nothing but a redirect to the encrypted address comes back, and no data.
            Ok(reply) => {
                assert_eq!(reply.status(), 308);
                assert!(reply.header("location").unwrap_or("").starts_with("https://"));
                assert!(reply.into_string().unwrap().is_empty());
            }
            Err(problem) => panic!("{problem}"),
        }
    }

    // The bytes that cross the wire are not the bytes that were sent.
    #[test]
    fn nothing_readable_crosses_the_wire() {
        let fake = Arc::new(Fake { state: Mutex::new(Vec::new()), upstream: Mutex::new(Some(upstream())), served: Mutex::new(Vec::new()) });
        let wire = host(fake);
        let port: u16 = wire.base.rsplit(':').next().unwrap().parse().unwrap();
        // A spy that sits between the client and the host and keeps what passes.
        let spy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let spy_port = spy.local_addr().unwrap().port();
        let kept = Arc::new(Mutex::new(Vec::<u8>::new()));
        let log = kept.clone();
        std::thread::spawn(move || {
            for caller in spy.incoming().flatten() {
                let Ok(onward) = std::net::TcpStream::connect(("127.0.0.1", port)) else { continue };
                for (mut from, mut to) in [(caller.try_clone().unwrap(), onward.try_clone().unwrap()), (onward, caller)] {
                    let log = log.clone();
                    std::thread::spawn(move || {
                        let mut piece = [0u8; 4096];
                        while let Ok(read) = from.read(&mut piece) {
                            if read == 0 || to.write_all(&piece[..read]).is_err() {
                                break;
                            }
                            log.lock().unwrap().extend_from_slice(&piece[..read]);
                        }
                        let _ = to.shutdown(std::net::Shutdown::Both);
                    });
                }
            }
        });
        let through = Wire::new(&format!("https://127.0.0.1:{spy_port}"));
        let secret = "a-secret-token-that-must-not-show";
        let _ = models(&through, secret);
        let seen = kept.lock().unwrap().clone();
        assert!(seen.len() > 200, "the spy saw almost nothing");
        let text = String::from_utf8_lossy(&seen);
        for word in [secret, "Bearer", "/link/models", "HTTP/1.1"] {
            assert!(!text.contains(word), "{word} crossed the wire in the open");
        }
        // It opens with a handshake of TLS.
        assert_eq!(seen[0], 0x16);
    }
}
