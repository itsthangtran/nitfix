import AppIntents

struct ToggleHotCorners: AppIntent {
    static let slug = "intent.toggle-hot-corners"
    static let title: LocalizedStringResource = "Toggle Hot Corners"
    static let description = IntentDescription("Turns all hot corners off, or brings them back.")

    @Parameter(title: "Change", default: .toggle)
    var change: StateChange

    static var parameterSummary: some ParameterSummary {
        Summary("\(\.$change) hot corners")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await Nitfix.change("hot-corners-toggle", change))
    }
}
