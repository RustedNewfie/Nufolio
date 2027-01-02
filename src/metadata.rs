use crate::error::{EpubError, Result};
use crate::types::{EpubVersion, ManifestItem, MetaEntry, MetaKind};
use quick_xml::{
    events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event},
    Reader, Writer, XmlVersion,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Write},
};

type NestedMetaXml = (String, BTreeMap<String, String>, String);

const MAX_OPF_NESTING_DEPTH: usize = 128;
const MAX_OPF_ITEMS: usize = 20_000;
const MAX_OPF_ATTRS_PER_ELEMENT: usize = 256;
const MAX_OPF_RAW_SECTION_BYTES: usize = 16 * 1024 * 1024;
const OPF_NS: &str = "http://www.idpf.org/2007/opf";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";

fn is_valid_xml10_char(c: char) -> bool {
    matches!(
        c as u32,
        0x09 | 0x0A | 0x0D | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF
    )
}

pub(crate) fn has_invalid_xml10_char(value: &str) -> bool {
    value.chars().any(|c| !is_valid_xml10_char(c))
}

fn validate_xml10_text(context: &str, value: &str) -> Result<()> {
    if let Some(bad) = value.chars().find(|&c| !is_valid_xml10_char(c)) {
        return Err(EpubError::invalid_opf(format!(
            "Illegal XML 1.0 character U+{:04X} in {context}",
            bad as u32
        )));
    }
    Ok(())
}

/// Detects BOMless UTF-16LE/BE starting with optional XML whitespace and `<`.
fn detect_bomless_utf16(bytes: &[u8]) -> Option<bool> {
    if bytes.len() < 4 {
        return None;
    }
    let is_ws = |b: u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n');
    let is_xml_after_lt = |b: u8| b.is_ascii_alphabetic() || matches!(b, b'?' | b'!');
    let mut i = 0usize;
    // UTF-16LE: [ws, 0x00]* followed by [0x3C, 0x00, name/decl, 0x00]
    while i + 1 < bytes.len() && bytes[i + 1] == 0x00 && is_ws(bytes[i]) {
        i += 2;
    }
    if i + 3 < bytes.len()
        && bytes[i] == b'<'
        && bytes[i + 1] == 0x00
        && bytes[i + 3] == 0x00
        && is_xml_after_lt(bytes[i + 2])
    {
        return Some(true);
    }
    // UTF-16BE: [0x00, ws]* followed by [0x00, 0x3C, 0x00, name/decl]
    i = 0;
    while i + 1 < bytes.len() && bytes[i] == 0x00 && is_ws(bytes[i + 1]) {
        i += 2;
    }
    if i + 3 < bytes.len()
        && bytes[i] == 0x00
        && bytes[i + 1] == b'<'
        && bytes[i + 2] == 0x00
        && is_xml_after_lt(bytes[i + 3])
    {
        return Some(false);
    }
    None
}

/// Extracts an `encoding="..."` value from a leading `<?xml ...?>` declaration.
fn xml_decl_encoding(text: &str) -> Option<&str> {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    let rest = trimmed.strip_prefix("<?xml")?;
    let first = rest.chars().next()?;
    if !first.is_ascii_whitespace() {
        return None;
    }
    let end = rest.find("?>")?;
    let decl = &rest[..end];
    let lower = decl.to_ascii_lowercase();
    let idx = lower.find("encoding")?;
    let after_kw = decl[idx + "encoding".len()..].trim_start();
    let after_eq = after_kw.strip_prefix('=')?.trim_start();
    let quote = after_eq.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let val_start = &after_eq[quote.len_utf8()..];
    let val_end = val_start.find(quote)?;
    Some(val_start[..val_end].trim())
}

/// Parsed OPF package preserving package attributes, metadata order, manifest, spine, and guide XML.
#[derive(Clone, Debug)]
pub struct OpfDocument {
    pub version: EpubVersion,
    pub raw_version: String,
    pub package_attrs: BTreeMap<String, String>,
    pub metadata_attrs: BTreeMap<String, String>,
    /// Attributes on the `<manifest>` element itself, preserved (NO2-10).
    pub manifest_attrs: BTreeMap<String, String>,
    pub metadata: Vec<MetaEntry>,
    pub manifest: Vec<ManifestItem>,
    /// Raw `<spine>` section, preserved verbatim. Crate-private field
    /// (NO2-05): external code reads via [`Self::spine_raw`] and replaces
    /// via [`Self::set_spine_raw`], so it cannot silently break the
    /// invariants serialization relies on.
    pub(crate) spine_raw: String,
    /// Raw `<guide>` section, preserved verbatim (see `spine_raw`).
    pub(crate) guide_raw: Option<String>,
    nested_meta_xml: BTreeMap<u64, NestedMetaXml>,
    manifest_extra_attrs: BTreeMap<(String, usize), BTreeMap<String, String>>,
    extra_sections_raw: Vec<String>,
    manifest_unknown_raw: Vec<String>,
    /// Comments/PIs/DocType before `<package>` (NO2-10), re-emitted in
    /// the prolog; `epilog_raw` holds comments/PIs after `</package>`.
    prolog_raw: Vec<String>,
    epilog_raw: Vec<String>,
    next_uid: u64,
}

impl OpfDocument {
    /// Raw `<spine>` XML preserved from the source package.
    pub fn spine_raw(&self) -> &str {
        &self.spine_raw
    }

    /// Raw `<guide>` XML preserved from the source package, if present.
    pub fn guide_raw(&self) -> Option<&str> {
        self.guide_raw.as_deref()
    }

