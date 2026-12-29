//! The pictures over the desktop of macOS. Every picture is a panel of its own above everything,
//! which clicks go through; the stop button lies on a second panel. Windows belong to the main
//! thread there, so everything is handed to it.

use super::super::desk::OVERLAY;
use super::super::geometry::Rect;
use super::{Overlay, Sheet, Typed};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent, NSEventModifierFlags, NSPanel, NSPasteboard, NSPasteboardTypeString, NSTextInputClient, NSView, NSWindowCollectionBehavior, NSWindowSharingType, NSWindowStyleMask};
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGDisplayBounds, CGImage, CGImageAlphaInfo, CGMainDisplayID};
use objc2_foundation::{NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSPoint, NSRange, NSRangePointer, NSRect, NSString};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::Duration;

/// As high as a screen saver: above menus, the Dock and programs that fill the screen.
const HEIGHT: isize = 1000;

static OPEN: AtomicUsize = AtomicUsize::new(0);
static NEXT: AtomicU64 = AtomicU64::new(1);
static PRESSED: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());
/// What was typed into the box that is open, and whether it has the keyboard.
static TYPED: Mutex<Vec<Typed>> = Mutex::new(Vec::new());
/// The number of the box that is open. It only changes while `TYPED` is held.
static BOX: AtomicU64 = AtomicU64::new(0);
static LISTENS: AtomicBool = AtomicBool::new(false);

fn typed(number: u64, what: Typed) {
    if let Ok(mut all) = TYPED.lock() {
        // One that has gone still tells that it lost the keyboard, when the next may be open already.
        if BOX.load(Ordering::Relaxed) == number {
            all.push(what);
        }
    }
}

/// From now on this box is the one that counts, or none with 0.
fn now_open(number: u64) {
    if let Ok(mut all) = TYPED.lock() {
        BOX.store(number, Ordering::Relaxed);
        LISTENS.store(false, Ordering::Relaxed);
        all.clear();
    }
}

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

define_class!(
    /// A panel that takes the keyboard while another program stays in front.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "AutumnNatterBox"]
    #[ivars = u64]
    struct BoxPanel;

    impl BoxPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_be_key(&self) -> bool {
            true
        }

        #[unsafe(method(becomeKeyWindow))]
        fn becomes_key(&self) {
            let _: () = unsafe { msg_send![super(self), becomeKeyWindow] };
            if BOX.load(Ordering::Relaxed) == *self.ivars() {
                LISTENS.store(true, Ordering::Relaxed);
            }
        }

        #[unsafe(method(resignKeyWindow))]
        fn resigns_key(&self) {
            let _: () = unsafe { msg_send![super(self), resignKeyWindow] };
            if BOX.load(Ordering::Relaxed) == *self.ivars() {
                LISTENS.store(false, Ordering::Relaxed);
            }
            typed(*self.ivars(), Typed::Left);
        }
    }
);

struct Writer {
    /// The number of its box.
    number: u64,
    /// Letters that are not final yet, such as an accent that waits for its letter.
    marked: Cell<usize>,
}

