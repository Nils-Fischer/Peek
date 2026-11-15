import Foundation
import PeekCoreFFI
import UniformTypeIdentifiers

extension UTType {
    /// Declared by the Peek app (UTImportedTypeDeclarations).
    public static let ipynb = UTType(importedAs: "org.jupyter.ipynb", conformingTo: .json)
}

/// A rendered file, in parts: the first part (the document's head and its
/// first screen) is done; `next()` renders the others, in order. Joined, the
/// parts are one HTML document. Show it with `PeekWebController.load(_:)`;
/// it can be shown once.
public final class RenderedDocument: @unchecked Sendable {
    let first: Part
    /// Names this document in the page's messages to the web view.
    let token: String
    private let stream: OpaquePointer
    /// `peek_stream_next` calls must not overlap.
    private let lock = NSLock()

    struct Part: Sendable {
        let html: Data
        /// Output images that this part links under `PeekWeb.imageBase`.
        let images: [String: Image]
    }

    struct Image: Sendable {
        let mime: String
        let data: Data
    }

    fileprivate init(stream: OpaquePointer, token: String) throws {
        self.stream = stream
        self.token = token
        guard let first = try Self.next(stream) else {
            peek_stream_free(stream)
            throw PeekRenderer.Failure(message: "The renderer returned no output.")
        }
        self.first = first
    }

    deinit { peek_stream_free(stream) }

    /// The next part, or `nil` after the last. Blocks while it renders
    /// (CPU-bound, on all cores): call it off the main actor.
    func next() throws -> Part? {
        try lock.withLock { try Self.next(stream) }
    }

    private static func next(_ stream: OpaquePointer) throws -> Part? {
        let result = peek_stream_next(stream)
        defer { peek_free_result(result) }
        if let error = result.error {
            throw PeekRenderer.Failure(message: String(cString: error))
        }
        guard let html = result.html else { return nil }
        return Part(html: Data(bytes: html, count: strlen(html)), images: images(result))
    }
}

private func images(_ result: PeekRenderResult) -> [String: RenderedDocument.Image] {
    var images: [String: RenderedDocument.Image] = [:]
    if let list = result.images {
        for image in UnsafeBufferPointer(start: list, count: result.image_count) {
            let bytes = image.data.map { Data(bytes: $0, count: image.len) } ?? Data()
            images[String(cString: image.path)] = .init(mime: String(cString: image.mime), data: bytes)
        }
    }
    return images
}

public enum PeekRenderer {
    public struct Failure: LocalizedError, Sendable {
        public let message: String
        public var errorDescription: String? { message }
    }

    /// File contents → document for `PeekWebController`, with its first part
    /// rendered. `name`, the file name, picks the renderer (notebook,
    /// Markdown, code or text) and is the title. Notebook output images come
    /// apart as bytes: WebKit loads them about twice as fast as base64 in
    /// the HTML. Thread-safe and CPU-bound: call it off the main actor.
    /// `remoteImages`: let https images load. Keep it off in Quick Look.
    public static func render(_ data: Data, name: String?, remoteImages: Bool = false) throws -> RenderedDocument {
        let token = UUID().uuidString
        let start = data.withUnsafeBytes { raw in
            peek_stream_new(
                raw.bindMemory(to: UInt8.self).baseAddress, raw.count, name, PeekWeb.assetBase, PeekWeb.imageBase,
                remoteImages, token)
        }
        if let error = start.error {
            defer { peek_free_string(error) }
            throw Failure(message: String(cString: error))
        }
        guard let stream = start.stream else {
            throw Failure(message: "The renderer returned no output.")
        }
        return try RenderedDocument(stream: stream, token: token)
    }

    /// One self-contained HTML document, images embedded, all at once.
    public static func notebookHTML(_ data: Data, name: String?, remoteImages: Bool = false) throws -> String {
        let result = data.withUnsafeBytes { raw in
            peek_render_file(
                raw.bindMemory(to: UInt8.self).baseAddress, raw.count, name, PeekWeb.assetBase, nil, remoteImages)
        }
        defer { peek_free_result(result) }
        if let error = result.error {
            throw Failure(message: String(cString: error))
        }
        guard let html = result.html else {
            throw Failure(message: "The renderer returned no output.")
        }
        return String(cString: html)
    }
}
