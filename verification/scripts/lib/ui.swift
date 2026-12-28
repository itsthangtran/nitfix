// Drives the VM's screen the way a person does: reads windows and menus through accessibility,
// clicks and types through the window server. Runs inside the VM only.
import AppKit
import ApplicationServices
import Carbon.HIToolbox

func fail(_ text: String) -> Never {
    FileHandle.standardError.write(Data("ui: \(text)\n".utf8))
    exit(1)
}

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}
func text(_ element: AXUIElement, _ name: String) -> String {
    switch attribute(element, name) {
    case let value as String: value
    case let value as NSAttributedString: value.string
    case let value as NSNumber: value.stringValue
    default: ""
    }
}
func children(_ element: AXUIElement) -> [AXUIElement] { attribute(element, "AXChildren") as? [AXUIElement] ?? [] }
func frame(_ element: AXUIElement) -> CGRect? {
    guard let position = attribute(element, "AXPosition"), let size = attribute(element, "AXSize") else { return nil }
    var rect = CGRect.zero
    AXValueGetValue(position as! AXValue, .cgPoint, &rect.origin)
    AXValueGetValue(size as! AXValue, .cgSize, &rect.size)
    return rect
}
func app(_ name: String) -> AXUIElement {
    if let pid = Int32(name) { return AXUIElementCreateApplication(pid) }
    guard let found = NSWorkspace.shared.runningApplications.first(where: { $0.bundleIdentifier == name || $0.localizedName == name }) else {
        fail("\(name) is not running")
    }
    return AXUIElementCreateApplication(found.processIdentifier)
}

func label(_ element: AXUIElement) -> String {
    for name in ["AXTitle", "AXDescription", "AXValue"] {
        let found = text(element, name)
        if !found.isEmpty { return found }
    }
    return ""
}

func dump(_ element: AXUIElement, _ depth: Int, _ indent: String = "") {
    let place = frame(element).map { "\(Int($0.minX)),\(Int($0.minY)) \(Int($0.width))x\(Int($0.height))" } ?? "-"
    var line = "\(indent)\(text(element, "AXRole")) [\(place)]"
    for name in ["AXIdentifier", "AXTitle", "AXDescription", "AXValue", "AXSubrole"] {
        let found = text(element, name).prefix(300)
        if !found.isEmpty { line += " \(name.dropFirst(2).lowercased())=\(String(found).debugDescription)" }
    }
    if text(element, "AXSelected") == "1" { line += " selected" }
    if text(element, "AXEnabled") == "0" { line += " disabled" }
    print(line)
    if depth > 0 { children(element).forEach { dump($0, depth - 1, indent + "  ") } }
}

func find(_ element: AXUIElement, _ depth: Int = 40, _ test: (AXUIElement) -> Bool) -> AXUIElement? {
    if test(element) { return element }
    guard depth > 0 else { return nil }
    for child in children(element) { if let found = find(child, depth - 1, test) { return found } }
    return nil
}

func wait<T>(_ seconds: Double, _ look: () -> T?) -> T? {
    let end = Date().addingTimeInterval(seconds)
    while true {
        if let found = look() { return found }
        if Date() > end { return nil }
        usleep(50_000)
    }
}

func post(_ type: CGEventType, _ at: CGPoint, _ button: CGMouseButton = .left) {
    let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: button)!
    event.setIntegerValueField(.mouseEventClickState, value: 1)
    event.flags = []
    event.post(tap: .cghidEventTap)
    usleep(30_000)
}
func move(_ to: CGPoint) {
    // Menus follow real movement, so go there in steps.
    let from = CGEvent(source: nil)!.location
    for step in 1...6 {
        let part = CGFloat(step) / 6
        post(.mouseMoved, CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part))
    }
}
/// How long a person holds the button.
let hold = UInt32(ProcessInfo.processInfo.environment["HOLD_MS"] ?? "80")! * 1000
func click(_ at: CGPoint, right: Bool = false) {
    post(.mouseMoved, at)
    post(right ? .rightMouseDown : .leftMouseDown, at, right ? .right : .left)
    usleep(hold)
    post(right ? .rightMouseUp : .leftMouseUp, at, right ? .right : .left)
}
func center(_ element: AXUIElement) -> CGPoint {
    guard let rect = frame(element), rect.width > 0 else { fail("\(label(element)) has no place on screen") }
    return CGPoint(x: rect.midX, y: rect.midY)
}

