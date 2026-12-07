// The blocker of advertisements and trackers of the browser. It reads the filter lists of uBlock Origin (the lists the
// project keeps for it, and EasyList and EasyPrivacy) and does with them what a browser that cannot run an extension can:
//
// - a request to a host that a rule of the form `||host^` names is refused by the browser proxy, and so is a navigation of
//   a tab to it (an advertisement's frame reports itself as a navigation of the tab);
// - the elements that the cosmetic rules (`##.banner`, `site.com##.box`) name are hidden by a style that goes into every
//   page before it is drawn, which also takes them out of what the model is shown of the page.
//
// This is the part of uBlock Origin that the engine of a webview lets through. A tunnel of HTTPS shows the proxy the host and
// not the path, so the rules that name a path, a regular expression or a type of request, and the procedural rules and
// scriptlets of uBlock (`:has-text()`, `+js()`), are left out. None of the code of uBlock Origin is in this program: only
// its lists are read, from the folder they are kept in, so the program stays under its own licence.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, SystemTime};

/// The lists, by the name of the file they are kept in and the address they are fetched from. They are the lists uBlock
/// Origin starts with, from the mirror its own project keeps.
pub const LISTS: &[(&str, &str)] = &[
    ("ublock-filters", "https://ublockorigin.github.io/uAssets/filters/filters.min.txt"),
    ("ublock-badware", "https://ublockorigin.github.io/uAssets/filters/badware.min.txt"),
    ("easylist", "https://ublockorigin.github.io/uAssets/thirdparties/easylist.txt"),
    ("easyprivacy", "https://ublockorigin.github.io/uAssets/thirdparties/easyprivacy.txt"),
];

/// A list younger than this is not fetched again by the check at the start.
const FRESH: Duration = Duration::from_secs(7 * 24 * 3600);
/// The most a list may be, in bytes.
const BIGGEST_LIST: u64 = 40 * 1024 * 1024;
/// The most the style put into a page may hold, in bytes of selectors, and the most generic selectors it takes.
const MOST_STYLE_BYTES: usize = 3 * 1024 * 1024;
const MOST_GENERIC: usize = 20_000;

static ON: AtomicBool = AtomicBool::new(true);
static BLOCKED: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
static FILTERS: RwLock<Option<Arc<Filters>>> = RwLock::new(None);
static NOTE: RwLock<String> = RwLock::new(String::new());

/// What the rules come to.
#[derive(Default)]
pub struct Filters {
    block: HashSet<String>,
    allow: HashSet<String>,
    generic: Vec<String>,
    generic_off: HashSet<String>,
    specific: HashMap<String, Vec<String>>,
    specific_off: HashMap<String, Vec<String>>,
    network: usize,
    cosmetic: usize,
    script: OnceLock<String>,
}

