//! Pictures of a screen on macOS. From macOS 14 on by ScreenCaptureKit, which can leave out our own
//! pointer; before that by the window server, for which those windows are marked instead.
//! ScreenCaptureKit is looked for while running: older systems do not have it.
#![allow(deprecated)] // the older way, for older systems

use super::super::access::macos::PERMISSION;
use super::super::desk::OVERLAY;
use super::super::geometry::Screen;
use super::super::overlay::macos as overlay;
use block2::RcBlock;
use image::RgbaImage;
use objc2::rc::{autoreleasepool, Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::msg_send;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess, CGWindowImageOption, CGWindowListCreateImage, CGWindowListOption};
use objc2_foundation::{NSArray, NSError, NSMutableArray, NSString};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// These objects may be used by any thread; the library does not know that.
struct Sent<T>(T);
unsafe impl<T> Send for Sent<T> {}

fn class(name: &std::ffi::CStr) -> Option<&'static AnyClass> {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| unsafe {
        libc::dlopen(c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit".as_ptr(), libc::RTLD_LAZY);
    });
    AnyClass::get(name)
}

fn allowed() -> Result<(), String> {
    if CGPreflightScreenCaptureAccess() {
        return Ok(());
    }
    static ASKED: AtomicBool = AtomicBool::new(false);
    if !ASKED.swap(true, Ordering::Relaxed) {
        CGRequestScreenCaptureAccess();
    }
    Err(PERMISSION.into())
}

/// Waits for an answer that comes on another thread.
fn answer(what: &str, ask: impl FnOnce(&block2::DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>)) -> Result<Retained<AnyObject>, String> {
    let (to, from) = channel();
    let block = RcBlock::new(move |thing: *mut AnyObject, problem: *mut NSError| {
        let found = unsafe { Retained::retain(thing) }.map(Sent).ok_or_else(|| unsafe { problem.as_ref() }.map(|p| p.localizedDescription().to_string()).unwrap_or_default());
        let _ = to.send(found);
    });
    ask(&block);
    match from.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(thing)) => Ok(thing.0),
        Ok(Err(problem)) => Err(format!("macOS gave no {what}: {problem}")),
        Err(_) => Err(format!("macOS gave no {what} in five seconds; it may be showing a question of its own.")),
    }
}

/// What belongs into the picture of a screen: everything but our own pointer.
fn filter(display: u32) -> Result<Retained<AnyObject>, String> {
    static KNOWN: Mutex<Option<HashMap<u32, (Instant, Sent<Retained<AnyObject>>)>>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let known = known.get_or_insert_with(HashMap::new);
    if let Some((_, filter)) = known.get(&display).filter(|(at, _)| at.elapsed() < Duration::from_secs(8)) {
        return Ok(filter.0.clone());
    }
    let missing = || String::from("macOS cannot take pictures of the screen here.");
    let (sharing, filters) = (class(c"SCShareableContent").ok_or_else(missing)?, class(c"SCContentFilter").ok_or_else(missing)?);
    let content = answer("list of the screens", |block| unsafe {
        let _: () = msg_send![sharing, getShareableContentExcludingDesktopWindows: false, onScreenWindowsOnly: true, completionHandler: block];
    })?;
    let me = std::process::id() as i32;
    let (made, own_known) = unsafe {
        let displays: Retained<NSArray<AnyObject>> = msg_send![&content, displays];
        let screen = displays.iter().find(|d| {
            let id: u32 = msg_send![d, displayID];
            id == display
        });
        let screen = screen.ok_or("This screen is gone.")?;
        let programs: Retained<NSArray<AnyObject>> = msg_send![&content, applications];
        let own = NSMutableArray::<AnyObject>::new();
        for program in programs.iter() {
            let pid: i32 = msg_send![&program, processID];
            if pid == me {
                own.addObject(&program);
            }
        }
        // Autumn Natter's real windows are there for the user, so they are in the picture as well.
        let windows: Retained<NSArray<AnyObject>> = msg_send![&content, windows];
        let except = NSMutableArray::<AnyObject>::new();
        for window in windows.iter() {
            let owner: Option<Retained<AnyObject>> = msg_send![&window, owningApplication];
            let pid: i32 = owner.map_or(0, |o| msg_send![&o, processID]);
            let title: Option<Retained<NSString>> = msg_send![&window, title];
            if pid == me && title.is_none_or(|t| t.to_string() != OVERLAY) {
                except.addObject(&window);
            }
        }
        let empty: Allocated<AnyObject> = msg_send![filters, alloc];
        let made: Retained<AnyObject> = msg_send![empty, initWithDisplay: &*screen, excludingApplications: &**own, exceptingWindows: &**except];
        (made, own.count() > 0)
    };
    // As long as macOS does not know our pointer's windows, they are not left out for good.
    if own_known || overlay::open_windows() == 0 {
        known.insert(display, (Instant::now(), Sent(made.clone())));
    }
    Ok(made)
}

