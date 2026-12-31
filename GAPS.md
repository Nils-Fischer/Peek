# Remaining gaps

Known gaps after the speed, image and highlighting work on `perf/fast-preview`, and the plan
for formats beyond notebooks.
Peek 0.2.0 is written in Blood (`blood/`). Items done before it name files and commits of the
Rust and Swift version, which is in the Git history up to `86bc191`. There is no iOS version.

Tick an item when it is done; add the commit.

Effort: **S** = hours, **M** = a day or two, **L** = more.

## Not yet verified

- [ ] **Release of the Blood version.** Developer ID signing, notarization and the CI workflows
  were not run yet.
- [ ] **Re-review of the last fixes.** Fable reviewed the last four feature commits (`1f6b195` to
  `12a08c3`). The fixes after that review (`4b75402`, `964f2c9`) are not re-reviewed.
- [x] **`main` branch.** Created at the tip of `perf/fast-preview` (`3164ecb`).

## Product

- [x] **Quick Look thumbnails** (`4e0625a`). The macOS and iOS targets draw source
  with CoreText. The macOS thumbnail API used Peek for code and Markdown.
- [x] **Notebook thumbnail precedence.** `qlmanage -t` uses the old generator (`Text.qlgenerator`)
  and shows plain JSON. Finder and `QLThumbnailGenerator` show Peek's thumbnail for `.ipynb`
  (checked 2026-11-30). Also fixed: at Retina scale the thumbnail filled only the bottom half.
- [x] **nbformat 3** (`8c3aa84`). Peek reads the first worksheet. The test set includes
  `legacy.ipynb`.
- [x] **Setup app.** The app opens no files. On macOS it is an agent (`LSUIElement`: no Dock
  icon, no menu bar) with one setup window, and it quits when that closes. It does not run at
  login: Quick Look starts the extensions itself. The window shows whether both extensions are
  on, warns about other registered copies and about App Translocation, and opens the Quick Look
  sheet in System Settings with a hint at the bottom of that window (as Hex does). iOS shows one
  screen. Swift 6 language mode.
- [x] **Extension state in the sandbox.** `pluginkit -m` is refused in the sandbox
  (`unauthorized discovery flag (PKDiscoverAll)`), so the sandboxed app shows "Check that Peek
  is on", and the hint stays until System Settings closes. Without the app's sandbox (possible
  with Developer ID, not on the Mac App Store) the state shows and the hint closes by itself.
  **Decided:** Peek ships with Developer ID through Homebrew, so the setup app has no sandbox.
