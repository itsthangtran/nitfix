import AppIntents

struct CaptureText: AppIntent {
    static let slug = "intent.capture-text"
    static let title: LocalizedStringResource = "Capture Text (Interactive)"
    static let description = IntentDescription("Lets you select a part of the screen and returns the text in it.")

    func perform() async throws -> some IntentResult & ReturnsValue<String> {
        .result(value: try await Nitfix.answer("capture-text").text ?? "")
    }
}
