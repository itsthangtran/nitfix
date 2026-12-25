import AppIntents

struct GetDockEdgeActivation: AppIntent {
    static let slug = "intent.get-dock-edge-activation"
    static let title: LocalizedStringResource = "Get Dock Edge Activation"
    static let description = IntentDescription("Returns whether the Dock appears when the pointer reaches the screen edge.")

    func perform() async throws -> some IntentResult & ReturnsValue<Bool> {
        .result(value: try await !Nitfix.state(of: "dock-block-edge-reveal"))
    }
}
