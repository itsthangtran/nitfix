import AppIntents

struct SetMediaKeysTarget: AppIntent {
    static let slug = "intent.set-media-keys-target"
    static let title: LocalizedStringResource = "Set Media Keys App Control Target"
    static let description = IntentDescription("Sets the app the media keys control.")

    @Parameter(title: "Target")
    var target: MediaKeysTarget

    static var parameterSummary: some ParameterSummary {
        Summary("Send the media keys to \(\.$target)")
    }

    func perform() async throws -> some IntentResult {
        try await target.apply()
        return .result()
    }
}
