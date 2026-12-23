use crate::{
    metadata::OpfDocument,
    types::{mime_for_image_path, resolve_opf_href, ImageAsset},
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
    let cover_id = opf.active_cover_id();
    let xhtml_blobs: Vec<String> = entries
        .iter()
        .filter(|(p, _)| is_xhtml_path(p))
        .map(|(_, data)| String::from_utf8_lossy(data).into_owned())
        .collect();

    let mut seen_paths = BTreeSet::new();
    let mut assets = Vec::new();

    for item in &opf.manifest {
        if !item.is_image() {
            continue;
        }
        let archive_path = resolve_opf_href(opf_path, &item.href);
        seen_paths.insert(archive_path.clone());
        let data = entries.get(&archive_path);
        let size_bytes = data.map(|d| d.len()).unwrap_or(0);
        let dimensions = data.and_then(|d| decode_dimensions(d));
        let xhtml_refs = count_xhtml_refs(&xhtml_blobs, &archive_path, &item.href);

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

    for (path, data) in entries {
        if seen_paths.contains(path) {
            continue;
        }
        let Some(mime) = mime_for_image_path(Path::new(path)) else {
            continue;
        };
        let xhtml_refs = count_xhtml_refs(&xhtml_blobs, path, path);
        assets.push(ImageAsset {
            id: "(orphan)".into(),
            href: path.clone(),
            archive_path: path.clone(),
            media_type: mime.to_string(),
            size_bytes: data.len(),
            dimensions: decode_dimensions(data),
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

fn is_xhtml_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm")
}

fn is_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_'
}

fn doc_contains_bounded(doc: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut from = 0usize;
    while let Some(rel) = doc[from..].find(needle) {
        let start = from + rel;
        let end = start + needle.len();
        let prev_ok = doc[..start]
            .chars()
            .next_back()
            .map(|c| !is_name_char(c))
            .unwrap_or(true);
        let next_ok = doc[end..]
            .chars()
            .next()
            .map(|c| !is_name_char(c))
            .unwrap_or(true);
        if prev_ok && next_ok {
            return true;
        }
        from = start + needle.len().max(1);
    }
    false
}

fn count_xhtml_refs(xhtml_blobs: &[String], archive_path: &str, href: &str) -> usize {
    let file_name = archive_path.rsplit('/').next().unwrap_or(archive_path);
    xhtml_blobs
        .iter()
        .filter(|doc| doc_contains_bounded(doc, file_name) || doc_contains_bounded(doc, href))
        .count()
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

    let existing_lower: BTreeSet<String> = entries
        .keys()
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
