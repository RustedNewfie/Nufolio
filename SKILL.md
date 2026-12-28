---
name: "nufolio-epub-editor"
description: "Architecture, conventions, EPUB 2/3 metadata semantics, E-Ink UI tokens, and cross-platform build rules for Nufolio v0.1.0."
---

# Nufolio Engineering Guide (`v0.1.0`)

Nufolio mirrors the repository architecture, E-Ink monochrome theme system, typography, icon licensing, About dialog, and 3-DMG + Windows release pipeline of **`RustedNewfie/Nuflow`**.

## Core Modules

- `src/types.rs` — `AppTheme` (`Paper (Light)` / `Inverted (Dark)`), `EpubVersion`, `MetaEntry`, `MetaKind`, `ManifestItem`, `ImageAsset`, `SaveReport`, `Prefs`, `settings.cfg` load/save, POSIX + Windows ZIP path-traversal guards (`is_safe_zip_path`), `resolve_opf_href`, `checked_resolve_opf_href` (rejects archive-root escapes), and `MARC_RELATORS`.
- `src/metadata.rs` — Structure-preserving EPUB 2 & 3 OPF XML parser/serializer built on `quick-xml 0.43`. Enforces `<package>` as the sole root element and required `<spine>`, preserves `Event::CData`, unknown metadata elements, unknown/duplicate package sections and manifest children verbatim (NO-03), `<link>` as `MetaKind::Link`, namespaces, and untouched nested metadata XML (via private `nested_meta_xml`, with `nested_flatten_warnings()`); UTF-16 input is transcoded (detected bytes win over a mismatched supported `encoding` declaration) and the raw package version preserved while classifying EPUB 2 vs 3, missing version defaulting to 3.0 (NO-11), and captures `<spine>`/`<guide>` via `quick-xml` `buffer_position()` byte spans (handling prefixes, closing-tag whitespace, and nesting). Handles `active_cover_id`, `set_cover_id` (with optional EPUB 2 fallback), and `dcterms:modified` UTC timestamps.
- `src/cover.rs` — Scans both OPF manifest `image/*` items and orphan archive images, measures dimensions via header-only `image::ImageReader::with_guessed_format()?.into_dimensions()`, counts document references via single-pass `ReferenceIndex`/`ReferenceCache` extraction (NO-10), and computes collision-free manifest IDs and `href` paths.
- `src/error.rs` — Typed `EpubError` for the whole library API (NO-08/NO-15; no `anyhow`), localized via `EpubError::localize(tr)`; `BookWarning`/`ValidationIssue` follow the same pattern.
- `src/epub.rs` — `EpubBook` OCF container reader/writer. Enforces entry-count (`10,000`), per-entry (`64 MiB`), and total uncompressed (`256 MiB`) limits; rejects duplicate/case-colliding ZIP entries, non-canonical/duplicate `mimetype` variants, and root-escaping manifest `href`s. NO-04: open builds a lazy entry index over an immutable temp-file snapshot of the source archive (bytes on demand via `read_entry`, `materialized_entry_bytes` accounting; disk tradeoff, undo valid across saves); save streams entry-by-entry with progress/cancel (`save_to_with_progress`, cancel = `EpubError::Cancelled`, original intact), `mimetype` and pre-compressed media `Stored`, other entries `Deflated` level `9`; header sizes pre-checked, actual sizes re-verified on read/stream. Saves atomically via `tempfile::NamedTempFile` with external-change detection (fingerprint), symlink resolution, permission preservation, and Unix parent fsync (NO-01); fields are encapsulated with internal dirty/undo (NO-05/NO-15), and `validate()` backs the pre-save panel (incl. `ValidationIssue::DanglingUniqueIdentifier` with one-click `fix_dangling_unique_identifier()` setting `id` on first `dc:identifier`).
- `src/menu.rs` — Native macOS application/file/edit menu via `muda 0.22`.
- `src/app/` — `theme.rs` (exact Nuflow `eink_visuals`, `CornerRadius::ZERO`, zero shadows, Lucide PNG loader with dynamic tint), `dialogs.rs` (About dialog with `#DC2626` heart, Settings dialog, Sigil-style Add Metadata/Add Property pickers; item mapping in `types::meta_entry_for_item`/`property_attr_for_item`, names+descriptions as i18n arrays `meta_item_names/descs` [28] and `prop_item_names/descs` [8] in all 44 languages, preview generated via `scripts/generate-preview-i18n.mjs` incl. array keys), `console.rs` (status colors), and `mod.rs` (single-file drop UI, cached `ImageAsset` inventory invalidated on open/close/add/set-cover/remove, OS window-close unsaved guard via `ViewportCommand::CancelClose`, `ui.add_enabled` button guards, cover/XHTML-ref warnings in the remove-image dialog via `remove_image_warnings`, Cover & Image panel, Metadata / All Tags (row selection, editable attribute sub-rows) / OPF XML tabs with copy-to-clipboard, top-modal Escape handling with background UI blocking, and cooperative cancellation of superseded cover-preview decodes).

