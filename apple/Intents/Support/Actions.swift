import AppIntents
import Foundation
import UniformTypeIdentifiers

extension Nitfix {
    /// Reads a two-state action or background feature.
    static func state(of id: String) async throws -> Bool {
        try await state(from: run(id, args: .object(["state": .string("get")])))
    }

    /// Changes a two-state action or background feature and returns the state it ends in.
    static func change(_ id: String, _ change: StateChange) async throws -> Bool {
        try await state(from: run(id, args: .object(["state": .string(change.rawValue)])))
    }

    private static func state(from output: Output) throws -> Bool {
        switch output.text {
        case "on": return true
        case "off": return false
        default: throw NitfixError.failed("Nitfix did not report the state.")
        }
    }

    /// Runs an action that waits for the user or another app. It keeps the answer under a ticket.
    static func answer(
        _ id: String, files: [IntentFile] = [], args: [String: JSONValue] = [:], patience: Duration = .seconds(300)
    ) async throws -> Output {
        let ticket = JSONValue.string(UUID().uuidString)
        _ = try await run(id, files: files, args: .object(args.merging(["ticket": ticket]) { $1 }))
        let deadline = ContinuousClock.now + patience
        while ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(250))
            let output = try await run(id, args: .object(["poll": ticket]))
            if output.text != nil || output.paths?.isEmpty == false { return output }
        }
        throw NitfixError.timedOut
    }

    /// The switch and options of a feature that works in the background.
    static func feature(_ id: String) async throws -> FeatureState {
        let features = try await send(.list).features ?? []
        guard let feature = features.first(where: { $0.id == id }) else {
            throw NitfixError.failed("This version of Nitfix does not have that feature.")
        }
        return feature
    }

    static func enable(_ id: String, _ on: Bool) async throws {
        _ = try await send(.enable(id, on))
        if on, let problem = try await feature(id).problem { throw NitfixError.failed(problem) }
    }

    /// Changes one option and keeps the others.
    static func setOption(_ id: String, _ key: String, _ value: JSONValue) async throws {
        var options: [String: JSONValue] = [:]
        if case .object(let saved) = try await feature(id).options { options = saved }
        options[key] = value
        _ = try await send(.setOptions(id, .object(options)))
    }

    private static func send(_ request: Request) async throws -> Response {
        try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                continuation.resume(
                    with: Result { try NitfixClient.send(request, timeout: NitfixClient.runTimeout) })
            }
        }
    }
}

extension Output {
    var lines: [String] {
        (text ?? "").split(separator: "\n").map(String.init)
    }

    /// The files themselves, not their places: the sandbox lets this extension read a file but not pass on access to
    /// it, and Shortcuts drops a file it cannot open without an error. `done` says what Nitfix did to a file, since that
    /// has happened even when the file cannot be read.
    func files(done: (String) -> String) throws -> [IntentFile] {
        try (paths ?? []).map { path in
            let url = URL(filePath: path)
            let data: Data
            do {
                data = try Data(contentsOf: url, options: .mappedIfSafe)
            } catch {
                throw NitfixError.failed(
                    "\(done(url.lastPathComponent)), but it could not be returned: \(error.localizedDescription)")
            }
            return IntentFile(data: data, filename: url.lastPathComponent, type: UTType(filenameExtension: url.pathExtension))
        }
    }
}
