import AppIntents

struct TogglePasswordsWindow: AppIntent {
    static let slug = "intent.toggle-passwords-window"
    static let title: LocalizedStringResource = "Toggle Passwords Menu Bar Window"
    static let description = IntentDescription("Opens or closes the Passwords window in the menu bar.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("toggle-passwords-window", args: .object(["state": .string("toggle")]))
        return .result()
    }
}
