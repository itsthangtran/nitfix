import AppKit
import SwiftUI

/// Shows the shortcut of an action and records a new one. Escape stops, Delete clears.
struct ShortcutRecorder: View {
    let feature: Feature
    @State private var monitor: Any?
    @State private var hovering = false

    var body: some View {
        button
            .accessibilityLabel("Shortcut for \(feature.title): \(label)")
            .accessibilityIdentifier("hotkey-\(feature.id)")
            .onHover { hovering = $0 }
            .help("Click, then press the keys. Delete removes the shortcut.")
            .onDisappear(perform: stop)
            .onReceive(NotificationCenter.default.publisher(for: NSWindow.didResignKeyNotification)) { _ in stop() }
    }

    /// Quiet until there is a shortcut to show.
    @ViewBuilder private var button: some View {
        let button = Button(label) { monitor == nil ? start() : stop() }
        if feature.shortcut == nil, monitor == nil {
            button.buttonStyle(.borderless).foregroundStyle(.secondary)
        } else {
            button
        }
    }

    private var label: String {
        monitor == nil ? feature.shortcut?.text ?? "Record shortcut" : "Press keys…"
    }

    private func start() {
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .leftMouseDown]) { event in
            if event.type == .leftMouseDown {
                // A click on this button stops by itself. Any other click still counts.
                if !hovering { DispatchQueue.main.async { stop() } }
                return event
            }
            record(event)
            return nil
        }
    }

    private func stop() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
    }

    private func record(_ event: NSEvent) {
        stop()
        let flags = event.modifierFlags.intersection([.command, .shift, .option, .control])
        switch (event.keyCode, flags.isEmpty) {
        case (53, true): break
        case (51, true), (117, true): save(NSNull())
        default:
            save(["key": Int(event.keyCode), "mods": [
                "command": flags.contains(.command), "shift": flags.contains(.shift),
                "option": flags.contains(.option), "control": flags.contains(.control), "function": false,
            ]])
        }
    }

    private func save(_ hotkey: Any) {
        Store.shared.send("set-hotkey", ["id": feature.id, "hotkey": hotkey])
    }
}
