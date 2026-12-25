import AppIntents

struct CaptureTranslateText: AppIntent {
    static let slug = "intent.capture-translate-text"
    static let title: LocalizedStringResource = "Capture and Translate Text (Interactive)"
    static let description = IntentDescription("Lets you select a part of the screen and returns its text, translated.")

    func perform() async throws -> some IntentResult & ReturnsValue<String> {
        .result(value: try await Nitfix.answer("capture-translate").text ?? "")
    }
}
