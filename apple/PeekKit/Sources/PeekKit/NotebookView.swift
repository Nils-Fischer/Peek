import SwiftUI
import WebKit

/// Renders notebook data and shows it, with loading and error states.
public struct NotebookView: View {
    let data: Data
    let title: String?
    @State private var html: String?
    @State private var failure: String?

    public init(data: Data, title: String?) {
        self.data = data
        self.title = title
    }

    /// The web view exists from the start, so WebKit starts while the
    /// notebook renders.
    public var body: some View {
        Group {
            if let failure {
                ContentUnavailableView(
                    "Cannot Show Notebook", systemImage: "exclamationmark.triangle",
                    description: Text(failure))
            } else {
                HTMLView(html: html)
                    .overlay { if html == nil { ProgressView() } }
            }
        }
        .task(id: data) {
            let (data, title) = (data, title)
            (html, failure) = (nil, nil)
            let result = await Task.detached(priority: .userInitiated) {
                Result { try PeekRenderer.notebookHTML(data, title: title) }
            }.value
            // A newer `data` cancels this task; its render must not win.
            guard !Task.isCancelled else { return }
            switch result {
            case .success(let rendered): html = rendered
            case .failure(let error): failure = error.localizedDescription
            }
        }
    }
}

/// Loads each new document once; SwiftUI calls update for unrelated changes too.
@MainActor
private final class HTMLCoordinator {
    let web = PeekWebController()
    private var shown: String?

    /// Deferred, so that the render in `.task` usually starts first:
    /// `PeekWebController.prepare()` blocks the main thread for about 30 ms.
    func prepare() {
        Task { web.prepare() }
    }

    func show(_ html: String?) {
        guard let html, html != shown else { return }
        shown = html
        Task { await web.load(html: html) }
    }
}

#if os(macOS)
private struct HTMLView: NSViewRepresentable {
    let html: String?
    func makeCoordinator() -> HTMLCoordinator { HTMLCoordinator() }
    func makeNSView(context: Context) -> WKWebView {
        context.coordinator.prepare()
        return context.coordinator.web.webView
    }
    func updateNSView(_ view: WKWebView, context: Context) {
        context.coordinator.show(html)
    }
}
#else
private struct HTMLView: UIViewRepresentable {
    let html: String?
    func makeCoordinator() -> HTMLCoordinator { HTMLCoordinator() }
    func makeUIView(context: Context) -> WKWebView {
        context.coordinator.prepare()
        return context.coordinator.web.webView
    }
    func updateUIView(_ view: WKWebView, context: Context) {
        context.coordinator.show(html)
    }
}
#endif
