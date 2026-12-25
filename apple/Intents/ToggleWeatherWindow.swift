import AppIntents

struct ToggleWeatherWindow: AppIntent {
    static let slug = "intent.toggle-weather-window"
    static let title: LocalizedStringResource = "Toggle Weather Menu Bar Window"
    static let description = IntentDescription("Opens or closes the Weather window in the menu bar.")

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.run("toggle-weather-window", args: .object(["state": .string("toggle")]))
        return .result()
    }
}
