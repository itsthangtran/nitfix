import AppIntents

struct GetMailLinks: AppIntent {
    static let slug = "intent.get-mail-links"
    static let title: LocalizedStringResource = "Get Links to Selected Mail Messages"
    static let description = IntentDescription("Returns links to the messages selected in Mail.")

    func perform() async throws -> some IntentResult & ReturnsValue<[String]> {
        let links = try await Nitfix.answer("mail-copy-link", args: ["mode": .string("get")])
        return .result(value: links.split(separator: "\n").map(String.init))
    }
}
