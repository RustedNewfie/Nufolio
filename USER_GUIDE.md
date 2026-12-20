# Nufolio User Guide (`v0.0.4`)

Welcome to **Nufolio - EPUB Metadata & Cover Editor**, a focused single-book editor modeled on Sigil's EPUB 2 & 3 metadata standards and Nuflow's crisp monochrome E-Ink interface.

## 1. Opening an EPUB

Nufolio edits **one `.epub` file at a time**:
- Click **Open EPUB** in the top toolbar (or on the empty drop screen), or
- Drag and drop an `.epub` file directly onto the Nufolio window.

If you have unsaved edits in the currently open book, Nufolio warns before replacing them.

## 2. Editing Cover Artwork & Embedded Images

The left panel displays the **Cover Preview** alongside every image inside the EPUB (both manifest-listed images and orphan image files):

- **Preview any image**: Click an image row in the list to inspect its preview, pixel dimensions, archive path, and file size.
- **Set as Cover**: Click **Set Cover** on any manifest image to designate it as the book cover:
  - In **EPUB 3**, Nufolio updates `properties="cover-image"` on the manifest item (removing it from the previous cover).
  - In **EPUB 2** (or in EPUB 3 when **Write EPUB 2 `<meta name="cover">` fallback** is enabled in Settings), Nufolio also writes `<meta name="cover" content="..."/>`.
- **Add Image**: Click **Add Image** to import a PNG, JPEG, WebP, GIF, or SVG file into the archive with a unique manifest ID and path.
- **Remove Image**: Click **Remove** on any image row. If the image is currently the active cover, Nufolio clears cover pointers cleanly. If XHTML chapters reference the image, Nufolio displays a reference count warning so you can confirm before deleting.

## 3. Editing Metadata (Sigil-Style)

The right panel offers three synchronized views:

1. **Metadata**: Structured form for core Dublin Core elements (Title, Subtitle, Author with MARC relator role & file-as, Language, Identifier / ISBN / UUID, Publisher, Publication Date, Series / Collection, Subjects, Rights, Description) and EPUB 3 `dcterms:modified`.
2. **All Tags**: Ordered raw table of every `<dc:*>` and `<meta>` entry inside `content.opf`, allowing you to add, edit, reorder, or delete individual tags while preserving unknown third-party metadata.
3. **OPF XML**: Read-only live XML preview showing the exact serialized `<metadata>` and `<manifest>` that will be written on save.

## 4. Saving & Maximum Compression

- **Save** *(default)*: Safely writes to a temporary file alongside the original EPUB and atomically replaces the original file.
- **Save As**: Opens a file dialog so you can choose a new target filename and folder.

On every save, Nufolio writes `mimetype` **first and uncompressed (`Stored`)** per the EPUB OCF specification, then compresses every remaining file at **DEFLATE level 9 (maximum compression)** and logs the before/after file size difference.

## 5. Settings & Themes

Open **Settings** from the toolbar (or `Nufolio → Settings…` on macOS):
- Switch live between **Paper (Light)** and **Inverted (Dark)**.
- Toggle automatic **`dcterms:modified`** UTC timestamp updates on save (EPUB 3).
- Toggle **EPUB 2 `<meta name="cover">` fallback** for EPUB 3 compatibility.
- Click **Save Default** to persist settings in `settings.cfg`.
