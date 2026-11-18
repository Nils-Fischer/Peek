# Remaining gaps

Known gaps after the speed, image and highlighting work on `perf/fast-preview`, and the plan
for formats beyond notebooks.
Tick an item when it is done; add the commit.

Effort: **S** = hours, **M** = a day or two, **L** = more.

## Not yet verified

- [ ] **"Allow Access…" in the real sandboxed app.** The folder picker, the security-scoped
  bookmark, and reopening a notebook later are untested. Only the headless harness has run.
  Needs a person.
- [ ] **iOS.** Both iOS targets build, but nothing has run: not Quick Look in the Files app, not
  the app.
- [ ] **Re-review of the last fixes.** Fable reviewed the last four feature commits (`1f6b195` to
  `12a08c3`). The fixes after that review (`4b75402`, `964f2c9`) are not re-reviewed.
- [x] **`main` branch.** Created at the tip of `perf/fast-preview` (`3164ecb`).

## Product

- [ ] **Quick Look thumbnails (M).** Finder shows a generic icon for `.ipynb`. A thumbnail
  extension can reuse the renderer.
- [ ] **nbformat 3 (S).** Old notebooks with `worksheets` fail to parse.
- [ ] **Links to other notebooks (S).** Links such as `other.ipynb` are cancelled. The app could
  open them in a new window.
