import AppIntents

struct CopyMailLinks: AppIntent {
    static let slug = "intent.copy-mail-links"
    static let title: LocalizedStringResource = "Copy Links to Selected Mail Messages"
    static let description = IntentDescription("Copies links to the messages selected in Mail.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.answer("mail-copy-link", args: ["mode": .string("copy")])
        return .result()
    }
}