pub fn set_enabled(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

fn current() -> Option<Arc<Filters>> {
    FILTERS.read().ok().and_then(|held| held.clone())
}

fn dir_of(data: &Path) -> PathBuf {
    data.join("adblock")
}

fn is_host(word: &str) -> bool {
    !word.is_empty()
        && word.contains('.')
        && word.len() < 254
        && word.split('.').all(|label| !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

// The words of the selector that a webview cannot answer. A rule with one of them is left out: one wrong selector would
// make the browser throw away the whole rule it stands in.
fn plain_selector(selector: &str) -> bool {
    const NOT: &[&str] = &[
        ":has-text", ":contains(", ":matches-", ":xpath(", ":upward(", ":style(", ":remove(", ":min-text", ":watch-attr", ":others(",
        ":nth-ancestor", ":shadow(", ":-abp-", ":not(:has-text", "+js(", "::", ":-js(", "{", "}", "\\", "<", "\n", ":has(:",
    ];
    !selector.is_empty() && selector.len() < 600 && !NOT.iter().any(|word| selector.contains(word))
}

impl Filters {
    /// The rules of one list, added to these.
    fn add_list(&mut self, text: &str) {
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('!') || line.starts_with('[') {
                continue;
            }
            // The list of hosts of a hosts file.
            if let Some(rest) = line.strip_prefix("0.0.0.0 ").or_else(|| line.strip_prefix("127.0.0.1 ")) {
                let host = rest.trim().to_ascii_lowercase();
                if is_host(&host) && host != "localhost.localdomain" {
                    self.block.insert(host);
                    self.network += 1;
                }
                continue;
            }
            if let Some((places, selector, off)) = split_cosmetic(line) {
                self.add_cosmetic(places, selector, off);
            } else {
                self.add_network(line);
            }
        }
    }

    fn add_cosmetic(&mut self, places: &str, selector: &str, off: bool) {
        if !plain_selector(selector) {
            return;
        }
        self.cosmetic += 1;
        let mut wanted: Vec<String> = Vec::new();
        let mut unwanted: Vec<String> = Vec::new();
        for place in places.split(',').map(str::trim).filter(|place| !place.is_empty()) {
            if place.contains('*') || place.contains('/') {
                // A rule of every top-level domain, or of a path: not one a host decides.
                if !off {
                    return;
                }
                continue;
            }
            match place.strip_prefix('~') {
                Some(not) => unwanted.push(not.to_ascii_lowercase()),
                None => wanted.push(place.to_ascii_lowercase()),
            }
        }
        if off {
            if wanted.is_empty() {
                self.generic_off.insert(selector.to_string());
            }
            for place in wanted {
                self.specific_off.entry(place).or_default().push(selector.to_string());
            }
            return;
        }
        if wanted.is_empty() {
            self.generic.push(selector.to_string());
        } else {
            for place in wanted {
                self.specific.entry(place).or_default().push(selector.to_string());
            }
        }
        for place in unwanted {
            self.specific_off.entry(place).or_default().push(selector.to_string());
        }
    }

    // A rule `||host^`, with at most the options that do not narrow what it covers to a part of the requests.
    fn add_network(&mut self, line: &str) {
        let (allow, rule) = match line.strip_prefix("@@") {
            Some(rest) => (true, rest),
            None => (false, line),
        };
        let (pattern, options) = match rule.rsplit_once('$') {
            Some((pattern, options)) if !options.contains('/') => (pattern, options),
            _ => (rule, ""),
        };
        let Some(rest) = pattern.strip_prefix("||") else { return };
        let host = rest.strip_suffix('^').unwrap_or(rest).to_ascii_lowercase();
        if !is_host(&host) {
            return;
        }
        if rest.len() > host.len() + 1 {
            return;
        }
        for option in options.split(',').map(str::trim).filter(|option| !option.is_empty()) {
            if !matches!(option, "third-party" | "3p" | "all" | "important") {
                return;
            }
        }
        self.network += 1;
        if allow {
            self.allow.insert(host);
        } else {
            self.block.insert(host);
        }
    }

    /// Whether a request to the host is refused: a rule names it or a host above it, and no rule of leave-alone does.
    pub fn blocks(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let mut blocked = false;
        let mut at = host.as_str();
        loop {
            if self.allow.contains(at) {
                return false;
            }
            blocked = blocked || self.block.contains(at);
            match at.split_once('.') {
                Some((_, rest)) if rest.contains('.') => at = rest,
                _ => break,
            }
        }
        blocked
    }

    pub fn rules(&self) -> (usize, usize) {
        (self.network, self.cosmetic)
    }

    /// The script that is put into a page before it is drawn: it hides what the cosmetic rules of the page's host name.
    pub fn script(&self) -> &str {
        self.script.get_or_init(|| self.make_script())
    }

    fn make_script(&self) -> String {
        let quote = |text: &str| serde_json::to_string(text).unwrap_or_else(|_| String::from("\"\""));
        let mut used = 0usize;
        let mut generic: Vec<&str> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for selector in &self.generic {
            if generic.len() >= MOST_GENERIC || used > MOST_STYLE_BYTES / 2 {
                break;
            }
            if !self.generic_off.contains(selector) && seen.insert(selector) {
                used += selector.len() + 3;
                generic.push(selector);
            }
        }
        let mut specific = String::from("{");
        let mut first = true;
        let mut places: Vec<&String> = self.specific.keys().collect();
        places.sort();
        for place in places {
            if used > MOST_STYLE_BYTES {
                break;
            }
            let selectors = &self.specific[place];
            let joined = selectors.join("\u{1}");
            used += joined.len() + place.len() + 8;
            if !first {
                specific.push(',');
            }
            first = false;
            specific.push_str(&quote(place));
            specific.push(':');
            specific.push_str(&quote(&joined));
        }
        specific.push('}');
        let mut off = String::from("{");
        let mut first = true;
        for (place, selectors) in &self.specific_off {
            if !first {
                off.push(',');
            }
            first = false;
            off.push_str(&quote(place));
            off.push(':');
            off.push_str(&quote(&selectors.join("\u{1}")));
        }
        off.push('}');
        format!(
            "(function(){{try{{if(window.__autumnAdblock){{return;}}window.__autumnAdblock=true;\
             var G={g},S={s},O={o},host=String(location.hostname||'').toLowerCase();\
             if(!host){{return;}}var labels=host.split('.'),keys=[];\
             for(var i=0;i<labels.length-1;i++){{keys.push(labels.slice(i).join('.'));}}\
             var off={{}};keys.forEach(function(k){{if(O[k]){{O[k].split('\\u0001').forEach(function(x){{off[x]=1;}});}}}});\
             var list=G.filter(function(x){{return !off[x];}});\
             keys.forEach(function(k){{if(S[k]){{S[k].split('\\u0001').forEach(function(x){{if(!off[x]){{list.push(x);}}}});}}}});\
             if(!list.length){{return;}}\
             var style=document.createElement('style');style.setAttribute('data-autumn-adblock','');\
             (document.head||document.documentElement).appendChild(style);var sheet=style.sheet;\
             function put(group){{try{{sheet.insertRule(group.join(',')+'{{display:none!important}}',sheet.cssRules.length);}}\
             catch(e){{if(group.length>1){{var h=group.length>>1;put(group.slice(0,h));put(group.slice(h));}}}}}}\
             for(var j=0;j<list.length;j+=200){{put(list.slice(j,j+200));}}\
             }}catch(e){{}}}})();",
            g = serde_json::to_string(&generic).unwrap_or_else(|_| String::from("[]")),
            s = specific,
            o = off,
        )
    }
}

// The parts of a cosmetic rule: the places it is for, the selector, and whether it is an exception. Procedural and
// scriptlet rules (`#?#`, `#$#`, `##+js`) are no cosmetic rule of this blocker.
fn split_cosmetic(line: &str) -> Option<(&str, &str, bool)> {
    if let Some(at) = line.find("#@#") {
        return Some((&line[..at], &line[at + 3..], true));
    }
    if line.contains("#?#") || line.contains("#$#") || line.contains("#%#") || line.contains("#@?#") || line.contains("#@$#") {
        return None;
    }
    let at = line.find("##")?;
    // A network rule may hold "##" in its path, and never after a "$" of options or a "/".
    if line[..at].contains('/') || line[..at].contains('$') || line[..at].contains('|') {
        return None;
    }
    Some((&line[..at], &line[at + 2..], false))
}

/// Whether a request to the host is refused: the blocker is on, and a list or the table of advertisement hosts names it.
pub fn blocks_host(host: &str) -> bool {
    if !enabled() {
        return false;
    }
    let refused = crate::search::is_ad_host(host) || current().is_some_and(|filters| filters.blocks(host));
    if refused {
        BLOCKED.fetch_add(1, Ordering::Relaxed);
    }
    refused
}

/// The script for the pages of the browser, or nothing when the blocker is off or has no list yet.
pub fn page_script() -> String {
    if !enabled() {
        return String::new();
    }
    current().map(|filters| filters.script().to_string()).unwrap_or_default()
}

/// The lists in the folder, read again. What is read replaces what was held.
pub fn load(data: &Path) {
    let dir = dir_of(data);
    let mut filters = Filters::default();
    let mut found = 0;
    for (name, _) in LISTS {
        if let Ok(text) = std::fs::read_to_string(dir.join(format!("{name}.txt"))) {
            filters.add_list(&text);
            found += 1;
        }
    }
    let (network, cosmetic) = filters.rules();
    if let Ok(mut held) = FILTERS.write() {
        *held = (found > 0).then(|| Arc::new(filters));
    }
    set_note(if found == 0 {
        String::from("No filter list is here yet.")
    } else {
        format!("{found} lists: {network} rules for hosts and {cosmetic} rules for hiding elements.")
    });
}

fn set_note(text: String) {
    if let Ok(mut held) = NOTE.write() {
        *held = text;
    }
}

fn stale(file: &Path) -> bool {
    std::fs::metadata(file)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| SystemTime::now().duration_since(time).ok())
        .is_none_or(|age| age > FRESH)
}

fn fetch(address: &str) -> Result<String, String> {
    use std::io::Read;
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout(Duration::from_secs(90))
        .build();
    let response = agent.get(address).call().map_err(|problem| problem.to_string())?;
    let mut text = String::new();
    response
        .into_reader()
        .take(BIGGEST_LIST)
        .read_to_string(&mut text)
        .map_err(|problem| problem.to_string())?;
    // A page that is no list (an error page, a login) is not kept.
    let head: String = text.chars().take(2000).collect::<String>().to_ascii_lowercase();
    if text.len() < 200 || head.contains("<html") || head.contains("<!doctype") {
        return Err(String::from("the answer was not a filter list"));
    }
    Ok(text)
}

/// Fetches the lists, all of them with `force`, and else the ones that are missing or a week old. It reads them again
/// after. It does one thing at a time, so a second call while one is running returns at once.
pub fn update(data: &Path, force: bool) -> String {
    if BUSY.swap(true, Ordering::SeqCst) {
        return String::from("The lists are being fetched.");
    }
    let dir = dir_of(data);
    let _ = std::fs::create_dir_all(&dir);
    let mut got = 0;
    let mut failed: Vec<String> = Vec::new();
    for (name, address) in LISTS {
        let file = dir.join(format!("{name}.txt"));
        if !force && !stale(&file) {
            continue;
        }
        set_note(format!("Fetching {name}…"));
        match fetch(address) {
            Ok(text) => {
                let part = dir.join(format!("{name}.part"));
                if std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, &file)).is_ok() {
                    got += 1;
                } else {
                    failed.push(format!("{name}: it could not be saved"));
                }
            }
            Err(problem) => failed.push(format!("{name}: {problem}")),
        }
    }
    load(data);
    BUSY.store(false, Ordering::SeqCst);
    let mut said = current_note();
    if got > 0 {
        said = format!("{got} lists fetched. {said}");
    }
    if !failed.is_empty() {
        said = format!("{said} Not fetched: {}.", failed.join("; "));
    }
    set_note(said.clone());
    said
}

