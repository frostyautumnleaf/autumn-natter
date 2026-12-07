// The search tool: it looks an item up on the web, and reads a page of it.
//
// One name does two items. Given text to search for, the tool asks the engines in order and
// returns the titles, the addresses and the short text of the places it found. Given an
// address, it reads that page and returns its text, cut of their markers and truncated. The
// model is the user of both answers, and the model reads text, so nothing of the markers of a
// page is kept unless they say something.
//
// The form of these answers was first made in another program, whose code is under the AGPL.
// Nothing was copied. The engines this computer can reach are not the engines of that program
// either, so the reading of each answer was written again here, from what the engine actually
// sends back.
//
// No new part is added to the program for this. The text of a page is reads by a small user of
// its own, and the markers of a page are taken out by a rule of its own, so the binary keeps
// the weight it had.

use serde_json::{json, Value};
use std::io::Read;
use std::time::{Duration, Instant};
use url::Url;

use crate::tools::{self, with_rule};

// The name the model uses to look an item up.
pub const NAME: &str = "web_search";

// One web site a search call brought to the model: a place of a search, or a page it read. The
// message of the call keeps these, and the page draws them as pills under the answer that used
// them.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Source {
    // The title of the place as the engine gave it; empty for a page that was read by its address.
    pub title: String,
    pub url: String,
    // The short text the engine gave under the title.
    pub words: String,
}

// The sites of one finished call, taken from the text it returned: the places of a search, or the
// one page that was read. Only addresses of the web are kept, for an address is drawn as a link
// and the engines are not trusted with the scheme of it.
pub fn sources_of(arguments: &str, output: &str) -> Vec<Source> {
    let (_, address) = words_of(arguments);
    let address = address.trim();
    if !address.is_empty() {
        return if output.starts_with("The text of ") && is_web_address(address) {
            vec![Source { title: String::new(), url: address.to_string(), words: String::new() }]
        } else {
            Vec::new()
        };
    }
    let mut found: Vec<Source> = Vec::new();
    for part in output.split(BETWEEN) {
        let (mut title, mut url, mut words) = (String::new(), String::new(), String::new());
        for line in part.lines() {
            if let Some(rest) = line.strip_prefix("Title: ") {
                title = rest.trim().to_string();
            } else if let Some(rest) = line.strip_prefix("URL: ") {
                url = rest.trim().to_string();
            } else if let Some(rest) = line.strip_prefix("Words: ") {
                words = rest.trim().to_string();
            }
        }
        if is_web_address(&url) && !found.iter().any(|one| one.url == url) {
            found.push(Source { title, url, words });
        }
    }
    found
}

fn is_web_address(text: &str) -> bool {
    (text.starts_with("https://") || text.starts_with("http://"))
        && !text.chars().any(|c| c.is_whitespace() || c.is_control())
        && Url::parse(text).is_ok()
}

// The most bytes of one page that are read. A page of a news house may hold three times this in
// the markers of its header alone, and none of those markers are text.
const MAX_FETCH_BYTES: usize = 512 * 1024;
const MAX_BROWSER_FETCH_BYTES: usize = 1024 * 1024;

// The most text of a page, or of a whole answer, that reach the model. The size of the context
// is small, and the start of a page holds the best of it.
const MAX_PAGE_CHARS: usize = 16_000;

// The most places one search names.
const MAX_PLACES: usize = 6;

// The text between two places of the answer, and the text at the end that tell the model what
// to do with an address it likes.
const BETWEEN: &str = "\n\n---\n\n";
const LAST: &str = "\n\n---\n\nThese are short summaries of each result. To read a whole page, call again with its address, as {\"url\": \"https://...\"}.";

// The text that remains after a page of more text than this program sends.
const CUT: &str = "(the download of this page stopped here; the page itself is longer. Parts after the last one are not read.)";

// The engines, in the order they are worth asking. Two of the well known engines answer this
// computer with a test to prove that it is not a house of robots, or with a refusal to serve more
// than a few searches, and they do it for minutes at a time. A failure of one engine is passed on
// to the next, the engine that failed is left alone for a while (see `cool`), and the engines
// that are not resting are asked first.
const ENGINES: [&str; 3] = ["brave", "duckduckgo", "bing"];

// The marker that is in the tag opening one place of a Brave answer. The whole tag cannot be
// written out: the class of it carries a marker of the build of the engine, and that marker
// changes while the text of the page remains. The place of one answer therefore begins after
// the tag this marker is in, and ends where the next such tag remains.
const BRAVE_MARK: &str = "data-type=\"web\"";

// The address of the encyclopedia, which is the last place to look and holds text of one type
// only. It is named out loud when it answered, so the model does not take it for all of the
// web.
const ENCYCLOPEDIA: &str = "https://en.wikipedia.org/w/api.php?action=query&format=json&list=search&srlimit=6&srsearch=";
const ENCYCLOPEDIA_PAGE: &str = "https://en.wikipedia.org/wiki/";

// The text a browser of the computer reports, and the language to request. An engine that is
// not shown a browser answers with a test instead of an answer.
const AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0";

// The text of the call, and the text the user is shown.
pub fn definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": with_rule(String::from(
                "Search the web with `query` for ranked results and short summaries. To inspect a result, call again with its returned `url`; do not guess addresses. A long page comes in parts: pass `part` to read on. If a search is refused or rate limited, do not repeat it: read an authoritative page or API directly with `url`, such as a project's release feed or JSON API for a version number. Nothing read is stored.",
            )),
            "parameters": {
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Search terms or a question."
                    },
                    "url": {
                        "type": "string",
                        "description": "Returned page URL to read instead of searching."
                    },
                    "part": {
                        "type": "integer",
                        "description": "With `url`: which part of a long page to read, from 1."
                    }
                },
                "required": []
            }
        }
    })
}

// One place of a search answer.
#[derive(Clone)]
struct Place {
    title: String,
    address: String,
    words: String,
}

// What the call named: the text to search for, and the address to read. A model writes a name
// other than the one that was requested more often than one would think, so the other names a
// local model reaches for are read as well.
pub fn words_of(raw: &str) -> (String, String) {
    let Some(call) = object(raw) else {
        let part = tools::partial_text(raw.trim_start(), "query");
        let rest = tools::partial_text(raw.trim_start(), "url");
        return (part, rest);
    };
    (
        first(&call, &["query", "q", "search_query", "search", "text"]),
        first(&call, &["url", "uri", "href", "link"]),
    )
}

// Which part of a long page the call asks for: 1 unless it says.
pub fn part_of(raw: &str) -> usize {
    let Some(call) = object(raw) else { return 1 };
    let one = ["part", "page", "chunk"].iter().find_map(|key| call.get(*key));
    let number = match one {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(1) as usize,
        Some(Value::String(text)) => text.trim().parse::<usize>().unwrap_or(1),
        _ => 1,
    };
    number.clamp(1, 20)
}

// The one item the call named, as far as it has come. The user watches this while the call is
// written. An address is worth showing whole, for the text to search for may not have come yet.
pub fn partial_words(raw: &str) -> String {
    let text = raw.trim_start();
    let query = tools::partial_text(text, "query");
    if !query.is_empty() {
        return query;
    }
    tools::partial_text(text, "url")
}

// How long an engine is left alone after it refused, in seconds: what it asked for when it said,
// and otherwise by the kind of refusal. A refusal comes in a burst, and asking again in the middle
// of one only makes it longer.
fn rest_of(fail: &Fail) -> u64 {
    match fail.status {
        429 => fail.retry_after.unwrap_or(90).clamp(10, 300),
        403 | 202 => 180,
        UNUSED => 120,
        500..=599 => 30,
        0 => 15,
        _ => 60,
    }
}

// The status given to an answer that arrived whole and was not used, because it had nothing to do
// with the search.
const UNUSED: u16 = 299;

fn resting() -> &'static std::sync::Mutex<Vec<(String, Instant)>> {
    static REST: std::sync::OnceLock<std::sync::Mutex<Vec<(String, Instant)>>> = std::sync::OnceLock::new();
    REST.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

// The seconds an engine still has to rest, when it is resting.
pub(crate) fn rests(engine: &str) -> Option<u64> {
    let held = resting().lock().ok()?;
    let until = held.iter().find(|(name, _)| name == engine)?.1;
    let now = Instant::now();
    (until > now).then(|| (until - now).as_secs() + 1)
}

fn rest(engine: &str, fail: &Fail) {
    if let Ok(mut held) = resting().lock() {
        held.retain(|(name, _)| name != engine);
        held.push((engine.to_string(), Instant::now() + Duration::from_secs(rest_of(fail))));
    }
}

// A search made a moment ago is answered from what it found, so a model that asks the same thing
// twice does not spend an engine's patience on it.
const KEPT_FOR: Duration = Duration::from_secs(600);
const KEPT_MOST: usize = 24;

fn kept() -> &'static std::sync::Mutex<Vec<(String, Instant, Vec<Place>, bool)>> {
    static KEPT: std::sync::OnceLock<std::sync::Mutex<Vec<(String, Instant, Vec<Place>, bool)>>> = std::sync::OnceLock::new();
    KEPT.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

fn recall(key: &str) -> Option<(Vec<Place>, bool)> {
    let held = kept().lock().ok()?;
    held.iter()
        .find(|(name, at, _, _)| name == key && at.elapsed() < KEPT_FOR)
        .map(|(_, _, places, encyclopedia)| (places.clone(), *encyclopedia))
}

fn remember(key: &str, places: &[Place], encyclopedia: bool) {
    if let Ok(mut held) = kept().lock() {
        held.retain(|(name, at, _, _)| name != key && at.elapsed() < KEPT_FOR);
        held.push((key.to_string(), Instant::now(), places.to_vec(), encyclopedia));
        while held.len() > KEPT_MOST {
            held.remove(0);
        }
    }
}

