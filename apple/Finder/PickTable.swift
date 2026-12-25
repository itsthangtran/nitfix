/// What a menu item does. Finder rebuilds the item in its own process and keeps only
/// its tag, so the rest stays here.
struct Pick {
    let id: String
    let arg: JSONValue
    let invocation: Invocation
}

struct PickTable {
    /// A click can arrive after Finder has asked for another menu.
    private static let keptMenus = 4

    private var menus: [[Int: Pick]] = []
    private var nextTag = 1

    mutating func beginMenu() {
        if menus.count == Self.keptMenus { menus.removeFirst() }
        menus.append([:])
    }

    /// Adds a pick to the menu started last and returns a tag no other menu uses.
    mutating func add(_ pick: Pick) -> Int {
        defer { nextTag += 1 }
        menus[menus.count - 1][nextTag] = pick
        return nextTag
    }

    func pick(tag: Int) -> Pick? {
        for menu in menus.reversed() {
            if let pick = menu[tag] { return pick }
        }
        return nil
    }
}
