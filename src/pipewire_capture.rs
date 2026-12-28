//! Portal ScreenCast frames read from PipeWire. A port of Unsloth Studio's
//! `computer_use/backends/_pipewire.py`: the library is opened at run time, so the program needs no
//! PipeWire development files to build, and the stream is read in a helper process, so a fault in
//! it cannot take the program down. The helper copies a stream's newest buffer only when asked, so
//! an unchanged screen sends no new buffers.
//!
//! SPDX-License-Identifier: AGPL-3.0-only
//! Copyright 2026-present the Unsloth AI Inc. team, for the parts that come from Unsloth Studio. Ported to
//! Rust and changed for this program since November 2026.

use image::RgbaImage;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::io::{BufRead, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

const LIBRARY: &str = "libpipewire-0.3.so.0";
/// What the helper is started with, ahead of the descriptor, nodes and sizes.
pub const HELPER_FLAG: &str = "--pipewire-helper";

// spa/utils/type.h, spa/param/param.h, spa/param/format.h, spa/param/video/raw.h,
// spa/param/buffers.h, spa/buffer/buffer.h, spa/pod/pod.h
const POD_INT: u32 = 4;
const POD_ID: u32 = 3;
const POD_RECTANGLE: u32 = 10;
const POD_FRACTION: u32 = 11;
const POD_OBJECT: u32 = 15;
const POD_CHOICE: u32 = 19;
const CHOICE_RANGE: u32 = 1;
const CHOICE_ENUM: u32 = 3;
const CHOICE_FLAGS: u32 = 4;
const OBJECT_FORMAT: u32 = 0x40003;
const OBJECT_BUFFERS: u32 = 0x40004;
const PARAM_ENUM_FORMAT: u32 = 3;
const PARAM_FORMAT: u32 = 4;
const PARAM_BUFFERS: u32 = 5;
const FORMAT_MEDIA_TYPE: u32 = 1;
const FORMAT_MEDIA_SUBTYPE: u32 = 2;
const FORMAT_VIDEO_FORMAT: u32 = 0x20001;
const FORMAT_VIDEO_MODIFIER: u32 = 0x20002;
const FORMAT_VIDEO_SIZE: u32 = 0x20003;
const FORMAT_VIDEO_FRAMERATE: u32 = 0x20004;
const MEDIA_VIDEO: u32 = 2;
const SUBTYPE_RAW: u32 = 1;
const BUFFERS_BUFFERS: u32 = 1;
const BUFFERS_BLOCKS: u32 = 2;
const BUFFERS_SIZE: u32 = 3;
const BUFFERS_STRIDE: u32 = 4;
const BUFFERS_DATA_TYPE: u32 = 6;
const DATA_MEM_PTR: u32 = 1;
const DATA_MEM_FD: u32 = 2;
const STREAM_AUTOCONNECT: u32 = 1 << 0;
const STREAM_MAP_BUFFERS: u32 = 1 << 2;
const DIRECTION_INPUT: c_int = 0;
const STATE_ERROR: c_int = -1;
const STATE_UNCONNECTED: c_int = 0;
const EVENTS_VERSION: u32 = 2;

/// SPA video format -> bytes per pixel, and where red, green and blue lie in a pixel. Alpha is
/// dropped: screens are opaque.
fn pixel_layout(format: u32) -> Option<(usize, [usize; 3])> {
    Some(match format {
        8 => (4, [2, 1, 0]),  // BGRx, what mutter and KWin offer first
        7 => (4, [0, 1, 2]),  // RGBx
        12 => (4, [2, 1, 0]), // BGRA
        11 => (4, [0, 1, 2]), // RGBA
        9 => (4, [1, 2, 3]),  // xRGB
        10 => (4, [3, 2, 1]), // xBGR
        15 => (3, [0, 1, 2]), // RGB
        16 => (3, [2, 1, 0]), // BGR
        _ => return None,
    })
}
const FORMATS: [u32; 8] = [8, 7, 12, 11, 9, 10, 15, 16];

/// Whether the PipeWire library can be opened.
pub fn available() -> Result<(), String> {
    let name = CString::new(LIBRARY).expect("a name without a nul");
    let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW) };
    if handle.is_null() {
        return Err(String::from(
            "The PipeWire library is missing, which screen capture on Wayland needs. Install pipewire (libpipewire-0.3-0 on Debian and Ubuntu), then restart the program.",
        ));
    }
    unsafe { libc::dlclose(handle) };
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The pods the stream is offered and asked for

