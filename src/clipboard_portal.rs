//! The clipboard of a desktop that only the portal opens (GNOME). For text that no key of the user's
//! keyboard gives: it goes in by one paste, and what was in the clipboard comes back afterwards.

use ashpd::desktop::clipboard::Clipboard;
use ashpd::desktop::remote_desktop::RemoteDesktop;
use ashpd::desktop::Session;
use futures::channel::oneshot;
use futures::{executor::block_on, future, StreamExt};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Under these names programs ask for a text.
const TEXT: [&str; 4] = ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING"];
/// More than this of what was there is not kept.
const MOST: u64 = 32 << 20;

type Offers = Vec<(String, Vec<u8>)>;

#[derive(Default)]
struct Held {
    /// What this program gives to those who paste.
    offers: Offers,
    /// How often that was fetched, and when last.
    fetched: (u32, Option<Instant>),
    /// The names of what another program has put in; None: it is ours, or nothing is known.
    others: Option<Vec<String>>,
    ended: bool,
}

#[derive(Default)]
struct Shared {
    held: Mutex<Held>,
    news: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct Clip {
    portal: Clipboard<'static>,
    shared: Arc<Shared>,
    /// The user or the desktop has said no; that shows only when it is tried.
    refused: AtomicBool,
    /// Gone with it: then nothing is handed out any more.
    _open: oneshot::Sender<()>,
}

impl Clip {
    /// Before the desktop asks the user, so that its question speaks of the clipboard as well.
    pub async fn ask(session: &Session<'_, RemoteDesktop<'_>>) -> Option<Clip> {
        let portal = Clipboard::new().await.ok()?;
        portal.request(session).await.ok()?;
        let (open, closed) = oneshot::channel();
        let clip = Clip { portal, shared: Arc::default(), refused: AtomicBool::new(false), _open: open };
        let shared = clip.shared.clone();
        std::thread::Builder::new().name("clipboard".into()).spawn(move || block_on(serve(&shared, closed))).ok()?;
        Some(clip)
    }

    pub fn lent(&self) -> bool {
        !self.refused.load(Ordering::Relaxed)
    }

    fn offer(&self, session: &Session<'_, RemoteDesktop<'_>>, offers: Offers) -> Result<(), ashpd::Error> {
        let names: Vec<String> = offers.iter().map(|(name, _)| name.clone()).collect();
        self.shared.lock().offers = offers;
        block_on(self.portal.set_selection(session, &names.iter().map(String::as_str).collect::<Vec<_>>()))
    }

    /// Put this text in. Gives what was there.
    pub fn put(&self, session: &Session<'_, RemoteDesktop<'_>>, text: &str) -> Result<Offers, ashpd::Error> {
        let others = self.shared.lock().others.clone();
        let before = match others {
            None => self.shared.lock().offers.clone(),
            Some(names) => {
                let wanted = names.iter().filter(|name| name.contains('/') || TEXT.contains(&name.as_str())).take(12);
                wanted.filter_map(|name| Some((name.clone(), fetch(block_on(self.portal.selection_read(session, name)).ok()?.into())?))).collect()
            }
        };
        {
            let mut held = self.shared.lock();
            held.fetched = (0, None);
            held.others = None;
        }
        self.offer(session, TEXT.iter().map(|name| (name.to_string(), text.as_bytes().to_vec())).collect()).inspect_err(|_| self.refused.store(true, Ordering::Relaxed))?;
        Ok(before)
    }

    /// Wait until a program has taken it, and give back what was there.
    pub fn taken(&self, session: &Session<'_, RemoteDesktop<'_>>, before: Offers) -> Result<bool, ashpd::Error> {
        let until = Instant::now() + Duration::from_secs(2);
        let mut held = self.shared.lock();
        loop {
            // Some ask a second time under another name.
            let quiet = held.fetched.1.map(|last| Duration::from_millis(250).saturating_sub(last.elapsed()));
            let left = until.saturating_duration_since(Instant::now());
            if quiet == Some(Duration::ZERO) || left.is_zero() || held.ended {
                break;
            }
            held = self.shared.news.wait_timeout(held, quiet.unwrap_or(left).min(left)).unwrap_or_else(|e| e.into_inner()).0;
        }
        let taken = held.fetched.0 > 0;
        // The user has copied something meanwhile: that stays.
        let theirs = held.others.is_some();
        drop(held);
        if !theirs {
            self.offer(session, before)?;
        }
        Ok(taken)
    }
}

/// What another program gives, within a second.
fn fetch(from: std::os::fd::OwnedFd) -> Option<Vec<u8>> {
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let whole = std::fs::File::from(from).take(MOST + 1).read_to_end(&mut all).is_ok() && all.len() as u64 <= MOST;
        let _ = done.send(whole.then_some(all));
    });
    wait.recv_timeout(Duration::from_secs(1)).ok().flatten()
}

enum News<'a> {
    Changed(ashpd::desktop::clipboard::SelectionOwnerChanged),
    Wanted(Session<'a, RemoteDesktop<'a>>, String, u32),
}

/// Hands out what is offered for as long as the screens are shared: also what came back is pasted
/// from here.
async fn serve(shared: &Shared, closed: oneshot::Receiver<()>) {
    let work = async {
        let portal = Clipboard::new().await?;
        let changed = portal.receive_selection_owner_changed().await?.map(|(_, change)| News::Changed(change));
        let wanted = portal.receive_selection_transfer().await?.map(|(session, name, number)| News::Wanted(session, name, number));
        let mut news = futures::stream::select(Box::pin(changed), Box::pin(wanted));
        while let Some(one) = news.next().await {
            match one {
                News::Changed(change) => {
                    shared.lock().others = (change.session_is_owner() != Some(true)).then(|| change.mime_types());
                }
                News::Wanted(session, name, number) => {
                    let found = shared.lock().offers.iter().find(|(offered, _)| *offered == name).map(|(_, bytes)| bytes.clone());
                    let mut given = false;
                    if let (Some(bytes), Ok(to)) = (found, portal.selection_write(&session, number).await) {
                        let to: std::os::fd::OwnedFd = to.into();
                        given = std::fs::File::from(to).write_all(&bytes).is_ok();
                    }
                    let _ = portal.selection_write_done(&session, number, given).await;
                    if given {
                        let mut held = shared.lock();
                        held.fetched = (held.fetched.0 + 1, Some(Instant::now()));
                    }
                }
            }
            shared.news.notify_all();
        }
        Ok::<(), ashpd::Error>(())
    };
    let _ = future::select(Box::pin(work), closed).await;
    shared.lock().ended = true;
    shared.news.notify_all();
}
