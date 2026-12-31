use crate::{
    error::{EpubError, Result},
    metadata::OpfDocument,
    types::{
        checked_resolve_opf_href, mime_for_image_path, resolve_archive_href, resolve_opf_href,
        ImageAsset,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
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
    let mut reader = |path: &str| read(path);
    let mut prefix = |path: &str, _max: usize| read(path);
    build_image_inventory_lazy_mut(opf_path, opf, sizes, &mut reader, &mut prefix).0
}

/// Bounded prefix read for image-header dimension sniffing (NO2-01):
/// dimensions live in the first bytes of PNG/JPEG/GIF/WebP/AVIF headers,
/// so inventory never needs a whole multi-megabyte image in RAM.
pub const IMAGE_HEADER_PREFIX_BYTES: usize = 1024 * 1024;

/// Internal variant taking `FnMut` so callers can reuse a single open
/// `ZipArchive` handle across the entire pass (RV-03).
pub(crate) fn build_image_inventory_lazy_mut(
    opf_path: &str,
    opf: &OpfDocument,
    sizes: &BTreeMap<String, u64>,
    read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    read_prefix: &mut dyn FnMut(&str, usize) -> Option<Vec<u8>>,
) -> (Vec<ImageAsset>, Vec<String>) {
    let cover_id = opf.active_cover_id();
    // NO-10: one pass over referencing documents, not one rescan per image.
    // NO2-06: unreadable referencing documents are reported, not swallowed.
    let references = ReferenceIndex::build_lazy_mut(sizes.keys().map(String::as_str), read);
    let unreadable = references.unreadable_docs().to_vec();

    let mut seen_paths = BTreeSet::new();
    let mut assets = Vec::new();

    for item in &opf.manifest {
        if !item.is_image() {
            continue;
        }
        let archive_path = resolve_opf_href(opf_path, &item.href);
        seen_paths.insert(archive_path.clone());
        let size_bytes =
            usize::try_from(sizes.get(&archive_path).copied().unwrap_or(0)).unwrap_or(usize::MAX);
        let dimensions = read_prefix(&archive_path, IMAGE_HEADER_PREFIX_BYTES)
            .and_then(|d| decode_dimensions(&d));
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
            size_bytes: usize::try_from(*size).unwrap_or(usize::MAX),
            dimensions: read_prefix(path, IMAGE_HEADER_PREFIX_BYTES)
                .and_then(|d| decode_dimensions(&d)),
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
    (assets, unreadable)
}

pub(crate) fn is_referencing_doc(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".xhtml", ".html", ".htm", ".css", ".ncx", ".svg"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Extracts archive paths referenced by one document (NO-10 / RV-10):
/// `href`/`src`/`xlink:href` attributes inside markup tags and CSS `url(...)`
/// (in CSS files, `<style>` blocks, and `style` attributes), skipping
/// HTML/XML/CSS comments, unescaping XML entities, percent-decoding, and
/// resolving relative to `doc_path` through the single href resolver.
pub fn extract_document_references(doc_path: &str, text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let is_css = doc_path.to_ascii_lowercase().ends_with(".css");
    if is_css {
        scan_css_urls(doc_path, text, &mut out, &mut seen);
        return out;
    }

    let bytes = text.as_bytes();
    // Precompute once so <style> scanning is O(N) instead of O(N^2).
    // to_ascii_lowercase() preserves UTF-8 byte offsets 1:1.
    let text_lower = text.to_ascii_lowercase();
    let mut i = 0usize;
    while i < bytes.len() {
        // Skip XML/HTML comments: <!-- ... -->
        if bytes[i..].starts_with(b"<!--") {
            match text[i + 4..].find("-->") {
                Some(rel) => i += 4 + rel + 3,
                None => break,
            }
            continue;
        }
        // Skip CDATA blocks cleanly (not attributes)
        if bytes[i..].starts_with(b"<![CDATA[") {
            match text[i + 9..].find("]]>") {
                Some(rel) => i += 9 + rel + 3,
                None => break,
            }
            continue;
        }
        if bytes[i] == b'<' {
            // Skip closing tags (</...>) and declarations (<!...>) respecting quotes
            // and nested [...] internal DTD subsets (REV-07, matches is_svg_root_document).
            if bytes.get(i + 1) == Some(&b'/') {
                i += 2;
                let mut quote: Option<u8> = None;
                while i < bytes.len() {
                    let b = bytes[i];
                    match quote {
                        Some(q) if b == q => quote = None,
                        None if b == b'"' || b == b'\'' => quote = Some(b),
                        None if b == b'>' => break,
                        _ => {}
                    }
                    i += 1;
                }
                i = (i + 1).min(bytes.len());
                continue;
            }
            if bytes.get(i + 1) == Some(&b'!') {
                if let Some((_, decl_end)) = skip_xml_declaration_bytes(bytes, i + 2) {
                    i = decl_end;
                } else {
                    break;
                }
                continue;
            }
            if bytes.get(i + 1) == Some(&b'?') {
                match text[i + 2..].find("?>") {
                    Some(rel) => i += 2 + rel + 2,
                    None => break,
                }
                continue;
            }
            // Start/empty tag: find matching '>' outside quotes.
            let tag_start = i + 1;
            let mut j = tag_start;
            let mut quote: Option<u8> = None;
            while j < bytes.len() {
                let b = bytes[j];
                match quote {
                    Some(q) => {
                        if b == q {
                            quote = None;
                        }
                    }
                    None => {
                        if b == b'"' || b == b'\'' {
                            quote = Some(b);
                        } else if b == b'>' {
                            break;
                        }
                    }
                }
                j += 1;
            }
            let tag_end = j;
            let tag_content = &text[tag_start..tag_end];
            scan_tag_attributes(doc_path, tag_content, &mut out, &mut seen);

            // Detect <style ...>...</style> blocks so CSS url(...) inside them is scanned.
            let tag_name_end = tag_content
                .find(|c: char| c.is_ascii_whitespace() || c == '/')
                .unwrap_or(tag_content.len());
            let tag_name = tag_content[..tag_name_end].to_ascii_lowercase();
            let self_closing = tag_content.trim_end().ends_with('/');
            i = (tag_end + 1).min(bytes.len());
            if !self_closing && (tag_name == "style" || tag_name.ends_with(":style")) {
                let rest = &text[i..];
                let rest_lower = &text_lower[i..];
                let needle = format!("</{tag_name}");
                let close_end = find_close_style_tag(rest_lower, &needle);
                match close_end {
                    Some(pos) => {
                        let style_body = &rest[..pos];
                        let unescaped = unescape_xml_ref_value(style_body);
                        scan_css_urls(doc_path, &unescaped, &mut out, &mut seen);
                        i += pos;
                    }
                    None => {
                        let unescaped = unescape_xml_ref_value(rest);
                        scan_css_urls(doc_path, &unescaped, &mut out, &mut seen);
                        break;
                    }
                }
            }
            continue;
        }
        i += 1;
    }
    out
}

/// Finds the matching closing `</style` (or `</prefix:style`) tag while
/// skipping closed CSS comments and closed quoted strings so literal `</style>`
/// inside them cannot prematurely terminate the style block. Unclosed comments
/// or quotes fall back to the first closing tag boundary so trailing XHTML
/// `<img src>` references are never dropped.
fn find_close_style_tag(rest_lower: &str, needle: &str) -> Option<usize> {
    fn find_needle_boundary(haystack: &str, needle_bytes: &[u8]) -> Option<usize> {
        let bytes = haystack.as_bytes();
        let mut pos = 0usize;
        while let Some(rel) = haystack[pos..].find(std::str::from_utf8(needle_bytes).ok()?) {
            let idx = pos + rel;
            let after = idx + needle_bytes.len();
            if bytes
                .get(after)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>')
            {
                return Some(idx);
            }
            pos = idx + 1;
        }
        None
    }

    let bytes = rest_lower.as_bytes();
    let needle_bytes = needle.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"/*") {
            match rest_lower[i + 2..].find("*/") {
                Some(rel) => {
                    let comment_end = i + 2 + rel;
                    // A `</style>` inside a comment that closes right after it
                    // is literal CSS text; if markup intervenes before `*/`,
                    // the comment was never closed inside the style block and
                    // the closing tag is real (IMP-10 recovery).
                    if let Some(nrel) =
                        find_needle_boundary(&rest_lower[i + 2..comment_end], needle_bytes)
                    {
                        let needle_pos = i + 2 + nrel;
                        if rest_lower[needle_pos + needle_bytes.len()..comment_end].contains('<') {
                            return Some(needle_pos);
                        }
                    }
                    i = comment_end + 2;
                    continue;
                }
                None => {
                    return find_needle_boundary(&rest_lower[i + 2..], needle_bytes)
                        .map(|rel| i + 2 + rel);
                }
            }
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let q = bytes[i];
            let quote_body_start = i + 1;
            i = quote_body_start;
            let mut closed = false;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                // IMP-10: a `</style>` before the closing quote is literal
                // only when the quote closes right after it with no markup
                // in between; otherwise the quote was never closed inside
                // the style block (the next quote is an attribute quote in
                // the trailing XHTML) and the closing tag is real.
                if bytes[i..].starts_with(needle_bytes)
                    && bytes
                        .get(i + needle_bytes.len())
                        .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>')
                {
                    let mut j = i + needle_bytes.len();
                    let mut literal_close = None;
                    while j < bytes.len() {
                        if bytes[j] == b'\\' && j + 1 < bytes.len() {
                            j += 2;
                            continue;
                        }
                        if bytes[j] == q {
                            literal_close = Some(j);
                            break;
                        }
                        if bytes[j] == b'<' {
                            break;
                        }
                        j += 1;
                    }
                    match literal_close {
                        Some(close) => {
                            i = close + 1;
                            closed = true;
                            break;
                        }
                        None => return Some(i),
                    }
                }
                if bytes[i] == q {
                    i += 1;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return find_needle_boundary(&rest_lower[quote_body_start..], needle_bytes)
                    .map(|rel| quote_body_start + rel);
            }
            continue;
        }
        if bytes[i..].starts_with(needle_bytes) {
            let after = i + needle_bytes.len();
            let valid_boundary = bytes
                .get(after)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>');
            if valid_boundary {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Returns `true` when `href` starts with a non-path URI scheme (RFC 3986,
/// at least 2 ASCII chars before `/`, `\`, `?`, `#`, matching `uri_scheme` in
/// `epub.rs` so Windows drive letters like `C:\` are not treated as schemes).
fn has_uri_scheme(href: &str) -> bool {
    let Some(colon) = href.find(':') else {
        return false;
    };
    let candidate = &href[..colon];
    if candidate.len() < 2 || candidate.contains(['/', '\\', '?', '#']) {
        return false;
    }
    let mut bytes = candidate.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

fn push_resolved_ref(doc_path: &str, raw: &str, out: &mut Vec<String>, seen: &mut HashSet<String>) {
    let unescaped = unescape_xml_ref_value(raw);
    let cleaned = unescaped.trim().trim_matches(|c| c == '"' || c == '\'');
    if cleaned.is_empty()
        || cleaned.starts_with('#')
        || cleaned.contains("://")
        || has_uri_scheme(cleaned)
    {
        return;
    }
    if let Some(resolved) = resolve_archive_href(doc_path, cleaned) {
        if seen.insert(resolved.clone()) {
            out.push(resolved);
        }
    }
}

fn unescape_xml_ref_value(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    match quick_xml::escape::unescape(raw) {
        Ok(c) => c.into_owned(),
        Err(_err) => {
            #[cfg(debug_assertions)]
            eprintln!("nufolio: XML entity unescape failed for reference value: {_err}");
            raw.to_string()
        }
    }
}

fn scan_tag_attributes(
    doc_path: &str,
    tag_content: &str,
    out: &mut Vec<String>,
    seen: &mut HashSet<String>,
) {
    let bytes = tag_content.as_bytes();
    // Skip tag name.
    let mut i = 0usize;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'/' {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        if name_start == i {
            i += 1;
            continue;
        }
        let attr_name = tag_content[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let val = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let q = bytes[i];
            let val_start = i + 1;
            let mut k = val_start;
            while k < bytes.len() && bytes[k] != q {
                k += 1;
            }
            let slice = &tag_content[val_start..k];
            i = (k + 1).min(bytes.len());
            slice
        } else {
            let val_start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                i += 1;
            }
            &tag_content[val_start..i]
        };
        match attr_name.as_str() {
            "href" | "xlink:href" | "src" => push_resolved_ref(doc_path, val, out, seen),
            "srcset" => {
                for url in parse_srcset_urls(val) {
                    push_resolved_ref(doc_path, url, out, seen);
                }
            }
            "style" => {
                let unescaped = unescape_xml_ref_value(val);
                scan_css_urls(doc_path, &unescaped, out, seen);
            }
            _ => {}
        }
    }
}

/// Parses image candidate URLs from an HTML `srcset` attribute following the
/// WHATWG srcset parsing algorithm so URLs containing literal commas (e.g.
/// `a,b.png 2x` or `data:image/png;base64,...`) are not split mid-URL.
fn parse_srcset_urls(val: &str) -> Vec<&str> {
    let bytes = val.as_bytes();
    let mut urls = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let url_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let token = &val[url_start..i];
        if let Some(trimmed) = token.strip_suffix(',') {
            let cleaned = trimmed.trim_end_matches(',');
            if !cleaned.is_empty() {
                urls.push(cleaned);
            }
            continue;
        }
        if !token.is_empty() {
            urls.push(token);
        }
        // Skip descriptors until an unparenthesized comma.
        let mut paren_depth = 0usize;
        while i < bytes.len() {
            match bytes[i] {
                b'(' => paren_depth += 1,
                b')' if paren_depth > 0 => paren_depth -= 1,
                b',' if paren_depth == 0 => {
                    i += 1;
                    break;
                }
                _ => {}
            }
            i += 1;
        }
    }
    urls
}

fn scan_css_urls(doc_path: &str, css: &str, out: &mut Vec<String>, seen: &mut HashSet<String>) {
    let bytes = css.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        // Skip CSS comments: /* ... */
        if bytes[i..].starts_with(b"/*") {
            match css[i + 2..].find("*/") {
                Some(rel) => i += 2 + rel + 2,
                None => break,
            }
            continue;
        }
        // Skip CSS quoted strings outside url(...) so literal "url(...)" is ignored.
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let q = bytes[i];
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if bytes
            .get(i..i + 7)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"@import"))
        {
            let prev_ok = i == 0
                || !(bytes[i - 1].is_ascii_alphanumeric()
                    || matches!(bytes[i - 1], b'-' | b'_' | b'.'));
            if prev_ok {
                let mut j = i + 7;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let q = bytes[j];
                    let val_start = j + 1;
                    let mut k = val_start;
                    while k < bytes.len() {
                        if bytes[k] == b'\\' && k + 1 < bytes.len() {
                            k += 2;
                            continue;
                        }
                        if bytes[k] == q {
                            break;
                        }
                        k += 1;
                    }
                    if k < bytes.len() {
                        push_resolved_ref(doc_path, &css[val_start..k], out, seen);
                    }
                    i = (k + 1).min(bytes.len());
                    continue;
                }
            }
        }
        if bytes
            .get(i..i + 4)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"url("))
        {
            let prev_ok = i == 0
                || !(bytes[i - 1].is_ascii_alphanumeric()
                    || matches!(bytes[i - 1], b'-' | b'_' | b'.'));
            if prev_ok {
                let mut j = i + 4;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let q = bytes[j];
                    let val_start = j + 1;
                    let mut k = val_start;
                    while k < bytes.len() {
                        if bytes[k] == b'\\' && k + 1 < bytes.len() {
                            k += 2;
                            continue;
                        }
                        if bytes[k] == q {
                            break;
                        }
                        k += 1;
                    }
                    if k < bytes.len() {
                        let raw = &css[val_start..k];
                        push_resolved_ref(doc_path, raw, out, seen);
                    }
                    i = (k + 1).min(bytes.len());
                    while i < bytes.len() && bytes[i] != b')' {
                        i += 1;
                    }
                    i = (i + 1).min(bytes.len());
                    continue;
                } else {
                    let val_start = j;
                    let mut k = j;
                    let mut has_escape = false;
                    while k < bytes.len() {
                        if bytes[k] == b'\\' && k + 1 < bytes.len() {
                            has_escape = true;
                            k += 2;
                            continue;
                        }
                        if bytes[k] == b')' {
                            break;
                        }
                        k += 1;
                    }
                    if k < bytes.len() {
                        if has_escape {
                            let mut unescaped = String::with_capacity(k - val_start);
                            let mut seg_start = val_start;
                            let mut p = val_start;
                            while p < k {
                                if bytes[p] == b'\\' && p + 1 < k {
                                    unescaped.push_str(&css[seg_start..p]);
                                    p += 1;
                                    seg_start = p;
                                }
                                p += 1;
                            }
                            unescaped.push_str(&css[seg_start..k]);
                            push_resolved_ref(doc_path, &unescaped, out, seen);
                        } else {
                            push_resolved_ref(doc_path, &css[val_start..k], out, seen);
                        }
                    }
                    i = (k + 1).min(bytes.len());
                    continue;
                }
            }
        }
        i += 1;
    }
}

