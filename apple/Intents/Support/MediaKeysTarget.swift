import AppIntents
import Foundation

enum MediaKeysTarget: String, CaseIterable, Choice {
    case system, music, podcasts, spotify

    static let kind = "a media keys target"

    var title: String {
        switch self {
        case .system: "System default"
        case .music: "Music"
        case .podcasts: "Podcasts"
        case .spotify: "Spotify"
        }
    }

    private static let feature = "media-keys-target"
    private static let option = "target"

    static func current() async throws -> MediaKeysTarget {
        let state = try await Nitfix.feature(feature)
        guard state.enabled else { return .system }
        guard case .object(let options) = state.options, case .string(let name) = options[option] else { return .music }
        return try read(name)
    }

    func apply() async throws {
        if self != .system {
            try await Nitfix.setOption(Self.feature, Self.option, .string(rawValue))
        }
        try await Nitfix.enable(Self.feature, self != .system)
    }
}

struct MediaKeysTargetOptions: DynamicOptionsProvider {
    func results() async throws -> [String] { try MediaKeysTarget.titles() }
}
