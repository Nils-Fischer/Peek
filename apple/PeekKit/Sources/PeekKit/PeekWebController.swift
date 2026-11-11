import Foundation
import UniformTypeIdentifiers
import WebKit

#if os(macOS)
import AppKit
#endif

enum PeekWeb {
    static let scheme = "peek"
    /// Rendered documents link KaTeX and peek.js from here.
    static let assetBase = "peek://local/assets/"
    static let documentURL = URL(string: "peek://local/index.html")!
}

/// A WKWebView that shows one rendered document. The document and the bundled
/// web assets are served from memory through the `peek://` scheme, so it
/// works the same in the app and in sandboxed Quick Look extensions.
@MainActor
public final class PeekWebController: NSObject {
    public let webView: WKWebView
    private let handler = SchemeHandler()
    /// Started by `prepare()`; its request waits for the document.
    private var prepared: WKNavigation?
    private var started = false
    private var pendingLoad: (navigation: WKNavigation?, continuation: CheckedContinuation<Void, Never>)?

    public override init() {
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(handler, forURLScheme: PeekWeb.scheme)
        config.websiteDataStore = .nonPersistent()
        webView = WKWebView(frame: .zero, configuration: config)
        super.init()
        webView.navigationDelegate = self
        #if os(macOS)
        webView.allowsMagnification = true
        #endif
    }

    /// Start the page load before the document exists. WebKit then starts its
    /// web content process (about 100 ms) while the caller renders. The
    /// document request waits in the scheme handler until `load(html:)`.
    /// This call blocks for about 30 ms, so start the render before it.
    /// It does nothing once a load has started.
    public func prepare() {
        guard !started else { return }
        started = true
        prepared = webView.load(URLRequest(url: PeekWeb.documentURL))
    }

    /// Show `html` and return once it has loaded (avoids a blank flash in Quick Look).
    /// Also returns when the load fails, is replaced, or the task is cancelled.
    public func load(html: String) async {
        started = true
        await withTaskCancellationHandler {
            await withCheckedContinuation { continuation in
                finishPendingLoad()
                handler.document = Data(html.utf8)
                let navigation = prepared ?? webView.load(URLRequest(url: PeekWeb.documentURL))
                prepared = nil
                pendingLoad = (navigation, continuation)
            }
        } onCancel: {
            Task { @MainActor in self.finishPendingLoad() }
        }
    }

    /// Resume the waiting `load(html:)` only for its own navigation.
    private func finish(_ navigation: WKNavigation?) {
        if navigation === prepared {
            prepared = nil // failed before the document came; the next load starts again
        }
        guard let pending = pendingLoad, pending.navigation == nil || pending.navigation === navigation
        else { return }
        finishPendingLoad()
    }

    private func finishPendingLoad() {
        pendingLoad?.continuation.resume()
        pendingLoad = nil
    }
}

extension PeekWebController: WKNavigationDelegate {
    /// A new main-frame navigation (for example a `peek://` link) can replace
    /// ours without a failure callback for it; stop waiting then.
    public func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
        if let pending = pendingLoad, let ours = pending.navigation, ours !== navigation {
            finishPendingLoad()
        }
    }

    public func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        prepared = nil
        finishPendingLoad()
    }

    public func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        finish(navigation)
    }

    public func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) {
        finish(navigation)
    }

    public func webView(
        _ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
        withError error: any Error
    ) {
        finish(navigation)
    }

    /// In-page anchors stay; other links open in the default browser.
    public func webView(
        _ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction
    ) async -> WKNavigationActionPolicy {
        guard navigationAction.navigationType == .linkActivated,
              let url = navigationAction.request.url
        else { return .allow }
        if url.scheme == PeekWeb.scheme { return .allow }
        #if os(macOS)
        NSWorkspace.shared.open(url)
        #endif
        return .cancel
    }
}

@MainActor
private final class SchemeHandler: NSObject, WKURLSchemeHandler {
    /// `nil` until rendered; document requests wait for it.
    var document: Data? {
        didSet { if let document { answerWaiting(with: document) } }
    }
    private var waiting: [any WKURLSchemeTask] = []
    private var cache: [String: Data] = [:]
    private let webRoot = Bundle.module.url(forResource: "Web", withExtension: nil)!
        .standardizedFileURL

    func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
        guard let url = task.request.url else { return }
        let path = url.path
        if path == PeekWeb.documentURL.path {
            if let document {
                respond(task, url: url, data: document, mime: "text/html", encoding: "utf-8")
            } else {
                waiting.append(task)
            }
        } else if path.hasPrefix("/assets/"), let data = asset(String(path.dropFirst(8))) {
            let ext = (path as NSString).pathExtension
            let mime = UTType(filenameExtension: ext)?.preferredMIMEType ?? "application/octet-stream"
            respond(task, url: url, data: data, mime: mime, encoding: nil)
        } else {
            task.didFailWithError(URLError(.fileDoesNotExist))
        }
    }

    /// A stopped task must get no more calls.
    func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {
        waiting.removeAll { $0 === task }
    }

    private func answerWaiting(with document: Data) {
        let tasks = waiting
        waiting = []
        for task in tasks {
            guard let url = task.request.url else { continue }
            respond(task, url: url, data: document, mime: "text/html", encoding: "utf-8")
        }
    }

    private func asset(_ relative: String) -> Data? {
        if let hit = cache[relative] { return hit }
        let file = webRoot.appendingPathComponent(relative).standardizedFileURL
        guard file.path.hasPrefix(webRoot.path + "/"),
              let data = try? Data(contentsOf: file)
        else { return nil }
        cache[relative] = data
        return data
    }

    private func respond(
        _ task: any WKURLSchemeTask, url: URL, data: Data, mime: String, encoding: String?
    ) {
        task.didReceive(
            URLResponse(url: url, mimeType: mime, expectedContentLength: data.count,
                        textEncodingName: encoding))
        task.didReceive(data)
        task.didFinish()
    }
}
