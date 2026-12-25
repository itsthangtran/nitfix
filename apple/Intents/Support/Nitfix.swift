import AppIntents
import AppKit

/// How every intent reaches the app: `try await Nitfix.run("feature-slug", text: text)`.
enum Nitfix {
    static func run(
        _ id: String, text: String? = nil, files: [IntentFile] = [], args: JSONValue = .null
    ) async throws -> Output {
        let invocation = Invocation(paths: try files.map(path), text: text, args: args)
        try await questionCloses()
        return try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                continuation.resume(
                    with: Result {
                        let response = try NitfixClient.send(.run(id, invocation), timeout: NitfixClient.runTimeout)
                        return response.output ?? Output(text: nil, paths: nil)
                    })
            }
        }
    }

    /// Shortcuts asks whether a shortcut may use Nitfix, and starts the action while that question is still in front.
    /// Actions on the front app or window have to wait until the app behind it is back.
    @MainActor private static func questionCloses() async throws {
        let deadline = ContinuousClock.now + .seconds(2)
        var asked = false
        while NSWorkspace.shared.frontmostApplication?.bundleIdentifier == "com.apple.WorkflowKit.ShortcutsViewService",
            ContinuousClock.now < deadline
        {
            asked = true
            try await Task.sleep(for: .milliseconds(50))
        }
        // The app behind it needs a moment to become active.
        if asked { try await Task.sleep(for: .milliseconds(150)) }
    }

    /// Files made earlier in a shortcut have no path until they are written out.
    private static func path(of file: IntentFile) throws -> String {
        if let url = file.fileURL { return url.path(percentEncoded: false) }
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appending(path: URL(filePath: file.filename).lastPathComponent)
        try file.data.write(to: url)
        return url.path(percentEncoded: false)
    }
}

extension NitfixError: CustomLocalizedStringResourceConvertible {
    var localizedStringResource: LocalizedStringResource {
        "\(errorDescription ?? "Nitfix could not finish the action.")"
    }
}
