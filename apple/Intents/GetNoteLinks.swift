import AppIntents

struct GetNoteLinks: AppIntent {
    static let slug = "intent.get-note-links"
    static let title: LocalizedStringResource = "Get Links to Selected Notes"
    static let description = IntentDescription("Returns links to the notes selected in Notes.")

    func perform() async throws -> some IntentResult & ReturnsValue<[String]> {
        let links = try await Nitfix.answer("notes-copy-link", args: ["mode": .string("get")])
        return .result(value: links.split(separator: "\n").map(String.init))
    }
}
