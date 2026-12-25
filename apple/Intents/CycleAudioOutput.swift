import AppIntents

struct CycleAudioOutput: AppIntent {
    static let slug = "intent.cycle-audio-output"
    static let title: LocalizedStringResource = "Cycle Audio Output"
    static let description = IntentDescription("Switches to the next sound output device and returns its name.")

    func perform() async throws -> some IntentResult & ReturnsValue<String> {
        .result(value: try await Nitfix.run("cycle-audio-output").text ?? "")
    }
}