- [x] **App icon** (`060506e`). Icon Composer file `apple/Support/AppIcon.icon`.
- [ ] **Links to other notebooks.** Links such as `other.ipynb` are cancelled.
- [x] **Web links in iOS Quick Look** (`0d29180`). Not possible with a supported public API.
  [Apple lists Today and iMessage for URL opening](https://developer.apple.com/documentation/foundation/nsextensioncontext/open(_:completionhandler:)).
  [The Quick Look preview extension API](https://developer.apple.com/documentation/quicklook)
  has no URL opener.

## More formats

Goal: Peek previews much more than notebooks: all major code files, Markdown and related text
formats. The renderer already has most parts (syntect with about 220 languages, the Markdown
pipeline, KaTeX, the web view). What is missing is a way in for each format.

### Foundation

- [x] **One entry point in the core.** `render_file(name, bytes, options)` picks notebook,
  Markdown (also `.Rmd`, `.qmd`, `.mdx`) or text from the file name; text gets its grammar from
  the extension, the whole name (`Makefile`) or the first line (`#!`). FFI: `peek_stream_new` and `peek_stream_next`.
- [x] **Content types.** About 40 types in `QLSupportedContentTypes`, plus imported types
  `com.nilsfischer.peek.source-code` (70 extensions) and `com.nilsfischer.peek.markdown` for extensions that macOS has
  no type for. List every new type **exactly**: a parent type such
  as `public.source-code` loses to the system (see below). Traps: `.R` is
  `com.apple.rez-source`, `.ts` is `public.mpeg-2-transport-stream`.
- [x] **Precedence over the system previews (checked 2026-11-12, macOS 27.2, `qlmanage -p`).**
  - Peek wins for each type it lists exactly: JSON, YAML, TOML, XML, logs, diffs, C, JS, TSX,
    Python, Swift, shell, Makefile, and imported types (`.rs`, `.go`).
  - The system wins for types Peek covers only through a parent type (`public.source-code`).
  - The system always wins for `public.plain-text` (`.txt`, `LICENSE`), CSV and HTML, even when
    listed exactly. CSV tables in Quick Look are not possible.
  - Markdown: another installed extension (Obsidian here) won over Peek. Between third-party
    extensions the user picks in System Settings. Not tested further.
  - Not yet checked in Finder (space bar), only with `qlmanage`.
- [x] **Files without an extension (Quick Look).** Listing `public.data` sends untyped files
  (`Dockerfile`, `.gitignore`, `.env`, `.zshrc`) to Peek; PDFs, images, fonts, archives and
  other typed files stay with the system. For a binary file Peek returns an error, and Quick
  Look shows its own file card. `Makefile` is `public.make-source`. `LICENSE` and `README` are
  `public.plain-text`, which the system keeps.
- [x] **Text decoding.** UTF-8 with or without a byte order mark, UTF-16 with a byte order mark,
  else Latin-1. A NUL byte in the first 8 KB means binary. Not handled: UTF-16 without a byte
  order mark (counts as binary), other legacy encodings.
- [x] **Size limits** (`e40b082`). The 1 MB cut is gone. Text files are cut only at 128 MB (a
  safety limit: the extension holds the text). Colours stop after 4 MB, with a note: in
  WebKit, highlighted code takes about 60 MB of memory per MB, plain text about 3 MB. A line
  over 20,000 bytes is plain and wraps; only that line, the others keep their colours. The
  parser still goes over it, after its text is out (`e5e1043`), up to 256 KB (about 0.4 s);
  IPython magic lines count as empty lines (`a8ddc4c`). **Limit (decided):** a line over
  256 KB is not parsed; colours go on from the state before it, so the lines after it can
  have wrong colours (for example when a string or comment goes on past it).
  Markdown over 4 MB shows as highlighted source.
- [x] **Review round 1** (fixes `d3b2a07`, `e5e1043`, `44b9790`, `e7bfea4`, `1bd25d8`,
  `3c8cc67`): long lines escaped one block at a time; long lines parsed; colours stop at the
  limit, not after a wave; the first part has a byte budget; the text and cells are freed
  after use; page messages carry a document token.
- [x] **Review round 2** (`b7fbc2d`, `a8ddc4c`): the colour limit is checked before long
  lines, so a run of long lines no longer keeps the parser busy (4 MB line + 12 × 80 KB
  lines: 1.3 s → 13 ms); long IPython magic lines parse as in `run`.
- [x] **Review round 3** (of the Quick Look format work): tables stop at 20,000 cells (a
  0.5 MB TSV with 128 columns used 903 MB in WebKit); line numbers stop after 1,000,000
  lines (a 128 MB file of blank lines made 1.27 GB of HTML, now 135 MB); notebook
  thumbnails read only cell sources and the first worksheet; percent scripts skip empty
  cells, show as code above 2,000 cells, ignore markers in Python triple-quoted strings
  and read `# %% Title [markdown]`; nbformat 3 HTML cells and MIME-keyed outputs show; no
  UTF-8 panic in the fallback for outputs that need JavaScript; `.ts` is video only when it
  has sync bytes *and* is not UTF-8 text; JSONC line comments keep their line end; in logs,
  `\r` is applied to the whole text and keeps the escape codes it writes over; CR-only
  files get lines; stream cells estimate the height of the cut text; the image fallback
  checks `currentSrc` (srcset); a table cut at 4 MB keeps its last whole row; the JPEG
  frame header must be complete.
- [x] **Review round 4**: the Python string scan for percent scripts is one pass per line
  (a 1 MB line of triple quotes: 34 s → 13 ms) and skips one-line strings, escapes and
  comments; CR-only scripts get their cells; notebook thumbnails join each source while
  reading, keep 16 KB of it and at most 64 cells; CRLF logs are not copied; `.ts` with a
  byte order mark is text, and video needs three sync bytes; a TSV cut keeps rows by the
  reader's own row ends (quoted line ends, CR); a stray `worksheets` field in a v4
  notebook is ignored; stream heights count merged runs as they render; the script cell
  limit counts the last cell, and empty Markdown cells do not count.
  **Left as they are:** line numbers stop at the end of the block that passes 1,000,000
  lines; `abcdef\rxy` shows `xy` (a terminal shows `xycdef`); a JPEG frame header without
  its component data still gives a size.
- [x] **Grammar from a huge first line** (`c5b5ff4`, `ec2d6eb`). Peek matches at most
  20,000 bytes of the first line.
- [x] **Incremental rendering** (`e40b082`, `880167c`, `95743ad`). The first part (120 lines)
  renders at once; Quick Look shows it as soon as it is painted; the rest is highlighted in
  waves and streams into the same page request through the `peek://` scheme handler. Colours
  are the same as one serial pass (parse state carried over; guesses checked). Notebooks stream
  cells in waves. Measured with `scripts/timing` (`2bb4fd4`).
  Fixes: first block ends at a top-level line (`45d234c`); feed on GCD (`5bbcef8`).
  End to end, median of 2, on a loaded Mac (load average 11–18), 2026-11-15:

  | Input | Quick Look shows (before → after) | Last part (after) | WebContent MB (before → after) |
  |---|---|---|---|
  | C++ plain 1 / 10 / 50 MB | 1.9 / 1.5 / 1.3 s → 0.51 / 0.26 / 0.34 s | 2.2 / 5.1 / 6.4 s | 285 → 149 / 295 / 385 |
  | C++ dense 1 / 10 / 50 MB | 3.1 / 2.9 / 5.4 s → 0.27 / 0.26 / 0.26 s | 1.3 / 4.7 / 4.9 s | 277 → 122 / 295 / 392 |
  | C++ nested 1 / 10 / 50 MB | 4.2 / 4.1 / 5.0 s → 0.24 / 0.24 / 0.26 s | 1.1 / 3.6 / 4.4 s | 271 → 107 / 298 / 386 |
  | SCSS dense 1 / 10 / 50 MB | 8.0 / 7.9 / 8.0 s → 0.26 / 0.25 / 0.31 s | 3.4 / 9.6 / 10.2 s | 283 → 127 / 354 / 463 |
  | PHP plain 1 / 10 / 50 MB | 1.4 / 1.4 / 1.4 s → 0.18 / 0.12 / 0.17 s | 1.0 / 3.8 / 4.5 s | 139 → 64 / 112 / 209 |
  | Vue dense 1 / 10 / 50 MB | 2.7 / 2.8 / 2.8 s → 0.17 / 0.17 / 0.21 s | 1.1 / 3.5 / 3.9 s | 287 → 135 / 392 / 481 |

  Before, files over 1 MB were cut, so "before" is always about 1 MB of work. After, the last
  part of a 10 or 50 MB file is in the page after 3–10 s; colours stop at 4 MB.
- [ ] **PHP (and other grammars) guess badly.** In the PHP sample no block's start state meets
  a guess, so each wave runs at serial speed (1.7 MB/s; about as before). Better guesses:
  several candidate states, or a warm-up run over the lines before a block.
- [ ] **Colours for the whole file (M).** Highlight only the parts near the viewport, and
  plain text elsewhere, so that no colour limit is needed: a nonce'd script asks the scheme
  handler for a part's colours when it scrolls into view (CSP `connect-src` for `peek:`), and
  the core highlights that part again from its saved start state. Needs the core to keep the
  state at each part boundary (small) and the text.
- [ ] **Waves wait for their slowest block (S–M).** Each wave ends with a barrier, so cores sit
  idle at its end, more so with efficiency cores. Start the next wave's guesses while the
  serial check runs, or keep a window of blocks in flight.
- [ ] **Notebook streaming limits.** The JSON is parsed whole before the first part. Math is
  typeset once all parts are in (KaTeX loads at the end). Images on the first screen may not
  be painted when Quick Look shows the preview (lazy, async decode; as before).
- [ ] **Markdown in parts.** Markdown renders whole; over 4 MB it shows as source. Splitting
  breaks lists and reference links.

## Test set

- [x] **Sample files in the repo.** 123 files in `core/nbhtml/tests/samples` (bat, Linguist,
  hand-written; see its README). `tests/samples.rs` renders each and checks for highlighting,
  and that every extension in `project.yml` has a sample. Edge cases are generated in
  `tests/files.rs`. Found and fixed: no grammar for `.geojson`, `.jsonc`, `.json5` (now JSON),
  `.csh` (now bash), `.astro` (now HTML), `.vb` (now ASP's VBScript); minified files took 4 s
  per MB (lines over 20,000 bytes are now plain text, only those lines since `e40b082`).
- [x] **Large-file benchmark** (`3164ecb`). `examples/bench.rs` makes inputs of any size from the
  samples in memory, in four shapes. First result (1 MB of C++): `plain` 228 ms, `dense` (no
  blank lines) 904 ms, `nested` (inside one open block) 1,201 ms. Chunks that do not end at
  top level are highlighted again in series. Solved in `e40b082`: guesses checked at marks;
  the bench now times the first part and all parts of the streaming path.
- [x] **Samples expanded** (`c488675`): features that the samples lacked, from a review of every
  file. `JupyterNotebook.ipynb` and `Cargo.lock` not expanded.
- [x] **Empty files** (`20917a8`). The file tests cover empty code, Markdown, logs and TSV.
- [x] **New format samples.** `legacy.ipynb` (`8c3aa84`), `settings.plist` (`1ead2cf`),
  `cells.py` (`6e89439`), and `geometry.ts` (`bbf87ef`).

### Formats

- [x] **Source code.** All languages in the syntax set, same colors as notebooks.
- [x] **Line numbers** (`10ebab7`). The gutter shows one number per source line,
  even if the line wraps. Copying code omits the gutter. The WebKit timing harness
  matched the source text for 1 MB and 10 MB C++ files. One core benchmark run showed
  similar first-part and total times.
- [x] **`.ts` files** (`bbf87ef`). Peek claims the MPEG-TS type and highlights TypeScript
  source. `qlmanage -p` started Peek for both a TypeScript file and an MPEG-TS clip.
  Peek returned a binary-file error for the clip. Real `.ts` videos show the file card.
- [x] **Markdown.** GitHub-flavoured tables and task lists, math and highlighted code blocks.
  Another Markdown extension may win in Quick Look (see above).
- [x] **Markdown front matter.** YAML (`---`) and TOML (`+++`) front matter shows as a
  highlighted block (`64f5298`). MDX `import`/`export` lines still show as paragraphs.
- [x] **Config and data text.** JSON, YAML, TOML, INI, `.env`, XML as highlighted text.
- [x] **One-line JSON** (`037e44d`). Peek indents files with lines over 20,000 bytes.
  It keeps the key order and number text. If the new text exceeds the size limit, it
  shows the source with long lines wrapped.
  **Cost (not fixed):** the indented copy is made before the first part, so a 50 MB file
  shows after about 85 ms, not 13 ms, and needs a second copy (+50 MB). Indenting in parts
  needs the highlighter to take its text in parts.
- [x] **Wrong grammars** (`64f5298`): `.s`/`.S` (was R), `.sass` (was Haml), `.fish` (was bash),
  `.h` (was Objective-C, now C++), `httpd.conf` (was nginx), `.ksh`, `.Containerfile`.
- [ ] **Approximate grammars (later).** `.vb`, `.csh`, `.astro`, `.json5` and `haproxy.cfg` use a near
  grammar (VBScript, bash, HTML, JSON, INI); neither syntax set has a real one. JSON5 shows
  unquoted keys and single quotes as errors; HAProxy lines show as strings. A real grammar could
  be added as a `.sublime-syntax` file.
- [ ] **Grammar faults in samples (later).** From the sample review: an unclosed quote or bracket spoils
  the rest of `build.bat`, `ess-julia.el` and `common.scm`; `.el` and `.scm` use Common Lisp;
  Swift, PowerShell, Haskell and OCaml miss some function, variable and type classes.
- [x] **`.plist`** (`1ead2cf`). Peek claims the type and converts binary plists to XML
  within a size limit. `qlmanage -p` on macOS 27.2.1 used Peek for XML and binary plists.
- [x] **Tables** (`e50a541`). Peek streams TSV and CSV tables with up to 2,000 rows and
  aligns numbers to the right. `qlmanage -p` on macOS 27.2.1 started Peek for TSV.
  The same check used the system preview for CSV.
- [x] **Notebook-like formats** (`6e89439`). Percent scripts show code and Markdown cells.
  R Markdown, Quarto and MyST code chunks show as notebook input cells. Files over 4 MB
  show as source.
- [x] **Logs with ANSI colours** (`ad04304`). ANSI colours carry across parts in
  `.log` and `.txt` files. The colour size limit also applies to these files.
- [x] **LaTeX and reStructuredText** (`011d7c6`). Verified that the `.tex` and `.rst`
  samples show highlighted source.
- [x] **Diffs and patches** (`2f82c9d`, `011d7c6`). Verified the inserted and deleted
  colours in both sample formats.
- [x] **Thumbnails per format** (`4e0625a`). Peek takes up to 40 lines of code, Markdown
  source or notebook cell source. Notebooks over 16 MB use the system thumbnail.

## Rendering

- [x] **Raw HTML web images in Quick Look** (`5fd4217`). If an image fails to load,
  Peek shows the missing-image placeholder. The renderer blocks web image requests in Quick
  Look and in the dev CLI's HTML. Markdown web images show their alt text.
- [x] **JPEG size** (`432977f`). When size metadata is absent, Peek reads the size
  from the baseline or progressive JPEG header.
- [ ] **Inline SVG and Markdown `data:` images.** They stay base64 in the HTML. Large SVG plots
  (matplotlib's SVG backend) bloat the page. Serve them apart like raster outputs.
- [x] **Huge stream outputs** (`b9f6eb4`). Peek limits consecutive chunks of one notebook
  stream to 1,000 lines or 128 KB and shows a note if it cuts the output.
- [ ] **Huge HTML outputs.** Large HTML outputs, such as tables, still render in full.
- [x] **IPython help lines** (`c4e952a`). Peek highlights `?obj`, `obj?` and `obj??`.
- [ ] **Magic assignments.** `obj.attr = %foo` and `x = y = !z` still need support.
- [ ] **Languages without a grammar.** Wolfram, SAS and Stata stay plain text.
- [x] **Alt text** (`d21410d`). Output images use the bundle's plain text when it is
  available. Peek uses up to 1,024 bytes.

## Speed

- [ ] **First use of a grammar (S–M).** Some grammars cost 30–70 ms the first time they are
  used, even for a one-line file (Scala, SCSS, Less, Emacs Lisp); the base cost is about 10 ms.
  syntect compiles regexes on first use. Ideas: compile the common grammars while WebKit
  starts, or keep the extension process warm.

- [x] **Return to Quick Look on first paint** (`95743ad`). The page posts "shown" after the
  first part's next rendering update; on "parsed" alone the first screen is still blank.
  Fallback 100 ms after "parsed", for a view that gets no rendering updates off screen.
  WebKit start-up (about 60–80 ms) is still the floor.
- [ ] **Finder.** Check first paint and the extension's memory use with a
  128 MB file. The first-paint check uses a WebKit harness. Format precedence checks use
  `qlmanage`.

## Engineering

- [ ] **End-to-end timing harness.** The old one linked PeekKit and went with it.
- [x] **CI** (`237809d`). GitHub Actions runs the Rust tests and builds the macOS
  targets without signing. The tests and build passed locally.
- [x] **Third-party notices.** `scripts/notices.sh` (cargo-about, two-face's syntax list, KaTeX,
  Oniguruma) makes `Acknowledgements.html`; the setup window links to it.
- [ ] **Bundle IDs and signing.** IDs are `com.nilsfischer.peek[.preview|.thumbnail]`. Signing for
  release (Developer ID, notarization) is not set up.

## Done on this branch

| Commit | What |
|---|---|
| `2f82c9d` | Faster rendering: flat highlight spans, parallel cells, WebKit started during the render, KaTeX only with math, `content-visibility` |
| `b47fc66` | bat's syntax set (220 languages), locked-down web view |
| `1f6b195` | IPython magics and shell lines |
| `20132b8` | GIF and WebP; stand-ins for outputs that need JavaScript |
| `7fbf6f4` | Own notebook model: retina image sizes, Markdown attachments |
| `12a08c3` | Output images served apart instead of base64 |
| `4b75402` | Review fixes: bounded attachments and sizes, lenient fields |
| `964f2c9` | TeX found behind any numeric character reference |
| `011d7c6` | Code, Markdown and other text files (`render_file`) |
| `6b908a2` | Code files without a frame |
| `64f5298` | Grammar picks, scope colours, Markdown front matter |
| `c488675` | Sample files expanded |
| `3164ecb` | Large-input highlighting benchmark |
| `e40b082` | Files rendered in parts; colours carried over; no 1 MB cut; long lines plain per line |
| `880167c` | C interface for streams |
| `95743ad` | Parts streamed into the web view; Quick Look returns on first paint |
| `2bb4fd4` | End-to-end timing harness (`scripts/timing`) |
| `45d234c` | First block ends at a top-level line (first wave guesses well) |
| `5bbcef8` | Parts fed from a GCD queue |
