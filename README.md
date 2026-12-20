# Nufolio - EPUB Metadata & Cover Editor

A native **macOS, Linux & Windows 11/10** desktop GUI written in Rust (`eframe`/`egui`), designed as a companion to [Nuflow](https://github.com/RustedNewfie/Nuflow). Open a single `.epub` file at a time (via button or drag-and-drop), inspect and edit **EPUB 2 and EPUB 3** metadata with [Sigil](https://github.com/Sigil-Ebook/Sigil)-compatible semantics, preview and swap cover images across every image file inside the archive, add or remove embedded images, and save back to the original file (or **Save As**) with **maximum DEFLATE level 9 ZIP compression**.

> **v0.0.3:** Release matching Nuflow's authentic monochrome E-Ink design system (**Paper (Light)** and **Inverted (Dark)**), **Bitter Pro** + **DejaVuSans** typography, **Lucide** monochrome icons, custom 512×512 Newfoundland dog book-cover icon, standalone Rust integration & corpus tests, 3 macOS DMGs (`universal`, `apple-silicon`, `intel`), Linux `.AppImage` (`x86_64`, `aarch64`), Windows x64 Inno Setup `.exe` + portable `.zip`, and interactive web preview.

## Features

- **E-Ink Reader GUI & Dual Themes (from Nuflow):**
  - **Paper (Light)** *(default)*: `#FFFFFF` canvas, `#000000` ink, zero corner rounding, 1px hairline borders, inverted solid CTAs.
  - **Inverted (Dark)**: `#000000` canvas, `#FFFFFF` ink, zero corner rounding, 1px hairline borders, inverted solid CTAs.
  - Persisted in `settings.cfg` alongside Sigil save preferences.
- **Sigil-Style EPUB 2 & 3 Metadata Editor:**
  - Adaptive handling of Dublin Core elements (`dc:title`, `dc:creator`, `dc:contributor`, `dc:language`, `dc:identifier`, `dc:publisher`, `dc:date`, `dc:subject`, `dc:description`, `dc:rights`), EPUB 3 refinements (`refines`, `property`, `scheme`), mandatory `dcterms:modified` UTC timestamps, EPUB 3 collections/series, EPUB 2 `calibre:series` / `opf:*` attributes, raw ordered **All Tags** table, and live **OPF XML** preview.
- **Cover Preview & Image Manager:**
  - Prominent cover preview in the main window.
  - Choose the active cover from any image inside the EPUB (manifest-tracked or orphan).
  - Add new PNG, JPEG, WebP, GIF, or SVG images with automatic collision-free manifest IDs and paths.
  - Remove any image from the EPUB with XHTML reference counting and automatic cover pointer cleanup.
  - Writes EPUB 3 `properties="cover-image"` and optional EPUB 2 `<meta name="cover">` fallback for Sigil parity.
- **Maximum Spec-Compliant ZIP Compression:**
  - `mimetype` is always written **first and uncompressed (`Stored`)** (`application/epub+zip`).
  - All other archive entries are compressed at **DEFLATE level 9**.
  - Atomic save via sibling temp file protects the original `.epub` from partial writes.
- **44-Language UI & Flag Picker (from Nuflow):**
  - Supports all 44 Nuflow languages with automatic OS/browser locale detection, native-script dropdown with painted vector flags, live macOS menu refresh, and `settings.cfg` persistence.
- **Custom Newfoundland Dog Icon & Native Integration:**
  - 512×512 monochrome line-art icon (`assets/icon.png`), macOS `.icns`, and 7-resolution Windows `assets/icon.ico` embedded via `build.rs`.
  - Native macOS menu bar via `muda` (`About`, `Settings…`, `Open`, `Save`, `Save As`, `Hide`, `Quit`).
  - Nuflow-style About dialog with `RustedNewfie.github.io`, `RustedNewfie@iCloud.com`, `Lucide Icons (ISC)`, and `Made with ♥ by RustedNewfie`.

## Build & Release Targets

```bash
# Run standalone tests
cargo test

# Build 3 ad-hoc signed macOS DMGs (universal, apple-silicon, intel)
bash scripts/build-universal.sh

# Build Linux AppImage (x86_64 or aarch64, defaults to host architecture)
bash scripts/build-appimage.sh

# Build Windows x64 portable .zip and Inno Setup .exe installer
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/build-windows.ps1

# Verify version sync across Cargo.toml, installers, and docs
bash scripts/check-version-sync.sh
```

Release artifacts:
- `dist/Nufolio-0.0.3-universal.dmg` (macOS `arm64` + `x86_64`)
- `dist/Nufolio-0.0.3-apple-silicon.dmg` (macOS `arm64`)
- `dist/Nufolio-0.0.3-intel.dmg` (macOS `x86_64`)
- `dist/Nufolio-0.0.3-linux-x86_64.AppImage` (Linux `x86_64`)
- `dist/Nufolio-0.0.3-linux-aarch64.AppImage` (Linux `aarch64`)
- `dist/Nufolio-0.0.3-windows-x64-setup.exe` (Windows 11/10 x64 Installer)
- `dist/Nufolio-0.0.3-windows-x64-portable.zip` (Windows 11/10 x64 Portable)

## Documentation

- [USER_GUIDE.md](USER_GUIDE.md) — End-user guide for editing metadata, covers, images, and themes.
- [CHANGELOG.md](CHANGELOG.md) — Version history and release notes.
- [SKILL.md](SKILL.md) — Architecture, conventions, and contributor/agent reference.

## License

MIT License — © RustedNewfie (`RustedNewfie@iCloud.com`).  
Icons: [Lucide Icons](https://lucide.dev) (ISC License).  
Typography: Bitter Pro & DejaVu Sans (see `assets/FONT-LICENSE.txt`).

## Author

- Website: [RustedNewfie.github.io](https://RustedNewfie.github.io)
- Contact: [RustedNewfie@iCloud.com](mailto:RustedNewfie@iCloud.com)

Made with ❤️ by RustedNewfie
