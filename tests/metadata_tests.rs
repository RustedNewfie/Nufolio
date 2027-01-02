use nufolio_epub_editor::{
    metadata::{parse_opf_document, serialize_opf_document},
    types::{EpubVersion, MetaEntry, MetaKind},
};

const SAMPLE_OPF_3: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:12345678-1234-1234-1234-1234567890ab</dc:identifier>
    <dc:title id="t1">The Northern Crossing</dc:title>
    <meta refines="#t1" property="title-type">main</meta>
    <dc:creator id="c1">Henrik Lindholm</dc:creator>
    <meta refines="#c1" property="role" scheme="marc:relators">aut</meta>
    <dc:language>en</dc:language>
    <meta property="dcterms:modified">2025-01-01T00:00:00Z</meta>
    <meta property="calibre:custom">preserve-me</meta>
  </metadata>
  <manifest>
    <item id="cover" href="images/cover.jpg" media-type="image/jpeg" properties="cover-image"/>
    <item id="alt" href="images/alt.jpg" media-type="image/jpeg"/>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
</package>"##;

#[test]
fn parses_and_roundtrips_epub3_preserving_unknown_meta() {
    let mut doc = parse_opf_document(SAMPLE_OPF_3.as_bytes()).unwrap();
    assert_eq!(doc.version, EpubVersion::V3);
    assert_eq!(doc.first_dc("dc:title"), Some("The Northern Crossing"));
    assert_eq!(doc.active_cover_id().as_deref(), Some("cover"));

    doc.set_first_dc("dc:title", "The Northern Crossing (Revised)");
    doc.set_modified_timestamp("2026-12-20T10:00:00Z");

    let xml = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(xml.contains("The Northern Crossing (Revised)"));
    assert!(xml.contains("2026-12-20T10:00:00Z"));
    assert!(xml.contains("preserve-me"));
}

#[test]
fn switches_cover_with_epub2_fallback_for_sigil_parity() {
    let mut doc = parse_opf_document(SAMPLE_OPF_3.as_bytes()).unwrap();
    doc.set_cover_id("alt", true);
    assert_eq!(doc.active_cover_id().as_deref(), Some("alt"));

    let cover_item = doc.manifest.iter().find(|i| i.id == "alt").unwrap();
    assert!(cover_item.has_property("cover-image"));
    let old_cover = doc.manifest.iter().find(|i| i.id == "cover").unwrap();
    assert!(!old_cover.has_property("cover-image"));

    let fallback = doc
        .metadata
        .iter()
        .find(|m| m.kind == MetaKind::Meta && m.meta_name() == Some("cover"))
        .unwrap();
    assert_eq!(fallback.meta_content(), Some("alt"));
}

#[test]
fn parses_epub2_and_adds_custom_dc_entry() {
    let opf2 = r##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="BookId">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <dc:title>Fjord Almanac</dc:title>
    <dc:creator opf:role="aut">Astrid Solberg</dc:creator>
    <dc:identifier id="BookId">9780000000001</dc:identifier>
    <dc:language>nb</dc:language>
    <meta name="cover" content="cover-img"/>
  </metadata>
  <manifest>
    <item id="cover-img" href="cover.png" media-type="image/png"/>
  </manifest>
  <spine/>
</package>"##;

    let mut doc = parse_opf_document(opf2.as_bytes()).unwrap();
    assert_eq!(doc.version, EpubVersion::V2);
    assert_eq!(doc.active_cover_id().as_deref(), Some("cover-img"));

    let uid = doc.alloc_uid();
    doc.metadata
        .push(MetaEntry::new_dc(uid, "dc:subject", "Maritime"));
    let out = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(out.contains("<dc:subject>Maritime</dc:subject>"));
}

