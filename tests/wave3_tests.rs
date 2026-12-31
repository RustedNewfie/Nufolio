//! Wave 3 audit regression tests: NO-04 (lazy/streaming), NO-12
//! (property tests). NO-14 is gated by `npm run check:i18n` in CI.
use nufolio_epub_editor::{
    cover::{
        extract_document_references, next_unique_image_location_paths, sniff_image_media_type,
        validate_imported_image,
    },
    epub::{write_max_compressed_epub, BookWarning, EpubBook},
    error::EpubError,
    metadata::{decode_xml_text, parse_opf_document, serialize_opf_document},
    types::{percent_decode_path, resolve_archive_href, Prefs, ValidationIssue},
};
use proptest::prelude::*;
use std::{collections::BTreeMap, fs, fs::File, io::Read};
use tempfile::tempdir;
use zip::{CompressionMethod, ZipArchive};

const OPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:wave3</dc:identifier>
    <dc:title>Wave3</dc:title><dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="img" href="images/pic.jpg" media-type="image/jpeg"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;

fn fixture(big_text: usize) -> (tempfile::TempDir, std::path::PathBuf, EpubBook) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".into(),
        br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec(),
    );
    entries.insert("OEBPS/content.opf".into(), OPF.as_bytes().to_vec());
    entries.insert(
        "OEBPS/text/ch1.xhtml".into(),
        format!("<html><body>{}</body></html>", "x".repeat(big_text)).into_bytes(),
    );
    entries.insert(
        "OEBPS/images/pic.jpg".into(),
        vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3],
    );
    write_max_compressed_epub(File::create(&path).unwrap(), &entries).unwrap();
    let book = EpubBook::open(&path).unwrap();
    (dir, path, book)
}

#[cfg_attr(windows, ignore)]
#[test]
fn no04_open_is_lazy_index_only() {
    let (_dir, _path, book) = fixture(200_000);
    assert_eq!(book.materialized_entry_bytes(), 0, "no entry bytes in RAM");
    let index = book.entry_index();
    assert_eq!(index.len(), 4);
    assert!(index.iter().all(|e| !e.in_memory));
    assert_eq!(book.entry_size("OEBPS/text/ch1.xhtml"), Some(200_026));
    assert!(book.contains_entry("OEBPS/images/pic.jpg"));
    // On-demand read returns exact bytes, still without retaining them.
    let bytes = book.read_entry("OEBPS/images/pic.jpg").unwrap().unwrap();
    assert_eq!(bytes, vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]);
    assert_eq!(book.read_entry("nope").unwrap(), None);
    assert_eq!(book.materialized_entry_bytes(), 0);
}

#[cfg_attr(windows, ignore)]
#[test]
fn no04_streaming_save_stores_media_deflates_text() {
    let (_dir, path, mut book) = fixture(50_000);
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Streamed"));
    let mut seen = Vec::new();
    let report = book
        .save_to_with_progress(&path, &Prefs::default(), &mut |done, total| {
            seen.push((done, total));
            true
        })
        .unwrap();
    assert_eq!(seen.last(), Some(&(4, 4)), "progress per entry: {seen:?}");
    assert_eq!(report.entry_count, 5);
    let mut archive = ZipArchive::new(File::open(&path).unwrap()).unwrap();
    assert_eq!(
        archive
            .by_name("OEBPS/images/pic.jpg")
            .unwrap()
            .compression(),
        CompressionMethod::Stored,
        "pre-compressed media stored (NO-04)"
    );
    assert_eq!(
        archive
            .by_name("OEBPS/text/ch1.xhtml")
            .unwrap()
            .compression(),
        CompressionMethod::Deflated
    );
    let reopened = EpubBook::open(&path).unwrap();
    assert_eq!(reopened.opf().first_dc("dc:title"), Some("Streamed"));
    assert_eq!(
        reopened
            .read_entry("OEBPS/text/ch1.xhtml")
            .unwrap()
            .unwrap()
            .len(),
        50_026
    );
}

#[cfg_attr(windows, ignore)]
#[test]
fn no04_cancelled_save_leaves_original_intact() {
    let (_dir, path, mut book) = fixture(10_000);
    let before = fs::read(&path).unwrap();
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Nope"));
    let err = book
        .save_to_with_progress(&path, &Prefs::default(), &mut |done, _| done < 2)
        .unwrap_err();
    assert!(matches!(err, EpubError::Cancelled), "{err}");
    assert_eq!(fs::read(&path).unwrap(), before, "original untouched");
    assert!(book.is_dirty(), "still dirty after cancel");
}

