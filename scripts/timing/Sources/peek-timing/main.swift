// End-to-end timing of a Quick Look style preview in a real WKWebView, on
// the same path as PeekPreview: render off the main thread, prepare() the
// web view meanwhile, then load. Run from the repo root:
//
//   swift run -c release --package-path scripts/timing peek-timing [--runs N] [--check] [--png DIR] FILE...
//
// Columns (ms from the start of the run):
//   render  the renderer returned what the page needs first
//   first   load() returned: Quick Look's preparePreviewOfFile returns here
//   paint   a snapshot after `first` finished: the first screen is painted
//   last    the web view finished loading: the last part is in the page
// Memory (MB): `web` is the WebContent process at the end, `self` the peak of
// this process (it stands for the Quick Look extension).
//
// --check: the text in the page (without notes and scripts) must be the
// text of the file: no part lost, doubled or out of order. Code and text
// files only.
// --png DIR: save the first screen and, once all parts are in, a screen
// at 60% of the page (the last run of each file).
import AppKit
import Darwin
import PeekKit
import WebKit

struct Options {
    var runs = 3
    var check = false
    var png: URL?
}

struct Run {
    var render = 0.0, first = 0.0, paint = 0.0, last = 0.0, webMB = 0.0, selfMB = 0.0
}

@MainActor
func measure(_ url: URL, window: NSWindow, options: Options, last: Bool) async throws -> Run {
    var run = Run()
    let start = ContinuousClock.now
    let ms = { (ContinuousClock.now - start) / .milliseconds(1) }
    let data = try Data(contentsOf: url, options: .mappedIfSafe)
    let name = url.lastPathComponent
    let web = PeekWebController()
    window.contentView = web.webView
    let render = Task.detached(priority: .userInitiated) {
        let rendered = try PeekRenderer.render(data, name: name)
        return (rendered, ms())
    }
    web.prepare()
    let (rendered, renderMS) = try await render.value
    run.render = renderMS
    await web.load(rendered)
    run.first = ms()
    let config = WKSnapshotConfiguration()
    config.rect = web.webView.bounds
    let firstScreen = try? await web.webView.takeSnapshot(configuration: config)
    run.paint = ms()
    await web.loaded()
    run.last = ms()
    if options.check {
        try await check(web.webView, data: data, name: name)
    }
    if let dir = options.png, last {
        let stem = (name as NSString).deletingPathExtension
        try firstScreen.map { try save($0, to: dir.appendingPathComponent("\(stem)-first.png")) }
        _ = try await web.webView.evaluateJavaScript("window.scrollTo(0, document.body.scrollHeight * 0.6)")
        try await Task.sleep(for: .milliseconds(300))
        let deep = try await web.webView.takeSnapshot(configuration: config)
        try save(deep, to: dir.appendingPathComponent("\(stem)-deep.png"))
    }
    run.webMB = footprint(of: web.webView, lifetimeMax: false)
    run.selfMB = footprint(pid: getpid(), lifetimeMax: true)
    window.contentView = nil
    return run
}

/// Physical footprint in MB. The WebContent pid is private API; this is a
/// development tool only.
@MainActor
func footprint(of webView: WKWebView, lifetimeMax: Bool) -> Double {
    guard let pid = webView.value(forKey: "_webProcessIdentifier") as? Int32 else { return .nan }
    return footprint(pid: pid, lifetimeMax: lifetimeMax)
}

func footprint(pid: Int32, lifetimeMax: Bool) -> Double {
    var info = rusage_info_v4()
    let ok = withUnsafeMutablePointer(to: &info) {
        $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) {
            proc_pid_rusage(pid, RUSAGE_INFO_V4, $0)
        }
    }
    guard ok == 0 else { return .nan }
    let bytes = lifetimeMax ? info.ri_lifetime_max_phys_footprint : info.ri_phys_footprint
    return Double(bytes) / Double(1 << 20)
}

func median(_ values: [Double]) -> Double {
    let sorted = values.sorted()
    return sorted.isEmpty ? .nan : sorted[sorted.count / 2]
}

struct CheckFailed: LocalizedError {
    let errorDescription: String?
}

