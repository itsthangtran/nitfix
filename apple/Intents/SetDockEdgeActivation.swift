import AppIntents

struct SetDockEdgeActivation: AppIntent {
    static let slug = "intent.set-dock-edge-activation"
    static let title: LocalizedStringResource = "Set Dock Edge Activation"
    static let description = IntentDescription("Allows or stops the Dock appearing when the pointer reaches the screen edge.")

    @Parameter(title: "State", default: "Toggle", optionsProvider: StateOptions())
    var change: String

    static var parameterSummary: some ParameterSummary {
        Summary("Set Dock edge activation to \(\.$change)")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        // The feature blocks the edge, so allowing it means turning the feature off.
        .result(value: try await !Nitfix.change("dock-block-edge-reveal", StateChange.read(change).opposite))
    }
}
