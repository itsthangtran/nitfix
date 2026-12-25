import Foundation

/// An answer from a list, passed to intents as text.
///
/// `AppEnum` and `AppEntity` parameters do not work here. On macOS 27.3 Shortcuts sends the chosen value, but
/// AppIntents turns it into nil inside an ad-hoc signed extension, so the action quietly used its default. An app
/// with a single intent loses its choices too. Bool, Int and String parameters arrive.
protocol Choice: Sendable {
    /// Names one choice in an error, such as "a direction".
    static var kind: String { get }
    static func all() throws -> [Self]

    var id: String { get }
    var title: String { get }
    /// Other words that mean this choice.
    var aliases: [String] { get }
}

extension Choice {
    var aliases: [String] { [] }

    /// What the Shortcuts editor lists. Each type needs its own `DynamicOptionsProvider`, since the action metadata
    /// cannot hold a generic one.
    static func titles() throws -> [String] {
        try unambiguous(all().map { ($0.title, $0.id) })
    }

    /// Finds the choice by title, id or alias. Text that names none, or more than one, is an error.
    static func read(_ text: String) throws -> Self {
        let wanted = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let all = try all()
        let found = all.filter { choice in
            ([choice.id, choice.title] + choice.aliases).contains { $0.caseInsensitiveCompare(wanted) == .orderedSame }
        }
        if found.count == 1 { return found[0] }
        if found.count > 1 {
            throw NitfixError.failed("“\(wanted)” can mean \(found.map(\.id).formatted(.list(type: .or))).")
        }
        let hint = all.count > 6 ? "" : " Use \(all.map(\.title).formatted(.list(type: .or)))."
        throw NitfixError.failed("“\(wanted)” is not \(kind).\(hint)")
    }
}

extension Choice where Self: CaseIterable & RawRepresentable<String> {
    static func all() -> [Self] { Array(allCases) }
    var id: String { rawValue }
}

/// Titles for a list, with the id in place of a title that stands for more than one item.
func unambiguous(_ items: [(title: String, id: String)]) -> [String] {
    let counts = Dictionary(grouping: items) { $0.title.lowercased() }.mapValues(\.count)
    return items.map { counts[$0.title.lowercased()] == 1 ? $0.title : $0.id }
}
