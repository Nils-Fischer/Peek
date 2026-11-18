// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "PeekKit",
    platforms: [.macOS(.v15), .iOS(.v18)],
    products: [
        .library(name: "PeekKit", targets: ["PeekKit"]),
        .library(name: "PeekCoreFFI", targets: ["PeekCoreFFI"]),
    ],
    targets: [
        // Built from core/ by scripts/build-core.sh
        .binaryTarget(name: "PeekCoreFFI", path: "PeekCoreFFI.xcframework"),
        .target(
            name: "PeekKit",
            dependencies: ["PeekCoreFFI"],
            resources: [.copy("Web")]
        ),
    ]
)