fn pod(kind: u32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + body.len() + 7);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(body);
    out.resize(out.len() + (8 - body.len() % 8) % 8, 0);
    out
}

fn choice(kind: u32, child: u32, size: u32, values: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    for word in [kind, 0, size, child] {
        body.extend_from_slice(&word.to_le_bytes());
    }
    body.extend_from_slice(values);
    pod(POD_CHOICE, &body)
}

fn object(kind: u32, param: u32, props: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&kind.to_le_bytes());
    body.extend_from_slice(&param.to_le_bytes());
    for (key, value) in props {
        body.extend_from_slice(&key.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(value);
    }
    pod(POD_OBJECT, &body)
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn enum_format(width: u32, height: u32) -> Vec<u8> {
    let mut formats = vec![FORMATS[0]];
    formats.extend_from_slice(&FORMATS);
    object(
        OBJECT_FORMAT,
        PARAM_ENUM_FORMAT,
        &[
            (FORMAT_MEDIA_TYPE, pod(POD_ID, &words(&[MEDIA_VIDEO]))),
            (FORMAT_MEDIA_SUBTYPE, pod(POD_ID, &words(&[SUBTYPE_RAW]))),
            (FORMAT_VIDEO_FORMAT, choice(CHOICE_ENUM, POD_ID, 4, &words(&formats))),
            (
                FORMAT_VIDEO_SIZE,
                choice(CHOICE_RANGE, POD_RECTANGLE, 8, &words(&[width, height, 1, 1, 16384, 16384])),
            ),
            (
                FORMAT_VIDEO_FRAMERATE,
                choice(CHOICE_RANGE, POD_FRACTION, 8, &words(&[30, 1, 0, 1, 1000, 1])),
            ),
        ],
    )
}

/// What buffers the stream asks for. With the size of a row and of a frame, those are asked for as
/// well, which a producer that sizes its own buffers (GStreamer's) needs; without them the offer
/// is Unsloth's own.
fn buffers(frame: Option<(i32, i32)>) -> Vec<u8> {
    let ints: Vec<u8> = [8i32, 2, 32].iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut props = vec![
        (BUFFERS_BUFFERS, choice(CHOICE_RANGE, POD_INT, 4, &ints)),
        (BUFFERS_BLOCKS, pod(POD_INT, &1i32.to_le_bytes())),
    ];
    if let Some((stride, size)) = frame {
        let range = |value: i32| -> Vec<u8> {
            let bounds: Vec<u8> = [value, value, i32::MAX].iter().flat_map(|v| v.to_le_bytes()).collect();
            choice(CHOICE_RANGE, POD_INT, 4, &bounds)
        };
        props.push((BUFFERS_SIZE, range(size)));
        props.push((BUFFERS_STRIDE, range(stride)));
    }
    props.push((
        BUFFERS_DATA_TYPE,
        choice(CHOICE_FLAGS, POD_INT, 4, &((1i32 << DATA_MEM_PTR) | (1i32 << DATA_MEM_FD)).to_le_bytes()),
    ));
    object(OBJECT_BUFFERS, PARAM_BUFFERS, &props)
}

/// Property key -> (pod type, value body) of a Format object; a Choice gives its first value.
fn parse_format(raw: &[u8]) -> std::collections::HashMap<u32, (u32, Vec<u8>)> {
    let mut found = std::collections::HashMap::new();
    let word = |at: usize| raw.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (Some(size), Some(kind)) = (word(0), word(4)) else { return found };
    if kind != POD_OBJECT {
        return found;
    }
    let (mut at, end) = (16usize, 8 + size as usize);
    while at + 16 <= end && at + 16 <= raw.len() {
        let (Some(key), Some(length), Some(mut kind)) = (word(at), word(at + 8), word(at + 12)) else { break };
        let length = length as usize;
        let mut body = raw.get(at + 16..(at + 16 + length).min(raw.len())).unwrap_or(&[]).to_vec();
        if kind == POD_CHOICE && body.len() >= 16 {
            let child_size = u32::from_le_bytes([body[8], body[9], body[10], body[11]]) as usize;
            kind = u32::from_le_bytes([body[12], body[13], body[14], body[15]]);
            body = body[16..(16 + child_size).min(body.len())].to_vec();
        }
        found.insert(key, (kind, body));
        at += 16 + length + (8 - length % 8) % 8;
    }
    found
}

// ---------------------------------------------------------------------------------------------
// The library, as the helper uses it

#[repr(C)]
struct SpaChunk {
    offset: u32,
    size: u32,
    stride: i32,
    flags: i32,
}

#[repr(C)]
struct SpaData {
    kind: u32,
    flags: u32,
    fd: i64,
    mapoffset: u32,
    maxsize: u32,
    data: *mut c_void,
    chunk: *mut SpaChunk,
}

#[repr(C)]
struct SpaBuffer {
    n_metas: u32,
    n_datas: u32,
    metas: *mut c_void,
    datas: *mut SpaData,
}

#[repr(C)]
struct PwBuffer {
    buffer: *mut SpaBuffer,
    user_data: *mut c_void,
}

type StateChanged = unsafe extern "C" fn(*mut c_void, c_int, c_int, *const c_char);
type ParamChanged = unsafe extern "C" fn(*mut c_void, u32, *const c_void);
type Process = unsafe extern "C" fn(*mut c_void);
type BufferEvent = unsafe extern "C" fn(*mut c_void, *mut c_void);

/// src/pipewire/stream.h, struct pw_stream_events (PW_VERSION_STREAM_EVENTS 2).
#[repr(C)]
struct Events {
    version: u32,
    destroy: *const c_void,
    state_changed: Option<StateChanged>,
    control_info: *const c_void,
    io_changed: *const c_void,
    param_changed: Option<ParamChanged>,
    add_buffer: *const c_void,
    remove_buffer: Option<BufferEvent>,
    process: Option<Process>,
    drained: *const c_void,
    command: *const c_void,
    trigger_done: *const c_void,
}

struct Library {
    init: unsafe extern "C" fn(*mut c_int, *mut *mut *mut c_char),
    thread_loop_new: unsafe extern "C" fn(*const c_char, *const c_void) -> *mut c_void,
    thread_loop_get_loop: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    thread_loop_start: unsafe extern "C" fn(*mut c_void) -> c_int,
    thread_loop_lock: unsafe extern "C" fn(*mut c_void),
    thread_loop_unlock: unsafe extern "C" fn(*mut c_void),
    context_new: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void,
    context_connect_fd: unsafe extern "C" fn(*mut c_void, c_int, *mut c_void, usize) -> *mut c_void,
    properties_new_string: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    stream_new: unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void) -> *mut c_void,
    stream_add_listener: unsafe extern "C" fn(*mut c_void, *mut c_void, *const Events, *mut c_void),
    stream_connect: unsafe extern "C" fn(*mut c_void, c_int, u32, u32, *mut *const c_void, u32) -> c_int,
    stream_update_params: unsafe extern "C" fn(*mut c_void, *mut *const c_void, u32) -> c_int,
    stream_dequeue_buffer: unsafe extern "C" fn(*mut c_void) -> *mut PwBuffer,
    stream_queue_buffer: unsafe extern "C" fn(*mut c_void, *mut PwBuffer) -> c_int,
}

