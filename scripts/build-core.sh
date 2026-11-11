#!/usr/bin/env bash
# Build the Rust core as PeekCoreFFI.xcframework (macOS universal, iOS, iOS Simulator).
# Run after changing anything under core/. Xcode links the result via apple/PeekKit.
set -euo pipefail
cd "$(dirname "$0")/.."

# Homebrew's rust has no iOS std; prefer rustup's toolchain when present.
RUSTUP_BIN="$HOME/.rustup/toolchains/stable-$(uname -m | sed 's/arm64/aarch64/')-apple-darwin/bin"
[[ -d "$RUSTUP_BIN" ]] && export PATH="$RUSTUP_BIN:$PATH"

export MACOSX_DEPLOYMENT_TARGET=15.0
export IPHONEOS_DEPLOYMENT_TARGET=18.0

TARGETS=(aarch64-apple-darwin x86_64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim)
rustup target add "${TARGETS[@]}" >/dev/null 2>&1 || true
for t in "${TARGETS[@]}"; do
  cargo build --release -p peekffi --target "$t"
done

OUT=apple/PeekKit/PeekCoreFFI.xcframework
mkdir -p target/universal-macos
lipo -create -output target/universal-macos/libpeekffi.a \
  target/aarch64-apple-darwin/release/libpeekffi.a \
  target/x86_64-apple-darwin/release/libpeekffi.a

rm -rf "$OUT"
xcodebuild -create-xcframework \
  -library target/universal-macos/libpeekffi.a -headers core/peekffi/include \
  -library target/aarch64-apple-ios/release/libpeekffi.a -headers core/peekffi/include \
  -library target/aarch64-apple-ios-sim/release/libpeekffi.a -headers core/peekffi/include \
  -output "$OUT"
echo "built $OUT"
