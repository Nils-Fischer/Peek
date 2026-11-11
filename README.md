# Peek

Quick Look previews that macOS and iOS lack: Jupyter notebooks first, then Markdown.

## Layout

| Path | What |
|---|---|
| `core/nbhtml` | Rust: `.ipynb` → one HTML document. Parsing modelled on [nbv](https://github.com/phd1000x-ux/nbv); markdown via pulldown-cmark, code via syntect, math left for KaTeX. |
| `core/peekffi` | C interface (`include/peek_core.h`) built as a static library for Swift. |
| `apple/PeekKit` | Swift package: FFI wrapper, `PeekWebController` (WKWebView + `peek://` scheme), `NotebookView`, web assets (KaTeX 0.16.22, `peek.js`, served at `peek://local/_peek/`). |
| `apple/Peek` | SwiftUI app (macOS + iOS): opens notebooks; macOS shows a setup window. |
| `apple/PeekPreview` | Quick Look preview extension (macOS + iOS, same source). |
| `apple/project.yml` | XcodeGen spec. `Peek.xcodeproj` is generated and not committed. |
| `scripts/build-core.sh` | Builds `apple/PeekKit/PeekCoreFFI.xcframework` from `core/`. |
| `scripts/make_sample.py` | Builds and runs the test notebook (`core/nbhtml/tests/fixtures/sample.ipynb`). |
| `scripts/snapshot.swift` | Renders an HTML file in WKWebView and saves a PNG. |

## Build the apps

```sh
./scripts/build-core.sh            # after any change under core/
cd apple && xcodegen && open Peek.xcodeproj
```

Run the `Peek` scheme once; macOS then registers the extension. Select a `.ipynb` in Finder and press Space.
If no preview shows: System Settings › General › Login Items & Extensions › Quick Look › Peek.

Bundle IDs (`app.peek.Peek`, `app.peek.Peek.Preview`) are placeholders; change them in `project.yml`
before signing for a device or distributing.

## Develop the core

```sh
cargo test
cargo run --release -p nbhtml -- notebook.ipynb > out.html
swiftc -O -o /tmp/snapshot scripts/snapshot.swift && /tmp/snapshot out.html out.png 1000 dark
uv run scripts/make_sample.py   # regenerate the fixture (needs a working Jupyter kernel)
```

### Rust toolchain

Use rustup, not Homebrew's `rust` formula: the formula has no iOS standard library.
With Homebrew's `rustup`, put its proxies on `PATH`: `export PATH="/opt/homebrew/opt/rustup/bin:$PATH"`.
`build-core.sh` finds rustup's toolchain by itself.

## Security

Notebooks are untrusted. Each render carries a Content Security Policy with a fresh nonce, so only
Peek's own scripts run; `<script>` in outputs or markdown does not. SVG outputs load as `<img>`.
The web view may only show the rendered document: other navigations (links to local files,
`<meta http-equiv="refresh">`) are cancelled; clicked web and mail links open in the default app.

Images: Quick Look makes no network requests and reads only the notebook, so web images show
their alt text and images next to the notebook show a placeholder. The app loads `https:` images,
and images in the notebook's folder after the user allows access to it once (a security-scoped
bookmark). Only image files are served from that folder, and never from outside it.
