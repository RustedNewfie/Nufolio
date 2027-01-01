//! Property-based (`proptest`) invariants for href resolution, percent-decoding,
//! OPF metadata round-trips, and parser/sniffer panic-freedom.
use nufolio_epub_editor::{
    cover::sniff_image_media_type,
    metadata::{parse_opf_document, serialize_opf_document},
    types::{percent_decode_path, resolve_archive_href},
};
use proptest::prelude::*;

const OPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:property-tests</dc:identifier>
    <dc:title>Property Tests</dc:title><dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="img" href="images/pic.jpg" media-type="image/jpeg"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;

proptest! {
    /// Resolver never escapes the archive root (NO-12).
    #[test]
    fn href_resolver_never_escapes(href in "[ -~]{0,60}") {
        if let Some(resolved) = resolve_archive_href("OEBPS/text/ch1.xhtml", &href) {
            prop_assert!(!resolved.starts_with('/'));
            prop_assert!(!resolved.contains('\\'));
            prop_assert!(resolved.split('/').all(|seg| seg != ".." && seg != "."));
        }
    }

    /// Percent-decoding either rejects or yields valid UTF-8 without
    /// inventing separators from malformed escapes.
    #[test]
    fn percent_decode_is_safe(raw in "[ -~]{0,40}") {
        if let Some(decoded) = percent_decode_path(&raw) {
            prop_assert!(!decoded.contains('\0') || raw.contains("%00"));
        }
    }

    /// Metadata values with XML-special characters round-trip.
    #[test]
    fn metadata_round_trip(title in "[ -~]{1,40}", author in "[ -~]{1,30}") {
        let mut doc = parse_opf_document(OPF.as_bytes()).unwrap();
        doc.set_first_dc("dc:title", &title);
        doc.set_first_dc("dc:creator", &author);
        let bytes = serialize_opf_document(&doc).unwrap();
        let back = parse_opf_document(&bytes).unwrap();
        prop_assert_eq!(back.first_dc("dc:title"), Some(title.as_str()));
        prop_assert_eq!(back.first_dc("dc:creator"), Some(author.as_str()));
    }

    /// Parsers/sniffers never panic on arbitrary bytes.
    #[test]
    fn parsers_never_panic(data in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = parse_opf_document(&data);
        let _ = sniff_image_media_type(&data);
        let _ = nufolio_epub_editor::epub::parse_container_rootfile(&data);
    }

    /// Unicode metadata values (excluding illegal XML 1.0 control chars and CR EOL) round-trip.
    #[test]
    fn unicode_metadata_round_trip(title in "[^\\x00-\\x08\\x0B\\x0C\\x0D\\x0E-\\x1F\u{FFFE}\u{FFFF}]{1,30}") {
        let mut doc = parse_opf_document(OPF.as_bytes()).unwrap();
        doc.set_first_dc("dc:title", &title);
        let bytes = serialize_opf_document(&doc).unwrap();
        let back = parse_opf_document(&bytes).unwrap();
        // CR/LF at the edges is line-ending noise, stripped on parse;
        // everything else (incl. spaces) round-trips verbatim.
        let expected = title.trim_matches(|c| c == '\r' || c == '\n');
        prop_assert_eq!(back.first_dc("dc:title"), Some(expected));
    }
}
