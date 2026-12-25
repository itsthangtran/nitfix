import AppIntents

struct ToggleTerminal: AppIntent {
    static let slug = "intent.toggle-terminal"
    static let title: LocalizedStringResource = "Toggle Terminal"
    static let description = IntentDescription("Shows Terminal, or hides it when it is in front.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("toggle-terminal", args: .object(["state": .string("toggle")]))
        return .result()
    }
}
