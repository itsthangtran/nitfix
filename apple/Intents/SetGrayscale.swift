import AppIntents

struct SetGrayscale: AppIntent {
    static let slug = "intent.set-grayscale"
    static let title: LocalizedStringResource = "Set Grayscale Mode"
    static let description = IntentDescription("Turns the grayscale color filter on or off.")

    @Parameter(title: "Change", default: .toggle)
    var change: StateChange

    static var parameterSummary: some ParameterSummary {
        Summary("\(\.$change) grayscale")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.change("grayscale-toggle", change))
    }
}
