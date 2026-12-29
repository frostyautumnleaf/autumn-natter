// Only for finding out how macOS behaves; removed when that is known.
import AppKit
import ApplicationServices
setvbuf(stdout, nil, _IOLBF, 0)
let args = CommandLine.arguments

final class Deck: NSObject, NSApplicationDelegate {
    let window = NSWindow(contentRect: NSRect(x: 60, y: 200, width: 520, height: 440), styleMask: [.titled, .closable], backing: .buffered, defer: false)
    @objc func pressed() { print("      BUTTON PRESSED") }
    func applicationDidFinishLaunching(_: Notification) {
        window.title = "Probe"
        let b = NSButton(title: "Press", target: self, action: #selector(pressed)); b.frame = NSRect(x: 100, y: 300, width: 200, height: 60); window.contentView!.addSubview(b)
        let t = NSTextField(string: "abc"); t.frame = NSRect(x: 100, y: 200, width: 200, height: 24); window.contentView!.addSubview(t)
        window.makeKeyAndOrderFront(nil); if args.count < 3 { NSApp.activate(ignoringOtherApps: true) }
        NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .leftMouseUp, .scrollWheel, .keyDown]) { e in
            print("      got \(e.type.rawValue) at \(e.locationInWindow) window \(e.windowNumber) nswindow \(e.window != nil) clicks \(e.type == .keyDown || e.type == .scrollWheel ? 0 : e.clickCount)"); return e }
        print("window number \(window.windowNumber)")
    }
}
if args[1] == "window" { let app = NSApplication.shared, d = Deck(); app.setActivationPolicy(.regular); app.delegate = d; app.run() }

func ax(_ e: AXUIElement, _ n: String) -> CFTypeRef? { var v: CFTypeRef?; AXUIElementCopyAttributeValue(e, n as CFString, &v); return v }
func frame(_ e: AXUIElement) -> CGRect { var p = CGPoint.zero, s = CGSize.zero
    if let v = ax(e, "AXPosition") { AXValueGetValue(v as! AXValue, .cgPoint, &p) }; if let v = ax(e, "AXSize") { AXValueGetValue(v as! AXValue, .cgSize, &s) }; return CGRect(origin: p, size: s) }
