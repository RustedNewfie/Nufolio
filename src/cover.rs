use crate::{
    error::{EpubError, Result},
    metadata::OpfDocument,
    types::{mime_for_image_path, resolve_archive_href, resolve_opf_href, ImageAsset},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// Collects every image file in the EPUB (manifest images + any orphan image files in the archive),
/// measures dimensions, checks active cover status, and counts XHTML references.
pub fn build_image_inventory(
    opf_path: &str,
    opf: &OpfDocument,
    entries: &BTreeMap<String, Vec<u8>>,
) -> Vec<ImageAsset> {
    let sizes: BTreeMap<String, u64> = entries
        .iter()
        .map(|(path, data)| (path.clone(), data.len() as u64))
        .collect();
    build_image_inventory_lazy(opf_path, opf, &sizes, &|path| entries.get(path).cloned())
}

/// Lazy inventory (NO-04): sizes come from the entry index; bytes are
/// read on demand only for referencing documents and image headers,
/// one entry at a time.
pub fn build_image_inventory_lazy(
    opf_path: &str,
    opf: &OpfDocument,
    sizes: &BTreeMap<String, u64>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Vec<ImageAsset> {
    let cover_id = opf.active_cover_id();
    // NO-10: one pass over referencing documents, not one rescan per image.
    let references = ReferenceIndex::build_lazy(sizes.keys().map(String::as_str), read);

    let mut seen_paths = BTreeSet::new();
    let mut assets = Vec::new();

    for item in &opf.manifest {
        if !item.is_image() {
            continue;
        }
        let archive_path = resolve_opf_href(opf_path, &item.href);
        seen_paths.insert(archive_path.clone());
        let size_bytes = sizes.get(&archive_path).copied().unwrap_or(0) as usize;
        let dimensions = read(&archive_path).and_then(|d| decode_dimensions(&d));
        let xhtml_refs = references.count_for(&archive_path);

        assets.push(ImageAsset {
            id: item.id.clone(),
            href: item.href.clone(),
            archive_path,
            media_type: item.media_type.clone(),
            size_bytes,
            dimensions,
            is_cover: cover_id.as_deref() == Some(item.id.as_str()),
            is_orphan: false,
            xhtml_refs,
        });
    }

    for (path, size) in sizes {
        if seen_paths.contains(path) {
            continue;
        }
        let Some(mime) = mime_for_image_path(Path::new(path)) else {
            continue;
        };
        let xhtml_refs = references.count_for(path);
        assets.push(ImageAsset {
            id: "(orphan)".into(),
            href: path.clone(),
            archive_path: path.clone(),
            media_type: mime.to_string(),
            size_bytes: *size as usize,
            dimensions: read(path).and_then(|d| decode_dimensions(&d)),
            is_cover: false,
            is_orphan: true,
            xhtml_refs,
        });
    }

    assets.sort_by(|a, b| {
        b.is_cover
            .cmp(&a.is_cover)
            .then(a.archive_path.cmp(&b.archive_path))
    });
    assets
}

fn is_referencing_doc(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".xhtml", ".html", ".htm", ".css", ".ncx", ".svg"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Extracts archive paths referenced by one document (NO-10): `href`/`src`/
/// `xlink:href` attributes and CSS `url(...)`, percent-decoded and resolved
/// relative to the document through the single href resolver. External,
/// fragment-only, and root-escaping references are ignored; mere filename
/// mentions in text do not count.
pub fn extract_document_references(doc_path: &str, text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out: Vec<String> = Vec::new();
    let push_ref = |raw: &str, out: &mut Vec<String>| {
        let raw = raw.trim().trim_matches(|c| c == '"' || c == '\'');
        if raw.is_empty()
            || raw.starts_with('#')
            || raw.contains("://")
            || raw.starts_with("data:")
            || raw.starts_with("mailto:")
        {
            return;
        }
        if let Some(resolved) = resolve_archive_href(doc_path, raw) {
            if !out.contains(&resolved) {
                out.push(resolved);
            }
        }
    };
    for attr in ["xlink:href", "href", "src"] {
        let mut from = 0usize;
        while let Some(rel) = lower[from..].find(attr) {
            let start = from + rel;
            let after = start + attr.len();
            // Attribute name must not be part of a longer name (data-src).
            let prev_ok = start == 0
                || !matches!(bytes[start - 1], b'-' | b'_' | b':')
                    && !bytes[start - 1].is_ascii_alphanumeric();
            let mut idx = after;
            while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
                idx += 1;
            }
            if prev_ok && idx < bytes.len() && bytes[idx] == b'=' {
                idx += 1;
                while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
                    idx += 1;
                }
                if idx < bytes.len() && (bytes[idx] == b'"' || bytes[idx] == b'\'') {
                    let quote = bytes[idx];
                    let val_start = idx + 1;
                    if let Some(end_rel) = text[val_start..].find(quote as char) {
                        push_ref(&text[val_start..val_start + end_rel], &mut out);
                    }
                } else {
                    let val_start = idx;
                    while idx < bytes.len()
                        && !bytes[idx].is_ascii_whitespace()
                        && bytes[idx] != b'>'
                    {
                        idx += 1;
                    }
                    push_ref(&text[val_start..idx], &mut out);
                }
            }
            from = after;
        }
    }
    let mut from = 0usize;
    while let Some(rel) = lower[from..].find("url(") {
        let start = from + rel + 4;
        if let Some(end_rel) = text[start..].find(')') {
            push_ref(&text[start..start + end_rel], &mut out);
        }
        from = start;
    }
    out
}

/// Document-reference counts per archive path, built in a single pass over
/// referencing documents (NO-10).
#[derive(Clone, Debug, Default)]
pub struct ReferenceIndex {
    counts: BTreeMap<String, usize>,
}

impl ReferenceIndex {
    pub fn build(entries: &BTreeMap<String, Vec<u8>>) -> Self {
        Self::build_lazy(entries.keys().map(String::as_str), &|path| {
            entries.get(path).cloned()
        })
    }

    /// Lazy variant (NO-04): referencing documents are read one at a
    /// time through `read`; nothing else is materialized.
    pub fn build_lazy<'a>(
        paths: impl Iterator<Item = &'a str>,
        read: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Self {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for path in paths {
            if !is_referencing_doc(path) {
                continue;
            }
            let Some(data) = read(path) else { continue };
            let text = String::from_utf8_lossy(&data);
            for target in extract_document_references(path, &text) {
                *counts.entry(target).or_insert(0) += 1;
            }
        }
        Self { counts }
    }

    pub fn count_for(&self, archive_path: &str) -> usize {
        self.counts.get(archive_path).copied().unwrap_or(0)
    }
}

/// Cache for [`ReferenceIndex`] keyed by a fingerprint of the referencing
/// documents, so repeated inventory builds do not rescan (NO-10).
#[derive(Clone, Debug, Default)]
pub struct ReferenceCache {
    fingerprint: u64,
    index: Option<ReferenceIndex>,
}

impl ReferenceCache {
    pub fn get_or_build(&mut self, entries: &BTreeMap<String, Vec<u8>>) -> &ReferenceIndex {
        let fingerprint = entries_fingerprint(entries);
        if self.index.is_none() || self.fingerprint != fingerprint {
            self.index = Some(ReferenceIndex::build(entries));
            self.fingerprint = fingerprint;
        }
        self.index.as_ref().expect("index just built")
    }
}

fn entries_fingerprint(entries: &BTreeMap<String, Vec<u8>>) -> u64 {
    // FNV-1a over referencing-document paths and bytes.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for (path, data) in entries {
        if is_referencing_doc(path) {
            mix(path.as_bytes());
            mix(&data.len().to_le_bytes());
            mix(data);
        }
    }
    hash
}

