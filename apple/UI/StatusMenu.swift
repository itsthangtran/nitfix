import AppKit

/// The menu bar icon and its menu.
@MainActor
final class StatusMenu: NSObject, NSMenuDelegate {
    var openSettings: () -> Void = {}
    private let store = Store.shared
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    private let menu = NSMenu()
    private var isOpen = false

    override init() {
        super.init()
        let image = NSImage(named: "MenuBarTemplate")
        image?.size = NSSize(width: 18, height: 18)
        image?.isTemplate = true
        image?.accessibilityDescription = "Nitfix"
        item.button?.image = image
        item.button?.toolTip = "Nitfix"
        menu.delegate = self
        menu.autoenablesItems = false
        item.menu = menu
        rebuild()
    }

    /// Asks what is on before the menu shows. The answer comes back through `update`.
    func menuNeedsUpdate(_: NSMenu) {
        store.send("menu-opened")
        rebuild()
    }

    func menuWillOpen(_: NSMenu) { isOpen = true }
    func menuDidClose(_: NSMenu) { isOpen = false }

    /// Changes only the marks of an open menu, because adding or removing rows can close it.
    func update() {
        guard isOpen else { return }
        for row in store.model.menu.joined() {
            menu.items.first { $0.representedObject as? String == row.id }?.state = row.checked ? .on : .off
        }
    }

    private func rebuild() {
        menu.removeAllItems()
        for group in store.model.menu {
            for row in group {
                let item = add(row.title, #selector(runFeature))
                item.representedObject = row.id
                item.state = row.checked ? .on : .off
                if let shortcut = row.shortcut {
                    item.keyEquivalent = shortcut.key
                    item.keyEquivalentModifierMask = shortcut.modifiers
                }
            }
            menu.addItem(.separator())
        }
        add("Settings…", #selector(settings))
        add("Launch at login", #selector(launchAtLogin)).state = store.model.login ? .on : .off
        menu.addItem(.separator())
        add("Quit Nitfix", #selector(quit))
    }

    @discardableResult
    private func add(_ title: String, _ action: Selector) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
        item.target = self
        menu.addItem(item)
        return item
    }

    @objc private func runFeature(_ item: NSMenuItem) {
        if let id = item.representedObject as? String { store.send("run", ["id": id]) }
    }

    @objc private func settings() { openSettings() }
    @objc private func launchAtLogin() { store.send("launch-at-login", ["on": !store.model.login]) }
    @objc private func quit() { NSApp.terminate(nil) }
}

extension Shortcut {
    var modifiers: NSEvent.ModifierFlags {
        var flags: NSEvent.ModifierFlags = []
        if command { flags.insert(.command) }
        if shift { flags.insert(.shift) }
        if option { flags.insert(.option) }
        if control { flags.insert(.control) }
        return flags
    }
}
