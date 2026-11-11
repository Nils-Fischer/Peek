# Remaining gaps

Known gaps after the speed, image and highlighting work on `perf/fast-preview`.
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
- [ ] **Markdown previews (M).** The README promises "Jupyter notebooks first, then Markdown".
  `.md` files are not handled yet; most of the Markdown pipeline exists.
- [ ] **nbformat 3 (S).** Old notebooks with `worksheets` fail to parse.
- [ ] **Links to other notebooks (S).** Links such as `other.ipynb` are cancelled. The app could
  open them in a new window.
- [ ] **Web links on iOS (S).** Clicked web links do nothing on iOS (Quick Look and the app);
  only macOS opens them.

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
