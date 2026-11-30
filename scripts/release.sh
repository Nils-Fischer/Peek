#!/usr/bin/env bash
# Build Peek for Developer ID distribution: archive, export, notarize, staple, zip.
#
# Usage: scripts/release.sh [vX.Y.Z]
#   A tag, if given, must equal "v" + MARKETING_VERSION in apple/project.yml.
#
# Environment:
#   ASC_KEY_PATH, ASC_KEY_ID, ASC_ISSUER_ID  App Store Connect API key for notarytool.
#   BUILD_NUMBER    CURRENT_PROJECT_VERSION (default 1). CI sets the run number.
#   KEYCHAIN        Keychain that holds the Developer ID identity (optional).
#   SKIP_NOTARIZE=1 Stop after export and signature check (local dry run).
#
# Output: build/release/Peek-<version>.zip and its SHA-256.
set -euo pipefail
cd "$(dirname "$0")/.."

TEAM=FLB2995A8X
IDENTITY="Developer ID Application"
OUT=build/release
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

VERSION=$(sed -nE 's/^[[:space:]]*MARKETING_VERSION:[[:space:]]*"?([^"[:space:]]+)"?.*/\1/p' apple/project.yml | head -n 1)
[[ -n $VERSION ]] || { echo "error: no MARKETING_VERSION in apple/project.yml" >&2; exit 1; }
TAG=${1:-}
if [[ -n $TAG && $TAG != "v$VERSION" ]]; then
  echo "error: tag $TAG does not match MARKETING_VERSION $VERSION" >&2
  exit 1
fi
BUILD_NUMBER=${BUILD_NUMBER:-1}

if [[ ${SKIP_NOTARIZE:-} != 1 ]]; then
  : "${ASC_KEY_PATH:?set ASC_KEY_PATH}" "${ASC_KEY_ID:?set ASC_KEY_ID}" "${ASC_ISSUER_ID:?set ASC_ISSUER_ID}"
fi

ARCHIVE=$OUT/Peek.xcarchive
EXPORT=$OUT/export
APP=$EXPORT/Peek.app
ZIP=$OUT/Peek-$VERSION.zip

# Quick Look uses no copy of Peek when several are registered (see README).
# On a local machine, unregister the copies this build makes.
unregister() {
  [[ -n ${CI:-} ]] && return 0
  find "$OUT" -name '*.appex' -type d -prune -exec pluginkit -r {} \; 2>/dev/null || true
  find "$OUT" -name 'Peek.app' -type d -prune -exec "$LSREGISTER" -u {} \; 2>/dev/null || true
}
trap unregister EXIT

rm -rf "$OUT"
mkdir -p "$OUT"

./scripts/build-core.sh
./scripts/notices.sh
(cd apple && xcodegen)

SIGN_FLAGS="--timestamp"
[[ -n ${KEYCHAIN:-} ]] && SIGN_FLAGS+=" --keychain $KEYCHAIN"

echo "==> archive $VERSION ($BUILD_NUMBER)"
xcodebuild archive \
  -project apple/Peek.xcodeproj -scheme Peek -configuration Release \
  -destination 'generic/platform=macOS' \
  -derivedDataPath "$OUT/DerivedData" \
  -archivePath "$ARCHIVE" \
  DEVELOPMENT_TEAM="$TEAM" \
  CODE_SIGN_STYLE=Manual \
  CODE_SIGN_IDENTITY="$IDENTITY" \
  PROVISIONING_PROFILE_SPECIFIER= \
  OTHER_CODE_SIGN_FLAGS="$SIGN_FLAGS" \
  CURRENT_PROJECT_VERSION="$BUILD_NUMBER"

echo "==> export"
cat >"$OUT/ExportOptions.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>method</key><string>developer-id</string>
  <key>signingStyle</key><string>manual</string>
  <key>signingCertificate</key><string>$IDENTITY</string>
  <key>teamID</key><string>$TEAM</string>
</dict>
</plist>
PLIST
xcodebuild -exportArchive -archivePath "$ARCHIVE" -exportPath "$EXPORT" \
  -exportOptionsPlist "$OUT/ExportOptions.plist"

echo "==> check signature"
codesign --verify --deep --strict --verbose=2 "$APP"
codesign -dvv "$APP" 2>&1 | grep -E '^(Authority|TeamIdentifier|Timestamp|Runtime)'
for bundle in "$APP" "$APP"/Contents/PlugIns/*.appex; do
  plist=$bundle/Contents/Info.plist
  short=$(plutil -extract CFBundleShortVersionString raw -o - "$plist")
  build=$(plutil -extract CFBundleVersion raw -o - "$plist")
  [[ $short == "$VERSION" && $build == "$BUILD_NUMBER" ]] ||
    { echo "error: $bundle has version $short ($build), not $VERSION ($BUILD_NUMBER)" >&2; exit 1; }
done
for appex in "$APP"/Contents/PlugIns/*.appex; do
  ents=$(codesign -d --entitlements - --xml "$appex" 2>/dev/null)
  [[ $ents == *com.apple.security.app-sandbox* ]] || { echo "error: $appex is not sandboxed" >&2; exit 1; }
done

if [[ ${SKIP_NOTARIZE:-} == 1 ]]; then
  echo "SKIP_NOTARIZE=1: stop before notarization. Signed app: $APP"
  exit 0
fi

echo "==> notarize"
ditto -c -k --keepParent "$APP" "$OUT/notarize.zip"
xcrun notarytool submit "$OUT/notarize.zip" \
  --key "$ASC_KEY_PATH" --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID" \
  --wait --timeout 1h --output-format json | tee "$OUT/notarytool.json"
STATUS=$(plutil -extract status raw -o - "$OUT/notarytool.json")
if [[ $STATUS != Accepted ]]; then
  ID=$(plutil -extract id raw -o - "$OUT/notarytool.json")
  xcrun notarytool log "$ID" --key "$ASC_KEY_PATH" --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID" || true
  echo "error: notarization status $STATUS" >&2
  exit 1
fi
rm "$OUT/notarize.zip"

echo "==> staple"
xcrun stapler staple "$APP"
xcrun stapler validate "$APP"

echo "==> verify"
spctl -a -vvv -t exec "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

ditto -c -k --keepParent "$APP" "$ZIP"
SHA256=$(shasum -a 256 "$ZIP" | cut -d ' ' -f 1)
echo "$SHA256  $(basename "$ZIP")" >"$ZIP.sha256"

if [[ -n ${GITHUB_OUTPUT:-} ]]; then
  { echo "version=$VERSION"; echo "zip=$ZIP"; echo "sha256=$SHA256"; } >>"$GITHUB_OUTPUT"
fi
echo "zip:     $ZIP"
echo "sha256:  $SHA256"
