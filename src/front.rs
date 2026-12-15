// The door of the remote mode. It listens on the network, speaks TLS with the caller, and hands
// what was said, decrypted, to the web server of this program, which listens on this computer
// only. A connection to that server that did not come through here is not known, and is turned
// away: see `Front::caller`.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rustls::{ServerConfig, ServerConnection};

use crate::link;

// How long a caller has to finish the handshake, and how long a write to it may stand still.
const HANDSHAKE_WAIT: Duration = Duration::from_secs(15);
const WRITE_WAIT: Duration = Duration::from_secs(600);
// The most callers answered at once.
const MOST: usize = 256;

type Callers = Arc<Mutex<HashMap<SocketAddr, SocketAddr>>>;

pub struct Front {
    // Who is behind each connection this door holds open to the web server.
    callers: Callers,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Front {
    // Answer the callers of `listener` for the web server at `inner`, for as long as the program
    // runs.
    pub fn start(listener: TcpListener, config: Arc<ServerConfig>, inner: SocketAddr) -> Front {
        let callers: Callers = Arc::default();
        let shared = callers.clone();
        std::thread::spawn(move || {
            let open = Arc::new(AtomicUsize::new(0));
            for caller in listener.incoming() {
                let Ok(caller) = caller else {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                };
                if open.load(Ordering::Relaxed) >= MOST {
                    continue;
                }
                open.fetch_add(1, Ordering::Relaxed);
                let (config, callers, open) = (config.clone(), shared.clone(), open.clone());
                std::thread::spawn(move || {
                    // A caller that breaks off is no fault of the program.
                    let _ = answer(caller, config, inner, &callers);
                    open.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        Front { callers }
    }

    // Who a request of the web server came from. Nothing for one that did not come through here.
    pub fn caller(&self, from: Option<&SocketAddr>) -> Option<SocketAddr> {
        held(&self.callers).get(from?).copied()
    }
}

fn answer(mut caller: TcpStream, config: Arc<ServerConfig>, inner: SocketAddr, callers: &Callers) -> io::Result<()> {
    let peer = caller.peer_addr()?;
    // Only a computer of the local network gets as far as the handshake.
    if !link::lan_only(Some(peer)) {
        return Ok(());
    }
    caller.set_read_timeout(Some(HANDSHAKE_WAIT))?;
    caller.set_write_timeout(Some(WRITE_WAIT))?;
    let mut first = [0u8; 1];
    if caller.peek(&mut first)? == 0 {
        return Ok(());
    }
    // A handshake of TLS starts with this byte. Anything else spoke without encryption.
    if first[0] != 0x16 {
        return send_to_https(caller);
    }
    let mut session = ServerConnection::new(config).map_err(io::Error::other)?;
    while session.is_handshaking() {
        session.complete_io(&mut caller)?;
    }
    caller.set_read_timeout(None)?;
    let server = TcpStream::connect(inner)?;
    let known_as = server.local_addr()?;
    // Set down before a byte is handed on, so the server knows the caller when it reads them.
    held(callers).insert(known_as, peer);
    let done = carry(session, &caller, &server);
    // Taken out while the socket still holds its number, so no later one is taken out for it.
    held(callers).remove(&known_as);
    done
}

// A caller that spoke plain HTTP is told where the same page is encrypted. Nothing else of what
// it said is read or answered.
fn send_to_https(mut caller: TcpStream) -> io::Result<()> {
    let mut said = Vec::new();
    let mut piece = [0u8; 1024];
    while said.len() < 8192 && !said.windows(4).any(|end| end == b"\r\n\r\n") {
        let read = caller.read(&mut piece)?;
        if read == 0 {
            break;
        }
        said.extend_from_slice(&piece[..read]);
    }
    let text = String::from_utf8_lossy(&said);
    let path = text
        .split_whitespace()
        .nth(1)
        .filter(|path| path.starts_with('/') && path.chars().all(|c| c.is_ascii_graphic()))
        .unwrap_or("/");
    let host = text
        .lines()
        .find_map(|line| line.split_once(':').filter(|(name, _)| name.eq_ignore_ascii_case("host")))
        .map(|(_, host)| host.trim())
        .filter(|host| !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c)));
    let answer = match host {
        Some(host) => format!("HTTP/1.1 308 Permanent Redirect\r\nlocation: https://{host}{path}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"),
        None => String::from("HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"),
    };
    caller.write_all(answer.as_bytes())
}

// Send on what the session has to say. `order` keeps the records in the order they were made.
fn send(session: &Mutex<ServerConnection>, order: &Mutex<()>, mut to: &TcpStream) -> io::Result<()> {
    let _turn = held(order);
    let mut out = Vec::new();
    {
        let mut session = held(session);
        while session.wants_write() {
            session.write_tls(&mut out)?;
        }
    }
    to.write_all(&out)
}

// Hand on what the caller said that has been decrypted so far. False once it has said goodbye.
fn pass_on(session: &Mutex<ServerConnection>, mut to: &TcpStream) -> io::Result<bool> {
    let mut plain = [0u8; 16 * 1024];
    loop {
        let read = held(session).reader().read(&mut plain);
        match read {
            Ok(0) => return Ok(false),
            Ok(read) => to.write_all(&plain[..read])?,
            Err(problem) if problem.kind() == io::ErrorKind::WouldBlock => return Ok(true),
            Err(problem) => return Err(problem),
        }
    }
}

// Carry both directions until either end is finished.
fn carry(session: ServerConnection, caller: &TcpStream, server: &TcpStream) -> io::Result<()> {
    let session = Mutex::new(session);
    let order = Mutex::new(());
    std::thread::scope(|scope| {
        // The answers of the server, encrypted to the caller as soon as each piece arrives.
        scope.spawn(|| {
            let mut from = server;
            let mut piece = [0u8; 16 * 1024];
            loop {
                let read = match from.read(&mut piece) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => read,
                };
                if held(&session).writer().write_all(&piece[..read]).is_err() || send(&session, &order, caller).is_err() {
                    break;
                }
            }
            held(&session).send_close_notify();
            let _ = send(&session, &order, caller);
            let _ = caller.shutdown(Shutdown::Both);
            let _ = server.shutdown(Shutdown::Both);
        });
        let hear = || -> io::Result<()> {
            let mut from = caller;
            let mut piece = [0u8; 16 * 1024];
            loop {
                // What came with the last records of the handshake is waiting already.
                if !pass_on(&session, server)? {
                    return Ok(());
                }
                send(&session, &order, caller)?;
                let read = from.read(&mut piece)?;
                if read == 0 {
                    return Ok(());
                }
                let mut rest = &piece[..read];
                while !rest.is_empty() {
                    {
                        let mut session = held(&session);
                        session.read_tls(&mut rest)?;
                        session.process_new_packets().map_err(io::Error::other)?;
                    }
                    if !pass_on(&session, server)? {
                        return Ok(());
                    }
                }
            }
        };
        let heard = hear();
        // The caller is gone or has said all: the server is hung up on, which also stops an
        // answer it was still writing.
        let _ = server.shutdown(Shutdown::Both);
        heard
    })
}
