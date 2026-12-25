import AppIntents

struct SetDefaultBrowser: AppIntent {
    static let slug = "intent.set-default-browser"
    static let title: LocalizedStringResource = "Set Default Browser"
    static let description = IntentDescription("Changes the default browser.")

    @Parameter(title: "Browser", description: "A name, a bundle identifier or a path", optionsProvider: BrowserOptions())
    var browser: String

    static var parameterSummary: some ParameterSummary {
        Summary("Set the default browser to \(\.$browser)")
    }

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("default-browser", args: .object(["bundle": .string(browser)]))
        return .result()
    }
}
