use nufolio_epub_editor::{
    epub::{write_max_compressed_epub, EpubBook, MIMETYPE_BYTES},
    types::Prefs,
};
use std::{collections::BTreeMap, fs::File, io::Read};
use tempfile::tempdir;
use zip::{CompressionMethod, ZipArchive};

const MIN_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 8, 215, 99, 248, 255, 255, 63, 0, 5, 254,
    2, 254, 167, 53, 129, 132, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn build_fixture_entries() -> BTreeMap<String, Vec<u8>> {
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".into(),
        br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#
            .to_vec(),
    );
    entries.insert(
        "OEBPS/content.opf".into(),
        br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:fixture-1</dc:identifier>
    <dc:title>Archive Test</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#
            .to_vec(),
    );
    entries.insert(
        "OEBPS/text/ch1.xhtml".into(),
        "<html><body><p>Repeated text. </p></body></html>"
            .repeat(50)
            .into_bytes(),
    );
    entries
}

#[test]
fn writes_mimetype_stored_first_and_deflates_other_entries() {
    let dir = tempdir().unwrap();
    let epub_path = dir.path().join("sample.epub");
    let entries = build_fixture_entries();

    let file = File::create(&epub_path).unwrap();
    write_max_compressed_epub(file, &entries).unwrap();

    let mut archive = ZipArchive::new(File::open(&epub_path).unwrap()).unwrap();
    let mut first = archive.by_index(0).unwrap();
    assert_eq!(first.name().unwrap(), "mimetype");
    assert_eq!(first.compression(), CompressionMethod::Stored);
    let mut mime = Vec::new();
    first.read_to_end(&mut mime).unwrap();
    assert_eq!(mime.as_slice(), MIMETYPE_BYTES);
    drop(first);

    let ch1 = archive.by_name("OEBPS/text/ch1.xhtml").unwrap();
    assert_eq!(ch1.compression(), CompressionMethod::Deflated);
    assert!(ch1.compressed_size() < ch1.size());
}

#[test]
fn save_in_place_and_add_remove_image_roundtrip() {
    let dir = tempdir().unwrap();
    let epub_path = dir.path().join("editable.epub");
    write_max_compressed_epub(File::create(&epub_path).unwrap(), &build_fixture_entries()).unwrap();

    let mut book = EpubBook::open(&epub_path).unwrap();
    let img_id = book
        .add_image_bytes("poster.png", "image/png", MIN_PNG.to_vec(), true, true)
        .unwrap();
    assert_eq!(
        book.opf().active_cover_id().as_deref(),
        Some(img_id.as_str())
    );

    let report = book.save_in_place(&Prefs::default()).unwrap();
    assert_eq!(report.compression_level, 9);

    let mut reopened = EpubBook::open(&epub_path).unwrap();
    assert!(!reopened.is_dirty());
    assert_eq!(
        reopened.opf().active_cover_id().as_deref(),
        Some(img_id.as_str())
    );
    let images = reopened.list_images();
    assert_eq!(images.len(), 1);
    let path = images[0].archive_path.clone();
    reopened.remove_image(&path).unwrap();
    assert!(reopened.list_images().is_empty());
    assert!(reopened.opf().active_cover_id().is_none());
}

#[test]
fn rejects_empty_image_and_missing_remove_without_dirtying() {
    let dir = tempdir().unwrap();
    let epub_path = dir.path().join("guards.epub");
    write_max_compressed_epub(File::create(&epub_path).unwrap(), &build_fixture_entries()).unwrap();

    let mut book = EpubBook::open(&epub_path).unwrap();
    assert!(book
        .add_image_bytes("empty.png", "image/png", Vec::new(), false, true)
        .is_err());
    assert!(!book.is_dirty());

    assert!(book
        .remove_image("OEBPS/images/does-not-exist.png")
        .is_err());
    assert!(!book.is_dirty());
}

