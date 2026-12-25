import AppIntents

struct RunNitfixAction: AppIntent {
    static let title: LocalizedStringResource = "Run Nitfix Action"
    static let description = IntentDescription("Runs one Nitfix action and returns its text or file paths.")

    @Parameter(title: "Action", optionsProvider: NitfixActionOptions())
    var action: String

    @Parameter(title: "Text")
    var text: String?

    @Parameter(title: "Files", supportedContentTypes: [.item, .folder])
    var files: [IntentFile]?

    static var parameterSummary: some ParameterSummary {
        Summary("Run \(\.$action)") {
            \.$text
            \.$files
        }
    }

    func perform() async throws -> some IntentResult & ReturnsValue<String> {
        let output = try await Nitfix.run(NitfixAction.read(action).id, text: text, files: files ?? [])
        return .result(value: output.text ?? (output.paths ?? []).joined(separator: "\n"))
    }
}
