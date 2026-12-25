import AppIntents

enum MediaKeysTarget: String, AppEnum {
    case system, music, podcasts, spotify

    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Media Keys Target"
    static let caseDisplayRepresentations: [MediaKeysTarget: DisplayRepresentation] = [
        .system: "System default", .music: "Music", .podcasts: "Podcasts", .spotify: "Spotify",
    ]

    private static let feature = "media-keys-target"
    private static let option = "target"

    static func current() async throws -> MediaKeysTarget {
        let state = try await Nitfix.feature(feature)
        guard state.enabled else { return .system }
        guard case .object(let options) = state.options, case .string(let name) = options[option] else { return .music }
        return MediaKeysTarget(rawValue: name) ?? .music
    }

    func apply() async throws {
        if self != .system {
            try await Nitfix.setOption(Self.feature, Self.option, .string(rawValue))
        }
        try await Nitfix.enable(Self.feature, self != .system)
    }
}
