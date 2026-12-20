use crate::types::{EpubVersion, ManifestItem, MetaEntry, MetaKind};
use anyhow::{bail, Result};
use chrono::Utc;
use quick_xml::{
    events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event},
    Reader, Writer, XmlVersion,
};
use std::{collections::BTreeMap, io::Cursor};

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

    let mut in_metadata = false;
    let mut in_manifest = false;
    let mut metadata_depth = 0usize;
    let mut active_entry: Option<MetaEntry> = None;
    let mut open_elements: Vec<String> = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let qname = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                open_elements.push(qname.clone());
                let local = local_name(&qname).to_owned();
                let attrs = read_attrs(&e);

                if local == "package" {
                    package_attrs = attrs;
                } else if local == "metadata" && !in_metadata {
                    in_metadata = true;
                    metadata_depth = 0;
                    metadata_attrs = attrs;
                } else if local == "manifest" && !in_manifest {
                    in_manifest = true;
                } else if in_metadata {
                    if metadata_depth == 0 {
                        active_entry = Some(make_meta_entry(&mut next_uid, qname, &local, attrs));
                    }
                    metadata_depth += 1;
                } else if in_manifest && local == "item" {
                    manifest.push(item_from_attrs(attrs));
                }
            }
            Ok(Event::Empty(e)) => {
                let qname = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let local = local_name(&qname).to_owned();
                let attrs = read_attrs(&e);
                if in_metadata && metadata_depth == 0 {
                    metadata.push(make_meta_entry(&mut next_uid, qname, &local, attrs));
                } else if in_manifest && local == "item" {
                    manifest.push(item_from_attrs(attrs));
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(entry) = active_entry.as_mut() {
                    entry
                        .value
                        .push_str(&quick_xml::escape::unescape(&t.xml10_content()?)?);
                }
            }
            Ok(Event::GeneralRef(r)) => {
                if let Some(entry) = active_entry.as_mut() {
                    let reference = format!("&{};", r.xml10_content()?);
                    entry
                        .value
                        .push_str(&quick_xml::escape::unescape(&reference)?);
                }
            }
            Ok(Event::End(e)) => {
                let qname = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                match open_elements.pop() {
                    Some(open) if open == qname => {}
                    _ => bail!("OPF XML parse error: unexpected closing tag </{qname}>"),
                }
                let local = local_name(&qname);
                if local == "metadata" && in_metadata {
                    if let Some(mut entry) = active_entry.take() {
                        entry.value = entry.value.trim().to_string();
                        metadata.push(entry);
                    }
                    metadata_depth = 0;
                    in_metadata = false;
                } else if local == "manifest" && in_manifest {
                    in_manifest = false;
                } else if in_metadata && metadata_depth > 0 {
                    metadata_depth -= 1;
                    if metadata_depth == 0 {
                        if let Some(mut entry) = active_entry.take() {
                            entry.value = entry.value.trim().to_string();
                            metadata.push(entry);
                        }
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

    let raw_version = package_attrs
        .get("version")
        .cloned()
        .unwrap_or_else(|| "3.0".into());
    let version = EpubVersion::from_opf_version(&raw_version);

    let spine_raw = extract_section(&raw_xml, "spine").unwrap_or_else(|| "  <spine/>".into());
    let guide_raw = extract_section(&raw_xml, "guide");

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
    out.push_str("</package>\n");
    Ok(out.into_bytes())
}

fn read_attrs(e: &BytesStart<'_>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
        if let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0) {
            map.insert(key, val.into_owned());
        }
    }
    map
}

fn item_from_attrs(attrs: BTreeMap<String, String>) -> ManifestItem {
    ManifestItem {
        id: attrs.get("id").cloned().unwrap_or_default(),
        href: attrs.get("href").cloned().unwrap_or_default(),
        media_type: attrs.get("media-type").cloned().unwrap_or_default(),
        properties: attrs.get("properties").cloned(),
    }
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

fn extract_section(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut search_from = 0usize;

    while search_from < xml.len() {
        let rest = &xml[search_from..];
        let next_comment = rest.find("<!--");
        let next_open = rest.find(&open);

        if let Some(comment_rel) = next_comment {
            if next_open.map(|o| comment_rel < o).unwrap_or(true) {
                let comment_start = search_from + comment_rel;
                let comment_end = xml[comment_start + 4..].find("-->")?;
                search_from = comment_start + 4 + comment_end + 3;
                continue;
            }
        }

        let open_rel = next_open?;
        let start = search_from + open_rel;
        let after_name = start + open.len();
        let next_ch = xml[after_name..].chars().next()?;
        if !(next_ch.is_ascii_whitespace() || next_ch == '>' || next_ch == '/') {
            search_from = after_name;
            continue;
        }

        // Find the end of the opening tag while ignoring `>` inside quoted attribute values.
        let mut quote: Option<char> = None;
        let mut tag_end: Option<usize> = None;
        for (offset, ch) in xml[after_name..].char_indices() {
            match quote {
                Some(q) if ch == q => quote = None,
                Some(_) => {}
                None if ch == '"' || ch == '\'' => quote = Some(ch),
                None if ch == '>' => {
                    tag_end = Some(after_name + offset);
                    break;
                }
                None => {}
            }
        }
        let open_gt = tag_end?;
        if xml[..open_gt].trim_end().ends_with('/') {
            return Some(format!("  {}", &xml[start..=open_gt]));
        }

        let close_rel = xml[open_gt + 1..].find(&close)?;
        let end = open_gt + 1 + close_rel + close.len();
        return Some(format!("  {}", &xml[start..end]));
    }
    None
}
