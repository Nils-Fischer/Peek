# Developing Peek

This document covers the repository layout, local builds, tests, and the notarized release pipeline. For installation and feature overview, see [README.md](README.md).

## Repository layout

Peek is written in [Blood](https://github.com/anomalyco/blood) 0.0.22.

| Path | What |
|---|---|
| `blood/*.blood` | The renderer: files to a streaming HTML document, and to coloured lines for thumbnails. `cli.blood` prints pages. |
| `blood/mac/` | The setup window and its guide in AppKit (`app.blood`), the two sandboxed Quick Look extensions (`preview.blood`, `thumbnail.blood`), their property lists, and the web assets (KaTeX 0.16.22, `peek.js`). |
| `blood/app/` | The property list and icon of the app. |
| `blood/tests/` | Tests on whole files, with the samples. |
| `blood/grammars.pack`, `blood/grammars.html` | The grammars of syntect and bat, and their licences. |
| `blood/tools/grammars.blood`, with `patterns`, `first` and `tidy` | Makes these two files. |
| `blood/tools/shot.blood` | Writes a page or a thumbnail as a PNG file. |
| `blood/tools/symbols.blood` | Lists the used system symbols in `package.blood`. |
| `blood/build-app.sh` | Builds the signed `Peek.app` for Apple silicon and Intel. |
| `blood/notices.sh` | Generates `blood/mac/Acknowledgements.html`. |
| `scripts/make_sample.py` | Builds and executes the test notebook (`blood/tests/fixtures/sample.ipynb`). |
| `scripts/install-blood.sh` | Installs the pinned Blood compiler in CI. |
| `scripts/install.sh` | One-line installer (Homebrew cask or verified direct GitHub Release download). |
| `scripts/release.sh` | Builds, notarizes, staples, and zips a Developer ID release. |
| `packaging/peek.rb` | Homebrew cask template for [Nils-Fischer/homebrew-tap](https://github.com/Nils-Fischer/homebrew-tap). |

## Build and test

Requires a Mac with Apple silicon, **Xcode 27 or later**, and Blood 0.0.22 ([install](https://blood-lang.org)).

```sh
cd blood
blood test tests/page_tests.blood --release     # needs this folder as the working directory
./build-app.sh                                  # build/Peek.app
blood build peek.cli.main --release -o build/peek
build/peek grammars.pack FILE > page.html       # the page that Quick Look shows
blood run tools/symbols.blood                   # after a change to an extern service
blood run peek.grammars.main                    # downloads the grammars and packs them again
uv run ../scripts/make_sample.py                # regenerate the fixture (needs a Jupyter kernel)
```

> [!IMPORTANT]
> Do not open the built app while another Peek is installed. When two copies of Peek are registered with Launch Services, Quick Look uses neither. The setup window detects and warns about extra copies.

The app does not need to stay open or launch at login: macOS starts the extensions on demand. The setup window checks whether both extensions are enabled; if either is off, it opens the Quick Look sheet in System Settings (**General › Login Items & Extensions**) and displays a guide at the bottom of that window. The setup app itself is not sandboxed so that `pluginkit` can read extension state; both Quick Look extensions remain App Sandboxed.

### Content types & precedence

Quick Look dispatches a file to Peek only for types listed **explicitly** in `QLSupportedContentTypes` in `blood/mac/PeekPreview.plist` and `PeekThumbnail.plist`; if an extension only declares a parent type such as `public.source-code`, the system preview wins. Extensions that macOS does not define natively are declared as imported UTTypes in `blood/app/Peek.plist` (`com.nilsfischer.peek.source-code`, `com.nilsfischer.peek.markdown`, and `org.jupyter.ipynb`). `public.plain-text`, CSV, and HTML always stay with macOS.

### Known limits

- Property lists show real numbers in their shortest form (`0.1`).
- About 0.1 % of grammar pattern matches differ from Oniguruma's. No sample shows a difference.
- Blood 0.0.22 calls the old `stat` on Intel. `build-app.sh` corrects it.

## Release pipeline

Peek ships as a notarized Developer ID Universal Binary through [Nils-Fischer/homebrew-tap](https://github.com/Nils-Fischer/homebrew-tap).

To publish a release:
1. Bump `CFBundleShortVersionString` in `blood/app/Peek.plist` and commit.
2. Push tag `v<version>`.

`.github/workflows/release.yml` runs `scripts/release.sh` (build, sign, notarize, staple, zip), creates the GitHub release with `Peek-<version>.zip` and its `.sha256`, and updates `Casks/peek.rb` in the tap (using `packaging/peek.rb` as template). The build number is `github.run_number`.

Workflow secrets:
- `DEVELOPER_ID_P12` (base64), `DEVELOPER_ID_P12_PASSWORD`
- `ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_KEY_P8` (App Store Connect API key for `notarytool`)
- `TAP_TOKEN` (fine-grained token with Contents read/write on the tap repo)

Local Developer ID builds (with your Developer ID identity in the login keychain):

```sh
SKIP_NOTARIZE=1 ./scripts/release.sh            # sign and verify only
ASC_KEY_PATH=… ASC_KEY_ID=… ASC_ISSUER_ID=… ./scripts/release.sh v0.2.0
```

Outside CI, `scripts/release.sh` automatically unregisters temporary copies built under `build/release` so Launch Services stays clean.
