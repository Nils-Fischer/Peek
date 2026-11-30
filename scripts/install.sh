#!/usr/bin/env bash
# Install Peek, then open it once so that macOS turns on its Quick Look previews.
#
#   curl -fsSL https://raw.githubusercontent.com/Nils-Fischer/Peek/main/scripts/install.sh | bash
#
# With Homebrew: installs the cask from the tap Nils-Fischer/homebrew-tap.
# Without Homebrew: downloads the latest release, checks its SHA-256 and
# moves Peek.app to /Applications.
set -euo pipefail

REPO=Nils-Fischer/Peek
CASK=nils-fischer/tap/peek
APP=/Applications/Peek.app
BUNDLE_ID=com.nilsfischer.peek
TEAM=FLB2995A8X
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
# Developer ID Application certificate (Apple's OIDs) of Peek's team.
REQUIREMENT="identifier \"$BUNDLE_ID\" and anchor apple generic \
and certificate 1[field.1.2.840.113635.100.6.2.6] exists \
and certificate leaf[field.1.2.840.113635.100.6.1.13] exists \
and certificate leaf[subject.OU] = \"$TEAM\""

fail() { echo "error: $*" >&2; exit 1; }

[[ $(uname -s) == Darwin ]] || fail "Peek is for macOS only."
major=$(sw_vers -productVersion | cut -d. -f1)
(( major >= 15 )) || fail "Peek needs macOS 15 or later."

if command -v brew >/dev/null; then
  echo "==> Install with Homebrew"
  # Homebrew 7 loads casks from other taps only when the user trusts them.
  if brew help trust >/dev/null 2>&1; then
    brew trust --cask "$CASK"
  fi
  if brew list --cask "$CASK" >/dev/null 2>&1; then
    brew upgrade --cask "$CASK"
  else
    brew install --cask "$CASK"
  fi
else
  echo "==> Install from the latest GitHub release"
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  # Read the version from the redirect of the latest release, then download
  # from that exact tag: a release made meanwhile cannot mix the files.
  latest=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest")
  version=${latest##*/v}
  [[ $version =~ ^[0-9]+(\.[0-9]+)*$ ]] || fail "no release found."
  base="https://github.com/$REPO/releases/download/v$version"
  zip="Peek-$version.zip"
  curl -fsSL -o "$tmp/$zip" "$base/$zip"
  curl -fsSL -o "$tmp/$zip.sha256" "$base/$zip.sha256"
  (cd "$tmp" && shasum -a 256 -c "$zip.sha256" >/dev/null) || fail "SHA-256 of $zip does not match."
  ditto -x -k "$tmp/$zip" "$tmp/app"
  # The release could be replaced together with its checksum: also require
  # Peek's bundle ID and Developer ID team, then Gatekeeper (notarized).
  codesign --verify --deep --strict -R="$REQUIREMENT" "$tmp/app/Peek.app" ||
    fail "Peek.app is not signed by Peek's developer (team $TEAM)."
  spctl -a -t exec "$tmp/app/Peek.app" || fail "Gatekeeper rejects Peek.app."

  run() { "$@" 2>/dev/null || sudo "$@"; }

  # An earlier run that stopped during the swap left the old app in its
  # staging folder: put it back first.
  if [[ ! -d $APP ]]; then
    for backup in /Applications/.peek-install.*/Peek-old.app; do
      [[ -d $backup ]] && run mv "$backup" "$APP" && break
    done
  fi

  # Stage in a folder of this run on the same volume, then swap; put the old
  # app back if the swap fails.
  stage=$(run mktemp -d /Applications/.peek-install.XXXXXX)
  staged=$stage/Peek.app old=$stage/Peek-old.app
  run ditto "$tmp/app/Peek.app" "$staged"
  codesign --verify --deep --strict -R="$REQUIREMENT" "$staged" || { run rm -rf "$stage"; fail "copy to $staged is damaged."; }
  # Quick Look uses no copy of Peek when it knows several: forget each
  # staging path while its bundle is still there.
  "$LSREGISTER" -u "$staged" >/dev/null 2>&1 || true
  osascript -e "quit app id \"$BUNDLE_ID\"" >/dev/null 2>&1 || true
  if [[ -d $APP ]]; then
    run mv "$APP" "$old"
  fi
  if ! run mv "$staged" "$APP"; then
    if [[ -d $old ]]; then run mv "$old" "$APP"; fi
    fail "could not move Peek.app to $APP."
  fi
  if [[ -d $old ]]; then "$LSREGISTER" -u "$old" >/dev/null 2>&1 || true; fi
  run rm -rf "$stage"
  "$LSREGISTER" -f "$APP" >/dev/null 2>&1 || true
fi

echo "==> Open Peek once to turn on the previews"
# By bundle ID: Homebrew may use another app folder (--appdir).
open -b "$BUNDLE_ID"
