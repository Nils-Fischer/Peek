// Render an HTML file in WKWebView (the Quick Look engine) and save a PNG.
//   swift scripts/snapshot.swift page.html out.png [width] [light|dark] [maxHeight]
import AppKit
import WebKit

let args = CommandLine.arguments
guard args.count >= 3 else {
    FileHandle.standardError.write("usage: snapshot.swift page.html out.png [width] [light|dark] [maxHeight]\n".data(using: .utf8)!)
    exit(2)
}
let page = URL(fileURLWithPath: args[1])
let out = URL(fileURLWithPath: args[2])
let width = args.count > 3 ? Double(args[3]) ?? 900 : 900
let dark = args.count > 4 && args[4] == "dark"
let maxHeight = args.count > 5 ? Double(args[5]) ?? 6000 : 6000

final class Shooter: NSObject, WKNavigationDelegate {
    let web = WKWebView(frame: NSRect(x: 0, y: 0, width: width, height: 800))

    func start() {
        web.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        web.navigationDelegate = self
        web.loadFileURL(page, allowingReadAccessTo: URL(fileURLWithPath: "/"))
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { // let KaTeX typeset
            webView.evaluateJavaScript("[document.documentElement.scrollHeight, !!document.body.dataset.pwned, document.querySelectorAll('.katex').length]") { result, _ in
                let r = result as? [Any] ?? []
                let h = min((r.first as? Double) ?? 800, maxHeight)
                print("height=\(r.first ?? "?") scriptRan=\(r.dropFirst().first ?? "?") katex=\(r.last ?? "?")")
                webView.setFrameSize(NSSize(width: width, height: h))
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
                    let cfg = WKSnapshotConfiguration()
                    cfg.rect = NSRect(x: 0, y: 0, width: width, height: h)
                    webView.takeSnapshot(with: cfg) { image, error in
                        guard let image, let tiff = image.tiffRepresentation,
                              let png = NSBitmapImageRep(data: tiff)?.representation(using: .png, properties: [:])
                        else { print("snapshot failed: \(String(describing: error))"); exit(1) }
                        try! png.write(to: out)
                        exit(0)
                    }
                }
            }
        }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        print("load failed: \(error)"); exit(1)
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let shooter = Shooter()
shooter.start()
app.run()
