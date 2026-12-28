//! The requests a page of the browser panel makes to its own site, and the cookies of the sites it
//! visits. A page runs in a frame whose origin is opaque, so even its own site is another origin
//! to the browser and an API that sends no CORS headers cannot be read. The panel therefore sends
//! the page's requests to its own site here, and they are made as the same-origin requests they
//! are. A port of the `/request` and cookie parts of Unsloth Studio's `routes/browser.py` and
//! `routes/browser_cookies.py`.
//!
//! SPDX-License-Identifier: AGPL-3.0-only
//! Copyright 2026-present the Unsloth AI Inc. team, for the parts that come from Unsloth Studio. Ported to
//! Rust and changed for this program since November 2026.

use base64::Engine as _;
use serde_json::{json, Value};
use std::io::Read;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::Mutex;
use std::time::Duration;
use url::Url;

const MAX_REQUEST_BODY: usize = 1024 * 1024;
const MAX_RESPONSE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(25);
const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0";

/// Fetch's forbidden methods and request headers: no page can send them, so neither does this.
const FORBIDDEN_METHODS: [&str; 3] = ["CONNECT", "TRACE", "TRACK"];
const FORBIDDEN_HEADERS: [&str; 26] = [
    "accept-charset", "accept-encoding", "access-control-request-headers", "access-control-request-method",
    "connection", "content-length", "cookie", "cookie2", "date", "dnt", "expect", "host", "keep-alive",
    "origin", "referer", "set-cookie", "te", "trailer", "transfer-encoding", "upgrade", "user-agent", "via",
    "proxy-authorization", "proxy-connection", "sec-fetch-mode", "sec-fetch-site",
];
/// What a page reads of a CORS response besides the headers it names in Access-Control-Expose-Headers.
const SAFELISTED_RESPONSE: [&str; 7] =
    ["cache-control", "content-language", "content-length", "content-type", "expires", "last-modified", "pragma"];
/// Unreadable by any page (Set-Cookie) or about the hop, not the response.
const HIDDEN_RESPONSE: [&str; 9] = [
    "set-cookie", "set-cookie2", "connection", "keep-alive", "proxy-connection", "te", "trailer",
    "transfer-encoding", "upgrade",
];

// ---------------------------------------------------------------------------------------------
// Cookies

#[derive(Clone, Debug, PartialEq)]
struct Cookie {
    name: String,
    value: String,
    host: String,
    host_only: bool,
    path: String,
    secure: bool,
    expires: Option<i64>,
}

static JAR: Mutex<Vec<Cookie>> = Mutex::new(Vec::new());
const MAX_COOKIES: usize = 3000;

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn default_path(path: &str) -> String {
    match path.rfind('/') {
        Some(at) if path.starts_with('/') && at > 0 => path[..at].to_string(),
        _ => String::from("/"),
    }
}

fn path_matches(scope: &str, path: &str) -> bool {
    path == scope || (path.starts_with(scope) && (scope.ends_with('/') || path[scope.len()..].starts_with('/')))
}

fn host_matches(cookie: &Cookie, host: &str) -> bool {
    if cookie.host_only {
        cookie.host == host
    } else {
        host == cookie.host || host.ends_with(&format!(".{}", cookie.host))
    }
}

/// Take one Set-Cookie header of a response from `url`.
pub fn store(url: &Url, header: &str) {
    let mut parts = header.split(';');
    let pair = parts.next().unwrap_or("");
    let Some((name, value)) = pair.split_once('=') else { return };
    let (name, value) = (name.trim().to_string(), value.trim().to_string());
    if (name.is_empty() && value.is_empty()) || name.len() + value.len() > 4096 {
        return;
    }
    let host = url.host_str().unwrap_or("").to_lowercase();
    let mut cookie = Cookie {
        name,
        value,
        host: host.clone(),
        host_only: true,
        path: default_path(url.path()),
        secure: false,
        expires: None,
    };
    let mut max_age: Option<i64> = None;
    let mut same_site_none = false;
    for attribute in parts {
        let (key, setting) = attribute.split_once('=').map_or((attribute, ""), |(k, v)| (k, v));
        let (key, setting) = (key.trim().to_lowercase(), setting.trim());
        match key.as_str() {
            "max-age" => max_age = setting.parse::<i64>().ok(),
            "expires" => cookie.expires = parse_http_date(setting),
            "path" if setting.starts_with('/') => cookie.path = setting.to_string(),
            "domain" => {
                let domain = setting.trim_start_matches('.').to_lowercase();
                // A browser refuses a Domain the page isn't on.
                if !domain.is_empty() {
                    if host != domain && !host.ends_with(&format!(".{domain}")) {
                        return;
                    }
                    cookie.host = domain;
                    cookie.host_only = false;
                }
            }
            "secure" => cookie.secure = true,
            "samesite" => same_site_none = setting.eq_ignore_ascii_case("none"),
            _ => {}
        }
    }
    // A browser ignores SameSite=None without Secure, and Secure from an http page.
    if (same_site_none && !cookie.secure) || (cookie.secure && url.scheme() != "https") {
        return;
    }
    if let Some(age) = max_age {
        cookie.expires = Some(now() + age);
    }
    let Ok(mut jar) = JAR.lock() else { return };
    jar.retain(|one| !(one.name == cookie.name && one.host == cookie.host && one.host_only == cookie.host_only && one.path == cookie.path));
    if cookie.expires.is_some_and(|at| at <= now()) {
        return;
    }
    jar.push(cookie);
    if jar.len() > MAX_COOKIES {
        jar.remove(0);
    }
}