impl Library {
    fn open() -> Result<Library, String> {
        let name = CString::new(LIBRARY).expect("a name without a nul");
        let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW) };
        if handle.is_null() {
            return Err(String::from("the PipeWire library could not be opened"));
        }
        macro_rules! symbol {
            ($name:expr) => {{
                let name = CString::new($name).expect("a name without a nul");
                let found = unsafe { libc::dlsym(handle, name.as_ptr()) };
                if found.is_null() {
                    return Err(format!("the PipeWire library has no {}", $name));
                }
                unsafe { std::mem::transmute(found) }
            }};
        }
        Ok(Library {
            init: symbol!("pw_init"),
            thread_loop_new: symbol!("pw_thread_loop_new"),
            thread_loop_get_loop: symbol!("pw_thread_loop_get_loop"),
            thread_loop_start: symbol!("pw_thread_loop_start"),
            thread_loop_lock: symbol!("pw_thread_loop_lock"),
            thread_loop_unlock: symbol!("pw_thread_loop_unlock"),
            context_new: symbol!("pw_context_new"),
            context_connect_fd: symbol!("pw_context_connect_fd"),
            properties_new_string: symbol!("pw_properties_new_string"),
            stream_new: symbol!("pw_stream_new"),
            stream_add_listener: symbol!("pw_stream_add_listener"),
            stream_connect: symbol!("pw_stream_connect"),
            stream_update_params: symbol!("pw_stream_update_params"),
            stream_dequeue_buffer: symbol!("pw_stream_dequeue_buffer"),
            stream_queue_buffer: symbol!("pw_stream_queue_buffer"),
        })
    }
}

