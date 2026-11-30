import CoreGraphics
import CoreText
import Foundation
import PeekCoreFFI
import QuickLookThumbnailing

final class ThumbnailProvider: QLThumbnailProvider {
    override func provideThumbnail(
        for request: QLFileThumbnailRequest,
        _ handler: @escaping (QLThumbnailReply?, Error?) -> Void
    ) {
        do {
            let url = request.fileURL
            let data = try Data(contentsOf: url, options: .mappedIfSafe)
            let json = data.withUnsafeBytes { raw in
                peek_thumbnail_json(raw.bindMemory(to: UInt8.self).baseAddress, raw.count, url.lastPathComponent)
            }
            guard let json else { throw CocoaError(.fileReadCorruptFile) }
            defer { peek_free_string(json) }
            let source = try JSONDecoder().decode(Thumbnail.self, from: Data(bytes: json, count: strlen(json)))
            let size = request.maximumSize
            handler(QLThumbnailReply(contextSize: size, drawing: { context in
                // The context has pixels (size × scale) and no scale transform.
                let scale = CGFloat(context.width) / size.width
                context.scaleBy(x: scale, y: scale)
                source.draw(in: context, size: size)
                return true
            }), nil)
        } catch {
            handler(nil, error)
        }
    }
}

private struct Thumbnail: Decodable {
    struct Run: Decodable {
        var text: String
        var `class`: String
    }

    struct Palette: Decodable {
        var background: UInt32
        var foreground: UInt32
        var classes: [String: UInt32]
    }

    var lines: [[Run]]
    var light: Palette
    var dark: Palette

    func draw(in context: CGContext, size: CGSize) {
        let palette = Self.isDark ? dark : light
        let bounds = CGRect(origin: .zero, size: size)
        context.setFillColor(Self.colour(palette.background))
        context.fill(bounds)
        let inset = min(size.width, size.height) * 0.05
        context.clip(to: bounds.insetBy(dx: inset, dy: inset))
        context.textMatrix = .identity
        let fontSize = max(5, min(12, size.width / 26))
        let font = CTFontCreateWithName("Menlo" as CFString, fontSize, nil)
        let fontKey = NSAttributedString.Key(kCTFontAttributeName as String)
        let colourKey = NSAttributedString.Key(kCTForegroundColorAttributeName as String)
        var y = size.height - inset - fontSize
        for line in lines {
            guard y >= inset else { break }
            let attributed = NSMutableAttributedString(string: "")
            for run in line {
                let rgb = palette.classes[run.class] ?? palette.foreground
                let text = run.text.replacingOccurrences(of: "\t", with: "    ")
                attributed.append(NSAttributedString(string: text, attributes: [
                    fontKey: font, colourKey: Self.colour(rgb),
                ]))
            }
            context.textPosition = CGPoint(x: inset, y: y)
            CTLineDraw(CTLineCreateWithAttributedString(attributed), context)
            y -= fontSize * 1.3
        }
    }

    private static func colour(_ rgb: UInt32) -> CGColor {
        func channel(_ shift: Int) -> CGFloat { CGFloat((rgb >> shift) & 255) / 255 }
        return CGColor(srgbRed: channel(16), green: channel(8), blue: channel(0), alpha: 1)
    }

    private static var isDark: Bool {
        #if os(macOS)
        NSAppearance.currentDrawing().bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        #else
        UITraitCollection.current.userInterfaceStyle == .dark
        #endif
    }
}

#if os(macOS)
import AppKit
#else
import UIKit
#endif
