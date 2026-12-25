import AppIntents

struct SetIOSNotifications: AppIntent {
    static let slug = "intent.set-ios-notifications"
    static let title: LocalizedStringResource = "Set iOS Notifications Enabled"
    static let description = IntentDescription("Turns notifications from your iPhone on or off.")

    @Parameter(title: "Enabled", default: true)
    var enabled: Bool

    static var parameterSummary: some ParameterSummary {
        Summary("Set iPhone notifications to \(\.$enabled)")
    }

    func perform() async throws -> some IntentResult {
        _ = try await Nitfix.change("ios-notifications-toggle", enabled ? .on : .off)
        return .result()
    }
}