#[test]
fn escapes_xml_special_chars_and_handles_comments_and_self_closing_sections() {
    let xml = r##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" unique-identifier="uid">
  <!-- <spine><itemref idref="wrong"/></spine> -->
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:esc</dc:identifier>
    <dc:title>Sea &amp; Sky &lt;Illustrated&gt;</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine-notes>ignore</spine-notes>
  <spine/>
  <guide type="toc" href="nav.xhtml"/>
</package>"##;

    let mut doc = parse_opf_document(xml.as_bytes()).unwrap();
    assert_eq!(doc.version, EpubVersion::V3);
    assert_eq!(doc.first_dc("dc:title"), Some("Sea & Sky <Illustrated>"));
    assert_eq!(doc.spine_raw().trim(), "<spine/>");
    assert_eq!(
        doc.guide_raw().map(str::trim),
        Some("<guide type=\"toc\" href=\"nav.xhtml\"/>")
    );

    doc.set_first_dc("dc:title", "A & B <C> \"D\"");
    let out = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(out.contains("A &amp; B &lt;C&gt;"));
}

#[test]
fn rejects_malformed_xml_and_manages_cover_without_epub2_fallback() {
    assert!(parse_opf_document(b"<package><unclosed>").is_err());

    let mut doc = parse_opf_document(SAMPLE_OPF_3.as_bytes()).unwrap();
    doc.set_cover_id("alt", false);
    assert_eq!(doc.active_cover_id().as_deref(), Some("alt"));
    assert!(!doc
        .metadata
        .iter()
        .any(|m| m.kind == MetaKind::Meta && m.meta_name() == Some("cover")));

    doc.clear_cover_if_matches("cover");
    assert_eq!(doc.active_cover_id().as_deref(), Some("alt"));
    doc.clear_cover_if_matches("alt");
    assert!(doc.active_cover_id().is_none());
}

