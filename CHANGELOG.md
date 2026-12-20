# Changelog

All notable changes to **Nufolio - EPUB Metadata & Cover Editor** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- **Dependabot** (`.github/dependabot.yml`): weekly update PRs for Cargo, npm, and GitHub Actions, mirroring Nuflow.

### Fixed
- **CI build**: updated the GUI to the egui 0.38 unified `Panel` API (`Panel::top`/`bottom`, `show` instead of deprecated `show_inside`), `DroppedFile::path()` method call, zip 9.9 `ZipFile::name()` returning `Result<Cow<str>>`, and quick-xml 0.41 text/attribute decoding (`escape::unescape` over `xml10_content()`, `normalized_value(XmlVersion::Implicit1_0)` instead of deprecated `unescape_value()`). Fixed a raw-string delimiter collision in `tests/metadata_tests.rs` (`"#t1"` terminated the `r#"..."#` literal) and muda 0.22 `MenuEvent::set_event_handler` now takes `Option<Arc<dyn Fn(MenuEvent) + Send + Sync>>` (macOS-only compile error), removed the unused `regex` dependency and unused `image_resizer` icon texture.
- **Lockfiles**: added `Cargo.lock` and `package-lock.json` so CI (`npm ci`, reproducible Rust builds) can run; `package.json` name/version synced to `nufolio-epub-editor` / `0.0.1`, unused `esbuild` devDependency removed (its `^0.25.0` range conflicted with vite 8's peer range and blocked lockfile generation), and `target/` added to `.gitignore`.

## [0.0.1] - 2026-12-20

### Added
- **Native Rust `eframe`/`egui` desktop app** (`nufolio-epub-editor`) styled directly on `RustedNewfie/Nuflow`.
- **Monochrome E-Ink dual themes**: **Paper (Light)** (`#FFFFFF` / `#000000`) and **Inverted (Dark)** (`#000000` / `#FFFFFF`) with zero corner radius, 1px hairline borders, **Bitter Pro** + **DejaVuSans** fonts, **Lucide** monochrome icons, and persistent `settings.cfg`.
- **Sigil-compatible EPUB 2 & 3 metadata editor**: structured form view, ordered raw **All Tags** editor, and live **OPF XML** preview preserving unknown publisher/Calibre metadata entries.
- **Cover preview & embedded image manager**: inspect every image inside the EPUB (including orphan images), switch active cover (`properties="cover-image"` + optional `<meta name="cover">` fallback), add new images with deduplicated manifest IDs/paths, and remove any image with cover pointer cleanup and XHTML reference awareness.
- **OCF-compliant atomic save engine**: writes `mimetype` first uncompressed (`Stored`), compresses all other entries at **DEFLATE level 9**, enforces POSIX & Windows backslash/drive-letter path-traversal guards, and atomically replaces the target file via sibling temp file.
- **Default Save & Save As**: overwrites the original EPUB by default with an option to choose a new destination and filename.
- **Custom 512×512 monochrome Newfoundland dog icon** (`assets/icon.png`), 7-resolution `assets/icon.ico`, macOS `assets/dmg_background.png`, and `build.rs` Windows `VERSIONINFO` embedding.
- **Native macOS `muda` menu bar** and Nuflow-style **About** & **Settings** dialogs.
- **44-language UI & Settings picker (from Nuflow)**: automatic system locale detection (macOS `AppleLanguages`/`AppleLocale`, POSIX `LC_ALL`/`LC_MESSAGES`/`LANG`), native-script language dropdown with painted vector flag icons, live native macOS menu refresh, and persistent `language=` key in `settings.cfg`.
- **Standalone Rust test suite** (`tests/metadata_tests.rs`, `tests/cover_tests.rs`, `tests/epub_zip_tests.rs`, `tests/types_tests.rs`, `tests/app_tests.rs`, `tests/i18n_tests.rs`).
- **3-target macOS DMG + Windows x64 build & release pipeline**: `scripts/build-universal.sh` (`universal`, `apple-silicon`, `intel`), `scripts/build-windows.ps1`, `installer/windows/nufolio.iss`, `scripts/check-version-sync.sh`, `.github/workflows/ci.yml`, and `.github/workflows/release.yml`.
- **Interactive web preview** showcasing the E-Ink GUI, live client-side `.epub` editing & DEFLATE level 9 export, icon showcase, About modal, and Rust Source Explorer.
- **Documentation suite**: `README.md`, `USER_GUIDE.md`, `SKILL.md`, and `CHANGELOG.md`.