pub const MAX_IMAGE_DIMENSION: u32 = 16_384;
pub const MAX_IMAGE_ALLOC_BYTES: u64 = 128 * 1024 * 1024;

pub fn preview_image_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC_BYTES);
    limits
}

fn decode_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.limits(preview_image_limits());
    reader.into_dimensions().ok()
}

fn sanitize_segment(raw: &str, allow_dot: bool) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || (allow_dot && c == '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Computes a collision-free `(href, archive_path)` inside the EPUB's image folder.
pub fn next_unique_image_location(
    opf_path: &str,
    opf: &OpfDocument,
    entries: &BTreeMap<String, Vec<u8>>,
    raw_name: &str,
) -> (String, String) {
    let paths: BTreeSet<String> = entries.keys().cloned().collect();
    next_unique_image_location_paths(opf_path, opf, &paths, raw_name)
}

/// Paths-only variant (NO-04): collision check needs the index, not bytes.
pub fn next_unique_image_location_paths(
    opf_path: &str,
    opf: &OpfDocument,
    existing_paths: &BTreeSet<String>,
    raw_name: &str,
) -> (String, String) {
    let sanitized = sanitize_segment(raw_name, true);
    let (raw_stem, raw_ext) = match sanitized.rsplit_once('.') {
        Some((s, e)) => (s, e.to_ascii_lowercase()),
        None => (sanitized.as_str(), "png".into()),
    };
    let stem = if raw_stem.trim_matches('_').is_empty() {
        "image"
    } else {
        raw_stem
    };
    let ext = if raw_ext.is_empty() {
        "png".to_string()
    } else {
        raw_ext
    };

    let image_dir = opf
        .manifest
        .iter()
        .find(|i| i.is_image())
        .and_then(|i| i.href.rsplit_once('/').map(|(d, _)| d.to_string()))
        .unwrap_or_else(|| "images".to_string());

    let existing_lower: BTreeSet<String> = existing_paths
        .iter()
        .map(|k| k.to_ascii_lowercase())
        .collect();
    let mut attempt = 0usize;
    loop {
        let candidate_name = if attempt == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{attempt}.{ext}")
        };
        let href = if image_dir.is_empty() {
            candidate_name
        } else {
            format!("{image_dir}/{candidate_name}")
        };
        let archive_path = resolve_opf_href(opf_path, &href);
        if !existing_lower.contains(&archive_path.to_ascii_lowercase()) {
            return (href, archive_path);
        }
        attempt += 1;
    }
}

