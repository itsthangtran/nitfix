import AppIntents

struct ExportAppSettings: AppIntent {
    static let slug = "intent.export-app-settings"
    static let title: LocalizedStringResource = "Export App Settings"
    static let description = IntentDescription("Saves the settings of apps as .app-settings files.")

    @Parameter(title: "Apps")
    var apps: [InstalledApp]

    static var parameterSummary: some ParameterSummary {
        Summary("Export the settings of \(\.$apps)")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<[IntentFile]> {
        let apps = JSONValue.array(apps.map { .string($0.id) })
        return .result(value: try await Nitfix.run("export-app-settings", args: .object(["apps": apps])).files)
    }
}
