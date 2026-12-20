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