#[test]
fn rejects_non_package_root_multiple_roots_and_missing_spine() {
    assert!(parse_opf_document(b"<html/>").is_err());
    assert!(parse_opf_document(b"<html><body>Not OPF</body></html>").is_err());
    assert!(parse_opf_document(br#"<package version="3.0"><spine/></package><extra/>"#).is_err());
    assert!(parse_opf_document(
        br#"<package version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>No Spine</dc:title></metadata><manifest/></package>"#
    )
    .is_err());
}

#[test]
fn preserves_cdata_prefixed_spine_closing_whitespace_and_nested_metadata_xml() {
    let xml = r##"<?xml version="1.0" encoding="utf-8"?>
<opf:package xmlns:opf="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <opf:metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:hardened</dc:identifier>
    <dc:title><![CDATA[Storm & <Calm>]]></dc:title>
    <dc:description><p>First <em>formatted</em> paragraph.</p></dc:description>
    <dc:language>en</dc:language>
  </opf:metadata>
  <opf:manifest>
    <opf:item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </opf:manifest>
  <opf:spine toc="ncx">
    <opf:itemref idref="ch1"/>
  </opf:spine >
</opf:package>"##;

    let doc = parse_opf_document(xml.as_bytes()).unwrap();
    assert_eq!(doc.first_dc("dc:title"), Some("Storm & <Calm>"));
    assert!(doc.spine_raw().contains("<opf:itemref idref=\"ch1\"/>"));
    assert!(doc.spine_raw().contains("</opf:spine >"));

    let out = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(out.contains("Storm &amp; &lt;Calm&gt;"));
    assert!(
        out.contains("<dc:description><p>First <em>formatted</em> paragraph.</p></dc:description>")
    );
    assert!(out.contains("<opf:itemref idref=\"ch1\"/>"));
    assert!(parse_opf_document(out.as_bytes()).is_ok());
}

#[test]
fn preserves_extra_manifest_attrs_bindings_and_nested_collections() {
    let xml = r##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:extras</dc:identifier>
    <dc:title>Extras Book</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml" media-overlay="smil1" fallback="ch1-fb" data-custom="keep-me"/>
    <item id="alt" href="images/alt.png" media-type="image/png"/>
    <item id="ch1-fb" href="text/ch1.html" media-type="text/html"/>
    <item id="smil1" href="smil/ch1.smil" media-type="application/smil+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
  <bindings>
    <mediaType media-type="application/x-demo" handler="h1"/>
  </bindings>
  <collection role="set">
    <metadata><dc:title xmlns:dc="http://purl.org/dc/elements/1.1/">Outer Set</dc:title></metadata>
    <collection role="sub-set">
      <link href="text/ch1.xhtml"/>
    </collection>
  </collection>
</package>"##;

    let mut doc = parse_opf_document(xml.as_bytes()).unwrap();
    doc.set_first_dc("dc:title", "Extras Book (Edited)");
    doc.manifest.retain(|i| i.id != "alt");

    let out = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(out.contains("media-overlay=\"smil1\""));
    assert!(out.contains("fallback=\"ch1-fb\""));
    assert!(out.contains("data-custom=\"keep-me\""));
    assert!(!out.contains("id=\"alt\""));
    assert!(out.contains("<bindings>"));
    assert!(out.contains("media-type=\"application/x-demo\""));
    assert!(out.contains("<collection role=\"set\">"));
    assert!(out.contains("<collection role=\"sub-set\">"));

    // Verify a second round-trip keeps the preserved attributes and sections intact.
    let reparsed = parse_opf_document(out.as_bytes()).unwrap();
    assert_eq!(reparsed.first_dc("dc:title"), Some("Extras Book (Edited)"));
    let out2 = String::from_utf8(serialize_opf_document(&reparsed).unwrap()).unwrap();
    assert!(out2.contains("media-overlay=\"smil1\""));
    assert!(out2.contains("fallback=\"ch1-fb\""));
    assert!(out2.contains("data-custom=\"keep-me\""));
    assert!(out2.contains("<bindings>"));
    assert!(out2.contains("<collection role=\"sub-set\">"));
}

#[test]
fn rejects_invalid_xml_qnames_on_serialize() {
    let mut doc = parse_opf_document(SAMPLE_OPF_3.as_bytes()).unwrap();
    let uid = doc.alloc_uid();
    doc.metadata.push(MetaEntry::new_dc(uid, "dc:bad tag", "x"));
    assert!(serialize_opf_document(&doc).is_err());

    doc.metadata.pop();
    doc.metadata[0]
        .attrs
        .insert("bad=attr".to_string(), "val".to_string());
    assert!(serialize_opf_document(&doc).is_err());
}

#[test]
fn preserves_raw_version_and_updates_all_dcterms_modified() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.2" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:v32</dc:identifier>
    <dc:title>Version 3.2</dc:title>
    <dc:language>en</dc:language>
    <meta property="dcterms:modified">2020-01-01T00:00:00Z</meta>
    <meta property="dcterms:modified">2021-01-01T00:00:00Z</meta>
  </metadata>
  <manifest/>
  <spine/>
</package>"#;
    let mut doc = parse_opf_document(xml.as_bytes()).unwrap();
    doc.set_modified_timestamp("2026-12-28T12:00:00Z");
    let out = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(out.contains(r#"version="3.2""#), "got: {out}");
    assert_eq!(out.matches("2026-12-28T12:00:00Z").count(), 2);
}

#[test]
fn imp17_resolves_custom_dc_prefix_and_foreign_namespace_elements() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dublin="http://purl.org/dc/elements/1.1/" xmlns:ext="https://example.com/ext">
    <dublin:identifier id="uid">urn:uuid:ns-test</dublin:identifier>
    <dublin:title>Custom Prefix Book</dublin:title>
    <dublin:language>en</dublin:language>
    <ext:meta>foreign meta</ext:meta>
    <ext:link href="https://example.com"/>
  </metadata>
  <manifest>
    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;
    let doc = parse_opf_document(xml.as_bytes()).unwrap();
    assert_eq!(doc.metadata[1].kind, MetaKind::DublinCore);
    assert_eq!(doc.metadata[1].value, "Custom Prefix Book");
    assert_eq!(doc.metadata[3].kind, MetaKind::Other);
    assert_eq!(doc.metadata[4].kind, MetaKind::Other);
}

#[test]
fn imp16_rejects_excessive_opf_attributes_and_invalid_raw_section_chars() {
    let mut attrs = String::new();
    for i in 0..260 {
        attrs.push_str(&format!(" a{i}=\"v\""));
    }
    let xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata><dc:title xmlns:dc="http://purl.org/dc/elements/1.1/"{attrs}>T</dc:title></metadata><manifest/><spine/></package>"#
    );
    assert!(parse_opf_document(xml.as_bytes()).is_err());

    let mut doc = parse_opf_document(SAMPLE_OPF_3.as_bytes()).unwrap();
    doc.set_spine_raw("<spine><itemref idref=\"ch1\"/>\u{0007}</spine>".to_string());
    assert!(serialize_opf_document(&doc).is_err());
}

#[test]
fn aud13_unknown_xml_entity_reports_entity_and_position() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:test</dc:identifier>
    <dc:description>Hello&nbsp;world</dc:description>
  </metadata>
  <manifest/>
  <spine/>
</package>"#;
    let err = parse_opf_document(xml.as_bytes()).unwrap_err().to_string();
    assert!(err.contains("&nbsp;"), "expected entity name in: {err}");
    assert!(err.contains("byte "), "expected byte position in: {err}");
}

