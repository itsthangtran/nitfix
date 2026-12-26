// Real input and accessibility trees for the guest: drive <command> [arguments].
import AppKit
import CoreAudio

let args = Array(CommandLine.arguments.dropFirst())
let numbers = args.dropFirst().map { Double($0) ?? 0 }
let pointer = CGEvent(source: nil)!.location

func mouse(_ type: CGEventType, _ x: Double, _ y: Double, _ flags: CGEventFlags = []) {
    let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)!
    event.flags = flags
    event.post(tap: .cghidEventTap)
    usleep(30_000)
}
func click(_ flags: CGEventFlags = []) {
    for type in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] { mouse(type, numbers[0], numbers[1], flags) }
}
func value(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var found: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &found) == .success ? found : nil
}
func pair(_ element: AXUIElement, _ name: String) -> String {
    guard let found = value(element, name) else { return "" }
    var point = CGPoint.zero, size = CGSize.zero
    if AXValueGetValue(found as! AXValue, .cgPoint, &point) { return "\(Int(point.x)),\(Int(point.y))" }
    if AXValueGetValue(found as! AXValue, .cgSize, &size) { return "\(Int(size.width)),\(Int(size.height))" }
    return ""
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

/// Presses the first element whose description, title or identifier starts with the text, also off the screen.
func press(_ element: AXUIElement, _ text: String) -> Bool {
    if ["AXDescription", "AXTitle", "AXIdentifier"].contains(where: { (value(element, $0) as? String)?.hasPrefix(text) == true }),
       AXUIElementPerformAction(element, "AXPress" as CFString) == .success { return true }
    return (value(element, "AXChildren") as? [AXUIElement] ?? []).contains { press($0, text) }
}

func audio<T>(_ object: AudioObjectID, _ selector: AudioObjectPropertySelector, _ start: T) -> T {
    var address = AudioObjectPropertyAddress(mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: 0)
    var size = UInt32(MemoryLayout<T>.size), found = start
    AudioObjectGetPropertyData(object, &address, 0, nil, &size, &found)
    return found
}
let output = audio(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDefaultOutputDevice, AudioObjectID(0))

/// The loudest sample a device records in two seconds.
func listen(_ device: AudioObjectID) -> String {
    var callback: AudioDeviceIOProcID?, loudest: Float = 0, calls = 0
    AudioDeviceCreateIOProcIDWithBlock(&callback, device, nil) { _, input, _, _, _ in
        calls += 1
        for buffer in UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: input)) {
            let samples = UnsafeBufferPointer(start: buffer.mData?.assumingMemoryBound(to: Float.self), count: Int(buffer.mDataByteSize) / 4)
            loudest = samples.reduce(loudest) { max($0, abs($1)) }
        }
    }
    AudioDeviceStart(device, callback)
    sleep(2)
    AudioDeviceStop(device, callback)
    return calls == 0 ? "no sound data" : String(format: "%.4f", loudest)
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
case "hear": print(listen(AudioObjectID(numbers[0]))) // hear <id>: what a loopback device received
case "input": print(audio(audio(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDefaultInputDevice, AudioObjectID(0)), kAudioObjectPropertyName, "" as CFString))
case "record": // record <seconds>: keeps the microphone in use
    let input = audio(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDefaultInputDevice, AudioObjectID(0))
    var callback: AudioDeviceIOProcID?
    AudioDeviceCreateIOProcIDWithBlock(&callback, input, nil) { _, _, _, _, _ in }
    AudioDeviceStart(input, callback)
    sleep(UInt32(numbers[0]))
    AudioDeviceStop(input, callback)
case "typing-mute": // types ten letters; prints ms from the first key to mute, ms unmuted between keys, ms from the last key to unmute
    let input = audio(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDefaultInputDevice, AudioObjectID(0))
    func muted() -> Bool {
        var state = UInt32(0), size = UInt32(4)
        var address = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyMute, mScope: kAudioObjectPropertyScopeInput, mElement: 0)
        AudioObjectGetPropertyData(input, &address, 0, nil, &size, &state)
        return state == 1
    }
    func now() -> Int { Int(DispatchTime.now().uptimeNanoseconds / 1_000_000) }
    let start = now()
    var last = start, on = -1, gaps = 0
    for _ in 0..<10 {
        for down in [true, false] { CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)!.post(tap: .cghidEventTap) }
        last = now()
        while now() < last + 150 {
            usleep(10_000)
            if muted() { if on < 0 { on = now() - start } } else if on >= 0 { gaps += 10 }
        }
    }
    while muted() && now() < last + 5000 { usleep(10_000) }
    print(on, gaps, on < 0 ? -1 : now() - last)
