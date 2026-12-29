//! The pictures over the desktop of macOS. Every picture is a panel of its own above everything,
//! which clicks go through; the stop button lies on a second panel. Windows belong to the main
//! thread there, so everything is handed to it.

use super::super::desk::OVERLAY;
use super::super::geometry::Rect;
use super::{Overlay, Sheet};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent, NSPanel, NSView, NSWindowCollectionBehavior, NSWindowSharingType, NSWindowStyleMask};
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGDisplayBounds, CGImage, CGImageAlphaInfo, CGMainDisplayID};
use objc2_foundation::NSString;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::Duration;

/// As high as a screen saver: above menus, the Dock and programs that fill the screen.
const HEIGHT: isize = 1000;

static OPEN: AtomicUsize = AtomicUsize::new(0);
static NEXT: AtomicU64 = AtomicU64::new(1);
static PRESSED: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

/// How many windows of the pointer are on the desktop.
pub fn open_windows() -> usize {
    OPEN.load(Ordering::Relaxed)
}

/// Does something on the main thread and waits for it; nothing when nobody works there.
pub fn on_main<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    if MainThreadMarker::new().is_some() {
        return Some(work());
    }
    let (to, from) = channel();
    DispatchQueue::main().exec_async(move || {
        let _ = to.send(work());
    });
    from.recv_timeout(Duration::from_millis(1500)).ok()
}

/// For programs without a window of their own: does the work on another thread while the main one
/// serves the pictures. It does not come back.
pub fn with_main_loop(work: impl FnOnce() + Send + 'static) {
    let main = MainThreadMarker::new().expect("this is the main thread");
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    std::thread::spawn(move || {
        work();
        std::process::exit(0);
    });
    app.run();
}

struct Pad {
    owner: u64,
    key: u64,
}

define_class!(
    /// What takes the click on the stop button.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "AutumnNatterStopPad"]
    #[ivars = Pad]
    struct PadView;

    impl PadView {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {
            if let Ok(mut pressed) = PRESSED.lock() {
                pressed.push((self.ivars().owner, self.ivars().key));
            }
        }
    }
);

struct Leaf {
    panel: Retained<NSPanel>,
    pad: Option<(Retained<NSPanel>, Rect)>,
}

thread_local! {
    /// Only the main thread has anything in here.
    static LEAVES: RefCell<HashMap<(u64, u64), Leaf>> = RefCell::new(HashMap::new());
}

/// macOS counts windows from the bottom of the main screen.
fn turned(r: &Rect) -> CGRect {
    let high = CGDisplayBounds(CGMainDisplayID()).size.height;
    CGRect { origin: CGPoint { x: r.x, y: high - r.y - r.h }, size: CGSize { width: r.w, height: r.h } }
}

fn panel(main: MainThreadMarker, at: &Rect, layer: u8, clicks: bool) -> Retained<NSPanel> {
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(main), turned(at), style, NSBackingStoreType::Buffered, false);
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setTitle(&NSString::from_str(OVERLAY));
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setHidesOnDeactivate(false);
    panel.setCanHide(false);
    panel.setIgnoresMouseEvents(!clicks);
    panel.setLevel(HEIGHT + isize::from(layer) + isize::from(clicks) * 100);
    panel.setSharingType(NSWindowSharingType::None);
    panel.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle);
    if let Some(view) = panel.contentView() {
        view.setWantsLayer(true);
    }
    OPEN.fetch_add(1, Ordering::Relaxed);
    panel
}

fn close(panel: &NSPanel) {
    panel.orderOut(None);
    panel.close();
    OPEN.fetch_sub(1, Ordering::Relaxed);
}

/// Colours that are mixed with their transparency already, red first.
fn picture(data: &[u8], w: usize, h: usize) -> Option<CFRetained<CGImage>> {
    let data = CFData::from_bytes(data);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = CGColorSpace::new_device_rgb();
    unsafe { CGImage::new(w, h, 8, 32, w * 4, space.as_deref(), CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0), Some(&provider), std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault) }
}

pub struct Desktop {
    me: u64,
    known: Vec<u64>,
}

