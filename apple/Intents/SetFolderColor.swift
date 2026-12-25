import AppIntents

struct SetFolderColor: AppIntent {
    static let slug = "intent.set-folder-color"
    static let title: LocalizedStringResource = "Set Folder Color"
    static let description = IntentDescription("Gives folders a color, also folders in iCloud Drive.")

    @Parameter(title: "Folders", supportedContentTypes: [.folder])
    var folders: [IntentFile]

    @Parameter(title: "Hex Color", description: "For example #FF8800")
    var color: String

    static var parameterSummary: some ParameterSummary {
        Summary("Set the color of \(\.$folders) to \(\.$color)")
    }

    func perform() async throws -> some IntentResult {
        let digits = color.trimmingCharacters(in: .whitespaces).drop { $0 == "#" }
        guard digits.count == 6, digits.allSatisfy(\.isHexDigit) else {
            throw NitfixError.failed("Write the color as six hex digits, such as #FF8800.")
        }
        let args: [String: JSONValue] = ["color": .string("#" + digits.uppercased())]
        _ = try await Nitfix.run("finder-menu.folder-color", files: folders, args: .object(args))
        return .result()
    }
}
