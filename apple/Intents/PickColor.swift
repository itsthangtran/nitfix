import AppIntents

struct PickColor: AppIntent {
    static let slug = "intent.pick-color"
    static let title: LocalizedStringResource = "Pick Color"
    static let description = IntentDescription("Lets you pick a color on the screen and returns it as text, in the format chosen in Nitfix.")

    func perform() async throws -> some IntentResult & ReturnsValue<String> {
        .result(value: try await Nitfix.answer("pick-color").text ?? "")
    }
}
