import PeekKit
import SwiftUI
import UniformTypeIdentifiers

@main
struct PeekApp: App {
    var body: some Scene {
        #if os(macOS)
        Window("Peek", id: "welcome") {
            WelcomeView()
        }
        .windowResizability(.contentSize)
        #endif

        DocumentGroup(viewing: NotebookDocument.self) { file in
            NotebookView(
                data: file.document.data, name: file.fileURL?.lastPathComponent,
                fileURL: file.fileURL)
                #if os(macOS)
                .frame(minWidth: 640, minHeight: 480)
                #endif
        }
    }
}

struct NotebookDocument: FileDocument {
    /// Text covers code, JSON, YAML, XML and Markdown.
    static let readableContentTypes: [UTType] = [.ipynb, .text]
    let data: Data

    init(configuration: ReadConfiguration) throws {
        guard let data = configuration.file.regularFileContents else {
            throw CocoaError(.fileReadCorruptFile)
        }
        self.data = data
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}
