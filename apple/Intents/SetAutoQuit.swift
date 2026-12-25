import AppIntents

struct SetAutoQuit: AppIntent {
    static let slug = "intent.set-auto-quit"
    static let title: LocalizedStringResource = "Set Auto-Quit State"
    static let description = IntentDescription("Turns quitting and hiding apps automatically on or off.")

    @Parameter(title: "Change", default: .toggle)
    var change: StateChange

    static var parameterSummary: some ParameterSummary {
        Summary("\(\.$change) auto-quit")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.change("auto-quit-apps", change))
    }
}
