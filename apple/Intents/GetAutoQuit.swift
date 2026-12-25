import AppIntents

struct GetAutoQuit: AppIntent {
    static let slug = "intent.get-auto-quit"
    static let title: LocalizedStringResource = "Get Auto-Quit State"
    static let description = IntentDescription("Returns whether apps quit or hide automatically.")

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.state(of: "auto-quit-apps"))
    }
}