#[test]
fn save_to_writes_copy_and_preserves_original_and_manual_timestamp() {
    let dir = tempdir().unwrap();
    let orig_path = dir.path().join("original.epub");
    let copy_path = dir.path().join("copy.epub");
    let mut entries = build_fixture_entries();
    entries.insert(
        "OEBPS/content.opf".into(),
        br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:fixture-2</dc:identifier>
    <dc:title>Original Title</dc:title>
    <dc:language>en</dc:language>
    <meta property="dcterms:modified">2024-05-01T12:00:00Z</meta>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#
            .to_vec(),
    );
    write_max_compressed_epub(File::create(&orig_path).unwrap(), &entries).unwrap();

    let mut book = EpubBook::open(&orig_path).unwrap();
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Updated Copy Title"));
    let prefs = Prefs {
        auto_update_modified: false,
        ..Default::default()
    };
    let report = book.save_to(&copy_path, &prefs).unwrap();
    assert_eq!(report.path, copy_path);
    assert!(!book.is_dirty());

    let orig = EpubBook::open(&orig_path).unwrap();
    assert_eq!(orig.opf().first_dc("dc:title"), Some("Original Title"));

    let copy = EpubBook::open(&copy_path).unwrap();
    assert_eq!(copy.opf().first_dc("dc:title"), Some("Updated Copy Title"));
    assert!(copy
        .serialized_opf_xml()
        .unwrap()
        .contains("2024-05-01T12:00:00Z"));
}

#[test]
fn rejects_corrupt_zip_missing_container_and_path_traversal() {
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    let dir = tempdir().unwrap();

    let corrupt = dir.path().join("corrupt.epub");
    std::fs::write(&corrupt, b"not a zip archive").unwrap();
    assert!(EpubBook::open(&corrupt).is_err());

    let no_container = dir.path().join("no-container.epub");
    {
        let mut z = ZipWriter::new(File::create(&no_container).unwrap());
        z.start_file("OEBPS/content.opf", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"<package/>").unwrap();
        z.finish().unwrap();
    }
    assert!(EpubBook::open(&no_container).is_err());

    let traversal = dir.path().join("traversal.epub");
    {
        let mut z = ZipWriter::new(File::create(&traversal).unwrap());
        z.start_file("../evil.xml", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"<evil/>").unwrap();
        z.finish().unwrap();
    }
    assert!(EpubBook::open(&traversal).is_err());
}

#[test]
fn rejects_duplicate_case_colliding_mimetype_variants_and_escaping_manifest_href() {
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    let dir = tempdir().unwrap();

    let dup = dir.path().join("dup.epub");
    {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut z = ZipWriter::new(&mut cursor);
            z.start_file("OEBPS/a.txt", SimpleFileOptions::default())
                .unwrap();
            z.write_all(b"one").unwrap();
            z.start_file("OEBPS/b.txt", SimpleFileOptions::default())
                .unwrap();
            z.write_all(b"two").unwrap();
            z.finish().unwrap();
        }
        let mut raw = cursor.into_inner();
        let needle = b"OEBPS/b.txt";
        let replacement = b"OEBPS/a.txt";
        for i in 0..=raw.len().saturating_sub(needle.len()) {
            if &raw[i..i + needle.len()] == needle {
                raw[i..i + needle.len()].copy_from_slice(replacement);
            }
        }
        std::fs::write(&dup, raw).unwrap();
    }
    assert!(EpubBook::open(&dup).is_err());

    let collide = dir.path().join("collide.epub");
    {
        let mut z = ZipWriter::new(File::create(&collide).unwrap());
        z.start_file("OEBPS/Cover.png", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"one").unwrap();
        z.start_file("OEBPS/cover.png", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"two").unwrap();
        z.finish().unwrap();
    }
    assert!(EpubBook::open(&collide).is_err());

    let bad_mime = dir.path().join("bad-mime.epub");
    {
        let mut z = ZipWriter::new(File::create(&bad_mime).unwrap());
        z.start_file("MIMETYPE", SimpleFileOptions::default())
            .unwrap();
        z.write_all(MIMETYPE_BYTES).unwrap();
        z.finish().unwrap();
    }
    assert!(EpubBook::open(&bad_mime).is_err());

    let mut bad_entries = build_fixture_entries();
    bad_entries.insert("MIMETYPE".into(), MIMETYPE_BYTES.to_vec());
    let mut out_buf = std::io::Cursor::new(Vec::new());
    assert!(write_max_compressed_epub(&mut out_buf, &bad_entries).is_err());

    let escape_manifest = dir.path().join("escape-manifest.epub");
    let mut entries = build_fixture_entries();
    entries.insert(
        "OEBPS/content.opf".into(),
        br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:escape</dc:identifier>
    <dc:title>Escape</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="../../secret.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#
            .to_vec(),
    );
    write_max_compressed_epub(File::create(&escape_manifest).unwrap(), &entries).unwrap();
    assert!(EpubBook::open(&escape_manifest).is_err());
}