#[derive(Default)]
struct Inner {
    held: usize,
    format: u32,
    width: u32,
    height: u32,
    error: String,
    ready: bool,
}

struct Stream {
    handle: *mut c_void,
    inner: Mutex<Inner>,
    arrived: Condvar,
    library: *const Library,
}

unsafe fn stream_of<'a>(data: *mut c_void) -> &'a Stream {
    &*(data as *const Stream)
}

unsafe extern "C" fn state_changed(data: *mut c_void, _old: c_int, state: c_int, error: *const c_char) {
    let stream = stream_of(data);
    if state == STATE_ERROR || state == STATE_UNCONNECTED {
        let text = if error.is_null() { String::new() } else { CStr::from_ptr(error).to_string_lossy().into_owned() };
        if let Ok(mut inner) = stream.inner.lock() {
            inner.error = if text.is_empty() { String::from("the stream ended") } else { text };
            inner.ready = true;
        }
        stream.arrived.notify_all();
    }
}

unsafe extern "C" fn param_changed(data: *mut c_void, id: u32, param: *const c_void) {
    let stream = stream_of(data);
    if id != PARAM_FORMAT || param.is_null() {
        return;
    }
    let size = u32::from_le_bytes(*(param as *const [u8; 4])) as usize;
    let raw = std::slice::from_raw_parts(param as *const u8, 8 + size);
    let props = parse_format(raw);
    let mut inner = match stream.inner.lock() {
        Ok(inner) => inner,
        Err(_) => return,
    };
    inner.format = match props.get(&FORMAT_VIDEO_FORMAT) {
        Some((POD_ID, body)) if body.len() >= 4 => u32::from_le_bytes([body[0], body[1], body[2], body[3]]),
        _ => 0,
    };
    if let Some((POD_RECTANGLE, body)) = props.get(&FORMAT_VIDEO_SIZE) {
        if body.len() >= 8 {
            inner.width = u32::from_le_bytes([body[0], body[1], body[2], body[3]]);
            inner.height = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
        }
    }
    if props.contains_key(&FORMAT_VIDEO_MODIFIER) || pixel_layout(inner.format).is_none() {
        inner.error = String::from("the compositor offered no frame format this reader takes");
        inner.ready = true;
        stream.arrived.notify_all();
        return;
    }
    drop(inner);
    let offer = buffers(None);
    let mut params: [*const c_void; 1] = [offer.as_ptr().cast()];
    ((*stream.library).stream_update_params)(stream.handle, params.as_mut_ptr(), 1);
}

unsafe extern "C" fn remove_buffer(data: *mut c_void, buffer: *mut c_void) {
    let stream = stream_of(data);
    if let Ok(mut inner) = stream.inner.lock() {
        if inner.held == buffer as usize {
            inner.held = 0;
        }
    }
}

unsafe extern "C" fn process(data: *mut c_void) {
    let stream = stream_of(data);
    let library = &*stream.library;
    let mut newest: *mut PwBuffer = std::ptr::null_mut();
    loop {
        let buffer = (library.stream_dequeue_buffer)(stream.handle);
        if buffer.is_null() {
            break;
        }
        if !newest.is_null() {
            (library.stream_queue_buffer)(stream.handle, newest);
        }
        newest = buffer;
    }
    if newest.is_null() {
        return;
    }
    let spa = &*(*newest).buffer;
    let usable = spa.n_datas > 0 && {
        let first = &*spa.datas;
        !first.chunk.is_null() && !first.data.is_null() && (*first.chunk).size != 0
    };
    if !usable {
        (library.stream_queue_buffer)(stream.handle, newest);
        return;
    }
    if let Ok(mut inner) = stream.inner.lock() {
        if inner.held != 0 {
            (library.stream_queue_buffer)(stream.handle, inner.held as *mut PwBuffer);
        }
        inner.held = newest as usize;
        inner.ready = true;
    }
    stream.arrived.notify_all();
}

/// The helper: serves `grab <node> <seconds>` lines on standard input with frames on standard
/// output, for the streams of the descriptor it was given. It does not return.
pub fn serve(fd: c_int, nodes: Vec<u32>, sizes: std::collections::HashMap<u32, (u32, u32)>) -> ! {
    match serve_inner(fd, nodes, sizes) {
        Ok(()) => std::process::exit(0),
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(2)
        }
    }
}

