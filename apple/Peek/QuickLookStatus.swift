#if os(macOS)
import AppKit
import Observation

/// What stands between Peek and Quick Look on this Mac.
@MainActor @Observable
final class QuickLookStatus {
    enum State: Equatable {
        case on, off, unknown
    }

    /// Both extensions together: off when either is off.
    private(set) var extensions: State = .unknown
    /// Other registered copies of Peek with its preview extension. With two
    /// or more copies, Quick Look uses none of them.
    private(set) var otherCopies: [URL] = []
    /// Started from a download that macOS runs from a hidden copy (App
    /// Translocation). Quick Look does not use that copy.
    let translocated = Bundle.main.bundlePath.contains("/AppTranslocation/")

    private static let bundleID = Bundle.main.bundleIdentifier ?? "com.nilsfischer.peek"
    private static let extensionIDs = [bundleID + ".preview", bundleID + ".thumbnail"]

    func refresh() async {
        let own = Self.canonical(Bundle.main.bundleURL)
        let preview = "Contents/PlugIns/PeekPreview.appex"
        otherCopies = NSWorkspace.shared.urlsForApplications(withBundleIdentifier: Self.bundleID)
            .filter {
                Self.canonical($0) != own
                    && FileManager.default.fileExists(atPath: $0.appendingPathComponent(preview).path)
            }
        let states = await Self.query(Self.extensionIDs)
        extensions =
            if states.contains(.off) { .off }
            else if states.allSatisfy({ $0 == .on }) { .on }
            else { .unknown }
    }

    private static func canonical(_ url: URL) -> String {
        url.standardizedFileURL.resolvingSymlinksInPath().path
    }

    /// The state of each extension, from `pluginkit`. The first character of
    /// its line is the user's choice: `+` on, `-` off, a space for the
    /// default (on for Quick Look).
    private nonisolated static func query(_ ids: [String]) async -> [State] {
        await withCheckedContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                continuation.resume(returning: ids.map(pluginkit))
            }
        }
    }

    private nonisolated static func pluginkit(_ id: String) -> State {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/pluginkit")
        process.arguments = ["-m", "-i", id]
        let output = Pipe()
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        do { try process.run() } catch { return .unknown }
        let data = output.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let line = String(decoding: data, as: UTF8.self)
            .split(separator: "\n").first { $0.contains(id + "(") }
        switch line?.first {
        case "+", " ": return .on
        case "-": return .off
        default: return .unknown
        }
    }
}
#endif
