import AppIntents

struct CopyNoteLinks: AppIntent {
    static let slug = "intent.copy-note-links"
    static let title: LocalizedStringResource = "Copy Links to Selected Notes"
    static let description = IntentDescription("Copies links to the notes selected in Notes.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.answer("notes-copy-link", args: ["mode": .string("copy")])
        return .result()
    }
}
