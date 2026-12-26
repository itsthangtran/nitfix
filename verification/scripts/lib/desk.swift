// Reads windows, the Dock and Spaces, and posts mouse buttons and key chords at
// the HID level. Runs inside the VM only. Every reader prints one line of JSON.
import AppKit
import ApplicationServices

func fail(_ text: String) -> Never {
    FileHandle.standardError.write(Data("desk: \(text)\n".utf8))
    exit(1)
}
func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}
func text(_ element: AXUIElement, _ name: String) -> String { attribute(element, name) as? String ?? "" }
func flag(_ element: AXUIElement, _ name: String) -> Bool { attribute(element, name) as? Bool ?? false }
func children(_ element: AXUIElement) -> [AXUIElement] { attribute(element, "AXChildren") as? [AXUIElement] ?? [] }
func frame(_ element: AXUIElement) -> CGRect {
    var rect = CGRect.zero
    if let position = attribute(element, "AXPosition"), let size = attribute(element, "AXSize") {
        AXValueGetValue(position as! AXValue, .cgPoint, &rect.origin)
        AXValueGetValue(size as! AXValue, .cgSize, &rect.size)
    }
    return rect
}
func list(_ rect: CGRect) -> [Double] { [rect.minX, rect.minY, rect.width, rect.height].map(Double.init) }
func show(_ value: Any) { print(String(decoding: try! JSONSerialization.data(withJSONObject: value, options: [.withoutEscapingSlashes, .fragmentsAllowed]), as: UTF8.self)) }
func running(_ bundle: String) -> NSRunningApplication? { NSRunningApplication.runningApplications(withBundleIdentifier: bundle).first }
func root(_ bundle: String) -> AXUIElement {
    guard let app = running(bundle) else { fail("\(bundle) is not running") }
    return AXUIElementCreateApplication(app.processIdentifier)
}
func windows(_ bundle: String) -> [AXUIElement] {
    (attribute(root(bundle), "AXWindows") as? [AXUIElement] ?? []).filter { text($0, "AXSubrole") == "AXStandardWindow" || flag($0, "AXMinimized") }
}
func window(_ bundle: String, _ title: String) -> AXUIElement {
    guard let found = windows(bundle).first(where: { text($0, "AXTitle").hasPrefix(title) }) else { fail("no window \(title)") }
    return found
}

/// The Spaces bars of Mission Control. None while it is closed.
func bars() -> [AXUIElement] {
    children(root("com.apple.WindowManager")).flatMap(children).filter { text($0, "AXIdentifier") == "mc.spaces" }
}

let words = Array(CommandLine.arguments.dropFirst())
func word(_ index: Int) -> String { words.count > index ? words[index] : { fail("more arguments, please") }() }
func number(_ index: Int) -> Double { Double(word(index)) ?? { fail("\(word(index)) is not a number") }() }

func flags(_ names: String) -> CGEventFlags {
    var all: CGEventFlags = []
    for name in names.split(separator: "+") {
        switch name {
        case "cmd": all.insert(.maskCommand)
        case "shift": all.insert(.maskShift)
        case "alt": all.insert(.maskAlternate)
        case "ctrl": all.insert(.maskControl)
        default: break
        }
    }
    return all
}
func post(_ event: CGEvent?, _ pause: UInt32 = 20_000) { event?.post(tap: .cghidEventTap); usleep(pause) }
func pointer() -> CGPoint { CGEvent(source: nil)!.location }
func move(_ to: CGPoint) {
    let from = pointer()
    for step in 1...8 {
        let part = CGFloat(step) / 8
        post(CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part), mouseButton: .left), 12_000)
    }
}
func button(_ down: Bool, _ at: CGPoint, _ mods: CGEventFlags) {
    let event = CGEvent(mouseEventSource: nil, mouseType: down ? .leftMouseDown : .leftMouseUp, mouseCursorPosition: at, mouseButton: .left)
    event?.flags = mods
    event?.setIntegerValueField(.mouseEventClickState, value: 1)
    post(event)
}

/// Copied into a test bundle, this file is an app with one window. Info.plist decides whether it has a Dock icon.
if Bundle.main.bundleIdentifier?.hasPrefix("test.") == true {
    let app = NSApplication.shared, menu = NSMenu(), item = NSMenuItem(), inner = NSMenu()
    inner.addItem(withTitle: "Close", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
    item.submenu = inner
    menu.addItem(item)
    app.mainMenu = menu
    let window = NSWindow(contentRect: NSRect(x: 200, y: 300, width: 400, height: 220), styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
    window.title = "Test"
    window.isReleasedWhenClosed = false
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps: true)
    app.run()
}

switch words.first ?? "" {
case "layers": // every window on screen, with layer and owner
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], 0) as? [[String: Any]] ?? []
    show(all.map { [$0["kCGWindowOwnerName"] ?? "", $0["kCGWindowLayer"] ?? 0, $0["kCGWindowNumber"] ?? 0] })
case "ax": // ax <bundle>: its standard windows, minimized ones too
    show(windows(word(1)).map { ["title": text($0, "AXTitle"), "minimized": flag($0, "AXMinimized"), "full": flag($0, "AXFullScreen"), "frame": list(frame($0))] as [String: Any] })
case "app": // app <bundle>: running and hidden
    let app = running(word(1))
    show(["running": app != nil, "hidden": app?.isHidden ?? false, "pid": Int(app?.processIdentifier ?? 0)])
case "front": print(NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "")
case "alert": // shows a system alert, whose window has a wide clear margin
    CFUserNotificationDisplayNotice(0, 1, nil, nil, nil, "Test alert" as CFString, String(repeating: "Some text to make it tall. ", count: 12) as CFString, "OK" as CFString)
