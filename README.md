# Nufolio - EPUB Metadata & Cover Editor

<p align="center">
  <img src="assets/banner.png" alt="Nufolio - EPUB Metadata & Cover Editor banner" width="100%">
</p>

<p align="center">
  <a href="https://github.com/RustedNewfie/Nufolio/releases/latest"><b>Download</b></a> · <a href="#installation-pre-built-downloads">Installation</a> · <a href="#features">Features</a> · <a href="#documentation">Documentation</a> · <a href="#requirements-and-building-on-macos-windows--linux">Build</a>
</p>

<p align="center">
  <a href="https://github.com/RustedNewfie/Nufolio/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/RustedNewfie/Nufolio/ci.yml?style=flat-square&label=CI&color=black" alt="CI"></a> <a href="https://github.com/RustedNewfie/Nufolio/releases/latest"><img src="https://img.shields.io/github/v/release/RustedNewfie/Nufolio?style=flat-square&label=release&color=black" alt="Latest release"></a> <a href="https://github.com/RustedNewfie/Nufolio/releases"><img src="https://img.shields.io/github/downloads/RustedNewfie/Nufolio/total?style=flat-square&label=downloads&color=grey" alt="Downloads"></a> <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-black?style=flat-square" alt="License: MIT"></a> <img src="https://img.shields.io/badge/Rust-1.96%2B-black?style=flat-square" alt="Rust"> <img src="https://img.shields.io/badge/macOS%20%7C%20Windows%20%7C%20Linux-grey?style=flat-square" alt="macOS, Windows, Linux"> <img src="https://img.shields.io/badge/i18n-44_languages-black?style=flat-square" alt="44 languages">
</p>