    /// Replaces the raw `<spine>` XML. The replacement is validated for
    /// XML 1.0 text legality at serialization time.
    pub fn set_spine_raw(&mut self, spine_raw: String) {
        self.spine_raw = spine_raw;
    }

    /// Replaces (or clears) the raw `<guide>` XML.
    pub fn set_guide_raw(&mut self, guide_raw: Option<String>) {
        self.guide_raw = guide_raw;
    }

    pub fn alloc_uid(&mut self) -> u64 {
        let id = self.next_uid;
        self.next_uid += 1;
        id
    }

    pub fn unique_identifier_id(&self) -> Option<&str> {
        self.package_attrs
            .get("unique-identifier")
            .map(|s| s.as_str())
    }

    /// Detects the active cover item ID matching Sigil's EPUB 3 / EPUB 2 precedence.
    pub fn active_cover_id(&self) -> Option<String> {
        if let Some(item) = self.manifest.iter().find(|i| i.has_property("cover-image")) {
            return Some(item.id.clone());
        }
        self.metadata
            .iter()
            .find(|m| m.kind == MetaKind::Meta && m.meta_name() == Some("cover"))
            .and_then(|m| m.meta_content().map(str::to_string))
    }

    /// Sets active cover using EPUB 3 `properties="cover-image"` and optional EPUB 2 `<meta name="cover">`.
    pub fn set_cover_id(&mut self, id: &str, write_epub2_fallback: bool) {
        for item in &mut self.manifest {
            let is_target = item.id == id;
            item.set_property("cover-image", self.version == EpubVersion::V3 && is_target);
        }

        self.metadata
            .retain(|m| !(m.kind == MetaKind::Meta && m.meta_name() == Some("cover")));

        if self.version == EpubVersion::V2 || write_epub2_fallback {
            let uid = self.alloc_uid();
            self.metadata
                .push(MetaEntry::new_meta_epub2(uid, "cover", id));
        }
    }

    /// Drops preserved extra manifest attributes for specific `(id, occurrence)`
    /// pairs and shifts surviving higher-occurrence keys down so duplicate-ID
    /// items at unrelated paths keep their own attributes (AUD-17).
    pub fn purge_and_reindex_manifest_extra_attrs(&mut self, removed: &[(String, usize)]) {
        if removed.is_empty() {
            return;
        }
        let mut removed_by_id: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for (id, occ) in removed {
            removed_by_id.entry(id.as_str()).or_default().insert(*occ);
        }
        let old = std::mem::take(&mut self.manifest_extra_attrs);
        for ((id, occ), attrs) in old {
            if let Some(dropped) = removed_by_id.get(id.as_str()) {
                if dropped.contains(&occ) {
                    continue;
                }
                let shift = dropped.iter().filter(|&&d| d < occ).count();
                self.manifest_extra_attrs.insert((id, occ - shift), attrs);
            } else {
                self.manifest_extra_attrs.insert((id, occ), attrs);
            }
        }
    }

    pub fn clear_cover_if_matches(&mut self, id: &str) {
        for item in &mut self.manifest {
            if item.id == id {
                item.set_property("cover-image", false);
            }
        }
        self.metadata.retain(|m| {
            !(m.kind == MetaKind::Meta
                && m.meta_name() == Some("cover")
                && m.meta_content() == Some(id))
        });
    }

    /// Names of metadata entries whose nested XML markup will be flattened
    /// on save because the entry was edited (NO-03 warning surface).
    pub fn nested_flatten_warnings(&self) -> Vec<String> {
        self.metadata
            .iter()
            .filter(|entry| {
                self.nested_meta_xml
                    .get(&entry.uid)
                    .is_some_and(|(val, attrs, _)| entry.value != *val || entry.attrs != *attrs)
            })
            .map(|entry| entry.name.clone())
            .collect()
    }

    /// Raw unknown package-level sections preserved verbatim (NO-03).
    pub fn extra_sections_raw(&self) -> &[String] {
        &self.extra_sections_raw
    }

    /// Updates all EPUB 3 `dcterms:modified` entries (or inserts one if absent)
    /// in strict UTC `YYYY-MM-DDThh:mm:ssZ` format.
    pub fn set_modified_timestamp(&mut self, iso_utc: &str) {
        let mut updated = false;
        for entry in &mut self.metadata {
            if entry.kind == MetaKind::Meta && entry.property() == Some("dcterms:modified") {
                entry.value = iso_utc.to_string();
                updated = true;
            }
        }
        if updated {
            return;
        }
        if self.version == EpubVersion::V3 {
            let uid = self.alloc_uid();
            self.metadata.push(MetaEntry::new_meta_epub3(
                uid,
                "dcterms:modified",
                iso_utc,
                None,
            ));
        }
    }

    pub fn touch_modified_now(&mut self) {
        self.set_modified_timestamp(&utc_now_iso8601());
    }

    pub fn first_dc(&self, tag: &str) -> Option<&str> {
        self.metadata
            .iter()
            .find(|m| m.kind == MetaKind::DublinCore && m.name == tag)
            .map(|m| m.value.as_str())
    }

    pub fn set_first_dc(&mut self, tag: &str, value: &str) {
        if let Some(entry) = self
            .metadata
            .iter_mut()
            .find(|m| m.kind == MetaKind::DublinCore && m.name == tag)
        {
            entry.value = value.to_string();
        } else {
            let uid = self.alloc_uid();
            self.metadata.push(MetaEntry::new_dc(uid, tag, value));
        }
    }
}

