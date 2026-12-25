import AppIntents
import Foundation

/// A catalog row that can run once. The list ships inside the extension as `actions.json`.
struct NitfixAction: Choice, Decodable {
    static let kind = "a Nitfix action"

    let id: String
    let title: String

    static func all() throws -> [NitfixAction] {
        guard let url = Bundle.main.url(forResource: "actions", withExtension: "json") else {
            throw CocoaError(.fileNoSuchFile)
        }
        return try JSONDecoder().decode([NitfixAction].self, from: Data(contentsOf: url))
            .sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
    }
}

struct NitfixActionOptions: DynamicOptionsProvider {
    func results() async throws -> [String] { try NitfixAction.titles() }
}