#[test]
fn rejects_oversized_uncompressed_zip_entry() {
    use std::io::Write;
    use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

    let dir = tempdir().unwrap();
    let bomb = dir.path().join("oversized.epub");
    {
        let mut z = ZipWriter::new(File::create(&bomb).unwrap());
        let opts = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(9));
        z.start_file("OEBPS/huge.txt", opts).unwrap();
        let chunk = vec![0u8; 64 * 1024];
        // Write 65 MiB of zeros (compresses to ~65 KiB on disk).
        for _ in 0..(65 * 16) {
            z.write_all(&chunk).unwrap();
        }
        z.finish().unwrap();
    }
    assert!(EpubBook::open(&bomb).is_err());
}

#[test]
fn handles_percent_encoded_opf_and_manifest_paths_and_rejects_encoded_traversal() {
    let dir = tempdir().unwrap();

    let encoded_epub = dir.path().join("encoded.epub");
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".into(),
        br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/my%20book.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#
            .to_vec(),
    );
    entries.insert(
        "OEBPS/my book.opf".into(),
        br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:pct-1</dc:identifier>
    <dc:title>Encoded Paths</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="cov" href="images/my%20cover.png" media-type="image/png" properties="cover-image"/>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#
            .to_vec(),
    );
    entries.insert("OEBPS/images/my cover.png".into(), MIN_PNG.to_vec());
    entries.insert("OEBPS/text/ch1.xhtml".into(), b"<html/>".to_vec());
    write_max_compressed_epub(File::create(&encoded_epub).unwrap(), &entries).unwrap();

    let mut book = EpubBook::open(&encoded_epub).unwrap();
    let images = book.list_images();
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].archive_path, "OEBPS/images/my cover.png");
    assert!(images[0].is_cover);

    book.remove_image("OEBPS/images/my cover.png").unwrap();
    assert!(book.list_images().is_empty());
    assert!(book.opf().active_cover_id().is_none());
    book.save_in_place(&Prefs::default()).unwrap();

    let reopened = EpubBook::open(&encoded_epub).unwrap();
    assert!(reopened.list_images().is_empty());

    let encoded_escape = dir.path().join("encoded-escape.epub");
    let mut bad = BTreeMap::new();
    bad.insert(
        "META-INF/container.xml".into(),
        br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/%2e%2e/evil.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#
            .to_vec(),
    );
    bad.insert("evil.opf".into(), b"<package><spine/></package>".to_vec());
    write_max_compressed_epub(File::create(&encoded_escape).unwrap(), &bad).unwrap();
    assert!(EpubBook::open(&encoded_escape).is_err());
}

#[test]
fn rejects_case_colliding_writes_and_avoids_collision_when_adding_images() {
    let dir = tempdir().unwrap();

    let mut collide_entries = build_fixture_entries();
    collide_entries.insert("OEBPS/Cover.png".into(), b"one".to_vec());
    collide_entries.insert("OEBPS/cover.png".into(), b"two".to_vec());
    let mut buf = std::io::Cursor::new(Vec::new());
    assert!(write_max_compressed_epub(&mut buf, &collide_entries).is_err());

    let epub_path = dir.path().join("case-add.epub");
    let mut entries = build_fixture_entries();
    entries.insert("OEBPS/images/Cover.png".into(), vec![137, 80, 78, 71]);
    write_max_compressed_epub(File::create(&epub_path).unwrap(), &entries).unwrap();

    let mut book = EpubBook::open(&epub_path).unwrap();
    book.add_image_bytes("cover.png", "image/png", MIN_PNG.to_vec(), true, true)
        .unwrap();
    book.save_in_place(&Prefs::default()).unwrap();

    let reopened = EpubBook::open(&epub_path).unwrap();
    let paths: Vec<String> = reopened
        .list_images()
        .into_iter()
        .map(|i| i.archive_path)
        .collect();
    assert!(paths.contains(&"OEBPS/images/Cover.png".to_string()));
    assert!(paths.contains(&"OEBPS/images/cover-1.png".to_string()));
}