fn serve_inner(fd: c_int, nodes: Vec<u32>, sizes: std::collections::HashMap<u32, (u32, u32)>) -> Result<(), String> {
    let library = Box::leak(Box::new(Library::open()?));
    unsafe {
        (library.init)(std::ptr::null_mut(), std::ptr::null_mut());
        let name = CString::new("autumn-natter-capture").expect("a name without a nul");
        let thread_loop = (library.thread_loop_new)(name.as_ptr(), std::ptr::null());
        if thread_loop.is_null() {
            return Err(String::from("PipeWire could not start"));
        }
        let context = (library.context_new)((library.thread_loop_get_loop)(thread_loop), std::ptr::null_mut(), 0);
        if context.is_null() || (library.thread_loop_start)(thread_loop) < 0 {
            return Err(String::from("PipeWire could not start"));
        }
        let events = Box::leak(Box::new(Events {
            version: EVENTS_VERSION,
            destroy: std::ptr::null(),
            state_changed: Some(state_changed),
            control_info: std::ptr::null(),
            io_changed: std::ptr::null(),
            param_changed: Some(param_changed),
            add_buffer: std::ptr::null(),
            remove_buffer: Some(remove_buffer),
            process: Some(process),
            drained: std::ptr::null(),
            command: std::ptr::null(),
            trigger_done: std::ptr::null(),
        }));
        let mut streams: Vec<(u32, &'static Stream)> = Vec::new();
        let mut offers: Vec<Vec<u8>> = Vec::new();
        (library.thread_loop_lock)(thread_loop);
        let core = (library.context_connect_fd)(context, fd, std::ptr::null_mut(), 0);
        if core.is_null() {
            (library.thread_loop_unlock)(thread_loop);
            return Err(String::from("PipeWire refused the screen sharing connection"));
        }
        for node in &nodes {
            let properties = CString::new("media.type=Video media.category=Capture media.role=Screen").expect("no nul");
            let label = CString::new("Autumn Natter computer use").expect("no nul");
            let handle = (library.stream_new)(core, label.as_ptr(), (library.properties_new_string)(properties.as_ptr()));
            let stream: &'static Stream = Box::leak(Box::new(Stream {
                handle,
                inner: Mutex::new(Inner::default()),
                arrived: Condvar::new(),
                library: library as *const Library,
            }));
            streams.push((*node, stream));
            if handle.is_null() {
                if let Ok(mut inner) = stream.inner.lock() {
                    inner.error = String::from("the stream could not be created");
                }
                continue;
            }
            // spa_hook is 6 pointers (spa/utils/hook.h); a zeroed, larger block is safe.
            let hook = Box::leak(Box::new([0usize; 16]));
            (library.stream_add_listener)(handle, hook.as_mut_ptr().cast(), events, (stream as *const Stream).cast_mut().cast());
            // KWin follows the offer's default size, so default to the portal's stream size.
            let (width, height) = sizes.get(node).copied().unwrap_or((1920, 1080));
            offers.push(enum_format(width, height));
            let offer = offers.last().expect("an offer").as_ptr();
            let mut params: [*const c_void; 1] = [offer.cast()];
            let result = (library.stream_connect)(handle, DIRECTION_INPUT, *node, STREAM_AUTOCONNECT | STREAM_MAP_BUFFERS, params.as_mut_ptr(), 1);
            if result < 0 {
                if let Ok(mut inner) = stream.inner.lock() {
                    inner.error = format!("the stream could not connect ({result})");
                }
            }
        }
        (library.thread_loop_unlock)(thread_loop);

        let stdin = std::io::stdin();
        let mut out = std::io::stdout().lock();
        for line in stdin.lock().lines() {
            let line = line.map_err(|e| e.to_string())?;
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() != 3 || parts[0] != "grab" {
                continue;
            }
            let node: u32 = parts[1].parse().unwrap_or(0);
            let seconds: f64 = parts[2].parse().unwrap_or(3.0);
            let Some((_, stream)) = streams.iter().find(|(one, _)| *one == node) else {
                out.write_all(b"err that screen is not being shared\n").map_err(|e| e.to_string())?;
                out.flush().map_err(|e| e.to_string())?;
                continue;
            };
            {
                let guard = stream.inner.lock().map_err(|_| String::from("busy"))?;
                let _ = stream
                    .arrived
                    .wait_timeout_while(guard, Duration::from_secs_f64(seconds.clamp(0.0, 30.0)), |inner| !inner.ready)
                    .map_err(|_| String::from("busy"))?;
            }
            let mut frame: Option<(u32, u32, i32, u32, Vec<u8>)> = None;
            let mut why = String::new();
            (library.thread_loop_lock)(thread_loop);
            if let Ok(inner) = stream.inner.lock() {
                if inner.held != 0 {
                    let buffer = &*(inner.held as *const PwBuffer);
                    let spa = &*buffer.buffer;
                    let data = &*spa.datas;
                    let chunk = &*data.chunk;
                    let offset = chunk.offset as usize % (data.maxsize.max(1) as usize);
                    let length = (chunk.size as usize).min(data.maxsize as usize - offset);
                    let bpp = pixel_layout(inner.format).map_or(4, |(bpp, _)| bpp);
                    let stride = if chunk.stride != 0 { chunk.stride } else { (inner.width as usize * bpp) as i32 };
                    let pixels = std::slice::from_raw_parts((data.data as *const u8).add(offset), length).to_vec();
                    frame = Some((inner.width, inner.height, stride, inner.format, pixels));
                } else {
                    why = inner.error.clone();
                }
            }
            (library.thread_loop_unlock)(thread_loop);
            match frame {
                None => {
                    let reason = if why.is_empty() { String::from("no frame arrived from the compositor in time") } else { why };
                    out.write_all(format!("err {}\n", reason.replace('\n', " ")).as_bytes()).map_err(|e| e.to_string())?;
                }
                Some((width, height, stride, format, pixels)) => {
                    out.write_all(format!("ok {width} {height} {stride} {format} {}\n", pixels.len()).as_bytes()).map_err(|e| e.to_string())?;
                    out.write_all(&pixels).map_err(|e| e.to_string())?;
                }
            }
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The helper's own command line: the descriptor, the nodes and their sizes.
pub fn helper_main(arguments: &[String]) -> ! {
    let after = |name: &str| arguments.iter().position(|a| a == name).and_then(|at| arguments.get(at + 1));
    let fd: c_int = after("--fd").and_then(|v| v.parse().ok()).unwrap_or(-1);
    let nodes: Vec<u32> = after("--nodes").map(|v| v.split(',').filter_map(|n| n.parse().ok()).collect()).unwrap_or_default();
    let mut sizes = std::collections::HashMap::new();
    if let Some(list) = after("--sizes") {
        for item in list.split(',').filter(|i| !i.is_empty()) {
            if let Some((node, size)) = item.split_once(':') {
                if let (Ok(node), Some((w, h))) = (node.parse::<u32>(), size.split_once('x')) {
                    if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                        sizes.insert(node, (w, h));
                    }
                }
            }
        }
    }
    serve(fd, nodes, sizes)
}

