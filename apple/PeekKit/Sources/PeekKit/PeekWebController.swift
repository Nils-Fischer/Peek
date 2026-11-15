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
    /// Output images, served from memory (`RenderedDocument.Part.images`).
    static let imageBase = "peek://local/_img/"
    static let imagePrefix = "/_img/"
    static let documentURL = URL(string: "peek://local/index.html")!
    /// Script message handler; the page posts "shown" once its first part is in.
    static let messageHandler = "peek"
}

/// A WKWebView that shows one rendered document. The document and the bundled
/// web assets are served from memory through the `peek://` scheme, so it
/// works the same in the app and in sandboxed Quick Look extensions.
///
/// The document comes in parts (`RenderedDocument`): the answer to the page
/// request starts with the first part, and each later part is added to the
/// same answer as soon as it is rendered. WebKit parses and shows HTML as it
/// arrives, so no script is needed to add the parts, and the page's CSP and
/// nonce stay as they are.
@MainActor
public final class PeekWebController: NSObject {
    public let webView: WKWebView
    private let handler = SchemeHandler()
    /// Started by `prepare()`; its request waits for the document.
    private var prepared: WKNavigation?
    private var started = false
    private var pendingLoad: (
        id: Int, token: String, navigation: WKNavigation?, continuation: CheckedContinuation<Void, Never>
    )?
    private var loadCount = 0
    private var loadingObservation: NSKeyValueObservation?
    /// Navigation of the last document, until all of it is in the page.
    private var loading: WKNavigation?
    private var complete = true
    private var completeWaiters: [CheckedContinuation<Void, Never>] = []

    public override init() {
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(handler, forURLScheme: PeekWeb.scheme)
        config.websiteDataStore = .nonPersistent()
        let messages = MessageProxy()
        config.userContentController.add(messages, name: PeekWeb.messageHandler)
        webView = WKWebView(frame: .zero, configuration: config)
        super.init()
        messages.controller = self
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
                self.finishComplete()
            }
        }
    }

    /// Folder that relative image links in the notebook (such as
    /// `figs/plot.png`) resolve against. `nil`: they show a placeholder. Only
    /// images are served from it. The caller must hold access to it (a
    /// security-scoped URL in a sandbox). Set it before `load(_:)`.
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

    /// Start the page load before the document exists. WebKit then starts its
    /// web content process (about 100 ms) while the caller renders. The
    /// document request waits in the scheme handler until `load(_:)`.
    /// This call blocks for about 30 ms, so start the render before it.
    /// It does nothing once a load has started.
    public func prepare() {
        guard !started else { return }
        started = true
        prepared = loadDocument()
    }

    /// Show a rendered document and return once its first part is in the
    /// page (avoids a blank flash in Quick Look). The other parts follow
    /// while it shows; `loaded()` waits for them. Also returns when the load
    /// fails, is replaced, or the task is cancelled.
    public func load(_ document: RenderedDocument) async {
        started = true
        loadCount += 1
        let id = loadCount
        await withTaskCancellationHandler {
            await withCheckedContinuation { continuation in
                finishPendingLoad()
                finishComplete()
                handler.show(document)
                let navigation = prepared ?? loadDocument()
                prepared = nil
                pendingLoad = (id, document.token, navigation, continuation)
                loading = navigation
                complete = false
            }
        } onCancel: {
            // Runs later; by then a newer load may wait, which must keep waiting.
            Task { @MainActor in if self.pendingLoad?.id == id { self.finishPendingLoad() } }
        }
    }

    /// Return once all parts of the last document are in the page, or its
    /// load failed or was replaced.
    public func loaded() async {
        guard !complete else { return }
        await withCheckedContinuation { completeWaiters.append($0) }
    }

    /// Resume the waiting `load(_:)` only for its own navigation.
    private func finish(_ navigation: WKNavigation?) {
        if navigation === prepared {
            prepared = nil // failed before the document came; the next load starts again
        }
        if loading == nil || loading === navigation {
            finishComplete()
        }
        guard let pending = pendingLoad, pending.navigation == nil || pending.navigation === navigation
        else { return }
        finishPendingLoad()
    }

    private func finishPendingLoad() {
        pendingLoad?.continuation.resume()
        pendingLoad = nil
    }

    private func finishComplete() {
        complete = true
        loading = nil
        let waiters = completeWaiters
        completeWaiters = []
        for waiter in waiters { waiter.resume() }
    }

    /// Longest wait from "parsed" to "shown". A view that is not on screen
    /// may get no rendering updates, so "shown" may not come before it is.
    private static let paintWait = Duration.milliseconds(100)

    /// From the page's own script (nonce'd): "parsed:<token>" when its first
    /// part is in, "shown:<token>" after the next rendering update, when it
    /// is painted. Messages of an earlier document, still queued after a
    /// newer load began, carry its token and do not count.
    fileprivate func pageSaid(_ message: String) {
        guard let pending = pendingLoad, let colon = message.firstIndex(of: ":"),
              message[message.index(after: colon)...] == pending.token
        else { return }
        switch message[..<colon] {
        case "shown":
            finishPendingLoad()
        case "parsed":
            let id = pending.id
            Task {
                try? await Task.sleep(for: Self.paintWait)
                if pendingLoad?.id == id { finishPendingLoad() }
            }
        default:
            break
        }
    }
}

