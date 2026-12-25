import AppIntents

struct GetSoundMute: AppIntent {
    static let slug = "intent.get-sound-mute"
    static let title: LocalizedStringResource = "Get Sound Mute State"
    static let description = IntentDescription("Returns whether the sound output is muted.")

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.state(of: "toggle-sound-mute"))
    }
}
