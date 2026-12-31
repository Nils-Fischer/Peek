#!/usr/bin/env bash
# Install the Blood compiler that Peek needs, for CI. It checks the SHA-256 of
# the download. On your own Mac: https://blood-lang.org.
#
# Usage: scripts/install-blood.sh DIR    (the program is then DIR/blood)
set -euo pipefail

VERSION=0.0.22
SHA256=c25990eff1787df0a1be04a66173f5f46c32d0c9c90766ec3b28a70d6f17d5c4

DIR=${1:?usage: scripts/install-blood.sh DIR}
[[ $(uname -sm) == "Darwin arm64" ]] || { echo "error: Blood builds Mac programs on Apple silicon only" >&2; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -fsSL -o "$tmp/blood.tar.gz" \
  "https://github.com/anomalyco/blood/releases/download/v$VERSION/blood-$VERSION-macos-arm64.tar.gz"
echo "$SHA256  $tmp/blood.tar.gz" | shasum -a 256 -c - >/dev/null || { echo "error: SHA-256 of Blood $VERSION does not match" >&2; exit 1; }
mkdir -p "$DIR"
tar -xzf "$tmp/blood.tar.gz" -C "$DIR"
"$DIR/blood" -V