// Whether an answer has anything to do with the search: at least one word of the search stands in
// one of the places. An engine that is refusing sometimes answers with the same stock results for
// whatever is asked, which is worse than an error, for it looks like an answer.
fn mentions(wanted: &str, places: &[Place]) -> bool {
    const SKIP: [&str; 20] = [
        "the", "and", "for", "are", "what", "which", "how", "with", "from", "that", "this", "latest",
        "newest", "new", "current", "about", "does", "best", "into", "who",
    ];
    let lowered = wanted.to_lowercase();
    let words: Vec<&str> = lowered
        .split(|c: char| !c.is_alphanumeric())
        .filter(|one| (one.chars().count() >= 3 || one.chars().any(|c| !c.is_ascii())) && !SKIP.contains(one))
        .collect();
    if words.is_empty() {
        return true;
    }
    places.iter().any(|place| {
        let held = format!("{} {} {}", place.title, place.words, place.address).to_lowercase();
        words.iter().any(|word| held.contains(word))
    })
}

// Look an item up, or read a page. The answer is the text the model is given.
pub fn run(raw: &str) -> tools::Report {
    let (query, address) = words_of(raw);
    if !address.trim().is_empty() {
        return read_page(address.trim(), part_of(raw));
    }
    let wanted = query.trim();
    if wanted.is_empty() {
        return tools::Report {
            ok: false,
            output: String::from(
                "The call needs text to search for, or the address of a page to read",
            ),
        };
    }
    let key = wanted.to_lowercase();
    if let Some((places, encyclopedia)) = recall(&key) {
        return told(places, encyclopedia);
    }
    let mut trouble: Vec<String> = Vec::new();
    let mut refused = false;
    // The engines that are not resting go first, in their order.
    let mut waiting: Vec<(&str, u64)> = Vec::new();
    let mut tried: Vec<&str> = Vec::new();
    for engine in ENGINES {
        if let Some(left) = rests(engine) {
            waiting.push((engine, left));
            continue;
        }
        tried.push(engine);
    }
    let ask_one = |engine: &str, trouble: &mut Vec<String>, refused: &mut bool| -> Option<Vec<Place>> {
        match ask(engine, wanted) {
            Ok(places) if !places.is_empty() => Some(places),
            Ok(_) => {
                trouble.push(format!("{engine} found nothing"));
                None
            }
            Err(fail) => {
                if matches!(fail.status, 429 | 403 | 202) {
                    *refused = true;
                }
                rest(engine, &fail);
                trouble.push(format!("{engine}: {}", fail.message));
                None
            }
        }
    };
    for engine in &tried {
        if let Some(places) = ask_one(engine, &mut trouble, &mut refused) {
            remember(&key, &places, false);
            return told(places, false);
        }
    }
    // The engines that are resting are asked as a last resort, the one that rests least first,
    // and only one of them: their rest is a guess, and it is cheaper to be wrong once than not to try.
    waiting.sort_by_key(|(_, left)| *left);
    let mut spared: Vec<String> = Vec::new();
    for (place, (engine, left)) in waiting.iter().enumerate() {
        if place == 0 {
            if let Some(places) = ask_one(engine, &mut trouble, &mut refused) {
                remember(&key, &places, false);
                return told(places, false);
            }
        } else {
            spared.push(format!("{engine} was left alone: it refused a moment ago, and rests for about {left} s more"));
        }
    }
    trouble.extend(spared);
    // The encyclopedia is the last place, and it is named as such in the answer.
    match encyclopedia(wanted) {
        Ok(places) if !places.is_empty() => {
            remember(&key, &places, true);
            return told(places, true);
        }
        Ok(_) => trouble.push(String::from("the encyclopedia found nothing")),
        Err(problem) => trouble.push(format!("the encyclopedia: {}", problem)),
    }
    let advice = if refused {
        " The search engines are refusing this computer, so repeating the search will not help. Read an authoritative page or API directly with `url` (for a software version, the project's own release feed or JSON API), or try again in a few minutes."
    } else {
        ""
    };
    tools::Report {
        ok: false,
        output: format!(
            "Nothing was found for \"{}\". {}.{advice}",
            first_words(wanted, 120),
            trouble.join("; ")
        ),
    }
}

// The answer of a search, in the form the model reads: a place, then the text between two
// places, and at the end the word about reading a whole page.
fn told(places: Vec<Place>, encyclopedia: bool) -> tools::Report {
    let mut parts: Vec<String> = Vec::new();
    for place in places.iter().take(MAX_PLACES) {
        parts.push(format!(
            "Title: {}\nURL: {}\nWords: {}",
            flat(&place.title, 200),
            place.address,
            flat(&place.words, 600)
        ));
    }
    let mut output = parts.join(BETWEEN);
    if encyclopedia {
        output = format!(
            "The web engines could not be reached, or found nothing usable. The text below is from the encyclopedia, which is not current news.\n\n{}",
            output
        );
    }
    output.push_str(LAST);
    if output.chars().count() > MAX_PAGE_CHARS {
        output = cut_words(&output, MAX_PAGE_CHARS);
    }
    tools::Report {
        ok: true,
        output,
    }
}

// The copy of a page the Internet Archive holds, for a page the site itself did not give: the
// text, and the day the copy was made. Nothing is asked of the archive but the address of the page.
fn archived(address: &str, limit: usize) -> Option<(String, String, bool)> {
    let api = format!("https://archive.org/wayback/available?url={}", urlencoding::encode(address));
    let said = fetch(&api).ok()?;
    let held: Value = serde_json::from_str(&said).ok()?;
    let near = held.get("archived_snapshots")?.get("closest")?;
    if near.get("available").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let stamp = near.get("timestamp")?.as_str()?.to_string();
    if stamp.len() < 8 || !stamp.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    // `id_` asks for the page as it was kept, without the bar of the archive over it.
    let raw = format!("https://web.archive.org/web/{stamp}id_/{address}");
    let got = fetch_full(&raw, limit, false).ok()?;
    Some((got.text, format!("{}-{}-{}", &stamp[0..4], &stamp[4..6], &stamp[6..8]), got.cut))
}

// A page, read as far as `limit` bytes. A site that says too many requests is given a moment and
// asked once more. A site that refuses a reader, limits it, or is down or gone is read through the
// copy the Internet Archive holds, when there is one, and the answer says so: the program is a
// personal tool that reads a page the way its user would by looking it up, and the archive is a
// public copy made for that. A page that needs a login is not looked for there.
fn fetch_page(address: &str, limit: usize) -> Result<(String, Option<String>, bool), String> {
    let mut fail = match fetch_full(address, limit, false) {
        Ok(got) => return Ok((got.text, None, got.cut)),
        Err(fail) => fail,
    };
    if matches!(fail.status, 429 | 503) {
        std::thread::sleep(Duration::from_secs(fail.retry_after.unwrap_or(2).clamp(1, 5)));
        match fetch_full(address, limit, false) {
            Ok(got) => return Ok((got.text, None, got.cut)),
            Err(again) => fail = again,
        }
    }
    if matches!(fail.status, 403 | 410 | 429 | 451 | 500..=599) {
        if let Some((text, day, cut)) = archived(address, limit) {
            return Ok((
                text,
                Some(format!(
                    "The site did not give the page ({}), so this is the copy the Internet Archive made on {day}; it may be out of date.",
                    fail.message
                )),
                cut,
            ));
        }
        // No copy: for a refusal, the way on is another source.
        return Err(if matches!(fail.status, 403 | 429 | 451) {
            format!(
                "{}. The Internet Archive has no copy of it either. Look for an official API or feed of the same information, or another site that reports it",
                fail.message
            )
        } else {
            fail.message
        });
    }
    Err(fail.message)
}

// The part of a page's words that the call asks for, and how many parts there are: each part is as
// long as one answer may be, cut at the end of a word, and the next begins where this one ends.
fn page_of(words: &str, part: usize) -> Option<(String, usize)> {
    let mut starts: Vec<usize> = vec![0];
    let mut at = 0usize;
    loop {
        let rest = &words[at..];
        if rest.chars().count() <= MAX_PAGE_CHARS {
            break;
        }
        let cut = cut_words(rest, MAX_PAGE_CHARS).len().max(1);
        at += cut;
        at += words[at..].len() - words[at..].trim_start().len();
        starts.push(at);
        if starts.len() > 400 {
            break;
        }
    }
    let parts = starts.len();
    if part == 0 || part > parts {
        return None;
    }
    let from = starts[part - 1];
    let to = starts.get(part).copied().unwrap_or(words.len());
    Some((words[from..to].trim().to_string(), parts))
}

// Read one page of the web, and give back its text. A long page is given in parts.
fn read_page(address: &str, part: usize) -> tools::Report {
    if !address.starts_with("http://") && !address.starts_with("https://") {
        return tools::Report {
            ok: false,
            output: format!(
                "\"{}\" is not an address that can be read. An address starts with http:// or https://",
                first_words(address, 120)
            ),
        };
    }
    // A later part is further into the page, so more of it is read.
    let limit = (MAX_FETCH_BYTES * part.max(1)).min(MAX_SCAN_BYTES);
    let (page, note, cut) = match fetch_page(address, limit) {
        Err(problem) => {
            return tools::Report {
                ok: false,
                output: format!("the page at {} could not be read: {}", address, problem),
            }
        }
        Ok(got) => got,
    };
    let words = to_words(&page);
    if words.trim().is_empty() {
        return tools::Report {
            ok: false,
            output: format!("the page at {} held no text to read", address),
        };
    }
    let Some((text, parts)) = page_of(&words, part) else {
        let (_, parts) = page_of(&words, 1).unwrap_or_default();
        return tools::Report {
            ok: false,
            output: format!(
                "the page at {} has {} part{} as far as it is read, so there is no part {}.",
                address,
                parts,
                if parts == 1 { "" } else { "s" },
                part
            ),
        };
    };
    let mut output = if parts > 1 {
        format!("The text of {address} (part {part} of {parts}):")
    } else {
        format!("The text of {address}:")
    };
    if let Some(note) = note {
        output.push_str(&format!("\n({note})"));
    }
    output.push_str("\n\n");
    output.push_str(&text);
    if part < parts {
        output.push_str(&format!(
            "\n\n(The page goes on. To read the next part, call again with the same url and \"part\": {}.)",
            part + 1
        ));
    } else if cut {
        output.push_str(&format!("\n\n{CUT}"));
    }
    tools::Report { ok: true, output }
}