/// Document-reference counts per archive path, built in a single pass over
/// referencing documents (NO-10).
#[derive(Clone, Debug, Default)]
pub struct ReferenceIndex {
    counts: BTreeMap<String, usize>,
    unreadable: Vec<String>,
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
        let mut reader = |path: &str| read(path);
        Self::build_lazy_mut(paths, &mut reader)
    }

    pub(crate) fn build_lazy_mut<'a>(
        paths: impl Iterator<Item = &'a str>,
        read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    ) -> Self {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut unreadable: Vec<String> = Vec::new();
        for path in paths {
            if !is_referencing_doc(path) {
                continue;
            }
            let Some(data) = read(path) else {
                // NO2-06: a referencing document that exists in the index
                // but cannot be read (bad CRC, unsupported compression,
                // encrypted) makes reference counts partial; record it
                // instead of silently undercounting.
                unreadable.push(path.to_string());
                continue;
            };
            let text = crate::metadata::decode_xml_text(&data)
                .unwrap_or_else(|_| String::from_utf8_lossy(&data).into_owned());
            for target in extract_document_references(path, &text) {
                *counts.entry(target).or_insert(0) += 1;
            }
        }
        Self { counts, unreadable }
    }

    /// Referencing documents that could not be read during the scan
    /// (NO2-06); reference counts are partial when this is non-empty.
    pub fn unreadable_docs(&self) -> &[String] {
        &self.unreadable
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
/// Preview decode allocation cap (NO2-08): the preview texture is at most
/// 2048px, so decoding beyond ~16M pixels only wastes memory before the
/// downscale. 64 MiB still admits large legitimate covers.
pub const MAX_IMAGE_ALLOC_BYTES: u64 = 64 * 1024 * 1024;
/// Thumbnail decode allocation cap (NO2-08): thumbnails render at 96px;
/// images needing more than 32 MiB to decode get no thumbnail instead of
/// a full-size decode on a worker.
pub const MAX_THUMBNAIL_ALLOC_BYTES: u64 = 32 * 1024 * 1024;

pub fn preview_image_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC_BYTES);
    limits
}

