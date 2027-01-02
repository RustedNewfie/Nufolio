# Nufolio User Guide (`v0.4.0` in development — latest published download is v0.3.0; pre-built artifact names below carry `0.3.0`, building from source produces `0.4.0` names)

Welcome to **Nufolio - EPUB Metadata & Cover Editor**, a focused single-book editor modeled on Sigil's EPUB 2 & 3 metadata standards and Nuflow's crisp monochrome E-Ink interface.

## 1. Installation & Launching (macOS, Windows & Linux)

### macOS — Option A: Homebrew (recommended)
Install with Homebrew:

```sh
brew install --cask rustednewfie/tap/nufolio
```

This installs **Nufolio.app** into **Applications** and there is no Gatekeeper prompt on first launch. Disclosure: the app is ad-hoc signed and not notarized; the cask strips the `com.apple.quarantine` attribute after installation, which is why macOS does not block the first launch. Only install this way if you trust this tap and the release artifacts it downloads. Update later with `brew upgrade --cask nufolio`.

### macOS — Option B: Pre-Built `.dmg` Installer (alternative)
Open `Nufolio-0.3.0-universal.dmg` (Apple Silicon + Intel), `Nufolio-0.3.0-apple-silicon.dmg`, or `Nufolio-0.3.0-intel.dmg` and drag **Nufolio.app** into **Applications**.

The app is ad-hoc signed, so Gatekeeper may block the first launch. On macOS 15+ the old right-click → **Open** shortcut no longer bypasses Gatekeeper; instead open **System Settings → Privacy & Security** and click **Open Anyway** next to the Nufolio message, or run `xattr -dr com.apple.quarantine /Applications/Nufolio.app` in Terminal.