#[cfg_attr(windows, ignore)]
#[test]
fn no04_undo_survives_save_and_remove() {
    let (_dir, path, mut book) = fixture(1_000);
    book.remove_image("OEBPS/images/pic.jpg").unwrap();
    assert!(!book.contains_entry("OEBPS/images/pic.jpg"));
    book.save_in_place(&Prefs::default()).unwrap();
    // Snapshot references the backing archive, valid after the rename.
    assert!(book.undo());
    assert!(book.contains_entry("OEBPS/images/pic.jpg"));
    assert_eq!(
        book.read_entry("OEBPS/images/pic.jpg").unwrap().unwrap(),
        vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]
    );
    book.save_in_place(&Prefs::default()).unwrap();
    let reopened = EpubBook::open(&path).unwrap();
    assert!(reopened.contains_entry("OEBPS/images/pic.jpg"));
}

#[cfg_attr(windows, ignore)]
#[test]
fn no04_external_change_save_as_still_works_from_snapshot() {
    let (_dir, path, mut book) = fixture(1_000);
    fs::write(&path, b"externally replaced").unwrap();
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Mine"));
    assert!(matches!(
        book.save_in_place(&Prefs::default()).unwrap_err(),
        EpubError::ExternalChange { .. }
    ));
    let other = path.with_file_name("copy.epub");
    book.save_to(&other, &Prefs::default()).unwrap();
    let reopened = EpubBook::open(&other).unwrap();
    assert_eq!(reopened.opf().first_dc("dc:title"), Some("Mine"));
    assert!(reopened.contains_entry("OEBPS/text/ch1.xhtml"));
}

proptest! {
    /// Resolver never escapes the archive root (NO-12).
    #[cfg_attr(windows, ignore)]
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
    #[cfg_attr(windows, ignore)]
#[test]
    fn percent_decode_is_safe(raw in "[ -~]{0,40}") {
        if let Some(decoded) = percent_decode_path(&raw) {
            prop_assert!(!decoded.contains('\0') || raw.contains("%00"));
        }
    }

    /// Metadata values with XML-special characters round-trip.
    #[cfg_attr(windows, ignore)]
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
    #[cfg_attr(windows, ignore)]
#[test]
    fn parsers_never_panic(data in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = parse_opf_document(&data);
        let _ = sniff_image_media_type(&data);
        let _ = nufolio_epub_editor::epub::parse_container_rootfile(&data);
    }

    /// Unicode metadata values (excluding illegal XML 1.0 control chars and CR EOL) round-trip.
    #[cfg_attr(windows, ignore)]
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

#[cfg_attr(windows, ignore)]
#[test]
fn no12_saved_zip_mimetype_first_stored() {
    let (_dir, path, mut book) = fixture(100);
    book.save_in_place(&Prefs::default()).unwrap();
    let mut archive = ZipArchive::new(File::open(&path).unwrap()).unwrap();
    let mut first = archive.by_index(0).unwrap();
    assert_eq!(first.name().unwrap(), "mimetype");
    let mut mime = Vec::new();
    first.read_to_end(&mut mime).unwrap();
    assert_eq!(mime, b"application/epub+zip");
}

#[cfg_attr(windows, ignore)]
#[test]
fn rev09_css_url_scanner_skips_quoted_strings_and_handles_escaped_paren() {
    let css = r#"
      .a::before { content: "url(fake.png)"; }
      .b { background: url(images/a\)b.png); }
      .c { background: url('images/real.jpg'); }
    "#;
    let refs = extract_document_references("OEBPS/styles/main.css", css);
    assert!(!refs.iter().any(|r| r == "OEBPS/styles/fake.png"));
    assert!(refs.iter().any(|r| r == "OEBPS/styles/images/a)b.png"));
    assert!(refs.iter().any(|r| r == "OEBPS/styles/images/real.jpg"));
}