// Ask one engine for the text of a search.
fn ask(engine: &str, wanted: &str) -> Result<Vec<Place>, Fail> {
    let address = match engine {
        "brave" => format!(
            "https://search.brave.com/search?q={}",
            urlencoding::encode(wanted)
        ),
        "duckduckgo" => format!(
            "https://html.duckduckgo.com/html/?q={}",
            urlencoding::encode(wanted)
        ),
        "bing" => format!(
            "https://www.bing.com/search?q={}&setlang=en",
            urlencoding::encode(wanted)
        ),
        other => return Err(Fail::plain(format!("no engine of that name: {}", other))),
    };
    let got = fetch_full(&address, MAX_FETCH_BYTES, false)?;
    // The test of DuckDuckGo arrives as a page that says it succeeded, so it is told by what it is.
    if engine == "duckduckgo" && (got.status == 202 || got.text.contains("anomaly-modal")) {
        return Err(Fail {
            status: 202,
            retry_after: None,
            message: String::from("it answered with a test of whether this is a robot, and no results (HTTP 202)"),
        });
    }
    let places = match engine {
        "brave" => brave_places(&got.text),
        "bing" => bing_places(&got.text),
        _ => duckduckgo_places(&got.text),
    };
    if !places.is_empty() && !mentions(wanted, &places) {
        return Err(Fail {
            status: UNUSED,
            retry_after: None,
            message: String::from("its results do not mention any word of the search, so they were not used"),
        });
    }
    Ok(places)
}

// The address Bing hides behind its own: the `u` of the link holds the real one, in base 64 with
// the two letters `a1` in front.
fn bing_target(href: &str) -> Option<String> {
    let link = href.replace("&amp;", "&");
    if !link.contains("bing.com/ck/") {
        return link.starts_with("http").then_some(link);
    }
    let at = link.find("&u=").or_else(|| link.find("?u="))? + 3;
    let coded = link[at..].split('&').next()?;
    let coded = coded.strip_prefix("a1").unwrap_or(coded);
    let made = base64_url_decode(coded)?;
    let text = String::from_utf8(made).ok()?;
    text.starts_with("http").then_some(text)
}

// Base 64 as it is written in an address (`-` and `_`), with or without the `=` at the end.
fn base64_url_decode(text: &str) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let (mut bits, mut have) = (0u32, 0u32);
    for c in text.trim_end_matches('=').bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        } as u32;
        bits = (bits << 6) | value;
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push(((bits >> have) & 0xff) as u8);
        }
    }
    Some(out)
}

// The places of an answer of Bing: every place is a list item of the class `b_algo`, with its
// title in a heading, and its short text in the caption.
fn bing_places(page: &str) -> Vec<Place> {
    const OPEN: &str = "<li class=\"b_algo\"";
    let mut out: Vec<Place> = Vec::new();
    let mut at = 0usize;
    while out.len() < MAX_PLACES {
        let Some(open) = find_from(page, at, OPEN) else { break };
        let end = find_from(page, open + OPEN.len(), OPEN).unwrap_or(page.len());
        at = end;
        let block = &page[open..end];
        let Some(h2) = block.find("<h2") else { continue };
        let Some(link) = find_from(block, h2, "href=\"") else { continue };
        let from = link + "href=\"".len();
        let Some(stop) = find_from(block, from, "\"") else { continue };
        let Some(address) = bing_target(&block[from..stop]) else { continue };
        let Some(gt) = find_from(block, stop, ">") else { continue };
        let Some(close) = find_from(block, gt, "</a>") else { continue };
        let title = words_of_marks(&block[gt + 1..close]);
        let mut said = String::new();
        if let Some(caption) = find_from(block, close, "class=\"b_caption\"") {
            if let Some(paragraph) = find_from(block, caption, "<p") {
                if let Some(open_p) = find_from(block, paragraph, ">") {
                    let stop_p = find_from(block, open_p, "</p>").unwrap_or(block.len());
                    said = words_of_marks(&block[open_p + 1..stop_p]);
                    if let Some(more) = said.rfind("Read more") {
                        said.truncate(more);
                    }
                    said = said.trim().to_string();
                }
            }
        }
        if !title.is_empty() && !out.iter().any(|one| one.address == address) {
            out.push(Place { title, address, words: said });
        }
    }
    out
}

// The places of an answer of Brave. Every place of its own accord opens with a marker that
// shows what type of item it is.
fn brave_places(page: &str) -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    let mut from = 0usize;
    while out.len() < MAX_PLACES {
        let Some(here) = find_from(page, from, BRAVE_MARK) else {
            break;
        };
        // The text of the place remains after the tag the marker is in, and not after the
        // marker itself, which is in the middle of that tag.
        let Some(open) = find_from(page, here, ">") else {
            break;
        };
        let start = open + 1;
        let next = find_from(page, start, BRAVE_MARK).unwrap_or(page.len());
        if let Some(one) = brave_block(page.get(start..next).unwrap_or("")) {
            out.push(one);
        }
        from = next.max(here + 1);
    }
    out
}

// One place of a Brave answer: its address, its title, and its short text. A block that is not
// in the form that was searched for is given up on, and the next block is read.
fn brave_block(block: &str) -> Option<Place> {
    let mut at = 0usize;
    let rest = past(block, &mut at, "<a href=\"")?;
    let end = rest.find('"')?;
    let address = clean(rest.get(..end)?);
    if !address.starts_with("http") {
        return None;
    }
    // The title hangs on the marker that opened the part of it.
    let rest = past(block, &mut at, "<div class=\"title")?;
    let title = quoted(rest, "title=\"")?;
    // The short text is in a part of their own after the title.
    let rest = past(block, &mut at, "<div class=\"content")?;
    let rest = match rest.find('>') {
        Some(at) => rest.get(at + 1..).unwrap_or(rest),
        None => rest,
    };
    let words = words_till(rest, "</div>")?;
    Some(Place {
        title,
        address,
        words: words_of_marks(&words),
    })
}

// The places of a DuckDuckGo answer. The address of a place hides behind the address of the
// engine, and is set free before the model is given it.
fn duckduckgo_places(page: &str) -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    let mut at = 0usize;
    while out.len() < MAX_PLACES {
        let Some(link) = find_from(page, at, "class=\"result__a\"") else {
            break;
        };
        let Some(href) = find_from(page, link, "href=\"") else {
            break;
        };
        let from = href + "href=\"".len();
        let Some(end) = find_from(page, from, "\"") else { break };
        let address = unhide(page.get(from..end).unwrap_or(""));
        let Some(open) = find_from(page, from, ">") else { break };
        let begin = open + 1;
        let Some(close) = find_from(page, begin, "</a>") else { break };
        let title = words_of_marks(page.get(begin..close).unwrap_or(""));
        // The short text is in the link of their own after the title.
        let Some(mark) = find_from(page, close, "class=\"result__snippet\"") else {
            break;
        };
        let body = mark + "class=\"result__snippet\"".len();
        let Some(open) = find_from(page, body, ">") else { break };
        let begin = open + 1;
        let Some(close) = find_from(page, begin, "</a>") else { break };
        let said = words_of_marks(page.get(begin..close).unwrap_or(""));
        // The reading carries on after the short text, so the next place read is the next one,
        // and not the same one again.
        at = close;
        if !address.starts_with("http") {
            continue;
        }
        out.push(Place {
            title,
            address,
            words: said,
        });
    }
    out
}

// The place a marker is in, at or after a place we had read to, when the marker is in what was
// left.
fn find_from(text: &str, at: usize, mark: &str) -> Option<usize> {
    let rest = text.get(at..)?;
    rest.find(mark).map(|found| at + found)
}

// The address behind the address of the engine.
fn unhide(text: &str) -> String {
    let Some(at) = text.find("uddg=") else {
        return clean(text);
    };
    let rest = &text[at + "uddg=".len()..];
    let cut = rest.split('&').next().unwrap_or(rest);
    match urlencoding::decode(cut) {
        Ok(made) => clean(&made),
        Err(_) => clean(text),
    }
}

// Ask the encyclopedia. It is not an engine of the whole web: its text is of one type, and the
// answer records it out loud when it was the one that answered.
fn encyclopedia(wanted: &str) -> Result<Vec<Place>, String> {
    let address = format!("{}{}", ENCYCLOPEDIA, urlencoding::encode(wanted));
    let page = fetch(&address)?;
    Ok(wiki_places(&page))
}

// The places of an answer of the encyclopedia. Its text is JSON, and the short text of a place
// hold markers of their own.
fn wiki_places(page: &str) -> Vec<Place> {
    let Ok(value) = serde_json::from_str::<Value>(page) else {
        return Vec::new();
    };
    let mut out: Vec<Place> = Vec::new();
    let Some(items) = value
        .pointer("/query/search")
        .and_then(|v| v.as_array())
    else {
        return out;
    };
    for item in items.iter().take(MAX_PLACES) {
        let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if title.is_empty() {
            continue;
        }
        let snippet = item.get("snippet").and_then(|v| v.as_str()).unwrap_or("");
        out.push(Place {
            address: format!("{}{}", ENCYCLOPEDIA_PAGE, urlencoding::encode(&title.replace(' ', "_"))),
            title,
            words: words_of_marks(snippet),
        });
    }
    out
}

// What a failed request says, so the caller can tell a rate limit from a block from a page that is
// gone, and decide whether to wait, to try another place, or to give up.
#[derive(Clone, Debug)]
pub(crate) struct Fail {
    // The status of the answer, or 0 when there was none (no connection, a refused address).
    pub status: u16,
    // The seconds the site asked to wait, when it said.
    pub retry_after: Option<u64>,
    pub message: String,
}

impl Fail {
    fn plain(message: impl Into<String>) -> Fail {
        Fail { status: 0, retry_after: None, message: message.into() }
    }
}

// What a successful request brought.
struct Fetched {
    address: String,
    text: String,
    status: u16,
    // True when the page filled everything that is read of it, so more of it may be there.
    cut: bool,
}

// What a status means, in the words the model reads.
pub(crate) fn status_words(code: u16) -> String {
    match code {
        401 => String::from("the page needs a login (HTTP 401)"),
        403 => String::from("the site refuses automated readers (HTTP 403)"),
        404 => String::from("there is no such page (HTTP 404)"),
        410 => String::from("the page is gone (HTTP 410)"),
        429 => String::from("rate limited: too many requests from this computer (HTTP 429)"),
        451 => String::from("the page is blocked for legal reasons (HTTP 451)"),
        500..=599 => format!("the site had an error (HTTP {code})"),
        other => format!("HTTP {other}"),
    }
}

