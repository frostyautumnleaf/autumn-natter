// The window of tests/real_desktop.rs for macOS (AppKit).
import AppKit

final class Drawn: NSView {
    override func draw(_ r: NSRect) {
        NSColor.white.setFill(); bounds.fill()
        ("Gusts up to 38 knots" as NSString).draw(at: NSPoint(x: 24, y: 36), withAttributes: [.font: NSFont.systemFont(ofSize: 18), .foregroundColor: NSColor.black])
    }
}

final class Desk: NSObject, NSApplicationDelegate, NSTableViewDataSource, NSTableViewDelegate {
    let window = NSWindow(contentRect: NSRect(x: 60, y: 200, width: 520, height: 440), styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
    let said = NSTextField(labelWithString: "Nothing yet"), vessel = NSTextField(), berth = NSPopUpButton(), night = NSButton(checkboxWithTitle: "Overnight", target: nil, action: nil), ships = NSTableView()

    func put(_ v: NSView, _ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) { v.frame = NSRect(x: x, y: 440 - y - h, width: w, height: h); window.contentView!.addSubview(v) }
    func applicationDidFinishLaunching(_: Notification) {
        if CommandLine.arguments.contains("aside") {
            // The program the user is in, beside the other one.
            window.title = "Front window"; vessel.setAccessibilityLabel("Notes"); put(vessel, 20, 46, 160, 24)
            window.setFrame(NSRect(x: 620, y: 200, width: 360, height: 472), display: true)
            window.makeKeyAndOrderFront(nil); NSApp.activate(ignoringOtherApps: true); window.makeFirstResponder(vessel)
            return
        }
        window.title = "Harbour window"
        put(said, 20, 14, 440, 20)
        put(NSTextField(labelWithString: "Vessel"), 20, 48, 60, 20); vessel.setAccessibilityLabel("Vessel"); put(vessel, 90, 46, 160, 24)
        put(NSTextField(labelWithString: "Berth"), 270, 48, 50, 20); berth.addItems(withTitles: ["12", "13", "14"]); berth.setAccessibilityLabel("Berth"); put(berth, 320, 44, 100, 28)
        put(night, 20, 80, 120, 22)
        put(NSButton(title: "Book", target: self, action: #selector(book)), 150, 76, 90, 32)
        let refund = NSButton(title: "Refund", target: nil, action: nil); refund.isEnabled = false; put(refund, 250, 76, 90, 32)
        let column = NSTableColumn(identifier: .init("name")); column.width = 260; ships.addTableColumn(column); ships.headerView = nil; ships.dataSource = self; ships.delegate = self; ships.setAccessibilityLabel("Ships")
        let scroll = NSScrollView(); scroll.documentView = ships; scroll.hasVerticalScroller = true; put(scroll, 20, 120, 300, 140)
        put(Drawn(), 20, 280, 440, 90)
        let bar = NSMenu(), first = NSMenuItem(), second = NSMenuItem(); bar.addItem(first); bar.addItem(second)
        first.submenu = NSMenu(title: "Harbour"); first.submenu!.addItem(withTitle: "Quit", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let tools = NSMenu(title: "Tools"); second.submenu = tools
        tools.addItem(withTitle: "Clear", action: #selector(clear), keyEquivalent: "k").target = self
        tools.addItem(withTitle: "Print", action: #selector(printed), keyEquivalent: "p").target = self
        NSApp.mainMenu = bar
        window.makeKeyAndOrderFront(nil); NSApp.activate(ignoringOtherApps: true)
    }
    @objc func book() { said.stringValue = "Booked \(vessel.stringValue) at \(berth.titleOfSelectedItem ?? "")" + (night.state == .on ? " overnight" : "") }
    @objc func clear() { said.stringValue = "Cleared" }
    @objc func printed() { said.stringValue = "Printed" }
    func numberOfRows(in _: NSTableView) -> Int { 60 }
    func tableView(_: NSTableView, viewFor _: NSTableColumn?, row: Int) -> NSView? { NSTextField(labelWithString: "Ship \(row + 1)") }
    func tableViewSelectionDidChange(_: Notification) { if ships.selectedRow >= 0 { said.stringValue = "Chose Ship \(ships.selectedRow + 1)" } }
}

let app = NSApplication.shared, desk = Desk()
app.setActivationPolicy(.regular); app.delegate = desk; app.run()
