---
name: "nufolio-epub-editor"
description: "Architecture, conventions, EPUB 2/3 metadata semantics, E-Ink UI tokens, and cross-platform build rules for Nufolio v0.0.4."
---

# Nufolio Engineering Guide (`v0.0.4`)

Nufolio mirrors the repository architecture, E-Ink monochrome theme system, typography, icon licensing, About dialog, and 3-DMG + Windows release pipeline of **`RustedNewfie/Nuflow`**.

## Core Modules

- `src/types.rs` — `AppTheme` (`Paper (Light)` / `Inverted (Dark)`), `EpubVersion`, `MetaEntry`, `MetaKind`, `ManifestItem`, `ImageAsset`, `SaveReport`, `Prefs`, `settings.cfg` load/save, POSIX + Windows ZIP path-traversal guards (`is_safe_zip_path`), `resolve_opf_href`, and `MARC_RELATORS`.
- `src/metadata.rs` — Structure-preserving EPUB 2 & 3 OPF XML parser/serializer built on `quick-xml 0.42`. Preserves unknown metadata elements, namespaces, `<spine>`, and `<guide>`. Handles `active_cover_id`, `set_cover_id` (with optional EPUB 2 fallback), and `dcterms:modified` UTC timestamps.
- `src/cover.rs` — Scans both OPF manifest `image/*` items and orphan archive images, measures dimensions via `image 0.25`, counts XHTML references, and computes collision-free manifest IDs and `href` paths.
- `src/epub.rs` — `EpubBook` OCF container reader/writer. Writes `mimetype` first with `CompressionMethod::Stored` and every remaining entry with `CompressionMethod::Deflated` at level `9`. Saves atomically via `tempfile::NamedTempFile`.
- `src/menu.rs` — Native macOS application/file/edit menu via `muda 0.22`.
- `src/app/` — `theme.rs` (exact Nuflow `eink_visuals`, `CornerRadius::ZERO`, zero shadows, Lucide PNG loader with dynamic tint), `dialogs.rs` (About dialog with `#DC2626` heart + Settings dialog), `console.rs` (status colors), and `mod.rs` (single-file drop UI, Cover & Image panel, Metadata / All Tags / OPF XML tabs).

## Visual & Design Invariants

- **Paper (Light)**: `#FFFFFF` bg, `#000000` ink, `#E8E8E8` hover, `#D8D8D8` track.
- **Inverted (Dark)**: `#000000` bg, `#FFFFFF` ink, `#262626` hover, `#484848` track.
- **Corner radius**: `0px` everywhere (`CornerRadius::ZERO`).
- **Typography**: `BitterPro-Regular.ttf`, `BitterPro-Bold.ttf`, `DejaVuSans.ttf` fallback, monospace for XML/IDs/sizes.
- **Icons**: Lucide monochrome icons (`assets/icons/`, ISC licensed) and 512×512 Newfoundland dog line-art icon (`assets/icon.png` / `assets/icon.ico`).

## API Notes (egui 0.38 / zip 9.9 / quick-xml 0.42 / muda 0.22)

- Panels use the unified `egui::Panel::top(id)` / `Panel::bottom(id)` with `.show(ui, ...)`; `TopBottomPanel` no longer exists and `show_inside` is deprecated (also on `CentralPanel`).
- Dropped files: `DroppedFile::path()` is a method returning `&Path`.
- `zip::read::ZipFile::name()` returns `Result<Cow<'_, str>, ZipError>` — propagate with `?`.
- quick-xml: `BytesText` has no `unescape()`; decode text via `quick_xml::escape::unescape(&text.xml10_content())` and attribute values via `attr.normalized_value(XmlVersion::Implicit1_0)`.
- muda 0.22: `MenuEvent::set_event_handler` takes `Option<Arc<dyn Fn(MenuEvent) + Send + Sync>>` and returns the previous handler.
- `Cargo.lock` and `package-lock.json` are committed; CI preview uses `npm ci`.
- quick-xml 0.42: `QName`/`LocalName`/attribute `key` `.as_ref()` returns `&str` (not `&[u8]`) and `xml10_content()` returns `Cow<str>` directly (not `Result`). Entity references in text are separate `Event::GeneralRef` events; `parse_opf_document` resolves them (and rejects unclosed/mismatched elements via an open-element stack), otherwise `&amp;`/`&lt;` in metadata values are silently dropped.
- Dependabot opens weekly PRs for Cargo, npm, and GitHub Actions; review migrations one at a time, rebase to current `main` first, and regenerate lockfiles when a bump changes features.

## Release & Verification Commands

- `cargo fmt --check`
- `cargo test`
- `NUFOLIO_CORPUS_DIR=/path/to/epubs cargo test --test corpus_tests -- --nocapture` (optional real-world EPUB corpus runner; never modifies source files)
- `cargo clippy --all-targets -- -D warnings`
- `bash scripts/check-version-sync.sh`
- `bash scripts/build-universal.sh` (3 macOS DMGs: `universal`, `apple-silicon`, `intel`)
- `bash scripts/build-appimage.sh` (Linux AppImage for `x86_64` or `aarch64`)
- `pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/build-windows.ps1` (Windows x64 portable `.zip` + Inno Setup `.exe`)

- `assets/dmg_background.png` (660×468) matches the Nuflow DMG style and shows the current version in the header; regenerate it on every version bump and upload via the GitHub web UI (binary).
