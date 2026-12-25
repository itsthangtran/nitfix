import AppIntents

struct SetSoundMute: AppIntent {
    static let slug = "intent.set-sound-mute"
    static let title: LocalizedStringResource = "Set Sound Mute State"
    static let description = IntentDescription("Mutes or unmutes the sound output.")

    @Parameter(title: "Change", default: .toggle)
    var change: StateChange

    static var parameterSummary: some ParameterSummary {
        Summary("\(\.$change) sound mute")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.change("toggle-sound-mute", change))
    }
}
