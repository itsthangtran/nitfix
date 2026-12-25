import AppKit
import FinderSync
import Synchronization
import os

final class FinderSync: FIFinderSync {
    private static let log = Logger(subsystem: "io.github.itsthangtran.nitfix", category: "finder")
    private static let picks = Mutex(PickTable())

    override init() {
        super.init()
        FIFinderSyncController.default().directoryURLs = [
            URL(filePath: "/", directoryHint: .isDirectory),
            URL(filePath: "/Volumes", directoryHint: .isDirectory),
        ]
    }

    override func menu(for menuKind: FIMenuKind) -> NSMenu? {
        guard let invocation = invocation(for: menuKind) else { return nil }
        let entries: [MenuEntry]
        do {
            entries = try NitfixClient.send(.finderMenu(invocation), timeout: NitfixClient.menuTimeout).entries ?? []
        } catch NitfixError.notRunning {
            return nil
        } catch {
            Self.log.error("Menu request failed: \(error.localizedDescription, privacy: .public)")
            return nil
        }
        guard !entries.isEmpty else { return nil }
        return Self.picks.withLock { picks in
            picks.beginMenu()
            return makeMenu(entries, invocation: invocation, picks: &picks)
        }
    }

    private func invocation(for menuKind: FIMenuKind) -> Invocation? {
        let controller = FIFinderSyncController.default()
        switch menuKind {
        case .contextualMenuForItems:
            guard let items = controller.selectedItemURLs(), !items.isEmpty else { return nil }
            return Invocation(paths: items.map { $0.path(percentEncoded: false).withoutTrailingSlash })
        case .contextualMenuForContainer:
            guard let folder = controller.targetedURL() else { return nil }
            return Invocation(container: folder.path(percentEncoded: false).withoutTrailingSlash)
        case .contextualMenuForSidebar:
            guard let item = controller.targetedURL() else { return nil }
            return Invocation(paths: [item.path(percentEncoded: false).withoutTrailingSlash])
        default:
            return nil
        }
    }

    private func makeMenu(_ entries: [MenuEntry], invocation: Invocation, picks: inout PickTable) -> NSMenu {
        let menu = NSMenu(title: "")
        for entry in entries {
            let item = NSMenuItem(title: entry.title, action: nil, keyEquivalent: "")
            if let symbol = entry.symbol {
                item.image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)
            }
            if entry.children.isEmpty {
                // No target: Finder sends the action to this extension's principal object.
                item.action = #selector(runPick(_:))
                item.tag = picks.add(Pick(id: entry.id, arg: entry.arg, invocation: invocation))
            } else {
                item.submenu = makeMenu(entry.children, invocation: invocation, picks: &picks)
            }
            menu.addItem(item)
        }
        return menu
    }

    @objc func runPick(_ sender: NSMenuItem) {
        let tag = sender.tag
        guard let pick = Self.picks.withLock({ $0.pick(tag: tag) }) else {
            Self.log.error("No action for menu tag \(tag)")
            return
        }
        DispatchQueue.global(qos: .userInitiated).async {
            do {
                _ = try NitfixClient.send(
                    .finderPick(pick.id, arg: pick.arg, pick.invocation), timeout: NitfixClient.runTimeout)
            } catch {
                Self.log.error("\(pick.id, privacy: .public) failed: \(error.localizedDescription, privacy: .public)")
            }
        }
    }
}

extension String {
    /// Directory URLs end in a slash, which makes the last path component empty for some readers.
    fileprivate var withoutTrailingSlash: String {
        count > 1 && hasSuffix("/") ? String(dropLast()) : self
    }
}