pub fn thumbnail_image_limits() -> image::Limits {
    let mut limits = preview_image_limits();
    limits.max_alloc = Some(MAX_THUMBNAIL_ALLOC_BYTES);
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
    let stem = if raw_stem.trim_matches(|c| c == '_' || c == '.').is_empty() {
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

    let existing_lower: BTreeSet<String> =
        existing_paths.iter().map(|k| k.to_lowercase()).collect();
    let mut attempt = 0usize;
    loop {
        let candidate_name = if attempt == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{attempt}.{ext}")
        };
        let (href, archive_path) = {
            let candidate_href = if image_dir.is_empty() {
                candidate_name.clone()
            } else {
                format!("{image_dir}/{candidate_name}")
            };
            match checked_resolve_opf_href(opf_path, &candidate_href) {
                Some(resolved) => (candidate_href, resolved),
                None => {
                    let fallback_href = format!("images/{candidate_name}");
                    let resolved = checked_resolve_opf_href(opf_path, &fallback_href)
                        .unwrap_or_else(|| resolve_opf_href(opf_path, &fallback_href));
                    (fallback_href, resolved)
                }
            }
        };
        if !existing_lower.contains(&archive_path.to_lowercase()) {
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
        // Gzipped SVG (.svgz); caller verifies the extension matches.
        return Some("image/svg+xml");
    }
    let text = std::str::from_utf8(bytes).ok()?;
    if is_svg_root_document(text) {
        return Some("image/svg+xml");
    }
    None
}

/// Scans past an XML `<!...>` declaration starting immediately after `<!`,
/// respecting quoted strings and nested `[...]` internal DTD subsets.
/// Returns `(header_end, end_after_gt)` where `header_end` stops at the
/// first `[` (or `>` if there is no internal subset).
fn skip_xml_declaration_bytes(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let mut idx = start;
    let mut bracket_depth = 0usize;
    let mut quote: Option<u8> = None;
    let mut header_end: Option<usize> = None;
    while idx < bytes.len() {
        let b = bytes[idx];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => {
                if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'[' {
                    if header_end.is_none() {
                        header_end = Some(idx);
                    }
                    bracket_depth += 1;
                } else if b == b']' && bracket_depth > 0 {
                    bracket_depth -= 1;
                } else if b == b'>' && bracket_depth == 0 {
                    return Some((header_end.unwrap_or(idx), idx + 1));
                }
            }
        }
        idx += 1;
    }
    None
}

