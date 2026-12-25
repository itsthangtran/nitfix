import AppIntents

struct ToggleHotCorners: AppIntent {
    static let slug = "intent.toggle-hot-corners"
    static let title: LocalizedStringResource = "Toggle Hot Corners"
    static let description = IntentDescription("Turns all hot corners off, or brings them back.")

    @Parameter(title: "State", default: "Toggle", optionsProvider: StateOptions())
    var change: String

    static var parameterSummary: some ParameterSummary {
        Summary("Set hot corners to \(\.$change)")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.change("hot-corners-toggle", StateChange.read(change)))
    }
}
