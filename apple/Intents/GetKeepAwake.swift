import AppIntents

struct GetKeepAwake: AppIntent {
    static let slug = "intent.get-keep-awake"
    static let title: LocalizedStringResource = "Get Keep Awake State"
    static let description = IntentDescription("Returns whether Nitfix keeps this Mac awake.")

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.state(of: "keep-awake"))
    }
}
