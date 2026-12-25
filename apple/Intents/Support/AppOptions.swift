import AppIntents
import AppKit

/// Lists installed apps by name. Nitfix finds the app from a name, a bundle identifier or a path.
struct AppOptions: DynamicOptionsProvider {
    private static let folders = [
        "/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities",
        "/System/Volumes/Preboot/Cryptexes/App/System/Applications",
    ]

    func results() async throws -> [String] {
        let urls = Self.folders.flatMap { folder in
            // A folder may be missing, such as Utilities.
            (try? FileManager.default.contentsOfDirectory(
                at: URL(filePath: folder), includingPropertiesForKeys: nil, options: .skipsHiddenFiles)) ?? []
        }
        return names(of: urls.filter { $0.pathExtension == "app" })
    }
}

/// Lists the apps that can open web pages.
struct BrowserOptions: DynamicOptionsProvider {
    func results() async throws -> [String] {
        guard let page = URL(string: "https://example.com") else { return [] }
        return names(of: NSWorkspace.shared.urlsForApplications(toOpen: page))
    }
}

private func names(of apps: [URL]) -> [String] {
    var seen = Set<String>()
    return unambiguous(
        apps.compactMap { url in
            guard let id = Bundle(url: url)?.bundleIdentifier, seen.insert(id).inserted else { return nil }
            let name = FileManager.default.displayName(atPath: url.path(percentEncoded: false))
            return (name.hasSuffix(".app") ? String(name.dropLast(4)) : name, id)
        }
    ).sorted { $0.localizedStandardCompare($1) == .orderedAscending }
}