// Get one address, and read what returns. The bytes are stopped at the cap, so a page that goes
// on for ever does not hold the program.
fn fetch(address: &str) -> Result<String, String> {
    fetch_full(address, MAX_FETCH_BYTES, false).map(|one| one.text).map_err(|one| one.message)
}

// Fetch one bounded public page and retain the final address after checked redirects. Browser
// previews use the same reader as search, so their navigation cannot bypass its URL checks. With
// `browser` set the cookies of the site go with the request, and the cookies it sets are kept for
// the pages that follow.
fn fetch_document_with(address: &str, limit: usize, browser: bool) -> Result<(String, String), String> {
    fetch_full(address, limit, browser).map(|one| (one.address, one.text)).map_err(|one| one.message)
}

// The body of an answer as plain bytes: a body the site sent in gzip is unpacked as it is read, so
// the limit that follows counts the text and not the compressed bytes. Nothing but gzip is asked
// for, and a body in another coding is left as it came.
fn decoded(reader: Box<dyn Read + Send + Sync + 'static>, encoding: &str) -> Box<dyn Read + Send + Sync + 'static> {
    if encoding.contains("gzip") {
        Box::new(flate2::read::MultiGzDecoder::new(reader))
    } else {
        reader
    }
}

// The request itself, with the failures told apart.
fn fetch_full(address: &str, limit: usize, browser: bool) -> Result<Fetched, Fail> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(20))
        .redirects(0)
        .build();
    let mut current = Url::parse(address).map_err(|_| Fail::plain("invalid URL"))?;
    for _ in 0..=5 {
        validate_public_url(&current).map_err(Fail::plain)?;
        // The headers a browser sends: a site that sees fewer of them is more likely to take the
        // reader for a robot.
        let mut call = agent
            .get(current.as_str())
            .set("user-agent", AGENT)
            .set("accept", "text/html,application/xhtml+xml,application/xml;q=0.9,application/json;q=0.8,*/*;q=0.7")
            .set("accept-language", "en-US,en;q=0.9")
            // Plain text is asked for; a site that sends it compressed anyway is read through
            // `decoded`.
            .set("accept-encoding", "identity");
        if browser {
            if let Some(cookie) = crate::page_proxy::header_for(&current) {
                call = call.set("cookie", &cookie);
            }
        }
        let response = match call.call() {
            Ok(one) => one,
            Err(ureq::Error::Status(code, one)) => {
                return Err(Fail {
                    status: code,
                    retry_after: one.header("retry-after").and_then(|text| text.trim().parse::<u64>().ok()),
                    message: status_words(code),
                });
            }
            Err(other) => return Err(Fail::plain(first_words(&other.to_string(), 200))),
        };
        if browser {
            for cookie in response.all("set-cookie") {
                crate::page_proxy::store(&current, cookie);
            }
        }
        if (300..400).contains(&response.status()) {
            let location = response
                .header("Location")
                .ok_or_else(|| Fail::plain("redirect had no destination"))?;
            current = current.join(location).map_err(|_| Fail::plain("redirect destination was invalid"))?;
            continue;
        }
        // A page read for the model looks past the menus that open long documentation pages; the
        // browser panel keeps its own plain limit.
        let status = response.status();
        let encoding = response.header("content-encoding").unwrap_or("").to_ascii_lowercase();
        let bytes = read_body(decoded(response.into_reader(), &encoding), limit, !browser).map_err(Fail::plain)?;
        let cut = bytes.len() >= limit;
        return Ok(Fetched {
            address: current.to_string(),
            text: String::from_utf8_lossy(&bytes).to_string(),
            status,
            cut,
        });
    }
    Err(Fail::plain("the page redirected too many times"))
}

// How far a page may be read to find where its text starts, and for how long.
const MAX_SCAN_BYTES: usize = 8 * 1024 * 1024;
const SCAN_TIME: Duration = Duration::from_secs(25);
// A page whose text starts this near the top is read as it always was.
const NEAR_TOP: usize = 64 * 1024;
// The least of a page after the start of its text that is worth giving instead of the top.
const LEAST_TEXT: usize = 16 * 1024;

// The place in a page where its text starts: the first main, article or top heading tag, at
// the earliest of the three. Tags such as <header> or <h10> are not these. `from` lets a
// search go on where the last one stopped.
fn content_marker(bytes: &[u8], from: usize) -> Option<usize> {
    let mut at = from;
    while let Some(found) = bytes.get(at..)?.iter().position(|b| *b == b'<') {
        let start = at + found;
        let rest = &bytes[start + 1..];
        for name in [&b"main"[..], b"article", b"h1"] {
            if rest.len() > name.len()
                && rest[..name.len()].eq_ignore_ascii_case(name)
                && matches!(rest[name.len()], b' ' | b'>' | b'/' | b'\t' | b'\n' | b'\r')
            {
                return Some(start);
            }
        }
        at = start + 1;
    }
    None
}

// Whether the start of a body is a page of markup and not a document of another kind.
fn looks_like_html(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_ascii_lowercase();
    ["<html", "<!doctype html", "<head", "<body"].iter().any(|mark| head.contains(mark))
}

// The body of a response, at most `limit` bytes of text. With `look_on` set, a page that fills the
// first `limit` bytes without its text having started - large documentation sites put more than
// a megabyte of menus in front of it - is read on until the text starts, and `limit` bytes are
// given from there. A page whose text starts near the top, and any page that cannot be read to
// the start of its text within the ceiling or the time, is given as the first `limit` bytes.
fn read_body(mut reader: impl Read, limit: usize, look_on: bool) -> Result<Vec<u8>, String> {
    let began = Instant::now();
    let mut bytes: Vec<u8> = Vec::new();
    (&mut reader)
        .take(limit as u64)
        .read_to_end(&mut bytes)
        .map_err(|problem| format!("The page could not be read: {problem}"))?;
    if !look_on || bytes.len() < limit || !looks_like_html(&bytes) {
        return Ok(bytes);
    }
    let mut marker = content_marker(&bytes, 0);
    if marker.is_some_and(|at| at <= NEAR_TOP) {
        return Ok(bytes);
    }
    let mut scanned = bytes.len();
    let mut chunk = vec![0u8; 64 * 1024];
    let mut ended = false;
    loop {
        if marker.is_some_and(|at| bytes.len() >= at + limit) {
            break;
        }
        if bytes.len() >= MAX_SCAN_BYTES || began.elapsed() > SCAN_TIME {
            break;
        }
        match reader.read(&mut chunk) {
            Ok(0) => {
                ended = true;
                break;
            }
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
            // A page that fails on the way is given as the top of it, as before.
            Err(_) => {
                bytes.truncate(limit);
                return Ok(bytes);
            }
        }
        if marker.is_none() {
            marker = content_marker(&bytes, scanned.saturating_sub(8));
            scanned = bytes.len();
        }
    }
    match marker {
        // A page that really ended after a short text gives that text; one that was cut off by
        // the ceiling or the time gives it only when there is enough of it to be worth more than
        // the top.
        Some(at) if ended || bytes.len() >= at + LEAST_TEXT => {
            let end = bytes.len().min(at + limit);
            Ok(bytes[at..end].to_vec())
        }
        _ => {
            bytes.truncate(limit);
            Ok(bytes)
        }
    }
}

pub(crate) fn validate_public_url_pub(url: &Url) -> Result<(), String> {
    validate_public_url(url)
}

// Never let a page reader reach the local machine or private network, including after redirects.
fn validate_public_url(url: &Url) -> Result<(), String> {
    use std::net::ToSocketAddrs;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
        return Err(String::from("only public http and https addresses can be opened"));
    }
    let host = url.host_str().ok_or_else(|| String::from("the address has no host"))?;
    let low = host.trim_end_matches('.').to_ascii_lowercase();
    if low == "localhost" || low.ends_with(".localhost") || low.ends_with(".local")
        || low == "metadata.google.internal" || low.ends_with(".internal") {
        return Err(String::from("local network addresses are not available to web tools"));
    }
    let port = url.port_or_known_default().ok_or_else(|| String::from("the address has no port"))?;
    let addresses = (host, port).to_socket_addrs().map_err(|_| String::from("the host could not be resolved"))?;
    let mut found = false;
    for address in addresses {
        found = true;
        if !public_ip(address.ip()) {
            return Err(String::from(
                "local network addresses are not available to web tools",
            ));
        }
    }
    if !found { return Err(String::from("the host has no public address")); }
    Ok(())
}

/// Whether an address is globally routable enough for a browser or page-reader request.
pub fn public_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_broadcast()
                && !ip.is_unspecified()
                && !ip.is_multicast()
                && a != 0
                && a < 224
                && !(a == 100 && (64..=127).contains(&b))
                && !(a == 192 && b == 0 && c == 0)
                && !(a == 192 && b == 0 && c == 2)
                && !(a == 192 && b == 88 && c == 99)
                && !(a == 198 && (b == 18 || b == 19 || b == 51 && c == 100))
                && !(a == 203 && b == 0 && c == 113)
        }
        std::net::IpAddr::V6(ip) => {
            let segments = ip.segments();
            let globally_routed = (segments[0] & 0xe000) == 0x2000;
            globally_routed
                && !ip.is_multicast()
                && !ip.is_loopback()
                && !ip.is_unspecified()
                && !ip.is_unique_local()
                && !ip.is_unicast_link_local()
                && ip.to_ipv4_mapped().is_none()
                // Special-purpose 2001::/23 assignments and the 6to4 and documentation ranges.
                && !(segments[0] == 0x2001 && segments[1] <= 0x01ff)
                && !(segments[0] == 0x2001 && segments[1] == 0x0db8)
                && segments[0] != 0x2002
                && !(segments[0] == 0x3fff && segments[1] <= 0x0fff)
        }
    }
}

// The native browser shares the page reader's public-address rule for top-level navigation.
pub fn validate_public_browser_url(address: &str) -> Result<Url, String> {
    let url = Url::parse(address).map_err(|_| String::from("invalid URL"))?;
    validate_public_url(&url)?;
    Ok(url)
}

