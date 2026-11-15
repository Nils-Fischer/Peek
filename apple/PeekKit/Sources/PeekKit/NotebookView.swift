import SwiftUI
import WebKit

/// Renders a file (notebook, Markdown, code, text) and shows it, with
/// loading and error states. Unlike Quick Look, the app loads web images,
/// and images next to the file once the user allows access to its folder.
public struct NotebookView: View {
    let data: Data
    let name: String?
    let fileURL: URL?
    @State private var notebook: RenderedDocument?
    @State private var failure: String?
    /// Allowed folder that holds the notebook, with access started.
    @State private var folder: URL?
    @State private var needsFolder = false
    @State private var pickingFolder = false
    @State private var pickedWrongFolder = false

    public init(data: Data, name: String?, fileURL: URL? = nil) {
        self.data = data
        self.name = name
        self.fileURL = fileURL
    }

    /// The web view exists from the start, so WebKit starts while the
    /// notebook renders.
    public var body: some View {
        Group {
            if let failure {
                ContentUnavailableView(
                    "Cannot Show File", systemImage: "exclamationmark.triangle",
                    description: Text(failure))
            } else {
                HTMLView(notebook: notebook, folder: folder) {
                    if folder == nil, fileURL != nil { needsFolder = true }
                }
                .overlay { if notebook == nil { ProgressView() } }
                .safeAreaInset(edge: .top) { if needsFolder { folderBar } }
            }
        }
        // A document streams its parts once and keeps none, so a new folder
        // (its images now allowed) renders again. Until then the old one shows.
        .task(id: Source(data: data, folder: folder)) {
            let (data, name) = (data, name)
            failure = nil
            let result = await Task.detached(priority: .userInitiated) {
                Result { try PeekRenderer.render(data, name: name, remoteImages: true) }
            }.value
            // A newer `data` cancels this task; its render must not win.
            guard !Task.isCancelled else { return }
            switch result {
            case .success(let rendered): notebook = rendered
            case .failure(let error): failure = error.localizedDescription
            }
        }
        .task(id: fileURL) {
            (needsFolder, pickedWrongFolder) = (false, false)
            guard let fileURL else { return }
            replaceFolder(with: FolderAccess.folder(containing: fileURL))
        }
        .onDisappear { replaceFolder(with: nil) }
        .fileImporter(isPresented: $pickingFolder, allowedContentTypes: [.folder]) { result in
            guard case .success(let picked) = result, let fileURL else { return }
            guard picked.startAccessingSecurityScopedResource() else { return }
            guard FolderAccess.folder(picked, contains: fileURL) else {
                picked.stopAccessingSecurityScopedResource()
                pickedWrongFolder = true
                return
            }
            pickedWrongFolder = false
            FolderAccess.remember(picked)
            replaceFolder(with: picked)
        }
        .fileDialogDefaultDirectory(fileURL?.deletingLastPathComponent())
    }

    private var folderBar: some View {
        HStack {
            Label(
                pickedWrongFolder
                    ? "Choose the folder that contains this file."
                    : "Images in this file's folder are hidden.",
                systemImage: "photo")
            Spacer()
            Button("Allow Access…") { pickingFolder = true }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .background(.bar)
    }

    private func replaceFolder(with new: URL?) {
        folder?.stopAccessingSecurityScopedResource()
        folder = new
        if new != nil { needsFolder = false }
    }

    private struct Source: Equatable {
        let data: Data
        let folder: URL?
    }
}

/// Loads each new document once; SwiftUI calls update for unrelated changes too.
@MainActor
private final class HTMLCoordinator {
    let web = PeekWebController()
    private var shown: RenderedDocument?

    /// Deferred, so that the render in `.task` usually starts first:
    /// `PeekWebController.prepare()` blocks the main thread for about 30 ms.
    func prepare() {
        Task { web.prepare() }
    }

    /// A new folder comes with a new document (see `NotebookView`), so it is
    /// set before that document loads.
    func update(notebook: RenderedDocument?, folder: URL?, onMissing: @escaping () -> Void) {
        web.onMissingResource = onMissing
        if web.resourceFolder != folder?.standardizedFileURL {
            web.resourceFolder = folder
        }
        guard let notebook, notebook !== shown else { return }
        shown = notebook
        Task { await web.load(notebook) }
    }
}

#if os(macOS)
private struct HTMLView: NSViewRepresentable {
    let notebook: RenderedDocument?
    let folder: URL?
    let onMissing: () -> Void
    func makeCoordinator() -> HTMLCoordinator { HTMLCoordinator() }
    func makeNSView(context: Context) -> WKWebView {
        context.coordinator.prepare()
        return context.coordinator.web.webView
    }
    func updateNSView(_ view: WKWebView, context: Context) {
        context.coordinator.update(notebook: notebook, folder: folder, onMissing: onMissing)
    }
}
#else
private struct HTMLView: UIViewRepresentable {
    let notebook: RenderedDocument?
    let folder: URL?
    let onMissing: () -> Void
    func makeCoordinator() -> HTMLCoordinator { HTMLCoordinator() }
    func makeUIView(context: Context) -> WKWebView {
        context.coordinator.prepare()
        return context.coordinator.web.webView
    }
    func updateUIView(_ view: WKWebView, context: Context) {
        context.coordinator.update(notebook: notebook, folder: folder, onMissing: onMissing)
    }
}
#endif
