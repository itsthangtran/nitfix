import Foundation

/// What a person did in the menu or a window. Mirrors `Event` in `crates/nitfix-app/src/ui/state.rs`.
enum Event {
    case started
    case menuOpened
    case run(id: String)
    case choose(id: String)
    case chooseLogin
    case confirm
    case focused
    case closed
    case enable(id: String, on: Bool)
    case setOption(id: String, key: String, value: OptionValue)
    /// Nil removes the shortcut.
    case setHotkey(id: String, hotkey: Hotkey?)
    case allow(need: String)
    case launchAtLogin(on: Bool)
    case openLoginSettings
    case report(message: String)
    case dismissNotice
    case quit

    enum Name: String, CaseIterable, Encodable {
        case started
        case menuOpened = "menu-opened"
        case run
        case choose
        case chooseLogin = "choose-login"
        case confirm
        case focused
        case closed
        case enable
        case setOption = "set-option"
        case setHotkey = "set-hotkey"
        case allow
        case launchAtLogin = "launch-at-login"
        case openLoginSettings = "open-login-settings"
        case report
        case dismissNotice = "dismiss-notice"
        case quit
    }

    var name: Name {
        switch self {
        case .started: .started
        case .menuOpened: .menuOpened
        case .run: .run
        case .choose: .choose
        case .chooseLogin: .chooseLogin
        case .confirm: .confirm
        case .focused: .focused
        case .closed: .closed
        case .enable: .enable
        case .setOption: .setOption
        case .setHotkey: .setHotkey
        case .allow: .allow
        case .launchAtLogin: .launchAtLogin
        case .openLoginSettings: .openLoginSettings
        case .report: .report
        case .dismissNotice: .dismissNotice
        case .quit: .quit
        }
    }

    func json() throws -> Data { try JSONEncoder().encode(self) }
}

extension Event: Encodable {
    private enum Key: String, CodingKey { case event, id, on, key, value, hotkey, need, message }

    func encode(to encoder: any Encoder) throws {
        var fields = encoder.container(keyedBy: Key.self)
        try fields.encode(name, forKey: .event)
        switch self {
        case .started, .menuOpened, .chooseLogin, .confirm, .focused, .closed, .openLoginSettings, .dismissNotice, .quit:
            break
        case let .run(id), let .choose(id):
            try fields.encode(id, forKey: .id)
        case let .enable(id, on):
            try fields.encode(id, forKey: .id)
            try fields.encode(on, forKey: .on)
        case let .setOption(id, key, value):
            try fields.encode(id, forKey: .id)
            try fields.encode(key, forKey: .key)
            try fields.encode(value, forKey: .value)
        case let .setHotkey(id, hotkey):
            try fields.encode(id, forKey: .id)
            try fields.encode(hotkey, forKey: .hotkey)
        case let .allow(need):
            try fields.encode(need, forKey: .need)
        case let .launchAtLogin(on):
            try fields.encode(on, forKey: .on)
        case let .report(message):
            try fields.encode(message, forKey: .message)
        }
    }
}

enum OptionValue: Encodable {
    case choice(String)
    case apps([String])

    func encode(to encoder: any Encoder) throws {
        var value = encoder.singleValueContainer()
        switch self {
        case let .choice(choice): try value.encode(choice)
        case let .apps(apps): try value.encode(apps)
        }
    }
}

/// Mirrors `Hotkey` in `crates/nitfix-core/src/settings.rs`.
struct Hotkey: Encodable {
    struct Mods: Encodable {
        let command: Bool
        let shift: Bool
        let option: Bool
        let control: Bool
        /// Never part of a recorded shortcut.
        let function = false
    }

    /// macOS virtual key code.
    let key: UInt16
    let mods: Mods
}