/// `Sun, 06 Nov 1994 08:49:37 GMT` and the other forms servers write.
fn parse_http_date(text: &str) -> Option<i64> {
    let words: Vec<&str> = text.split(|c: char| c == ' ' || c == ',' || c == '-').filter(|w| !w.is_empty()).collect();
    let month = |name: &str| ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]
        .iter()
        .position(|m| name.to_lowercase().starts_with(m));
    let (mut day, mut mon, mut year, mut clock) = (None, None, None, None);
    for word in words {
        if word.contains(':') {
            clock = Some(word);
        } else if let Some(m) = month(word).filter(|_| word.len() >= 3 && word.chars().all(|c| c.is_ascii_alphabetic())) {
            mon = Some(m as i64 + 1);
        } else if let Ok(n) = word.parse::<i64>() {
            if day.is_none() && n <= 31 {
                day = Some(n);
            } else if year.is_none() {
                year = Some(if n < 70 { n + 2000 } else if n < 100 { n + 1900 } else { n });
            }
        }
    }
    let mut hms = clock?.split(':').map(|n| n.parse::<i64>().unwrap_or(0));
    let (h, m, s) = (hms.next()?, hms.next()?, hms.next().unwrap_or(0));
    let (y, mo, d) = (year?, mon?, day?);
    // Days since 1970-01-01 (civil-from-days, the other way).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + h * 3600 + m * 60 + s)
}

/// The Cookie header for a request to `url`, or none.
pub fn header_for(url: &Url) -> Option<String> {
    let host = url.host_str()?.to_lowercase();
    let mut jar = JAR.lock().ok()?;
    let now = now();
    jar.retain(|one| one.expires.is_none_or(|at| at > now));
    let mut found: Vec<&Cookie> = jar
        .iter()
        .filter(|one| host_matches(one, &host) && path_matches(&one.path, url.path()) && (!one.secure || url.scheme() == "https"))
        .collect();
    if found.is_empty() {
        return None;
    }
    // Longer paths first, as browsers order them.
    found.sort_by_key(|one| std::cmp::Reverse(one.path.len()));
    Some(found.iter().map(|one| format!("{}={}", one.name, one.value)).collect::<Vec<_>>().join("; "))
}

/// What a page writes to `document.cookie`.
pub fn set_from_page(page: &str, cookie: &str) {
    if let Ok(url) = Url::parse(page) {
        // A page cannot write HttpOnly cookies, and a script's write is no Set-Cookie of a response.
        if !cookie.to_lowercase().contains("httponly") {
            store(&url, cookie);
        }
    }
}

pub fn clear() {
    if let Ok(mut jar) = JAR.lock() {
        jar.clear();
    }
}

// ---------------------------------------------------------------------------------------------
// Requests

/// Looks a host up once and offers only the public addresses it has, so a DNS change between the
/// check and the connection cannot lead the request into the user's network.
struct PublicOnly;

impl ureq::Resolver for PublicOnly {
    fn resolve(&self, netloc: &str) -> std::io::Result<Vec<SocketAddr>> {
        let addresses: Vec<SocketAddr> = netloc.to_socket_addrs()?.collect();
        if addresses.is_empty() || addresses.iter().any(|one| !crate::search::public_ip(one.ip())) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "local network addresses are not available to the browser",
            ));
        }
        Ok(addresses)
    }
}

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(REQUEST_TIMEOUT)
        .redirects(0)
        .resolver(PublicOnly)
        .build()
}

