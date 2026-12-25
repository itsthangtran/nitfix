import AppIntents

struct IsolateWindow: AppIntent {
    static let slug = "intent.isolate-window"
    static let title: LocalizedStringResource = "Isolate Window"
    static let description = IntentDescription("Hides other apps and minimizes the other windows of the app in front.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("isolate-window")
        return .result()
    }
}
