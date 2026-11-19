# Peek

Quick Look previews that macOS and iOS lack: Jupyter notebooks, Markdown, and source code and
other text in about 220 languages.

## Layout

| Path | What |
|---|---|
| `core/nbhtml` | Rust: a file (`.ipynb`, Markdown, code, other text) → one HTML document; `render_file` picks the renderer from the file name. Parsing modelled on [nbv](https://github.com/phd1000x-ux/nbv); markdown via pulldown-cmark, code via syntect, math left for KaTeX. |
| `core/peekffi` | C interface (`include/peek_core.h`) built as a static library for Swift. |
| `apple/PeekKit` | Swift package: FFI wrapper, `PeekWebController` (WKWebView + `peek://` scheme), web assets (KaTeX 0.16.22, `peek.js`, served at `peek://local/_peek/`). |
| `apple/Peek` | Setup app (macOS + iOS). It opens no files. On macOS it has no Dock icon or menu bar, shows one setup window and quits when that closes. |
| `apple/PeekPreview` | Quick Look preview extension (macOS + iOS, same source). |
| `apple/PeekThumbnail` | Quick Look thumbnail extension (macOS + iOS, same source). |
| `apple/project.yml` | XcodeGen spec. `Peek.xcodeproj` is generated and not committed. |
| `scripts/build-core.sh` | Builds `apple/PeekKit/PeekCoreFFI.xcframework` from `core/`. |
| `scripts/make_sample.py` | Builds and runs the test notebook (`core/nbhtml/tests/fixtures/sample.ipynb`). |
| `scripts/snapshot.swift` | Renders an HTML file in WKWebView and saves a PNG. |
| `scripts/timing` | End-to-end timing of a preview in a real WKWebView (Swift package, links PeekKit). |

## Build the apps

Use Xcode 26 or later to compile the Icon Composer app icon.

```sh
./scripts/build-core.sh            # after any change under core/
cd apple && xcodegen && open Peek.xcodeproj
```

Run the `Peek` scheme once; macOS then registers the extensions. Select a `.ipynb`, Markdown or code file in Finder and press Space.
Build into `build/DerivedData` only (`-derivedDataPath build/DerivedData`): with two registered
copies of Peek, Quick Look uses neither. The setup window warns about other copies.

The app does not need to run, also not at login: Quick Look starts the extensions when it needs
them. The setup window shows whether they are on. If one is off, it opens the Quick Look sheet in
System Settings (General › Login Items & Extensions) and shows a hint at the bottom of that
window. In the sandbox, `pluginkit` cannot read the switches (`unauthorized discovery flag`);
then the window asks the user to check them.

File types: Quick Look gives a file to Peek only for types that `QLSupportedContentTypes` in
`apple/project.yml` lists exactly; for a parent type the system's own preview wins. Extensions
that macOS has no type for are declared there as `app.peek.source-code` and `app.peek.markdown`.
Plain text, CSV and HTML always stay with the system.

Bundle IDs (`app.peek.Peek`, `app.peek.Peek.Preview`) are placeholders; change them in `project.yml`
before signing for a device or distributing.

## Develop the core

```sh
cargo test
cargo run --release -p nbhtml -- notebook.ipynb > out.html   # or any other file
swiftc -O -o /tmp/snapshot scripts/snapshot.swift && /tmp/snapshot out.html out.png 1000 dark
uv run scripts/make_sample.py   # regenerate the fixture (needs a working Jupyter kernel)
cargo run --release -p nbhtml --example bench -- --size 1M,10M   # rendering speed on large inputs
```

The benchmark makes its inputs (1 MB and more) from `core/nbhtml/tests/samples` each run, so the
repo holds no large files. `--write DIR` saves them, for example to open in Quick Look. It times
the streaming path that Quick Look uses: the first part (what Quick Look shows first) and all parts.

### End-to-end timing

`scripts/timing` times a preview as Quick Look runs it: render off the main thread, start WebKit
meanwhile, load, in a real WKWebView in a window of Quick Look's size. Build the core first.

```sh
./scripts/build-core.sh
cargo run --release -p nbhtml --example bench -- --size 10M --shape plain --write /tmp/peek-bench test.cpp
swift run -c release --package-path scripts/timing peek-timing --runs 3 /tmp/peek-bench/test-plain-10M.cpp
```

Columns, in ms from the start: `render` (first part rendered), `first` (`load` returned: Quick Look
shows the preview here), `paint` (a snapshot after `first`), `last` (all parts are in the page);
then the memory of the WebContent process and the peak of the harness process (which stands for
the extension). `--check` compares the text in the page with the file: no part lost, doubled or out
of order. `--png DIR` saves the first screen and a screen deep in the page.

Timings vary a lot with other load on the Mac; compare runs made close together.

### Rust toolchain

Use rustup, not Homebrew's `rust` formula: the formula has no iOS standard library.
With Homebrew's `rustup`, put its proxies on `PATH`: `export PATH="/opt/homebrew/opt/rustup/bin:$PATH"`.
`build-core.sh` finds rustup's toolchain by itself.

## Security

Notebooks are untrusted. Each render carries a Content Security Policy with a fresh nonce, so only
Peek's own scripts run; `<script>` in outputs or markdown does not. SVG outputs load as `<img>`.
The web view shows the rendered document and allows links within the page. On macOS, clicked
web and mail links open in the default app. The web view cancels other navigations.

The renderer blocks web image requests in Quick Look and in the dev CLI's HTML. Markdown web
images show their alt text. Quick Look reads only the file being previewed, so images next to
it show a placeholder.

## License

MIT, see [LICENSE](LICENSE). Bundled third-party code keeps its own license (KaTeX: MIT,
`apple/PeekKit/Sources/PeekKit/Web/katex/LICENSE`).
