import SwiftUI

#if os(macOS)
import AppKit

/// The app's one window: whether Quick Look can use Peek, and what to do
/// when it cannot.
struct SetupView: View {
    @State private var status = QuickLookStatus()
    @State private var guide = SettingsGuide()

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            HStack(spacing: 14) {
                Image(nsImage: NSApp.applicationIconImage)
                    .resizable()
                    .frame(width: 64, height: 64)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Peek").font(.title.bold())
                    Text("Quick Look previews for notebooks, Markdown and code.")
                        .foregroundStyle(.secondary)
                }
            }

            VStack(spacing: 10) {
                if status.translocated {
                    StatusRow(
                        symbol: "exclamationmark.triangle.fill", tint: .orange,
                        title: "Move Peek to Applications",
                        detail: "Peek runs from a temporary copy. Move it to the Applications folder, then open it again.")
                } else {
                    ForEach(status.otherCopies, id: \.self) { copy in
                        StatusRow(
                            symbol: "exclamationmark.triangle.fill", tint: .orange,
                            title: "Another copy of Peek is installed",
                            detail: "With two copies, Quick Look uses neither. Move this copy to the Trash: \(copy.path)"
                        ) {
                            Button("Show in Finder") {
                                NSWorkspace.shared.activateFileViewerSelecting([copy])
                            }
                        }
                    }
                    extensionRow
                }
            }

            HStack(alignment: .firstTextBaseline) {
                Text("Peek does not need to stay open. Quick Look starts it when it needs it.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer()
                if let notices = Bundle.main.url(forResource: "Acknowledgements", withExtension: "html") {
                    Button("Acknowledgements") { NSWorkspace.shared.open(notices) }
                        .buttonStyle(.link)
                }
                Button("Done") { NSApp.terminate(nil) }
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(24)
        .frame(width: 500)
        .task { await status.refresh() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            Task { await status.refresh() }
        }
        // While the guide shows, notice the switches as soon as they change.
        // In the sandbox they cannot be read; the guide then stays until
        // System Settings closes.
        .task(id: [guide.isShown, status.extensions != .unknown]) {
            while guide.isShown, status.extensions != .unknown, !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(500))
                await status.refresh()
                if status.extensions == .on {
                    guide.close()
                    NSApp.activate()
                }
            }
        }
        .onDisappear { guide.close() }
    }

    @ViewBuilder private var extensionRow: some View {
        switch status.extensions {
        case .on:
            StatusRow(
                symbol: "checkmark.circle.fill", tint: .green, title: "Peek is on",
                detail: "Select a notebook, Markdown or code file in Finder and press Space.")
        case .off:
            StatusRow(
                symbol: "exclamationmark.circle.fill", tint: .orange, title: "Peek is off in Quick Look",
                detail: "Switch on Peek in System Settings. Peek shows you where."
            ) {
                Button("Turn On…", action: showGuide)
            }
        case .unknown:
            StatusRow(
                symbol: "questionmark.circle.fill", tint: .secondary, title: "Check that Peek is on",
                detail: "Peek cannot read its switches in System Settings. Make sure both are on."
            ) {
                Button("Open Settings…", action: showGuide)
            }
        }
    }

    private func showGuide() {
        guide.show()
    }
}

private struct StatusRow<Action: View>: View {
    let symbol: String
    let tint: Color
    let title: String
    let detail: String
    @ViewBuilder var action: () -> Action

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            Image(systemName: symbol)
                .font(.title2)
                .foregroundStyle(tint)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.headline)
                Text(detail)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            Spacer(minLength: 0)
            action()
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 12))
    }
}

extension StatusRow where Action == EmptyView {
    init(symbol: String, tint: Color, title: String, detail: String) {
        self.init(symbol: symbol, tint: tint, title: title, detail: detail) { EmptyView() }
    }
}

#else

/// iOS turns Quick Look extensions on by itself; the app only says where
/// Peek shows.
struct SetupView: View {
    var body: some View {
        VStack(spacing: 16) {
            Image(systemName: "eye")
                .font(.system(size: 48))
                .foregroundStyle(.tint)
            Text("Peek").font(.largeTitle.bold())
            Text("Peek adds previews of notebooks, Markdown and code to the Files app. Open such a file in Files to see it.")
                .multilineTextAlignment(.center)
                .foregroundStyle(.secondary)
        }
        .padding(32)
        .frame(maxWidth: 480)
    }
}
#endif