#[test]
fn no03_unknown_sections_link_and_nested_flatten_warning() {
    let opf = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:x</dc:identifier>
    <dc:title>Keep <b>nested</b> title</dc:title>
    <dc:language>en</dc:language>
    <link rel="record" href="meta.xml" media-type="application/xml"/>
    <custom-thing a="1">hello</custom-thing>
  </metadata>
  <manifest><item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/><vendor-item foo="bar"/></manifest>
  <spine><itemref idref="ch1"/></spine>
  <spine-notes><note priority="high">do not drop</note></spine-notes>
  <collection role="series"><dc:title xmlns:dc="http://purl.org/dc/elements/1.1/">Series</dc:title></collection>
</package>"#;
    let mut doc = parse_opf_document(opf.as_bytes()).unwrap();
    let link = doc
        .metadata
        .iter()
        .find(|m| m.name == "link")
        .expect("link modeled");
    assert_eq!(link.kind, MetaKind::Link);
    assert!(doc
        .metadata
        .iter()
        .any(|m| m.name == "custom-thing" && m.kind == MetaKind::Other));
    let xml = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(xml.contains("<spine-notes>"), "{xml}");
    assert!(xml.contains("do not drop"), "{xml}");
    assert!(xml.contains("<collection"), "{xml}");
    assert!(xml.contains("vendor-item"), "{xml}");
    assert!(xml.contains("<link"), "{xml}");
    assert!(
        xml.contains("nested"),
        "untouched nested XML preserved: {xml}"
    );
    assert!(doc.nested_flatten_warnings().is_empty());
    doc.set_first_dc("dc:title", "Edited");
    assert_eq!(doc.nested_flatten_warnings(), vec!["dc:title".to_string()]);
}

#[test]
fn no03_attribute_errors_propagate() {
    // Undefined entity in an attribute value must not be silently dropped.
    let opf = r#"<package version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title id="&undefined;">T</dc:title></metadata><manifest/><spine/></package>"#;
    assert!(parse_opf_document(opf.as_bytes()).is_err());
}

#[test]
fn rst04_serialize_rejects_bad_package_attr_and_control_char() {
    let mut doc = parse_opf_document(SAMPLE_OPF_3.as_bytes()).unwrap();
    doc.package_attrs.insert("bad attr".into(), "x".into());
    assert!(serialize_opf_document(&doc).is_err());

    let mut doc2 = parse_opf_document(SAMPLE_OPF_3.as_bytes()).unwrap();
    doc2.set_first_dc("dc:title", "bad\u{0007}title");
    assert!(serialize_opf_document(&doc2).is_err());
}

