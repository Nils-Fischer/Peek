// swift-tools-version: 6.0
// End-to-end timing of a preview in a real WKWebView; see main.swift.
import PackageDescription

let package = Package(
    name: "peek-timing",
    platforms: [.macOS(.v15)],
    dependencies: [.package(path: "../../apple/PeekKit")],
    targets: [
        .executableTarget(
            name: "peek-timing",
            dependencies: [.product(name: "PeekKit", package: "PeekKit")],
            swiftSettings: [.swiftLanguageMode(.v5)]
        )
    ]
)