## Visual & Design Invariants

- **Paper (Light)**: `#FFFFFF` bg, `#000000` ink, `#E8E8E8` hover, `#D8D8D8` track.
- **Inverted (Dark)**: `#000000` bg, `#FFFFFF` ink, `#262626` hover, `#484848` track.
- **Corner radius**: `0px` everywhere (`CornerRadius::ZERO`).
- **Typography**: `BitterPro-Regular.ttf`, `BitterPro-Bold.ttf`, `DejaVuSans.ttf` fallback, monospace for XML/IDs/sizes.
- **Icons**: Lucide monochrome icons (`assets/icons/`, ISC licensed) and 512×512 Newfoundland dog line-art icon (`assets/icon.png` / `assets/icon.ico`).

## API Notes (egui 0.38 / zip 9.9 / quick-xml 0.43 / muda 0.22)

- Panels use the unified `egui::Panel::top(id)` / `Panel::bottom(id)` with `.show(ui, ...)`; `TopBottomPanel` no longer exists and `show_inside` is deprecated (also on `CentralPanel`).
- Dropped files: `DroppedFile::path()` is a method returning `&Path`.
- `zip::read::ZipFile::name()` returns `Result<Cow<'_, str>, ZipError>` — propagate with `?`.
- quick-xml: `BytesText` has no `unescape()`; decode text via `quick_xml::escape::unescape(&text.xml10_content())` and attribute values via `attr.normalized_value(XmlVersion::Implicit1_0)`.
- muda 0.22: `MenuEvent::set_event_handler` takes `Option<Arc<dyn Fn(MenuEvent) + Send + Sync>>` and returns the previous handler.
- `Cargo.lock` and `package-lock.json` are committed; CI preview uses `npm ci`. Preview translations are generated from `src/i18n/mod.rs` (`npm run generate:i18n`, drift gate `npm run check:i18n`, NO-14); pure preview editor logic lives in `src/preview/editorHelpers.ts` with tests in `src/preview/__tests__/editorHelpers.test.ts` (`npm test`); `proptest` properties + `fuzz/` targets cover parsers (NO-12).
- quick-xml 0.42: `QName`/`LocalName`/attribute `key` `.as_ref()` returns `&str` (not `&[u8]`) and `xml10_content()` returns `Cow<str>` directly (not `Result`). Entity references in text are separate `Event::GeneralRef` events; `parse_opf_document` resolves them (and rejects unclosed/mismatched elements via an open-element stack), otherwise `&amp;`/`&lt;` in metadata values are silently dropped.
- quick-xml 0.43: `Writer::new_with_indent` takes the indent as `char` (not `u8`); OPF serialization passes `' '`.
- Dependabot opens weekly PRs for Cargo, npm, and GitHub Actions; review migrations one at a time, rebase to current `main` first, and regenerate lockfiles when a bump changes features.

## Release & Verification Commands

