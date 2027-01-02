# Changelog

All notable changes to **Nufolio - EPUB Metadata & Cover Editor** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.4.0] - Unreleased

### Changed
- Bumped development version from `0.3.0` to `0.4.0` across Cargo/package manifests, lockfiles, installer metadata (including the Linux AppStream metainfo), documentation, and web preview after the v0.3.0 release. Latest published release is v0.3.0 (2027-01-02); download artifact names in `USER_GUIDE.md` still carry `0.3.0`. `assets/dmg_background.png` still carries the v0.3.0 banner pending regeneration for v0.4.0.
- **Audit round 3 cleanup & QA (`R3-12`, `R3-13`, `R3-20`):** removed unused `AppIcons.preview` texture decode/upload, unused `WorkspacePalette.is_dark`, and unused `EntryMap` `FromIterator` impl; added exhaustive test coverage for `Language::{copy_label,copied_label,defaults_reset_label}` across all 44 languages; extended `fuzz/fuzz_targets/opf.rs` to fuzz `detect_book_protection`.

### Fixed
- **CI repair (2027-01-02):** applied `cargo fmt` (`src/app/mod.rs`, `tests/i18n_tests.rs` — the formatting failure masked later steps on Linux/Windows); fixed the Clippy `unnecessary_sort_by` error in `build.rs` (`sort_by_key` with `Reverse(parse_sdk_version(..))`, same descending SDK-version order); and restored the full cross-platform `package-lock.json` matching `package.json` 0.4.0 (it had regressed again to the truncated 0.0.8 lockfile — root 0.0.8, `@vitejs/plugin-react` ^6.1.1 / `vite` ^8.3.0 against `package.json` ^6.4.0 / ^8.4.6 — breaking `npm ci` in the Preview job and the version-sync guard). README/SKILL.md test counts synced to the actual 176 Rust tests (167 integration across 14 files, incl. 1 ignored benchmark smoke, + 9 unit).
- **Audit round 3 fixes (2027-01-02):**
  - **R3-01 (undo preserved across GUI save):** `App::poll_active_save` now updates the open book via `EpubBook::apply_saved_state` instead of replacing it with the undo-less save worker clone, keeping `undo_stack` intact after Save / Save As.
  - **R3-02 (`close_requested_while_saving` during open):** `App::poll_active_open` now honors and clears pending window-close requests on success, error, and worker disconnect so closing while opening is neither swallowed nor leaked to a later save.
  - **R3-03 (DRM detection hardening):** case-insensitive lookup for `META-INF/rights.xml` and `META-INF/encryption.xml`, normalized `CipherReference` URIs (collapsing `.`/`..`, `\`, leading `/`, percent-decoding), case-insensitive `BookProtection::is_entry_protected`, and unified `populate_protection_from_xml` helper.
  - **R3-05 (orphan sentinel collision):** `render_cover_panel` now tracks `ImageAsset::is_orphan` directly instead of checking the magic string `id == "(orphan)"`.
  - **R3-06 (worker spawn failure handling):** `PreviewDecodeWorker` and `ThumbnailWorker` now report spawn failures immediately on their result channels so the UI never hangs in a pending spinner/thumbnail state.
  - **R3-07 (Windows verbatim prefix consistency):** shared `types::strip_verbatim_prefix` as `pub(crate)` and applied it inside `epub::resolve_save_target`.
  - **R3-09 (image import directory heuristic):** `next_unique_image_location_paths` skips remote image URLs and preserves OPF-root placement when the first local manifest image has no `/`.
  - **R3-10 (total archive size error detail):** `write_streaming` now reports `MAX_TOTAL_UNCOMPRESSED_BYTES` when the aggregate cap is exceeded.
  - **R3-11 (`build.rs` SDK version sort):** `find_rc_exe` now sorts Windows Kits 10 SDK versions numerically instead of lexicographically.
  - **R3-14 (non-blocking extra-instance spawning):** `App::spawn_extra_instances` runs on a background `nufolio-spawn` thread and polls errors via channel instead of blocking the UI thread on macOS `/usr/bin/open -n`.
  - **R3-16 (thumbnail refresh & SVG tombstones):** `poll_active_inventory` only resets thumbnail queues when image paths change, and `ensure_thumbnails` skips storing `None` tombstones for SVGs.
  - **R3-19 (Settings reset persistence):** "Reset defaults" writes `Prefs::default()` before mutating in-memory settings/language/visuals so failed writes do not silently revert on dialog close.
  - **R3-21 (regular file check on image import):** `add_image_from_path` verifies `meta.is_file()` and re-checks `bytes.len() <= MAX_ENTRY_UNCOMPRESSED_BYTES` after reading.
  - **R3-22 (prefixed OPF round-trip):** `parse_opf_document` ensures `xmlns:opf` is declared on `<package>` when preserved raw sections reference `opf:`.
  - **R3-23 (opening dialog Escape cancel):** `render_opening_dialog` now supports cancelling via Escape.

## [0.3.0] - 2027-01-02

### Added
- **NO2 audit wave 3 — P3 (2026-12-31):** NO2-09 background workers split into `src/app/workers.rs` and dead/test-only code deleted (`ReferenceCache`, non-lazy inventory/location helpers, deprecated `purge_manifest_extra_attrs`/`EpubVersion::from_opf_version`, duplicate ZIP writer with override branch); NO2-10 OPF round-trip fidelity (`<manifest>` attributes, empty `<metadata/>`/`<manifest/>` not duplicated, metadata values untrimmed, package-level comments/PIs/DocType preserved in prolog/extra-sections/epilog — unknown sections keep relative order and are emitted after guide); NO2-11 single-pass i18n `fill` (Rust + preview), localized prefs-failure warning and image filter label ×44, exhaustive field/placeholder i18n test; NO2-12 `chrono` removed (std-only UTC ISO-8601 formatting); NO2-13 CI job timeouts, pinned cargo-audit 0.23.0 / cargo-llvm-cov 0.9.4 / cargo-fuzz 0.13.2, weekly scheduled fuzz job (60s/target) with committed seed corpus, ignored large-book benchmark smoke; NO2-14 `settings.cfg` bounded read (64 KiB), unknown keys preserved, symlinked settings replaced at target, relative HOME/XDG/APPDATA ignored, parent dir fsynced; NO2-15 cancelled/failed saves remove directories they created, 8-byte-lane fingerprint, unused fingerprint mtime dropped, residual TOCTOU documented; NO2-16 parity vectors expanded (protection classification, single-pass fill, UTC format, manifest attrs) with a SKILL.md parity checklist and the preview labelled non-authoritative; NO2-17 `EpubError::kind()`/`detail()` with exhaustive localization tests.
- **NO2 audit wave 2 — P2 (2026-12-31):** NO2-03 O(1) undo snapshots (persistent treap entry map + `Arc<OpfDocument>` copy-on-write, `VecDeque` undo stack, save/worker clones strip undo); NO2-04 virtualized cover-image cards (`show_rows`) and metadata rows (`show_viewport` with deterministic row heights); NO2-05 public API bypasses closed (unchecked `insert_archive_entry` is crate-private, `spine_raw`/`guide_raw` behind accessors, streaming save pre-checks declared entry sizes before writing); NO2-06 dangling-reference scan reports unreadable referencing documents; NO2-07 extra instances capped at 16 with a localized ×44 dropped-files warning, children reaped (macOS `open` waited, direct children waited on a detached thread); NO2-08 tighter preview (64 MiB) / thumbnail (32 MiB, header dimension pre-check) decode limits, preview/thumbnail workers detach instead of joining on shutdown, and the `image` crate is trimmed to PNG/JPEG/GIF/WebP decoders (Cargo.lock −511 lines).
- **NO2 audit wave 1 — P1 (2026-12-31):** NO2-01 background book open + image inventory with cancel dialog, bounded 1 MiB image-header prefix reads for dimensions, and preview/thumbnail workers decompressing from entry handles off the UI thread; NO2-02 DRM/encryption/font-obfuscation detection at open (`encryption.xml`/`rights.xml`) with localized ×44 warnings and save/edit blocks that prevent corrupting protected books (web preview mirrors the detection and export block); NO2-06 core — unreadable referencing documents are reported as warnings instead of silently undercounting image references. New strings in all 44 languages, preview i18n regenerated.
- **Homebrew install for macOS (recommended):** `brew install --cask rustednewfie/tap/nufolio` installs Nufolio into **Applications** with no Gatekeeper prompt on first launch; the cask strips the `com.apple.quarantine` attribute (the app is ad-hoc signed and not notarized — disclosed in README and USER_GUIDE). The `.dmg` download remains available as the alternative, using **System Settings → Privacy & Security → Open Anyway** on macOS 15+.

### Changed
- Bumped version from `0.2.0` to `0.3.0` across Cargo/package manifests, lockfiles, installer metadata, documentation, and web preview; regenerated `assets/dmg_background.png` for v0.3.0 (660×440) from scratch from the shared companion template. Latest published release is v0.2.0 (2026-12-30).
- **Audit refactoring and deprecations (AUD-16, AUD-17):** extracted shared `handle_picker_keys` keyboard navigation/confirm helper for the Add Metadata and Add Property dialogs (`src/app/dialogs.rs`), marked unused `OpfDocument::purge_manifest_extra_attrs` and `EpubVersion::from_opf_version` `#[deprecated]` (preserving public API compatibility), and reused `open_instances::is_epub_path` in `src/macos_open.rs`.

### Fixed
- **CI repair (2027-01-01):** applied `cargo fmt` to the reorganized test files; fixed `add_meta_entry_marks_dirty_and_supports_undo` reaching for the private `OpfDocument::next_uid` field (E0616, which failed the MSRV and Coverage jobs and was masked behind the formatting failure on Linux/Windows) by allocating a collision-free uid from the existing metadata entries; fixed `parse_container_rootfiles` silently accepting truncated `container.xml` (quick-xml reports EOF with elements still open — the parser now tracks the element stack and rejects unclosed/mismatched tags as `InvalidContainer`, as the new test expected); and restored the full cross-platform `package-lock.json` matching `package.json` 0.3.0 (it had regressed again to the truncated 0.0.8 lockfile — root 0.0.8, `@vitejs/plugin-react` ^6.1.1 / `vite` ^8.3.0 against `package.json` ^6.4.0 / ^8.4.6 — breaking `npm ci` in the Preview job and the version-sync guard). Test suites were reorganized by topic and expanded to 168 Rust tests (162 integration across 14 files in `tests/`, incl. 1 ignored benchmark smoke, + 6 unit) and 65 web-preview tests (26 editor-helper + 39 EPUB-engine, incl. the `mimeForImageName` path/extension fix); README and SKILL.md counts synced.
- **Security (2027-01-01):** bumped transitive `zbus` 5.19.2→5.19.3 (and `zbus_macros`) in `Cargo.lock` for RUSTSEC-2026-0752 (a deadlock could stop a D-Bus service from answering calls); `cargo audit` is clean apart from the previously waived unmaintained/yanked warnings.
- **CI repair (2026-12-31):** applied `cargo fmt`, fixed the `pick_add_image` double mutable borrow (E0499, pending preview decode now cleared after computing the selected path) a Clippy `doc_lazy_continuation` error in `src/cover.rs`, and the Windows-only Clippy `needless_bool` in `same_file_path` (the `#[cfg(unix)]` hard-link block left `if ra == rb { return true; } false` on Windows; inode check extracted to cfg-gated `same_inode`), and restored the full cross-platform `package-lock.json` matching `package.json` 0.3.0 (it had regressed again to the truncated 0.0.8 lockfile — root 0.0.8, `@vitejs/plugin-react` ^6.1.1 / `vite` ^8.3.0 against `package.json` ^6.4.0 / ^8.4.6 — breaking `npm ci` and the version-sync guard); README test counts synced to the actual 136 Rust tests (131 integration + 5 unit) and the AUD hardening invariants documented in `SKILL.md`.
- **Rust audit hardening (2026-12-31):**
  - **Build / packaging (AUD-01, AUD-15):** guarded missing `package-lock.json` and `Cargo.lock` in `scripts/check-version-sync.sh` with clear errors; failed Windows release builds in `build.rs` when icon/`VERSIONINFO` resource embedding fails (opt out via `NUFOLIO_ALLOW_NO_WIN_RESOURCES=1`); removed hardcoded `/Volumes/Nufolio` detach fallbacks and stopped stripping deprecation warnings on failure in `scripts/build-universal.sh`.
  - **Thumbnail & background worker safety (AUD-03, AUD-04, AUD-05):** added `EpubBook::read_entries` so thumbnail batches reuse one open `ZipArchive`; bounded thumbnail raw queued bytes (`32 MiB`) across frames and decoded GPU texture cache (`256` textures, excluding SVG tombstones); bumped the thumbnail epoch and checked live membership on `poll_thumbnails` to prevent resurrecting stale textures; logged archive read errors instead of silently caching `None`; named background threads via `std::thread::Builder`, handled spawn failures without panicking, retained `ActiveSave`'s `JoinHandle`, and joined worker/save threads on `Drop`.
  - **macOS FFI safety (AUD-06):** wrapped Objective-C callbacks in `src/macos_open.rs` in `catch_unwind` and capped the pending open-event queue at `256` entries.
  - **CLI & UI consistency (AUD-07, AUD-08, AUD-09, AUD-18):** supported `--` and hyphen-prefixed existing `.epub` files plus canonical-path deduplication in `src/open_instances.rs`; gated the header panel by `!ui_blocked` during active saves; selected `selected_entry_uid` when focusing/editing a metadata value input; cleared pending preview decode when adding an image; avoided double `layout_no_wrap` on unhovered `workspace_ghost_button`.
  - **Validation, save safety & portability (AUD-10, AUD-11, AUD-12, AUD-13, AUD-14):** compared Unix `(dev, ino)` in `same_file_path` for hard-linked Save As targets and removed newly created empty parent dirs on temp-file creation error; unified DOCTYPE-skipping logic, validated single `<svg>`/`<prefix:svg>` root and rejected external `<!NOTATION>` in `src/cover.rs`; skipped URI schemes case-insensitively (`DATA:`, `MAILTO:`, `JavaScript:`) and removed full CSS `to_ascii_lowercase()` allocation; included entity name and byte offset in OPF `Event::GeneralRef` errors; used `checked_add` in `add_image_bytes`, saturating `usize::try_from` in inventory sizes, `i128`-clamped `SaveReport::delta_bytes`, dot-only filename sanitization, and `checked_resolve_opf_href` in `next_unique_image_location_paths`.
  - **Regression tests (AUD-19):** added tests in `tests/open_instances_tests.rs`, `tests/cover_tests.rs`, `tests/types_tests.rs`, `tests/metadata_tests.rs`, and `src/app/mod.rs`.

## [0.2.0] - 2026-12-30

### Changed
- **Release asset parity:** releases now publish 15 files like the companion apps — 7 binaries, a per-file `*.sha256` checksum for each, and `SHA256SUMS.txt`.

### Added
- **Background thumbnail decoder and workspace theme tokens:** image-inventory thumbnails are decoded on a bounded single background thread (UI stays responsive while cards populate), and workspace colors come from shared `WorkspacePalette` theme tokens in `src/app/theme.rs` for Paper/Inverted consistency.

### Fixed
- **CI repair (2026-12-30):** applied `cargo fmt`, restored the full cross-platform `package-lock.json` matching `package.json` 0.2.0 (it had regressed to the truncated 0.0.8 lockfile, breaking `npm ci`), and bumped `zbus` 5.19.0→5.19.2 / `zvariant` 5.15.1→5.15.2 in `Cargo.lock` for RUSTSEC-2026-0740/0741, matching the companion apps.

### Changed
- **Hybrid build logging in `scripts/build-universal.sh`** (unified across the Nu* companion apps): by default the script prints concise progress — version, per-variant architectures (`lipo -archs`), ad-hoc signing/verification, DMG paths, sizes and SHA-256 — plus cargo's per-crate `Compiling` lines streamed live under each architecture (`aarch64-apple-darwin` / `x86_64-apple-darwin`) heading, and suppresses other tool chatter from `rustup`/`cargo`/`sips`/`iconutil`/`codesign`/`hdiutil`, including `hdiutil` deprecation warnings (captured output is replayed, deprecation lines stripped, only on failure). `VERBOSE=1 bash scripts/build-universal.sh` shows all tool output exactly as emitted. Build behaviour, commands and produced DMGs are unchanged.
- Bumped version from `0.1.0` to `0.2.0` across Cargo/package manifests, lockfiles, installer metadata, documentation, and web preview; regenerated `assets/dmg_background.png` for v0.2.0 (660×440) from scratch from the shared companion template.

## [0.1.0] - 2026-12-29

### Added
- **GitHub star request in About (2026-12-29):** the About window (native + web preview) now carries an E-Ink card under the companion-app links — "Financial support is never expected. A star on GitHub helps more people discover Nufolio and makes a real difference to its development." — with a primary **★ Star Nufolio on GitHub** button opening https://github.com/RustedNewfie/Nufolio (modeled on Vorssaint's About, restyled to the shared E-Ink layout instead of its dark card). New `Translations` fields `about_star_text` + `btn_star_github` in all 44 languages; preview locale snapshot regenerated.
- **Multi-file Open/Open With:** selecting several EPUBs in Finder/Explorer/a Linux file manager (or passing several argv paths, or dropping several EPUBs) opens the first in the current window — through the unsaved-changes guard — and each additional file in a new Nufolio instance/window, instead of ignoring the extras. Spawned instances carry a marker flag so they never spawn further instances; on macOS a bundled app relaunches via `open -n` so each book gets a genuinely separate instance.

### Changed
- **Metadata tags tab replaces the Metadata form and All Tags:** the simple structured **Metadata** form tab is removed; the former **All Tags** tab is renamed **Metadata tags** (all 44 languages, native + web preview) and is now the default view next to **OPF XML**. Rows show Sigil-style human-readable localized labels (Title, Creator, Publisher, Language, Relation, Rights, Date, Series, Title for Sorting, …; `dc:identifier` keeps its raw name as in Sigil, unknown `<meta>` entries show their bare name such as `generator`/`distributor`), with the raw tag (`dc:title`, `meta[calibre:title_sort]`) on hover. Attribute sub-rows stay indented under their element and are labelled File As / Role / Id Attribute / Scheme (standard schemes such as ISBN) / Custom Scheme (e.g. calibre) / Event / XML Language / Refines. Language and MARC role values remain editable raw codes, annotated beside the field (`pl` → Polish, `aut` → Author; unknown codes show no annotation), so saving never rewrites them. The MARC relator list grew from 12 to 35 codes.

### Added
- **About window companion links:** the About dialog (native + web preview) now lists **Companion apps: Nuflow · Nuframe** with links to their GitHub repositories (label in all 44 languages), matching Nuframe. The About window is wider (520pt, was 340pt; web preview likewise 520px) so the "Nufolio - EPUB Metadata & Cover Editor" heading fits on one line and the localized title bar is not truncated.
- **Picker multi-select:** in the Add Metadata and Add Property dialogs, click toggles items (`[x]`); OK adds every checked element/property in one undo step (highlighted item when nothing is checked). Web preview mirrors it.
- **Sigil-style Add Metadata / Add Property in All Tags:** the placeholder "+ Add Dublin Core Entry" button (which only ever added `dc:subject`) is replaced by two picker dialogs with descriptions, translated into all 44 languages (native + web preview). Add Metadata offers Sigil's 28 elements (Author with `opf:role="aut"`, Contributor, Coverage, Creator, Custom Element with name field, Date and Creation/Modification/Publication variants, Description, Format, Identifier ASIN/Custom/DOI/ISBN/ISSN/UUID with prefilled `urn:uuid:`, Language, Publisher, Relation, Rights, Series / Series Index as `calibre:series(_index)`, Source, Subject, Title, Title for Sorting as `calibre:title_sort`, Type). Add Property applies Sigil's 8 properties (Custom Attribute, Custom Scheme, Event, File As, Id Attribute, Role, Scheme, XML Language) to the selected All Tags row; attributes now appear as editable/removable sub-rows under each entry. Double-click in a picker confirms.

### Fixed
- **macOS bundle localizations declared:** the generated `Info.plist` (`scripts/build-universal.sh`) now declares `CFBundleDevelopmentRegion` (`en`) and `CFBundleLocalizations` with all 44 UI language codes (same order as `Language::ALL`). Previously the bundle declared no localizations, so macOS treated it as English-only: system panels could not match the app's languages and Nufolio did not offer a per-app language in System Settings. In-app language detection was already correct (reads `AppleLanguages`) and is unchanged. A source-text test (`macos_bundle_declares_all_ui_localizations`) keeps the plist list in sync with `Language::ALL`.
- **CI repair (2026-12-28, evening):** `package-lock.json` had regressed again to the truncated 0.0.8 lockfile (root 0.0.8, `@vitejs/plugin-react` ^6.1.1 / `vite` ^8.3.0 against `package.json` ^6.4.0 / ^8.4.6), breaking `npm ci` and the version-sync guard; restored the full cross-platform 0.1.0 lockfile. Applied `cargo fmt`, fixed the new 500-chapter test to use `ImageAsset::is_orphan` (it referenced a nonexistent `in_manifest` field, failing MSRV/Coverage and masking behind the fmt failure elsewhere), and restored `egui::Id::unique` for the drop overlay (the refactor had regressed it to the deprecated `Id::new`, which `-D warnings` rejects). The new preview-worker test used a corrupt 1x1 PNG fixture (bad IDAT) and could never pass — replaced with a valid PNG. the IMP-10 unclosed-quote recovery in `find_close_style_tag` still swallowed trailing XHTML (the next quote it found was an attribute quote) — a `</style>` before the closing quote now ends the block unless the quote closes right after it with no markup in between, and the same recovery applies to unclosed CSS comments. README test counts synced to the actual 120 integration tests.
- **CI repair (2026-12-28):** restored `package-lock.json` to the full cross-platform lockfile matching `package.json` 0.1.0 (`@vitejs/plugin-react` 6.4.0, `vite` 8.4.6; root had regressed to 0.0.8 and `npm ci` failed), applied `cargo fmt`, and fixed two borrow errors (E0500) in the Add Metadata/Add Property custom-name validation that formatting failures had masked — validation now re-checks the text as edited in the current frame before Enter/OK/double-click can commit. A UTF-16 OPF whose XML declaration still says `encoding="utf-8"` opens again (detected bytes win over a mismatched supported declaration; truly unsupported encodings are still rejected). `scripts/check-version-sync.sh` now also guards both lockfile root versions (`Cargo.lock`, `package-lock.json`) so this regression fails CI immediately.
- **macOS cold-launch Open With:** WillFinishLaunching observer re-installs the Apple Event handler and injects `application:openFiles:`/`openFile:` into winit's delegate before AppKit decides dispatch; opening an EPUB with Nufolio closed no longer shows "cannot open files in the EPUB publication format".
- **Validation message for dangling unique-identifier:** when the package `unique-identifier` matches no metadata `id`, validation now says exactly that (with the id value) and how to correct it, instead of the opaque "Missing required field: unique-identifier". A one-click **Fix** button next to the message sets `id` on the first `dc:identifier` entry (undoable). All 44 languages; web preview mirrors it.
- **macOS copy/paste:** removed predefined Cut/Copy/Paste/Select All menu items whose AppKit selectors swallowed Cmd+X/C/V/A before egui saw them (copy & paste were dead in All Tags and every other text field). Shortcuts now reach egui directly.
- **Independent column scrolling:** every `ScrollArea` (image list, Metadata, All Tags, OPF XML, log) now has a distinct `id_salt`; previously the left image column and right metadata column shared one scroll state, so scrolling either moved both. Each column now scrolls only under the cursor.
- **Settings language dropdown scrollbar alignment:** language rows now fill the popup width, so the scroll area matches the popup and its scrollbar sits at the right edge instead of floating inside it; the selected-language highlight spans the full row.
- **Windows "Open With" registration:** the Inno Setup installer now registers the `Nufolio.EPUB` ProgID, `.epub` `OpenWithProgids`, and Capabilities/RegisteredApplications entries (optional installer task, on by default), so Explorer offers Nufolio for EPUB files and it appears in Settings > Default apps. The existing default EPUB handler is not changed. Linux already declared `MimeType=application/epub+zip` in the desktop file.
- **macOS "Open With" handler timing:** register the Apple Event handler from `App::new` (after NSApplication launch) instead of before `run_native`; AppKit overwrote the early registration, so Finder opens still showed "cannot open files in the EPUB publication format" despite the declared document type.
- **macOS document type:** also declare `CFBundleTypeExtensions: [epub]` alongside the UTI so LaunchServices matches by extension even with a stale UTI registry.
- **macOS build fix:** enable the `objc2-core-services` feature of `objc2-foundation`; without it `paramDescriptorForKeyword` / `setEventHandler...` are cfg-gated out and the macOS build fails (found on the M5 Mac, CI macOS job never got a runner).
- **macOS "Open With" now works:** the app bundle declares the EPUB document type (`org.idpf.epub-container`, Editor role) in `Info.plist`, so LaunchServices no longer rejects EPUBs with "Nufolio cannot open files in the EPUB publication format". Finder delivers opened files as a `kAEOpenDocuments` Apple Event (not argv), so a macOS-only `NSAppleEventManager` handler (`src/macos_open.rs`, objc2) queues the paths and `App::ui` opens them through the unsaved-changes guard — including opening another EPUB while Nufolio is already running.

### Changed
- **Documentation sync (2026-12-28):** README/USER_GUIDE/SKILL.md now document Open With/file association, picker multi-select, the 44-language Settings picker and Apply semantics, pre-built installation (Gatekeeper/SmartScreen/AppImage/SHA-256) in README, actual test counts (120 integration + 4 unit Rust tests, 48 web-preview tests), and that v0.1.0 is unreleased (latest download v0.0.9); CHANGELOG release dates corrected (0.0.9/0.0.8/0.0.6 dated, 0.0.7/0.0.5/0.0.4 marked skipped); corpus EPUBCheck description synced to the saved-corpus round-trip job.
- Updated `quick-xml` from 0.42 to 0.43 and adapted the OPF writer indent argument to the new `char` API (`Writer::new_with_indent`).
- Bumped version from `0.0.9` to `0.1.0` across Cargo/package manifests, lockfiles, installer metadata, documentation, and web preview; regenerated `assets/dmg_background.png` for v0.1.0 (660×440) from scratch from the shared companion template.
- **Settings window wider by default:** 640pt (was capped at 520pt; web preview modal likewise 640px), so the save-behavior checkbox lines fit on one line without wrapping in Polish and other longer translations.

## [0.0.9] - 2026-12-27

### Added
- README i18n badge (`i18n | 44 languages`, shields.io flat-square), matching the companion apps.
- Web preview editor helpers (`src/preview/editorHelpers.ts`) with 21 tests (`src/preview/__tests__/editorHelpers.test.ts`) covering editor shortcuts, coalesced undo, subtitle/subject sync, Save-As filename validation, drop acceptance, modal stack, and localized preview strings.
- Copy/Copied and defaults-restored labels in all 44 Rust UI languages, plus additional localized web-preview strings (full overrides for Spanish, French, German, and Polish).

### Fixed
- DMG background was broken: the v0.0.9 regeneration patched the subtitle over the v0.0.8 image, leaving a ghost "v0.0.8" line and a misaligned black bar. Regenerated from scratch from the shared companion template (660×440), and fixed the Finder window bounds in `scripts/build-universal.sh` from 660×440 to 660×468 (including title bar, matching Nuflow/Nuframe) so the background is not clipped.
- Security Audit: added `.cargo/audit.toml` ignoring RUSTSEC-2026-0724 (zbus 5.19.0, medium) — zbus is transitive via eframe/accesskit_unix for Linux accessibility and the patched zbus >=6.9.0 is not yet reachable upstream; remove the ignore once it is.
- UI responsiveness, dialog handling, and cancellation flows in the Rust app and web preview: top-modal Escape handling, background UI blocking while a modal or save is active, cancellable cover-preview decoding, save-cancellation state, and responsive/wrapping layouts.
- `package-lock.json` root version regressed to `0.0.8`; restored to `0.0.9` to match `package.json` and `Cargo.toml`.

### Changed
- Bumped version from `0.0.8` to `0.0.9` across Cargo/package manifests, lockfiles, installer metadata, documentation, and web preview; regenerated `assets/dmg_background.png` for v0.0.9 (660×440).

## [0.0.8] - 2026-12-26

### Fixed
- **CI repair (2026-12-26):** applied `cargo fmt` and fixed clippy `type_complexity` on the cached remove-image warnings field by introducing a `CachedRemoveWarnings` type alias.

### Changed
- Bumped version from `0.0.7` to `0.0.8` across Cargo/package manifests, lockfiles, installer metadata, documentation, and web preview; regenerated `assets/dmg_background.png` for v0.0.8 (660×440).

## [0.0.7] - Skipped (never released)

### Fixed
- **CI repair (2026-12-25):** synced `Cargo.lock` root version to `0.0.7`, applied `cargo fmt`, and fixed clippy `unnecessary-to-owned` in save-worker log line.

### Changed
- Bumped application, installer, web preview, and documentation version from `0.0.6` to `0.0.7`.
- Regenerated the DMG installer background for v0.0.7 (660×440).

## [0.0.6] - 2026-12-24

### Added
- **Bundled corpus fixtures + EPUBCheck CI job (companion parity with Nuflow/Nuframe):** `tests/corpus/` now ships 8 public-domain/CC0 EPUB fixtures (a lean subset of Nuflow's corpus: `pl`, `en`, `de`, `el`, `ru`, `hy`, `ka`, `vi` — see `tests/corpus/CORPUS.md` and `tests/corpus/LICENSE-CORPUS.md`), exercised by a new bundled-corpus round-trip test (open, retitle, save, reopen, OCF invariants) alongside the existing synthetic/adversarial/external corpus tests. CI gains an `EPUBCheck (corpus sample)` job mirroring Nuflow's (pinned EPUBCheck 5.4.0 with SHA-256 verification, run on `tests/corpus/pl/pan-tadeusz.epub`).

### Fixed
- **appimagetool 1.9.1 SHA-256 pins (`scripts/build-appimage.sh`):** the pinned digests were those of the rolling `continuous` build, so Linux release jobs failed checksum verification deterministically; replaced with the actual `1.9.1` release digests for `x86_64` and `aarch64` (matching Nuframe).
- **Lazy/streaming entries (NO-04):** opening a book now builds an entry index (path + size) from archive headers and reads only mimetype/container/OPF; entry bytes are read on demand from an immutable temp-file snapshot of the source archive (disk tradeoff instead of RAM copies, so external-change detection and Save-As semantics are unchanged and undo snapshots stay valid across saves). Saving streams entry-by-entry with a progress/cancel callback (cancel leaves the original intact), stores pre-compressed media (JPEG/PNG/WebP/GIF/AVIF/audio/video/fonts) instead of DEFLATE-9'ing it, and keeps DEFLATE level 9 for text/XML/CSS. Header sizes are pre-checked at open and actual sizes re-verified while reading/streaming.
- **Property tests, fuzz targets, coverage (NO-12):** `proptest` properties for the href resolver (never escapes the archive root), percent-decoding, metadata round-trip with XML-special characters, and parser/sniffer panic-freedom; `fuzz/` cargo-fuzz targets for OPF/container parsing, ZIP open, and cover sniffing/validation; an informational coverage CI job (workflow upload pending) and a preview-i18n drift check in CI.
- **Preview i18n generated, unused deps dropped (NO-14):** the web preview's 44-language translations are generated from the Rust source of truth by `scripts/generate-preview-i18n.mjs` (`npm run generate:i18n` / `check:i18n` drift gate); unused `@google/genai`/`express`/`dotenv`/`@types/express` dependencies, the stale duplicate `bun.lock`, and the unused `.env.example` Gemini key file were removed.
- **External-change-safe save (NO-01):** saving over the source file now refuses when it changed on disk since open/last save (length + content hash), resolves symlinked targets so the link survives, preserves original file permissions, and fsyncs the parent directory on Unix.
- **No silent OPF loss (NO-03):** unknown/duplicate package-level sections and unknown manifest children are preserved verbatim, `<link>` is modeled separately from Dublin Core, editing nested metadata warns that its markup will be flattened, and attribute errors propagate instead of dropping attributes.
- **Pre-save validation, repeatable fields, undo (NO-05):** a validation panel flags missing/empty identifier/title/language, duplicate manifest IDs, missing manifest files, and dangling cover pointers, and saving with problems requires explicit confirmation; Metadata fields are repeatable (add/remove values, incl. multiple creators/subjects); an undo stack covers metadata, cover, and image operations.
- **Localized typed errors (NO-08):** the core returns a typed `EpubError` (no `anyhow` in the library API) rendered through 35 new strings in all 44 languages; remove-image and dangling-reference warnings are localized too.
- **Keyboard/accessibility (NO-09):** Cmd/Ctrl+O/S/Shift+S/Z shortcuts plus macOS menu accelerators, associated field labels and accesskit names for icon-only buttons, cover preview alt text, disabled-state contrast raised to ≥4.5:1, and an expandable log panel.
- **Reference counting (NO-10):** image references are extracted in a single pass over XHTML/CSS/NCX/SVG (`href`/`src`/`xlink:href`/`url(...)`, percent-decoded and resolved relative to each document, cached by fingerprint); prose filename mentions and `data-src` no longer count.
- **Container/mimetype robustness (NO-11):** `mimetype` content is validated (missing mimetype warns and is repaired on save), the OPF rootfile is chosen by media type, UTF-16 OPF/container XML is transcoded, and the OPF version is normalized (missing → 3.0, unknown majors rejected).
- **Encapsulation (NO-15):** `EpubBook`/`App` fields are crate-private with accessors, dirty state is managed internally, and one href resolver serves manifest and document references.
- **Imported image validation (NO-02):** image import now caps file size (64 MiB entry / 256 MiB total / 10,000 entries, matching archive limits), sniffs the actual format from magic bytes, requires sniffed type = extension = declared media type, and decodes raster headers under dimension/allocation limits; corrupt, mislabelled, oversized, or `<!ENTITY`-bearing SVG imports are rejected instead of producing books that fail to reopen.
- **Complete image removal (NO-06):** removing an image deletes all manifest items for its path, purges their preserved extra attributes (no resurrection on ID reuse), clears cover pointers, and warns about dangling OPF guide / XHTML / CSS / NCX references.
- **Orphan images can become cover (NO-07):** orphan image rows show an orphan badge plus media type, dimensions, and size, and **Set Cover** now promotes the orphan into the manifest; the image picker and web preview accept the same format set (PNG/JPEG/WebP/GIF/SVG/SVGZ/AVIF).
- **CI/supply-chain pinning (NO-13):** all GitHub Actions pinned to commit SHAs with explicit `toolchain: stable`, a `cargo audit` job added to CI, and Inno Setup pinned to 6.4.3 in the release workflow.
- **Atomic settings + Apply semantics (NO-16):** `settings.cfg` is written via temp file + fsync + rename; Settings gained an **Apply** button (session-only), **Save as default** persists, and closing without Apply/Save reverts to the values from when the dialog opened. New strings translated in all 44 languages.

### Changed
- Bumped application, installer, web preview, and documentation version from `0.0.5` to `0.0.6`.
- Regenerated the DMG installer background for v0.0.6 (660×440).
- Synced the `package-lock.json` root version to `0.0.6` (was still `0.0.4`).
- Raised declared `rust-version` from 1.92 to **1.96** to match the locked dependency floor (`parlance` 0.1.2 requires Rust 1.96; `eframe`/`egui` 0.38.1 require 1.95); README/USER_GUIDE toolchain requirements updated to 1.96+.

## [0.0.5] - Skipped (never released; bumped 2026-12-22)

### Fixed
- **Secure image decoding:** explicit limits on image dimensions and decoder memory allocation prevent resource exhaustion from crafted images (native + web preview), with regression tests (40 total).
- **AppImage tooling pinned:** `scripts/build-appimage.sh` downloads appimagetool 1.9.1 (was the rolling `continuous` build) and verifies its pinned SHA-256 per architecture before running it.
- **Workflow hardening:** CI and release workflows declare least-privilege `permissions: contents: read`; macOS jobs run on `macos-15`.
- Applied `cargo fmt` and synced the README test counts (40).
- Linux CI/release `rust-cache` is now keyed by runner (`key: ${{ matrix.runner }}`); the stale ubuntu-24.04 cache restored on ubuntu-22.04-arm broke `cargo check` (`can't find crate for eframe`).
- Regenerated the DMG installer background for v0.0.5 (660×440).
- Regenerated `Cargo.lock` for 0.0.5 (root package was still 0.0.4, breaking `--locked` CI) and applied `cargo fmt`.
- **Image inventory caching & header-only dimensions (NF-01):** Cached `ImageAsset` inventory on `App` (invalidating only on open, close, add, set-cover, and remove) and switched `decode_dimensions` to `ImageReader::with_guessed_format()?.into_dimensions()` to stop re-decoding all XHTML files and image pixels on every frame.
- **Archive size & entry-count caps (NF-02):** Enforced entry-count (`10,000`), per-entry (`64 MiB`), and total uncompressed (`256 MiB`) limits in both Rust `EpubBook::open` and the web preview (`openEpubFile`).
- **OPF XML parsing hardening (NF-03):** Enforced `<package>` as the sole root element, preserved `Event::CData` and untouched nested metadata XML, replaced raw `<spine>`/`<guide>` string scanning with `quick-xml` byte-span slicing (handling prefixes, closing-tag whitespace, and nesting), and rejected OPFs missing `<spine>`.
- **Archive integrity & path parity (NF-04):** Added `checked_resolve_opf_href` / `checkedResolveOpfHref`; rejected duplicate and case-colliding ZIP entries, non-canonical/duplicate `mimetype` variants, and root-escaping manifest `href`s; added `container.xml` `parsererror` and export path validation in the web preview.
- **Window-close & button-safety guards (NF-09):** Added unsaved-changes confirmation when closing the OS window (`ViewportCommand::CancelClose`), properly disabled header Save/Save As buttons via `ui.add_enabled(has_book, ...)`, and surfaced active-cover and XHTML reference-count warnings in the native remove-image dialog.
- **Release workflow correctness (NF-05):** Wired `--draft`/`--prerelease` flags from `workflow_dispatch` inputs, verified pushed tags match `Cargo.toml`, and extracted only the matching version section from `CHANGELOG.md` for release notes.
- **Linux AppImage baseline (NF-06):** Switched Linux CI and release runners to `ubuntu-22.04` and `ubuntu-22.04-arm` (glibc 2.35) to match the documented Ubuntu 22.04+ / Debian 12+ compatibility target.

### Changed
- Bumped application, installer, web preview, and documentation version from `0.0.4` to `0.0.5`.

## [0.0.4] - Skipped (never released; bumped 2026-12-22)

### Added
- README banner (`assets/banner.png`), centered section links, and shields.io badges (CI, release, downloads, license, Rust, platforms).
- **Nightly macOS builds & release promotion:** `.github/workflows/nightly-macos.yml` builds the 3 macOS DMGs nightly at 02:30 UTC (macOS only) and stores them as a non-public artifact `nightly-macos-<version>-<sha>` with 30-day retention. Dispatching `release.yml` with `macos_run_id` set to a nightly run promotes those DMGs into the release (after verifying the nightly `head_sha` matches the current commit) instead of rebuilding on a macOS runner; Windows/Linux are still built in the release run. Promotion requires the identical commit within the 30-day window, so any new commit on `main` needs a fresh nightly first.
- **Dependabot patch auto-merge & branch protection:** `.github/workflows/dependabot-auto-merge.yml` auto-merges (squash) Dependabot **patch** updates once CI is green; minor/major updates remain manual. Branch protection on `main` requires the Windows, Linux, and web-preview checks (macOS deliberately not required, as free macOS runners can be cancelled in queue), and "Allow auto-merge" plus automatic head-branch deletion are enabled.
- Repository About description, website link, topics, and social preview image (README banner) set on GitHub.

### Fixed
- USER_GUIDE now has an Installation & Launching section (macOS Gatekeeper on macOS 15+: Privacy & Security → Open Anyway, or `xattr -dr com.apple.quarantine`; Windows SmartScreen; Linux AppImage `chmod +x`), matching Nuflow/Nuframe.
- DMG installer background unified to 660×440 (was 660×468) with the DMG window height adjusted in `scripts/build-universal.sh`, matching Nuflow/Nuframe.
- Documentation synced with the current state: macOS jobs use the `macos-15` runner, About dialog description corrected, README repository tree lists `assets/banner.png`, SKILL.md verification commands use `--locked`.
- All Tags rows now show the meta name/property (e.g. `meta[calibre:series]`) instead of a bare `meta`, labels align in a fixed column, and value fields stretch to the panel width.
- About dialog slimmed down: removed the redundant icons-credit and Sigil spec-reference rows.
- Metadata field labels, All Tags add-entry button, cover badge, remove-image prompt, and all console/log messages are now translated in all 44 languages; long file names in the header truncate with an ellipsis instead of sliding under the buttons.
- Cover panel no longer clips the image list buttons under the status bar: cover height now adapts to the panel height and the image list uses the remaining space.
- Fixed untranslated UI strings: drop hint, status bar, Settings save-behavior checkboxes, About description/spec reference, and the no-image label now go through the 44-language translation table instead of hardcoded English.

### Changed
- DMG installer background redesigned to match Nuflow (black header with name/version, icon frames, drag instruction); it shows the version, so regenerate it on every version bump.
- CI and release workflows now run `cargo check/test/clippy --locked`, so a stale `Cargo.lock` fails fast instead of silently resolving newer dependencies.
- Bumped application, installer, web preview, and documentation version from `0.0.3` to `0.0.4` after the v0.0.3 release (new app icon, README aligned with Nuflow).

## [0.0.3] - 2026-12-20

### Changed
- README: added the same `## Author` section as Nuflow (website, contact, sign-off).
- README: aligned structure and tone with the companion [Nuflow](https://github.com/RustedNewfie/Nuflow) README (Metadata and cover handling, Requirements and building, Unit and regression tests, Safety and known limitations, and Repository structure sections; updated Newfoundland magnifying-glass icon description); no information removed.
- Bumped application, installer, web preview, and documentation version from `0.0.2` to `0.0.3`.
- **New app icon:** monochrome woodcut Newfoundland dog inspecting a book tag with a magnifying glass (modeled on the author's own dog), replacing `assets/icon.png`, the 7-resolution Windows `assets/icon.ico`, and `public/icon.png`; part of a matching icon pair with Nuflow.

## [0.0.2] - 2026-12-20

### Added
- **Linux `.AppImage` builds (`x86_64` and `aarch64`)**: added `scripts/build-appimage.sh`, XDG `.desktop` and AppStream `.metainfo.xml` metadata under `installer/linux/`, native `ubuntu-24.04` / `ubuntu-24.04-arm` matrix jobs in `.github/workflows/ci.yml` and `.github/workflows/release.yml`, and version-sync checks in `scripts/check-version-sync.sh`.

### Changed
- Bumped application, installer, web preview, and documentation version from `0.0.1` to `0.0.2`.
- Includes 44-language editor/File-menu localization, unsaved-changes confirmation prompts, modularized web preview panels, EPUB corpus tests (`tests/corpus_tests.rs`), `quick-xml 0.42` migration, and CI build fixes.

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
- **Dependabot** (`.github/dependabot.yml`): weekly update PRs for Cargo, npm, and GitHub Actions, mirroring Nuflow.

### Fixed
- **CI build**: updated the GUI to the egui 0.38 unified `Panel` API (`Panel::top`/`bottom`, `show` instead of deprecated `show_inside`), `DroppedFile::path()` method call, zip 9.9 `ZipFile::name()` returning `Result<Cow<str>>`, and quick-xml 0.41 text/attribute decoding (`escape::unescape` over `xml10_content()`, `normalized_value(XmlVersion::Implicit1_0)` instead of deprecated `unescape_value()`). Fixed a raw-string delimiter collision in `tests/metadata_tests.rs` (`"#t1"` terminated the `r#"..."#` literal) and muda 0.22 `MenuEvent::set_event_handler` now takes `Option<Arc<dyn Fn(MenuEvent) + Send + Sync>>` (macOS-only compile error), removed the unused `regex` dependency and unused `image_resizer` icon texture.
- **Lockfiles**: added `Cargo.lock` and `package-lock.json` so CI (`npm ci`, reproducible Rust builds) can run; `package.json` name/version synced to `nufolio-epub-editor` / `0.0.1`, unused `esbuild` devDependency removed (its `^0.25.0` range conflicted with vite 8's peer range and blocked lockfile generation), and `target/` added to `.gitignore`.
- **Code audit & hardening**: removed 5 unreferenced bundled Lucide PNGs (`clean`, `ebook_converter`, `image_converter`, `image_resizer`, `sparkles`), reused `APP_NAME` and localized `menu_edit`, deduplicated app icon decoding and OPF `Start`/`Empty` parsing, capped ZIP entry preallocation (`4 MB`), made `EpubBook::save_to` stage OPF/entries atomically before persisting, rejected empty images and nonexistent removals, made `extract_section` comment-aware and safe for self-closing/prefixed tags, made XHTML reference matching case-insensitive and boundary-aware (including orphan images), preserved cover preview aspect ratio and cleared stale textures on decode failure, surfaced settings/cover/remove errors to the log console, modularized `App::ui` into panel helpers, fixed `dc:creator` ID attachment on `file-as` edits and post-save `dcterms:modified` sync in the web preview, and expanded unit/integration tests across all test modules.
- **44-language editor/menu localization & unsaved-changes guards**: extended all 44 locales in both `src/i18n/mod.rs` and `src/preview/i18n.ts` with 20 editor, File menu, tab, and dialog strings; added `Close Book` and inline E-Ink **Unsaved Changes** confirmation dialogs (`Save` / `Discard Changes` / `Cancel`) before opening another file or closing a dirty book in both Rust and the web preview.
- **Modular web preview & corpus test suite**: split `EInkEditorPreview.tsx` into `themeTokens.ts`, `CoverPanel.tsx`, `MetadataPanel.tsx`, and `EditorModals.tsx`; added `tests/corpus_tests.rs` with built-in synthetic EPUB 2/3 & adversarial corpora plus an optional non-destructive `NUFOLIO_CORPUS_DIR` runner matching Nuflow's corpus workflow.
- **CI after hardening commit**: applied `cargo fmt`, fixed the `qname`/`local_name` borrow error in OPF parsing, replaced deprecated egui `size_vec2()` with `resolution_vec2()`, made `parse_opf_document` reject unclosed/mismatched elements, and resolved quick-xml `GeneralRef` events so entities in metadata values (`&amp;`, `&lt;`, numeric refs) are preserved.
- **quick-xml 0.42**: migrated OPF/container parsing to the 0.42 API (`QName`/`LocalName`/attribute keys are `&str` via `as_ref()`, `xml10_content()` returns `Cow<str>` directly); supersedes Dependabot PR #4, which was stuck on an old base.
