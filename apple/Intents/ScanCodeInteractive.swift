import AppIntents

struct ScanCodeInteractive: AppIntent {
    static let slug = "intent.scan-code-interactive"
    static let title: LocalizedStringResource = "Scan QR Code (Interactive)"
    static let description = IntentDescription("Lets you select a part of the screen and returns the codes in it.")

    func perform() async throws -> some IntentResult & ReturnsValue<[String]> {
        .result(value: try await Nitfix.answer("scan-code-screen").lines)
    }
}