#[cfg_attr(windows, ignore)]
#[test]
fn rev13_write_max_compressed_epub_rejects_too_many_entries() {
    let mut entries = BTreeMap::new();
    for i in 0..10_000 {
        entries.insert(format!("OEBPS/f_{i}.txt"), Vec::new());
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    let err = write_max_compressed_epub(&mut buf, &entries).unwrap_err();
    assert!(matches!(err, EpubError::TooLarge { .. }), "{err}");
}

#[cfg_attr(windows, ignore)]
#[test]
fn rst01_svg_doctype_entity_rejected() {
    let svg =
        br#"<!DOCTYPE svg [<!ENTITY x "boom">]><svg xmlns="http://www.w3.org/2000/svg"></svg>"#;
    let err = validate_imported_image("image/svg+xml", svg).unwrap_err();
    assert!(matches!(err, EpubError::ImageRejected { .. }), "{err}");
}

#[cfg_attr(windows, ignore)]
#[test]
fn rst02_gzip_header_rejects_reserved_bits_and_truncated_fname() {
    let mut bad_reserved = vec![0x1F, 0x8B, 0x08, 0xE0];
    bad_reserved.extend_from_slice(&[0u8; 20]);
    assert!(validate_imported_image("image/svg+xml", &bad_reserved).is_err());

    // FNAME flag set without NUL terminator.
    let mut bad_fname = vec![0x1F, 0x8B, 0x08, 0x08];
    bad_fname.extend_from_slice(&[b'a'; 20]);
    assert!(validate_imported_image("image/svg+xml", &bad_fname).is_err());
}

#[cfg_attr(windows, ignore)]
#[test]
fn rst04_serialize_rejects_bad_package_attr_and_control_char() {
    let mut doc = parse_opf_document(OPF.as_bytes()).unwrap();
    doc.package_attrs.insert("bad attr".into(), "x".into());
    assert!(serialize_opf_document(&doc).is_err());

    let mut doc2 = parse_opf_document(OPF.as_bytes()).unwrap();
    doc2.set_first_dc("dc:title", "bad\u{0007}title");
    assert!(serialize_opf_document(&doc2).is_err());
}

#[cfg_attr(windows, ignore)]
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

#[cfg_attr(windows, ignore)]
#[test]
fn rst06_unicode_case_collision_rejected_on_save_and_image_dedup() {
    let mut entries = BTreeMap::new();
    entries.insert("OEBPS/Café.jpg".into(), vec![1]);
    entries.insert("OEBPS/CAFÉ.jpg".into(), vec![2]);
    let mut buf = std::io::Cursor::new(Vec::new());
    let err = write_max_compressed_epub(&mut buf, &entries).unwrap_err();
    assert!(matches!(err, EpubError::DuplicateEntry { .. }), "{err}");

    let doc = parse_opf_document(OPF.as_bytes()).unwrap();
    let existing: std::collections::BTreeSet<String> =
        ["OEBPS/images/CAF_.png".to_string()].into_iter().collect();
    let (_href, path) =
        next_unique_image_location_paths("OEBPS/content.opf", &doc, &existing, "café.png");
    assert_eq!(path, "OEBPS/images/caf_-1.png");
}

#[cfg_attr(windows, ignore)]
#[test]
fn rst08_scanner_edge_cases() {
    // Unclosed quoted url(...) must not emit a ref.
    let refs = extract_document_references("OEBPS/main.css", r#"a{background:url("unclosed.png"#);
    assert!(refs.is_empty(), "{refs:?}");

    // foo@import must not match @import.
    let refs = extract_document_references("OEBPS/main.css", r#"foo@import "fake.css";"#);
    assert!(refs.is_empty(), "{refs:?}");

    // Comma inside srcset URL must not split the URL.
    let xhtml = r#"<html><body><img srcset="a,b.png 2x, c.png 1x"/></body></html>"#;
    let refs = extract_document_references("OEBPS/ch1.xhtml", xhtml);
    assert!(refs.contains(&"OEBPS/a,b.png".to_string()), "{refs:?}");
    assert!(refs.contains(&"OEBPS/c.png".to_string()), "{refs:?}");

    // </style> inside a CSS comment/string must not prematurely terminate <style>.
    let xhtml = r#"<html><head><style>/* </style> */ .a{background:url("real.png");}</style></head></html>"#;
    let refs = extract_document_references("OEBPS/ch1.xhtml", xhtml);
    assert!(refs.contains(&"OEBPS/real.png".to_string()), "{refs:?}");
}

#[cfg_attr(windows, ignore)]
#[test]
fn rst10_validate_reports_duplicate_meta_id_dangling_spine_and_remote_hrefs() {
    let opf = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:1</dc:identifier>
    <dc:title id="dup">T</dc:title>
    <dc:language id="dup">en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="rem" href="https://example.com/a.mp3" media-type="audio/mpeg"/>
    <item id="bad" href="file:///etc/passwd" media-type="text/plain"/>
  </manifest>
  <spine><itemref idref="ch1"/><itemref idref="missing_spine"/></spine>
</package>"#;
    let container = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".into(),
        container.as_bytes().to_vec(),
    );
    entries.insert("OEBPS/content.opf".into(), opf.as_bytes().to_vec());
    entries.insert("OEBPS/text/ch1.xhtml".into(), b"<html/>".to_vec());
    let dir = tempdir().unwrap();
    let path = dir.path().join("rst10.epub");
    let mut file = File::create(&path).unwrap();
    write_max_compressed_epub(&mut file, &entries).unwrap();
    drop(file);

    let book = EpubBook::open(&path).unwrap();
    let issues = book.validate();
    assert!(issues.contains(&ValidationIssue::DuplicateMetadataId { id: "dup".into() }));
    assert!(issues.contains(&ValidationIssue::DanglingSpineIdref {
        idref: "missing_spine".into()
    }));
    assert!(issues.contains(&ValidationIssue::MissingRemoteResourcesProperty { id: "rem".into() }));
    assert!(issues.contains(&ValidationIssue::UnsafeManifestHref {
        path: "file:///etc/passwd".into()
    }));
}

#[cfg_attr(windows, ignore)]
#[test]
fn rst17_new_precompressed_extensions_are_stored() {
    let mut entries = BTreeMap::new();
    for ext in ["svgz", "flac", "webm", "jxl", "heic"] {
        entries.insert(format!("OEBPS/media/a.{ext}"), vec![0u8; 32]);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    write_max_compressed_epub(&mut out, &entries).unwrap();
    out.set_position(0);
    let mut archive = ZipArchive::new(out).unwrap();
    for i in 1..archive.len() {
        let entry = archive.by_index(i).unwrap();
        assert_eq!(
            entry.compression(),
            CompressionMethod::Stored,
            "{}",
            entry.name().unwrap_or_default()
        );
    }
}

#[cfg_attr(windows, ignore)]
#[test]
fn rst20_decode_xml_text_bomless_utf16_and_unsupported_encoding() {
    let utf16le_bytes: Vec<u8> = "<package/>"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(decode_xml_text(&utf16le_bytes).unwrap(), "<package/>");

    let latin1 = br#"<?xml version="1.0" encoding="ISO-8859-1"?><package/>"#;
    assert!(decode_xml_text(latin1).is_err());
}

#[cfg_attr(windows, ignore)]
#[test]
fn imp24_large_archive_500_chapters_inventory_and_dangling_references() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("large_500.epub");
    let mut manifest = String::new();
    let mut spine = String::new();
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".into(),
        br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec(),
    );

    for i in 1..=500usize {
        manifest.push_str(&format!(
            "    <item id=\"ch{i}\" href=\"text/ch{i:03}.xhtml\" media-type=\"application/xhtml+xml\"/>\n"
        ));
        spine.push_str(&format!("    <itemref idref=\"ch{i}\"/>\n"));
        let body = match i {
            250 => "<html><body><img src=\"../images/img5.jpg\"/></body></html>",
            499 => "<html><body><img src=\"../images/orphan.png\"/></body></html>",
            _ => "<html><body><p>Chapter text</p></body></html>",
        };
        entries.insert(
            format!("OEBPS/text/ch{i:03}.xhtml"),
            body.as_bytes().to_vec(),
        );
    }

    for i in 0..10usize {
        let cover_attr = if i == 0 {
            " properties=\"cover-image\""
        } else {
            ""
        };
        manifest.push_str(&format!(
            "    <item id=\"img{i}\" href=\"images/img{i}.jpg\" media-type=\"image/jpeg\"{cover_attr}/>\n"
        ));
        entries.insert(
            format!("OEBPS/images/img{i}.jpg"),
            vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F'],
        );
    }
    entries.insert(
        "OEBPS/images/orphan.png".into(),
        vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
    );

    let opf = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:imp24-500</dc:identifier>
    <dc:title>Large 500</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
{manifest}  </manifest>
  <spine>
{spine}  </spine>
</package>"#
    );
    entries.insert("OEBPS/content.opf".into(), opf.into_bytes());

    let mut file = File::create(&path).unwrap();
    write_max_compressed_epub(&mut file, &entries).unwrap();
    drop(file);

    let mut book = EpubBook::open(&path).unwrap();
    assert_eq!(book.materialized_entry_bytes(), 0);
    assert_eq!(book.entry_index().len(), 513);
    assert!(book.validate().is_empty());

    let images = book.list_images();
    assert_eq!(images.len(), 11);
    assert_eq!(
        images.iter().filter(|img| img.is_orphan).count(),
        1,
        "expected one orphan image: {images:?}"
    );

    let warnings = book.remove_image("OEBPS/images/img5.jpg").unwrap();
    assert!(warnings.contains(&BookWarning::DanglingReference {
        path: "OEBPS/text/ch250.xhtml".into(),
        image: "OEBPS/images/img5.jpg".into(),
    }));
}