fn origin_of(url: &Url) -> String {
    url.origin().ascii_serialization()
}

fn header_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+.^_`|~-".contains(c))
}

/// Whether a header may be set by a page: not forbidden, and not one of Fetch's `sec-` or `proxy-`.
fn header_allowed(name: &str, value: &str) -> bool {
    let low = name.to_lowercase();
    header_name_ok(name)
        && !FORBIDDEN_HEADERS.contains(&low.as_str())
        && !low.starts_with("sec-")
        && !low.starts_with("proxy-")
        && !value.contains(['\r', '\n', '\0'])
}

/// A request a page made to its own site. `page` is the address of the page, from the panel and
/// never from the frame, and the request must be to the origin of it.
pub fn relay(page: &str, request: &Value) -> Value {
    match relay_inner(page, request) {
        Ok(reply) => reply,
        Err(why) => json!({"ok": false, "error": why}),
    }
}

fn relay_inner(page: &str, request: &Value) -> Result<Value, String> {
    let page = Url::parse(page).map_err(|_| String::from("the page has no address"))?;
    let mut url = Url::parse(request["url"].as_str().unwrap_or("")).map_err(|_| String::from("bad address"))?;
    if origin_of(&url) != origin_of(&page) {
        return Err(String::from("the panel relays only a page's requests to its own site"));
    }
    let mut method = request["method"].as_str().unwrap_or("GET").to_uppercase();
    if FORBIDDEN_METHODS.contains(&method.as_str()) || !header_name_ok(&method) {
        return Err(String::from("that method is not one a page can use"));
    }
    let mut body: Option<Vec<u8>> = match request["body"].as_str().filter(|b| !b.is_empty()) {
        Some(text) => {
            let bytes = base64::engine::general_purpose::STANDARD.decode(text).map_err(|_| String::from("bad body"))?;
            if bytes.len() > MAX_REQUEST_BODY {
                return Err(String::from("the body is too large"));
            }
            Some(bytes)
        }
        None => None,
    };
    if matches!(method.as_str(), "GET" | "HEAD") && body.is_some() {
        return Err(String::from("a GET or HEAD has no body"));
    }
    let mut headers: Vec<(String, String)> = request["headers"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|pair| Some((pair[0].as_str()?.to_string(), pair[1].as_str()?.to_string())))
                .filter(|(name, value)| header_allowed(name, value))
                .collect()
        })
        .unwrap_or_default();
    let redirect = request["redirect"].as_str().unwrap_or("follow").to_string();
    let with_cookies = request["credentials"].as_str() != Some("omit");
    let agent = agent();
    let mut redirected = false;
    for _ in 0..=MAX_REDIRECTS {
        crate::search::validate_public_url_pub(&url)?;
        let mut call = agent
            .request(&method, url.as_str())
            .set("user-agent", USER_AGENT)
            .set("accept-language", "en")
            .set("origin", &origin_of(&page))
            .set("referer", page.as_str());
        for (name, value) in &headers {
            call = call.set(name, value);
        }
        if with_cookies {
            if let Some(cookie) = header_for(&url) {
                call = call.set("cookie", &cookie);
            }
        }
        let response = match body.as_deref() {
            Some(bytes) => call.send_bytes(bytes),
            None => call.call(),
        };
        let response = match response {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(why)) => return Err(why.to_string()),
        };
        for cookie in response.all("set-cookie") {
            if with_cookies {
                store(&url, cookie);
            }
        }
        let status = response.status();
        if (300..400).contains(&status) && status != 304 && redirect != "error" {
            if redirect == "manual" {
                return Ok(json!({"ok": true, "opaqueRedirect": true}));
            }
            let Some(location) = response.header("location").map(str::to_string) else { return Err(String::from("redirect had no destination")) };
            let next = url.join(&location).map_err(|_| String::from("redirect destination was invalid"))?;
            if origin_of(&next) != origin_of(&url) {
                // Another site would need its own say (CORS) over a page it was never asked by.
                return Err(String::from("the request was redirected to another site"));
            }
            // A 301, 302 or 303 turns a write into a bodiless GET.
            if status == 303 || (matches!(status, 301 | 302) && method == "POST") {
                if method != "HEAD" {
                    method = String::from("GET");
                }
                body = None;
                headers.retain(|(name, _)| {
                    !["content-encoding", "content-language", "content-location", "content-type"].contains(&name.to_lowercase().as_str())
                });
            }
            url = next;
            redirected = true;
            continue;
        }
        if redirect == "error" && (300..400).contains(&status) {
            return Err(String::from("the request was redirected"));
        }
        let status_text = response.status_text().to_string();
        let mut out: Vec<Value> = Vec::new();
        for name in response.headers_names() {
            let low = name.to_lowercase();
            if HIDDEN_RESPONSE.contains(&low.as_str()) {
                continue;
            }
            for value in response.all(&name) {
                out.push(json!([low, value]));
            }
        }
        let mut bytes = Vec::new();
        if method != "HEAD" {
            response.into_reader().take(MAX_RESPONSE_BYTES + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            if bytes.len() as u64 > MAX_RESPONSE_BYTES {
                return Err(String::from("the response is too large"));
            }
        }
        let _ = SAFELISTED_RESPONSE;
        return Ok(json!({
            "ok": true,
            "status": status,
            "statusText": status_text,
            "url": url.as_str(),
            "redirected": redirected,
            "cors": false,
            "headers": out,
            "body": base64::engine::general_purpose::STANDARD.encode(bytes),
        }));
    }
    Err(String::from("the request was redirected too many times"))
}


// ---------------------------------------------------------------------------------------------
// The page, made ready for a frame whose origin is opaque

const MAX_MODULES: usize = 8;
const MAX_MODULE_BYTES: u64 = 1024 * 1024;

/// The value of an attribute in the text of a start tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_lowercase();
    let mut from = 0;
    while let Some(at) = low[from..].find(name) {
        let start = from + at;
        let before_ok = start == 0 || low.as_bytes()[start - 1].is_ascii_whitespace() || low.as_bytes()[start - 1] == b'"' || low.as_bytes()[start - 1] == b'\'';
        let rest = tag[start + name.len()..].trim_start();
        if before_ok {
            if let Some(value) = rest.strip_prefix('=') {
                let value = value.trim_start();
                return Some(match value.chars().next() {
                    Some(quote @ ('"' | '\'')) => value[1..].split(quote).next().unwrap_or("").to_string(),
                    _ => value.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or("").to_string(),
                });
            }
            // A bare attribute, like `integrity` with no value.
            if !rest.starts_with('=') && (rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/')) {
                return Some(String::new());
            }
        }
        from = start + name.len();
    }
    None
}

/// An import that the opaque origin's CORS-checked module loading would fail to follow.
fn has_imports(code: &str) -> bool {
    let bytes = code.as_bytes();
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b == b'.';
    let mut at = 0;
    while let Some(found) = code[at..].find("import").map(|n| at + n).or_else(|| None) {
        let before_ok = found == 0 || !ident(bytes[found - 1]);
        let after = &code[found + 6..];
        let next = after.trim_start().chars().next();
        if before_ok && (after.is_empty() || !ident(after.as_bytes()[0]))
            && next.is_some_and(|c| "{*(\"'`$./_".contains(c) || c.is_alphanumeric())
        {
            return true;
        }
        at = found + 6;
    }
    let mut at = 0;
    while let Some(found) = code[at..].find("from").map(|n| at + n) {
        let before_ok = found == 0 || !ident(bytes[found - 1]);
        let next = code[found + 4..].trim_start().chars().next();
        if before_ok && next.is_some_and(|c| "\"'`/".contains(c)) {
            return true;
        }
        at = found + 4;
    }
    false
}