impl Desktop {
    pub fn open() -> Result<Desktop, String> {
        on_main(|| ()).ok_or("There is no main loop that could show the pointer.")?;
        Ok(Desktop { me: NEXT.fetch_add(1, Ordering::Relaxed), known: Vec::new() })
    }
}

impl Overlay for Desktop {
    /// Pictures are as sharp as the screen they lie on.
    fn show(&mut self, sheet: &Sheet) -> Result<(), String> {
        let (me, key, layer, scale) = (self.me, sheet.key, sheet.layer, sheet.screen.scale);
        let (x, y) = (sheet.screen.area.x + sheet.place.x, sheet.screen.area.y + sheet.place.y);
        let content = sheet.picture.map(|p| (p.data().to_vec(), p.width(), p.height()));
        let button = sheet.button;
        if !self.known.contains(&key) {
            if content.is_none() {
                return Ok(());
            }
            self.known.push(key);
        }
        DispatchQueue::main().exec_async(move || {
            let Some(main) = MainThreadMarker::new() else { return };
            LEAVES.with(|leaves| {
                let mut leaves = leaves.borrow_mut();
                let new = !leaves.contains_key(&(me, key));
                let leaf = leaves.entry((me, key)).or_insert_with(|| Leaf { panel: panel(main, &Rect::new(x, y, 1.0, 1.0), layer, false), pad: None });
                if let Some((data, w, h)) = content {
                    let size = Rect::new(x, y, f64::from(w) / scale, f64::from(h) / scale);
                    leaf.panel.setFrame_display(turned(&size), false);
                    if let (Some(drawn), Some(layer)) = (picture(&data, w as usize, h as usize), leaf.panel.contentView().and_then(|v| v.layer())) {
                        layer.setContentsScale(scale);
                        // SAFETY: a layer takes a picture as what it shows.
                        unsafe { layer.setContents(Some(&*std::ptr::from_ref::<CGImage>(&drawn).cast::<objc2::runtime::AnyObject>())) };
                    }
                } else {
                    let now = leaf.panel.frame().size;
                    let at = turned(&Rect::new(x, y, now.width, now.height));
                    leaf.panel.setFrameOrigin(at.origin);
                }
                if new {
                    leaf.panel.orderFrontRegardless();
                }
                match button {
                    Some(b) => {
                        let at = Rect::new(x + b.x, y + b.y, b.w, b.h);
                        if leaf.pad.is_none() {
                            let pad = panel(main, &at, layer, true);
                            let view = PadView::alloc(main).set_ivars(Pad { owner: me, key });
                            let view: Retained<PadView> = unsafe { msg_send![super(view), initWithFrame: CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: b.w, height: b.h } }] };
                            pad.setContentView(Some(&view));
                            // Seen by nobody, but there for the pointer.
                            pad.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.0, 0.01)));
                            pad.orderFrontRegardless();
                            leaf.pad = Some((pad, at));
                        } else if let Some((pad, old)) = leaf.pad.as_mut().filter(|(_, old)| *old != at) {
                            pad.setFrame_display(turned(&at), false);
                            *old = at;
                        }
                    }
                    None => {
                        if let Some((pad, _)) = leaf.pad.take() {
                            close(&pad);
                        }
                    }
                }
            });
        });
        Ok(())
    }

    fn remove(&mut self, key: u64) {
        let me = self.me;
        self.known.retain(|k| *k != key);
        DispatchQueue::main().exec_async(move || {
            if let Some(leaf) = LEAVES.with(|leaves| leaves.borrow_mut().remove(&(me, key))) {
                close(&leaf.panel);
                if let Some((pad, _)) = leaf.pad {
                    close(&pad);
                }
            }
        });
    }

    fn flush(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn pressed(&mut self) -> Vec<u64> {
        let Ok(mut all) = PRESSED.lock() else { return Vec::new() };
        let (mine, others) = std::mem::take(&mut *all).into_iter().partition::<Vec<_>, _>(|(owner, _)| *owner == self.me);
        *all = others;
        mine.into_iter().map(|(_, key)| key).collect()
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        for key in std::mem::take(&mut self.known) {
            self.remove(key);
        }
    }
}