#[test]
fn no11_mimetype_rootfile_utf16_and_version() {
    use nufolio_epub_editor::{
        epub::parse_container_rootfile, error::EpubError, metadata::parse_opf_document,
        types::EpubVersion,
    };
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    const GOOD_OPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:rootfile-utf16</dc:identifier>
    <dc:title>Wave2</dc:title><dc:language>en</dc:language>
  </metadata>
  <manifest><item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/></manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;

    // Wrong mimetype content rejects.
    let dir = tempdir().unwrap();
    let path = dir.path().join("bad.epub");
    {
        let mut z = ZipWriter::new(File::create(&path).unwrap());
        z.start_file("mimetype", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"text/plain").unwrap();
        let mut entries = build_fixture_entries();
        entries.insert("OEBPS/content.opf".into(), GOOD_OPF.as_bytes().to_vec());
        for (name, data) in entries {
            z.start_file(name, SimpleFileOptions::default()).unwrap();
            z.write_all(&data).unwrap();
        }
        z.finish().unwrap();
    }
    assert!(matches!(
        EpubBook::open(&path),
        Err(EpubError::InvalidMimetype)
    ));
    // Rootfile chosen by media type, not order.
    let container = br#"<container><rootfiles>
      <rootfile full-path="other.xml" media-type="application/xml"/>
      <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
    </rootfiles></container>"#;
    assert_eq!(
        parse_container_rootfile(container).unwrap(),
        "OEBPS/content.opf"
    );
    // UTF-16LE OPF with BOM transcodes.
    let utf16: Vec<u8> = std::iter::once(0xFEFFu16)
        .chain(GOOD_OPF.encode_utf16())
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let doc = parse_opf_document(&utf16).unwrap();
    assert_eq!(doc.first_dc("dc:title"), Some("Wave2"));
    // Missing version normalizes to 3.0; 2.0.1 classifies as EPUB 2 while
    // the raw version string is preserved for lossless round-trip
    // (preserves_raw_version_and_updates_all_dcterms_modified); unknown rejects.
    let no_version = GOOD_OPF.replace(" version=\"3.0\"", "");
    let doc = parse_opf_document(no_version.as_bytes()).unwrap();
    assert_eq!(
        doc.package_attrs.get("version").map(String::as_str),
        Some("3.0")
    );
    let v2 = GOOD_OPF.replace("version=\"3.0\"", "version=\"2.0.1\"");
    let doc = parse_opf_document(v2.as_bytes()).unwrap();
    assert_eq!(doc.version, EpubVersion::V2);
    assert_eq!(doc.raw_version, "2.0.1");
    assert_eq!(
        doc.package_attrs.get("version").map(String::as_str),
        Some("2.0.1")
    );
    let v9 = GOOD_OPF.replace("version=\"3.0\"", "version=\"9.0\"");
    assert!(parse_opf_document(v9.as_bytes()).is_err());
}

#[test]
fn no12_saved_zip_mimetype_first_stored() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_max_compressed_epub(File::create(&path).unwrap(), &build_fixture_entries()).unwrap();
    let mut book = EpubBook::open(&path).unwrap();
    book.save_in_place(&Prefs::default()).unwrap();
    let mut archive = ZipArchive::new(File::open(&path).unwrap()).unwrap();
    let mut first = archive.by_index(0).unwrap();
    assert_eq!(first.name().unwrap(), "mimetype");
    let mut mime = Vec::new();
    first.read_to_end(&mut mime).unwrap();
    assert_eq!(mime, b"application/epub+zip");
}

#[test]
fn rev13_write_max_compressed_epub_rejects_too_many_entries() {
    use nufolio_epub_editor::error::EpubError;
    let mut entries = BTreeMap::new();
    for i in 0..10_000 {
        entries.insert(format!("OEBPS/f_{i}.txt"), Vec::new());
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    let err = write_max_compressed_epub(&mut buf, &entries).unwrap_err();
    assert!(matches!(err, EpubError::TooLarge { .. }), "{err}");
}

#[test]
fn rst06_unicode_case_collision_rejected_on_save_and_image_dedup() {
    use nufolio_epub_editor::{
        cover::next_unique_image_location_paths, error::EpubError, metadata::parse_opf_document,
    };
    let mut entries = BTreeMap::new();
    entries.insert("OEBPS/Café.jpg".into(), vec![1]);
    entries.insert("OEBPS/CAFÉ.jpg".into(), vec![2]);
    let mut buf = std::io::Cursor::new(Vec::new());
    let err = write_max_compressed_epub(&mut buf, &entries).unwrap_err();
    assert!(matches!(err, EpubError::DuplicateEntry { .. }), "{err}");

    let opf = build_fixture_entries().remove("OEBPS/content.opf").unwrap();
    let doc = parse_opf_document(&opf).unwrap();
    let existing: std::collections::BTreeSet<String> =
        ["OEBPS/images/CAF_.png".to_string()].into_iter().collect();
    let (_href, path) =
        next_unique_image_location_paths("OEBPS/content.opf", &doc, &existing, "café.png");
    assert_eq!(path, "OEBPS/images/caf_-1.png");
}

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

#[test]
fn no2_05_public_insert_is_validated_and_spine_is_encapsulated() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("book.epub");
    write_max_compressed_epub(File::create(&src).unwrap(), &build_fixture_entries()).unwrap();
    let mut book = EpubBook::open(&src).unwrap();
    assert!(book
        .try_insert_archive_entry("../evil.txt", b"x".to_vec())
        .is_err());
    assert!(book
        .try_insert_archive_entry("MIMETYPE", b"x".to_vec())
        .is_err());
    // Spine/guide only via accessors.
    assert!(book.opf().spine_raw().contains("itemref"));
    assert_eq!(book.opf().guide_raw(), None);
    book.edit_opf(|opf| opf.set_guide_raw(Some("<guide/>".to_string())));
    assert_eq!(book.opf().guide_raw(), Some("<guide/>"));
}

