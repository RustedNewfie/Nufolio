use crate::types::{EpubVersion, ManifestItem, MetaEntry, MetaKind};
use anyhow::{bail, Result};
use chrono::Utc;
use quick_xml::{
    events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event},
    Reader, Writer, XmlVersion,
};
use std::{
    collections::BTreeMap,
    io::{Cursor, Write},
};

type NestedMetaXml = (String, BTreeMap<String, String>, String);

/// Parsed OPF package preserving package attributes, metadata order, manifest, spine, and guide XML.
#[derive(Clone, Debug)]
pub struct OpfDocument {
    pub version: EpubVersion,
    pub raw_version: String,
    pub package_attrs: BTreeMap<String, String>,
    pub metadata_attrs: BTreeMap<String, String>,
    pub metadata: Vec<MetaEntry>,
    pub manifest: Vec<ManifestItem>,
    pub spine_raw: String,
    pub guide_raw: Option<String>,
    nested_meta_xml: BTreeMap<u64, NestedMetaXml>,
    manifest_extra_attrs: BTreeMap<String, BTreeMap<String, String>>,
    extra_sections_raw: Vec<String>,
    next_uid: u64,
}

impl OpfDocument {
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

    /// Drops preserved extra manifest attributes for removed item IDs (NO-06),
    /// so a later import reusing an ID cannot resurrect stale attributes.
    pub fn purge_manifest_extra_attrs(&mut self, ids: &[String]) {
        for id in ids {
            self.manifest_extra_attrs.remove(id);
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

    /// Updates or inserts EPUB 3 `dcterms:modified` in strict UTC `YYYY-MM-DDThh:mm:ssZ` format.
    pub fn set_modified_timestamp(&mut self, iso_utc: &str) {
        if let Some(entry) = self
            .metadata
            .iter_mut()
            .find(|m| m.kind == MetaKind::Meta && m.property() == Some("dcterms:modified"))
        {
            entry.value = iso_utc.to_string();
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
        let now = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        self.set_modified_timestamp(&now);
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

pub fn parse_opf_document(xml_bytes: &[u8]) -> Result<OpfDocument> {
    let raw_xml = std::str::from_utf8(xml_bytes)?.to_string();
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
    let mut manifest_extra_attrs: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut spine_span: Option<(usize, usize)> = None;
    let mut guide_span: Option<(usize, usize)> = None;
    let mut extra_section_span: Option<(usize, usize)> = None;
    let mut spine_raw: Option<String> = None;
    let mut guide_raw: Option<String> = None;
    let mut extra_sections_raw: Vec<String> = Vec::new();
    let mut open_elements: Vec<String> = Vec::new();
    let mut buf = Vec::new();

    loop {
        let pos_before = reader.buffer_position() as usize;
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let qname = e.name().as_ref().to_owned();
                let local = local_name(&qname).to_owned();
                if open_elements.is_empty() {
                    if saw_package_root {
                        bail!("OPF XML parse error: multiple root elements found (<{qname}>)");
                    }
                    if local != "package" {
                        bail!(
                            "OPF XML parse error: expected <package> root element, found <{qname}>"
                        );
                    }
                    saw_package_root = true;
                }
                let parent_depth = open_elements.len();
                open_elements.push(qname.clone());
                let attrs = read_attrs(&e);

                if parent_depth == 0 && local == "package" {
                    package_attrs = attrs;
                } else if parent_depth == 1 && local == "metadata" && !in_metadata {
                    in_metadata = true;
                    metadata_depth = 0;
                    metadata_attrs = attrs;
                } else if parent_depth == 1 && local == "manifest" && !in_manifest {
                    in_manifest = true;
                } else if parent_depth == 1
                    && local == "spine"
                    && spine_raw.is_none()
                    && spine_span.is_none()
                {
                    spine_span = Some((pos_before, open_elements.len()));
                } else if parent_depth == 1
                    && local == "guide"
                    && guide_raw.is_none()
                    && guide_span.is_none()
                {
                    guide_span = Some((pos_before, open_elements.len()));
                } else if parent_depth == 1
                    && (local == "bindings" || local == "collection")
                    && extra_section_span.is_none()
                {
                    extra_section_span = Some((pos_before, open_elements.len()));
                } else if in_metadata {
                    if metadata_depth == 0 {
                        active_entry = Some(make_meta_entry(&mut next_uid, qname, &local, attrs));
                        active_entry_start = Some(pos_before);
                        active_entry_has_nested = false;
                    } else {
                        active_entry_has_nested = true;
                    }
                    metadata_depth += 1;
                } else if in_manifest && local == "item" && parent_depth == 2 {
                    let (item, extras) = item_from_attrs(attrs);
                    if !extras.is_empty() && !item.id.is_empty() {
                        manifest_extra_attrs.insert(item.id.clone(), extras);
                    }
                    manifest.push(item);
                }
            }
            Ok(Event::Empty(e)) => {
                let pos_after = reader.buffer_position() as usize;
                let qname = e.name().as_ref().to_owned();
                let local = local_name(&qname).to_owned();
                if open_elements.is_empty() {
                    if saw_package_root {
                        bail!("OPF XML parse error: multiple root elements found (<{qname}>)");
                    }
                    if local != "package" {
                        bail!(
                            "OPF XML parse error: expected <package> root element, found <{qname}>"
                        );
                    }
                    saw_package_root = true;
                    package_attrs = read_attrs(&e);
                } else if open_elements.len() == 1
                    && local == "spine"
                    && spine_raw.is_none()
                    && spine_span.is_none()
                {
                    if let Some(slice) = raw_xml.get(pos_before..pos_after) {
                        spine_raw =
                            Some(format!("  {}", slice.trim_start_matches('\u{feff}').trim()));
                    }
                } else if open_elements.len() == 1
                    && local == "guide"
                    && guide_raw.is_none()
                    && guide_span.is_none()
                {
                    if let Some(slice) = raw_xml.get(pos_before..pos_after) {
                        guide_raw =
                            Some(format!("  {}", slice.trim_start_matches('\u{feff}').trim()));
                    }
                } else if open_elements.len() == 1
                    && (local == "bindings" || local == "collection")
                    && extra_section_span.is_none()
                {
                    if let Some(slice) = raw_xml.get(pos_before..pos_after) {
                        extra_sections_raw
                            .push(format!("  {}", slice.trim_start_matches('\u{feff}').trim()));
                    }
                } else if in_metadata && metadata_depth == 0 {
                    let attrs = read_attrs(&e);
                    metadata.push(make_meta_entry(&mut next_uid, qname, &local, attrs));
                } else if in_metadata && metadata_depth > 0 {
                    active_entry_has_nested = true;
                } else if in_manifest && local == "item" && open_elements.len() == 2 {
                    let attrs = read_attrs(&e);
                    let (item, extras) = item_from_attrs(attrs);
                    if !extras.is_empty() && !item.id.is_empty() {
                        manifest_extra_attrs.insert(item.id.clone(), extras);
                    }
                    manifest.push(item);
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(entry) = active_entry.as_mut() {
                    entry
                        .value
                        .push_str(&quick_xml::escape::unescape(&t.xml10_content())?);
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
                    entry
                        .value
                        .push_str(&quick_xml::escape::unescape(&reference)?);
                }
            }
            Ok(Event::End(e)) => {
                let pos_after = reader.buffer_position() as usize;
                let qname = e.name().as_ref().to_owned();
                match open_elements.pop() {
                    Some(open) if open == qname => {}
                    _ => bail!("OPF XML parse error: unexpected closing tag </{qname}>"),
                }
                let closed_depth = open_elements.len() + 1;
                let local = local_name(&qname);
                if let Some((start, target_depth)) = spine_span {
                    if closed_depth == target_depth {
                        spine_span = None;
                        if let Some(slice) = raw_xml.get(start..pos_after) {
                            spine_raw =
                                Some(format!("  {}", slice.trim_start_matches('\u{feff}').trim()));
                        }
                    }
                }
                if let Some((start, target_depth)) = guide_span {
                    if closed_depth == target_depth {
                        guide_span = None;
                        if let Some(slice) = raw_xml.get(start..pos_after) {
                            guide_raw =
                                Some(format!("  {}", slice.trim_start_matches('\u{feff}').trim()));
                        }
                    }
                }
                if let Some((start, target_depth)) = extra_section_span {
                    if closed_depth == target_depth {
                        extra_section_span = None;
                        if let Some(slice) = raw_xml.get(start..pos_after) {
                            extra_sections_raw
                                .push(format!("  {}", slice.trim_start_matches('\u{feff}').trim()));
                        }
                    }
                }
                if local == "metadata" && in_metadata && closed_depth == 2 {
                    if let Some(mut entry) = active_entry.take() {
                        entry.value = entry.value.trim().to_string();
                        metadata.push(entry);
                    }
                    metadata_depth = 0;
                    active_entry_start = None;
                    active_entry_has_nested = false;
                    in_metadata = false;
                } else if local == "manifest" && in_manifest && closed_depth == 2 {
                    in_manifest = false;
                } else if in_metadata && metadata_depth > 0 {
                    metadata_depth -= 1;
                    if metadata_depth == 0 {
                        if let Some(mut entry) = active_entry.take() {
                            entry.value = entry.value.trim().to_string();
                            if active_entry_has_nested {
                                if let Some(raw_el) =
                                    active_entry_start.and_then(|s| raw_xml.get(s..pos_after))
                                {
                                    nested_meta_xml.insert(
                                        entry.uid,
                                        (
                                            entry.value.clone(),
                                            entry.attrs.clone(),
                                            raw_el
                                                .trim_start_matches('\u{feff}')
                                                .trim()
                                                .to_string(),
                                        ),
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
                    bail!("OPF XML parse error: unclosed element <{unclosed}>");
                }
                break;
            }
            Err(err) => bail!("OPF XML parse error: {err}"),
            _ => {}
        }
        buf.clear();
    }

    if !saw_package_root {
        bail!("OPF XML parse error: missing <package> root element");
    }
    let spine_raw = spine_raw
        .ok_or_else(|| anyhow::anyhow!("OPF XML parse error: missing required <spine> element"))?;

    let raw_version = package_attrs
        .get("version")
        .cloned()
        .unwrap_or_else(|| "3.0".into());
    let version = EpubVersion::from_opf_version(&raw_version);

    if !package_attrs.contains_key("xmlns") {
        package_attrs.insert("xmlns".into(), "http://www.idpf.org/2007/opf".into());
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
        metadata,
        manifest,
        spine_raw,
        guide_raw,
        nested_meta_xml,
        manifest_extra_attrs,
        extra_sections_raw,
        next_uid,
    })
}

pub fn serialize_opf_document(doc: &OpfDocument) -> Result<Vec<u8>> {
    let mut writer = Writer::new_with_indent(Cursor::new(Vec::new()), b' ', 2);
    writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("utf-8"), None)))?;

    let mut pkg = BytesStart::new("package");
    for (k, v) in &doc.package_attrs {
        pkg.push_attribute((k.as_str(), v.as_str()));
    }
    writer.write_event(Event::Start(pkg))?;

    let mut meta_open = BytesStart::new("metadata");
    for (k, v) in &doc.metadata_attrs {
        meta_open.push_attribute((k.as_str(), v.as_str()));
    }
    writer.write_event(Event::Start(meta_open))?;

    for entry in &doc.metadata {
        if let Some((orig_val, orig_attrs, raw_el)) = doc.nested_meta_xml.get(&entry.uid) {
            if entry.value == *orig_val && entry.attrs == *orig_attrs {
                writer.get_mut().write_all(b"\n    ")?;
                writer.get_mut().write_all(raw_el.as_bytes())?;
                continue;
            }
        }
        let mut el = BytesStart::new(entry.name.as_str());
        for (k, v) in &entry.attrs {
            el.push_attribute((k.as_str(), v.as_str()));
        }
        if entry.value.is_empty() && entry.kind == MetaKind::Meta {
            writer.write_event(Event::Empty(el))?;
        } else {
            writer.write_event(Event::Start(el))?;
            writer.write_event(Event::Text(BytesText::new(&entry.value)))?;
            writer.write_event(Event::End(BytesEnd::new(entry.name.as_str())))?;
        }
    }
    writer.write_event(Event::End(BytesEnd::new("metadata")))?;

    writer.write_event(Event::Start(BytesStart::new("manifest")))?;
    for item in &doc.manifest {
        let mut el = BytesStart::new("item");
        el.push_attribute(("id", item.id.as_str()));
        el.push_attribute(("href", item.href.as_str()));
        el.push_attribute(("media-type", item.media_type.as_str()));
        if let Some(props) = item.properties.as_deref().filter(|s| !s.is_empty()) {
            el.push_attribute(("properties", props));
        }
        if let Some(extras) = doc.manifest_extra_attrs.get(&item.id) {
            for (k, v) in extras {
                if matches!(k.as_str(), "id" | "href" | "media-type" | "properties") {
                    continue;
                }
                el.push_attribute((k.as_str(), v.as_str()));
            }
        }
        writer.write_event(Event::Empty(el))?;
    }
    writer.write_event(Event::End(BytesEnd::new("manifest")))?;

    let mut out = String::from_utf8(writer.into_inner().into_inner())?;
    out.push('\n');
    out.push_str(&doc.spine_raw);
    out.push('\n');
    if let Some(guide) = &doc.guide_raw {
        out.push_str(guide);
        out.push('\n');
    }
    for section in &doc.extra_sections_raw {
        out.push_str(section);
        out.push('\n');
    }
    out.push_str("</package>\n");
    Ok(out.into_bytes())
}

fn read_attrs(e: &BytesStart<'_>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for attr in e.attributes().flatten() {
        let key = attr.key.as_ref().to_owned();
        if let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0) {
            map.insert(key, val.into_owned());
        }
    }
    map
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
    attrs: BTreeMap<String, String>,
) -> MetaEntry {
    let uid = *next_uid;
    *next_uid += 1;
    let kind = if local == "meta" {
        MetaKind::Meta
    } else {
        MetaKind::DublinCore
    };
    MetaEntry {
        uid,
        kind,
        name,
        value: String::new(),
        attrs,
    }
}
