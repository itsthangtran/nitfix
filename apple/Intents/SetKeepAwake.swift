import AppIntents

struct SetKeepAwake: AppIntent {
    static let slug = "intent.set-keep-awake"
    static let title: LocalizedStringResource = "Set Keep Awake State"
    static let description = IntentDescription("Starts or stops keeping this Mac awake.")

    @Parameter(title: "State", default: "Toggle", optionsProvider: StateOptions())
    var change: String

    static var parameterSummary: some ParameterSummary {
        Summary("Set keep awake to \(\.$change)")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.change("keep-awake", StateChange.read(change)))
    }
}
