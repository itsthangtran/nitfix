import AppIntents

struct SetDockEdgeActivation: AppIntent {
    static let slug = "intent.set-dock-edge-activation"
    static let title: LocalizedStringResource = "Set Dock Edge Activation"
    static let description = IntentDescription("Allows or stops the Dock appearing when the pointer reaches the screen edge.")

    @Parameter(title: "Change", default: .toggle)
    var change: StateChange

    static var parameterSummary: some ParameterSummary {
        Summary("\(\.$change) Dock edge activation")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        // The feature blocks the edge, so allowing it means turning the feature off.
        .result(value: try await !Nitfix.change("dock-block-edge-reveal", change.opposite))
    }
}