/// Checks whether a qualified XML element name has local name `svg`
/// (case-insensitive), allowing an optional valid namespace prefix (`svg:svg`).
fn is_svg_local_name(qname: &str) -> bool {
    match qname.split_once(':') {
        Some((prefix, local)) => {
            !prefix.is_empty()
                && prefix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
                && local.eq_ignore_ascii_case("svg")
        }
        None => qname.eq_ignore_ascii_case("svg"),
    }
}

/// Checks that an XML/UTF-8 document's root element is `<svg` (or `<prefix:svg`)
/// after optional BOM, whitespace, XML declarations, comments, processing
/// instructions, and `<!DOCTYPE ...>` declarations (RV-07 / AUD-11).
fn is_svg_root_document(text: &str) -> bool {
    let mut s = text.trim_start_matches('\u{feff}').trim_start();
    loop {
        if let Some(rest) = s.strip_prefix("<?") {
            let Some(end) = rest.find("?>") else {
                return false;
            };
            s = rest[end + 2..].trim_start();
        } else if let Some(rest) = s.strip_prefix("<!--") {
            let Some(end) = rest.find("-->") else {
                return false;
            };
            s = rest[end + 3..].trim_start();
        } else if s
            .as_bytes()
            .get(..9)
            .is_some_and(|head| head.eq_ignore_ascii_case(b"<!doctype"))
        {
            let Some((_, end)) = skip_xml_declaration_bytes(s.as_bytes(), 9) else {
                return false;
            };
            s = s[end..].trim_start();
        } else {
            break;
        }
    }
    let Some(after) = s.strip_prefix('<') else {
        return false;
    };
    let name_end = after
        .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
        .unwrap_or(after.len());
    if name_end == 0 || name_end == after.len() {
        return false;
    }
    is_svg_local_name(&after[..name_end])
}