#[test]
fn no2_05_save_precheck_rejects_oversized_memory_entry() {
    // try_insert enforces caps, so an oversized entry cannot be created
    // through the public API; assert the insertion cap itself.
    let dir = tempdir().unwrap();
    let src = dir.path().join("book.epub");
    write_max_compressed_epub(File::create(&src).unwrap(), &build_fixture_entries()).unwrap();
    let mut book = EpubBook::open(&src).unwrap();
    let huge = vec![0u8; 64 * 1024 * 1024 + 1];
    assert!(book
        .try_insert_archive_entry("OEBPS/big.bin", huge)
        .is_err());
    let out = dir.path().join("out.epub");
    book.save_to(&out, &Prefs::default()).unwrap();
    assert!(out.exists());
}

#[test]
fn parse_container_rootfiles_lists_entries_skips_blank_paths_and_rejects_bad_xml() {
    use nufolio_epub_editor::{epub::parse_container_rootfiles, error::EpubError};
    let xml = br#"<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="" media-type="application/oebps-package+xml"/>
    <rootfile full-path="first.xml"/>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;
    let list = parse_container_rootfiles(xml).unwrap();
    assert_eq!(
        list,
        vec![
            ("first.xml".to_string(), None),
            (
                "OEBPS/content.opf".to_string(),
                Some("application/oebps-package+xml".to_string())
            ),
        ]
    );
    assert!(matches!(
        parse_container_rootfiles(b"<container><unclosed>"),
        Err(EpubError::InvalidContainer { .. })
    ));
}

#[test]
fn add_meta_entry_marks_dirty_and_supports_undo() {
    use nufolio_epub_editor::types::MetaEntry;
    let dir = tempdir().unwrap();
    let src = dir.path().join("book.epub");
    write_max_compressed_epub(File::create(&src).unwrap(), &build_fixture_entries()).unwrap();
    let mut book = EpubBook::open(&src).unwrap();
    let initial_count = book.opf().metadata.len();
    assert!(!book.is_dirty());

    // `OpfDocument::next_uid` is private and `EpubBook::opf()` only lends a
    // shared reference, so allocate a uid that cannot collide with an
    // existing metadata entry.
    let uid = book
        .opf()
        .metadata
        .iter()
        .map(|entry| entry.uid)
        .max()
        .unwrap_or(0)
        + 1;
    book.add_meta_entry(MetaEntry::new_dc(uid, "dc:subject", "History"));
    assert!(book.is_dirty());
    assert_eq!(book.opf().metadata.len(), initial_count + 1);
    assert_eq!(book.opf().first_dc("dc:subject"), Some("History"));

    assert!(book.undo());
    assert_eq!(book.opf().metadata.len(), initial_count);
    assert_eq!(book.opf().first_dc("dc:subject"), None);
}

#[test]
fn r3_21_add_image_from_path_rejects_directory() {
    use nufolio_epub_editor::error::EpubError;
    let dir = tempdir().unwrap();
    let src = dir.path().join("book.epub");
    write_max_compressed_epub(File::create(&src).unwrap(), &build_fixture_entries()).unwrap();
    let mut book = EpubBook::open(&src).unwrap();
    let fake_img_dir = dir.path().join("not-a-file.png");
    std::fs::create_dir(&fake_img_dir).unwrap();
    let err = book
        .add_image_from_path(&fake_img_dir, false, false)
        .unwrap_err();
    assert!(matches!(err, EpubError::Io { .. }), "unexpected err: {err}");
}
