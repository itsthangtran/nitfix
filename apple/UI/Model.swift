import Foundation

/// Mirrors `crates/nitfix-app/src/ui/model.rs`.
struct Model: Decodable, Equatable {
    enum Screen: String, Decodable { case welcome, access, settings }

    var screen = Screen.settings
    var fixes: [FeatureSection] = []
    var actions: [FeatureSection] = []
    var needs: [Need] = []
    var login = false
    var chooseLogin = false
    var loginNeedsApproval = false
    var notice: String?
    var menu: [[MenuRow]] = []
    var version = ""

    var ready: Bool { needs.allSatisfy(\.on) }
}

extension Model {
    init(json: Data) throws { self = try JSONDecoder().decode(Self.self, from: json) }
}

struct FeatureSection: Decodable, Equatable, Identifiable {
    let title: String
    let note: String?
    let rows: [Feature]
    var id: String { title }
}

struct Feature: Decodable, Equatable, Identifiable {
    let id: String
    let title: String
    let detail: String
    let on: Bool
    let experimental: Bool
    let problem: String?
    let takesShortcut: Bool
    let shortcut: Shortcut?
    let options: [Option]
}

struct Option: Decodable, Equatable, Identifiable {
    enum Value: Equatable {
        case choice(String, among: [[String]])
        case apps([String])
    }

    let id: String
    let label: String
    let value: Value

    private enum Control: String, Decodable { case choice, appList = "app-list" }
    private enum Key: String, CodingKey { case key, label, control, value, type, choices }

    init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: Key.self)
        let control = try fields.nestedContainer(keyedBy: Key.self, forKey: .control)
        id = try fields.decode(String.self, forKey: .key)
        label = try fields.decode(String.self, forKey: .label)
        value = switch try control.decode(Control.self, forKey: .type) {
        case .choice: .choice(try fields.decode(String.self, forKey: .value), among: try control.decode([[String]].self, forKey: .choices))
        case .appList: .apps(try fields.decode([String].self, forKey: .value))
        }
    }
}

struct Shortcut: Decodable, Equatable {
    let text: String
    let key: String
    let command: Bool
    let shift: Bool
    let option: Bool
    let control: Bool
}

struct Need: Decodable, Equatable, Identifiable {
    let id: String
    let name: String
    let reason: String
    let on: Bool
}

struct MenuRow: Decodable, Equatable {
    let id: String
    let title: String
    let checked: Bool
    let shortcut: Shortcut?
}
