#!/usr/bin/env bash
# Writes mac/Acknowledgements.html: the licences of the third-party code and
# data in the app. grammars.html comes from tools/grammars.blood.
set -euo pipefail
cd "$(dirname "$0")"
OUT=mac/Acknowledgements.html
BLOOD=${BLOOD:-blood}
# The folder of the toolchain in use.
TOOLCHAIN=$(dirname "$(realpath "$(command -v "$BLOOD")")")

part() { # TITLE USE FILE
  printf '<h2>%s</h2>\n<p class="used">%s</p>\n<pre>' "$1" "$2"
  sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' "$3"
  printf '</pre>\n'
}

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
pre { background: var(--pre); padding: .8rem; border-radius: 8px; white-space: pre-wrap; font-size: 12px; }
</style>
</head>
<body>
<h1>Acknowledgements</h1>
<p class="intro">Peek is MIT licensed. It contains the following third-party code and data, each under its own licence.</p>
HTML
  part KaTeX "Math typesetting." mac/Web/katex/LICENSE
  part "KaTeX fonts" "" mac/Web/katex/fonts/OFL.txt
  part Blood "Language runtime, standard library, and the regex and objc packages." "$TOOLCHAIN/LICENSE"
  part "Blood: third-party notices" "" "$TOOLCHAIN/THIRD-PARTY-NOTICES.md"
  part Unicode "Character tables in Blood." "$TOOLCHAIN/UNICODE-LICENSE.txt"
  cat grammars.html
  printf '</body>\n</html>\n'
} >"$OUT"
echo "wrote $OUT"
