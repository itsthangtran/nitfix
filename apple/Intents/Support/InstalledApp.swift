import AppIntents
import AppKit

/// An app chosen by its bundle identifier.
struct InstalledApp: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "App"
    static let defaultQuery = InstalledAppQuery()

    let id: String
    let name: String

    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(name)", subtitle: "\(id)")
    }

    init?(at url: URL) {
        guard let id = Bundle(url: url)?.bundleIdentifier else { return nil }
        self.id = id
        name = FileManager.default.displayName(atPath: url.path(percentEncoded: false))
    }

    static func resolve(_ identifiers: [String]) -> [InstalledApp] {
        identifiers.compactMap { id in
            NSWorkspace.shared.urlForApplication(withBundleIdentifier: id).flatMap(InstalledApp.init(at:))
        }
    }

    static func unique(_ urls: [URL]) -> [InstalledApp] {
        var seen = Set<String>()
        return urls.compactMap(InstalledApp.init(at:))
            .filter { seen.insert($0.id).inserted }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }
}

struct InstalledAppQuery: EnumerableEntityQuery, EntityStringQuery {
    private static let folders = [
        "/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities",
        "/System/Volumes/Preboot/Cryptexes/App/System/Applications",
    ]

    func allEntities() async throws -> [InstalledApp] {
        let urls = Self.folders.flatMap { folder in
            // A folder may be missing, such as Utilities.
            (try? FileManager.default.contentsOfDirectory(
                at: URL(filePath: folder), includingPropertiesForKeys: nil, options: .skipsHiddenFiles)) ?? []
        }
        return InstalledApp.unique(urls.filter { $0.pathExtension == "app" })
    }

    func entities(for identifiers: [String]) async throws -> [InstalledApp] {
        InstalledApp.resolve(identifiers)
    }

    func entities(matching string: String) async throws -> [InstalledApp] {
        try await allEntities().filter { $0.name.localizedStandardContains(string) || $0.id == string }
    }

    func suggestedEntities() async throws -> [InstalledApp] {
        try await allEntities()
    }
}
