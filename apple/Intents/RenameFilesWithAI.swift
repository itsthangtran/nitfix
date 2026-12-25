import AppIntents

struct RenameFilesWithAI: AppIntent {
    static let slug = "intent.rename-files-with-ai"
    static let title: LocalizedStringResource = "Rename Files with AI"
    static let description = IntentDescription("Renames images and PDFs after what they show, using Apple Intelligence on this Mac.")

    @Parameter(title: "Files", supportedContentTypes: [.image, .pdf])
    var files: [IntentFile]

    static var parameterSummary: some ParameterSummary {
        Summary("Rename \(\.$files) with AI")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<[IntentFile]> {
        // Nitfix describes one file at a time and gives each up to two minutes.
        let patience = Duration.seconds(130 * max(files.count, 1))
        let output = try await Nitfix.answer("service.rename-with-ai", files: files, patience: patience)
        return .result(value: try output.files { "The file was renamed to “\($0)”" })
    }
}
