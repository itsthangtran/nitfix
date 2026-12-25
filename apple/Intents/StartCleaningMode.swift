import AppIntents

struct StartCleaningMode: AppIntent {
    static let slug = "intent.start-cleaning-mode"
    static let title: LocalizedStringResource = "Start Cleaning Mode"
    static let description = IntentDescription("Blacks out the screen and blocks input, so you can clean your Mac.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("cleaning-mode", args: .object(["state": .string("on")]))
        return .result()
    }
}