// ---------------------------------------------------------------------------------------------
// The program's side

/// The frames of a screen sharing session, read in a helper process.
pub struct Grabber {
    nodes: Vec<u32>,
    sizes: Vec<(u32, u32, u32)>,
    helper: Option<(Child, ChildStdin, std::io::BufReader<ChildStdout>)>,
}

fn helper_program() -> Result<std::path::PathBuf, String> {
    if let Some(path) = std::env::var_os("AUTUMN_PIPEWIRE_HELPER") {
        return Ok(path.into());
    }
    std::env::current_exe().map_err(|e| format!("the screen capture helper could not be found: {e}"))
}

impl Grabber {
    /// `open_fd` makes a PipeWire connection of the session; it is asked again when the helper
    /// has to be started anew.
    pub fn new(nodes: Vec<u32>, sizes: Vec<(u32, u32, u32)>, open_fd: &mut dyn FnMut() -> Result<OwnedFd, String>) -> Grabber {
        let mut grabber = Grabber { nodes, sizes, helper: None };
        let _ = grabber.start(open_fd);
        grabber
    }

    fn start(&mut self, open_fd: &mut dyn FnMut() -> Result<OwnedFd, String>) -> Result<(), String> {
        self.stop();
        let fd = open_fd().map_err(|e| format!("the screen sharing connection could not be opened ({e})"))?;
        // The helper inherits the descriptor.
        let raw = fd.as_raw_fd();
        unsafe {
            let flags = libc::fcntl(raw, libc::F_GETFD);
            libc::fcntl(raw, libc::F_SETFD, flags & !libc::FD_CLOEXEC);
        }
        let mut command = Command::new(helper_program()?);
        command
            .arg(HELPER_FLAG)
            .arg("--fd")
            .arg(raw.to_string())
            .arg("--nodes")
            .arg(self.nodes.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
            .arg("--sizes")
            .arg(self.sizes.iter().map(|(n, w, h)| format!("{n}:{w}x{h}")).collect::<Vec<_>>().join(","))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command.spawn().map_err(|_| String::from("the screen capture helper could not start"))?;
        let stdin = child.stdin.take().ok_or_else(|| String::from("the screen capture helper could not start"))?;
        let stdout = child.stdout.take().ok_or_else(|| String::from("the screen capture helper could not start"))?;
        drop(fd);
        self.helper = Some((child, stdin, std::io::BufReader::new(stdout)));
        Ok(())
    }

    fn stop(&mut self) {
        if let Some((mut child, stdin, stdout)) = self.helper.take() {
            drop(stdin);
            drop(stdout);
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn ask(&mut self, node: u32, timeout: f64) -> Result<(u32, u32, usize, u32, Vec<u8>), Option<String>> {
        let Some((child, stdin, stdout)) = self.helper.as_mut() else { return Err(None) };
        if child.try_wait().ok().flatten().is_some() {
            return Err(None);
        }
        writeln!(stdin, "grab {node} {timeout}").map_err(|_| None)?;
        stdin.flush().map_err(|_| None)?;
        // A helper that stops answering is not waited for for ever.
        let deadline = Instant::now() + Duration::from_secs_f64(timeout) + Duration::from_secs(5);
        let mut line = String::new();
        wait_readable(stdout, deadline)?;
        let read = stdout.read_line(&mut line).map_err(|_| None)?;
        if read == 0 {
            return Err(None);
        }
        let line = line.trim_end().to_string();
        let Some(rest) = line.strip_prefix("ok ") else {
            return Err(Some(line.strip_prefix("err ").unwrap_or("the screen was not captured").to_string()));
        };
        let numbers: Vec<usize> = rest.split_whitespace().filter_map(|n| n.parse().ok()).collect();
        let [width, height, stride, format, size] = numbers[..] else {
            return Err(Some(String::from("the screen capture helper answered badly")));
        };
        if size > 512 * 1024 * 1024 {
            return Err(Some(String::from("the compositor sent a frame this reader can't use")));
        }
        let mut pixels = vec![0u8; size];
        let mut got = 0;
        while got < size {
            wait_readable(stdout, deadline)?;
            let n = stdout.read(&mut pixels[got..]).map_err(|_| None)?;
            if n == 0 {
                return Err(None);
            }
            got += n;
        }
        Ok((width as u32, height as u32, stride, format as u32, pixels))
    }

    /// The newest frame of a shared screen.
    pub fn grab(
        &mut self,
        node: u32,
        timeout: f64,
        open_fd: &mut dyn FnMut() -> Result<OwnedFd, String>,
    ) -> Result<RgbaImage, String> {
        let answer = match self.ask(node, timeout) {
            Err(None) => {
                self.start(open_fd)?;
                self.ask(node, timeout).map_err(|why| why.unwrap_or_else(|| String::from("the screen capture helper stopped")))?
            }
            Err(Some(why)) => return Err(why),
            Ok(answer) => answer,
        };
        let (width, height, stride, format, pixels) = answer;
        decode(width, height, stride, format, &pixels)
    }
}

/// Until the helper has something to say, or the deadline; a helper that stops answering is not
/// waited for for ever.
fn wait_readable(stdout: &std::io::BufReader<ChildStdout>, deadline: Instant) -> Result<(), Option<String>> {
    if !stdout.buffer().is_empty() {
        return Ok(());
    }
    let mut poll = libc::pollfd { fd: stdout.get_ref().as_raw_fd(), events: libc::POLLIN, revents: 0 };
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Some(String::from("the screen capture helper stopped answering")));
        }
        let ready = unsafe { libc::poll(&mut poll, 1, left.as_millis().min(i32::MAX as u128) as c_int) };
        if ready > 0 {
            return Ok(());
        }
        if ready < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            return Err(None);
        }
    }
}

