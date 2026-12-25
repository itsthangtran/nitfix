import AppIntents

struct SetMicMute: AppIntent {
    static let slug = "intent.set-mic-mute"
    static let title: LocalizedStringResource = "Set Microphone Mute State"
    static let description = IntentDescription("Mutes or unmutes the microphone.")

    @Parameter(title: "State", default: "Toggle", optionsProvider: StateOptions())
    var change: String

    static var parameterSummary: some ParameterSummary {
        Summary("Set microphone mute to \(\.$change)")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.change("toggle-mic-mute", StateChange.read(change)))
    }
}
