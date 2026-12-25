import AppIntents
import AppKit

/// Apps that can open web pages.
struct BrowserQuery: EntityStringQuery {
    func suggestedEntities() async throws -> [InstalledApp] {
        guard let page = URL(string: "https://example.com") else { return [] }
        return InstalledApp.unique(NSWorkspace.shared.urlsForApplications(toOpen: page))
    }

    func entities(for identifiers: [String]) async throws -> [InstalledApp] {
        InstalledApp.resolve(identifiers)
    }

    func entities(matching string: String) async throws -> [InstalledApp] {
        try await suggestedEntities().filter { $0.name.localizedStandardContains(string) }
    }
}