#[test]
fn rst05_parse_opf_rejects_deep_nesting() {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">"#,
    );
    for _ in 0..140 {
        xml.push_str("<x>");
    }
    for _ in 0..140 {
        xml.push_str("</x>");
    }
    xml.push_str("</metadata><manifest/><spine/></package>");
    assert!(parse_opf_document(xml.as_bytes()).is_err());
}

#[test]
fn rst20_decode_xml_text_bomless_utf16_and_unsupported_encoding() {
    use nufolio_epub_editor::metadata::decode_xml_text;
    let utf16le_bytes: Vec<u8> = "<package/>"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(decode_xml_text(&utf16le_bytes).unwrap(), "<package/>");

    let latin1 = br#"<?xml version="1.0" encoding="ISO-8859-1"?><package/>"#;
    assert!(decode_xml_text(latin1).is_err());
}

#[test]
fn no2_10_opf_roundtrip_preserves_manifest_attrs_comments_and_values() {
    let opf = br#"<?xml version="1.0" encoding="utf-8"?>
<!-- prolog comment -->
<!DOCTYPE package>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <!-- package comment -->
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:x</dc:identifier>
    <dc:title>  Spaced Title  </dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest id="man" data-custom="yes">
    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
  <custom-section foo="bar"/>
</package>
<!-- epilog comment -->
"#;
    let doc = parse_opf_document(opf).unwrap();
    assert_eq!(
        doc.manifest_attrs.get("id").map(String::as_str),
        Some("man")
    );
    assert_eq!(
        doc.manifest_attrs.get("data-custom").map(String::as_str),
        Some("yes")
    );
    assert_eq!(doc.first_dc("dc:title"), Some("  Spaced Title  "));
    let out = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(out.contains("<!-- prolog comment -->"), "{out}");
    assert!(out.contains("<!DOCTYPE package>"), "{out}");
    assert!(out.contains("<!-- package comment -->"), "{out}");
    assert!(out.contains("<!-- epilog comment -->"), "{out}");
    assert!(out.contains("custom-section"), "{out}");
    assert!(out.contains("data-custom=\"yes\""), "{out}");
    // Re-parse of the serialized form is stable.
    let doc2 = parse_opf_document(out.as_bytes()).unwrap();
    let out2 = String::from_utf8(serialize_opf_document(&doc2).unwrap()).unwrap();
    assert_eq!(out, out2);
}

#[test]
fn no2_10_empty_metadata_and_manifest_are_not_duplicated() {
    let opf =
        br#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"/>
<manifest id="empty-man"/>
<spine/>
</package>"#;
    let doc = parse_opf_document(opf).unwrap();
    assert!(doc.metadata.is_empty());
    assert!(doc.manifest.is_empty());
    assert_eq!(
        doc.manifest_attrs.get("id").map(String::as_str),
        Some("empty-man")
    );
    let out = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert_eq!(out.matches("<metadata").count(), 1, "{out}");
    assert_eq!(out.matches("<manifest").count(), 1, "{out}");
}

