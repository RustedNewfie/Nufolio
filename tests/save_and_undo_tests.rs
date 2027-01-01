//! Lazy archive indexing, streaming/safe saves, cancellation cleanup, undo snapshots,
//! and large-archive regression/benchmark coverage.
use nufolio_epub_editor::{
    epub::{write_max_compressed_epub, BookWarning, EpubBook},
    error::EpubError,
    types::Prefs,
};
use std::{collections::BTreeMap, fs, fs::File, io::Write, path::Path};
use tempfile::tempdir;
use zip::{CompressionMethod, ZipArchive};

const GOOD_OPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:save-safety</dc:identifier>
    <dc:title>Save Safety</dc:title><dc:language>en</dc:language>
  </metadata>
  <manifest><item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/></manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;

const STREAMING_OPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:streaming</dc:identifier>
    <dc:title>Streaming</dc:title><dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="img" href="images/pic.jpg" media-type="image/jpeg"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;

fn open_simple_fixture(opf: &str) -> (tempfile::TempDir, std::path::PathBuf, EpubBook) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".into(),
        br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec(),
    );
    entries.insert("OEBPS/content.opf".into(), opf.as_bytes().to_vec());
    entries.insert(
        "OEBPS/text/ch1.xhtml".into(),
        b"<html><body>hi</body></html>".to_vec(),
    );
    write_max_compressed_epub(File::create(&path).unwrap(), &entries).unwrap();
    let book = EpubBook::open(&path).unwrap();
    (dir, path, book)
}

fn streaming_fixture(big_text: usize) -> (tempfile::TempDir, std::path::PathBuf, EpubBook) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".into(),
        br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec(),
    );
    entries.insert(
        "OEBPS/content.opf".into(),
        STREAMING_OPF.as_bytes().to_vec(),
    );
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

fn write_undo_epub(path: &Path, extra_entries: &[(&str, &[u8])]) {
    let file = File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(
        br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
    )
    .unwrap();
    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" unique-identifier="uid" version="3.0">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:identifier id="uid">urn:uuid:undo-snapshots</dc:identifier>
<dc:title>Wave2</dc:title>
<dc:language>en</dc:language>
</metadata>
<manifest>
<item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
</manifest>
<spine><itemref idref="ch1"/></spine>
</package>"#,
    )
    .unwrap();
    zip.start_file("OEBPS/text/ch1.xhtml", deflated).unwrap();
    zip.write_all(b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>hi</p></body></html>")
        .unwrap();
    for (name, bytes) in extra_entries {
        zip.start_file(*name, deflated).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn no01_external_change_blocks_save_and_preserves_external_edit() {
    let (_dir, path, mut book) = open_simple_fixture(GOOD_OPF);
    // External edit after open (different bytes, same path).
    let external = b"externally replaced".to_vec();
    fs::write(&path, &external).unwrap();
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Mine"));
    let err = book.save_in_place(&Prefs::default()).unwrap_err();
    assert!(matches!(err, EpubError::ExternalChange { .. }), "{err}");
    assert_eq!(
        fs::read(&path).unwrap(),
        external,
        "external edit untouched"
    );
    // Save-as to a different target still works.
    let other = path.with_file_name("copy.epub");
    book.save_to(&other, &Prefs::default()).unwrap();
    assert!(other.exists());
}

#[cfg(unix)]
#[test]
fn no01_symlink_target_and_permissions_preserved() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, path, _book) = open_simple_fixture(GOOD_OPF);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let link = dir.path().join("link.epub");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    let mut book = EpubBook::open(&link).unwrap();
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Via Link"));
    book.save_in_place(&Prefs::default()).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "symlink itself must survive save"
    );
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o640, "original permissions preserved");
    let reopened = EpubBook::open(&path).unwrap();
    assert_eq!(reopened.opf().first_dc("dc:title"), Some("Via Link"));
}