impl Drop for Grabber {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A frame of the helper as an image.
fn decode(width: u32, height: u32, stride: usize, format: u32, pixels: &[u8]) -> Result<RgbaImage, String> {
    let Some((bpp, [r, g, b])) = pixel_layout(format) else {
        return Err(String::from("the compositor sent a frame this reader can't use"));
    };
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || pixels.len() < stride * (h - 1) + w * bpp {
        return Err(String::from("the compositor sent a frame this reader can't use"));
    }
    let mut out = RgbaImage::new(width, height);
    for (y, row) in out.rows_mut().enumerate() {
        let line = &pixels[y * stride..y * stride + w * bpp];
        for (x, pixel) in row.enumerate() {
            let at = x * bpp;
            *pixel = image::Rgba([line[at + r], line[at + g], line[at + b], 255]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_formats_a_compositor_sends_become_the_same_picture() {
        // One pixel of red 10, green 20, blue 30 in each layout.
        for (format, bytes) in [
            (8u32, vec![30u8, 20, 10, 0]),
            (7, vec![10, 20, 30, 0]),
            (12, vec![30, 20, 10, 255]),
            (11, vec![10, 20, 30, 255]),
            (9, vec![0, 10, 20, 30]),
            (10, vec![0, 30, 20, 10]),
            (15, vec![10, 20, 30]),
            (16, vec![30, 20, 10]),
        ] {
            let image = decode(1, 1, bytes.len(), format, &bytes).unwrap();
            assert_eq!(image.get_pixel(0, 0).0, [10, 20, 30, 255], "format {format}");
        }
        assert!(decode(1, 1, 4, 99, &[0; 4]).is_err());
        assert!(decode(2, 2, 8, 8, &[0; 8]).is_err(), "a frame shorter than its rows");
    }

    /// Needs the desktop session this runs in: the portal asks for the screen to be shared, and the
    /// answer is the user's. Run it by hand with the program built and its path in
    /// AUTUMN_PIPEWIRE_HELPER.
    #[test]
    #[ignore = "asks the user to share the screen"]
    fn the_shared_screen_is_read_from_pipewire() {
        let displays = crate::desktop::wayland_displays(true).expect("the screen was shared");
        let (display, image) = crate::desktop::wayland_pipewire_only(displays[0].id).expect("a frame from PipeWire itself, not the screenshot portal");
        eprintln!("{}x{} display, {}x{} frame", display.width, display.height, image.width(), image.height());
        assert!(image.pixels().take(100_000).any(|p| p.0 != image.get_pixel(0, 0).0), "a picture of more than one colour");
    }

    #[test]
    fn a_format_the_stream_describes_is_read_back() {
        let offer = enum_format(1280, 800);
        assert_eq!(u32::from_le_bytes([offer[4], offer[5], offer[6], offer[7]]), POD_OBJECT);
        let props = parse_format(&offer);
        let (kind, body) = props.get(&FORMAT_VIDEO_FORMAT).unwrap();
        assert_eq!(*kind, POD_ID);
        assert_eq!(u32::from_le_bytes([body[0], body[1], body[2], body[3]]), 8);
        let (kind, body) = props.get(&FORMAT_VIDEO_SIZE).unwrap();
        assert_eq!(*kind, POD_RECTANGLE);
        assert_eq!(u32::from_le_bytes([body[0], body[1], body[2], body[3]]), 1280);
        assert_eq!(u32::from_le_bytes([body[4], body[5], body[6], body[7]]), 800);
        assert_eq!(offer.len() % 8, 0);
        // Byte for byte what Unsloth's own `_buffers()` builds.
        let hex = |bytes: Vec<u8>| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(buffers(None)), "780000000f000000040004000500000001000000000000001c00000013000000010000000000000004000000040000000800000002000000200000000000000002000000000000000400000004000000010000000000000006000000000000001400000013000000040000000000000004000000040000000600000000000000");
        assert_eq!(hex(offer.clone()), "f00000000f000000030004000300000001000000000000000400000003000000020000000000000002000000000000000400000003000000010000000000000001000200000000003400000013000000030000000000000004000000030000000800000008000000070000000c0000000b000000090000000a0000000f0000001000000000000000030002000000000028000000130000000100000000000000080000000a000000000500002003000001000000010000000040000000400000040002000000000028000000130000000100000000000000080000000b0000001e000000010000000000000001000000e803000001000000");
        assert_eq!(buffers(None).len() % 8, 0);
        assert_eq!(buffers(Some((5120, 4096000))).len() % 8, 0);

    }
}