// The hosts that only serve advertisements. A page loads them in frames, and the engine reports a frame that goes there as
// a navigation, so the tab was shown as on "tpc.googlesyndication.com" and the page was read from there. They are never a
// place to go to, and the browser proxy does not take a request to them. Nothing that a page needs to work is on the list:
// not the captcha, the fonts, the tag manager or the analytics.
const AD_HOSTS: &[&str] = &[
    "googlesyndication.com",
    "doubleclick.net",
    "googleadservices.com",
    "adservice.google.com",
    "2mdn.net",
    "adsystem.com",
    "amazon-adsystem.com",
    "adnxs.com",
    "adsrvr.org",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "casalemedia.com",
    "moatads.com",
    "smartadserver.com",
    "adform.net",
    "teads.tv",
    "media.net",
];

/// Whether the host only serves advertisements, itself or as a subdomain of a host that does.
pub fn is_ad_host(host: &str) -> bool {
    let low = host.trim_end_matches('.').to_ascii_lowercase();
    let google_ads = low.starts_with("adservice.google.");
    google_ads
        || AD_HOSTS
            .iter()
            .any(|ad| low == *ad || low.strip_suffix(ad).is_some_and(|front| front.ends_with('.')))
}

/// Parse a browser navigation without resolving DNS on the GUI thread. Actual requests still go
/// through the checked browser proxy, which resolves the host and rejects private destinations.
pub fn parse_public_browser_url(address: &str) -> Result<Url, String> {
    let url = Url::parse(address).map_err(|_| String::from("invalid URL"))?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(String::from("only public http and https addresses can be opened"));
    }
    let host = url
        .host_str()
        .ok_or_else(|| String::from("the address has no host"))?;
    let low = host.trim_end_matches('.').to_ascii_lowercase();
    if low == "localhost"
        || low.ends_with(".localhost")
        || low.ends_with(".local")
        || low == "metadata.google.internal"
        || low.ends_with(".internal")
    {
        return Err(String::from("local network addresses are not available to web tools"));
    }
    if is_ad_host(&low) || crate::adblock::blocks_host(&low) {
        return Err(String::from("an advertisement address is not a page to open"));
    }
    if matches!(url.host(), Some(url::Host::Ipv4(_) | url::Host::Ipv6(_))) {
        validate_public_url(&url)?;
    }
    Ok(url)
}

// The text of a page of markers. The parts that hold no text for a user are dropped whole: the
// header of the page, the programmes of it, the styles of it, and the notes of the writer. A
// marker that ends a block of text leaves a new line behind, and the marker of a list leaves a
// dash. The rest of the markers go.
fn to_words(page: &str) -> String {
    let mut out = String::new();
    let mut rest = page;
    // A page of nothing but markers would go on for as long as it is long, so the reading has a
    // ceiling of its own.
    let mut guard = 0usize;
    while let Some(at) = rest.find('<') {
        out.push_str(&decode(&rest[..at]));
        guard += 1;
        if guard > 100_000 {
            break;
        }
        // A part with no text for a user is left out whole.
        if let Some(after) = dropped(rest, at) {
            rest = after;
            continue;
        }
        if starts_any(&rest[at..], BLOCK_ENDS) {
            out.push('\n');
        }
        if starts_any(&rest[at..], LIST_MARKS) {
            out.push_str("\n- ");
        }
        let Some(gt) = mark_end(&rest[at..]) else { break };
        rest = &rest[at + gt + 1..];
    }
    if !rest.is_empty() {
        out.push_str(&decode(rest));
    }
    tidy_words(&out)
}

// A browser snapshot of a page and the links the model may choose to follow.
pub(crate) fn browser_read(address: &str) -> Result<(String, String, Vec<(String, String)>, String), String> {
    let (final_url, page) = fetch_document_with(address, MAX_BROWSER_FETCH_BYTES, true)?;
    let mut links = Vec::new();
    let mut from = 0usize;
    while links.len() < 30 {
        let Some(open) = find_ignore(&page[from..], "<a") else { break };
        let start = from + open;
        let Some(end) = mark_end(&page[start..]) else { break };
        let tag = &page[start..start + end + 1];
        let Some(href_at) = find_ignore(tag, "href") else { from = start + end + 1; continue };
        let after = tag.get(href_at + 4..).unwrap_or("").trim_start();
        let Some(after) = after.strip_prefix('=') else { from = start + end + 1; continue };
        let value = after.trim_start();
        let raw = if let Some(rest) = value.strip_prefix('"') { rest.split('"').next().unwrap_or("") }
            else if let Some(rest) = value.strip_prefix('\'') { rest.split('\'').next().unwrap_or("") }
            else { value.split_whitespace().next().unwrap_or("").trim_end_matches('>') };
        if raw.is_empty() || raw.starts_with('#') || raw.starts_with("javascript:") { from = start + end + 1; continue; }
        let label_start = start + end + 1;
        let label = find_ignore(&page[label_start..], "</a").map(|n| &page[label_start..label_start + n]).unwrap_or("");
        let label = first_words(&to_words(label), 160);
        if let Ok(base) = Url::parse(&final_url) {
            if let Ok(target) = base.join(raw) {
                links.push((if label.is_empty() { target.as_str().to_string() } else { label }, target.to_string()));
            }
        }
        from = start + end + 1;
    }
    Ok((final_url, to_words(&page), links, page))
}

// The parts of a page that hold nothing a user would want to read, with the marker that closes
// each of them. Markers of a page are written in either half of the alphabet, so each pair is
// searched for without minding the case.
//
// The markers of the site of a page is here as well: the menu of it, the tools at its side and
// the text at the bottom remain the same on every page of the site, and they are not the text
// the page was written about. The marker of a header is not among them, for many a page hangs
// the text of its front on one.
const DROPS: [(&str, &str); 11] = [
    ("<script", "</script>"),
    ("<style", "</style>"),
    ("<!--", "-->"),
    ("<noscript", "</noscript>"),
    ("<svg", "</svg>"),
    ("<template", "</template>"),
    ("<head", "</head>"),
    ("<nav", "</nav>"),
    ("<aside", "</aside>"),
    ("<form", "</form>"),
    ("<footer", "</footer>"),
];

// The page after a part of it that holds no text, when the marker at the place requested opens
// such a part. Nothing is left when the marker that ends the part is not in the page at all,
// which is how a page truncated in the middle of a programme of its own is left remaining
// there. The text of such a programme is no text for a user, and reading it would fill the
// answer of them.
fn dropped(page: &str, at: usize) -> Option<&str> {
    let head = page.get(at..)?;
    for (open, close) in DROPS {
        if !opens(head, open) {
            continue;
        }
        let rest = head.get(open.len()..)?;
        let Some(end) = find_ignore(rest, close) else {
            return Some("");
        };
        return rest.get(end + close.len()..);
    }
    drop_hidden_element(page, at)
}

// Hidden fallback markup is not part of the page a user sees. Pages such as GitHub's login
// page put a generic fragment-load error inside a hidden element, then replace that fragment
// in the browser. The fallback can also become visible when only that fragment fails, even
// though the rest of the page loaded successfully.
fn drop_hidden_element(page: &str, at: usize) -> Option<&str> {
    let head = page.get(at..)?;
    let end = mark_end(head)?;
    let opening = head.get(..=end)?;
    let (name, closing, self_closing) = html_tag(opening)?;
    let hidden = has_html_attribute(opening, "hidden");
    let fallback = has_html_attribute(opening, "data-show-on-forbidden-error");
    if closing || !(hidden || fallback) {
        return None;
    }
    if self_closing || is_void_element(name) {
        return head.get(end + 1..);
    }

    let mut depth = 1usize;
    let mut offset = end + 1;
    while let Some(rest) = page.get(at + offset..) {
        let Some(next) = rest.find('<') else {
            return Some("");
        };
        let start = offset + next;
        let marker = page.get(at + start..)?;
        let Some(marker_end) = mark_end(marker) else {
            return Some("");
        };
        let Some(tag) = marker.get(..=marker_end) else {
            return Some("");
        };
        if let Some((found, is_closing, is_self_closing)) = html_tag(tag) {
            if found.eq_ignore_ascii_case(name) {
                if is_closing {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return page.get(at + start + marker_end + 1..);
                    }
                } else if !is_self_closing && !is_void_element(found) {
                    depth += 1;
                }
            }
        }
        offset = start + marker_end + 1;
    }
    Some("")
}

fn html_tag(tag: &str) -> Option<(&str, bool, bool)> {
    let end = mark_end(tag)?;
    let mut at = 1usize;
    let closing = tag.as_bytes().get(at) == Some(&b'/');
    if closing {
        at += 1;
    }
    while tag
        .as_bytes()
        .get(at)
        .is_some_and(|byte| byte.is_ascii_whitespace())
    {
        at += 1;
    }
    let start = at;
    while tag.as_bytes().get(at).is_some_and(|byte| {
        !byte.is_ascii_whitespace() && *byte != b'/' && *byte != b'>'
    }) {
        at += 1;
    }
    let name = tag.get(start..at)?;
    if name.is_empty() {
        return None;
    }
    let self_closing = !closing && tag.get(..end)?.trim_end().ends_with('/');
    Some((name, closing, self_closing))
}

fn has_html_attribute(opening: &str, wanted: &str) -> bool {
    let Some(end) = mark_end(opening) else {
        return false;
    };
    let Some((_, closing, _)) = html_tag(opening) else {
        return false;
    };
    if closing {
        return false;
    }
    let bytes = opening.as_bytes();
    let mut at = 1usize;
    while bytes
        .get(at)
        .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'/')
    {
        at += 1;
    }
    while bytes.get(at).is_some_and(|byte| {
        !byte.is_ascii_whitespace() && *byte != b'/' && *byte != b'>'
    }) {
        at += 1;
    }
    while at < end {
        while bytes
            .get(at)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'/')
        {
            at += 1;
        }
        let start = at;
        while bytes.get(at).is_some_and(|byte| {
            !byte.is_ascii_whitespace() && *byte != b'=' && *byte != b'/' && *byte != b'>'
        }) {
            at += 1;
        }
        if at == start {
            at += 1;
            continue;
        }
        if opening.get(start..at).is_some_and(|name| name.eq_ignore_ascii_case(wanted)) {
            return true;
        }
        while bytes
            .get(at)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            at += 1;
        }
        if bytes.get(at) == Some(&b'=') {
            at += 1;
            while bytes
                .get(at)
                .is_some_and(|byte| byte.is_ascii_whitespace())
            {
                at += 1;
            }
            if bytes
                .get(at)
                .is_some_and(|byte| *byte == b'\'' || *byte == b'"')
            {
                let quote = bytes[at];
                at += 1;
                while at < end && bytes.get(at) != Some(&quote) {
                    at += 1;
                }
                if at < end {
                    at += 1;
                }
            } else {
                while bytes
                    .get(at)
                    .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'>')
                {
                    at += 1;
                }
            }
        }
    }
    false
}

