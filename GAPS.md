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
- [ ] **`main` branch.** The repo had no commits before this work, so all of it is on
  `perf/fast-preview`, and `main` does not exist.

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

- [ ] **One entry point in the core (M).** `render_file(name, bytes, options)` picks the renderer
  from the file name (and content where needed): notebook, Markdown, source code, table, plain
  text. The FFI and `PeekRenderer` call it instead of `render_notebook`.
- [ ] **Content types (M).** Each format needs a type in `QLSupportedContentTypes` (Quick Look) and
  in the app's document types. Many have system types (`public.python-script`,
  `public.swift-source`, `public.json`, `net.daringfireball.markdown`); the others need imported
  type declarations in `project.yml`.
- [ ] **Precedence over the system previews (S, verify).** macOS has its own plain-text previews
  for `public.json`, `public.plain-text` and source code. Check that Peek's extension wins.
- [ ] **Files without an extension.** `Makefile`, `Dockerfile`, `LICENSE` and dotfiles get no
  useful type from macOS. Find out what Quick Look offers here; maybe only the app can open them.
- [ ] **Text decoding (S).** UTF-8 with or without a byte order mark, UTF-16, and a fallback
  (Latin-1) instead of an error. Detect binary files and say so.
- [ ] **Size limits (S).** Highlight up to a limit (for example a few MB or 100,000 lines); show
  the rest as plain text or cut it with a note, so a huge log or minified file stays fast.

### Formats

- [ ] **Source code (M).** All languages in the syntax set: Python, R, Julia, JavaScript and
  TypeScript, Swift, Kotlin, Java, C, C++ and Objective-C, C#, Go, Rust, Ruby, PHP, shell, SQL,
  Lua, Haskell, Scala, Dart, Zig and more. Line numbers, the same light and dark colors as
  notebooks.
- [ ] **Markdown (M).** `.md` and `.markdown`, with GitHub-flavoured tables and task lists, math,
  highlighted code blocks, front matter shown as a block, relative images (app only, as for
  notebooks). The README promised this as the second format.
- [ ] **Config and data text (S).** JSON (with pretty-printing for one-line files), YAML, TOML,
  INI, `.env`, XML, `.plist` (text form).
- [ ] **Tables (M).** CSV and TSV as a table, with a row limit for large files.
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