/// Checks RFC 1952 gzip header magic, DEFLATE compression method (0x08),
/// reserved flag bits, optional header field bounds (`FEXTRA`/`FNAME`/
/// `FCOMMENT`/`FHCRC`), and minimum frame size (header + payload + 8-byte
/// trailer) without adding a decompression dependency.
///
/// Limitation: full `.svgz` DEFLATE decompression and XML entity scanning
/// require approving a direct decompression crate (e.g. `flate2`).
pub(crate) fn has_valid_gzip_header(bytes: &[u8]) -> bool {
    if bytes.len() < 18 || bytes[0] != 0x1F || bytes[1] != 0x8B || bytes[2] != 0x08 {
        return false;
    }
    let flg = bytes[3];
    // RFC 1952: reserved flag bits (5..=7) must be zero.
    if flg & 0xE0 != 0 {
        return false;
    }
    let mut pos = 10usize;
    // FEXTRA
    if flg & 0x04 != 0 {
        let Some(len_bytes) = bytes.get(pos..pos + 2) else {
            return false;
        };
        let xlen = u16::from_le_bytes([len_bytes[0], len_bytes[1]]) as usize;
        let Some(next) = pos.checked_add(2).and_then(|p| p.checked_add(xlen)) else {
            return false;
        };
        if next > bytes.len() {
            return false;
        }
        pos = next;
    }
    // FNAME (NUL-terminated)
    if flg & 0x08 != 0 {
        let Some(rel) = bytes
            .get(pos..)
            .and_then(|s| s.iter().position(|&b| b == 0))
        else {
            return false;
        };
        pos = pos + rel + 1;
    }
    // FCOMMENT (NUL-terminated)
    if flg & 0x10 != 0 {
        let Some(rel) = bytes
            .get(pos..)
            .and_then(|s| s.iter().position(|&b| b == 0))
        else {
            return false;
        };
        pos = pos + rel + 1;
    }
    // FHCRC (2 bytes)
    if flg & 0x02 != 0 {
        let Some(next) = pos.checked_add(2) else {
            return false;
        };
        if next > bytes.len() {
            return false;
        }
        pos = next;
    }
    // Require at least 1 byte of compressed payload plus 8-byte CRC32/ISIZE trailer.
    bytes.len().saturating_sub(pos) >= 9
}

