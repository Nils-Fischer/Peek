#!/usr/bin/env bash
# Build Peek.app from the Blood sources: three programs, each for Apple
# silicon and Intel, in one signed bundle.
#
# Usage: blood/build-app.sh [OUT]    (default blood/build/Peek.app)
#
# Environment:
#   IDENTITY      Signing identity (default "-": ad hoc, for this Mac only).
#   SIGN_FLAGS    More codesign flags, such as --timestamp.
#   BUILD_NUMBER  CFBundleVersion (default 1).
#   ARCHS         Architectures (default "arm64 x86_64").
#   BLOOD         The blood command (default: from PATH).
# The version is CFBundleShortVersionString in app/Peek.plist.
set -euo pipefail
OUT=${1:-$(dirname "$0")/build/Peek.app}
mkdir -p "$(dirname "$OUT")"
# Absolute: actool reads relative paths from elsewhere.
OUT=$(cd "$(dirname "$OUT")" && pwd)/$(basename "$OUT")
cd "$(dirname "$0")"

IDENTITY=${IDENTITY:--}
ARCHS=${ARCHS:-arm64 x86_64}
BLOOD=${BLOOD:-blood}
SRC=$PWD/mac
VERSION=$(plutil -extract CFBundleShortVersionString raw -o - "app/Peek.plist")
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
[[ -f $SRC/Acknowledgements.html ]] || ./notices.sh

# program NAME ENTRY FRAMEWORK…: links build products of every
# architecture into $WORK/NAME. Blood builds no Intel programs by itself, so it writes
# LLVM IR, and clang compiles and links that for both.
program() {
  local name=$1 entry=$2 thin=() arch target opt=-O2
  shift 2
  # The window does little work: small code matters more there.
  [[ $name == Peek ]] && opt=-Oz
  for arch in $ARCHS; do
    target=$([[ $arch == arm64 ]] && echo macos-arm64 || echo macos-x64)
    mkdir -p "$WORK/$name-$arch"
    "$BLOOD" build "$entry" --release --emit ir --target "$target" -o "$WORK/$name-$arch/ir" >/dev/null
    # Blood 0.0.22 calls the old `stat` of Intel macOS, which fills another
    # struct: every file size is wrong.
    [[ $arch == arm64 ]] ||
      sed -i '' -E 's/@([lf]?stat)\(/@"\1$INODE64"(/g' "$WORK/$name-$arch/ir/"*.ll
    find "$WORK/$name-$arch/ir" -name '*.ll' -print0 |
      xargs -0 -P 4 -I{} clang -target "$arch-apple-macos15" -flto=full $opt -Wno-override-module -c {} -o {}.o
    clang -target "$arch-apple-macos15" -flto=full $opt -Wl,-dead_strip -Wl,-dead_strip_dylibs -Wl,-x \
      "$WORK/$name-$arch/ir/"*.o -o "$WORK/$name-$arch/program" -lobjc "$@"
    thin+=("$WORK/$name-$arch/program")
  done
  lipo -create -output "$WORK/$name" "${thin[@]}"
}

echo "==> compile $VERSION for $ARCHS"
# QuickLookUI: nothing names it, but it holds the classes that talk to Quick Look.
jobs=()
AK=(-framework Foundation -framework AppKit -framework CoreGraphics)
program Peek peek.app.main "${AK[@]}" &
jobs+=($!)
program PeekPreview peek.preview.main "${AK[@]}" -framework WebKit -Wl,-needed_framework,QuickLookUI &
jobs+=($!)
program PeekThumbnail peek.icon.main "${AK[@]}" -framework CoreText -framework QuickLookThumbnailing &
jobs+=($!)
for job in "${jobs[@]}"; do wait "$job"; done

echo "==> bundle"
rm -rf "$OUT"
bundle() { # DIR NAME PLIST
  mkdir -p "$1/Contents/MacOS" "$1/Contents/Resources"
  cp "$WORK/$2" "$1/Contents/MacOS/$2"
  cp "$3" "$1/Contents/Info.plist"
  plutil -replace CFBundleShortVersionString -string "$VERSION" "$1/Contents/Info.plist"
  plutil -replace CFBundleVersion -string "${BUILD_NUMBER:-1}" "$1/Contents/Info.plist"
}
bundle "$OUT" Peek app/Peek.plist
printf 'APPL????' >"$OUT/Contents/PkgInfo"
cp "$SRC"/Acknowledgements.html "$OUT/Contents/Resources/"
xcrun actool "$PWD/app/AppIcon.icon" --compile "$OUT/Contents/Resources" --app-icon AppIcon \
  --platform macosx --minimum-deployment-target 15.0 --output-partial-info-plist "$WORK/icon.plist" >"$WORK/actool.log" ||
  { cat "$WORK/actool.log" >&2; exit 1; }
for name in PeekPreview PeekThumbnail; do
  appex=$OUT/Contents/PlugIns/$name.appex
  bundle "$appex" $name "$SRC/$name.plist"
  cp grammars.pack "$appex/Contents/Resources/"
done
ditto "$SRC/Web" "$OUT/Contents/PlugIns/PeekPreview.appex/Contents/Resources/Web"

echo "==> sign"
sign() { # shellcheck disable=SC2086
  codesign --force --options runtime --sign "$IDENTITY" ${SIGN_FLAGS:-} "$@"
}
for name in PeekPreview PeekThumbnail; do
  sign --entitlements "$SRC/$name.entitlements" "$OUT/Contents/PlugIns/$name.appex"
done
sign "$OUT"
codesign --verify --deep --strict "$OUT"
echo "built $OUT"
