import AppIntents

struct SetFunctionKeys: AppIntent {
    static let slug = "intent.set-function-keys"
    static let title: LocalizedStringResource = "Set Function Keys Enabled"
    static let description = IntentDescription("Sets whether F1, F2 and the other F keys act as standard function keys.")

    @Parameter(title: "Enabled", default: true)
    var enabled: Bool

    static var parameterSummary: some ParameterSummary {
        Summary("Set standard function keys to \(\.$enabled)")
    }

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.change("function-keys-toggle", enabled ? .on : .off)
        return .result()
    }
}