/// Walks ISOBMFF boxes with strict bounds checking (`meta` -> `iprp` -> `ipco`
/// -> `ispe`) so literal `"ispe"` bytes inside metadata or payloads cannot
/// spoof AVIF dimensions (RV-13).
fn avif_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    fn next_box(data: &[u8], offset: usize) -> Option<([u8; 4], &[u8], usize)> {
        if offset + 8 > data.len() {
            return None;
        }
        let size32 = u32::from_be_bytes(data.get(offset..offset + 4)?.try_into().ok()?) as u64;
        let box_type: [u8; 4] = data.get(offset + 4..offset + 8)?.try_into().ok()?;
        let (header_len, total_len) = match size32 {
            0 => (8usize, (data.len() - offset) as u64),
            1 => {
                let size64 =
                    u64::from_be_bytes(data.get(offset + 8..offset + 16)?.try_into().ok()?);
                (16usize, size64)
            }
            n => (8usize, n),
        };
        if total_len < header_len as u64 {
            return None;
        }
        let total_usize = usize::try_from(total_len).ok()?;
        let end = offset.checked_add(total_usize)?;
        if end > data.len() {
            return None;
        }
        Some((box_type, &data[offset + header_len..end], end))
    }

    let mut pos = 0usize;
    while let Some((btype, payload, end)) = next_box(bytes, pos) {
        if &btype == b"meta" && payload.len() >= 4 {
            // `meta` is a FullBox: skip 4-byte version/flags.
            let mut mpos = 4usize;
            while let Some((mt, mp, mend)) = next_box(payload, mpos) {
                if &mt == b"iprp" {
                    let mut ppos = 0usize;
                    while let Some((pt, pp, pend)) = next_box(mp, ppos) {
                        if &pt == b"ipco" {
                            let mut cpos = 0usize;
                            while let Some((ct, cp, cend)) = next_box(pp, cpos) {
                                if &ct == b"ispe" && cp.len() >= 12 {
                                    let w = u32::from_be_bytes(cp.get(4..8)?.try_into().ok()?);
                                    let h = u32::from_be_bytes(cp.get(8..12)?.try_into().ok()?);
                                    if w > 0 && h > 0 {
                                        return Some((w, h));
                                    }
                                }
                                cpos = cend;
                            }
                        }
                        ppos = pend;
                    }
                }
                mpos = mend;
            }
        }
        pos = end;
    }
    None
}