#[test]
fn no2_12_utc_format_matches_known_timestamps() {
    use nufolio_epub_editor::metadata::format_utc_iso8601;
    assert_eq!(format_utc_iso8601(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_utc_iso8601(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(format_utc_iso8601(1_798_761_600), "2027-01-01T00:00:00Z");
    assert_eq!(format_utc_iso8601(4_102_444_800), "2100-01-01T00:00:00Z");
    assert_eq!(format_utc_iso8601(-1), "1969-12-31T23:59:59Z");
}

#[test]
fn purge_and_reindex_manifest_extra_attrs_shifts_duplicate_ids_only() {
    let opf = br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:reindex</dc:identifier>
    <dc:title>Reindex</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="dup" href="images/first.png" media-type="image/png" data-pos="first"/>
    <item id="dup" href="images/second.png" media-type="image/png" data-pos="second"/>
    <item id="other" href="images/other.png" media-type="image/png" data-pos="keep"/>
  </manifest>
  <spine/>
</package>"#;
    let mut doc = parse_opf_document(opf).unwrap();
    // Remove first duplicate occurrence (index 0) from both manifest and extra-attr map.
    doc.manifest.remove(0);
    doc.purge_and_reindex_manifest_extra_attrs(&[("dup".to_string(), 0)]);
    let out = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(!out.contains("data-pos=\"first\""), "{out}");
    assert!(out.contains("data-pos=\"second\""), "{out}");
    assert!(out.contains("data-pos=\"keep\""), "{out}");

    // Empty removal list is a no-op.
    doc.purge_and_reindex_manifest_extra_attrs(&[]);
    let out2 = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert_eq!(out, out2);
}

#[test]
fn unique_identifier_id_extra_sections_raw_and_touch_modified_now() {
    let opf = br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="book-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="book-id">urn:uuid:meta-accessors</dc:identifier>
    <dc:title>Accessors</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest/>
  <spine/>
  <custom-ext attr="1"/>
</package>"#;
    let mut doc = parse_opf_document(opf).unwrap();
    assert_eq!(doc.unique_identifier_id(), Some("book-id"));
    assert_eq!(doc.extra_sections_raw().len(), 1);
    assert!(doc.extra_sections_raw()[0].contains("custom-ext"));

    doc.touch_modified_now();
    let now_entry = doc
        .metadata
        .iter()
        .find(|m| m.kind == MetaKind::Meta && m.property() == Some("dcterms:modified"))
        .expect("dcterms:modified inserted");
    let ts = now_entry.value.as_bytes();
    assert_eq!(
        ts.len(),
        20,
        "expected YYYY-MM-DDTHH:MM:SSZ, got {}",
        now_entry.value
    );
    assert_eq!(ts[4], b'-');
    assert_eq!(ts[7], b'-');
    assert_eq!(ts[10], b'T');
    assert_eq!(ts[13], b':');
    assert_eq!(ts[16], b':');
    assert_eq!(ts[19], b'Z');
}

#[test]
fn serialize_rejects_invalid_xml10_control_chars_and_allows_whitespace() {
    for bad in [
        '\u{0000}', '\u{0008}', '\u{000B}', '\u{000C}', '\u{000E}', '\u{001F}',
    ] {
        let mut doc = parse_opf_document(SAMPLE_OPF_3.as_bytes()).unwrap();
        doc.set_first_dc("dc:title", &format!("a{bad}b"));
        assert!(
            serialize_opf_document(&doc).is_err(),
            "expected error for U+{:04X}",
            bad as u32
        );
    }
    let mut valid_ws = parse_opf_document(SAMPLE_OPF_3.as_bytes()).unwrap();
    valid_ws.set_first_dc("dc:title", "line1\tword\nline2\rline3");
    assert!(serialize_opf_document(&valid_ws).is_ok());
}

#[test]
fn r3_22_prefixed_opf_package_roundtrips_with_xmlns_opf() {
    let xml = br#"<?xml version="1.0" encoding="utf-8"?>
<opf:package xmlns:opf="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <opf:metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:prefixed</dc:identifier>
    <dc:title>Prefixed Book</dc:title>
    <dc:language>en</dc:language>
  </opf:metadata>
  <opf:manifest>
    <opf:item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </opf:manifest>
  <opf:spine><opf:itemref idref="ch1"/></opf:spine>
</opf:package>"#;
    let doc = parse_opf_document(xml).unwrap();
    assert_eq!(doc.first_dc("dc:title"), Some("Prefixed Book"));
    assert!(doc.package_attrs.contains_key("xmlns:opf"));
    let serialized = serialize_opf_document(&doc).unwrap();
    let reparsed = parse_opf_document(&serialized).unwrap();
    assert_eq!(reparsed.first_dc("dc:title"), Some("Prefixed Book"));
    assert_eq!(reparsed.manifest.len(), 1);
}
