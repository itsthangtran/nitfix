import AppIntents
import Foundation

/// A catalog row that can run once. The list ships inside the extension as `actions.json`.
struct NitfixAction: AppEntity, Decodable {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Nitfix Action"
    static let defaultQuery = NitfixActionQuery()

    let id: String
    let title: String
    let detail: String

    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(title)", subtitle: "\(detail)")
    }
}

struct NitfixActionQuery: EnumerableEntityQuery, EntityStringQuery {
    func allEntities() async throws -> [NitfixAction] {
        guard let url = Bundle.main.url(forResource: "actions", withExtension: "json") else {
            throw CocoaError(.fileNoSuchFile)
        }
        return try JSONDecoder().decode([NitfixAction].self, from: Data(contentsOf: url))
    }

    func entities(for identifiers: [String]) async throws -> [NitfixAction] {
        try await allEntities().filter { identifiers.contains($0.id) }
    }

    func entities(matching string: String) async throws -> [NitfixAction] {
        try await allEntities().filter {
            $0.title.localizedStandardContains(string) || $0.detail.localizedStandardContains(string)
        }
    }

    func suggestedEntities() async throws -> [NitfixAction] {
        try await allEntities()
    }
}
