use nufolio_epub_editor::{
    epub::{write_max_compressed_epub, EpubBook},
    types::ValidationIssue,
};
use std::{collections::BTreeMap, fs::File, path::Path};
use tempfile::tempdir;

fn write_book(path: &Path, identifier_attrs: &str) {
    let opf = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier{identifier_attrs}>urn:uuid:validation-tests</dc:identifier>
    <dc:title>Validation Tests</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#
    );
    let container = r#"<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".to_string(),
        container.as_bytes().to_vec(),
    );
    entries.insert("OEBPS/content.opf".to_string(), opf.into_bytes());
    entries.insert(
        "OEBPS/text/ch1.xhtml".to_string(),
        b"<html><body><p>Chapter 1</p></body></html>".to_vec(),
    );
    write_max_compressed_epub(File::create(path).unwrap(), &entries).unwrap();
}

#[test]
fn dangling_unique_identifier_is_specific_and_fixable() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src.epub");
    // dc:identifier without id, package unique-identifier="bookid".
    write_book(&src, "");
    let mut book = EpubBook::open(&src).unwrap();
    let issues = book.validate();
    assert!(
        issues.contains(&ValidationIssue::DanglingUniqueIdentifier {
            uid: "bookid".to_string()
        }),
        "expected DanglingUniqueIdentifier, got {issues:?}"
    );
    assert!(book.fix_dangling_unique_identifier());
    assert!(book.validate().is_empty(), "{:?}", book.validate());
    // Second call is a no-op.
    assert!(!book.fix_dangling_unique_identifier());
}

#[test]
fn matching_unique_identifier_is_valid() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src.epub");
    write_book(&src, " id=\"bookid\"");
    let mut book = EpubBook::open(&src).unwrap();
    assert!(book.validate().is_empty(), "{:?}", book.validate());
    assert!(!book.fix_dangling_unique_identifier());
}

#[test]
fn fix_dangling_unique_identifier_preserves_refined_identifier_id() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("refined.epub");
    let opf = r##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="isbn-id">urn:isbn:9780000000001</dc:identifier>
    <meta refines="#isbn-id" property="identifier-type">isbn</meta>
    <dc:identifier>urn:uuid:second-id</dc:identifier>
    <dc:title>Refined Test</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"##;
    let container = r#"<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".to_string(),
        container.as_bytes().to_vec(),
    );
    entries.insert("OEBPS/content.opf".to_string(), opf.as_bytes().to_vec());
    entries.insert(
        "OEBPS/text/ch1.xhtml".to_string(),
        b"<html><body><p>Chapter 1</p></body></html>".to_vec(),
    );
    write_max_compressed_epub(File::create(&src).unwrap(), &entries).unwrap();

    let mut book = EpubBook::open(&src).unwrap();
    assert!(book.fix_dangling_unique_identifier());
    assert!(book.validate().is_empty(), "{:?}", book.validate());
    // First identifier's refined id must remain untouched.
    assert_eq!(book.opf().metadata[0].id(), Some("isbn-id"));
    assert_eq!(book.opf().metadata[2].id(), Some("bookid"));
}

#[test]
fn validate_flags_secondary_empty_dc_and_empty_media_type() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("secondary.epub");
    let opf = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:sec</dc:identifier>
    <dc:title>Valid Title</dc:title>
    <dc:title>   </dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type=""/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;
    let container = r#"<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".to_string(),
        container.as_bytes().to_vec(),
    );
    entries.insert("OEBPS/content.opf".to_string(), opf.as_bytes().to_vec());
    entries.insert(
        "OEBPS/text/ch1.xhtml".to_string(),
        b"<html><body><p>Chapter 1</p></body></html>".to_vec(),
    );
    write_max_compressed_epub(File::create(&src).unwrap(), &entries).unwrap();

    let book = EpubBook::open(&src).unwrap();
    let issues = book.validate();
    assert!(
        issues.contains(&ValidationIssue::EmptyField {
            field: "dc:title".to_string()
        }),
        "expected empty secondary dc:title, got {issues:?}"
    );
    assert!(
        issues.contains(&ValidationIssue::EmptyField {
            field: "manifest item media-type".to_string()
        }),
        "expected empty media-type, got {issues:?}"
    );
}
