#if os(macOS)
import AppKit
import Observation
import SwiftUI

/// Opens the Quick Look extensions in System Settings and floats a short
/// instruction over the bottom of its window, until `close()`. Modelled on
/// Hex's permission guide.
@MainActor @Observable
final class SettingsGuide {
    /// The Quick Look sheet of General › Login Items & Extensions.
    private static let pane = URL(
        string: "x-apple.systempreferences:com.apple.ExtensionsPreferences?extensionPointIdentifier=com.apple.quicklook.preview")!
    private static let settingsID = "com.apple.systempreferences"

    @ObservationIgnored private var panel: NSPanel?
    @ObservationIgnored private var follow: Task<Void, Never>?
    /// Until `close()`, or until System Settings quits.
    private(set) var isShown = false

    func show() {
        close()
        isShown = true
        let cold = !Self.settingsRunning()
        guard NSWorkspace.shared.open(Self.pane) else {
            isShown = false
            return
        }

        let panel = NSPanel(
            contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered, defer: false)
        panel.isFloatingPanel = true
        panel.level = .floating
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.isReleasedWhenClosed = false
        let content = NSHostingView(rootView: GuideBubble())
        panel.contentView = content
        panel.setContentSize(content.fittingSize)
        self.panel = panel

        follow = Task { [weak self] in
            var seen = false
            var reopened = false
            /// Give up when System Settings shows no window by then.
            let deadline = ContinuousClock.now + .seconds(10)
            while let self, !Task.isCancelled {
                if let frame = Self.settingsFrame() {
                    // A System Settings that was not running shows the pane
                    // it had last and drops the link; send it again.
                    if cold, !reopened {
                        reopened = true
                        do { try await Task.sleep(for: .milliseconds(400)) } catch { return }
                        NSWorkspace.shared.open(Self.pane)
                        continue
                    }
                    seen = true
                    // Only over System Settings, not over the app the user
                    // switched to.
                    if Self.settingsFrontmost() {
                        self.place(below: frame)
                    } else {
                        self.panel?.orderOut(nil)
                    }
                } else {
                    self.panel?.orderOut(nil)
                    // Once seen, a window that is gone may be on another
                    // Space; stop only when System Settings quits.
                    if seen ? !Self.settingsRunning() : ContinuousClock.now > deadline {
                        self.close()
                        return
                    }
                }
                do { try await Task.sleep(for: .milliseconds(100)) } catch { return }
            }
        }
    }

    func close() {
        follow?.cancel()
        follow = nil
        panel?.orderOut(nil)
        panel = nil
        isShown = false
    }

    /// Centred near the bottom of the Settings window, under the sheet.
    private func place(below settings: NSRect) {
        guard let panel else { return }
        let size = panel.frame.size
        func overlap(_ screen: NSScreen) -> CGFloat {
            let shared = screen.frame.intersection(settings)
            return shared.isNull ? 0 : shared.width * shared.height
        }
        let screen = NSScreen.screens.max { overlap($0) < overlap($1) } ?? NSScreen.main
        let visible = screen?.visibleFrame ?? settings
        var x = settings.midX - size.width / 2
        var y = settings.minY + 20
        x = min(max(x, visible.minX + 8), visible.maxX - size.width - 8)
        y = min(max(y, visible.minY + 8), visible.maxY - size.height - 8)
        panel.setFrameOrigin(NSPoint(x: x, y: y))
        panel.orderFrontRegardless()
    }

    private static func settingsFrontmost() -> Bool {
        NSWorkspace.shared.frontmostApplication?.bundleIdentifier == settingsID
    }

    private static func settingsRunning() -> Bool {
        !NSRunningApplication.runningApplications(withBundleIdentifier: settingsID).isEmpty
    }

    /// The largest on-screen window of System Settings, in AppKit
    /// coordinates. Window bounds and owners need no permission.
    private static func settingsFrame() -> NSRect? {
        guard let pid = NSRunningApplication.runningApplications(withBundleIdentifier: settingsID)
            .first?.processIdentifier,
            let windows = CGWindowListCopyWindowInfo(
                [.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]
        else { return nil }
        var best: CGRect?
        for window in windows {
            guard (window[kCGWindowOwnerPID as String] as? pid_t) == pid,
                  (window[kCGWindowLayer as String] as? Int) == 0,
                  let bounds = window[kCGWindowBounds as String] as? NSDictionary,
                  let frame = CGRect(dictionaryRepresentation: bounds),
                  frame.width >= 300, frame.height >= 200
            else { continue }
            if best.map({ frame.width * frame.height > $0.width * $0.height }) ?? true {
                best = frame
            }
        }
        // Quartz counts from the top of the primary screen; AppKit from its bottom.
        guard let best, let primary = NSScreen.screens.first else { return nil }
        return NSRect(
            x: best.minX, y: primary.frame.height - best.maxY, width: best.width, height: best.height)
    }
}

private struct GuideBubble: View {
    var body: some View {
        HStack(spacing: 12) {
            Image(nsImage: NSApp.applicationIconImage)
                .resizable()
                .frame(width: 32, height: 32)
            VStack(alignment: .leading, spacing: 2) {
                Text("↑  Scroll to Peek and switch on both of its switches")
                    .font(.system(size: 13, weight: .semibold))
                Text("Peek Preview and Peek Thumbnail. Then click Done.")
                    .font(.system(size: 12))
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 14)
        .background(.regularMaterial, in: .rect(cornerRadius: 18))
        .overlay(RoundedRectangle(cornerRadius: 18).strokeBorder(.separator))
        .fixedSize()
    }
}
#endif