func flags(_ names: String) -> CGEventFlags {
    var all: CGEventFlags = []
    for name in names.split(separator: "+") {
        switch name {
        case "cmd": all.insert(.maskCommand)
        case "shift": all.insert(.maskShift)
        case "alt": all.insert(.maskAlternate)
        case "ctrl": all.insert(.maskControl)
        case "none": break
        default: fail("unknown modifier \(name)")
        }
    }
    return all
}
func typeText(_ text: String) {
    for unit in text.utf16 {
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)!
            var one = unit
            event.keyboardSetUnicodeString(stringLength: 1, unicodeString: &one)
            event.flags = [] // or it inherits Command from the key before
            event.post(tap: .cghidEventTap)
            usleep(12_000)
        }
    }
}

func key(_ code: CGKeyCode, _ mods: CGEventFlags) {
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
        event.flags = mods
        event.post(tap: .cghidEventTap)
        usleep(20_000)
    }
}

func modifier(_ code: CGKeyCode, _ flag: CGEventFlags) {
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
        event.flags = down ? flag : []
        event.post(tap: .cghidEventTap)
        usleep(40_000)
    }
}

/// The open context menu. Finder hangs it on the clicked view, other apps on the application.
/// The menu under a point, for the times the app's own tree does not list its open menu.
func menuAt(_ point: CGPoint) -> AXUIElement? {
    var hit: AXUIElement?
    AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(point.x), Float(point.y), &hit)
    while let element = hit, text(element, "AXRole") != "AXMenu" { hit = attribute(element, "AXParent").map { $0 as! AXUIElement } }
    return hit
}

func openMenu(_ root: AXUIElement) -> AXUIElement? {
    // Menu bar menus are always in the tree, so skip that branch.
    func look(_ element: AXUIElement, _ depth: Int) -> AXUIElement? {
        let role = text(element, "AXRole")
        // Toolbar buttons carry closed menus, which have no size.
        if role == "AXMenu" { return (frame(element)?.width ?? 0) > 0 && !children(element).isEmpty ? element : nil }
        if role == "AXMenuBar" || depth == 0 { return nil }
        for child in children(element) { if let found = look(child, depth - 1) { return found } }
        return nil
    }
    return look(root, 12)
}
/// Rows a person sees. A variant that replaces a row while Option is held names that row.
func visible(_ menu: AXUIElement) -> [AXUIElement] {
    children(menu).filter { item in attribute(item, "AXMenuItemPrimaryUIElement").map { CFEqual($0, item) } ?? true }
}
func rows(_ menu: AXUIElement) -> [[String: Any]] {
    visible(menu).compactMap { item in
        let title = label(item)
        guard !title.isEmpty else { return nil }
        var row: [String: Any] = ["title": title]
        if text(item, "AXEnabled") == "0" { row["disabled"] = true }
        if !text(item, "AXMenuItemMarkChar").isEmpty { row["checked"] = true }
        if let sub = children(item).first { row["children"] = rows(sub) }
        return row
    }
}
func show(_ value: Any) {
    print(String(decoding: try! JSONSerialization.data(withJSONObject: value, options: [.withoutEscapingSlashes]), as: UTF8.self))
}

/// Walks a menu by title with the mouse and clicks the last one. A title that ends in `*` is a prefix.
/// Scrolls a menu that is taller than the screen until the row can be clicked.
func scroll(to item: AXUIElement, in menu: AXUIElement) {
    guard let place = frame(menu), let last = children(menu).last.flatMap(frame), last.maxY > place.maxY + 6 else { return }
    let bottom = place.maxY - 40 // the last 24 points show the scroll arrow
    for _ in 0..<40 where center(item).y > bottom {
        move(CGPoint(x: place.midX, y: place.midY))
        CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: -40, wheel2: 0, wheel3: 0)!.post(tap: .cghidEventTap)
        usleep(60_000)
    }
    FileHandle.standardError.write("row at \(center(item)), menu \(frame(menu) ?? .zero), bottom \(bottom)\n".data(using: .utf8)!)
}

/// A menu fades for about a quarter of a second. A click before it is gone can close the next menu as well.
func waitUntilClosed(_ menu: AXUIElement) {
    _ = wait(2) { (frame(menu)?.width ?? 0) == 0 ? true : nil }
}

