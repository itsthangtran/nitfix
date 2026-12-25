import AppIntents

struct SwitchSpace: AppIntent {
    static let slug = "intent.switch-space"
    static let title: LocalizedStringResource = "Switch Space"
    static let description = IntentDescription("Goes to the next or previous Space without the animation.")

    @Parameter(title: "Direction", default: "Next", optionsProvider: SpaceDirectionOptions())
    var direction: String

    static var parameterSummary: some ParameterSummary {
        Summary("Go to the \(\.$direction) Space")
    }

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run(SpaceDirection.read(direction) == .next ? "next-space" : "previous-space")
        return .result()
    }
}

enum SpaceDirection: String, CaseIterable, Choice {
    case next, previous

    static let kind = "a direction"

    var title: String { self == .next ? "Next" : "Previous" }
}

struct SpaceDirectionOptions: DynamicOptionsProvider {
    func results() async throws -> [String] { try SpaceDirection.titles() }
}
