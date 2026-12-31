# Peek

**Fast, sandboxed macOS Quick Look previews and Finder thumbnails for Jupyter notebooks, Markdown, and 220+ code and data formats.**

[![macOS 15+](https://img.shields.io/badge/macOS-15%2B-000000?style=flat-square&logo=apple)](https://github.com/Nils-Fischer/Peek/releases/latest)
[![Universal Binary](https://img.shields.io/badge/arch-Apple%20Silicon%20%2B%20Intel-blue?style=flat-square)](https://github.com/Nils-Fischer/Peek/releases/latest)
[![Notarized](https://img.shields.io/badge/Developer%20ID-Notarized-2ea44f?style=flat-square)](https://github.com/Nils-Fischer/Peek/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-grey?style=flat-square)](LICENSE)

<p align="center">
  <a href="https://github.com/user-attachments/assets/7daf3718-0e00-4c08-a210-3a0d4cd04f23">
    <img src="docs/assets/peek-launch.png" alt="Watch Peek in action — Quick Look for developers" width="840">
  </a>
  <br>
  <a href="https://github.com/user-attachments/assets/7daf3718-0e00-4c08-a210-3a0d4cd04f23">▶ Watch the 31-second demo</a>
</p>

Select a file in Finder and press **Space** to preview it with Peek.

---

## Install

Requires **macOS 15 (Sequoia) or later**. Universal binary (Apple Silicon + Intel), signed with Developer ID and notarized by Apple (~10.2 MB download).

### One-line install (with or without Homebrew)

```sh
curl -fsSL https://raw.githubusercontent.com/Nils-Fischer/Peek/main/scripts/install.sh | bash
```

Uses Homebrew when available, or downloads the latest release, verifies its SHA-256 checksum, Developer ID signature, and Gatekeeper notarization, installs `Peek.app` to `/Applications`, and opens it once to enable Quick Look.

### Homebrew

```sh
brew trust --cask nils-fischer/tap/peek   # required on Homebrew 7 for third-party taps
brew install --cask nils-fischer/tap/peek
open -a Peek
```

### Direct download

Grab `Peek-<version>.zip` from [GitHub Releases](https://github.com/Nils-Fischer/Peek/releases/latest), drag `Peek.app` to `/Applications`, and open it once.

> [!NOTE]
> **Zero background footprint.** Peek has no Dock icon, no menu bar item, and no login daemon. Open Peek once to check or enable its Quick Look extensions in System Settings, then close it — macOS launches the sandboxed extensions only when Finder needs them.

---

## What Peek Supports

### Jupyter Notebooks (`.ipynb`, nbformat 3 & 4)
- **Rich cell outputs**: PNG, JPEG, GIF, WebP (with Retina sizing and JPEG header dimension detection), SVG (rendered safely as `<img>`), HTML outputs, and theme-aware `pandas` DataFrames.
- **Math & Markdown**: GitHub-flavoured Markdown with tables, task lists, footnotes, pasted `attachment:` images, and bundled **KaTeX 0.16.22** (loaded only when TeX is detected).
- **Code & IPython**: Syntax highlighting for the notebook kernel plus IPython cell/line magics (`%%bash`, `%%sql`, `%%writefile`, `!cmd`, `?obj` / `obj??`).
- **Streams & errors**: Full ANSI SGR color support for stdout, stderr, and tracebacks, `\r` progress-bar collapsing, and stream capping (1,000 lines / 128 KB per run) so runaway logs never hang Quick Look.
- **Interactive outputs**: Clean placeholders for outputs requiring JavaScript (Plotly, Vega-Lite, Bokeh, HoloViews, ipywidgets) instead of broken blank boxes.

<details>
<summary>Jupyter notebook preview</summary>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/preview-notebook-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/preview-notebook-light.png">
    <img alt="Peek previewing a Jupyter notebook with KaTeX math, pandas DataFrame, and matplotlib plot" src="docs/assets/preview-notebook-light.png" width="840">
  </picture>
</p>
</details>

### Scientific & Notebook-like Documents
- **Jupytext percent scripts** (`# %%`, `# %% [markdown]` in `.py`, `.r`, `.jl`, `.sh`, `.rb`, `.ps1`) rendered as notebook cells.
- **R Markdown** (`.rmd`), **Quarto** (`.qmd`), **MyST** (`{code-cell}`), and **MDX** (`.mdx`).
- **Markdown** (`.md`, `.markdown`, `.mdown`, `.mkd`) with highlighted YAML (`---`) and TOML (`+++`) front matter, GFM tables/task lists, and local KaTeX math.
- **Typesetting & docs**: **Typst** (`.typ`), **LaTeX** (`.tex`, `.sty`, `.cls`, `.bib`), **reStructuredText** (`.rst`), **AsciiDoc** (`.adoc`), **Org** (`.org`).

<details>
<summary>Markdown preview</summary>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/preview-markdown-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/preview-markdown-light.png">
    <img alt="Peek previewing GitHub-flavoured Markdown with tables, code blocks, and KaTeX math" src="docs/assets/preview-markdown-light.png" width="840">
  </picture>
</p>
</details>

### Source Code, Configs, Logs & Tables (~220 Languages)
- **~220 grammars** from `syntect`'s default set (tried first) and `bat`'s syntax set, covering Rust, Go, TypeScript/TSX, Python, C/C++, Swift, Zig, Nix, Haskell, OCaml, Elixir, Kotlin, Scala, SQL, Protobuf, GraphQL, Terraform/HCL, Vue, Svelte, SCSS, Assembly, and more.
- **Line-number gutter** sized dynamically to the file, excluded automatically when selecting and copying code.
- **Smart format handling**:
  - **`.ts` disambiguation**: Highlights TypeScript while checking MPEG-2 Transport Stream sync bytes (`0x47`) so real `.ts` video files still fall back to macOS.
  - **Binary `.plist` files**: Automatically decoded to highlighted XML (within an 8 MB safety budget).
  - **Minified JSON**: Single-line JSON/JSONC/JSON5 files with lines over 20 KB are pretty-printed while preserving key order and exact number text.
  - **Lockfiles**: `Cargo.lock`, `uv.lock`, `yarn.lock`, `bun.lock`, `flake.lock`, `Podfile.lock`, `composer.lock`, and others are highlighted by their underlying format.
  - **Extensionless files & dotfiles**: `Dockerfile`, `Makefile`, `.gitignore`, `.env`, `.zshrc`, `.bashrc`, and shebang scripts (`#!`) are matched by filename or first line; binary files cleanly return an error so Finder shows its standard file card.
  - **Diffs & patches** (`.diff`, `.patch`) with inserted/deleted line highlighting.
  - **ANSI logs** (`.log`) with full SGR colors and `\r` handling carried across streamed chunks.
  - **TSV tables** (`.tsv`) streamed as formatted HTML tables (up to 2,000 rows / 20,000 cells / 128 columns) with right-aligned tabular numbers.

<details>
<summary>Source code preview</summary>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/preview-code-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/preview-code-light.png">
    <img alt="Peek previewing Swift source code with syntax highlighting and line numbers" src="docs/assets/preview-code-light.png" width="840">
  </picture>
</p>
</details>

### Native Finder Thumbnails
- Drawn directly with **CoreText** at Retina scale in Light & Dark mode — no WebKit process spun up just to paint Finder icons.
- Notebook thumbnails stream only cell sources (skipping outputs) and cap at 40 lines so even multi-megabyte notebooks thumbnail quickly.

<details>
<summary>Notes on macOS Quick Look file-type precedence</summary>

- **Plain text (`.txt`), CSV (`.csv`), and HTML (`.html`)** always stay with macOS's built-in preview — macOS does not allow third-party Quick Look extensions to override them.
- **Markdown**: If another Quick Look extension (such as Obsidian or QLMarkdown) also claims Markdown, macOS lets you choose which one is active in **System Settings › General › Login Items & Extensions › Quick Look**.
- **Exact content types**: Peek registers 41 explicit UTTypes and 76 imported extensions (verified against 130 sample files in CI) so it wins cleanly over macOS's generic plain-text fallback.

</details>

---

## Performance & Benchmarks

Peek is engineered so pressing Space feels instant even on huge files:

1. **Overlapped startup**: Peek renders the first screen off the main thread while `WKWebView` boots its WebContent process (~60–80 ms floor) concurrently.
2. **HTML streaming over `peek://`**: The first screen (~120 lines / 16 KB) arrives immediately and Quick Look reveals the window on first paint (`requestAnimationFrame`). Remaining chunks stream into the same document response in parallel waves with zero DOM-injection scripts.
3. **Speculative parallel highlighting**: Large code files are highlighted across CPU cores in waves while carrying parse state across block boundaries and verifying speculative guesses — producing **exact serial-equivalent colors** even on dense or deeply nested files.
4. **Compact DOM & bounded memory**: Flat single-letter highlight classes produce **~20× smaller HTML** than `syntect`'s default nested spans. Combined with `content-visibility: auto`, off-thread image serving via `peek://local/_img/` (~2× faster on image-heavy notebooks), and capping syntax colors at 4 MB (with plain text continuing up to 128 MB), memory stays predictable instead of crashing WebKit.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/benchmark-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/benchmark-light.svg">
    <img alt="End-to-end Quick Look latency chart on Apple M3" src="docs/assets/benchmark-light.svg" width="840">
  </picture>
</p>

### End-to-End Preview Timing (`WKWebView`, Apple M3, 8-core, 16 GB)

Measured with version 0.1.0, whose renderer was in Rust, in a real `960 × 1000` `WKWebView` window (median of 3 runs):

| File | Size | First Screen Rendered | Quick Look Visible | Full File Loaded | WebContent RAM |
|---|---:|---:|---:|---:|---:|
| `JupyterNotebook.ipynb` | 194 KB | 6 ms | **58 ms** | 66 ms | 44 MB |
| `sample.ipynb` *(plots, pandas, KaTeX)* | 30 KB | 5 ms | **86 ms** | 93 ms | 60 MB |
| `example.md` *(GFM + KaTeX)* | 1 KB | 3 ms | **93 ms** | 96 ms | 58 MB |
| Rust (`output.rs`) | 1 MB | 7 ms | **72 ms** | 214 ms | 94 MB |
| Rust (`output.rs`) | 10 MB | 9 ms | **84 ms** | 639 ms | 250 MB |
| Rust (`output.rs`) | 50 MB | 19 ms | **85 ms** | 926 ms | 355 MB |
| C++ (`test.cpp`) | 1 MB | 7 ms | **69 ms** | 314 ms | 117 MB |
| C++ (`test.cpp`) | 10 MB | 9 ms | **81 ms** | 1,009 ms | 326 MB |
| C++ (`test.cpp`) | 50 MB | 19 ms | **96 ms** | 1,286 ms | 418 MB |
| TSX (`app.tsx`) | 1 MB / 10 MB | 8 / 10 ms | **70 / 94 ms** | 427 / 1,385 ms | 124 / 359 MB |
| Python (`battest.py`) | 1 MB / 10 MB | 9 / 9 ms | **96 / 74 ms** | 398 / 1,174 ms | 180 / 527 MB |
| JSON (`test.json`) | 1 MB / 10 MB | 5 / 11 ms | **67 / 85 ms** | 185 / 565 ms | 122 / 372 MB |

> Before streaming and parallel waves, a 1 MB file took **1.3–8.0 s** to appear (and anything larger was truncated at 1 MB). Peek now shows the first screen of a **50 MB** file in **<100 ms** — a **5×–25×** speedup to first paint while supporting files up to 128 MB.

### Renderer: 0.2.0 (Blood) and 0.1.0 (Rust)

Time to render the whole file and peak memory of the renderer, without WebKit, measured in the same run:

| File | Size | 0.1.0 | 0.2.0 | 0.1.0 memory | 0.2.0 memory |
|---|---:|---:|---:|---:|---:|
| C | 3.0 MB | 517 ms | **106 ms** | 20 MB | **11 MB** |
| Python | 5.5 MB | 1,187 ms | **267 ms** | 26 MB | **13 MB** |
| JSON | 4.2 MB | 960 ms | **90 ms** | 45 MB | **21 MB** |
| Markdown | 3.9 MB | 364 ms | **122 ms** | 111 MB | **52 MB** |
| Notebook | 3.3 MB | 60 ms | **29 ms** | 11 MB | **8 MB** |

---

## Security & Privacy

Notebooks and downloaded source files are treated as **untrusted input**:

- **Strict per-render CSP**: Every rendered preview carries a Content Security Policy with a fresh random nonce so only Peek's own bundled scripts (KaTeX auto-render and first-paint signaling) can run. Any `<script>` inside notebook HTML outputs or Markdown is blocked.
- **Safe SVG handling**: SVG outputs render via `<img>` so embedded scripts cannot execute.
- **Zero network requests**: Remote web images in Markdown and HTML are blocked (showing alt text or a placeholder instead). The web view uses a `.nonPersistent()` data store and cancels all navigations except in-page anchors and user-clicked `http`/`https`/`mailto` links (which open in your default macOS app).
- **Sandboxed extensions**: Both `PeekPreview.appex` and `PeekThumbnail.appex` run inside the macOS App Sandbox with Hardened Runtime, signed with Developer ID and notarized by Apple.

---

## Roadmap

Tracked in detail in [GAPS.md](GAPS.md):

- [ ] **Viewport-driven highlighting for huge files** — highlight only chunks near the viewport on demand via `peek://` from saved parse states, lifting the 4 MB color limit without inflating WebKit memory.
- [ ] **Externalized inline SVG & `data:` images** — serve large matplotlib SVG outputs via `peek://local/_img/` like raster outputs instead of keeping base64 inline in HTML.
- [ ] **Faster cold-start grammar load** — warm up common grammars while WebKit starts to trim the 30–70 ms first-use regex compile cost on heavier grammars (SCSS, Scala, Less).
- [ ] **Better speculative guesses & streaming** — improve parallel-wave hit rate for grammars like PHP, pipeline waves to eliminate barrier stalls, and stream huge Markdown / notebook JSON incrementally.
- [ ] **Additional native grammars** — dedicated `.sublime-syntax` grammars for formats currently using approximate fallbacks (`.astro`, `.json5`, `haproxy.cfg`, Wolfram, SAS, Stata).

---

## Building from Source

Peek is written in [Blood](https://github.com/anomalyco/blood): about 7,300 lines for the renderer, the setup app and the two Quick Look extensions.

See [DEVELOPMENT.md](DEVELOPMENT.md) for the repository layout, the tests and the notarized release workflow.

```sh
cd blood
blood test tests/page_tests.blood --release     # whole files, with all 130 format samples
./build-app.sh                                  # build/Peek.app, Apple silicon and Intel
```

## License & Acknowledgements

MIT License — see [LICENSE](LICENSE).

Peek builds on open-source work including [Blood](https://github.com/anomalyco/blood), the syntax definitions of [syntect](https://github.com/trishume/syntect) and [bat](https://github.com/sharkdp/bat) (from [two-face](https://github.com/CosmicHorrorDev/two-face)), [KaTeX](https://katex.org/), and [nbv](https://github.com/phd1000x-ux/nbv). Complete third-party notices are bundled under **Acknowledgements** in the Peek setup window.
