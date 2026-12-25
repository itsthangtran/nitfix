import AppIntents

struct SetAutoQuit: AppIntent {
    static let slug = "intent.set-auto-quit"
    static let title: LocalizedStringResource = "Set Auto-Quit State"
    static let description = IntentDescription("Turns quitting and hiding apps automatically on or off.")

    @Parameter(title: "State", default: "Toggle", optionsProvider: StateOptions())
    var change: String

    static var parameterSummary: some ParameterSummary {
        Summary("Set auto-quit to \(\.$change)")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.change("auto-quit-apps", StateChange.read(change)))
    }
}
