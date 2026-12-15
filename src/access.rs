// Which browsers may open the page of the remote mode. There is no password: a browser that is
// new to the host shows a code, and the user of the host types that code where Natter runs. The
// browser then keeps a secret of its own in a cookie, and is not asked again.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::secure;

// How long a browser waits to be let in, how many may wait at once, and how many from one
// address.
const WAIT: Duration = Duration::from_secs(600);
const MOST_WAITING: usize = 20;
const MOST_OF_ONE: usize = 3;

struct Waiting {
    key: String,
    code: String,
    address: String,
    since: Instant,
}

#[derive(Default)]
struct Held {
    // The secrets of the browsers let in, each as its hash, so the file of them lets no one in.
    allowed: HashSet<String>,
    waiting: Vec<Waiting>,
}

pub struct Access {
    held: Mutex<Held>,
    file: PathBuf,
}

// What a browser that is not let in yet is told.
pub struct Asked {
    pub code: String,
    // The secret to keep, when the browser had none that was waiting.
    pub secret: Option<String>,
    // True the first time, when the user of the host is to be told of it.
    pub first: bool,
}

fn key_of(secret: &str) -> String {
    Sha256::digest(secret.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn random<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes)
}

impl Access {
    pub fn open(file: PathBuf) -> Access {
        let allowed = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Access { held: Mutex::new(Held { allowed, waiting: Vec::new() }), file }
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn keep(&self, held: &Held) {
        if let Ok(text) = serde_json::to_string(&held.allowed) {
            if let Err(problem) = secure::write_private(&self.file, text.as_bytes()) {
                eprintln!("autumn-natter: the browsers let in could not be written down: {problem}");
            }
        }
    }

    pub fn allows(&self, secret: Option<&str>) -> bool {
        secret.is_some_and(|secret| self.held().allowed.contains(&key_of(secret)))
    }

    // A browser that is not let in asks to be. Nothing when too many wait already.
    pub fn ask(&self, secret: Option<&str>, address: &str) -> Option<Asked> {
        let mut held = self.held();
        held.waiting.retain(|one| one.since.elapsed() < WAIT);
        if let Some(secret) = secret {
            let key = key_of(secret);
            if let Some(one) = held.waiting.iter().find(|one| one.key == key) {
                return Some(Asked { code: one.code.clone(), secret: None, first: false });
            }
        }
        // The oldest of an address that asks over and over, as a browser with no cookies does.
        if held.waiting.iter().filter(|one| one.address == address).count() >= MOST_OF_ONE {
            if let Some(at) = held.waiting.iter().position(|one| one.address == address) {
                held.waiting.remove(at);
            }
        }
        if held.waiting.len() >= MOST_WAITING {
            return None;
        }
        let secret: String = random::<32>()?.iter().map(|byte| format!("{byte:02x}")).collect();
        let code = format!("{:06}", u32::from_le_bytes(random::<4>()?) % 1_000_000);
        held.waiting.push(Waiting {
            key: key_of(&secret),
            code: code.clone(),
            address: address.to_string(),
            since: Instant::now(),
        });
        Some(Asked { code, secret: Some(secret), first: true })
    }

    // The code a browser that waits shows, for the page it shows to keep up with it.
    pub fn code_of(&self, secret: &str) -> Option<String> {
        let key = key_of(secret);
        self.held().waiting.iter().find(|one| one.key == key && one.since.elapsed() < WAIT).map(|one| one.code.clone())
    }

    // Let in the browser that shows the code the user typed. Its address when there is one.
    pub fn let_in(&self, typed: &str) -> Option<String> {
        let typed: String = typed.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
        let mut held = self.held();
        held.waiting.retain(|one| one.since.elapsed() < WAIT);
        let at = held.waiting.iter().position(|one| one.code == typed)?;
        let one = held.waiting.remove(at);
        held.allowed.insert(one.key);
        self.keep(&held);
        Some(one.address)
    }

    // Every browser is asked again.
    pub fn forget(&self) {
        let mut held = self.held();
        held.allowed.clear();
        held.waiting.clear();
        self.keep(&held);
    }
}

// The page a browser is shown until it is let in.
pub fn waiting_page(code: &str) -> String {
    let shown = format!("{} {}", &code[..3], &code[3..]);
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Autumn Natter</title><link rel="icon" href="/autumn-natter.svg">
<style>
body {{ margin: 0; min-height: 100vh; display: flex; align-items: center; justify-content: center;
  background: #1f1a17; color: #f3e9df; font: 15px/1.6 system-ui, sans-serif; }}
main {{ max-width: 30em; padding: 24px; text-align: center; }}
.code {{ margin: 18px 0; font: 600 40px/1.2 ui-monospace, monospace; letter-spacing: .12em; color: #ff8a3d; }}
.dim {{ color: #b9aa9d; font-size: 13px; }}
</style></head><body><main>
<h1>This browser is not let in yet</h1>
<p>On the computer that runs Autumn Natter, type this code where it was started and press Enter:</p>
<div class="code">{shown}</div>
<p class="dim">Before you do, check that the SHA-256 fingerprint of this page&rsquo;s certificate (behind the padlock or
the warning beside the address) is the one printed there. If it is not, something sits between you and the computer.</p>
</main><script>
setInterval(function () {{
  fetch('/api/access', {{ cache: 'no-store' }}).then(function (r) {{ return r.json(); }}).then(function (a) {{
    if (a.allowed || a.code !== '{code}') {{ location.reload(); }}
  }}, function () {{}});
}}, 1500);
</script></body></html>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_is_let_in_by_the_code_it_shows_and_stays_let_in() {
        let file = std::env::temp_dir().join(format!("autumn-access-{}.json", crate::store::new_id()));
        let access = Access::open(file.clone());
        assert!(!access.allows(None));
        let asked = access.ask(None, "10.0.0.2").unwrap();
        let secret = asked.secret.expect("a secret of its own");
        assert!(asked.first && !access.allows(Some(&secret)));
        let again = access.ask(Some(&secret), "10.0.0.2").unwrap();
        assert!(!again.first && again.secret.is_none());
        assert_eq!(again.code, asked.code);
        let wrong = if asked.code == "000000" { "000001" } else { "000000" };
        assert!(access.let_in(wrong).is_none());
        assert_eq!(access.let_in(&format!(" {} {}\n", &asked.code[..3], &asked.code[3..])).as_deref(), Some("10.0.0.2"));
        assert!(access.allows(Some(&secret)));
        // Read again by a later run, from a file that holds no secret.
        assert!(!std::fs::read_to_string(&file).unwrap().contains(&secret));
        let later = Access::open(file.clone());
        assert!(later.allows(Some(&secret)));
        later.forget();
        assert!(!later.allows(Some(&secret)));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn one_address_cannot_fill_the_places_that_wait() {
        let access = Access::open(std::env::temp_dir().join("autumn-access-none.json"));
        for _ in 0..50 {
            assert!(access.ask(None, "10.0.0.3").is_some());
        }
        assert!(access.held().waiting.len() <= MOST_OF_ONE);
        assert!(access.ask(None, "10.0.0.4").is_some());
    }
}