A native **macOS, Windows 11/10 & Linux** desktop GUI written in Rust (`eframe`/`egui`), designed as a companion to [Nuflow](https://github.com/RustedNewfie/Nuflow). Open a single `.epub` file per window (via button, drag-and-drop, or the OS **Open With** / file-association entry — Finder/Explorer/file manager, including cold launch on macOS; selecting several EPUBs opens each in its own Nufolio instance/window), inspect and edit **EPUB 2 and EPUB 3** metadata with [Sigil](https://github.com/Sigil-Ebook/Sigil)-compatible semantics, preview and swap cover images across every image file inside the archive, add or remove embedded images, and save back to the original file (or **Save As**) with **lazy streaming entries** (media stored, text at DEFLATE level 9).

> **v0.4.0 in development (latest published release: v0.3.0, 2027-01-02):** Release matching Nuflow's authentic monochrome E-Ink design system (**Paper (Light)** and **Inverted (Dark)**), **Bitter Pro** + **DejaVuSans** typography, **Lucide** monochrome icons, custom 512×512 Newfoundland dog icon (magnifying glass over a book label), standalone Rust integration & corpus tests, 3 macOS DMGs (`universal`, `apple-silicon`, `intel`), Linux `.AppImage` (`x86_64`, `aarch64`), Windows x64 Inno Setup `.exe` + portable `.zip`, and interactive web preview. See [USER_GUIDE.md](USER_GUIDE.md) for usage instructions and [CHANGELOG.md](CHANGELOG.md) for release notes.

## Features

- **E-Ink Reader GUI & Dual Themes (from Nuflow):**
  - **Paper (Light)** *(default)*: `#FFFFFF` canvas, `#000000` ink, zero corner rounding, 1px hairline borders, inverted solid CTAs.
  - **Inverted (Dark)**: `#000000` canvas, `#FFFFFF` ink, zero corner rounding, 1px hairline borders, inverted solid CTAs.
  - Persisted in `settings.cfg` alongside Sigil save preferences.
- **Sigil-Style EPUB 2 & 3 Metadata Editor:**
  - Adaptive handling of Dublin Core elements (`dc:title`, `dc:creator`, `dc:contributor`, `dc:language`, `dc:identifier`, `dc:publisher`, `dc:date`, `dc:subject`, `dc:description`, `dc:rights`), EPUB 3 refinements (`refines`, `property`, `scheme`), mandatory `dcterms:modified` UTC timestamps, EPUB 3 collections/series, EPUB 2 `calibre:series` / `opf:*` attributes, ordered **Metadata tags** table (Sigil-style human-readable labels such as Title/Creator/File As/Role with the raw tag on hover, `dc:identifier` kept raw, language and MARC role codes annotated e.g. `pl` → Polish, `aut` → Author, without changing the stored code) with Sigil-style **Add Metadata** / **Add Property** pickers (28 elements, 8 properties, descriptions in all 44 languages; click toggles multi-select `[x]`, OK adds every checked item in one undo step) and editable attribute sub-rows, and live **OPF XML** preview.
- **Cover Preview & Image Manager:**
  - Prominent cover preview in the main window.
  - Opening a book and scanning its image inventory run on background workers with a cancelable progress dialog, image dimensions come from a bounded header prefix (never a whole image), and thumbnails/previews decompress off the UI thread, so large books do not freeze the window; workspace colors use shared theme tokens for Paper/Inverted consistency.
  - Choose the active cover from any image inside the EPUB (manifest-tracked or orphan).
  - Add new PNG, JPEG, WebP, GIF, SVG, SVGZ, or AVIF images with automatic collision-free manifest IDs and paths.
  - Remove any image from the EPUB with XHTML reference counting and automatic cover pointer cleanup.
  - Writes EPUB 3 `properties="cover-image"` and optional EPUB 2 `<meta name="cover">` fallback for Sigil parity.
- **Maximum Spec-Compliant ZIP Compression:**
  - `mimetype` is always written **first and uncompressed (`Stored`)** (`application/epub+zip`).
  - Pre-compressed media (JPEG/PNG/WebP/GIF/AVIF/audio/video/fonts) is `Stored`; all other entries are compressed at **DEFLATE level 9** (NO-04).
  - Atomic save via sibling temp file protects the original `.epub` from partial writes.
- **44-Language UI & Flag Picker (from Nuflow):**
  - Supports all 44 Nuflow languages with automatic OS/browser locale detection, native-script dropdown with painted vector flags, live macOS menu refresh, and `settings.cfg` persistence.
- **Custom Newfoundland Dog Icon & Native Integration:**
  - 512×512 monochrome line-art icon depicting a fluffy Newfoundland dog inspecting a book label with a magnifying glass (`assets/icon.png`), macOS `.icns`, and 7-resolution Windows `assets/icon.ico` embedded via `build.rs`.
  - Native macOS menu bar via `muda` (app menu: `About`, `Settings…`, `Services`, `Hide`/`Hide Others`/`Show All`, `Quit`; `File`: `Open…`, `Save`, `Save As…`; `Edit`: `Undo`). macOS/Windows/Linux file association for `.epub` (Open With; the Windows installer registration is an optional task, on by default, and does not change the existing default handler).
  - Nuflow-style About dialog (520pt wide, so the full app name fits on one line) with `RustedNewfie.github.io`, `RustedNewfie@iCloud.com`, companion-app links (**Nuflow** · **Nuframe**), a GitHub star request (financial support is never expected — a star helps more people discover Nufolio; the **★ Star Nufolio on GitHub** button opens the repository), and `Made with ♥ by RustedNewfie`.

## Metadata and cover handling

The editor works directly on the book's OPF package document with Sigil-compatible semantics:

1. Dublin Core elements (`dc:title`, `dc:creator`, `dc:contributor`, `dc:language`, `dc:identifier`, `dc:publisher`, `dc:date`, `dc:subject`, `dc:description`, `dc:rights`) are edited in the **Metadata tags** table, while unknown publisher/Calibre metadata entries are preserved.
2. EPUB 3 refinements (`refines`, `property`, `scheme`), collections/series, and the mandatory `dcterms:modified` UTC timestamp are maintained on save; EPUB 2 `calibre:series` / `opf:*` attributes are handled adaptively.
3. The ordered **Metadata tags** table (human-readable Sigil-style labels, raw tag on hover, indented attribute sub-rows) and live **OPF XML** preview show exactly what will be written back to the archive.
4. The active cover can be any image inside the EPUB (manifest-tracked or orphan); switching writes EPUB 3 `properties="cover-image"` plus the optional EPUB 2 `<meta name="cover">` fallback for Sigil parity.
5. Adding images assigns collision-free manifest IDs and paths; removing an image counts XHTML references and cleans up cover pointers automatically.
6. Saving rewrites the archive with `mimetype` first and uncompressed (`Stored`), pre-compressed media `Stored`, other entries at **DEFLATE level 9**, via an atomic sibling temp file.

## Installation (pre-built downloads)

Download the latest published release (**v0.3.0**) from [GitHub Releases](https://github.com/RustedNewfie/Nufolio/releases/latest) — 15 files per release (7 binaries, per-file `*.sha256` checksums, and `SHA256SUMS.txt`) — and verify downloads against the per-file `*.sha256` or `SHA256SUMS.txt`. See [USER_GUIDE.md](USER_GUIDE.md) for full step-by-step instructions.

- **macOS (recommended — Homebrew):** `brew install --cask rustednewfie/tap/nufolio` — this installs **Nufolio.app** into **Applications** with no Gatekeeper prompt on first launch. Disclosure: the app is ad-hoc signed and not notarized; the cask strips the `com.apple.quarantine` attribute after installation, which is why macOS does not block the first launch. Only install this way if you trust this tap and the release artifacts it downloads.
- **macOS (alternative — `.dmg`):** open the `.dmg` (`universal`, `apple-silicon`, or `intel`) and drag **Nufolio.app** into **Applications**. The app is ad-hoc signed, so Gatekeeper may block the first launch: on macOS 15+ use **System Settings → Privacy & Security → Open Anyway** (the old right-click → **Open** shortcut no longer bypasses Gatekeeper), or run `xattr -dr com.apple.quarantine /Applications/Nufolio.app` in Terminal.
- **Windows 11/10 (x64):** run the Inno Setup `.exe` installer (unsigned — SmartScreen: **More info** → **Run anyway**) or extract the portable `.zip`.
- **Linux (`x86_64`/`aarch64`):** `chmod +x` the `.AppImage` and launch it.

## Requirements and building on macOS, Windows & Linux

### macOS
- **macOS** 11.0+ (Apple Silicon or Intel)
- **Xcode Command Line Tools:** `xcode-select --install`
- **Rust toolchain:** [https://rustup.rs](https://rustup.rs) (1.96+, per `rust-version` in `Cargo.toml`; dependencies pinned in the committed `Cargo.lock`)
- **Bundled font & E-Ink icon assets:** `assets/BitterPro-Bold.ttf`, `assets/BitterPro-Regular.ttf`, `assets/DejaVuSans.ttf` (`assets/FONT-LICENSE.txt`), monochrome Lucide PNG icons in `assets/icons/` (`assets/LUCIDE-LICENSE.txt`), `assets/icon.png` (macOS), and `assets/icon.ico` (Windows) are embedded at compile time.

```sh
git clone https://github.com/RustedNewfie/Nufolio.git
cd Nufolio
cargo run --release
```

To build three ad-hoc signed macOS `.dmg` disk images in `dist/`:
- `dist/Nufolio-0.4.0-universal.dmg` (`arm64` + `x86_64`)
- `dist/Nufolio-0.4.0-apple-silicon.dmg` (`arm64`)
- `dist/Nufolio-0.4.0-intel.dmg` (`x86_64`)

```sh
bash scripts/build-universal.sh
```

The script prints concise progress (architectures, ad-hoc signing, DMG paths, sizes and SHA-256) plus cargo's per-crate `Compiling` lines for each architecture, and suppresses other tool chatter, including `hdiutil` deprecation warnings; run `VERBOSE=1 bash scripts/build-universal.sh` to see all tool output exactly as emitted.

### Windows 11 / 10 (x64)
- **Windows 11 or 10 (x64)** with **Visual Studio Build Tools** ("Desktop development with C++", provides `rc.exe` for `build.rs`)
- **Rust toolchain:** [https://rustup.rs](https://rustup.rs) (1.96+, `x86_64-pc-windows-msvc`)
- **Inno Setup 6:** `choco install innosetup` (or from [jrsoftware.org](https://jrsoftware.org/isinfo.php))

```powershell
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/build-windows.ps1
```

This builds the Windows x64 portable archive `dist\Nufolio-0.4.0-windows-x64-portable.zip` and runs Inno Setup against `installer/windows/nufolio.iss` to produce `dist\Nufolio-0.4.0-windows-x64-setup.exe`.

### Linux (`x86_64` & `aarch64` AppImage)
- **Ubuntu 22.04+ / Debian 12+ / Fedora / Arch / Raspberry Pi OS (64-bit)** with X11 or Wayland + OpenGL/EGL
- **System development libraries (for building from source):** `libgtk-3-dev`, `libxkbcommon-dev`, `pkg-config`, `desktop-file-utils`, `file` (and `curl` for `appimagetool`)
- **Rust toolchain:** [https://rustup.rs](https://rustup.rs) (1.96+, `--locked` build against `Cargo.lock`)

```sh
sudo apt-get update && sudo apt-get install -y libgtk-3-dev libxkbcommon-dev pkg-config desktop-file-utils file
bash scripts/build-appimage.sh
```

This builds the Linux `.AppImage` for the host architecture (`x86_64` or `aarch64`): `dist/Nufolio-0.4.0-linux-x86_64.AppImage` or `dist/Nufolio-0.4.0-linux-aarch64.AppImage`, using the Freedesktop entry `installer/linux/io.github.rustednewfie.nufolio-epub-editor.desktop` and AppStream metadata `installer/linux/io.github.rustednewfie.nufolio-epub-editor.metainfo.xml`.

Release artifacts:
- `dist/Nufolio-0.4.0-universal.dmg` (macOS `arm64` + `x86_64`)
- `dist/Nufolio-0.4.0-apple-silicon.dmg` (macOS `arm64`)
- `dist/Nufolio-0.4.0-intel.dmg` (macOS `x86_64`)
- `dist/Nufolio-0.4.0-linux-x86_64.AppImage` (Linux `x86_64`)
- `dist/Nufolio-0.4.0-linux-aarch64.AppImage` (Linux `aarch64`)
- `dist/Nufolio-0.4.0-windows-x64-setup.exe` (Windows 11/10 x64 Installer)
- `dist/Nufolio-0.4.0-windows-x64-portable.zip` (Windows 11/10 x64 Portable)

## Unit and regression tests

The codebase includes **167 standalone integration tests** across 14 functional files in `tests/`, plus **9 unit tests** (8 in `src/app/mod.rs`, 1 in `src/types.rs`) (176 Rust tests in total, incl. 1 ignored benchmark smoke):

- `tests/metadata_tests.rs` (25 tests): EPUB 2/3 OPF parsing and round-trip fidelity (unknown `meta`/`link`/custom sections, manifest attrs, comments/PI/DocType, untrimmed values, empty sections, CDATA, prefixed `<opf:spine>`, nested metadata XML and flatten warnings), `purge_and_reindex_manifest_extra_attrs` duplicate-ID shifting, `unique_identifier_id` / `extra_sections_raw` / `touch_modified_now`, cover switching with EPUB 2 fallback, XML escaping and attribute-error propagation, deep-nesting/malformed-XML/QName/control-char rejection, BOM-less UTF-16 and unsupported-encoding decoding, unknown-entity reporting, and std-only UTC ISO-8601 formatting.
- `tests/cover_tests.rs` (21 tests): manifest/orphan image detection with single-pass XHTML/CSS reference extraction and bounded header-prefix inventory, collision-free manifest path/ID generation, case-insensitive reference matching with boundaries, CSS `url()`/`@import`/`srcset`/`<style>` scanner edge cases, SVG/SVGZ/gzip header validation (optional fields, truncation, DTD/notation rejection), unreadable referencing document warnings, tighter preview/thumbnail decode limits, and shared cross-language parity vectors (`tests/fixtures/parity_vectors.tsv`).
- `tests/epub_zip_tests.rs` (19 tests): `mimetype` written first and `Stored` with DEFLATE for other entries, precompressed extensions (`svgz`, `flac`, `webm`, `jxl`, `heic`), save-in-place and Save As round-trips, rootfile listing/selection by media type and UTF-16/version handling, `add_meta_entry` dirty/undo behavior, corrupt ZIP / missing or truncated `container.xml` / path-traversal / duplicate / Unicode case-collision / oversized-entry / max-entry-count rejection, validated public insertion caps, and encapsulated spine/guide accessors.
- `tests/types_tests.rs` (16 tests): Sigil Add Metadata/Add Property picker mapping, Metadata tags human-readable labels/hints/raw tooltips, POSIX and Windows ZIP path-traversal guards, relative OPF `href` resolution and single-resolver equivalence, atomic `settings.cfg` round-trip/failure/symlink handling, unknown-key preservation and bounded reads, invalid-bool/comment defaults, byte formatting, MIME resolution, manifest property toggling, `parse_opf_version` / `AppTheme::is_dark` boundaries, and overflow-clamped `SaveReport::delta_bytes`.
- `tests/app_tests.rs` (7 tests): Paper/Inverted E-Ink themes using pure monochrome canvas with zero rounding, About heart color matching Nuflow crimson (including dark-mode adaptation), log colors adapting to light/dark themes, bundled app icon PNG validity, `remove_image_warnings` cover/XHTML-ref warning reporting, and keyboard shortcut dispatch.
- `tests/i18n_tests.rs` (12 tests): all 44 Nuflow languages exposed with unique codes, exhaustive `Translations` field/placeholder parity across 44 languages, single-pass `fill`, localized UI labels/errors/warnings across all `EpubErrorKind` variants, locale tag/alias parsing, macOS `AppleLanguages` plist output parsing, and generated macOS `Info.plist` `CFBundleDevelopmentRegion` + all 44 `CFBundleLocalizations` codes.
- `tests/image_management_tests.rs` (6 tests): imported-image validation (corrupt, mislabelled, oversized, valid PNG/SVG/AVIF, SVG entities, path import caps), complete image removal with duplicate/attribute cleanup and reference warnings, orphan promotion to cover, and unreadable referencing document handling during dangling scans.
- `tests/save_and_undo_tests.rs` (11 tests, incl. 1 ignored benchmark): lazy index-only open with on-demand reads, streaming save storing media and deflating text, external-change/symlink/permission-safe saves, cancel leaving originals intact and cleaning up created parent directories, O(1) shared undo snapshots surviving saves and removals, 500-chapter large-archive inventory/dangling-reference checks, and an ignored 2,000-chapter open/inventory benchmark smoke.
- `tests/drm_protection_tests.rs` (6 tests): `META-INF/encryption.xml` and `rights.xml` detection with save/edit blocks, `is_entry_protected` matching for encrypted and obfuscated paths, font obfuscation allowing saves until `dc:identifier` changes, and unprotected books remaining unaffected.
- `tests/property_tests.rs` (5 `proptest` properties): href resolver never escapes archive root, percent-decoding safety, ASCII and Unicode metadata round-trips, and parser/sniffer panic-freedom.
- `tests/review_rv_tests.rs` (20 tests): review regression coverage (image rejection, localized strings, reference extraction).
- `tests/validation_tests.rs` (7 tests): dangling package `unique-identifier` reporting and one-click fix, duplicate metadata/manifest IDs, dangling spine `idref`, empty fields, remote-resource property checks, unsafe URI schemes, and validation with undo.
- `tests/open_instances_tests.rs` (8 tests): multi-file Open/Open With planning with instance cap and localized dropped-files message, spawned-instance non-respawn, de-duplication, `is_epub_path` case-insensitivity/extension checks, argv EPUB filtering incl. `--` and hyphen-prefixed `.epub` files with canonical-path de-duplication, and macOS `.app` bundle detection.
- `tests/corpus_tests.rs` (4 tests): synthetic EPUB corpus round-trip with OCF and metadata invariants, adversarial corpus rejecting malformed and traversal archives cleanly, external real-world EPUB corpus round-tripping non-destructively, and the 8 bundled public-domain/CC0 fixtures in `tests/corpus/` (subset of Nuflow's corpus, see `tests/corpus/CORPUS.md`) opened, retitled, saved, and reopened. CI also runs a pinned EPUBCheck 5.4.0 job across all exported round-tripped bundled corpus EPUBs (`target/epubcheck-saved/*.epub`).

The web preview adds **65 tests** run with `npm test` in the Preview App (Web) CI job: **26** in `src/preview/__tests__/editorHelpers.test.ts` (editor shortcuts, coalesced undo, subtitle/subject sync, Save-As filename validation, drop acceptance, modal stack, localized preview strings, and Metadata tags Sigil labels/hints) and **39** in `src/preview/__tests__/epubEngine.test.ts` (XML/UTF-16 decoding, image sniffing and SVG/AVIF hardening, CSS URL scanning, OPF validation/serialization, metadata/cover/series helpers, `formatBytes`/`mimeForImageName`/naming/prefs/inventory helpers, streaming ZIP guards, DRM/encryption detection, and the cross-language parity vectors in `tests/fixtures/parity_vectors.tsv`).

GitHub Actions (`.github/workflows/ci.yml`) runs these checks automatically alongside the multi-platform build matrix; Dependabot (`.github/dependabot.yml`) proposes weekly Cargo/npm/GitHub Actions updates. Patch updates auto-merge after green CI (`.github/workflows/dependabot-auto-merge.yml`); minor/major updates are reviewed manually. macOS jobs run on the `macos-15` runner. A nightly macOS-only build (`.github/workflows/nightly-macos.yml`, 02:30 UTC) stores the DMGs as non-public artifacts for 30 days, and a release can promote them via the `macos_run_id` input instead of rebuilding on a macOS runner (same commit only).

Run checks locally before creating release `v0.4.0`:

```sh
cargo fmt --check
cargo check --locked --all-targets
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
bash scripts/check-version-sync.sh
```

## Safety and known limitations

- Nufolio edits a single `.epub` file per window; opening several EPUBs at once (file-manager multi-select Open/Open With, several argv paths, or multi-file drag-and-drop) opens the first in the current window and each additional file in a new Nufolio instance. It is a focused single-book editor, not a batch tool (for batch optimization, see [Nuflow](https://github.com/RustedNewfie/Nuflow)).
- **Save** writes back to the original file by default; the write goes through an atomic sibling temp file, so a partial write cannot corrupt the original `.epub`. Use **Save As** to keep the original untouched.
- Removing an image counts XHTML references and cleans up cover pointers, but references constructed dynamically by scripts inside the book cannot be detected.
- DRM-protected EPUBs cannot be edited safely: Nufolio detects `META-INF/encryption.xml` / `rights.xml` and font obfuscation at open, warns in all 44 languages, and blocks saves/edits that could corrupt the book (font-obfuscated books can still be saved while `dc:identifier` is unchanged).

## Repository structure

```text
Nufolio/
├── .cargo/audit.toml          # cargo-audit ignore list (RUSTSEC-2026-0724, transitive zbus)
├── .github/
│   ├── workflows/
│   │   ├── ci.yml            # macOS, Windows & Linux Rust CI, preview i18n check, cargo audit, EPUBCheck & coverage
│   │   ├── release.yml       # Release workflow (3 macOS DMGs + Windows Setup/ZIP + 2 Linux AppImages; optional macos_run_id nightly promotion)
│   │   ├── nightly-macos.yml # Nightly macOS-only DMG build, non-public artifacts kept 30 days
│   │   └── dependabot-auto-merge.yml # Auto-merges Dependabot patch updates after green CI
│   └── dependabot.yml        # Weekly Cargo/npm/GitHub Actions dependency updates
├── build.rs                  # Windows-only icon/VERSIONINFO resource embedder (rc.exe / windres)
├── Cargo.toml                # Defines [lib] nufolio_epub_editor + [[bin]] nufolio-epub-editor
├── Cargo.lock                # Pinned Rust dependencies for reproducible builds
├── package.json              # Web preview dependencies & scripts (version synced with Cargo.toml)
├── package-lock.json         # Pinned preview dependencies for `npm ci`
├── metadata.json             # Project metadata for preview/tooling
├── index.html / vite.config.ts / tsconfig.json # Web preview entry and tooling config
├── CHANGELOG.md
├── LICENSE
├── README.md
├── SKILL.md
├── USER_GUIDE.md             # End-user guide for editing metadata, covers, images, and themes
├── assets/
│   ├── icons/                      # Monochrome Lucide E-Ink PNG icons
│   ├── LUCIDE-LICENSE.txt          # Lucide Icons ISC attribution & notice
│   ├── BitterPro-Bold.ttf          # Bold E-Ink slab-serif font for headings & CTAs (bundled, SIL OFL 1.1)
│   ├── BitterPro-Regular.ttf       # Primary E-Ink slab-serif UI font (bundled, SIL OFL 1.1)
│   ├── DejaVuSans.ttf              # Secondary Unicode fallback & monospace UI font (bundled)
│   ├── FONT-LICENSE.txt            # Bitter Pro (SIL OFL 1.1) & Bitstream Vera / DejaVu license
│   ├── banner.png                  # README banner and GitHub social preview
│   ├── dmg_background.png          # Monochrome E-Ink macOS DMG installer background (660×440)
│   ├── icon.ico                    # Multi-res Windows icon (embedded via build.rs)
│   └── icon.png                    # Default macOS/Linux bundle & window icon (Line-Art Squircle, 512x512)
├── installer/
│   ├── linux/
│   │   ├── io.github.rustednewfie.nufolio-epub-editor.desktop     # Freedesktop .desktop entry for Linux AppImage
│   │   └── io.github.rustednewfie.nufolio-epub-editor.metainfo.xml # AppStream metadata for Linux AppImage
│   └── windows/
│       └── nufolio.iss             # Inno Setup 6 x64 installer script
├── fuzz/
│   ├── Cargo.toml                  # cargo-fuzz workspace manifest (NO-12)
│   └── fuzz_targets/               # Fuzz targets: cover_sniff.rs, opf.rs, zip_open.rs
├── scripts/
│   ├── build-appimage.sh           # Linux AppImage builder (x86_64 & aarch64)
│   ├── build-universal.sh          # macOS E-Ink .dmg builder
│   ├── build-windows.ps1           # Windows x64 Setup .exe + portable .zip builder
│   ├── check-version-sync.sh       # Cross-file version sync guard run in CI
│   └── generate-preview-i18n.mjs   # Generates src/preview/i18n.ts from src/i18n/mod.rs (--check drift gate)
├── src/
│   ├── lib.rs                      # Library crate root exposing modules for binary & standalone tests
│   ├── main.rs                     # Thin launcher delegating to app::run()
│   ├── app/                        # Modularized egui GUI (mod.rs, console.rs, theme.rs, flags.rs, dialogs.rs)
│   ├── preview/                    # Web preview UI (epubEngine.ts, editorHelpers.ts + __tests__/editorHelpers.test.ts, epubEngine.test.ts)
│   ├── error.rs                    # Typed EpubError API with 44-language localized rendering (NO-08)
│   ├── types.rs                    # AppTheme, Settings & cross-platform prefs persistence
│   ├── menu.rs                     # Localized macOS native menu (app/File/Edit: About/Settings/Open/Save/Save As/Undo/Hide/Quit)
│   ├── open_instances.rs           # Multi-file Open With: extra EPUBs spawn new instances
│   ├── macos_open.rs               # macOS Open With: kAEOpenDocuments Apple Event handler (cold + warm launch)
│   ├── metadata.rs                 # Sigil-compatible EPUB 2 & 3 OPF metadata editor engine
│   ├── cover.rs                    # Cover detection/switching & embedded image manager
│   ├── epub.rs                     # OCF-compliant atomic save engine (lazy index, streaming save, media Stored, text DEFLATE 9)
│   └── i18n/                       # 44-language UI localization + locale auto-detection
└── tests/
    ├── app_tests.rs                # E-Ink themes, About heart, log colors, icon & shortcut dispatch tests
    ├── corpus/                     # 8 bundled public-domain/CC0 EPUB fixtures (CORPUS.md)
    ├── corpus_tests.rs             # Synthetic/adversarial/bundled/real-world EPUB corpus tests
    ├── cover_tests.rs              # Cover/orphan detection, ref scanning, SVG/gzip & decode-limit tests
    ├── drm_protection_tests.rs     # DRM, encryption.xml, rights.xml & font-obfuscation guard tests
    ├── epub_zip_tests.rs           # OCF packaging, mimetype, case-collision & insertion-cap tests
    ├── i18n_tests.rs               # 44-language parity, error/warning localization & locale parser tests
    ├── image_management_tests.rs   # Image import validation, full removal & orphan promotion tests
    ├── metadata_tests.rs           # EPUB 2/3 OPF round-trip, encoding, escaping & UTC format tests
    ├── open_instances_tests.rs     # Multi-file Open With planning, instance cap & argv filtering tests
    ├── property_tests.rs           # proptest invariants (resolver, percent-decode, OPF & sniffers)
    ├── review_rv_tests.rs          # Review regression coverage (image rejection, localized strings, ref extraction)
    ├── save_and_undo_tests.rs      # Lazy/streaming save, safe save, cancel cleanup, undo & large-book tests
    ├── types_tests.rs              # Traversal guards, OPF href resolution & settings persistence tests
    └── validation_tests.rs         # OPF validation rules, unique-id repair & undo tests
```

## Documentation

- [USER_GUIDE.md](USER_GUIDE.md) — End-user guide for editing metadata, covers, images, and themes.
- [CHANGELOG.md](CHANGELOG.md) — Version history and release notes.
- [SKILL.md](SKILL.md) — Architecture, conventions, and contributor/agent reference.

## License

**Nufolio - EPUB Metadata & Cover Editor** is licensed under the [MIT License](LICENSE) — © RustedNewfie (`RustedNewfie@iCloud.com`).

The bundled `assets/BitterPro-Regular.ttf` and `assets/BitterPro-Bold.ttf` fonts are licensed under the **SIL Open Font License, Version 1.1**, and `assets/DejaVuSans.ttf` is distributed under the permissive Bitstream Vera / DejaVu Fonts license; see [`assets/FONT-LICENSE.txt`](assets/FONT-LICENSE.txt).

Desktop GUI icons in `assets/icons/` are sourced from **Lucide Icons** ([lucide.dev](https://lucide.dev)) under the **ISC License**; see [`assets/LUCIDE-LICENSE.txt`](assets/LUCIDE-LICENSE.txt).

## Author

- Website: [RustedNewfie.github.io](https://RustedNewfie.github.io)
- Contact: [RustedNewfie@iCloud.com](mailto:RustedNewfie@iCloud.com)

Made with ❤️ by RustedNewfie
