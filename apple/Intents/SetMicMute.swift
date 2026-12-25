import AppIntents

struct SetMicMute: AppIntent {
    static let slug = "intent.set-mic-mute"
    static let title: LocalizedStringResource = "Set Microphone Mute State"
    static let description = IntentDescription("Mutes or unmutes the microphone.")

    @Parameter(title: "Change", default: .toggle)
    var change: StateChange

    static var parameterSummary: some ParameterSummary {
        Summary("\(\.$change) microphone mute")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.change("toggle-mic-mute", change))
    }
}