- [x] **Web links in iOS Quick Look.** Not possible with a supported public API.
  [Apple lists Today and iMessage for URL opening](https://developer.apple.com/documentation/foundation/nsextensioncontext/open(_:completionhandler:)).
  [The Quick Look preview extension API](https://developer.apple.com/documentation/quicklook)
  has no URL opener.
- [ ] **Web links in the iOS app.** Deferred to The app.

## More formats

Goal: Peek previews much more than notebooks: all major code files, Markdown and related text
formats. The renderer already has most parts (syntect with about 220 languages, the Markdown
pipeline, KaTeX, the web view). What is missing is a way in for each format.

### Foundation

- [x] **One entry point in the core.** `render_file(name, bytes, options)` picks notebook,
  Markdown (also `.Rmd`, `.qmd`, `.mdx`) or text from the file name; text gets its grammar from
  the extension, the whole name (`Makefile`) or the first line (`#!`). FFI: `peek_render_file`.
- [x] **Content types.** About 40 types in `QLSupportedContentTypes`, plus imported types
  `app.peek.source-code` (70 extensions) and `app.peek.markdown` for extensions that macOS has
  no type for. The app opens `public.text`. List every new type **exactly**: a parent type such
  as `public.source-code` loses to the system (see below). Traps: `.R` is
  `com.apple.rez-source`, `.ts` is `public.mpeg-2-transport-stream`.
- [x] **Precedence over the system previews (checked 2026-11-12, macOS 27.2, `qlmanage -p`).**
  - Peek wins for each type it lists exactly: JSON, YAML, TOML, XML, logs, diffs, C, JS, TSX,
    Python, Swift, shell, Makefile, and imported types (`.rs`, `.go`).
  - The system wins for types Peek covers only through a parent type (`public.source-code`).
  - The system always wins for `public.plain-text` (`.txt`, `LICENSE`), CSV and HTML, even when
    listed exactly. CSV tables in Quick Look are not possible; the app can still show them.
  - Markdown: another installed extension (Obsidian here) won over Peek. Between third-party
    extensions the user picks in System Settings. Not tested further.
  - Not yet checked in Finder (space bar), only with `qlmanage`.
- [x] **Files without an extension (Quick Look).** Listing `public.data` sends untyped files
  (`Dockerfile`, `.gitignore`, `.env`, `.zshrc`) to Peek; PDFs, images, fonts, archives and
  other typed files stay with the system. For a binary file Peek returns an error, and Quick
  Look shows its own file card. `Makefile` is `public.make-source`. `LICENSE` and `README` are
  `public.plain-text`, which the system keeps.
- [ ] **Files without an extension (app).** The app opens only `public.text`, so it cannot open
  `Dockerfile` or `.gitignore`.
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
- [ ] **Grammar from a huge first line (S).** With no grammar for the extension, the first
  line is matched against every grammar's first-line pattern: 240 ms for a 4 MB first line.
  Match only its first few KB.
- [x] **Incremental rendering** (`e40b082`, `880167c`, `95743ad`). The first part (120 lines)
  renders at once; Quick Look shows it as soon as it is painted; the rest is highlighted in
  waves and streams into the same page request through the `peek://` scheme handler. Colours
  are the same as one serial pass (parse state carried over; guesses checked). Notebooks stream
  cells in waves. The app uses the same path. Measured with `scripts/timing` (`2bb4fd4`).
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
- [ ] **Empty files.** Not in the set yet.

### Formats

- [x] **Source code.** All languages in the syntax set, same colors as notebooks.
- [ ] **Line numbers (S).** Code files have none yet.
- [ ] **`.ts` files.** macOS types `.ts` as an MPEG-2 video stream, so TypeScript files do not
  reach Peek (`.tsx` does).
- [x] **Markdown.** GitHub-flavoured tables and task lists, math, highlighted code blocks,
  relative images in the app. Another Markdown extension may win in Quick Look (see above).
- [x] **Markdown front matter.** YAML (`---`) and TOML (`+++`) front matter shows as a
  highlighted block (`64f5298`). MDX `import`/`export` lines still show as paragraphs.
- [x] **Config and data text.** JSON, YAML, TOML, INI, `.env`, XML as highlighted text.
- [ ] **One-line JSON (S).** Pretty-print minified JSON. Lines over 20,000 bytes are plain text
  (wrapped), so minified JSON has no colors. Needs key order kept (`serde_json`
  `preserve_order`).
- [x] **Wrong grammars** (`64f5298`): `.s`/`.S` (was R), `.sass` (was Haml), `.fish` (was bash),
  `.h` (was Objective-C, now C++), `httpd.conf` (was nginx), `.ksh`, `.Containerfile`.
- [ ] **Approximate grammars.** `.vb`, `.csh`, `.astro`, `.json5` and `haproxy.cfg` use a near
  grammar (VBScript, bash, HTML, JSON, INI); neither syntax set has a real one. JSON5 shows
  unquoted keys and single quotes as errors; HAProxy lines show as strings. A real grammar could
  be added as a `.sublime-syntax` file.
- [ ] **Grammar faults in samples.** From the sample review: an unclosed quote or bracket spoils
  the rest of `build.bat`, `ess-julia.el` and `common.scm`; `.el` and `.scm` use Common Lisp;
  Swift, PowerShell, Haskell and OCaml miss some function, variable and type classes.
- [ ] **`.plist` (S).** Not claimed: binary plists would only show the file card.
- [ ] **Tables (M).** CSV and TSV as a table, with a row limit for large files. App only for CSV:
  Quick Look keeps CSV for its own table (TSV not checked).
- [ ] **Notebook-like formats (M).** R Markdown (`.Rmd`), Quarto (`.qmd`), MyST Markdown, and
  Jupytext percent scripts (`# %%` cells) rendered like notebooks.
- [ ] **Other documents (S each).** LaTeX source (`.tex`), reStructuredText, diffs and patches
  (with added and removed lines colored), logs (with ANSI colors).
- [ ] **Thumbnails per format.** Ties in with the thumbnail item above: the first lines of a code
  or Markdown file as its Finder icon.

## Rendering

- [ ] **Raw HTML web images in Quick Look.** `<img src="https://…">` shows a broken-image icon.
  Only Markdown images get the alt-text placeholder.
- [ ] **JPEG size.** JPEGs without size metadata have no size up front, so the layout can jump.
  Only PNG headers are read.
- [ ] **Inline SVG and Markdown `data:` images.** They stay base64 in the HTML. Large SVG plots
  (matplotlib's SVG backend) bloat the page. Serve them apart like raster outputs.
- [ ] **Huge outputs.** A 50 MB log or a giant HTML table renders in full. Jupyter truncates
  these.
- [ ] **Magic forms.** Not detected: `obj.attr = %foo`, `x = y = !z`, and `?obj` help lines.
- [ ] **Languages without a grammar.** Wolfram, SAS and Stata stay plain text.
- [ ] **Alt text.** Output images have empty alt text (accessibility).

## Speed

- [ ] **First use of a grammar (S–M).** Some grammars cost 30–70 ms the first time they are
  used, even for a one-line file (Scala, SCSS, Less, Emacs Lisp); the base cost is about 10 ms.
  syntect compiles regexes on first use. Ideas: compile the common grammars while WebKit
  starts, or keep the extension process warm.

- [x] **Return to Quick Look on first paint** (`95743ad`). The page posts "shown" after the
  first part's next rendering update; on "parsed" alone the first screen is still blank.
  Fallback 100 ms after "parsed", for a view that gets no rendering updates off screen.
  WebKit start-up (about 60–80 ms) is still the floor.
- [ ] **Not verified in real Quick Look.** The harness runs the same code in a window; Finder's
  space bar and iOS Files need a person. In particular: whether rAF fires before Quick Look
  shows the view (else the 100 ms fallback applies), and the extension's memory limit with a
  128 MB file.

## Engineering

- [ ] **Harnesses into the repo.** The Swift harnesses (image modes, attack fixtures, image
  benchmark) live in a scratch folder. As integration tests they would guard the security fixes
  against regressions.
- [ ] **CI.** None yet.
- [ ] **Bundle IDs and signing.** Still placeholders (see README).

## Done on this branch

| Commit | What |
|---|---|
| `2f82c9d` | Faster rendering: flat highlight spans, parallel cells, WebKit started during the render, KaTeX only with math, `content-visibility` |
| `b47fc66` | bat's syntax set (220 languages), images in the app, locked-down web view |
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
