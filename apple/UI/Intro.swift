import SwiftUI

/// What a person sees before Nitfix does anything, and what macOS has to allow right after.
struct IntroPage: View {
    private let store = Store.shared

    var body: some View {
        if store.model.screen == .welcome { welcome } else { access }
    }

    private var welcome: some View {
        page("Welcome to Nitfix", "Choose what to fix on this Mac. You can change it at any time.") {
            ForEach(store.model.fixes) { section in
                Section(section.title) {
                    ForEach(section.rows) { row in
                        LabeledContent {
                            Toggle(row.title, isOn: Binding(get: { row.on }, set: { _ in store.send("choose", ["id": row.id]) }))
                                .labelsHidden()
                                .accessibilityIdentifier("choose-\(row.id)")
                        } label: {
                            Words(row.title, row.detail)
                        }
                    }
                }
            }
        } foot: {
            Toggle("Launch at login", isOn: Binding(get: { store.model.chooseLogin }, set: { _ in store.send("choose-login") }))
                .toggleStyle(.switch)
                .controlSize(.small)
                .accessibilityIdentifier("choose-launch-at-login")
            Spacer()
            Button("Turn on") { store.send("confirm") }
                .keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("turn-on")
        }
    }

    private var access: some View {
        let ready = store.model.ready
        return page("One more step", ready ? "Everything is ready." : "macOS needs your permission for these. Turn on Nitfix in each place.") {
            Section { NeedRows(needs: store.model.needs) }
        } foot: {
            Spacer()
            if ready {
                Button("Done", action: finish).keyboardShortcut(.defaultAction).accessibilityIdentifier("finish")
            } else {
                Button("Do this later", action: finish).accessibilityIdentifier("finish")
            }
        }
    }

    private func finish() { store.send("closed") }

    /// The foot stays in view while the list scrolls.
    private func page(
        _ title: String, _ words: String, @ViewBuilder rows: () -> some View, @ViewBuilder foot: () -> some View
    ) -> some View {
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(.title.bold()).accessibilityAddTraits(.isHeader)
                Text(words).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding([.horizontal, .top], 24)
            Form(content: rows).formStyle(.grouped).toggleStyle(.switch).controlSize(.small)
            Divider()
            HStack(content: foot).padding(16)
        }
    }
}
