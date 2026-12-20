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
        .filter(|(p, _)| p.ends_with(".xhtml") || p.ends_with(".html") || p.ends_with(".htm"))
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
        let file_name = archive_path.rsplit('/').next().unwrap_or(&archive_path);
        let xhtml_refs = xhtml_blobs
            .iter()
            .filter(|doc| doc.contains(file_name) || doc.contains(&item.href))
            .count();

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
        assets.push(ImageAsset {
            id: "(orphan)".into(),
            href: path.clone(),
            archive_path: path.clone(),
            media_type: mime.to_string(),
            size_bytes: data.len(),
            dimensions: decode_dimensions(data),
            is_cover: false,
            is_orphan: true,
            xhtml_refs: 0,
        });
    }

    assets.sort_by(|a, b| {
        b.is_cover
            .cmp(&a.is_cover)
            .then(a.archive_path.cmp(&b.archive_path))
    });
    assets
}

fn decode_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::load_from_memory(bytes)
        .ok()
        .map(|img| (img.width(), img.height()))
}

/// Computes a collision-free `(href, archive_path)` inside the EPUB's image folder.
pub fn next_unique_image_location(
    opf_path: &str,
    opf: &OpfDocument,
    entries: &BTreeMap<String, Vec<u8>>,
    raw_name: &str,
) -> (String, String) {
    let sanitized: String = raw_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let (stem, ext) = match sanitized.rsplit_once('.') {
        Some((s, e)) => (s, e.to_ascii_lowercase()),
        None => (sanitized.as_str(), "png".into()),
    };

    let image_dir = opf
        .manifest
        .iter()
        .find(|i| i.is_image())
        .and_then(|i| i.href.rsplit_once('/').map(|(d, _)| d.to_string()))
        .unwrap_or_else(|| "images".to_string());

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
        if !entries.contains_key(&archive_path) {
            return (href, archive_path);
        }
        attempt += 1;
    }
}

/// Generates a unique XML-safe manifest ID for an imported image.
pub fn next_unique_manifest_id(opf: &OpfDocument, raw_name: &str) -> String {
    let base: String = raw_name
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(raw_name)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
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