fn is_void_element(name: &str) -> bool {
    [
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
        "param", "source", "track", "wbr",
    ]
        .iter()
        .any(|void| name.eq_ignore_ascii_case(void))
}

// The markers that end a block of text, and the markers that open a part of a list.
const BLOCK_ENDS: &[&str] = &[
    "</p", "</div", "<br", "</li", "</h1", "</h2", "</h3", "</h4", "</h5", "</h6", "</tr",
    "</table", "</section", "</article", "</blockquote", "</header", "</footer", "</nav",
    "<hr", "</figure", "</pre", "</dl", "</ul", "</ol",
];
const LIST_MARKS: &[&str] = &["<li", "<dt", "<dd", "<tr"];

// True when the marker at the start of the text is the name that was requested, and that name
// is all of the word. The marker of the header of a page is not the marker of a header of it,
// and reading one for the other would delete the text of the page.
fn opens(head: &str, name: &str) -> bool {
    let Some(tail) = head.get(..name.len()) else {
        return false;
    };
    if !tail.eq_ignore_ascii_case(name) {
        return false;
    }
    match head.get(name.len()..name.len() + 1) {
        Some(next) => !next.chars().next().is_some_and(|ch| ch.is_ascii_alphanumeric()),
        None => false,
    }
}

// True when the text at the front begin with any of the markers. The front is taken with an
// appearance that minds the end of a character: the text of a page may begin with a sign of
// more than one byte, and cutting a marker out of the middle of one would stop the program.
fn starts_any(head: &str, marks: &[&str]) -> bool {
    marks.iter().any(|mark| {
        head.get(..mark.len())
            .is_some_and(|front| front.eq_ignore_ascii_case(mark))
    })
}

// The place a run of text is in, without minding the case of it. Markers of a page are written
// in both halves of the alphabet by different houses.
fn find_ignore(text: &str, wanted: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let needle = wanted.as_bytes();
    if needle.is_empty() || needle.len() > bytes.len() {
        return None;
    }
    let mut at = 0usize;
    while at + needle.len() <= bytes.len() {
        if bytes[at..at + needle.len()].eq_ignore_ascii_case(needle) {
            return Some(at);
        }
        at += 1;
    }
    None
}

// The text of a page, prepared: the spaces of the markers go, many new lines in a row become
// two, and the text of one line remains together.
fn tidy_words(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let kept = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if kept.is_empty() {
            // A line of nothing is worth keeping between two parts, and nowhere else.
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&kept);
        out.push('\n');
    }
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().to_string()
}

// The text with the markers of the page turned back into the characters they mean. A marker
// that is not known remains as it was written, which reads better than a word that went
// missing.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        // A name of a marker is short. A longer run of text behind an ampersand is an
        // ampersand, and not a marker.
        let Some(end) = tail.find(';').filter(|place| *place < 12) else {
            out.push('&');
            rest = tail;
            continue;
        };
        match entity(&tail[..end]) {
            Some(ch) => {
                out.push(ch);
                rest = &tail[end + 1..];
            }
            None => {
                // A marker that is not one of ours remains as it was written, for a word with a
                // hole in it reads worse than one with a strange sign.
                out.push('&');
                out.push_str(&tail[..end]);
                out.push(';');
                rest = &tail[end + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// The character a marker of a page means. The short text of a page is full of the markers that
// no key of a keyboard has.
fn entity(name: &str) -> Option<char> {
    let name = name.trim();
    if let Some(rest) = name.strip_prefix('#') {
        let number = match rest.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => rest.parse::<u32>().ok()?,
        };
        return char::from_u32(number);
    }
    match name.to_ascii_lowercase().as_str() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" | "ensp" | "emsp" | "thinsp" => Some(' '),
        "middot" | "bull" => Some('-'),
        "hellip" | "mldr" => Some('…'),
        "mdash" => Some('—'),
        "ndash" => Some('–'),
        "lsquo" => Some('‘'),
        "rsquo" => Some('’'),
        "ldquo" => Some('“'),
        "rdquo" => Some('”'),
        "laquo" => Some('«'),
        "raquo" => Some('»'),
        "copy" => Some('©'),
        "reg" => Some('®'),
        "trade" => Some('™'),
        "deg" => Some('°'),
        "euro" => Some('€'),
        "pound" => Some('£'),
        _ => None,
    }
}

// The end of a marker of a page, counted from the sign that opened it. A page of today carries
// whole answers of its own in the text between two quotes of a marker, and such a run may hold
// the sign that seems to close the marker. Reading the marker as ended there would pour the
// text of the attribute into the answer.
fn mark_end(text: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (at, ch) in text.char_indices() {
        match quote {
            Some(opened) => {
                if ch == opened {
                    quote = None;
                }
            }
            None => match ch {
                '"' | '\'' => quote = Some(ch),
                '>' => return Some(at),
                _ => {}
            },
        }
    }
    // A marker whose quote never ends is read to its first sign, which is what a browser makes
    // of the text between the quotes.
    text.find('>')
}

// The text of a part of a page that still holds markers: the markers go, and what is left is
// one line of text.
fn words_of_marks(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out.push_str(&decode(&rest[..at]));
        // The marker ends at the sign that closes it, and not at a sign before where it opened,
        // which would eat text that was no marker.
        let Some(gt) = mark_end(&rest[at..]) else { break };
        rest = &rest[at + gt + 1..];
    }
    if !rest.is_empty() {
        out.push_str(&decode(rest));
    }
    flat(&out, MAX_PAGE_CHARS)
}

// Move a place in a page past a marker, and give back what is left after it. Nothing returns
// when the marker is not in what was left, which is how a page of a form that was not expected
// is given up on.
fn past<'a>(page: &'a str, at: &mut usize, mark: &str) -> Option<&'a str> {
    let rest = page.get(*at..)?;
    let found = rest.find(mark)?;
    *at += found + mark.len();
    page.get(*at..)
}

// The value of one named part of a marker, such as the title behind title=". The text of it is
// turned back into characters, for an engine writes its titles with the markers of a page
// around them.
fn quoted(text: &str, key: &str) -> Option<String> {
    let at = text.find(key)? + key.len();
    let rest = text.get(at..)?;
    let end = rest.find('"')?;
    Some(one_line(rest.get(..end)?))
}

// The text between where the reading stops and the marker that ends it.
fn words_till(text: &str, end_mark: &str) -> Option<String> {
    let end = text.find(end_mark)?;
    Some(text[..end].to_string())
}

// Text made one line, and cut at the length requested. The text remains as they were written,
// markers and all.
fn flat(text: &str, most: usize) -> String {
    let kept = text.split_whitespace().collect::<Vec<_>>().join(" ");
    first_words(&kept, most)
}

// The page text flattened to one line: the markup around it is dropped, runs of spaces are
// collapsed, and the line is cut to the length requested.
fn one_line(text: &str) -> String {
    let kept = decode(text).split_whitespace().collect::<Vec<_>>().join(" ");
    first_words(&kept, MAX_PAGE_CHARS)
}

// The first text of a run, cut at the length requested, with a marker that shows the rest was
// left out.
fn first_words(text: &str, most: usize) -> String {
    let out: String = text.chars().take(most).collect();
    if out.chars().count() < text.chars().count() {
        return format!("{} ...", out);
    }
    out
}

// Text cut at the length requested, at the end of a whole word.
fn cut_words(text: &str, most: usize) -> String {
    let mut out: String = text.chars().take(most).collect();
    if out.chars().count() == text.chars().count() {
        return out;
    }
    if let Some(at) = out.rfind(' ') {
        out.truncate(at);
    }
    out
}

// The text of the call, made into an item with parts in it.
fn object(raw: &str) -> Option<Value> {
    let text = raw.trim();
    let cut = tools::extract_object(text).unwrap_or(text);
    serde_json::from_str::<Value>(cut)
        .ok()
        .filter(|value| value.is_object())
}

// The first of a list of names that holds text. A model writes "q" for the text to search for,
// or "uri" for an address, more often than one would think.
fn first(call: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(text) = call.get(*key).and_then(|v| v.as_str()) {
            if !text.trim().is_empty() {
                return text.trim().to_string();
            }
        }
    }
    String::new()
}

