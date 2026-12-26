// Real input and accessibility trees for the guest: drive <command> [arguments].
import AppKit
import CoreAudio

let args = Array(CommandLine.arguments.dropFirst())
let numbers = args.dropFirst().map { Double($0) ?? 0 }

func mouse(_ type: CGEventType, _ x: Double, _ y: Double) {
    let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)!
    event.flags = []
    event.post(tap: .cghidEventTap)
    usleep(30_000)
}
func value(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var found: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &found) == .success ? found : nil
}
/// A position or size as "a,b". Empty when an element that is going away reports none or an infinite one.
func pair(_ element: AXUIElement, _ name: String) -> String {
    guard let found = value(element, name), CFGetTypeID(found) == AXValueGetTypeID() else { return "" }
    var point = CGPoint.zero, size = CGSize.zero
    if !AXValueGetValue(found as! AXValue, .cgPoint, &point) {
        guard AXValueGetValue(found as! AXValue, .cgSize, &size) else { return "" }
        point = CGPoint(x: size.width, y: size.height)
    }
    guard let first = Int(exactly: point.x.rounded()), let second = Int(exactly: point.y.rounded()) else { return "" }
    return "\(first),\(second)"
}
var left = 1500
func dump(_ element: AXUIElement, _ depth: Int, _ limit: Int) {
    left -= 1
    guard left > 0 else { return }
    let texts = ["AXRole", "AXSubrole", "AXDescription", "AXTitle", "AXHelp", "AXIdentifier"].map { value(element, $0) as? String ?? "" }
    var actions: CFArray?
    AXUIElementCopyActionNames(element, &actions)
    let named = ((actions as? [String]) ?? []).map { $0.split(separator: "\n").first.map(String.init) ?? "" }.joined(separator: ",")
    let state = (value(element, "AXValue") as? NSNumber).map { "=\($0)" } ?? (value(element, "AXValue") as? String).map { "=" + $0.prefix(60) } ?? ""
    print(String(repeating: "  ", count: depth) + (texts + [pair(element, "AXPosition"), pair(element, "AXSize"), named + state]).joined(separator: "|"))
    guard depth < limit, texts[0] != "AXTextArea", texts[0] != "AXOutline" else { return }
    (value(element, "AXChildren") as? [AXUIElement] ?? []).forEach { dump($0, depth + 1, limit) }
}

func audio<T>(_ object: AudioObjectID, _ selector: AudioObjectPropertySelector, _ start: T) -> T {
    var address = AudioObjectPropertyAddress(mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: 0)
    var size = UInt32(MemoryLayout<T>.size), found = start
    AudioObjectGetPropertyData(object, &address, 0, nil, &size, &found)
    return found
}
let output = audio(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDefaultOutputDevice, AudioObjectID(0))
let input = audio(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDefaultInputDevice, AudioObjectID(0))
/// The mute switch of the default input, 9 without one.
func muted() -> UInt32 {
    var state = UInt32(9), size = UInt32(4)
    var address = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyMute, mScope: kAudioObjectPropertyScopeInput, mElement: 0)
    AudioObjectGetPropertyData(input, &address, 0, nil, &size, &state)
    return state
}

switch args.first {
case "output": print(audio(output, kAudioObjectPropertyName, "" as CFString))
case "second-output": // a second device that plays through the first
    var made = AudioObjectID(0)
    let parts = [[kAudioSubDeviceUIDKey: audio(output, kAudioDevicePropertyDeviceUID, "" as CFString)]]
    let about: [String: Any] = [kAudioAggregateDeviceNameKey: "Second Output", kAudioAggregateDeviceUIDKey: "nitfix-second-\(getpid())", kAudioAggregateDeviceSubDeviceListKey: parts]
    print(AudioHardwareCreateAggregateDevice(about as CFDictionary, &made), made)
    sleep(1)
case "remove-output":
    print(AudioHardwareDestroyAggregateDevice(AudioObjectID(numbers[0])))
    sleep(1)
case "outputs": // every device as "id name", and the default first
    var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDevices, mScope: kAudioObjectPropertyScopeGlobal, mElement: 0)
    var ids = [AudioObjectID](repeating: 0, count: 32), size = UInt32(128)
    AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &ids)
    print("default \(output)")
    for id in ids.prefix(Int(size) / 4) { print(id, audio(id, kAudioObjectPropertyName, "" as CFString)) }
case "input": print(audio(input, kAudioObjectPropertyName, "" as CFString))
case "input-muted": print(muted())
case "mute-changes": // mute-changes <seconds>: every state the default input goes through
    let end = Date().addingTimeInterval(numbers[0])
    var seen: [UInt32] = []
    while Date() < end {
        let state = muted()
        if seen.last != state { seen.append(state) }
        usleep(3_000)
    }
    print(seen.map(String.init).joined(separator: " "))
case "set-output":
    var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultOutputDevice, mScope: kAudioObjectPropertyScopeGlobal, mElement: 0)
    var id = AudioObjectID(numbers[0])
    print(AudioObjectSetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, 4, &id))
    sleep(1)
case "click": for type in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] { mouse(type, numbers[0], numbers[1]) }
case "move": mouse(.mouseMoved, numbers[0], numbers[1])
case "drag":
    let (x1, y1, x2, y2) = (numbers[0], numbers[1], numbers[2], numbers[3])
    mouse(.mouseMoved, x1, y1)
    mouse(.leftMouseDown, x1, y1)
    for step in 1...10 { mouse(.leftMouseDragged, x1 + (x2 - x1) * Double(step) / 10, y1 + (y2 - y1) * Double(step) / 10) }
    mouse(.leftMouseUp, x2, y2)
case "key":
    let known: [String: CGEventFlags] = ["cmd": .maskCommand, "shift": .maskShift, "opt": .maskAlternate, "ctrl": .maskControl]
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(numbers[0]), keyDown: down)!
        event.flags = args.dropFirst(2).reduce(into: []) { flags, name in flags.formUnion(known[name] ?? []) }
        event.post(tap: .cghidEventTap)
        usleep(20_000)
    }
case "media":
    for state in [0xA, 0xB] {
        let event = NSEvent.otherEvent(with: .systemDefined, location: .zero, modifierFlags: .init(rawValue: UInt(state << 8)), timestamp: 0,
            windowNumber: 0, context: nil, subtype: 8, data1: (Int(numbers[0]) << 16) | (state << 8), data2: -1)
        event?.cgEvent?.post(tap: .cghidEventTap)
        usleep(30_000)
    }
case "tree": // tree <process name> [depth]: role|subrole|description|title|help|id|position|size|actions=value
    let limit = args.count > 2 ? Int(numbers[1]) : 9
    for app in NSWorkspace.shared.runningApplications where app.executableURL?.lastPathComponent == args[1] {
        let element = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(element, 2)
        print("# \(args[1]) \(app.processIdentifier)")
        let windows = value(element, "AXWindows") as? [AXUIElement] ?? []
        let others = (value(element, "AXChildren") as? [AXUIElement] ?? []).filter { !windows.contains($0) }
        let extras = value(element, "AXExtrasMenuBar").flatMap { CFGetTypeID($0) == AXUIElementGetTypeID() ? [$0 as! AXUIElement] : nil } ?? []
        (windows + others.filter { args[1] == "ControlCenter" || value($0, "AXRole") as? String != "AXMenuBar" } + extras).forEach { dump($0, 0, limit) }
    }
default: exit(2)
}
