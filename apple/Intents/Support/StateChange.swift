import AppIntents
import Foundation

enum StateChange: String, CaseIterable, Choice {
    case on, off, toggle

    static let kind = "a state"

    var title: String {
        switch self {
        case .on: "On"
        case .off: "Off"
        case .toggle: "Toggle"
        }
    }

    /// Shortcuts writes a Boolean as Yes or No when it becomes text.
    var aliases: [String] {
        switch self {
        case .on: ["yes", "true"]
        case .off: ["no", "false"]
        case .toggle: []
        }
    }

    var opposite: StateChange {
        switch self {
        case .on: .off
        case .off: .on
        case .toggle: .toggle
        }
    }
}

struct StateOptions: DynamicOptionsProvider {
    func results() async throws -> [String] { try StateChange.titles() }
}
