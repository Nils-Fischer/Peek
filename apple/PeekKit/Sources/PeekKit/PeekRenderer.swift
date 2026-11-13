import Foundation
import PeekCoreFFI
import UniformTypeIdentifiers

extension UTType {
    /// Declared by the Peek app (UTImportedTypeDeclarations).
    public static let ipynb = UTType(importedAs: "org.jupyter.ipynb", conformingTo: .json)
}

/// A rendered file: HTML, and the output images it links under
/// `PeekWeb.imageBase`. Show it with `PeekWebController.load(_:)`.
public struct RenderedNotebook: Sendable {
    public let html: String
    let images: [String: Image]

    struct Image: Sendable {
        let mime: String
        let data: Data
    }
}

public enum PeekRenderer {
    public struct Failure: LocalizedError, Sendable {
        public let message: String
        public var errorDescription: String? { message }
    }

    /// File contents → document for `PeekWebController`. `name`, the file
    /// name, picks the renderer (notebook, Markdown, code or text) and is
    /// the title. Notebook output images come
    /// apart as bytes: WebKit loads them about twice as fast as base64 in
    /// the HTML. Thread-safe and CPU-bound: call it off the main actor.
    /// `remoteImages`: let https images load. Keep it off in Quick Look.
    public static func render(_ data: Data, name: String?, remoteImages: Bool = false) throws -> RenderedNotebook {
        try render(data, name: name, imageBase: PeekWeb.imageBase, remoteImages: remoteImages)
    }

    /// One self-contained HTML document, images embedded.
    public static func notebookHTML(_ data: Data, name: String?, remoteImages: Bool = false) throws -> String {
        try render(data, name: name, imageBase: nil, remoteImages: remoteImages).html
    }

    private static func render(
        _ data: Data, name: String?, imageBase: String?, remoteImages: Bool
    ) throws -> RenderedNotebook {
        let result = data.withUnsafeBytes { raw in
            peek_render_file(
                raw.bindMemory(to: UInt8.self).baseAddress, raw.count, name, PeekWeb.assetBase, imageBase,
                remoteImages)
        }
        defer { peek_free_result(result) }
        if let error = result.error {
            throw Failure(message: String(cString: error))
        }
        guard let html = result.html else {
            throw Failure(message: "The renderer returned no output.")
        }
        var images: [String: RenderedNotebook.Image] = [:]
        if let list = result.images {
            for image in UnsafeBufferPointer(start: list, count: result.image_count) {
                let bytes = image.data.map { Data(bytes: $0, count: image.len) } ?? Data()
                images[String(cString: image.path)] = .init(mime: String(cString: image.mime), data: bytes)
            }
        }
        return RenderedNotebook(html: String(cString: html), images: images)
    }
}