### macOS — Option C: Building from Source
Requires Rust **1.96+** ([rustup.rs](https://rustup.rs)) and the Xcode Command Line Tools (`xcode-select --install`):

```sh
git clone https://github.com/RustedNewfie/Nufolio.git
cd Nufolio
cargo run --release
```

### Windows 11 / 10 (x64) — Option A: Standard Setup `.exe` Installer
Run `Nufolio-0.3.0-windows-x64-setup.exe` (Inno Setup). The installer is unsigned, so SmartScreen may warn on first launch — click **More info** → **Run anyway**.

### Windows 11 / 10 (x64) — Option B: Portable `.zip`
Extract `Nufolio-0.3.0-windows-x64-portable.zip` anywhere and launch the executable; no installation required.

### Windows 11 / 10 (x64) — Option C: Building from Source
Requires Rust **1.96+** (`x86_64-pc-windows-msvc`) and Visual Studio Build Tools ("Desktop development with C++"):

```powershell
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/build-windows.ps1
```

### Linux (`x86_64` & `aarch64`) — Option A: Pre-Built `.AppImage`
Make `Nufolio-0.3.0-linux-x86_64.AppImage` or `Nufolio-0.3.0-linux-aarch64.AppImage` executable (`chmod +x`) and launch it.

### Linux (`x86_64` & `aarch64`) — Option B: Building from Source
Requires Rust **1.96+** and the system development libraries `libgtk-3-dev`, `libxkbcommon-dev`, `pkg-config`, `desktop-file-utils`, and `file`:

```sh
bash scripts/build-appimage.sh
```

Verify downloads against the per-file `*.sha256` checksum or `SHA256SUMS.txt` published with each release (15 files per release: 7 binaries + 7 per-file checksums + `SHA256SUMS.txt`).

## 2. Opening an EPUB

Nufolio edits **one `.epub` file at a time**:
- Click **Open EPUB** in the top toolbar (or on the empty drop screen),
- Drag and drop an `.epub` file directly onto the Nufolio window, or
- Use the operating system's **Open With** entry for an `.epub` file (Finder on macOS, Explorer on Windows — registered by the installer as an optional task, on by default, without changing your existing default EPUB handler — or your Linux file manager). This also works when Nufolio is not yet running, and opening another EPUB while it is running goes through the same unsaved-changes warning. Selecting **several** EPUBs and choosing Open/Open With opens the first in the current window and every additional file in its own Nufolio instance (separate window per book); the same applies to dropping several EPUBs onto the window.

Opening runs in the background with a cancelable progress dialog, so even large, image-heavy books do not freeze the window. If the book is DRM/encryption-protected or has obfuscated fonts, Nufolio warns on open and blocks saves or edits that could corrupt it (a book with only obfuscated fonts can still be saved as long as you do not change `dc:identifier`).

If you have unsaved edits in the currently open book, Nufolio warns before replacing them.

## 3. Editing Cover Artwork & Embedded Images

The left panel displays the **Cover Preview** alongside every image inside the EPUB (both manifest-listed images and orphan image files):

- **Preview any image**: Click an image row in the list to inspect its preview, pixel dimensions, archive path, and file size.
- **Set as Cover**: Click **Set Cover** on any image (manifest or orphan; orphans are promoted into the manifest first) to designate it as the book cover. Each row shows the media type, dimensions, and file size, and orphan files carry an orphan badge:
  - In **EPUB 3**, Nufolio updates `properties="cover-image"` on the manifest item (removing it from the previous cover).
  - In **EPUB 2** (or in EPUB 3 when **Write EPUB 2 `<meta name="cover">` fallback** is enabled in Settings), Nufolio also writes `<meta name="cover" content="..."/>`.
- **Add Image**: Click **Add Image** to import a PNG, JPEG, WebP, GIF, SVG, SVGZ, or AVIF file into the archive with a unique manifest ID and path. Note: `.svgz` imports perform gzip header validation (magic bytes, DEFLATE method, and minimum RFC 1952 frame size) without decompressing the inner SVG XML; inspect untrusted compressed SVGs before importing.
- **Remove Image**: Click **Remove** on any image row. If the image is currently the active cover, Nufolio clears cover pointers cleanly. If XHTML chapters reference the image, Nufolio displays a reference count warning so you can confirm before deleting.

## 4. Editing Metadata (Sigil-Style)

The right panel offers two synchronized views. A **Validation** panel above the editor flags missing/empty identifier, title, or language, duplicate manifest IDs, missing manifest files, and dangling cover pointers, and a package `unique-identifier` that matches no metadata `id` (that message explains the mismatch and offers a one-click **Fix** button that sets the `id` on the first `dc:identifier`); saving with validation problems asks for confirmation first. **Undo** (toolbar or Cmd/Ctrl+Z) reverts metadata, cover, and image changes.

1. **Metadata tags** (default): Ordered table of every `<dc:*>` and `<meta>` entry inside `content.opf` with Sigil-style human-readable labels (Title, Creator, Publisher, Language, Relation, Rights, Date, …; `dc:identifier` keeps its raw name, unknown `<meta>` entries show their bare name such as `generator`), allowing you to add, edit, reorder, or delete individual tags while preserving unknown third-party metadata. Hover a label to see the raw tag (e.g. `dc:title`, `meta[calibre:title_sort]`). Language and MARC role codes stay editable as raw codes and are annotated next to the field (`pl` → Polish, `aut` → Author). **Add Metadata** opens a Sigil-style picker (28 elements with descriptions: Author, identifiers by scheme, Series, Title for Sorting, Custom Element, …); select a row and use **Add Property** (8 properties) to attach attributes such as Role, File As, Event, Scheme, Id or XML Language. In both pickers, clicking toggles items for **multi-select** (`[x]`); **OK** adds every checked element/property in one undo step (or just the highlighted item when nothing is checked), and double-click confirms. Attributes appear as indented editable sub-rows under each entry (e.g. a creator's File As and Role, an identifier's Id Attribute and Scheme/Custom Scheme).
2. **OPF XML**: Read-only live XML preview showing the exact serialized `<metadata>` and `<manifest>` that will be written on save, with a **Copy** button for the XML text.

## 5. Saving & Maximum Compression

- **Save** *(default)*: Safely writes to a temporary file alongside the original EPUB and atomically replaces the original file. If the file changed on disk since it was opened, Save refuses instead of overwriting the external edit (use **Save As** to write elsewhere). Saving through a symlink updates the real file and keeps the link; original file permissions are preserved.
- **Save As**: Opens a file dialog so you can choose a new target filename and folder.
- **Shortcuts**: Cmd/Ctrl+O open, Cmd/Ctrl+S save, Cmd/Ctrl+Shift+S save as, Cmd/Ctrl+Z undo. **Escape** closes the topmost dialog. The status log at the bottom can be expanded with **Show log**.

On every save, Nufolio writes `mimetype` **first and uncompressed (`Stored`)** per the EPUB OCF specification, then stores pre-compressed media as-is and compresses every remaining file at **DEFLATE level 9 (maximum compression)**; entries are streamed from an on-disk snapshot, so large books are not held in RAM. It logs the before/after file size difference.

## 6. Settings & Themes

Open **Settings** from the toolbar (or `Nufolio → Settings…` on macOS):
- Pick the **interface language** from the dropdown of all 44 languages (native-script names with painted vector flags); the choice is persisted in `settings.cfg` and the macOS menu refreshes live.
- Switch live between **Paper (Light)** and **Inverted (Dark)**. Image thumbnails load in the background (bounded queue/cache, so large image inventories cannot grow memory without limit), so the window stays responsive while they appear.
- Toggle automatic **`dcterms:modified`** UTC timestamp updates on save (EPUB 3).
- Toggle **EPUB 2 `<meta name="cover">` fallback** for EPUB 3 compatibility.
- Click **Apply** to use the settings for this session only, **Save Default** to persist them in `settings.cfg`, or reset to the defaults from the same dialog; closing the dialog without Apply/Save Default reverts to the values from when it opened.

The **About** dialog shows the version, website, e-mail, icon/spec credits, links to the companion apps **Nuflow** and **Nuframe**, and a GitHub star request: financial support is never expected — a star helps more people discover Nufolio, and the **★ Star Nufolio on GitHub** button opens the repository.

Large books stay responsive: undo history shares state instead of copying the whole book per edit, the cover-image list and metadata list only render the rows on screen, and opening many files at once spawns at most 16 extra Nufolio windows — any further files are skipped with a warning in the log. Oversized images may show no thumbnail (decode limits protect memory) while remaining untouched in the book.

Saving preserves more of your book's OPF exactly as it was: `<manifest>` attributes, comments and processing instructions, and metadata values including their original spacing. Unknown settings in `settings.cfg` are kept when Nufolio rewrites the file, and a symlinked `settings.cfg` keeps pointing at the same target. If a save is cancelled or fails, any folders Nufolio created for the destination are removed again. One residual limitation: on filesystems without compare-and-swap rename there is a tiny window between the final external-change check and the atomic replace where another program could modify the file and be overwritten; Nufolio narrows this window but cannot eliminate it portably. The web preview is a convenience build and is not authoritative — the desktop app is the reference for validation and save behaviour.
