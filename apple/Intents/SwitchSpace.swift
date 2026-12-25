import AppIntents

struct SwitchSpace: AppIntent {
    static let slug = "intent.switch-space"
    static let title: LocalizedStringResource = "Switch Space"
    static let description = IntentDescription("Goes to the next or previous Space without the animation.")

    @Parameter(title: "Direction", default: .next)
    var direction: SpaceDirection

    static var parameterSummary: some ParameterSummary {
        Summary("Go to the \(\.$direction) Space")
    }

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run(direction == .next ? "next-space" : "previous-space")
        return .result()
    }
}

enum SpaceDirection: String, AppEnum {
    case next, previous

    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Space Direction"
    static let caseDisplayRepresentations: [SpaceDirection: DisplayRepresentation] = [
        .next: "Next", .previous: "Previous",
    ]
}