- `cargo fmt --check`
- `cargo check --locked --all-targets`
- `cargo test --locked`
- `NUFOLIO_CORPUS_DIR=/path/to/epubs cargo test --test corpus_tests -- --nocapture` (optional real-world EPUB corpus runner; never modifies source files)
- Bundled corpus: `tests/corpus/` holds 8 public-domain/CC0 EPUB fixtures (lean subset of Nuflow's corpus; catalog in `tests/corpus/CORPUS.md`, license in `tests/corpus/LICENSE-CORPUS.md`), round-tripped by `bundled_corpus_fixtures_roundtrip_with_metadata_edit` in `tests/corpus_tests.rs`. CI runs pinned EPUBCheck 5.4.0 (SHA-256 verified) across all exported round-tripped corpus EPUBs (`target/epubcheck-saved/*.epub`).
- `cargo clippy --locked --all-targets -- -D warnings`
- `bash scripts/check-version-sync.sh` (also guards `Cargo.lock` and `package-lock.json` root versions against `Cargo.toml` — a regressed lockfile root broke `npm ci` twice)
- `bash scripts/build-universal.sh` (3 macOS DMGs: `universal`, `apple-silicon`, `intel`)
- `bash scripts/build-appimage.sh` (Linux AppImage for `x86_64` or `aarch64`)
- `pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/build-windows.ps1` (Windows x64 portable `.zip` + Inno Setup `.exe`)

- `assets/dmg_background.png` (660×440, unified with Nuflow/Nuframe; DMG window bounds height 440 in `scripts/build-universal.sh`) matches the Nuflow DMG style and shows the current version in the header; regenerate it on every version bump and upload via the GitHub web UI (binary).

## Nightly builds, release promotion & repository automation (2026-12-21)

- **macOS runner**: CI, release, and nightly macOS jobs use `macos-15` (since 2026-12-22, replacing `macos-latest`); free macOS arm64 runners can still sit queued ~15 minutes and get cancelled without a runner, which is a capacity issue, not a code failure.
- **Toolchain & MSRV**: Rust **1.96+** (`rust-version` in `Cargo.toml`; locked `parlance` 0.1.2 requires Rust 1.96 and `eframe`/`egui` 0.38.1 require 1.95, so the previous 1.92 declaration was below the true floor). CI/nightly/release use `toolchain: stable`. `Cargo.lock`/`package-lock.json` are committed; builds use `--locked` / `npm ci`.
- **Linux runners & baseline**: CI (`rust-linux`) and release (`build-linux`) build AppImages on `ubuntu-22.04` and `ubuntu-22.04-arm` (glibc 2.35 baseline, matching Ubuntu 22.04+ / Debian 12+ compatibility).
- **Release workflow safeguards** (`.github/workflows/release.yml`): validates pushed tag matches `v<version>` from `Cargo.toml`, wires `workflow_dispatch` `draft`/`prerelease` inputs to `gh release create`, and extracts only the matching `## [<version>]` section from `CHANGELOG.md` as release notes.

- **Nightly macOS build** (`.github/workflows/nightly-macos.yml`): runs on a schedule at **02:30 UTC** (and manually via **Actions → Nightly macOS → Run workflow**), **macOS only**. It runs the same verification gates as the release workflow (`cargo fmt --check`, `cargo check/test/clippy --locked`, `scripts/build-universal.sh`) and uploads the 3 DMGs (universal, apple-silicon, intel) as a **non-public** workflow artifact named `nightly-macos-<version>-<sha>` with **30-day retention**. Nightly artifacts are not releases and are not visible to the public; they exist so a release does not have to wait for a scarce macOS runner. Note: GitHub schedules run only from `main` and are disabled after 60 days of repository inactivity.
- **Promoting a nightly to a release**: dispatch `.github/workflows/release.yml` with the `macos_run_id` input set to the nightly run ID. The `fetch-macos-nightly` job (Ubuntu) verifies that the run is a successful `nightly-macos.yml` run and that its **`head_sha` equals the current commit**; on mismatch it fails. It then downloads the exact artifact `nightly-macos-<version>-<sha>`, checks the 3 DMGs, and re-uploads them as `macos-dist`, so `publish-release` works unchanged. Windows and Linux packages are still built normally in the same release run. Leaving `macos_run_id` empty (or pushing a `v<version>` tag) keeps the previous behaviour: macOS DMGs are built in the release run itself.
- **Promotion constraints**: promotion works only for the **identical commit** and only within the **30-day** artifact retention window. **Every commit to `main` invalidates earlier nightlies for promotion** — after merging anything (including documentation), a fresh nightly (the next scheduled run, or a manual dispatch) is needed before promoting. Sequence matters: merge first, nightly second, promote last.
- **Dependabot auto-merge** (`.github/workflows/dependabot-auto-merge.yml`): only **patch** updates (`version-update:semver-patch`) get `gh pr merge --auto --squash`; minor/major updates still wait for manual review. "Allow auto-merge" is enabled in repository settings.
- **Branch protection on `main`**: required status checks are `Rust & Packaging (Windows)`, `Rust & AppImage Packaging (x86_64)`, `Rust & AppImage Packaging (aarch64)`, and `Preview App (Web)` — deliberately **without the macOS job**, because free macOS runners can sit queued and get cancelled, which would otherwise block merges. No required pull-request reviews; administrators can still bypass. "Automatically delete head branches" is enabled, so merged PR branches are cleaned up.
- **Repository presentation**: About description is "EPUB Metadata and Cover Editor for macOS, Windows and Linux - Sigil-compatible, E-Ink GUI in Rust. Companion to Nuflow.", website is https://rustednewfie.github.io/, topics are `epub`, `metadata-editor`, `cover-editor`, `rust`, `egui`, `e-ink`, `ebook`, `macos`, `windows`, `linux`, `sigil`, and the social preview image is the README banner (`assets/banner.png`).
