import AppIntents

struct SetDefaultBrowser: AppIntent {
    static let slug = "intent.set-default-browser"
    static let title: LocalizedStringResource = "Set Default Browser"
    static let description = IntentDescription("Changes the default browser.")

    @Parameter(title: "Browser", query: BrowserQuery())
    var browser: InstalledApp

    static var parameterSummary: some ParameterSummary {
        Summary("Set the default browser to \(\.$browser)")
    }

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("default-browser", args: .object(["bundle": .string(browser.id)]))
        return .result()
    }
}
