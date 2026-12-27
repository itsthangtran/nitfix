import AppKit
import Foundation

/// Takes one event and answers with the new model, or null. The answer belongs to the caller.
typealias Handler = @Sendable @convention(c) (UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>?

/// Everything on screen comes from here. Rust decides what it holds.
@MainActor @Observable
final class Store {
    static let shared = Store()

    private(set) var model = Model()
    @ObservationIgnored var handler: Handler?
    @ObservationIgnored var changed: () -> Void = {}
    @ObservationIgnored private var sending = false

    /// Events made while another one is answered wait for their turn.
    func send(_ event: String, _ values: [String: Any] = [:]) {
        if sending {
            let values = Unchecked(values)
            DispatchQueue.main.async { self.send(event, values.value) }
            return
        }
        sending = true
        let answer = call(event, values)
        sending = false
        if let answer { show(answer) }
    }

    /// Quitting cannot wait, and nothing is shown any more.
    func quit() {
        _ = call("quit", [:])
    }

    func show(_ json: Data) {
        do {
            model = try JSONDecoder().decode(Model.self, from: json)
            changed()
        } catch {
            NSLog("Nitfix cannot show its state: \(error)")
        }
    }

    private func call(_ event: String, _ values: [String: Any]) -> Data? {
        let event = values.merging(["event": event]) { value, _ in value }
        guard let handler, let json = try? JSONSerialization.data(withJSONObject: event),
              let answer = String(decoding: json, as: UTF8.self).withCString({ handler($0) })
        else { return nil }
        defer { free(answer) }
        return Data(bytes: answer, count: strlen(answer))
    }
}

/// JSON values that stay on the main thread.
private struct Unchecked: @unchecked Sendable {
    let value: [String: Any]
    init(_ value: [String: Any]) { self.value = value }
}

@_cdecl("nitfix_ui_run")
func run(_ handler: @escaping Handler) {
    MainActor.assumeIsolated {
        Store.shared.handler = handler
        let delegate = AppDelegate()
        NSApplication.shared.delegate = delegate
        withExtendedLifetime(delegate) { NSApplication.shared.run() }
    }
}

/// Called on the main thread.
@_cdecl("nitfix_ui_show")
func show(_ json: UnsafePointer<CChar>) {
    let json = Data(bytes: json, count: strlen(json))
    MainActor.assumeIsolated { Store.shared.show(json) }
}
