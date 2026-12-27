// A calm hand for the clips: hand <glide|click|drag> <x> <y> [<x> <y>] [ms]
import CoreGraphics
import Foundation

let words = Array(CommandLine.arguments.dropFirst())
func number(_ index: Int, _ usual: Double = 0) -> Double { words.count > index ? Double(words[index]) ?? usual : usual }
func post(_ type: CGEventType, _ at: CGPoint) {
    let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: .left)
    if type != .mouseMoved { event?.setIntegerValueField(.mouseEventClickState, value: 1) }
    event?.flags = [] // Command of a shortcut just pressed would make this a Command-click.
    event?.post(tap: .cghidEventTap)
}
/// Starts and ends slowly, like a person.
func travel(_ to: CGPoint, _ type: CGEventType, _ ms: Double) {
    let from = CGEvent(source: nil)!.location
    let start = Date()
    var t = 0.0
    while t < 1 {
        t = min(1, Date().timeIntervalSince(start) * 1000 / max(ms, 1))
        let part = t * t * (3 - 2 * t)
        post(type, CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part))
        usleep(8_000)
    }
}
let to = CGPoint(x: number(1), y: number(2))
switch words.first {
case "glide": travel(to, .mouseMoved, number(3, 600))
case "click":
    travel(to, .mouseMoved, number(3, 600))
    usleep(120_000)
    post(.leftMouseDown, to)
    usleep(80_000)
    post(.leftMouseUp, to)
case "drag":
    travel(to, .mouseMoved, 500)
    usleep(200_000)
    post(.leftMouseDown, to)
    usleep(100_000)
    let end = CGPoint(x: number(3), y: number(4))
    travel(end, .leftMouseDragged, number(5, 1100))
    usleep(250_000)
    post(.leftMouseUp, end)
default: exit(2)
}
