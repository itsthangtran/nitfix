import AppIntents

struct GetLatestScreenshots: AppIntent {
    static let slug = "intent.get-latest-screenshots"
    static let title: LocalizedStringResource = "Get Latest Screenshots"
    static let description = IntentDescription("Returns the newest screenshots.")

    @Parameter(title: "Count", default: 1, inclusiveRange: (1, 100))
    var count: Int

    static var parameterSummary: some ParameterSummary {
        Summary("Get the latest \(\.$count) screenshots")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<[IntentFile]> {
        let args: [String: JSONValue] = ["open": .bool(false), "count": .integer(Int64(count))]
        let output = try await Nitfix.run("open-latest-screenshot", args: .object(args))
        return .result(value: try output.files { "The newest screenshots include “\($0)”" })
    }
}
