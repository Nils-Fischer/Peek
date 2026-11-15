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
- [ ] **Web links on iOS (S).** Clicked web links do nothing on iOS (Quick Look and the app);
  only macOS opens them.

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
- [x] **Size limits.** Text files are cut at 1 MB with a note. Highlighting takes about
  120–250 ms per MB. A 1 MB file on one line (minified) is still one long line.
- [ ] **Incremental rendering (M–L), so no file is cut.** Show the first screen at once, then
  stream the rest: highlight in chunks (the chunk splitter exists), send each chunk to the web
  view as it is done (for example through the `peek://` scheme or `evaluateJavaScript`), and
  append it. Plain text first, colors after, is one option. Then remove the 1 MB cut. Also
  for notebooks: cells in order as they finish.

## Test set

- [x] **Sample files in the repo.** 123 files in `core/nbhtml/tests/samples` (bat, Linguist,
  hand-written; see its README). `tests/samples.rs` renders each and checks for highlighting,
  and that every extension in `project.yml` has a sample. Edge cases are generated in
  `tests/files.rs`. Found and fixed: no grammar for `.geojson`, `.jsonc`, `.json5` (now JSON),
  `.csh` (now bash), `.astro` (now HTML), `.vb` (now ASP's VBScript); minified files took 4 s
  per MB (lines over 20,000 bytes are now plain text).
- [x] **Large-file benchmark** (`3164ecb`). `examples/bench.rs` makes inputs of any size from the
  samples in memory, in four shapes. First result (1 MB of C++): `plain` 228 ms, `dense` (no
  blank lines) 904 ms, `nested` (inside one open block) 1,201 ms. Chunks that do not end at
  top level are highlighted again in series; incremental rendering must solve this.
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
  now, so minified JSON has no colors. Needs key order kept (`serde_json` `preserve_order`).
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

- [ ] **WebKit start-up is the floor (about 60–80 ms).** Untested idea: return to Quick Look on
  first paint instead of `didFinish`. Streaming the document only helps if that works.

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