fn by_kit(display: u32, w: usize, h: usize) -> Result<RgbaImage, String> {
    let missing = || String::from("macOS cannot take pictures of the screen here.");
    let (manager, forms) = (class(c"SCScreenshotManager").ok_or_else(missing)?, class(c"SCStreamConfiguration").ok_or_else(missing)?);
    let filter = filter(display)?;
    let picture = answer("picture of the screen", |block| unsafe {
        let form: Retained<AnyObject> = msg_send![forms, new];
        let _: () = msg_send![&form, setWidth: w];
        let _: () = msg_send![&form, setHeight: h];
        let _: () = msg_send![&form, setShowsCursor: false];
        // The block gets a CGImage, which is an object as well.
        let block: *const block2::DynBlock<dyn Fn(*mut CGImage, *mut NSError)> = std::ptr::from_ref(block).cast_image();
        let _: () = msg_send![manager, captureImageWithFilter: &*filter, configuration: &*form, completionHandler: &*block];
    })?;
    let picture: &CGImage = unsafe { &*Retained::as_ptr(&picture).cast::<CGImage>() };
    pixels(picture)
}

trait CastImage {
    fn cast_image(self) -> *const block2::DynBlock<dyn Fn(*mut CGImage, *mut NSError)>;
}

impl CastImage for *const block2::DynBlock<dyn Fn(*mut AnyObject, *mut NSError)> {
    /// The same block, seen as one that takes a picture: both are pointers to things that are kept alike.
    fn cast_image(self) -> *const block2::DynBlock<dyn Fn(*mut CGImage, *mut NSError)> {
        unsafe { std::mem::transmute(self) }
    }
}

/// Whatever form a picture has, it is drawn into one of ours.
fn pixels(picture: &CGImage) -> Result<RgbaImage, String> {
    let (w, h) = (CGImage::width(Some(picture)), CGImage::height(Some(picture)));
    let mut data = vec![0u8; w * h * 4];
    let space = CGColorSpace::new_device_rgb();
    let made = unsafe { CGBitmapContextCreate(data.as_mut_ptr().cast(), w, h, 8, w * 4, space.as_deref(), CGImageAlphaInfo::NoneSkipLast.0) };
    let context: CFRetained<CGContext> = made.ok_or("macOS gave no room for the picture.")?;
    CGContext::draw_image(Some(&context), CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: w as f64, height: h as f64 } }, Some(picture));
    drop(context);
    for pixel in data.chunks_exact_mut(4) {
        pixel[3] = 255;
    }
    RgbaImage::from_raw(w as u32, h as u32, data).ok_or_else(|| String::from("The picture of the screen has an unknown form."))
}

pub fn screen(screen: &Screen) -> Result<RgbaImage, String> {
    allowed()?;
    let display: u32 = screen.name.parse().map_err(|_| "This screen is gone.")?;
    let (w, h) = ((screen.area.w * screen.scale).round() as usize, (screen.area.h * screen.scale).round() as usize);
    autoreleasepool(|_| {
        if class(c"SCScreenshotManager").is_some() {
            return by_kit(display, w, h);
        }
        let a = &screen.area;
        let area = CGRect { origin: CGPoint { x: a.x, y: a.y }, size: CGSize { width: a.w, height: a.h } };
        let picture = CGWindowListCreateImage(area, CGWindowListOption::OptionOnScreenOnly, 0, CGWindowImageOption::BestResolution);
        pixels(&*picture.ok_or_else(|| String::from(PERMISSION))?)
    })
}

/// A picture of one window, whatever lies over it.
pub fn window(id: u32, w: usize, h: usize) -> Result<RgbaImage, String> {
    autoreleasepool(|_| {
        let (Some(sharing), Some(filters), Some(manager), Some(forms)) = (class(c"SCShareableContent"), class(c"SCContentFilter"), class(c"SCScreenshotManager"), class(c"SCStreamConfiguration")) else {
            let whole = CGRect { origin: CGPoint { x: f64::INFINITY, y: f64::INFINITY }, size: CGSize { width: 0.0, height: 0.0 } };
                let picture = CGWindowListCreateImage(whole, CGWindowListOption::OptionIncludingWindow, id, CGWindowImageOption::BoundsIgnoreFraming | CGWindowImageOption::BestResolution);
            return pixels(&*picture.ok_or_else(|| String::from(PERMISSION))?);
        };
        let content = answer("list of the windows", |block| unsafe {
            let _: () = msg_send![sharing, getShareableContentExcludingDesktopWindows: true, onScreenWindowsOnly: true, completionHandler: block];
        })?;
        let filter: Retained<AnyObject> = unsafe {
            let windows: Retained<NSArray<AnyObject>> = msg_send![&content, windows];
            let one = windows.iter().find(|one| {
                let number: u32 = msg_send![one, windowID];
                number == id
            });
            let one = one.ok_or("This window is gone.")?;
            let empty: Allocated<AnyObject> = msg_send![filters, alloc];
            msg_send![empty, initWithDesktopIndependentWindow: &*one]
        };
        let picture = answer("picture of the window", |block| unsafe {
            let form: Retained<AnyObject> = msg_send![forms, new];
            let _: () = msg_send![&form, setWidth: w];
            let _: () = msg_send![&form, setHeight: h];
            let _: () = msg_send![&form, setShowsCursor: false];
            let _: () = msg_send![&form, setIgnoreShadowsSingleWindow: true];
            let block = std::ptr::from_ref(block).cast_image();
            let _: () = msg_send![manager, captureImageWithFilter: &*filter, configuration: &*form, completionHandler: &*block];
        })?;
        pixels(unsafe { &*Retained::as_ptr(&picture).cast::<CGImage>() })
    })
}