#[test]
fn no04_open_is_lazy_index_only() {
    let (_dir, _path, book) = streaming_fixture(200_000);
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
    let (_dir, path, mut book) = streaming_fixture(50_000);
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
    let (_dir, path, mut book) = streaming_fixture(10_000);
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
    let (_dir, path, mut book) = streaming_fixture(1_000);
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
    let (_dir, path, mut book) = streaming_fixture(1_000);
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

#[test]
fn no2_03_undo_snapshots_share_state_and_restore_exactly() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("book.epub");
    // Many entries: snapshots must not need to copy the whole index.
    let mut extras: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..500 {
        extras.push((format!("OEBPS/text/f{i:04}.xhtml"), b"<p>x</p>".to_vec()));
    }
    let refs: Vec<(&str, &[u8])> = extras
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    write_undo_epub(&src, &refs);
    let mut book = EpubBook::open(&src).unwrap();
    let initial: BTreeMap<String, u64> = book
        .entry_index()
        .into_iter()
        .map(|e| (e.path, e.size))
        .collect();
    assert_eq!(initial.len(), 503);

    // 40 edits with a snapshot each (stack caps at 30).
    for i in 0..40 {
        book.try_insert_archive_entry(format!("OEBPS/extra/{i}.txt"), vec![b'x'; i])
            .unwrap();
    }
    assert!(book.can_undo());
    for _ in 0..30 {
        assert!(book.undo());
    }
    // After 30 undos the last 10 inserts remain; earlier state shared.
    assert!(book.contains_entry("OEBPS/extra/9.txt"));
    assert!(!book.contains_entry("OEBPS/extra/10.txt"));
    assert!(!book.can_undo());

    // Metadata edit + undo restores the shared OPF exactly.
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Changed"));
    assert_eq!(book.opf().first_dc("dc:title"), Some("Changed"));
    assert!(book.undo());
    assert_eq!(book.opf().first_dc("dc:title"), Some("Wave2"));

    // Save clone carries no undo history (clone_without_undo).
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Again"));
    let clone = book.clone_without_undo();
    assert!(!clone.can_undo());
    assert!(book.can_undo());
}

#[test]
fn no2_15_cancelled_save_removes_created_parent_dirs() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("book.epub");
    {
        let file = File::create(&src).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("mimetype", stored).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();
        zip.start_file("META-INF/container.xml", deflated).unwrap();
        zip.write_all(br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
        zip.start_file("content.opf", deflated).unwrap();
        zip.write_all(br#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">urn:uuid:x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#).unwrap();
        zip.start_file("ch1.xhtml", deflated).unwrap();
        zip.write_all(b"<html/>").unwrap();
        zip.finish().unwrap();
    }
    let mut book = EpubBook::open(&src).unwrap();
    let target = dir.path().join("new/nested/dir/out.epub");
    let result = book.save_to_with_progress(&target, &Prefs::default(), &mut |_, _| false);
    assert!(matches!(result, Err(EpubError::Cancelled)));
    assert!(!dir.path().join("new").exists(), "created dirs cleaned up");
    // Successful save into a new dir keeps it.
    book.save_to(&target, &Prefs::default()).unwrap();
    assert!(target.exists());
}

/// NO2-13 benchmark/timing smoke (ignored by default):
/// `cargo test --locked --test save_and_undo_tests -- --ignored bench`
#[test]
#[ignore = "benchmark smoke, run manually"]
fn bench_large_book_open_and_inventory() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("big.epub");
    {
        let file = File::create(&src).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("mimetype", stored).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();
        zip.start_file("META-INF/container.xml", deflated).unwrap();
        zip.write_all(br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
        zip.start_file("content.opf", deflated).unwrap();
        zip.write_all(br#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">urn:uuid:x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#).unwrap();
        for i in 0..2000 {
            zip.start_file(format!("text/ch{i}.xhtml"), deflated)
                .unwrap();
            zip.write_all(b"<html><body><p>chapter</p></body></html>")
                .unwrap();
        }
        zip.finish().unwrap();
    }
    let start = std::time::Instant::now();
    let book = EpubBook::open(&src).unwrap();
    let open_elapsed = start.elapsed();
    let start = std::time::Instant::now();
    let (images, _warnings) = book.list_images_with_warnings();
    let inventory_elapsed = start.elapsed();
    eprintln!(
        "bench: open={open_elapsed:?} inventory={inventory_elapsed:?} images={}",
        images.len()
    );
    assert!(open_elapsed.as_secs() < 30);
    assert!(inventory_elapsed.as_secs() < 30);
}