case "input-muted": // mute switch and volume of the default input
    let input = audio(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDefaultInputDevice, AudioObjectID(0))
    var muted = UInt32(9), volume = Float(-1), size = UInt32(4)
    var address = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyMute, mScope: kAudioObjectPropertyScopeInput, mElement: 0)
    AudioObjectGetPropertyData(input, &address, 0, nil, &size, &muted)
    address.mSelector = kAudioDevicePropertyVolumeScalar
    AudioObjectGetPropertyData(input, &address, 0, nil, &size, &volume)
    print(muted == 9 ? "none" : "\(muted)", volume)
case "mute-changes": // mute-changes <seconds>: every state the default input goes through
    let input = audio(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDefaultInputDevice, AudioObjectID(0))
    let end = Date().addingTimeInterval(numbers[0])
    var seen: [UInt32] = []
    while Date() < end {
        var state = UInt32(9), size = UInt32(4)
        var address = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyMute, mScope: kAudioObjectPropertyScopeInput, mElement: 0)
        AudioObjectGetPropertyData(input, &address, 0, nil, &size, &state)
        if seen.last != state { seen.append(state) }
        usleep(3_000)
    }
    print(seen.map(String.init).joined(separator: " "))
case "hold-shift": // hold-shift <seconds>
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: 56, keyDown: down)!
        event.flags = down ? .maskShift : []
        event.post(tap: .cghidEventTap)
        if down { usleep(UInt32(numbers[0] * 1_000_000)) }
    }
case "set-output":
    var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultOutputDevice, mScope: kAudioObjectPropertyScopeGlobal, mElement: 0)
    var id = AudioObjectID(numbers[0])
    print(AudioObjectSetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, 4, &id))
    sleep(1)
case "click": click()
case "optclick": click(.maskAlternate)
case "move": mouse(.mouseMoved, numbers[0], numbers[1])
case "pointer": print(Int(pointer.x), Int(pointer.y))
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
case "press": // press <process name> <text>
    for app in NSWorkspace.shared.runningApplications where app.executableURL?.lastPathComponent == args[1] {
        if press(AXUIElementCreateApplication(app.processIdentifier), args[2]) { exit(0) }
    }
    exit(1)
case "tree": // tree <process name> [depth]: role|subrole|description|title|help|id|position|size|actions=value
    let limit = args.count > 2 ? Int(numbers[1]) : 9
    for app in NSWorkspace.shared.runningApplications where app.executableURL?.lastPathComponent == args[1] {
        let element = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(element, 2)
        print("# \(args[1]) \(app.processIdentifier)")
        let windows = value(element, "AXWindows") as? [AXUIElement] ?? []
        let others = (value(element, "AXChildren") as? [AXUIElement] ?? []).filter { !windows.contains($0) }
        let extras = value(element, "AXExtrasMenuBar").map { [$0 as! AXUIElement] } ?? []
        (windows + others.filter { args[1] == "ControlCenter" || value($0, "AXRole") as? String != "AXMenuBar" } + extras).forEach { dump($0, 0, limit) }
    }
case "level": // the loudest sample of all apps in two seconds; needs the audio capture permission
    let about = CATapDescription(stereoGlobalTapButExcludeProcesses: [])
    about.isPrivate = true
    var tap = AudioObjectID(0), device = AudioObjectID(0)
    guard AudioHardwareCreateProcessTap(about, &tap) == noErr else { print("no tap"); exit(1) }
    let parts: [String: Any] = [
        kAudioAggregateDeviceNameKey: "Level", kAudioAggregateDeviceUIDKey: "nitfix-level-\(getpid())", kAudioAggregateDeviceIsPrivateKey: true,
        kAudioAggregateDeviceTapListKey: [[kAudioSubTapUIDKey: about.uuid.uuidString, kAudioSubTapDriftCompensationKey: true]],
    ]
    guard AudioHardwareCreateAggregateDevice(parts as CFDictionary, &device) == noErr else { print("no device"); exit(1) }
    print(listen(device))
    AudioHardwareDestroyAggregateDevice(device)
    AudioHardwareDestroyProcessTap(tap)
case "locked": print((CGSessionCopyCurrentDictionary() as? [String: Any])?["CGSSessionScreenIsLocked"] as? Int ?? 0)
default: exit(2)
}
