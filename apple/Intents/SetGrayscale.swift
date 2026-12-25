import AppIntents

struct SetGrayscale: AppIntent {
    static let slug = "intent.set-grayscale"
    static let title: LocalizedStringResource = "Set Grayscale Mode"
    static let description = IntentDescription("Turns the grayscale color filter on or off.")

    @Parameter(title: "State", default: "Toggle", optionsProvider: StateOptions())
    var change: String

    static var parameterSummary: some ParameterSummary {
        Summary("Set grayscale to \(\.$change)")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.change("grayscale-toggle", StateChange.read(change)))
    }
}