pub fn busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}

fn current_note() -> String {
    NOTE.read().map(|held| held.clone()).unwrap_or_default()
}

/// What the settings page shows of the blocker.
pub fn status() -> serde_json::Value {
    serde_json::json!({
        "enabled": enabled(),
        "busy": busy(),
        "blocked": BLOCKED.load(Ordering::Relaxed),
        "note": current_note(),
    })
}

/// The start: the lists that are in the folder are read at once, and those that are missing or old are fetched after, away
/// from the thread of the start. Nothing is fetched while the blocker is off.
pub fn begin(data: PathBuf, on: bool) {
    set_enabled(on);
    load(&data);
    if on && !cfg!(test) {
        std::thread::spawn(move || {
            update(&data, false);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(text: &str) -> Filters {
        let mut filters = Filters::default();
        filters.add_list(text);
        filters
    }

    #[test]
    fn a_rule_of_a_host_refuses_the_host_and_what_stands_under_it() {
        let filters = made("! a list\n||ads.example.com^\n||tracker.net^$third-party\n@@||good.tracker.net^\n0.0.0.0 bad.org\n");
        assert!(filters.blocks("ads.example.com"));
        assert!(filters.blocks("x.ads.example.com"));
        assert!(!filters.blocks("example.com"));
        assert!(filters.blocks("tracker.net") && filters.blocks("a.tracker.net"));
        assert!(!filters.blocks("good.tracker.net"), "a rule of leave-alone wins");
        assert!(filters.blocks("bad.org."));
        assert!(!filters.blocks("notads.example.com"));
    }

    #[test]
    fn the_rules_a_proxy_cannot_answer_are_left_out() {
        let filters = made(
            "||a.com/ads/*\n||b.com^$script\n||c.com^$domain=d.com\n/banner[0-9]+/\n||e.com^$removeparam=x\n||f.com^$popup\n",
        );
        for host in ["a.com", "b.com", "c.com", "e.com", "f.com"] {
            assert!(!filters.blocks(host), "{host}");
        }
    }

    #[test]
    fn the_rules_for_hiding_are_sorted_into_generic_and_those_of_a_site() {
        let filters = made("##.banner\nsite.com##.box\n~other.com##.wide\n#@#.banner\nsite.com#@#.box\nsite.com##div:has-text(x)\n##+js(abort)\nsite.com#?#.p:has-text(y)\n");
        assert_eq!(filters.generic, vec![".banner".to_string(), ".wide".to_string()]);
        assert!(filters.generic_off.contains(".banner"));
        assert_eq!(filters.specific.get("site.com"), Some(&vec![".box".to_string()]));
        assert_eq!(filters.specific_off.get("other.com"), Some(&vec![".wide".to_string()]));
        assert!(filters.specific.get("site.com").is_some_and(|list| list.len() == 1), "procedural rules are left out");
    }

    #[test]
    fn the_script_is_made_of_the_rules_and_names_no_broken_syntax() {
        let filters = made("##.banner\nsite.com##.box\n");
        let script = filters.script();
        assert!(script.contains("\".banner\"") && script.contains("\"site.com\""));
        assert!(script.contains("display:none!important"));
        assert!(!script.contains("{{") && !script.contains("}}}}"));
        assert_eq!(filters.script().as_ptr(), script.as_ptr(), "it is made once");
    }

    #[test]
    fn a_network_rule_with_a_double_hash_in_its_path_is_no_cosmetic_rule() {
        assert!(split_cosmetic("||x.com/a##b").is_none());
        assert_eq!(split_cosmetic("x.com##.a"), Some(("x.com", ".a", false)));
        assert_eq!(split_cosmetic("x.com#@#.a"), Some(("x.com", ".a", true)));
    }

    // Reads the real lists over the network: run on request, with `--ignored`.
    #[test]
    #[ignore]
    fn the_real_lists_are_fetched_and_read() {
        let room = std::env::temp_dir().join(format!("autumn-adblock-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&room);
        let said = update(&room, true);
        println!("{said}");
        let filters = current().expect("the lists were read");
        let (network, cosmetic) = filters.rules();
        println!("network {network}, cosmetic {cosmetic}, script {} bytes", filters.script().len());
        assert!(network > 1000 && cosmetic > 1000);
        assert!(filters.blocks("tpc.googlesyndication.com") || crate::search::is_ad_host("tpc.googlesyndication.com"));
        assert!(!filters.blocks("www.google.com") && !filters.blocks("wikipedia.org") && !filters.blocks("github.com"));
        assert!(!filters.blocks("www.gstatic.com") && !filters.blocks("fonts.googleapis.com"));
        for host in ["www.youtube.com", "youtube.com", "i.ytimg.com", "www.amazon.com", "challenges.cloudflare.com", "hcaptcha.com", "js.hcaptcha.com",
            "cdn.jsdelivr.net", "cdnjs.cloudflare.com", "stackoverflow.com", "reddit.com", "www.reddit.com", "twitter.com", "x.com", "duckduckgo.com",
            "huggingface.co", "docs.rs", "crates.io", "en.wikipedia.org", "news.ycombinator.com", "www.bing.com", "www.recaptcha.net", "ajax.googleapis.com",
            "static.cloudflareinsights.com", "api.github.com", "raw.githubusercontent.com", "www.facebook.com", "linkedin.com", "www.nytimes.com", "medium.com"] {
            println!("{host}: {}", filters.blocks(host));
        }
        let _ = std::fs::remove_dir_all(&room);
    }

    // Writes the script of a few rules to the file named by AUTUMN_SCRIPT_OUT, to try it in a browser.
    #[test]
    #[ignore]
    fn the_script_of_a_few_rules_is_written_out() {
        let Ok(out) = std::env::var("AUTUMN_SCRIPT_OUT") else { return };
        let filters = made("##.banner\n127.0.0.1##.box\n127.0.0.1##div[broken\n127.0.0.1#@#.keep\n##.keep\n##.bad[[\n");
        std::fs::write(out, filters.script()).unwrap();
    }
}
