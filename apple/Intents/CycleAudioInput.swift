import AppIntents

struct CycleAudioInput: AppIntent {
    static let slug = "intent.cycle-audio-input"
    static let title: LocalizedStringResource = "Cycle Audio Input"
    static let description = IntentDescription("Switches to the next sound input device and returns its name.")

    func perform() async throws -> some IntentResult & ReturnsValue<String> {
        .result(value: try await Nitfix.run("cycle-audio-input").text ?? "")
    }
}
