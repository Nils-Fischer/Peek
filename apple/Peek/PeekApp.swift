import SwiftUI

/// Peek's work is done by its Quick Look extensions, which the system starts
/// when it needs them. The app only shows how to turn them on: on macOS it
/// has no Dock icon and no menu bar (`LSUIElement`) and quits when its window
/// closes.
@main
struct PeekApp: App {
    #if os(macOS)
    @NSApplicationDelegateAdaptor private var delegate: AppDelegate

    var body: some Scene {
        Window("Peek", id: "setup") {
            SetupView()
        }
        .windowResizability(.contentSize)
        .windowStyle(.hiddenTitleBar)
    }
    #else
    var body: some Scene {
        WindowGroup {
            SetupView()
        }
    }
    #endif
}

#if os(macOS)
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        // An agent app does not come to the front by itself.
        NSApp.activate()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }
}
#endif
