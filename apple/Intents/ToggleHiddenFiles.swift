import AppIntents

struct ToggleHiddenFiles: AppIntent {
    static let slug = "intent.toggle-hidden-files"
    static let title: LocalizedStringResource = "Toggle Hidden Files in Finder"
    static let description = IntentDescription("Shows or hides hidden files in Finder.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("service.toggle-hidden-files", args: .object(["state": .string("toggle")]))
        return .result()
    }
}