/// Length and FNV-1a hash of the page's text against the file's (line
/// breaks as the HTML parser makes them).
@MainActor
func check(_ webView: WKWebView, data: Data, name: String) async throws {
    let script = """
        const pre = document.querySelector("main.code pre");
        if (!pre) return null;
        const walk = document.createTreeWalker(pre, NodeFilter.SHOW_TEXT);
        let length = 0, hash = 0x811c9dc5;
        for (let node = walk.nextNode(); node; node = walk.nextNode()) {
          if (node.parentElement.closest(".note, script")) continue;
          const text = node.data;
          length += text.length;
          for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 0x01000193) >>> 0;
        }
        return [length, hash];
        """
    guard let result = try await webView.callAsyncJavaScript(script, contentWorld: .defaultClient) as? [Int]
    else { throw CheckFailed(errorDescription: "\(name): no code in the page to check") }
    var text = String(decoding: data, as: UTF8.self).replacingOccurrences(of: "\r\n", with: "\n")
    text = text.replacingOccurrences(of: "\r", with: "\n")
    if text.hasPrefix("\u{FEFF}") { text.removeFirst() }
    var hash: UInt32 = 0x811c9dc5
    for unit in text.utf16 { hash = (hash ^ UInt32(unit)) &* 0x01000193 }
    let expected = [text.utf16.count, Int(hash)]
    guard result == expected else {
        throw CheckFailed(errorDescription: "\(name): page text \(result) is not the file's \(expected)")
    }
}

func save(_ image: NSImage, to url: URL) throws {
    guard let tiff = image.tiffRepresentation,
          let png = NSBitmapImageRep(data: tiff)?.representation(using: .png, properties: [:])
    else { throw CheckFailed(errorDescription: "cannot encode \(url.lastPathComponent)") }
    try png.write(to: url)
}

@MainActor
func main() async {
    var args = Array(CommandLine.arguments.dropFirst())
    var options = Options()
    if let i = args.firstIndex(of: "--runs"), i + 1 < args.count {
        options.runs = Int(args[i + 1]) ?? options.runs
        args.removeSubrange(i...(i + 1))
    }
    if let i = args.firstIndex(of: "--png"), i + 1 < args.count {
        options.png = URL(fileURLWithPath: args[i + 1])
        args.removeSubrange(i...(i + 1))
        try? FileManager.default.createDirectory(at: options.png!, withIntermediateDirectories: true)
    }
    if let i = args.firstIndex(of: "--check") {
        options.check = true
        args.remove(at: i)
    }
    guard !args.isEmpty else {
        FileHandle.standardError.write(Data("usage: peek-timing [--runs N] [--check] [--png DIR] FILE...\n".utf8))
        exit(2)
    }
    // Quick Look's preview size; on screen, so WebKit paints as it would there.
    let window = NSWindow(
        contentRect: NSRect(x: 80, y: 80, width: 960, height: 1000), styleMask: [.titled],
        backing: .buffered, defer: false)
    window.title = "peek-timing"
    window.orderFrontRegardless()
    let header = ["file", "MB", "run", "render", "first", "paint", "last", "web MB", "self MB"]
    print(header.map { $0.padding(toLength: $0 == "file" ? 30 : 8, withPad: " ", startingAt: 0) }.joined())
    var failed = false
    for path in args {
        let url = URL(fileURLWithPath: path)
        let size = Double((try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0) / Double(1 << 20)
        var all: [Run] = []
        for i in 1...options.runs {
            do {
                let run = try await measure(url, window: window, options: options, last: i == options.runs)
                all.append(run)
                row(url.lastPathComponent, size, "\(i)", run)
            } catch {
                print("\(path): \(error.localizedDescription)")
                failed = true
                break
            }
        }
        if all.count > 1 {
            let med = Run(
                render: median(all.map(\.render)), first: median(all.map(\.first)),
                paint: median(all.map(\.paint)), last: median(all.map(\.last)),
                webMB: median(all.map(\.webMB)), selfMB: all.map(\.selfMB).max() ?? .nan)
            row(url.lastPathComponent, size, "median", med)
        }
    }
    if failed { exit(1) }
    if options.check { print("check: page text matches every file") }
}

func row(_ name: String, _ size: Double, _ label: String, _ r: Run) {
    let cells = [
        String(name.prefix(29)).padding(toLength: 30, withPad: " ", startingAt: 0),
        String(format: "%-8.1f", size) + label.padding(toLength: 8, withPad: " ", startingAt: 0),
        String(format: "%-8.0f%-8.0f%-8.0f%-8.0f%-8.0f%-8.0f", r.render, r.first, r.paint, r.last, r.webMB, r.selfMB),
    ]
    print(cells.joined())
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
Task { @MainActor in
    await main()
    exit(0)
}
app.run()
