import AppKit
import SwiftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private let store = Store.shared
    private let menu = StatusMenu()
    /// Exists only while it is open. Before Settings it holds the first screen and the permission step.
    private var window: NSWindow?
    private var isIntro = false
    private var lastTab = 0

    func applicationDidFinishLaunching(_: Notification) {
        NSApp.setActivationPolicy(.accessory)
        NSApp.mainMenu = mainMenu()
        menu.openSettings = { [weak self] in self?.showWindow() }
        store.changed = { [weak self] in self?.follow() }
        store.send("started")
        if store.model.screen == .welcome { showWindow() }
    }

    func applicationShouldHandleReopen(_: NSApplication, hasVisibleWindows _: Bool) -> Bool {
        showWindow()
        return false
    }

    /// Command+Q, the menu, logout and a quit Apple event all end here.
    func applicationWillTerminate(_: Notification) {
        store.quit()
    }

    func windowDidBecomeKey(_: Notification) {
        store.send("focused")
    }

    func windowWillClose(_: Notification) {
        if let tabs = window?.contentViewController as? SettingsTabs { lastTab = tabs.selectedTabViewItemIndex }
        window = nil
        store.send("closed")
    }

    @objc func showWindow() {
        let window = window ?? makeWindow()
        // An accessory app is never active by itself, and the person just asked for this window.
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        follow()
    }

    private func makeWindow() -> NSWindow {
        isIntro = store.model.screen != .settings
        let content: NSViewController
        if isIntro {
            content = PageController(IntroPage(), size: SettingsTabs.size)
            content.title = "Nitfix"
        } else {
            let tabs = SettingsTabs()
            // General says what is missing.
            tabs.selectedTabViewItemIndex = store.model.ready ? lastTab : 0
            content = tabs
        }
        let new = NSWindow(contentViewController: content)
        new.styleMask = [.titled, .closable]
        new.isReleasedWhenClosed = false
        new.delegate = self
        new.center()
        window = new
        return new
    }

    private func follow() {
        menu.update()
        guard let window else { return }
        if isIntro, store.model.screen == .settings {
            window.close()
            showWindow()
        } else if let notice = store.model.notice, window.attachedSheet == nil {
            let alert = NSAlert()
            alert.messageText = "That did not work"
            alert.informativeText = notice
            // Otherwise macOS refuses to quit or log out while it is open.
            alert.window.preventsApplicationTerminationWhenModal = false
            alert.beginSheetModal(for: window) { _ in
                // A newer message still has to be read.
                if self.store.model.notice == notice { self.store.send("dismiss-notice") } else { self.follow() }
            }
        }
    }

    /// Never visible, but it gives the windows their usual shortcuts.
    private func mainMenu() -> NSMenu {
        let app = NSMenu()
        app.addItem(withTitle: "Settings…", action: #selector(showWindow), keyEquivalent: ",").target = self
        app.addItem(withTitle: "Quit Nitfix", action: #selector(NSApplication.terminate), keyEquivalent: "q")
        // For the fields of the app picker.
        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll), keyEquivalent: "a")
        let window = NSMenu(title: "Window")
        window.addItem(withTitle: "Close", action: #selector(NSWindow.performClose), keyEquivalent: "w")
        let bar = NSMenu()
        for menu in [app, edit, window] {
            bar.addItem(withTitle: menu.title, action: nil, keyEquivalent: "").submenu = menu
        }
        return bar
    }
}
