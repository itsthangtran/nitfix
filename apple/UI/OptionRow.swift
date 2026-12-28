import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// An extra setting, below the feature it belongs to.
struct OptionRow: View {
    let feature: String
    let option: Option
    @State private var editing = false

    var body: some View {
        LabeledContent {
            switch option.value {
            case let .choice(value, choices):
                Picker(option.label, selection: Binding(get: { value }, set: { save(.choice($0)) })) {
                    ForEach(choices, id: \.first) { Text($0[1]).tag($0[0]) }
                }
                .labelsHidden()
                .fixedSize()
                .accessibilityIdentifier(identifier)
            case let .apps(apps):
                Button(apps.isEmpty ? "None" : apps.count == 1 ? name(apps[0]) : "\(apps.count) apps") { editing = true }
                    .accessibilityIdentifier(identifier)
                    .popover(isPresented: $editing, arrowEdge: .bottom) { appList(apps) }
            }
        } label: {
            Label(option.label, systemImage: "arrow.turn.down.right").foregroundStyle(.secondary)
        }
    }

    private var identifier: String { "option-\(feature)-\(option.id)" }

    private func save(_ value: OptionValue) {
        Store.shared.send(.setOption(id: feature, key: option.id, value: value))
    }

    private func appList(_ apps: [String]) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(apps, id: \.self) { app in
                HStack {
                    if let path = NSWorkspace.shared.urlForApplication(withBundleIdentifier: app)?.path {
                        Image(nsImage: NSWorkspace.shared.icon(forFile: path)).resizable().frame(width: 20, height: 20)
                    }
                    Text(name(app))
                    Spacer()
                    Button("Remove \(name(app))", systemImage: "minus.circle") { save(.apps(apps.filter { $0 != app })) }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                }
            }
            Button("Add app…") { add(to: apps) }.accessibilityIdentifier("\(identifier)-add")
        }
        .padding(12)
        .frame(width: 260, alignment: .leading)
    }

    private func name(_ app: String) -> String {
        guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: app) else { return app }
        return url.deletingPathExtension().lastPathComponent
    }

    private func add(to apps: [String]) {
        editing = false
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.application]
        panel.allowsMultipleSelection = true
        panel.directoryURL = URL(filePath: "/Applications")
        panel.prompt = "Add"
        panel.preventsApplicationTerminationWhenModal = false
        // The key window can still be the closing list.
        guard let window = NSApp.mainWindow else { return }
        panel.beginSheetModal(for: window) { answer in
            guard answer == .OK else { return }
            var all = apps
            for url in panel.urls {
                guard let app = Bundle(url: url)?.bundleIdentifier else {
                    let name = url.deletingPathExtension().lastPathComponent
                    Store.shared.send(.report(message: "\(name) is not an app Nitfix can recognize."))
                    continue
                }
                if !all.contains(app) { all.append(app) }
            }
            if all != apps { save(.apps(all)) }
        }
    }
}
