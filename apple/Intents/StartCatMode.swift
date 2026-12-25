import AppIntents

struct StartCatMode: AppIntent {
    static let slug = "intent.start-cat-mode"
    static let title: LocalizedStringResource = "Start Cat Mode"
    static let description = IntentDescription("Blocks the keyboard and the mouse.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("cat-mode", args: .object(["state": .string("on")]))
        return .result()
    }
}
