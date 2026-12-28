import Foundation

/// The Swift half of `cargo xtask contract`, built with the app's own `Model` and `Event`.
///
///     check models  Reads one model per line and fails when one does not fit
///     check events  Prints one line for each event the app can send

struct Failure: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}

func checkModels(_ input: Data) throws {
    let samples = input.split(separator: UInt8(ascii: "\n"))
    guard !samples.isEmpty else { throw Failure("there are no models to check") }
    var filled: [String: Bool] = [:]
    for (index, sample) in samples.enumerated() {
        do {
            record(try Model(json: sample), in: &filled)
        } catch {
            throw Failure("Swift cannot read model \(index + 1) of \(samples.count): \(error)")
        }
    }
    let empty = filled.filter { !$0.value }.keys.sorted()
    guard empty.isEmpty else {
        throw Failure("""
        no model has a value for \(empty.joined(separator: ", "))
        Either Rust and Swift name it differently, or crates/nitfix-app/examples/contract.rs lacks a sample.
        """)
    }
}

/// Notes for every optional and every list whether it held something. A renamed key reads as nil without
/// an error, and an empty list hides what its items look like.
func record(_ value: Any, in filled: inout [String: Bool]) {
    for child in Mirror(reflecting: value).children {
        let inner = Mirror(reflecting: child.value)
        if let label = child.label, inner.displayStyle == .optional || inner.displayStyle == .collection {
            let field = "\(type(of: value)).\(label)"
            filled[field] = filled[field] == true || !inner.children.isEmpty
        }
        record(child.value, in: &filled)
    }
}

func printEvents() throws {
    let hotkey = Hotkey(key: 8, mods: .init(command: true, shift: false, option: true, control: false))
    let samples: [Event] = [
        .started,
        .menuOpened,
        .run(id: "pick-color"),
        .choose(id: "guard-command-q"),
        .chooseLogin,
        .confirm,
        .focused,
        .closed,
        .enable(id: "pick-color", on: true),
        .setOption(id: "pick-color", key: "format", value: .choice("hex")),
        .setOption(id: "quit-on-last-window", key: "excluded-apps", value: .apps(["com.apple.TextEdit"])),
        .setHotkey(id: "pick-color", hotkey: hotkey),
        .setHotkey(id: "pick-color", hotkey: nil),
        .allow(need: "accessibility"),
        .launchAtLogin(on: true),
        .openLoginSettings,
        .report(message: "Not an app"),
        .dismissNotice,
        .quit,
    ]
    let missing = Set(Event.Name.allCases).subtracting(samples.map(\.name))
    guard missing.isEmpty else {
        throw Failure("apple/Check/main.swift has no sample of \(missing.map(\.rawValue).sorted().joined(separator: ", "))")
    }
    for sample in samples { print(String(decoding: try sample.json(), as: UTF8.self)) }
}

do {
    switch CommandLine.arguments.dropFirst().first {
    case "models": try checkModels(FileHandle.standardInput.readDataToEndOfFile())
    case "events": try printEvents()
    default: throw Failure("say models or events")
    }
} catch {
    FileHandle.standardError.write(Data("\(error)\n".utf8))
    exit(1)
}
