use nufolio_epub_editor::{
    epub::{write_max_compressed_epub, EpubBook, MIMETYPE_BYTES},
    types::Prefs,
};
use std::{collections::BTreeMap, fs::File, io::Read};
use tempfile::tempdir;
use zip::{CompressionMethod, ZipArchive};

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
        .add_image_bytes(
            "poster.png",
            "image/png",
            vec![137, 80, 78, 71, 13, 10, 26, 10],
            true,
            true,
        )
        .unwrap();
    assert_eq!(book.opf.active_cover_id().as_deref(), Some(img_id.as_str()));

    let report = book.save_in_place(&Prefs::default()).unwrap();
    assert_eq!(report.compression_level, 9);

    let mut reopened = EpubBook::open(&epub_path).unwrap();
    let images = reopened.list_images();
    assert_eq!(images.len(), 1);
    let path = images[0].archive_path.clone();
    reopened.remove_image(&path).unwrap();
    assert!(reopened.list_images().is_empty());
    assert!(reopened.opf.active_cover_id().is_none());
}
