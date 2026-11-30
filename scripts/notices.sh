#!/usr/bin/env bash
# Writes apple/Support/Acknowledgements.html: the licences of the third-party
# code and data in the app. Run after any change to Cargo.lock or the web
# assets. Needs cargo-about (`brew install cargo-about`).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/apple/Support/Acknowledgements.html"
cd "$root"

escape() { sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' "$1"; }

crates="$(cargo about generate --locked scripts/notices/crates.hbs)"
syntaxes="$(cargo run --quiet --locked --release -p nbhtml --example acknowledgements)"
onig_sys="$(cargo metadata --locked --format-version 1 \
  | python3 -c 'import json,sys; print(next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"] == "onig_sys"))')"
oniguruma="$(dirname "$onig_sys")/oniguruma/COPYING"

{
  cat <<'HTML'
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Peek Acknowledgements</title>
<style>
:root { color-scheme: light dark; --muted: #6e6e73; --rule: #d2d2d7; --pre: #f5f5f7; }
@media (prefers-color-scheme: dark) { :root { --muted: #98989d; --rule: #38383a; --pre: #1c1c1e; } }
body { font: 14px/1.5 -apple-system, system-ui, sans-serif; max-width: 52rem; margin: 2rem auto; padding: 0 1rem; }
h2 { margin-top: 2.5rem; border-bottom: 1px solid var(--rule); padding-bottom: .3rem; }
h3 { font-size: 1rem; margin: 1.5rem 0 .3rem; }
.used, .intro { color: var(--muted); }
.crates { columns: 3 12rem; padding-left: 1.2rem; }
pre { background: var(--pre); padding: .8rem; border-radius: 8px; white-space: pre-wrap; font-size: 12px; }
a { color: inherit; }
</style>
</head>
<body>
<h1>Acknowledgements</h1>
<p class="intro">Peek is MIT licensed. It contains the following third-party code and data, each under its own licence.</p>
<h2>KaTeX</h2>
<p class="used">Math typesetting.</p>
HTML
  printf '<pre>%s</pre>\n' "$(escape apple/PeekKit/Sources/PeekKit/Web/katex/LICENSE)"
  printf '<h2>KaTeX fonts</h2>\n<pre>%s</pre>\n' "$(escape apple/PeekKit/Sources/PeekKit/Web/katex/fonts/OFL.txt)"
  printf '<h2>Oniguruma</h2>\n<p class="used">Regular expressions, in onig_sys.</p>\n<pre>%s</pre>\n' "$(escape "$oniguruma")"
  printf '%s\n%s\n</body>\n</html>\n' "$crates" "$syntaxes"
} > "$out"

echo "Wrote $out"
