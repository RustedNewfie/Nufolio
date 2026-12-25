//! Wave 3 audit regression tests: NO-04 (lazy/streaming), NO-12
//! (property tests). NO-14 is gated by `npm run check:i18n` in CI.
use nufolio_epub_editor::{
    cover::{extract_document_references, sniff_image_media_type},
    epub::{write_max_compressed_epub, EpubBook},
    error::EpubError,
    metadata::{parse_opf_document, serialize_opf_document},
    types::{percent_decode_path, resolve_archive_href, Prefs},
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
        prop_assert_eq!(back.first_dc("dc:title"), Some(title.trim()));
        prop_assert_eq!(back.first_dc("dc:creator"), Some(author.trim()));
    }

    /// Parsers/sniffers never panic on arbitrary bytes.
    #[test]
    fn parsers_never_panic(data in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = parse_opf_document(&data);
        let _ = sniff_image_media_type(&data);
        let _ = nufolio_epub_editor::epub::parse_container_rootfile(&data);
    }
}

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
