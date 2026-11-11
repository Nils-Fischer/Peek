import Foundation
import UniformTypeIdentifiers
import WebKit

#if os(macOS)
import AppKit
#endif

enum PeekWeb {
    static let scheme = "peek"
    /// Rendered documents link KaTeX and peek.js from here. Not `assets/`:
    /// notebooks often link their own images from a folder of that name.
    static let assetBase = "peek://local/_peek/"
    static let assetPrefix = "/_peek/"
    /// Output images, served from memory (`RenderedNotebook.images`).
    static let imageBase = "peek://local/_img/"
    static let imagePrefix = "/_img/"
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
    private var pendingLoad: (id: Int, navigation: WKNavigation?, continuation: CheckedContinuation<Void, Never>)?
    private var loadCount = 0
    private var loadingObservation: NSKeyValueObservation?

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
        // Safety net: WebKit does not always report a navigation that another
        // one replaced (for example one the policy then cancelled). Once the
        // view stops loading, nothing pending can finish, so stop waiting.
        loadingObservation = webView.observe(\.isLoading, options: [.new]) { [weak self] _, _ in
            Task { @MainActor in
                guard let self, !self.webView.isLoading else { return }
                self.finishPendingLoad()
            }
        }
    }

    /// Folder that relative image links in the notebook (such as
    /// `figs/plot.png`) resolve against. `nil`: they show a placeholder. Only
    /// images are served from it. The caller must hold access to it (a
    /// security-scoped URL in a sandbox).
    public var resourceFolder: URL? {
        get { handler.resourceFolder }
        set { handler.resourceFolder = newValue.map(SchemeHandler.canonical) }
    }

    /// Navigations this controller started and that the policy lets through.
    private var ownLoads = 0

    @discardableResult
    private func loadDocument() -> WKNavigation? {
        ownLoads += 1
        return webView.load(URLRequest(url: PeekWeb.documentURL))
    }

    /// Called when the page asks for a file next to the notebook that
    /// `resourceFolder` cannot give.
    public var onMissingResource: (() -> Void)? {
        get { handler.onMissing }
        set { handler.onMissing = newValue }
    }

    /// Load the current document again, for example after `resourceFolder` changed.
    public func reload() {
        guard handler.document != nil else { return }
        loadDocument()
    }

    /// Start the page load before the document exists. WebKit then starts its
    /// web content process (about 100 ms) while the caller renders. The
    /// document request waits in the scheme handler until `load(html:)`.
    /// This call blocks for about 30 ms, so start the render before it.
    /// It does nothing once a load has started.
    public func prepare() {
        guard !started else { return }
        started = true
        prepared = loadDocument()
    }

    /// Show a rendered notebook and return once it has loaded (avoids a blank
    /// flash in Quick Look). Also returns when the load fails, is replaced,
    /// or the task is cancelled.
    public func load(_ notebook: RenderedNotebook) async {
        await load(html: notebook.html, images: notebook.images)
    }

    /// Show an HTML document that embeds its images; see `load(_:)`.
    public func load(html: String) async {
        await load(html: html, images: [:])
    }

    private func load(html: String, images: [String: RenderedNotebook.Image]) async {
        started = true
        loadCount += 1
        let id = loadCount
        await withTaskCancellationHandler {
            await withCheckedContinuation { continuation in
                finishPendingLoad()
                handler.images = images
                handler.document = Data(html.utf8)
                let navigation = prepared ?? loadDocument()
                prepared = nil
                pendingLoad = (id, navigation, continuation)
            }
        } onCancel: {
            // Runs later; by then a newer load may wait, which must keep waiting.
            Task { @MainActor in if self.pendingLoad?.id == id { self.finishPendingLoad() } }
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

    /// The page may only show our document. Allowed: loads this controller
    /// started, and in-page anchor links. Clicked web and mail links open in
    /// the default app. Everything else is cancelled: notebooks are
    /// untrusted, and `<meta http-equiv="refresh">` could otherwise load
    /// another page (with its own scripts) or a web address.
    public func webView(
        _ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction
    ) async -> WKNavigationActionPolicy {
        guard let url = navigationAction.request.url else { return .cancel }
        let isDocument = url.scheme == PeekWeb.scheme && url.path == PeekWeb.documentURL.path
        let isMainFrame = navigationAction.targetFrame?.isMainFrame ?? false
        let clicked = navigationAction.navigationType == .linkActivated
        if isDocument, isMainFrame {
            if url.fragment == nil, ownLoads > 0 {
                ownLoads -= 1
                return .allow
            }
            if clicked, url.fragment != nil { return .allow }
            return .cancel
        }
        if clicked, ["http", "https", "mailto"].contains(url.scheme?.lowercased() ?? "") {
            #if os(macOS)
            NSWorkspace.shared.open(url)
            #endif
        }
        return .cancel
    }
}

@MainActor
private final class SchemeHandler: NSObject, WKURLSchemeHandler {
    /// `nil` until rendered; document requests wait for it.
    var document: Data? {
        didSet { if let document { answerWaiting(with: document) } }
    }
    var resourceFolder: URL?
    var onMissing: (() -> Void)?
    var images: [String: RenderedNotebook.Image] = [:]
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
        } else if path.hasPrefix(PeekWeb.imagePrefix) {
            if let image = images[String(path.dropFirst(PeekWeb.imagePrefix.count))] {
                respond(task, url: url, data: image.data, mime: image.mime, encoding: nil)
            } else {
                task.didFailWithError(URLError(.fileDoesNotExist))
            }
        } else if path.hasPrefix(PeekWeb.assetPrefix) {
            if let data = asset(String(path.dropFirst(PeekWeb.assetPrefix.count))) {
                respond(task, url: url, data: data, mime: mime(path), encoding: nil)
            } else {
                task.didFailWithError(URLError(.fileDoesNotExist))
            }
        } else if let data = besideNotebook(path) {
            respond(task, url: url, data: data, mime: mime(path), encoding: nil)
        } else {
            onMissing?()
            if Self.isImage(path), let placeholder = asset("missing-image.svg") {
                respond(task, url: url, data: placeholder, mime: "image/svg+xml", encoding: nil)
            } else {
                task.didFailWithError(URLError(.fileDoesNotExist))
            }
        }
    }

    /// An image under `resourceFolder`, never outside it (symlinks resolved).
    /// Read on the main thread: notebook images are small, and the page
    /// waits for them anyway.
    private func besideNotebook(_ path: String) -> Data? {
        guard let folder = resourceFolder, Self.isImage(path) else { return nil }
        let file = Self.canonical(folder.appendingPathComponent(String(path.dropFirst())))
        guard file.path.hasPrefix(folder.path + "/") else { return nil }
        return try? Data(contentsOf: file, options: .mappedIfSafe)
    }

    nonisolated static func canonical(_ url: URL) -> URL {
        url.standardizedFileURL.resolvingSymlinksInPath()
    }

    private static func isImage(_ path: String) -> Bool {
        let ext = (path as NSString).pathExtension
        return UTType(filenameExtension: ext)?.conforms(to: .image) ?? false
    }

    private func mime(_ path: String) -> String {
        let ext = (path as NSString).pathExtension
        return UTType(filenameExtension: ext)?.preferredMIMEType ?? "application/octet-stream"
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
