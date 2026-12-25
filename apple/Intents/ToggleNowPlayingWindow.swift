import AppIntents

struct ToggleNowPlayingWindow: AppIntent {
    static let slug = "intent.toggle-now-playing-window"
    static let title: LocalizedStringResource = "Toggle Now Playing Window"
    static let description = IntentDescription("Opens or closes the Now Playing window in the menu bar.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("toggle-now-playing-window", args: .object(["state": .string("toggle")]))
        return .result()
    }
}