let pid = pid_t(args[2])!
if args[1] == "list" {
    let app = AXUIElementCreateApplication(pid); AXUIElementSetAttributeValue(app, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue); sleep(2)
    func walk(_ e: AXUIElement, _ d: Int) {
        let role = ax(e, "AXRole") as? String ?? "", name = (ax(e, "AXTitle") as? String ?? "") + (ax(e, "AXValue").map { "\($0)".prefix(30).description } ?? "") + (ax(e, "AXDescription") as? String ?? "")
        if role == "AXList" || name.contains("Ship") {
            var names: CFArray?; AXUIElementCopyAttributeNames(e, &names)
            if name.contains("Ship 1") && !name.contains("Ship 1\u{0}") || name.hasSuffix("Ship 42") || name.hasSuffix("Ship 8") || role == "AXList" || name.hasSuffix("Ship 7") { print(String(repeating: " ", count: d), role, name, frame(e), role == "AXList" ? "visible \((ax(e, "AXVisibleChildren") as? [AXUIElement])?.count ?? -1)" : "", (names as? [String] ?? []).filter { !["AXRole", "AXParent", "AXWindow"].contains($0) }.joined(separator: ",").prefix(400)) }
        }
        if d < 40 { for c in ax(e, "AXChildren") as? [AXUIElement] ?? [] { walk(c, d + 1) } }
    }
    walk(app, 0); exit(0)
}
// send PID
typealias Tell = @convention(c) (CGEvent, CGPoint) -> Void
let found = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGEventSetWindowLocation"); print("CGEventSetWindowLocation:", found != nil)
let tell: Tell? = found.map { unsafeBitCast($0, to: Tell.self) }
let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as! [[String: Any]]
for w in all.prefix(14) { print("  on screen:", w["kCGWindowOwnerName"] ?? "", w["kCGWindowNumber"] ?? "", w["kCGWindowLayer"] ?? "", w["kCGWindowBounds"] ?? "") }
let mine = all.first { ($0["kCGWindowOwnerPID"] as? pid_t) == pid && ($0["kCGWindowLayer"] as? Int) == 0 }!
let id = Int64(mine["kCGWindowNumber"] as! Int), b = CGRect(dictionaryRepresentation: mine["kCGWindowBounds"] as! CFDictionary)!
let at = CGPoint(x: b.minX + 200, y: b.maxY - 330), inside = CGPoint(x: 200, y: b.height - 330), up = CGPoint(x: 200, y: 330)
print("window \(id) \(b), the button at \(at)")
func go(_ name: String, _ make: (CGEventType) -> CGEvent?) {
    print("== \(name)"); for t in [CGEventType.leftMouseDown, .leftMouseUp] { guard let e = make(t) else { print("no event"); return }; print("   location \(e.location)"); e.postToPid(pid); usleep(60_000) }; usleep(500_000)
    let esc = CGEvent(keyboardEventSource: nil, virtualKey: 53, keyDown: true); esc?.post(tap: .cghidEventTap); CGEvent(keyboardEventSource: nil, virtualKey: 53, keyDown: false)?.post(tap: .cghidEventTap); usleep(300_000)
}
func plain(_ t: CGEventType, _ s: CGEventSource?) -> CGEvent? { let e = CGEvent(mouseEventSource: s, mouseType: t, mouseCursorPosition: at, mouseButton: .left); e?.setIntegerValueField(.mouseEventClickState, value: 1); return e }
func under(_ e: CGEvent?) -> CGEvent? { e?.setIntegerValueField(.mouseEventWindowUnderMousePointer, value: id); e?.setIntegerValueField(.mouseEventWindowUnderMousePointerThatCanHandleThisEvent, value: id); return e }
let hid = CGEventSource(stateID: .hidSystemState)
go("plain") { plain($0, nil) }
go("plain, hid source") { plain($0, hid) }
go("window fields") { under(plain($0, hid)) }
go("window fields and place from above") { let e = under(plain($0, hid)); if let e { tell?(e, inside) }; return e }
go("window fields and place from below") { let e = under(plain($0, hid)); if let e { tell?(e, up) }; return e }
go("window place only") { let e = plain($0, hid); if let e { tell?(e, inside) }; return e }
go("made by NSEvent") { t in NSEvent.mouseEvent(with: t == .leftMouseDown ? .leftMouseDown : .leftMouseUp, location: up, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: Int(id), context: nil, eventNumber: 1, clickCount: 1, pressure: 1)?.cgEvent }
go("made by NSEvent, with the place on the screen") { t in let e = NSEvent.mouseEvent(with: t == .leftMouseDown ? .leftMouseDown : .leftMouseUp, location: up, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: Int(id), context: nil, eventNumber: 1, clickCount: 1, pressure: 1)?.cgEvent; e?.location = at; return under(e) }
go("made by NSEvent, place on the screen and in the window") { t in let e = NSEvent.mouseEvent(with: t == .leftMouseDown ? .leftMouseDown : .leftMouseUp, location: up, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: Int(id), context: nil, eventNumber: 1, clickCount: 1, pressure: 1)?.cgEvent; e?.location = at; if let e { tell?(e, inside) }; return under(e) }
print("== wheel"); let w = CGEvent(scrollWheelEvent2Source: hid, units: .line, wheelCount: 1, wheel1: -3, wheel2: 0, wheel3: 0)!; w.location = at; w.postToPid(pid); usleep(300_000)
print("== key"); CGEvent(keyboardEventSource: hid, virtualKey: 0, keyDown: true)?.postToPid(pid); usleep(300_000)