define_class!(
    /// What gets the keys. The system makes letters out of them, whatever the keyboard.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "AutumnNatterBoxView"]
    #[ivars = Writer]
    struct BoxView;

    unsafe impl NSObjectProtocol for BoxView {}

    impl BoxView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_keys(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            // Return and Enter: with Shift they mean a new line, which the system does not tell.
            if [36, 76].contains(&event.keyCode()) && self.ivars().marked.get() == 0 && event.modifierFlags().contains(NSEventModifierFlags::Shift) {
                typed(self.ivars().number, Typed::Key { name: "enter", word: false, shift: true });
                return;
            }
            self.interpretKeyEvents(&NSArray::from_slice(&[event]));
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn shortcut(&self, event: &NSEvent) -> bool {
            let letter = event.charactersIgnoringModifiers().map(|c| c.to_string()).filter(|_| event.modifierFlags().contains(NSEventModifierFlags::Command));
            let number = self.ivars().number;
            match letter.as_deref() {
                Some("a") => typed(number, Typed::All),
                Some("v") => {
                    if let Some(text) = NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString }) {
                        typed(number, Typed::Text(text.to_string()));
                    }
                }
                _ => {}
            }
            matches!(letter.as_deref(), Some("a" | "v"))
        }
    }

    unsafe impl NSTextInputClient for BoxView {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert(&self, text: &AnyObject, _: NSRange) {
            self.ivars().marked.set(0);
            let text = words_of(text);
            if !text.is_empty() {
                typed(self.ivars().number, Typed::Text(text));
            }
        }

        #[unsafe(method(doCommandBySelector:))]
        fn command(&self, what: Sel) {
            let commands = [
                (sel!(insertNewline:), "enter", false),
                (sel!(cancelOperation:), "escape", false),
                (sel!(deleteBackward:), "backspace", false),
                (sel!(deleteForward:), "delete", false),
                (sel!(deleteWordBackward:), "backspace", true),
                (sel!(deleteWordForward:), "delete", true),
                (sel!(moveLeft:), "left", false),
                (sel!(moveRight:), "right", false),
                (sel!(moveWordLeft:), "left", true),
                (sel!(moveWordRight:), "right", true),
                (sel!(moveUp:), "up", false),
                (sel!(moveDown:), "down", false),
                (sel!(moveToBeginningOfLine:), "home", false),
                (sel!(moveToLeftEndOfLine:), "home", false),
                (sel!(moveToEndOfLine:), "end", false),
                (sel!(moveToRightEndOfLine:), "end", false),
                (sel!(moveToBeginningOfDocument:), "home", true),
                (sel!(moveToEndOfDocument:), "end", true),
            ];
            if let Some((_, name, word)) = commands.iter().find(|(command, ..)| *command == what) {
                typed(self.ivars().number, Typed::Key { name, word: *word, shift: false });
            }
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn mark(&self, text: &AnyObject, _: NSRange, _: NSRange) {
            self.ivars().marked.set(words_of(text).encode_utf16().count());
        }

        #[unsafe(method(unmarkText))]
        fn unmark(&self) {
            self.ivars().marked.set(0);
        }

        #[unsafe(method(selectedRange))]
        fn chosen(&self) -> NSRange {
            NSRange::new(0, 0)
        }

        #[unsafe(method(markedRange))]
        fn marked(&self) -> NSRange {
            match self.ivars().marked.get() {
                0 => NSRange::new(NSNotFound as usize, 0),
                long => NSRange::new(0, long),
            }
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked(&self) -> bool {
            self.ivars().marked.get() > 0
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn part(&self, _: NSRange, _: NSRangePointer) -> Option<Retained<NSAttributedString>> {
            None
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }

        /// Where a list of signs to choose from belongs.
        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn place(&self, _: NSRange, _: NSRangePointer) -> NSRect {
            self.window().map_or(NSRect::ZERO, |window| window.frame())
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn index(&self, _: NSPoint) -> usize {
            0
        }
    }
);

/// The system gives plain text or text with a look.
fn words_of(text: &AnyObject) -> String {
    if let Some(plain) = text.downcast_ref::<NSString>() {
        return plain.to_string();
    }
    text.downcast_ref::<NSAttributedString>().map(|with| with.string().to_string()).unwrap_or_default()
}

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
    over_everything(&panel, layer, clicks);
    panel
}

/// The panel of the box in which the user types.
fn box_panel(main: MainThreadMarker, at: &Rect, layer: u8, number: u64) -> Retained<NSPanel> {
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let made = BoxPanel::alloc(main).set_ivars(number);
    let made: Retained<BoxPanel> = unsafe { msg_send![super(made), initWithContentRect: turned(at), styleMask: style, backing: NSBackingStoreType::Buffered, defer: false] };
    let view = BoxView::alloc(main).set_ivars(Writer { number, marked: Cell::new(0) });
    let view: Retained<BoxView> = unsafe { msg_send![super(view), initWithFrame: CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: at.w, height: at.h } }] };
    made.setContentView(Some(&view));
    made.makeFirstResponder(Some(&view));
    let panel: Retained<NSPanel> = Retained::into_super(made);
    over_everything(&panel, layer, true);
    panel
}

fn over_everything(panel: &NSPanel, layer: u8, clicks: bool) {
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
    /// The sheet that is a box, and the number of that box.
    typing: Option<(u64, u64)>,
}

impl Desktop {
    pub fn open() -> Result<Desktop, String> {
        on_main(|| ()).ok_or("There is no main loop that could show the pointer.")?;
        Ok(Desktop { me: NEXT.fetch_add(1, Ordering::Relaxed), known: Vec::new(), typing: None })
    }
}

impl Overlay for Desktop {
    /// Pictures are as sharp as the screen they lie on.
    fn show(&mut self, sheet: &Sheet) -> Result<(), String> {
        let (me, key, layer, scale) = (self.me, sheet.key, sheet.layer, sheet.screen.scale);
        let (x, y) = (sheet.screen.area.x + sheet.place.x, sheet.screen.area.y + sheet.place.y);
        let content = sheet.picture.map(|p| (p.data().to_vec(), p.width(), p.height()));
        // The box takes its clicks itself.
        let (button, keys) = (sheet.button.filter(|_| !sheet.keys), sheet.keys);
        if !self.known.contains(&key) {
            if content.is_none() {
                return Ok(());
            }
            self.known.push(key);
            if keys {
                let number = NEXT.fetch_add(1, Ordering::Relaxed);
                now_open(number);
                self.typing = Some((key, number));
            }
        }
        let number = self.typing.map_or(0, |(_, number)| number);
        DispatchQueue::main().exec_async(move || {
            let Some(main) = MainThreadMarker::new() else { return };
            LEAVES.with(|leaves| {
                let mut leaves = leaves.borrow_mut();
                let new = !leaves.contains_key(&(me, key));
                let leaf = leaves.entry((me, key)).or_insert_with(|| {
                    let at = Rect::new(x, y, 1.0, 1.0);
                    Leaf { panel: if keys { box_panel(main, &at, layer, number) } else { panel(main, &at, layer, false) }, pad: None }
                });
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
                if new && keys {
                    leaf.panel.makeKeyAndOrderFront(None);
                } else if new {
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
        if self.typing.take_if(|(typing, _)| *typing == key).is_some() {
            now_open(0);
        }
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

    fn types(&self) -> bool {
        true
    }

    fn listens(&self) -> bool {
        self.typing.is_some() && LISTENS.load(Ordering::Relaxed)
    }

    fn typed(&mut self) -> Vec<Typed> {
        if self.typing.is_none() {
            return Vec::new();
        }
        TYPED.lock().map(|mut all| std::mem::take(&mut *all)).unwrap_or_default()
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        for key in std::mem::take(&mut self.known) {
            self.remove(key);
        }
    }
}
