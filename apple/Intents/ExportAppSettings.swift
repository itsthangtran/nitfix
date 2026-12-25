import AppIntents

struct ExportAppSettings: AppIntent {
    static let slug = "intent.export-app-settings"
    static let title: LocalizedStringResource = "Export App Settings"
    static let description = IntentDescription("Saves the settings of apps as .app-settings files.")

    @Parameter(title: "Apps", description: "Names, bundle identifiers or paths", optionsProvider: AppOptions())
    var apps: [String]

    static var parameterSummary: some ParameterSummary {
        Summary("Export the settings of \(\.$apps)")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<[IntentFile]> {
        let apps = JSONValue.array(apps.map { .string($0) })
        let output = try await Nitfix.answer("export-app-settings", args: ["apps": apps])
        return .result(value: try output.files { "The settings were saved as “\($0)”" })
    }
}