func choose(_ start: AXUIElement, _ path: [String]) {
    var menu = start
    for (index, wanted) in path.enumerated() {
        let item = wait(2.5) { () -> AXUIElement? in
            visible(menu).first { wanted.hasSuffix("*") ? label($0).hasPrefix(wanted.dropLast()) : label($0) == wanted }
        }
        guard let item else {
            show(rows(menu))
            key(53, []); key(53, [])
            fail("no menu row \(wanted)")
        }
        var spot = center(item)
        if index == path.count - 1 { scroll(to: item, in: menu); spot = center(item) }
        move(spot)
        usleep(150_000)
        if index == path.count - 1 {
            click(spot)
            waitUntilClosed(start)
        } else {
            guard let sub = wait(3, { children(item).first.flatMap { children($0).isEmpty || (frame($0)?.width ?? 0) == 0 ? nil : $0 } }) else {
                key(53, []); fail("\(wanted) did not open")
            }
            menu = sub
            usleep(300_000)
            // Go straight across first, so the pointer does not leave the parent row.
            if let first = children(sub).first, let place = frame(first) { move(CGPoint(x: place.minX + 20, y: spot.y)) }
        }
    }
}

let words = Array(CommandLine.arguments.dropFirst())
guard let command = words.first else { fail("no command") }
func word(_ index: Int) -> String { words.count > index ? words[index] : { fail("\(command) needs more arguments") }() }
func number(_ index: Int) -> CGFloat { CGFloat(Double(word(index)) ?? { fail("\(word(index)) is not a number") }()) }

switch command {
case "dump": // dump <app> [depth]
    dump(app(word(1)), words.count > 2 ? Int(word(2))! : 40)
case "windows": // windows <app>
    show((attribute(app(word(1)), "AXWindows") as? [AXUIElement] ?? []).map { window -> [String: Any] in
        ["title": text(window, "AXTitle"), "x": frame(window)?.minX ?? 0, "y": frame(window)?.minY ?? 0, "w": frame(window)?.width ?? 0, "h": frame(window)?.height ?? 0]
    })
case "texts": // texts <app>: every label in its windows
    var all: [String] = []
    for window in attribute(app(word(1)), "AXWindows") as? [AXUIElement] ?? [] {
        _ = find(window) { let found = label($0); if !found.isEmpty { all.append(found) }; return false }
    }
    show(all)
case "press": // press <app> <id or label> [role]: a real click on its center
    let root = app(word(1)), wanted = word(2), role = words.count > 3 ? word(3) : ""
    let found = wait(5) { () -> AXUIElement? in
        for window in attribute(root, "AXWindows") as? [AXUIElement] ?? [] {
            if let hit = find(window, 40, { (text($0, "AXIdentifier") == wanted || label($0) == wanted) && (role.isEmpty || text($0, "AXRole") == role) }) { return hit }
        }
        return nil
    }
    guard let found else { fail("\(wanted) is not in a window of \(word(1))") }
    click(center(found))
case "value": // value <app> <id>
    guard let found = find(app(word(1)), 40, { text($0, "AXIdentifier") == word(2) }) else { fail("no \(word(2))") }
    print(text(found, "AXValue"))
case "click":
    click(CGPoint(x: number(1), y: number(2)))
case "key": // key <code> [cmd+shift]
    key(CGKeyCode(number(1)), words.count > 2 ? flags(word(2)) : [])
case "type":
    typeText(word(1))
case "context": // context <app> <x> <y> [title]: right click there and list the menu, or click a row
    let root = app(word(1))
    click(CGPoint(x: number(2), y: number(3)), right: true)
    guard let menu = wait(6, { openMenu(root) ?? menuAt(CGPoint(x: number(2) + 12, y: number(3) + 12)) }) else { fail("no context menu opened") }
    if words.count > 4 { choose(menu, [word(4)]); break }
    usleep(500_000)
    show(rows(menu))
    key(53, [])
    waitUntilClosed(menu)
case "item": // item <app> <id>: clicks a menu bar item of an app that has several
    guard let bar = attribute(app(word(1)), "AXExtrasMenuBar"), let found = find(bar as! AXUIElement, 4, { text($0, "AXIdentifier") == word(2) }) else { fail("no \(word(2)) in the menu bar") }
    click(center(found))
case "tray": // tray <app> [title...]
    let root = app(word(1))
    guard let bar = attribute(root, "AXExtrasMenuBar"), let top = children(bar as! AXUIElement).first else { fail("no menu bar icon") }
    click(center(top))
    guard let menu = wait(3, { children(top).first.flatMap { (frame($0)?.width ?? 0) == 0 ? nil : $0 } }) else { fail("the menu did not open") }
    usleep(300_000)
    if words.count > 2 { choose(menu, Array(words[2...])) } else { show(rows(menu)); key(53, []); waitUntilClosed(menu) }
case "scroll": // scroll <x> <y> <points>: positive shows what is further down
    move(CGPoint(x: number(1), y: number(2)))
    usleep(100_000)
    CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: Int32(-number(3)), wheel2: 0, wheel3: 0)!.post(tap: .cghidEventTap)