// An address made plain: the markers of a page behind it are turned back, and the spaces of it
// go, for an address has none.
fn clean(text: &str) -> String {
    let kept: String = decode(text).chars().filter(|ch| !ch.is_whitespace()).collect();
    first_words(&kept, 600)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_of_advertisements_is_never_a_page_of_the_browser() {
        for ad in ["https://tpc.googlesyndication.com/safeframe/1/", "https://googleads.g.doubleclick.net/x", "https://adservice.google.de/"] {
            assert!(parse_public_browser_url(ad).is_err(), "{ad}");
        }
        for page in ["https://example.org/", "https://www.google.com/recaptcha/api2/anchor", "https://www.gstatic.com/x", "https://notdoubleclick.net/"] {
            assert!(parse_public_browser_url(page).is_ok(), "{page}");
        }
        assert!(is_ad_host("PAGEAD.GOOGLESYNDICATION.COM.") && !is_ad_host("googlesyndication.com.evil.org"));
    }

    #[test]
    fn browser_navigation_only_accepts_public_http_addresses() {
        assert_eq!(
            parse_public_browser_url("https://example.org/path?q=one")
                .unwrap()
                .as_str(),
            "https://example.org/path?q=one"
        );
        for address in [
            "file:///etc/passwd",
            "ftp://example.org/",
            "http://localhost/",
            "http://service.local/",
            "http://127.0.0.1/",
            "http://192.168.1.1/",
            "http://[::1]/",
            "https://user:secret@example.org/",
        ] {
            assert!(parse_public_browser_url(address).is_err(), "{address}");
        }
        assert!(public_ip("2001:4860:4860::8888".parse().unwrap()));
        assert!(!public_ip("64:ff9b::c0a8:101".parse().unwrap()));
        assert!(!public_ip("2001:db8::1".parse().unwrap()));
        assert!(!public_ip("192.0.0.1".parse().unwrap()));
    }

    #[test]
    fn the_call_needs_one_of_the_two_things() {
        let out = run("{}");
        assert!(!out.ok);
        assert!(out.output.contains("text to search for"));
    }

    #[test]
    fn a_mark_that_is_ours_and_one_that_is_not() {
        assert_eq!(decode("a &amp; b &lt; c &nbsp; d &rocks;"), "a & b < c   d &rocks;");
    }

    #[test]
    fn the_words_of_a_page_are_cut_of_their_marks() {
        let page = "<head><title>ti &amp; tle</title></head><h1>Lake</h1><p>a &amp; b</p><script>no</script><ul><li>one</li></ul>";
        assert_eq!(to_words(page), "Lake\na & b\n\n- one");
    }

    #[test]
    fn a_brave_answer_gives_its_places() {
        let page = r#"<div class="s" data-type="web"><a href="https://example.org/a"><div class="title x" title="A &amp; B">A &amp; B</div></a><div class="content">one &lt; two</div></div>"#;
        let found = brave_places(page).remove(0);
        assert_eq!(found.address, "https://example.org/a");
        assert_eq!(found.title, "A & B");
        assert_eq!(found.words, "one < two");
    }

    // The form of a place of an answer of Brave, taken from the page of the engine on the day
    // this was written. The class of the marker that opens a place carries a marker of the
    // build of the engine, so the text that name a build is not searched for, and the old form
    // of the block above is read as well as this one.
    #[test]
    fn a_brave_answer_of_today_gives_its_places() {
        let page = concat!(
            r#"<div class="snippet svelte-jmfu5f" data-pos="0" data-type="web" data-keynav="true">"#,
            r#"<div class="result-body"><div class="result-content">"#,
            r#"<a href="https://en.wikipedia.org/wiki/Lake_Erie" target="_self">"#,
            r#"<div class="site-name-content"><div>Wikipedia</div></div>"#,
            r#"<div class="title search-snippet-title line-clamp-1" title="Lake Erie - Wikipedia">Lake Erie - Wikipedia</div></a>"#,
            r#"<div class="generic-snippet"><div class="content line-clamp-dynamic">"#,
            r#"<!--[0--><span class="t-secondary">6 days ago -</span><!--]--> "#,
            r#"<strong>Lake</strong> <strong>Erie</strong> is the fourth-largest lake.</div></div>"#,
            r#"</div></div></div>"#,
            r#"<div class="snippet svelte-jmfu5f" data-pos="1" data-type="web">"#,
            r#"<a href="https://www.britannica.com/place/Lake-Erie">"#,
            r#"<div class="title" title="Lake Erie">Lake Erie</div></a>"#,
            r#"<div class="content">Lake Erie, the fourth largest of North America's Great Lakes.</div>"#,
            r#"</div>"#,
        );
        let found = brave_places(page);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].address, "https://en.wikipedia.org/wiki/Lake_Erie");
        assert_eq!(found[0].title, "Lake Erie - Wikipedia");
        assert!(
            found[0].words.starts_with("6 days ago - Lake Erie is the"),
            "{}",
            found[0].words
        );
        assert_eq!(found[1].address, "https://www.britannica.com/place/Lake-Erie");
        assert_eq!(found[1].title, "Lake Erie");
    }

    // A page truncated in the middle of a programme of its own holds no text past the place it
    // was cut at, for the text of a programme is no text for a user. The menu of the site of a
    // page, the tools at its side and the text at the bottom are left out whole.
    #[test]
    fn the_house_of_a_page_is_left_out_of_its_words() {
        let cut = "<p>words</p><script>var marks = {\"a\": \"b\"";
        assert_eq!(to_words(cut), "words");
        let house = "<nav><a>menu</a></nav><p>the words</p><aside>the side</aside><footer>the foot</footer>";
        assert_eq!(to_words(house), "the words");
    }

    #[test]
    fn github_login_fragment_fallback_is_not_page_text() {
        let page = concat!(
            "<main><h1>Sign in to GitHub</h1>",
            "<include-fragment data-target=\"webauthn-status.fragment\">",
            "<div data-show-on-forbidden-error hidden><h3>Uh oh!</h3>",
            "<p>There was an error while loading. ",
            "<a aria-label=\"Please reload this page\">Please reload this page</a>.</p>",
            "</div></include-fragment></main>"
        );

        let text = to_words(page);
        assert!(text.contains("Sign in to GitHub"), "{text}");
        assert!(!text.contains("There was an error while loading"), "{text}");
        assert!(!text.contains("Please reload this page"), "{text}");
    }

    // A marker of a page may carry the sign that seems to close it in the text of a part of its
    // own, for a page of today writes whole answers into the markers it opens with. The text
    // behind such a sign are no text of the page.
    #[test]
    fn a_mark_may_hold_the_sign_that_closes_another_mark() {
        let page = "<p>x <span data-mw='{\"wt\":\"a > b\"}'>and</span> y</p><p>words</p>";
        let made = to_words(page);
        assert_eq!(made, "x and y\nwords");
    }

    // The marker of a page may hold a sign of more than one byte, for a page is written in the
    // tongues of the world. The twelfth byte of the marker below is in the middle of a sign,
    // and a marker of twelve bytes searched for by its length alone would be cut out of it.
    #[test]
    fn a_mark_of_a_page_may_hold_a_sign_of_more_than_one_byte() {
        let head = "<p class=\"a\u{e9}\">x";
        assert!(!starts_any(head, BLOCK_ENDS));
        assert_eq!(to_words(head), "x");
    }

    #[test]
    fn a_duckduckgo_answer_gives_its_places() {
        let page = r##"<a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.org%2Fx&amp;rut=1">Lake &amp; fish</a><a class="result__snippet" href="#">deep &lt; wide</a>"##;
        let found = duckduckgo_places(page).remove(0);
        assert_eq!(found.address, "https://example.org/x");
        assert_eq!(found.title, "Lake & fish");
        assert_eq!(found.words, "deep < wide");
    }

    // Documentation sites put more than a megabyte of menus before the text. The reader goes on
    // until the text starts and gives a window from there.
    fn menus(bytes: usize) -> String {
        let mut page = String::from("<html><head><title>Docs</title></head><body><div id=\"menu\">");
        while page.len() < bytes {
            page.push_str("<ul><li><a href=\"/x\">Menu entry</a></li></ul>");
        }
        page.push_str("</div>");
        page
    }

    #[test]
    fn a_page_with_a_megabyte_of_menus_is_read_to_its_text() {
        let mut page = menus(1_200_000);
        page.push_str("<main><h2>Install</h2><p>Run the install command here.</p></main></body></html>");
        let body = read_body(std::io::Cursor::new(page.into_bytes()), MAX_FETCH_BYTES, true).unwrap();
        let words = to_words(&String::from_utf8_lossy(&body));
        assert!(words.contains("Run the install command here."), "{words}");
        assert!(!words.contains("Menu entry"), "the menus were given with the text");
        // The old reading gave only the menus.
        let old = read_body(std::io::Cursor::new(menus(1_200_000).into_bytes()), MAX_FETCH_BYTES, false).unwrap();
        assert!(!to_words(&String::from_utf8_lossy(&old)).contains("install command"));
    }

    #[test]
    fn a_page_whose_text_starts_near_the_top_is_read_as_before() {
        let mut page = String::from("<html><body><main><p>The answer.</p></main>");
        while page.len() < 900_000 {
            page.push_str("<p>more text</p>");
        }
        let all = page.clone().into_bytes();
        let body = read_body(std::io::Cursor::new(all.clone()), MAX_FETCH_BYTES, true).unwrap();
        assert_eq!(body, all[..MAX_FETCH_BYTES].to_vec(), "the same first window");
    }

    #[test]
    fn a_page_with_no_start_of_text_gives_its_top_and_other_bodies_are_left_alone() {
        // No main, article or heading in more than the ceiling: the top is given.
        let page = menus(MAX_SCAN_BYTES + 100_000).into_bytes();
        let body = read_body(std::io::Cursor::new(page.clone()), MAX_FETCH_BYTES, true).unwrap();
        assert_eq!(body, page[..MAX_FETCH_BYTES].to_vec());
        // A body that is no page is never read on, whatever it holds.
        let mut json = String::from("{\"k\":\"");
        while json.len() < 700_000 {
            json.push_str("<main>");
        }
        let body = read_body(std::io::Cursor::new(json.into_bytes()), MAX_FETCH_BYTES, true).unwrap();
        assert_eq!(body.len(), MAX_FETCH_BYTES);
        // Tags that only look like the markers are not them.
        assert_eq!(content_marker(b"<header><h10><mainframe>", 0), None);
        assert_eq!(content_marker(b"<DIV><Main class=x>", 0), Some(5));
    }

    // The sites of a call are the places of a search, or the page it read, each once, and only
    // addresses of the web.
    #[test]
    fn the_sites_of_a_call_are_taken_from_what_it_returned() {
        let output = format!(
            "Title: Lake Erie\nURL: https://en.wikipedia.org/wiki/Lake_Erie\nWords: a big lake{between}\
             Title: Lake fish\nURL: https://example.com/fish\nWords: deep{between}\
             Title: Again\nURL: https://example.com/fish\nWords: twice{between}\
             Title: Bad\nURL: javascript:alert(1)\nWords: no{last}",
            between = BETWEEN,
            last = LAST
        );
        let found = sources_of(r#"{"query":"lake"}"#, &output);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].title, "Lake Erie");
        assert_eq!(found[0].url, "https://en.wikipedia.org/wiki/Lake_Erie");
        assert_eq!(found[0].words, "a big lake");
        assert_eq!(found[1].url, "https://example.com/fish");
        // A page that was read is one site, named by its address.
        let page = sources_of(r#"{"url":"https://docs.example.com/a"}"#, "The text of https://docs.example.com/a:\n\nwords");
        assert_eq!(page, vec![Source { title: String::new(), url: "https://docs.example.com/a".into(), words: String::new() }]);
        // A failed read names nothing, and neither does an address that is no address of the web.
        assert!(sources_of(r#"{"url":"https://docs.example.com/a"}"#, "the page could not be read").is_empty());
        assert!(sources_of(r#"{"url":"file:///etc/passwd"}"#, "The text of file:///etc/passwd:").is_empty());
    }

    // One answer of Bing as it comes: the title and the address are in the heading, the address is
    // hidden in the `u` of a link of Bing's own, and the short text is in the caption.
    #[test]
    fn a_bing_answer_gives_its_places_with_the_real_addresses() {
        let page = concat!(
            r#"<ol id="b_results"><li class="b_algo" data-id iid=SERP.1><div class="b_tpcn"><a class="tilk" href="https://www.bing.com/ck/a?!&amp;&amp;p=zz&amp;u=a1aHR0cHM6Ly9ydXN0LWxhbmcub3JnLw&amp;ntb=1">x</a></div>"#,
            r#"<h2><a target="_blank" href="https://www.bing.com/ck/a?!&amp;&amp;p=abc&amp;ptn=3&amp;u=a1aHR0cHM6Ly9ydXN0LWxhbmcub3JnLw&amp;ntb=1" h="ID=SERP,1.2"><strong>Rust</strong> Programming Language</a></h2>"#,
            r#"<div class="b_caption"><p class="b_lineclamp2">A language empowering everyone to build reliable software.<a class="b_algoReadMore" href="https://www.bing.com/ck/a?x">Read more</a></p></div></li>"#,
            r#"<li class="b_algo" data-id><h2><a href="https://www.bing.com/ck/a?!&amp;&amp;p=q&amp;u=a1aHR0cHM6Ly9lbi53aWtpcGVkaWEub3JnL3dpa2kvUnVzdF8ocHJvZ3JhbW1pbmdfbGFuZ3VhZ2Up&amp;ntb=1">Rust (programming language) - Wikipedia</a></h2>"#,
            r#"<div class="b_caption"><p>Rust is a general-purpose programming language.</p></div></li></ol>"#
        );
        let found = bing_places(page);
        assert_eq!(found.len(), 2, "{}", found.len());
        assert_eq!(found[0].address, "https://rust-lang.org/");
        assert_eq!(found[0].title, "Rust Programming Language");
        assert_eq!(found[0].words, "A language empowering everyone to build reliable software.");
        assert_eq!(found[1].address, "https://en.wikipedia.org/wiki/Rust_(programming_language)");
        assert_eq!(bing_target("https://example.com/a"), Some(String::from("https://example.com/a")));
        assert_eq!(bing_target("javascript:x"), None);
    }

    // Results that do not mention the search are not an answer; stock results for any question are
    // what an engine gives when it is refusing.
    #[test]
    fn results_that_ignore_the_search_are_not_used() {
        let place = |title: &str| Place { title: title.into(), address: "https://x.example/".into(), words: String::new() };
        assert!(mentions("rust borrow checker", &[place("Rust Programming Language")]));
        assert!(!mentions("sourdough starter ratio", &[place("Minecraft - Explore, Build and Survive")]));
        assert!(mentions("the new what", &[place("anything")]), "a search of only little words cannot be judged");
        // A search in another script is judged by its own letters.
        assert!(mentions("我的世界 版本", &[place("我的世界 官方网站")]));
        assert!(!mentions("我的世界 版本", &[place("Rust Programming Language")]));
    }

    // A long page comes in parts that follow one another with nothing lost and nothing twice.
    #[test]
    fn a_long_page_comes_in_parts_that_follow_each_other() {
        let words: String = (0..9000).map(|n| format!("word{n} ")).collect();
        let (first, parts) = page_of(&words, 1).unwrap();
        assert!(parts >= 3, "{parts}");
        assert!(first.chars().count() <= MAX_PAGE_CHARS && first.starts_with("word0 "));
        let mut joined = String::new();
        for part in 1..=parts {
            let (text, count) = page_of(&words, part).unwrap();
            assert_eq!(count, parts);
            joined.push_str(&text);
            joined.push(' ');
        }
        assert_eq!(joined.split_whitespace().count(), 9000, "no word is lost or repeated");
        assert!(page_of(&words, parts + 1).is_none());
        assert_eq!(page_of("short page", 1).unwrap(), (String::from("short page"), 1));
        assert!(page_of("short page", 2).is_none());
    }

    #[test]
    fn the_part_of_a_page_is_read_from_the_call() {
        assert_eq!(part_of(r#"{"url":"https://a.example","part":3}"#), 3);
        assert_eq!(part_of(r#"{"url":"https://a.example","part":"2"}"#), 2);
        assert_eq!(part_of(r#"{"url":"https://a.example"}"#), 1);
        assert_eq!(part_of(r#"{"url":"https://a.example","part":0}"#), 1);
        assert_eq!(part_of(r#"{"url":"https://a.example","part":999}"#), 20);
    }

    // An engine that refused is left alone for the time it asked for, or for a time that fits the
    // kind of refusal.
    #[test]
    fn an_engine_that_refused_is_left_alone() {
        let limited = Fail { status: 429, retry_after: Some(45), message: String::new() };
        assert_eq!(rest_of(&limited), 45);
        assert_eq!(rest_of(&Fail { status: 429, retry_after: None, message: String::new() }), 90);
        assert_eq!(rest_of(&Fail { status: 429, retry_after: Some(5000), message: String::new() }), 300);
        assert_eq!(rest_of(&Fail { status: 202, retry_after: None, message: String::new() }), 180);
        assert_eq!(rest_of(&Fail { status: UNUSED, retry_after: None, message: String::new() }), 120);
        assert_eq!(rests("no-such-engine"), None);
        rest("test-engine-a", &limited);
        let left = rests("test-engine-a").expect("it rests");
        assert!((40..=46).contains(&left), "{left}");
        assert_eq!(status_words(429), "rate limited: too many requests from this computer (HTTP 429)");
        assert!(status_words(403).contains("refuses automated readers"));
    }

    // A search made a moment ago is answered from what it found.
    #[test]
    fn a_repeated_search_is_answered_from_memory() {
        let places = vec![Place { title: "T".into(), address: "https://a.example/".into(), words: "w".into() }];
        remember("a very particular test query", &places, false);
        let (again, encyclopedia) = recall("a very particular test query").expect("it is kept");
        assert_eq!((again.len(), encyclopedia), (1, false));
        assert!(recall("another query").is_none());
    }

    // A body a site sends in gzip is read as the text it holds.
    #[test]
    fn a_gzip_body_is_unpacked_as_it_is_read() {
        use std::io::Write;
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(b"<html><body><main><p>Hello from a packed page.</p></main></body></html>").unwrap();
        let bytes = packed.finish().unwrap();
        let plain: Box<dyn Read + Send + Sync> = decoded(Box::new(std::io::Cursor::new(bytes.clone())), "gzip");
        let body = read_body(plain, MAX_FETCH_BYTES, true).unwrap();
        assert!(to_words(&String::from_utf8_lossy(&body)).contains("Hello from a packed page."));
        // Without the word of the site that it is packed, the bytes are left as they are.
        let left: Box<dyn Read + Send + Sync> = decoded(Box::new(std::io::Cursor::new(bytes.clone())), "");
        assert_eq!(read_body(left, MAX_FETCH_BYTES, false).unwrap(), bytes);
    }

    // The archive path, on a page that is not in dispute: the copy the Internet Archive holds of
    // the front page of a public project.
    #[test]
    #[ignore = "asks the real web"]
    fn live_archive_copy() {
        let (text, day, _) = archived("https://www.rust-lang.org/", MAX_FETCH_BYTES).expect("the archive holds a copy");
        println!("copy of {day}: {} bytes, words: {}", text.len(), to_words(&text).chars().take(120).collect::<String>());
        assert!(to_words(&text).to_lowercase().contains("rust"));
        assert_eq!(day.len(), 10);
    }

    // Against the real engines, which answer differently from one day to the next, so it is asked
    // for by name:   cargo test -p autumn-natter-core --lib -- --ignored --nocapture live_search
    #[test]
    #[ignore = "asks the real engines"]
    fn live_search() {
        let said = run(r#"{"query":"rust borrow checker explained"}"#);
        println!("{}\n---", said.output.chars().take(900).collect::<String>());
        let again = run(r#"{"query":"rust borrow checker explained"}"#);
        println!("second call equal: {}", again.output == said.output);
        let page = run(r#"{"url":"https://en.wikipedia.org/wiki/Rust_(programming_language)","part":2}"#);
        println!("{}", page.output.chars().take(300).collect::<String>());
    }

    #[test]
    fn the_encyclopedia_answer_gives_its_places() {
        let page = r#"{"query":{"search":[{"title":"Lake Erie","snippet":"a <b>big</b> lake"}]}}"#;
        let found = wiki_places(page).remove(0);
        assert_eq!(found.title, "Lake Erie");
        assert_eq!(found.address, "https://en.wikipedia.org/wiki/Lake_Erie");
        assert_eq!(found.words, "a big lake");
    }

    #[test]
    fn the_names_a_model_uses_for_its_two_parts() {
        assert_eq!(words_of("{\"q\":\"Lake Erie\"}").0, "Lake Erie");
        assert_eq!(words_of("{\"uri\":\"https://e.org\"}").1, "https://e.org");
        assert_eq!(partial_words("{\"query\":\"La"), "La");
    }

    #[test]
    fn every_place_of_the_answer_gives_its_three_things() {
        let places = vec![Place { title: "Lake".into(), address: "https://e.org".into(), words: "deep".into() }];
        let made = told(places, false).output;
        assert!(made.contains("Title: Lake\nURL: https://e.org\nWords: deep"), "{}", made);
        assert!(made.contains("---"), "{}", made);
    }
}


