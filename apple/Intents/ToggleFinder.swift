import AppIntents

struct ToggleFinder: AppIntent {
    static let slug = "intent.toggle-finder"
    static let title: LocalizedStringResource = "Toggle Finder"
    static let description = IntentDescription("Shows Finder, or hides it when it is in front.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("toggle-finder", args: .object(["state": .string("toggle")]))
        return .result()
    }
}