case "place": // place <bundle> <title> <x> <y> <w> <h>
    let target = window(word(1), word(2))
    var origin = CGPoint(x: number(3), y: number(4)), size = CGSize(width: number(5), height: number(6))
    AXUIElementSetAttributeValue(target, "AXPosition" as CFString, AXValueCreate(.cgPoint, &origin)!)
    AXUIElementSetAttributeValue(target, "AXSize" as CFString, AXValueCreate(.cgSize, &size)!)
case "minimize": // minimize <bundle> <title> <1|0>
    AXUIElementSetAttributeValue(window(word(1), word(2)), "AXMinimized" as CFString, (word(3) == "1") as CFBoolean)
case "close": // close <bundle>: every window
    for one in attribute(root(word(1)), "AXWindows") as? [AXUIElement] ?? [] {
        if let found = attribute(one, "AXCloseButton") { AXUIElementPerformAction(found as! AXUIElement, "AXPress" as CFString) }
    }
case "activate": running(word(1))?.activate(options: [.activateAllWindows])
case "button": // button <bundle> <title> <Close|Minimize|Zoom>: its center
    guard let found = attribute(window(word(1), word(2)), "AX\(word(3))Button") else { fail("no such button") }
    let place = frame(found as! AXUIElement)
    show([place.midX, place.midY])
case "dock":
    let lists = children(root("com.apple.dock")).filter { text($0, "AXRole") == "AXList" }
    show(lists.flatMap(children).map { item -> [String: Any] in
        ["title": text(item, "AXTitle"), "frame": list(frame(item)), "menu": children(item).contains { text($0, "AXRole") == "AXMenu" }]
    })
case "mission": show(!bars().isEmpty) // whether Mission Control is open
case "newspace":
    guard let add = bars().flatMap(children).first(where: { text($0, "AXIdentifier") == "mc.spaces.add" }) else { fail("no add button") }
    AXUIElementPerformAction(add, "AXPress" as CFString)
case "dropspace": // removes the last Space
    guard let last = bars().flatMap(children).filter({ text($0, "AXIdentifier") == "mc.spaces.list" }).flatMap(children).last else { fail("no Spaces") }
    AXUIElementPerformAction(last, "AXRemoveDesktop" as CFString)
case "spaces":
    typealias Main = @convention(c) () -> Int32
    typealias Copy = @convention(c) (Int32) -> Unmanaged<CFArray>
    let library = dlopen("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight", RTLD_NOW)
    let main = unsafeBitCast(dlsym(library, "SLSMainConnectionID"), to: Main.self), copy = unsafeBitCast(dlsym(library, "SLSCopyManagedDisplaySpaces"), to: Copy.self)
    let display = (copy(main()).takeRetainedValue() as! [[String: Any]])[0]
    let id = { (space: Any?) in (space as? [String: Any])?["ManagedSpaceID"] as? Int ?? 0 }
    show(["current": id(display["Current Space"]), "all": (display["Spaces"] as! [Any]).map(id)])
case "notify": // notify <name>: asks the Dock, such as com.apple.expose.awake
    typealias Send = @convention(c) (CFString, Int32) -> Int32
    unsafeBitCast(dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CoreDockSendNotification"), to: Send.self)(word(1) as CFString, 0)
case "move": move(CGPoint(x: number(1), y: number(2)))
case "click": // click <x> <y> [mods] [hold ms]
    let at = CGPoint(x: number(1), y: number(2)), mods = words.count > 3 ? flags(word(3)) : []
    move(at)
    button(true, at, mods)
    usleep(words.count > 4 ? UInt32(number(4) * 1000) : 70_000)
    button(false, at, mods)
case "drag": // drag <x> <y> <x> <y>
    let from = CGPoint(x: number(1), y: number(2)), to = CGPoint(x: number(3), y: number(4))
    move(from)
    button(true, from, [])
    for step in 1...30 {
        let part = CGFloat(step) / 30
        post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseDragged, mouseCursorPosition: CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part), mouseButton: .left), 25_000)
    }
    usleep(500_000)
    button(false, to, [])
case "keys": // keys <step...>: cmd down/up is `cmd+` and `cmd-`, 12 a press, 12+ and 12- its halves, wait300 a pause
    let modifiers: [String: (CGKeyCode, CGEventFlags)] = ["cmd": (55, .maskCommand), "shift": (56, .maskShift), "alt": (58, .maskAlternate), "ctrl": (59, .maskControl)]
    var held: CGEventFlags = []
    func press(_ code: CGKeyCode, _ down: Bool) {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
        // The system's own shortcuts compare the flags that arrow keys carry on a real keyboard.
        event?.flags = (123...126).contains(code) ? held.union([.maskSecondaryFn, .maskNumericPad]) : held
        post(event)
    }
    for step in words.dropFirst() {
        let name = String(step.trimmingCharacters(in: ["+", "-"]))
        if step.hasPrefix("wait") {
            usleep(UInt32(step.dropFirst(4))! * 1000)
        } else if let (code, mask) = modifiers[name] {
            if step.hasSuffix("+") { held.insert(mask) } else { held.remove(mask) }
            let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: step.hasSuffix("+"))
            event?.type = .flagsChanged
            event?.flags = held
            post(event, 40_000)
        } else {
            guard let code = CGKeyCode(name) else { fail("what is \(step)?") }
            if !step.hasSuffix("-") { press(code, true) }
            if !step.hasSuffix("+") { press(code, false) }
        }
    }
default: fail("unknown command")
}
