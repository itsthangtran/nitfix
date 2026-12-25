import AppIntents

struct GetMediaKeysTarget: AppIntent {
    static let slug = "intent.get-media-keys-target"
    static let title: LocalizedStringResource = "Get Media Keys App Control Target"
    static let description = IntentDescription("Returns the app the media keys control.")

    func perform() async throws -> some IntentResult & ReturnsValue<MediaKeysTarget> {
        .result(value: try await MediaKeysTarget.current())
    }
}
