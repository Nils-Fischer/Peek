import PeekKit

#if os(macOS)
import AppKit
import Quartz
typealias PlatformViewController = NSViewController
#else
import QuickLook
import UIKit
typealias PlatformViewController = UIViewController
#endif

/// Quick Look preview for notebooks, Markdown, code and other text (macOS
/// Finder, iOS Files).
final class PreviewViewController: PlatformViewController, QLPreviewingController {
    private let web = PeekWebController()

    override func loadView() {
        view = web.webView
        #if os(macOS)
        preferredContentSize = NSSize(width: 960, height: 1000)
        #endif
    }

    func preparePreviewOfFile(at url: URL) async throws {
        let data = try Data(contentsOf: url, options: .mappedIfSafe)
        let name = url.lastPathComponent
        let render = Task.detached(priority: .userInitiated) {
            try PeekRenderer.render(data, name: name)
        }
        // WebKit starts while the file renders. prepare() blocks this
        // thread for about 30 ms, so the render starts first.
        web.prepare()
        await web.load(try await render.value)
    }
}
