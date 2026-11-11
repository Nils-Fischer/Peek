import Foundation
import PeekCoreFFI
import UniformTypeIdentifiers

extension UTType {
    /// Declared by the Peek app (UTImportedTypeDeclarations).
    public static let ipynb = UTType(importedAs: "org.jupyter.ipynb", conformingTo: .json)
}

public enum PeekRenderer {
    public struct Failure: LocalizedError, Sendable {
        public let message: String
        public var errorDescription: String? { message }
    }

    /// Notebook JSON → HTML document for `PeekWebController`.
    /// Thread-safe and CPU-bound: call it off the main actor.
    /// `remoteImages`: let https images load. Keep it off in Quick Look.
    public static func notebookHTML(_ data: Data, title: String?, remoteImages: Bool = false) throws -> String {
        let result = data.withUnsafeBytes { raw in
            peek_render_notebook(
                raw.bindMemory(to: UInt8.self).baseAddress, raw.count, PeekWeb.assetBase, title,
                remoteImages)
        }
        defer {
            peek_free_string(result.html)
            peek_free_string(result.error)
        }
        if let error = result.error {
            throw Failure(message: String(cString: error))
        }
        guard let html = result.html else {
            throw Failure(message: "The renderer returned no output.")
        }
        return String(cString: html)
    }
}