fn has_external_doctype(text: &str) -> bool {
    let mut s = text.trim_start_matches('\u{feff}').trim_start();
    loop {
        if let Some(rest) = s.strip_prefix("<?") {
            let Some(end) = rest.find("?>") else {
                return false;
            };
            s = rest[end + 2..].trim_start();
        } else if let Some(rest) = s.strip_prefix("<!--") {
            let Some(end) = rest.find("-->") else {
                return false;
            };
            s = rest[end + 3..].trim_start();
        } else if s
            .as_bytes()
            .get(..9)
            .is_some_and(|head| head.eq_ignore_ascii_case(b"<!doctype"))
        {
            let header_end = skip_xml_declaration_bytes(s.as_bytes(), 9)
                .map(|(h, _)| h)
                .unwrap_or(s.len());
            let header = s[9..header_end].to_ascii_lowercase();
            let has_kw = |kw: &str| {
                header.match_indices(kw).any(|(pos, _)| {
                    let prev_ok = pos == 0 || header.as_bytes()[pos - 1].is_ascii_whitespace();
                    let after = pos + kw.len();
                    let next_ok = after >= header.len()
                        || header.as_bytes()[after].is_ascii_whitespace()
                        || matches!(header.as_bytes()[after], b'"' | b'\'');
                    prev_ok && next_ok
                })
            };
            return has_kw("system") || has_kw("public");
        } else {
            return false;
        }
    }
}