/// Decodes XML bytes as UTF-8 or UTF-16LE/BE (BOM or leading XML `<`),
/// transcoding UTF-16 to UTF-8 text (NO-11) and rejecting unsupported
/// explicit `encoding="..."` declarations.
pub fn decode_xml_text(xml_bytes: &[u8]) -> Result<String> {
    let utf16: Option<bool> = if xml_bytes.starts_with(&[0xFF, 0xFE]) {
        Some(true)
    } else if xml_bytes.starts_with(&[0xFE, 0xFF]) {
        Some(false)
    } else {
        detect_bomless_utf16(xml_bytes)
    };
    let text = if let Some(little_endian) = utf16 {
        if !xml_bytes.len().is_multiple_of(2) {
            return Err(EpubError::invalid_opf("truncated UTF-16 XML"));
        }
        let units: Vec<u16> = xml_bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| {
                if little_endian {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        let decoded = String::from_utf16(&units)
            .map_err(|e| EpubError::invalid_opf(format!("invalid UTF-16 XML: {e}")))?;
        decoded.trim_start_matches('\u{feff}').to_string()
    } else {
        let decoded = std::str::from_utf8(xml_bytes)?;
        decoded.trim_start_matches('\u{feff}').to_string()
    };
    if let Some(enc) = xml_decl_encoding(&text) {
        // The bytes as detected (BOM / leading-`<` pattern, then strict
        // UTF-8/UTF-16 decoding above) are authoritative: real-world OPFs
        // saved as UTF-16 often still declare `encoding="utf-8"`, and
        // rejecting those makes a fixable book unopenable. Only reject
        // declarations naming an encoding family we cannot decode at all.
        let lower = enc.to_ascii_lowercase();
        let supported = matches!(
            lower.as_str(),
            "utf-8" | "utf8" | "us-ascii" | "ascii" | "utf-16" | "utf-16le" | "utf-16be"
        );
        if !supported {
            return Err(EpubError::invalid_opf(format!(
                "unsupported XML encoding '{enc}' (expected UTF-8 or UTF-16)"
            )));
        }
    }
    Ok(text)
}

pub fn parse_opf_document(xml_bytes: &[u8]) -> Result<OpfDocument> {
    let raw_xml = decode_xml_text(xml_bytes)?;
    let mut reader = Reader::from_str(&raw_xml);
    reader.config_mut().trim_text(false);

    let mut package_attrs = BTreeMap::new();
    let mut metadata_attrs = BTreeMap::new();
    let mut metadata = Vec::new();
    let mut manifest = Vec::new();
    let mut next_uid = 1u64;

    let mut saw_package_root = false;
    let mut in_metadata = false;
    let mut in_manifest = false;
    let mut metadata_depth = 0usize;
    let mut active_entry: Option<MetaEntry> = None;
    let mut active_entry_start: Option<usize> = None;
    let mut active_entry_has_nested = false;
    let mut nested_meta_xml: BTreeMap<u64, NestedMetaXml> = BTreeMap::new();
    let mut manifest_extra_attrs: BTreeMap<(String, usize), BTreeMap<String, String>> =
        BTreeMap::new();
    let mut manifest_id_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut spine_span: Option<(usize, usize)> = None;
    let mut guide_span: Option<(usize, usize)> = None;
    let mut extra_section_span: Option<(usize, usize)> = None;
    let mut spine_raw: Option<String> = None;
    let mut guide_raw: Option<String> = None;
    let mut extra_sections_raw: Vec<String> = Vec::new();
    let mut manifest_unknown_raw: Vec<String> = Vec::new();
    let mut manifest_unknown_span: Option<(usize, usize)> = None;
    let mut saw_metadata = false;
    let mut saw_manifest = false;
    let mut manifest_attrs: BTreeMap<String, String> = BTreeMap::new();
    let mut prolog_raw: Vec<String> = Vec::new();
    let mut epilog_raw: Vec<String> = Vec::new();
    let mut root_closed = false;
    let mut open_elements: Vec<String> = Vec::new();
    let mut ns_scopes: Vec<BTreeMap<Option<String>, String>> = Vec::new();
    let mut raw_section_bytes = 0usize;
    let mut buf = Vec::new();

    let track_raw_bytes = |acc: &mut usize, slice: &str, what: &str| -> Result<()> {
        *acc = acc
            .checked_add(slice.len())
            .filter(|&total| total <= MAX_OPF_RAW_SECTION_BYTES)
            .ok_or_else(|| {
                EpubError::invalid_opf(format!(
                    "OPF raw {what} exceeds limit ({MAX_OPF_RAW_SECTION_BYTES} bytes)"
                ))
            })?;
        Ok(())
    };

    loop {
        let pos_before = reader.buffer_position() as usize;
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let qname = e.name().as_ref().to_owned();
                let local = local_name(&qname).to_owned();
                let parent_depth = open_elements.len();
                if parent_depth >= MAX_OPF_NESTING_DEPTH {
                    return Err(EpubError::invalid_opf(format!(
                        "OPF XML nesting depth exceeds limit ({MAX_OPF_NESTING_DEPTH})"
                    )));
                }
                let attrs = read_attrs(&e)?;
                ns_scopes.push(extract_ns_scope(&attrs));
                let elem_ns = resolve_element_ns(&ns_scopes, &qname).map(str::to_owned);
                let is_opf_ns = is_opf_or_undeclared(elem_ns.as_deref());

                if open_elements.is_empty() {
                    if saw_package_root {
                        return Err(EpubError::invalid_opf(format!(
                            "OPF XML parse error: multiple root elements found (<{qname}>)"
                        )));
                    }
                    if local != "package" || !is_opf_ns {
                        return Err(EpubError::invalid_opf(format!(
                            "OPF XML parse error: expected <package> root element, found <{qname}>"
                        )));
                    }
                    saw_package_root = true;
                }
                open_elements.push(qname.clone());

                if parent_depth == 0 && local == "package" {
                    package_attrs = attrs;
                } else if parent_depth == 1 && local == "metadata" && is_opf_ns && !saw_metadata {
                    saw_metadata = true;
                    in_metadata = true;
                    metadata_depth = 0;
                    metadata_attrs = attrs;
                } else if parent_depth == 1 && local == "manifest" && is_opf_ns && !saw_manifest {
                    saw_manifest = true;
                    in_manifest = true;
                    manifest_attrs = attrs;
                } else if parent_depth == 1
                    && local == "spine"
                    && is_opf_ns
                    && spine_raw.is_none()
                    && spine_span.is_none()
                {
                    spine_span = Some((pos_before, open_elements.len()));
                } else if parent_depth == 1
                    && local == "guide"
                    && is_opf_ns
                    && guide_raw.is_none()
                    && guide_span.is_none()
                {
                    guide_span = Some((pos_before, open_elements.len()));
                } else if parent_depth == 1 && extra_section_span.is_none() {
                    // NO-03: preserve any unknown (or duplicate) package-level
                    // section verbatim instead of dropping it.
                    extra_section_span = Some((pos_before, open_elements.len()));
                } else if in_manifest
                    && parent_depth == 2
                    && !(local == "item" && is_opf_ns)
                    && manifest_unknown_span.is_none()
                {
                    manifest_unknown_span = Some((pos_before, open_elements.len()));
                } else if in_metadata {
                    if metadata_depth == 0 {
                        if metadata.len() >= MAX_OPF_ITEMS {
                            return Err(EpubError::invalid_opf(format!(
                                "OPF metadata entry count exceeds limit ({MAX_OPF_ITEMS})"
                            )));
                        }
                        active_entry = Some(make_meta_entry(
                            &mut next_uid,
                            qname,
                            &local,
                            elem_ns.as_deref(),
                            attrs,
                        ));
                        active_entry_start = Some(pos_before);
                        active_entry_has_nested = false;
                    } else {
                        active_entry_has_nested = true;
                        // RV-18: separate adjacent child element text when flattened.
                        if let Some(entry) = active_entry.as_mut() {
                            if !entry.value.is_empty()
                                && !entry.value.ends_with(|c: char| c.is_whitespace())
                            {
                                entry.value.push(' ');
                            }
                        }
                    }
                    metadata_depth += 1;
                } else if in_manifest && local == "item" && is_opf_ns && parent_depth == 2 {
                    if manifest.len() >= MAX_OPF_ITEMS {
                        return Err(EpubError::invalid_opf(format!(
                            "OPF manifest item count exceeds limit ({MAX_OPF_ITEMS})"
                        )));
                    }
                    let (item, extras) = item_from_attrs(attrs);
                    if !item.id.is_empty() {
                        let occ = *manifest_id_counts
                            .entry(item.id.clone())
                            .and_modify(|c| *c += 1)
                            .or_insert(0);
                        if !extras.is_empty() {
                            manifest_extra_attrs.insert((item.id.clone(), occ), extras);
                        }
                    }
                    manifest.push(item);
                }
            }
            Ok(Event::Empty(e)) => {
                let pos_after = reader.buffer_position() as usize;
                let qname = e.name().as_ref().to_owned();
                let local = local_name(&qname).to_owned();
                let attrs = read_attrs(&e)?;
                let temp_scope = extract_ns_scope(&attrs);
                ns_scopes.push(temp_scope);
                let elem_ns = resolve_element_ns(&ns_scopes, &qname).map(str::to_owned);
                ns_scopes.pop();
                let is_opf_ns = is_opf_or_undeclared(elem_ns.as_deref());

                if open_elements.is_empty() {
                    if saw_package_root {
                        return Err(EpubError::invalid_opf(format!(
                            "OPF XML parse error: multiple root elements found (<{qname}>)"
                        )));
                    }
                    if local != "package" || !is_opf_ns {
                        return Err(EpubError::invalid_opf(format!(
                            "OPF XML parse error: expected <package> root element, found <{qname}>"
                        )));
                    }
                    saw_package_root = true;
                    package_attrs = attrs;
                } else if open_elements.len() == 1
                    && local == "metadata"
                    && is_opf_ns
                    && !saw_metadata
                {
                    // NO2-10: empty <metadata/> is the metadata section,
                    // not an extra section to duplicate on serialize.
                    saw_metadata = true;
                    metadata_attrs = attrs;
                } else if open_elements.len() == 1
                    && local == "manifest"
                    && is_opf_ns
                    && !saw_manifest
                {
                    saw_manifest = true;
                    manifest_attrs = attrs;
                } else if open_elements.len() == 1
                    && local == "spine"
                    && is_opf_ns
                    && spine_raw.is_none()
                    && spine_span.is_none()
                {
                    if let Some(slice) = raw_xml.get(pos_before..pos_after) {
                        let trimmed = format!("  {}", slice.trim_start_matches('\u{feff}').trim());
                        track_raw_bytes(&mut raw_section_bytes, &trimmed, "spine section")?;
                        spine_raw = Some(trimmed);
                    }
                } else if open_elements.len() == 1
                    && local == "guide"
                    && is_opf_ns
                    && guide_raw.is_none()
                    && guide_span.is_none()
                {
                    if let Some(slice) = raw_xml.get(pos_before..pos_after) {
                        let trimmed = format!("  {}", slice.trim_start_matches('\u{feff}').trim());
                        track_raw_bytes(&mut raw_section_bytes, &trimmed, "guide section")?;
                        guide_raw = Some(trimmed);
                    }
                } else if open_elements.len() == 1 && extra_section_span.is_none() {
                    if let Some(slice) = raw_xml.get(pos_before..pos_after) {
                        let trimmed = format!("  {}", slice.trim_start_matches('\u{feff}').trim());
                        track_raw_bytes(&mut raw_section_bytes, &trimmed, "extra section")?;
                        extra_sections_raw.push(trimmed);
                    }
                } else if in_manifest && open_elements.len() == 2 && !(local == "item" && is_opf_ns)
                {
                    if let Some(slice) = raw_xml.get(pos_before..pos_after) {
                        let trimmed =
                            format!("    {}", slice.trim_start_matches('\u{feff}').trim());
                        track_raw_bytes(&mut raw_section_bytes, &trimmed, "manifest element")?;
                        manifest_unknown_raw.push(trimmed);
                    }
                } else if in_metadata && metadata_depth == 0 {
                    if metadata.len() >= MAX_OPF_ITEMS {
                        return Err(EpubError::invalid_opf(format!(
                            "OPF metadata entry count exceeds limit ({MAX_OPF_ITEMS})"
                        )));
                    }
                    metadata.push(make_meta_entry(
                        &mut next_uid,
                        qname,
                        &local,
                        elem_ns.as_deref(),
                        attrs,
                    ));
                } else if in_metadata && metadata_depth > 0 {
                    active_entry_has_nested = true;
                    if let Some(entry) = active_entry.as_mut() {
                        if !entry.value.is_empty()
                            && !entry.value.ends_with(|c: char| c.is_whitespace())
                        {
                            entry.value.push(' ');
                        }
                    }
                } else if in_manifest && local == "item" && is_opf_ns && open_elements.len() == 2 {
                    if manifest.len() >= MAX_OPF_ITEMS {
                        return Err(EpubError::invalid_opf(format!(
                            "OPF manifest item count exceeds limit ({MAX_OPF_ITEMS})"
                        )));
                    }
                    let (item, extras) = item_from_attrs(attrs);
                    if !item.id.is_empty() {
                        let occ = *manifest_id_counts
                            .entry(item.id.clone())
                            .and_modify(|c| *c += 1)
                            .or_insert(0);
                        if !extras.is_empty() {
                            manifest_extra_attrs.insert((item.id.clone(), occ), extras);
                        }
                    }
                    manifest.push(item);
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(entry) = active_entry.as_mut() {
                    entry.value.push_str(
                        &quick_xml::escape::unescape(&t.xml10_content())
                            .map_err(|e| EpubError::invalid_opf(e.to_string()))?,
                    );
                }
            }
            Ok(Event::CData(c)) => {
                if let Some(entry) = active_entry.as_mut() {
                    entry.value.push_str(c.as_ref());
                }
            }
            Ok(Event::GeneralRef(r)) => {
                if let Some(entry) = active_entry.as_mut() {
                    let reference = format!("&{};", r.xml10_content());
                    let pos = reader.buffer_position();
                    entry
                        .value
                        .push_str(&quick_xml::escape::unescape(&reference).map_err(|e| {
                            EpubError::invalid_opf(format!(
                                "Unknown or invalid XML entity '{reference}' at byte {pos}: {e}"
                            ))
                        })?);
                }
            }
            Ok(Event::End(e)) => {
                let pos_after = reader.buffer_position() as usize;
                let qname = e.name().as_ref().to_owned();
                match open_elements.pop() {
                    Some(open) if open == qname => {}
                    _ => {
                        return Err(EpubError::invalid_opf(format!(
                            "OPF XML parse error: unexpected closing tag </{qname}>"
                        )))
                    }
                }
                if open_elements.is_empty() {
                    root_closed = true;
                }
                let closed_ns = ns_scopes
                    .last()
                    .and_then(|_| resolve_element_ns(&ns_scopes, &qname).map(str::to_owned));
                ns_scopes.pop();
                let is_opf_ns = is_opf_or_undeclared(closed_ns.as_deref());
                let closed_depth = open_elements.len() + 1;
                let local = local_name(&qname);
                if let Some((start, target_depth)) = spine_span {
                    if closed_depth == target_depth {
                        spine_span = None;
                        if let Some(slice) = raw_xml.get(start..pos_after) {
                            let trimmed =
                                format!("  {}", slice.trim_start_matches('\u{feff}').trim());
                            track_raw_bytes(&mut raw_section_bytes, &trimmed, "spine section")?;
                            spine_raw = Some(trimmed);
                        }
                    }
                }
                if let Some((start, target_depth)) = guide_span {
                    if closed_depth == target_depth {
                        guide_span = None;
                        if let Some(slice) = raw_xml.get(start..pos_after) {
                            let trimmed =
                                format!("  {}", slice.trim_start_matches('\u{feff}').trim());
                            track_raw_bytes(&mut raw_section_bytes, &trimmed, "guide section")?;
                            guide_raw = Some(trimmed);
                        }
                    }
                }
                if let Some((start, target_depth)) = extra_section_span {
                    if closed_depth == target_depth {
                        extra_section_span = None;
                        if let Some(slice) = raw_xml.get(start..pos_after) {
                            let trimmed =
                                format!("  {}", slice.trim_start_matches('\u{feff}').trim());
                            track_raw_bytes(&mut raw_section_bytes, &trimmed, "extra section")?;
                            extra_sections_raw.push(trimmed);
                        }
                    }
                }
                if let Some((start, target_depth)) = manifest_unknown_span {
                    if closed_depth == target_depth {
                        manifest_unknown_span = None;
                        if let Some(slice) = raw_xml.get(start..pos_after) {
                            let trimmed =
                                format!("    {}", slice.trim_start_matches('\u{feff}').trim());
                            track_raw_bytes(&mut raw_section_bytes, &trimmed, "manifest element")?;
                            manifest_unknown_raw.push(trimmed);
                        }
                    }
                }
                if local == "metadata" && is_opf_ns && in_metadata && closed_depth == 2 {
                    if let Some(entry) = active_entry.take() {
                        metadata.push(entry);
                    }
                    metadata_depth = 0;
                    active_entry_start = None;
                    active_entry_has_nested = false;
                    in_metadata = false;
                } else if local == "manifest" && is_opf_ns && in_manifest && closed_depth == 2 {
                    in_manifest = false;
                } else if in_metadata && metadata_depth > 0 {
                    metadata_depth -= 1;
                    if metadata_depth == 0 {
                        if let Some(mut entry) = active_entry.take() {
                            // NO2-10: metadata values are preserved
                            // verbatim, not trimmed — except CR/LF at the
                            // edges, which is pretty-printing/line-ending
                            // noise (XML line-ending normalization), not
                            // content. Spaces/tabs stay.
                            entry.value = entry
                                .value
                                .trim_matches(|c| c == '\r' || c == '\n')
                                .to_string();
                            if active_entry_has_nested {
                                if let Some(raw_el) =
                                    active_entry_start.and_then(|s| raw_xml.get(s..pos_after))
                                {
                                    let trimmed =
                                        raw_el.trim_start_matches('\u{feff}').trim().to_string();
                                    track_raw_bytes(
                                        &mut raw_section_bytes,
                                        &trimmed,
                                        "nested metadata element",
                                    )?;
                                    nested_meta_xml.insert(
                                        entry.uid,
                                        (entry.value.clone(), entry.attrs.clone(), trimmed),
                                    );
                                }
                            }
                            metadata.push(entry);
                        }
                        active_entry_start = None;
                        active_entry_has_nested = false;
                    }
                }
            }
            Ok(Event::Eof) => {
                if let Some(unclosed) = open_elements.last() {
                    return Err(EpubError::invalid_opf(format!(
                        "OPF XML parse error: unclosed element <{unclosed}>"
                    )));
                }
                break;
            }
            Err(err) => {
                return Err(EpubError::invalid_opf(format!(
                    "OPF XML parse error: {err}"
                )))
            }
            Ok(Event::Comment(_)) | Ok(Event::PI(_)) | Ok(Event::DocType(_)) => {
                // NO2-10: preserve comments/PIs/DocType outside the
                // raw-captured sections. Inside metadata/manifest entries
                // they remain part of nested raw XML only; at package
                // level they join extra sections (relative order among
                // themselves preserved, emitted after guide), before the
                // root they stay in the prolog, after it in the epilog.
                let pos_after = reader.buffer_position() as usize;
                let in_raw_span = spine_span.is_some()
                    || guide_span.is_some()
                    || extra_section_span.is_some()
                    || manifest_unknown_span.is_some();
                if !in_raw_span && !in_metadata && !in_manifest {
                    if let Some(slice) = raw_xml.get(pos_before..pos_after) {
                        let raw = slice.trim_start_matches('\u{feff}').trim().to_string();
                        if !raw.is_empty() {
                            track_raw_bytes(&mut raw_section_bytes, &raw, "comment/PI")?;
                            if root_closed {
                                epilog_raw.push(raw);
                            } else if open_elements.is_empty() {
                                prolog_raw.push(raw);
                            } else if open_elements.len() == 1 {
                                extra_sections_raw.push(format!("  {raw}"));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        buf.clear();
    }

    if !saw_package_root {
        return Err(EpubError::invalid_opf(
            "OPF XML parse error: missing <package> root element",
        ));
    }
    let spine_raw = spine_raw.ok_or_else(|| {
        EpubError::invalid_opf("OPF XML parse error: missing required <spine> element")
    })?;

    // NO-11 / AUD-13: parse and validate version; preserve original version
    // string (e.g. "3.2", "2.0.1") for lossless round-trip. Missing becomes "3.0".
    let raw_version = package_attrs
        .get("version")
        .cloned()
        .unwrap_or_else(|| "3.0".into());
    let version = EpubVersion::parse_opf_version(&raw_version).ok_or_else(|| {
        EpubError::invalid_opf(format!("unsupported OPF version '{raw_version}'"))
    })?;
    package_attrs
        .entry("version".into())
        .or_insert_with(|| version.as_str().into());

    if !package_attrs.contains_key("xmlns") {
        package_attrs.insert("xmlns".into(), "http://www.idpf.org/2007/opf".into());
    }
    let raw_uses_opf_prefix = spine_raw.contains("<opf:")
        || spine_raw.contains("</opf:")
        || guide_raw
            .as_deref()
            .is_some_and(|g| g.contains("<opf:") || g.contains("</opf:"))
        || extra_sections_raw
            .iter()
            .any(|s| s.contains("<opf:") || s.contains("</opf:"));
    if raw_uses_opf_prefix && !package_attrs.contains_key("xmlns:opf") {
        package_attrs.insert("xmlns:opf".into(), "http://www.idpf.org/2007/opf".into());
    }
    if !metadata_attrs.contains_key("xmlns:dc") {
        metadata_attrs.insert("xmlns:dc".into(), "http://purl.org/dc/elements/1.1/".into());
    }
    if version == EpubVersion::V2 && !metadata_attrs.contains_key("xmlns:opf") {
        metadata_attrs.insert("xmlns:opf".into(), "http://www.idpf.org/2007/opf".into());
    }

    Ok(OpfDocument {
        version,
        raw_version,
        package_attrs,
        metadata_attrs,
        manifest_attrs,
        metadata,
        manifest,
        spine_raw,
        guide_raw,
        nested_meta_xml,
        manifest_extra_attrs,
        extra_sections_raw,
        manifest_unknown_raw,
        prolog_raw,
        epilog_raw,
        next_uid,
    })
}

pub fn serialize_opf_document(doc: &OpfDocument) -> Result<Vec<u8>> {
    let mut writer = Writer::new_with_indent(Cursor::new(Vec::new()), ' ', 2);
    writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("utf-8"), None)))?;
    for raw in &doc.prolog_raw {
        validate_xml10_text("OPF prolog", raw)?;
        writer.get_mut().write_all(b"\n")?;
        writer.get_mut().write_all(raw.as_bytes())?;
    }

    let mut pkg = BytesStart::new("package");
    for (k, v) in &doc.package_attrs {
        if !crate::types::is_valid_xml_qname(k) {
            return Err(EpubError::invalid_opf(format!(
                "Invalid XML attribute name '{k}' on <package>"
            )));
        }
        validate_xml10_text(&format!("attribute '{k}' on <package>"), v)?;
        pkg.push_attribute((k.as_str(), v.as_str()));
    }
    writer.write_event(Event::Start(pkg))?;

    let mut meta_open = BytesStart::new("metadata");
    for (k, v) in &doc.metadata_attrs {
        if !crate::types::is_valid_xml_qname(k) {
            return Err(EpubError::invalid_opf(format!(
                "Invalid XML attribute name '{k}' on <metadata>"
            )));
        }
        validate_xml10_text(&format!("attribute '{k}' on <metadata>"), v)?;
        meta_open.push_attribute((k.as_str(), v.as_str()));
    }
    writer.write_event(Event::Start(meta_open))?;

    for entry in &doc.metadata {
        if let Some((orig_val, orig_attrs, raw_el)) = doc.nested_meta_xml.get(&entry.uid) {
            if entry.value == *orig_val && entry.attrs == *orig_attrs {
                validate_xml10_text(&format!("nested metadata <{}>", entry.name), raw_el)?;
                writer.get_mut().write_all(b"\n    ")?;
                writer.get_mut().write_all(raw_el.as_bytes())?;
                continue;
            }
        }
        if !crate::types::is_valid_xml_qname(&entry.name) {
            return Err(EpubError::invalid_opf(format!(
                "Invalid XML element name '{}'",
                entry.name
            )));
        }
        let mut el = BytesStart::new(entry.name.as_str());
        for (k, v) in &entry.attrs {
            if !crate::types::is_valid_xml_qname(k) {
                return Err(EpubError::invalid_opf(format!(
                    "Invalid XML attribute name '{k}' on <{}>",
                    entry.name
                )));
            }
            validate_xml10_text(&format!("attribute '{k}' on <{}>", entry.name), v)?;
            el.push_attribute((k.as_str(), v.as_str()));
        }
        validate_xml10_text(&format!("element <{}>", entry.name), &entry.value)?;
        if entry.value.is_empty() && entry.kind != MetaKind::DublinCore {
            writer.write_event(Event::Empty(el))?;
        } else {
            writer.write_event(Event::Start(el))?;
            writer.write_event(Event::Text(BytesText::new(&entry.value)))?;
            writer.write_event(Event::End(BytesEnd::new(entry.name.as_str())))?;
        }
    }
    writer.write_event(Event::End(BytesEnd::new("metadata")))?;

    let mut manifest_open = BytesStart::new("manifest");
    for (k, v) in &doc.manifest_attrs {
        if !crate::types::is_valid_xml_qname(k) {
            return Err(EpubError::invalid_opf(format!(
                "Invalid XML attribute name '{k}' on <manifest>"
            )));
        }
        validate_xml10_text(&format!("attribute '{k}' on <manifest>"), v)?;
        manifest_open.push_attribute((k.as_str(), v.as_str()));
    }
    writer.write_event(Event::Start(manifest_open))?;
    let mut manifest_id_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for item in &doc.manifest {
        validate_xml10_text("manifest item id", &item.id)?;
        validate_xml10_text("manifest item href", &item.href)?;
        validate_xml10_text("manifest item media-type", &item.media_type)?;
        let mut el = BytesStart::new("item");
        el.push_attribute(("id", item.id.as_str()));
        el.push_attribute(("href", item.href.as_str()));
        el.push_attribute(("media-type", item.media_type.as_str()));
        if let Some(props) = item.properties.as_deref().filter(|s| !s.is_empty()) {
            validate_xml10_text("manifest item properties", props)?;
            el.push_attribute(("properties", props));
        }
        let occ = *manifest_id_counts
            .entry(item.id.as_str())
            .and_modify(|c| *c += 1)
            .or_insert(0);
        if let Some(extras) = doc.manifest_extra_attrs.get(&(item.id.clone(), occ)) {
            for (k, v) in extras {
                if matches!(k.as_str(), "id" | "href" | "media-type" | "properties") {
                    continue;
                }
                if !crate::types::is_valid_xml_qname(k) {
                    return Err(EpubError::invalid_opf(format!(
                        "Invalid XML attribute name '{k}' on <item id=\"{}\">",
                        item.id
                    )));
                }
                validate_xml10_text(&format!("attribute '{k}' on <item id=\"{}\">", item.id), v)?;
                el.push_attribute((k.as_str(), v.as_str()));
            }
        }
        writer.write_event(Event::Empty(el))?;
    }
    for raw in &doc.manifest_unknown_raw {
        validate_xml10_text("raw manifest element", raw)?;
        writer.get_mut().write_all(b"\n")?;
        writer.get_mut().write_all(raw.as_bytes())?;
    }
    writer.write_event(Event::End(BytesEnd::new("manifest")))?;

    validate_xml10_text("raw <spine>", &doc.spine_raw)?;
    let mut out = String::from_utf8(writer.into_inner().into_inner())?;
    out.push('\n');
    out.push_str(&doc.spine_raw);
    out.push('\n');
    if let Some(guide) = &doc.guide_raw {
        validate_xml10_text("raw <guide>", guide)?;
        out.push_str(guide);
        out.push('\n');
    }
    for section in &doc.extra_sections_raw {
        validate_xml10_text("raw package section", section)?;
        out.push_str(section);
        out.push('\n');
    }
    out.push_str("</package>\n");
    for raw in &doc.epilog_raw {
        validate_xml10_text("OPF epilog", raw)?;
        out.push_str(raw);
        out.push('\n');
    }
    Ok(out.into_bytes())
}

fn read_attrs(e: &BytesStart<'_>) -> Result<BTreeMap<String, String>> {
    // NO-03: attribute errors (bad entities, duplicates) propagate instead
    // of silently dropping the attribute.
    let mut map = BTreeMap::new();
    for attr in e.attributes() {
        if map.len() >= MAX_OPF_ATTRS_PER_ELEMENT {
            return Err(EpubError::invalid_opf(format!(
                "OPF XML attribute count exceeds limit ({MAX_OPF_ATTRS_PER_ELEMENT})"
            )));
        }
        let attr =
            attr.map_err(|err| EpubError::invalid_opf(format!("OPF XML attribute error: {err}")))?;
        let key = attr.key.as_ref().to_owned();
        let val = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|err| {
                EpubError::invalid_opf(format!("OPF XML attribute value error: {err}"))
            })?;
        if map.insert(key.clone(), val.into_owned()).is_some() {
            return Err(EpubError::invalid_opf(format!(
                "OPF XML duplicate attribute '{key}'"
            )));
        }
    }
    Ok(map)
}

fn extract_ns_scope(attrs: &BTreeMap<String, String>) -> BTreeMap<Option<String>, String> {
    let mut scope = BTreeMap::new();
    for (k, v) in attrs {
        if k == "xmlns" {
            scope.insert(None, v.trim().to_string());
        } else if let Some(prefix) = k.strip_prefix("xmlns:") {
            if !prefix.is_empty() {
                scope.insert(Some(prefix.to_string()), v.trim().to_string());
            }
        }
    }
    scope
}

fn resolve_element_ns<'a>(
    scopes: &'a [BTreeMap<Option<String>, String>],
    qname: &str,
) -> Option<&'a str> {
    let key = qname.split_once(':').map(|(p, _)| p.to_string());
    for scope in scopes.iter().rev() {
        if let Some(uri) = scope.get(&key) {
            return (!uri.is_empty()).then_some(uri.as_str());
        }
    }
    None
}

fn is_opf_or_undeclared(ns: Option<&str>) -> bool {
    ns.is_none_or(|uri| uri == OPF_NS)
}

fn item_from_attrs(
    mut attrs: BTreeMap<String, String>,
) -> (ManifestItem, BTreeMap<String, String>) {
    let item = ManifestItem {
        id: attrs.remove("id").unwrap_or_default(),
        href: attrs.remove("href").unwrap_or_default(),
        media_type: attrs.remove("media-type").unwrap_or_default(),
        properties: attrs.remove("properties"),
    };
    (item, attrs)
}

fn local_name(qname: &str) -> &str {
    qname.rsplit(':').next().unwrap_or(qname)
}

fn make_meta_entry(
    next_uid: &mut u64,
    name: String,
    local: &str,
    ns: Option<&str>,
    attrs: BTreeMap<String, String>,
) -> MetaEntry {
    let uid = *next_uid;
    *next_uid += 1;
    let kind = if ns == Some(DC_NS) || (ns.is_none() && name.starts_with("dc:")) {
        MetaKind::DublinCore
    } else if local == "meta" && is_opf_or_undeclared(ns) {
        MetaKind::Meta
    } else if local == "link" && is_opf_or_undeclared(ns) {
        MetaKind::Link
    } else {
        MetaKind::Other
    };
    MetaEntry {
        uid,
        kind,
        name,
        value: String::new(),
        attrs,
    }
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ`, std-only (NO2-12: chrono
/// was unmaintained and used for exactly this one timestamp).
pub fn utc_now_iso8601() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_utc_iso8601(secs)
}

/// Formats Unix seconds as UTC ISO-8601 (civil-from-days algorithm).
pub fn format_utc_iso8601(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400);
    let (hour, minute, second) = (
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60,
    );
    // Howard Hinnant's civil_from_days, epoch shifted to 0000-03-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}