case "commands": // commands <times> [gap ms]: presses Command alone
    for _ in 0..<Int(number(1)) {
        modifier(55, .maskCommand)
        usleep(UInt32(words.count > 2 ? number(2) : 100) * 1000)
    }
case "down", "up": // down <code> [cmd] [repeat]: one half of a key press
    let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(number(1)), keyDown: command == "down")!
    event.flags = words.count > 2 ? flags(word(2)) : []
    event.setIntegerValueField(.keyboardEventAutorepeat, value: words.count > 3 ? 1 : 0)
    event.post(tap: .cghidEventTap)
case "media": // media <code>: a volume or brightness key
    for state in [0xA, 0xB] {
        NSEvent.otherEvent(with: .systemDefined, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, subtype: 8, data1: Int(number(1)) << 16 | state << 8, data2: -1)!
            .cgEvent!.post(tap: .cghidEventTap)
        usleep(50_000)
    }
case "gestures": // posts an empty event of each trackpad type
    for type in [18, 19, 20, 29, 30, 31, 32, 33, 34] as [UInt32] {
        let event = CGEvent(source: nil)!
        event.type = CGEventType(rawValue: type)!
        event.post(tap: .cghidEventTap)
        usleep(10_000)
    }
case "listen": // listen <seconds>: the event types that get past every other tap
    let seen = NSCountedSet()
    let port = CGEvent.tapCreate(tap: .cgSessionEventTap, place: .tailAppendEventTap, options: .listenOnly, eventsOfInterest: ~0, callback: { _, type, event, seen in
        Unmanaged<NSCountedSet>.fromOpaque(seen!).takeUnretainedValue().add(type.rawValue)
        return Unmanaged.passUnretained(event)
    }, userInfo: Unmanaged.passUnretained(seen).toOpaque())!
    CFRunLoopAddSource(CFRunLoopGetCurrent(), CFMachPortCreateRunLoopSource(nil, port, 0), .defaultMode)
    print("listening")
    fflush(stdout)
    CFRunLoopRunInMode(.defaultMode, number(1), false)
    show(seen.map { ["title": "\($0)", "count": seen.count(for: $0)] })
case "covers": // covers <app>: its windows above the menu bar
    let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as! [[String: Any]]
    show(windows.filter { $0["kCGWindowOwnerName"] as? String == word(1) && ($0["kCGWindowLayer"] as! Int) >= Int(CGShieldingWindowLevel()) }
        .map { ["title": "cover", "at": $0["kCGWindowBounds"]!] })
case "visible": // visible <process>: its windows on the screen, apart from menu bar icons
    let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as! [[String: Any]]
    show(windows.filter { $0["kCGWindowOwnerName"] as? String == word(1) && ($0["kCGWindowAlpha"] as! Double) > 0 && ($0["kCGWindowBounds"] as! [String: Double])["Height"]! > 40 }
        .map { ["title": "window", "at": $0["kCGWindowBounds"]!] })
case "screens":
    show(NSScreen.screens.map { ["title": "screen", "w": $0.frame.width, "h": $0.frame.height] })
case "pointer":
    let at = CGEvent(source: nil)!.location
    print("\(Int(at.x)),\(Int(at.y))")
case "secure": // secure <seconds>: hides typing from other apps, as a password field does
    EnableSecureEventInput()
    print("secure")
    fflush(stdout)
    usleep(UInt32(number(1) * 1_000_000))
case "front":
    print(NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "")
default:
    fail("unknown command \(command)")
}