/// Validates imported image bytes against the declared media type (NO-02 /
/// RV-07 / RV-13): sniffed format must match, raster headers must decode
/// within dimension/allocation limits, AVIF must carry a valid ISOBMFF `ispe`
/// box, and SVG must have an `<svg>` root without `<!ENTITY` or external
/// `<!DOCTYPE ... SYSTEM/PUBLIC>` declarations.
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
                if !has_valid_gzip_header(bytes) {
                    return Err(EpubError::image_rejected(
                        "Invalid or truncated gzip header for .svgz image",
                    ));
                }
                return Ok(());
            }
            let text = std::str::from_utf8(bytes)
                .map_err(|_| EpubError::image_rejected("SVG image is not valid UTF-8"))?;
            if has_external_doctype(text) {
                return Err(EpubError::image_rejected(
                    "SVG image with external <!DOCTYPE> declarations is not accepted",
                ));
            }
            // AUD-02 / AUD-11: inspect DTD and root elements via quick-xml so
            // literal "<!ENTITY" inside comments, CDATA, or <text> prose does
            // not false-positive, while confirming a single <svg> root element.
            let mut reader = quick_xml::Reader::from_str(text);
            let mut buf = Vec::new();
            let mut depth = 0usize;
            let mut root_count = 0usize;
            loop {
                match reader.read_event_into(&mut buf) {
                    Ok(quick_xml::events::Event::DocType(dt)) => {
                        let dtd_lower = dt.as_ref().to_ascii_lowercase();
                        if dtd_lower.contains("<!entity") {
                            return Err(EpubError::image_rejected(
                                "SVG image with <!ENTITY declarations is not accepted",
                            ));
                        }
                        if dtd_lower.contains("<!notation")
                            && (dtd_lower.contains("system") || dtd_lower.contains("public"))
                        {
                            return Err(EpubError::image_rejected(
                                "SVG image with external <!NOTATION> declarations is not accepted",
                            ));
                        }
                    }
                    Ok(quick_xml::events::Event::Start(e)) => {
                        if depth == 0 {
                            root_count += 1;
                            if root_count > 1 || !is_svg_local_name(e.name().as_ref()) {
                                return Err(EpubError::image_rejected(
                                    "SVG image must have a single <svg> root element",
                                ));
                            }
                        }
                        depth += 1;
                    }
                    Ok(quick_xml::events::Event::Empty(e)) => {
                        if depth == 0 {
                            root_count += 1;
                            if root_count > 1 || !is_svg_local_name(e.name().as_ref()) {
                                return Err(EpubError::image_rejected(
                                    "SVG image must have a single <svg> root element",
                                ));
                            }
                        }
                    }
                    Ok(quick_xml::events::Event::End(_)) => {
                        depth = depth.saturating_sub(1);
                    }
                    Ok(quick_xml::events::Event::Eof) => break,
                    Err(e) => {
                        return Err(EpubError::image_rejected(format!(
                            "SVG XML parse error: {e}"
                        )));
                    }
                    _ => {}
                }
                buf.clear();
            }
            if root_count != 1 {
                return Err(EpubError::image_rejected(
                    "SVG image must have a single <svg> root element",
                ));
            }
            Ok(())
        }
        "image/avif" => {
            let (w, h) = avif_dimensions(bytes).ok_or_else(|| {
                EpubError::image_rejected("AVIF image is missing a valid ISOBMFF ispe box")
            })?;
            if w == 0 || h == 0 || w > MAX_IMAGE_DIMENSION || h > MAX_IMAGE_DIMENSION {
                return Err(EpubError::image_rejected(format!(
                    "AVIF dimensions {w}x{h} exceed limit {MAX_IMAGE_DIMENSION}"
                )));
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
