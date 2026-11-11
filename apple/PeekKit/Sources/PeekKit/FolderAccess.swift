import Foundation

/// Folders the user allowed Peek to read, so images next to a notebook can
/// load in the sandboxed app. Stored as security-scoped bookmarks.
enum FolderAccess {
    private static let key = "PeekFolderBookmarks"

    #if os(macOS)
    private static let createOptions: URL.BookmarkCreationOptions = [.withSecurityScope, .securityScopeAllowOnlyReadAccess]
    private static let resolveOptions: URL.BookmarkResolutionOptions = [.withSecurityScope]
    #else
    private static let createOptions: URL.BookmarkCreationOptions = []
    private static let resolveOptions: URL.BookmarkResolutionOptions = []
    #endif

    /// An allowed folder that holds `file`, with access started. The caller
    /// calls `stopAccessingSecurityScopedResource()` when done.
    static func folder(containing file: URL) -> URL? {
        let target = canonicalPath(file)
        // The deepest allowed folder first.
        for (path, bookmark) in stored().sorted(by: { $0.key.count > $1.key.count })
        where target.hasPrefix(path + "/") {
            var stale = false
            guard let url = try? URL(
                resolvingBookmarkData: bookmark, options: resolveOptions, relativeTo: nil,
                bookmarkDataIsStale: &stale)
            else { continue }
            // A folder renamed since resolves to its new place, which may no
            // longer hold the notebook; then the user picks again.
            guard folder(url, contains: file) else {
                forget(path)
                continue
            }
            if url.startAccessingSecurityScopedResource() {
                if stale { remember(url) }
                return url
            }
        }
        return nil
    }

    private static func forget(_ path: String) {
        var all = stored()
        all[path] = nil
        UserDefaults.standard.set(all, forKey: key)
    }

    /// Store `folder`, picked by the user (its access is already started).
    static func remember(_ folder: URL) {
        guard let bookmark = try? folder.bookmarkData(
            options: createOptions, includingResourceValuesForKeys: nil, relativeTo: nil)
        else { return }
        var all = stored()
        all[canonicalPath(folder)] = bookmark
        UserDefaults.standard.set(all, forKey: key)
    }

    /// Whether `folder` holds `file`, at any depth.
    static func folder(_ folder: URL, contains file: URL) -> Bool {
        canonicalPath(file).hasPrefix(canonicalPath(folder) + "/")
    }

    private static func stored() -> [String: Data] {
        UserDefaults.standard.dictionary(forKey: key) as? [String: Data] ?? [:]
    }

    private static func canonicalPath(_ url: URL) -> String {
        url.standardizedFileURL.resolvingSymlinksInPath().path
    }
}
