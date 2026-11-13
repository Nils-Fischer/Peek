#if os(macOS)
import AppKit
import PeekKit
import SwiftUI

struct WelcomeView: View {
    @Environment(\.openDocument) private var openDocument

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack(spacing: 14) {
                Image(nsImage: NSApp.applicationIconImage)
                    .resizable()
                    .frame(width: 56, height: 56)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Peek").font(.title.bold())
                    Text("Quick Look previews for notebooks, Markdown and code.")
                        .foregroundStyle(.secondary)
                }
            }

            VStack(alignment: .leading, spacing: 10) {
                Label("Select a notebook, Markdown or code file in Finder and press Space.", systemImage: "space")
                Label {
                    Text("No preview? Turn on Peek in System Settings › General › Login Items & Extensions › Quick Look.")
                } icon: {
                    Image(systemName: "gearshape")
                }
            }
            .fixedSize(horizontal: false, vertical: true)

            HStack {
                Button("Open Extension Settings") {
                    let url = URL(string: "x-apple.systempreferences:com.apple.LoginItems-Settings.extension")!
                    NSWorkspace.shared.open(url)
                }
                Spacer()
                Button("Open File…", action: chooseFile)
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(24)
        .frame(width: 460)
    }

    private func chooseFile() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.ipynb, .text]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        Task { try? await openDocument(at: url) }
    }
}
#endif
