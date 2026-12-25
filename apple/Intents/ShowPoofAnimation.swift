import AppIntents

struct ShowPoofAnimation: AppIntent {
    static let slug = "intent.show-poof-animation"
    static let title: LocalizedStringResource = "Show Poof Animation"
    static let description = IntentDescription("Plays the poof cloud at the pointer.")

    func perform() async throws -> some IntentResult {
        let feature = "close-poof"
        // Nitfix runs a background feature only while it is on.
        let wasOn = try await Nitfix.feature(feature).enabled
        if !wasOn { try await Nitfix.enable(feature, true) }
        let result = await Result { try await Nitfix.run(feature) }
        if !wasOn {
            try await Task.sleep(for: .seconds(1))
            try await Nitfix.enable(feature, false)
        }
        _ = try result.get()
        return .result()
    }
}