/// Generates a unique XML-safe manifest ID for an imported image.
pub fn next_unique_manifest_id(opf: &OpfDocument, raw_name: &str) -> String {
    let stem = raw_name
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(raw_name);
    let sanitized = sanitize_segment(stem, false);
    let base = if sanitized.trim_matches('_').is_empty() {
        "image".to_string()
    } else {
        sanitized
    };
    let prefix = if base.starts_with(|c: char| c.is_ascii_alphabetic()) {
        base
    } else {
        format!("img_{base}")
    };

    let mut attempt = 0usize;
    loop {
        let candidate = if attempt == 0 {
            prefix.clone()
        } else {
            format!("{prefix}_{attempt}")
        };
        if !opf.manifest.iter().any(|i| i.id == candidate) {
            return candidate;
        }
        attempt += 1;
    }
}

/// Sniffs the actual image format from magic bytes (NO-02). Returns the
/// canonical media type, or `None` when the bytes match no supported format.
pub fn sniff_image_media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if brand == b"avif" || brand == b"avis" {
            return Some("image/avif");
        }
    }
    if bytes.starts_with(&[0x1F, 0x8B]) {
        // Gzipped SVG (.svgz); caller checks the extension matches.
        return Some("image/svg+xml");
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let head = text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .chars()
        .take(4096)
        .collect::<String>()
        .to_ascii_lowercase();
    if head.contains("<svg") {
        return Some("image/svg+xml");
    }
    None
}

fn avif_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    // ispe box: size(4) "ispe" version/flags(4) width(4) height(4)
    let pos = bytes.windows(4).position(|w| w == b"ispe")?;
    let w = u32::from_be_bytes(bytes.get(pos + 8..pos + 12)?.try_into().ok()?);
    let h = u32::from_be_bytes(bytes.get(pos + 12..pos + 16)?.try_into().ok()?);
    Some((w, h))
}

/// Validates imported image bytes against the declared media type (NO-02):
/// sniffed format must match, raster headers must decode within the preview
/// dimension/allocation limits, SVG must be plain UTF-8 without entities.
pub fn validate_imported_image(media_type: &str, bytes: &[u8]) -> Result<()> {
    let sniffed = sniff_image_media_type(bytes)
        .ok_or_else(|| EpubError::image_rejected("Unrecognized or corrupt image data"))?;
    if sniffed != media_type {
        return Err(EpubError::image_rejected(format!(
            "Image content ({sniffed}) does not match declared type ({media_type})"
        )));
    }
    match media_type {
        "image/svg+xml" => {
            if bytes.starts_with(&[0x1F, 0x8B]) {
                return Ok(()); // .svgz, gzip header verified by sniff
            }
            let text = std::str::from_utf8(bytes)
                .map_err(|_| EpubError::image_rejected("SVG image is not valid UTF-8"))?;
            if text.to_ascii_lowercase().contains("<!entity") {
                return Err(EpubError::image_rejected(
                    "SVG image with <!ENTITY declarations is not accepted",
                ));
            }
            Ok(())
        }
        "image/avif" => {
            if let Some((w, h)) = avif_dimensions(bytes) {
                if w == 0 || h == 0 || w > MAX_IMAGE_DIMENSION || h > MAX_IMAGE_DIMENSION {
                    return Err(EpubError::image_rejected(format!(
                        "AVIF dimensions {w}x{h} exceed limit {MAX_IMAGE_DIMENSION}"
                    )));
                }
            }
            Ok(())
        }
        _ => {
            let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()
                .map_err(|e| EpubError::image_rejected(format!("Corrupt image header: {e}")))?;
            reader.limits(preview_image_limits());
            let (w, h) = reader.into_dimensions().map_err(|e| {
                EpubError::image_rejected(format!("Corrupt or oversized image header: {e}"))
            })?;
            if w == 0 || h == 0 || w > MAX_IMAGE_DIMENSION || h > MAX_IMAGE_DIMENSION {
                return Err(EpubError::image_rejected(format!(
                    "Image dimensions {w}x{h} exceed limit {MAX_IMAGE_DIMENSION}"
                )));
            }
            Ok(())
        }
    }
}