fn fetch_module(url: &Url) -> Option<String> {
    crate::search::validate_public_url_pub(url).ok()?;
    let mut call = agent().get(url.as_str()).set("user-agent", USER_AGENT).set("accept", "*/*");
    if let Some(cookie) = header_for(url) {
        call = call.set("cookie", &cookie);
    }
    let response = call.call().ok()?;
    let mut bytes = Vec::new();
    response.into_reader().take(MAX_MODULE_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_MODULE_BYTES {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// The page with its self-contained module scripts written into it. The frame's origin is opaque,
/// so a module loaded from an address fails its CORS check; one with no imports of its own needs
/// no address, and one with imports keeps its `src`.
pub fn prepare(html: &str, page: &str) -> String {
    let Ok(base) = Url::parse(page) else { return html.to_string() };
    let low = html.to_lowercase();
    let mut out = String::with_capacity(html.len());
    let (mut from, mut inlined) = (0usize, 0usize);
    while let Some(found) = low[from..].find("<script") {
        let start = from + found;
        let after = low.as_bytes().get(start + 7).copied().unwrap_or(b'>');
        if !(after.is_ascii_whitespace() || after == b'>' || after == b'/') {
            out.push_str(&html[from..start + 7]);
            from = start + 7;
            continue;
        }
        // The end of the start tag, with quoted values skipped whole.
        let mut quote: Option<u8> = None;
        let mut tag_end = None;
        for (offset, byte) in html.as_bytes()[start..].iter().enumerate() {
            match (quote, *byte) {
                (Some(q), b) if b == q => quote = None,
                (None, b'"' | b'\'') => quote = Some(*byte),
                (None, b'>') => {
                    tag_end = Some(start + offset);
                    break;
                }
                _ => {}
            }
        }
        let Some(tag_end) = tag_end else { break };
        let tag = &html[start..=tag_end];
        let close = low[tag_end..].find("</script").map(|n| tag_end + n);
        let wants = attribute(tag, "type").is_some_and(|t| t.eq_ignore_ascii_case("module"))
            && attribute(tag, "integrity").is_none()
            && inlined < MAX_MODULES
            && close.is_some_and(|c| html[tag_end + 1..c].trim().is_empty());
        let source = if wants { attribute(tag, "src").and_then(|src| base.join(&src).ok()) } else { None };
        match (source, close) {
            (Some(address), Some(close)) => {
                out.push_str(&html[from..start]);
                match fetch_module(&address).filter(|code| !has_imports(code)) {
                    Some(code) => {
                        inlined += 1;
                        out.push_str("<script type=\"module\">");
                        out.push_str(&code.replace("</script", "<\\/script").replace("<!--", "<\\!--"));
                    }
                    None => out.push_str(&html[start..close]),
                }
                from = close;
            }
            _ => {
                out.push_str(&html[from..=tag_end]);
                from = tag_end + 1;
            }
        }
    }
    out.push_str(&html[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cookie_is_kept_for_its_site_and_path_and_ends_when_it_says() {
        clear();
        let url = Url::parse("https://example.test/app/page").unwrap();
        store(&url, "a=1; Path=/app");
        store(&url, "b=2; Max-Age=0");
        store(&url, "c=3; Domain=other.test");
        let root = Url::parse("https://example.test/").unwrap();
        store(&root, "d=4; Secure");
        store(&root, "e=5; Domain=example.test; Max-Age=60");
        let got = header_for(&Url::parse("https://example.test/app/x").unwrap()).unwrap();
        assert!(got.contains("a=1") && got.contains("d=4") && got.contains("e=5"), "{got}");
        assert!(!got.contains("b=2") && !got.contains("c=3"), "{got}");
        assert!(header_for(&Url::parse("https://example.test/").unwrap()).unwrap().contains("e=5"));
        assert!(!header_for(&Url::parse("https://example.test/").unwrap()).unwrap().contains("a=1"));
        assert!(!header_for(&Url::parse("http://example.test/app").unwrap()).unwrap().contains("d=4"));
        assert!(header_for(&Url::parse("https://sub.example.test/").unwrap()).unwrap().contains("e=5"));
        clear();
    }

    #[test]
    fn a_module_with_imports_keeps_its_address() {
        assert!(has_imports("import { a } from './a.js'; a();"));
        assert!(has_imports("const m = await import('./x.js');"));
        assert!(has_imports("export * from \"./y.js\""));
        assert!(!has_imports("const important = 1; const importance = 'important'; console.log(important)"));
        assert!(!has_imports("document.title = 'hello'; let x = obj.import;"));
        // A page with a module it cannot fetch comes back as it was.
        let page = "<p>a</p><script type=\"module\" src=\"/m.js\"></script><script>1</script>";
        assert_eq!(prepare(page, "http://localhost:1/"), page);
    }

    #[test]
    fn an_expiry_date_is_read() {
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT"), Some(784111777));
        assert_eq!(parse_http_date("Thu, 01-Jan-1970 00:00:10 GMT"), Some(10));
    }

    #[test]
    fn a_request_to_another_site_is_not_relayed() {
        let answer = relay(
            "https://example.test/page",
            &json!({"url": "https://elsewhere.test/api", "method": "GET", "headers": []}),
        );
        assert_eq!(answer["ok"], false);
        assert!(answer["error"].as_str().unwrap().contains("own site"));
        let forbidden = relay("https://example.test/", &json!({"url": "https://example.test/x", "method": "TRACE"}));
        assert_eq!(forbidden["ok"], false);
        assert!(!header_allowed("Cookie", "x") && !header_allowed("Sec-Fetch-Mode", "x") && header_allowed("X-Token", "x"));
    }
}