/// Holds the controller weakly: the content controller keeps its handlers.
@MainActor
private final class MessageProxy: NSObject, WKScriptMessageHandler {
    weak var controller: PeekWebController?

    func userContentController(_ content: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, let body = message.body as? String else { return }
        controller?.pageSaid(body)
    }
}

extension PeekWebController: WKNavigationDelegate {
    /// A new main-frame navigation (for example a `peek://` link) can replace
    /// ours without a failure callback for it; stop waiting then.
    public func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
        if let pending = pendingLoad, let ours = pending.navigation, ours !== navigation {
            finishPendingLoad()
        }
        if let ours = loading, ours !== navigation {
            finishComplete()
        }
    }

    public func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        prepared = nil
        finishPendingLoad()
        finishComplete()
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
    var resourceFolder: URL?
    var onMissing: (() -> Void)?
    /// Output images of the parts so far.
    private var images: [String: RenderedDocument.Image] = [:]
    /// Document requests that came before any document (`prepare()`).
    private var waiting: [any WKURLSchemeTask] = []
    /// The request that gets the current document; parts go straight to it.
    private var documentTask: (any WKURLSchemeTask)?
    /// Parts that came before the request did.
    private var buffered: [Data] = []
    private var hasDocument = false
    /// The document went to a request; parts are not kept, so it cannot go
    /// to a second one.
    private var served = false
    private var ended = false
    /// Counts documents, so that the feed for an older one stops.
    private var generation = 0
    private var cache: [String: Data] = [:]
    private let webRoot = Bundle.module.url(forResource: "Web", withExtension: nil)!
        .standardizedFileURL

    /// Serve `document` to the next document request (or to the one that
    /// waits), and render its other parts in the background.
    func show(_ document: RenderedDocument) {
        stopFeed()
        documentTask?.didFinish()
        documentTask = nil
        images = document.first.images
        buffered = [document.first.html]
        (hasDocument, served, ended) = (true, false, false)
        if !waiting.isEmpty {
            begin(waiting.removeFirst())
        }
        // `next()` blocks while it renders (seconds for a large file), so
        // the feed runs on a GCD queue, not in Swift's cooperative pool. Each
        // part waits for the main thread, which keeps the feed in step with
        // WebKit. An error ends the document after the parts so far.
        let generation = generation
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            while let part = try? document.next() {
                let taken = DispatchQueue.main.sync {
                    MainActor.assumeIsolated { self?.append(part, generation) ?? false }
                }
                guard taken else { return }
            }
            DispatchQueue.main.async {
                MainActor.assumeIsolated { self?.end(generation) }
            }
        }
    }

    private func stopFeed() {
        generation += 1
    }

    private func append(_ part: RenderedDocument.Part, _ generation: Int) -> Bool {
        guard generation == self.generation else { return false }
        images.merge(part.images) { _, new in new }
        if let documentTask {
            documentTask.didReceive(part.html)
        } else {
            buffered.append(part.html)
        }
        return true
    }

    private func end(_ generation: Int) {
        guard generation == self.generation else { return }
        ended = true
        documentTask?.didFinish()
        documentTask = nil
    }

    private func begin(_ task: any WKURLSchemeTask) {
        guard let url = task.request.url else { return }
        served = true
        task.didReceive(
            URLResponse(url: url, mimeType: "text/html", expectedContentLength: -1, textEncodingName: "utf-8"))
        for data in buffered { task.didReceive(data) }
        buffered = []
        if ended {
            task.didFinish()
        } else {
            documentTask = task
        }
    }

    func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
        guard let url = task.request.url else { return }
        let path = url.path
        if path == PeekWeb.documentURL.path {
            if !hasDocument {
                waiting.append(task)
            } else if !served {
                begin(task)
            } else {
                task.didFailWithError(URLError(.resourceUnavailable))
            }
        } else if path.hasPrefix(PeekWeb.imagePrefix) {
            if let image = images[String(path.dropFirst(PeekWeb.imagePrefix.count))] {
                respond(task, url: url, data: image.data, mime: image.mime)
            } else {
                task.didFailWithError(URLError(.fileDoesNotExist))
            }
        } else if path.hasPrefix(PeekWeb.assetPrefix) {
            if let data = asset(String(path.dropFirst(PeekWeb.assetPrefix.count))) {
                respond(task, url: url, data: data, mime: mime(path))
            } else {
                task.didFailWithError(URLError(.fileDoesNotExist))
            }
        } else if let data = besideNotebook(path) {
            respond(task, url: url, data: data, mime: mime(path))
        } else {
            onMissing?()
            if Self.isImage(path), let placeholder = asset("missing-image.svg") {
                respond(task, url: url, data: placeholder, mime: "image/svg+xml")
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

    /// A stopped task must get no more calls. When it is the document's,
    /// the other parts are not needed.
    func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {
        waiting.removeAll { $0 === task }
        if task === documentTask {
            documentTask = nil
            stopFeed()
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

    private func respond(_ task: any WKURLSchemeTask, url: URL, data: Data, mime: String) {
        task.didReceive(
            URLResponse(url: url, mimeType: mime, expectedContentLength: data.count, textEncodingName: nil))
        task.didReceive(data)
        task.didFinish()
    }
}
