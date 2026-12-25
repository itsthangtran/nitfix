import AppIntents

struct GetMicMute: AppIntent {
    static let slug = "intent.get-mic-mute"
    static let title: LocalizedStringResource = "Get Microphone Mute State"
    static let description = IntentDescription("Returns whether the microphone is muted.")

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.state(of: "toggle-mic-mute"))
    }
}
