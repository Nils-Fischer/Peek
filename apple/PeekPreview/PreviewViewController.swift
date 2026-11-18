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
        let name = url.lastPathComponent
        let render = Task.detached(priority: .userInitiated) {
            let data = try Data(contentsOf: url, options: .mappedIfSafe)
            if url.pathExtension.lowercased() == "plist", data.starts(with: "bplist".utf8) {
                return try PeekRenderer.render(Self.xmlPropertyList(data), name: name)
            }
            return try PeekRenderer.render(data, name: name)
        }
        // WebKit starts while the file renders. prepare() blocks this
        // thread for about 30 ms, so the render starts first.
        web.prepare()
        await web.load(try await render.value)
    }

    private nonisolated static func xmlPropertyList(_ data: Data) throws -> Data {
        let limit = 8 << 20
        guard data.count <= limit else { throw CocoaError(.fileReadTooLarge) }
        let plist = try PropertyListSerialization.propertyList(from: data, options: [], format: nil)
        // A binary plist can refer to the same value many times. Count each
        // use before XML writes it out again.
        var budget = limit
        func count(_ value: Any, depth: Int) throws {
            budget -= 80 + depth * 2
            guard budget >= 0, depth <= 64 else { throw CocoaError(.fileReadTooLarge) }
            switch value {
            case let array as NSArray:
                for item in array { try count(item, depth: depth + 1) }
            case let dictionary as NSDictionary:
                for (key, item) in dictionary {
                    try count(key, depth: depth + 1)
                    try count(item, depth: depth + 1)
                }
            case let string as String:
                budget -= string.utf8.count * 6
            case let bytes as Data:
                budget -= bytes.count * 2
            default: break
            }
            guard budget >= 0 else { throw CocoaError(.fileReadTooLarge) }
        }
        try count(plist, depth: 0)
        return try PropertyListSerialization.data(fromPropertyList: plist, format: .xml, options: 0)
    }
}
