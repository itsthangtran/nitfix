import AppKit
import SwiftUI

/// The standard macOS settings window: a toolbar with one tab per page.
@MainActor
final class SettingsTabs: NSTabViewController {
    static let size = NSSize(width: 540, height: 560)

    init() {
        super.init(nibName: nil, bundle: nil)
        tabStyle = .toolbar
        add("General", "gearshape", GeneralPage())
        add("Fixes", "wand.and.stars", FeaturePage(sections: \.fixes))
        add("Menu", "filemenu.and.selection", FeaturePage(sections: \.actions))
        add("Finder", "folder", FeaturePage(sections: \.finder))
    }

    @available(*, unavailable) required init?(coder _: NSCoder) { fatalError("not used") }

    private func add(_ title: String, _ symbol: String, _ page: some View) {
        let controller = PageController(page, size: Self.size)
        controller.title = title
        let item = NSTabViewItem(viewController: controller)
        item.label = title
        item.image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)
        addTabViewItem(item)
    }
}

/// A page of fixed size. The size SwiftUI would pick for a scrolling form makes the window jump between tabs.
final class PageController<Page: View>: NSHostingController<Page> {
    init(_ page: Page, size: NSSize) {
        super.init(rootView: page)
        sizingOptions = []
        view.frame.size = size
        preferredContentSize = size
    }

    @available(*, unavailable) required init?(coder _: NSCoder) { fatalError("not used") }
}

struct GeneralPage: View {
    private let store = Store.shared

    var body: some View {
        let model = store.model
        Form {
            Section("App") {
                Toggle("Launch at login", isOn: Binding(get: { model.login }, set: { store.send("launch-at-login", ["on": $0]) }))
                    .accessibilityIdentifier("switch-launch-at-login")
                if model.loginNeedsApproval {
                    LabeledContent {
                        Button("Open Settings") { store.send("open-login-settings") }
                            .accessibilityIdentifier("open-login-items")
                    } label: {
                        Words("Approval needed", "Turn on Nitfix under Open at Login.")
                    }
                }
            }
            if !model.needs.isEmpty {
                Section("Permissions") { NeedRows(needs: model.needs) }
            }
            Section("About") {
                LabeledContent("Version", value: model.version)
                LabeledContent("Source code") {
                    Link("GitHub", destination: URL(string: "https://github.com/itsthangtran/nitfix")!)
                        .accessibilityIdentifier("open-github")
                }
            }
        }
        .formStyle(.grouped)
    }
}

/// What macOS has to allow, with a button for everything that is missing.
struct NeedRows: View {
    let needs: [Need]

    var body: some View {
        ForEach(needs) { need in
            LabeledContent {
                if need.on {
                    Label("On", systemImage: "checkmark.circle.fill").foregroundStyle(.green)
                } else {
                    Button("Open Settings") { Store.shared.send("allow", ["need": need.id]) }
                        .accessibilityLabel("Open Settings for \(need.name)")
                        .accessibilityIdentifier("open-\(need.id)")
                }
            } label: {
                Words(need.name, need.reason)
            }
        }
    }
}

struct FeaturePage: View {
    let sections: KeyPath<Model, [FeatureSection]>

    var body: some View {
        Form {
            ForEach(Store.shared.model[keyPath: sections]) { section in
                Section {
                    ForEach(section.rows) { FeatureRow(feature: $0) }
                } header: {
                    Text(section.title)
                } footer: {
                    if let note = section.note { Text(note) }
                }
            }
        }
        .formStyle(.grouped)
    }
}

struct FeatureRow: View {
    let feature: Feature

    var body: some View {
        LabeledContent {
            HStack(spacing: 12) {
                if feature.on, feature.takesShortcut { ShortcutRecorder(feature: feature) }
                Toggle(feature.title, isOn: Binding(get: { feature.on }, set: { enable($0) }))
                    .labelsHidden()
                    .toggleStyle(.switch)
                    .accessibilityIdentifier("switch-\(feature.id)")
            }
        } label: {
            HStack(alignment: .firstTextBaseline) {
                Words(feature.title, feature.detail)
                if feature.experimental { Text("Experimental").font(.caption).foregroundStyle(.orange) }
            }
        }
        if feature.on {
            if let problem = feature.problem {
                LabeledContent {
                    Button("Try again") { enable(true) }.accessibilityIdentifier("retry-\(feature.id)")
                } label: {
                    Label(problem, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                }
            }
            ForEach(feature.options) { OptionRow(feature: feature.id, option: $0) }
        }
    }

    private func enable(_ on: Bool) {
        Store.shared.send("enable", ["id": feature.id, "on": on])
    }
}

/// A name with its explanation below.
struct Words: View {
    let title: String
    let detail: String

    init(_ title: String, _ detail: String) {
        self.title = title
        self.detail = detail
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
            Text(detail).font(.subheadline).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}
