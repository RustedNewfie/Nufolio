//! Wave 1 audit regression tests: NO-02, NO-06, NO-07, NO-16 (+ i18n parity).
use nufolio_epub_editor::{
    epub::{write_max_compressed_epub, EpubBook},
    i18n::Language,
    types::{parse_prefs, save_prefs_to, AppTheme, Prefs},
};
use std::{collections::BTreeMap, fs::File};
use tempfile::tempdir;

const MIN_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 8, 215, 99, 248, 255, 255, 63, 0, 5, 254,
    2, 254, 167, 53, 129, 132, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn fixture(manifest: &str, extra: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".into(),
        br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec(),
    );
    entries.insert(
        "OEBPS/content.opf".into(),
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:wave1</dc:identifier>
    <dc:title>Wave1</dc:title><dc:language>en</dc:language>
  </metadata>
  <manifest>{manifest}</manifest>
  <spine><itemref idref="ch1"/></spine>
  <guide><reference type="cover" title="Cover" href="images/cover.png"/></guide>
</package>"#
        )
        .into_bytes(),
    );
    entries.insert(
        "OEBPS/text/ch1.xhtml".into(),
        b"<html><body><img src=\"../images/cover.png\"/></body></html>".to_vec(),
    );
    for (name, data) in extra {
        entries.insert((*name).into(), data.clone());
    }
    write_max_compressed_epub(File::create(&path).unwrap(), &entries).unwrap();
    (dir, path)
}

fn plain_book() -> (tempfile::TempDir, EpubBook) {
    let (dir, path) = fixture(
        r#"<item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>"#,
        &[],
    );
    let book = EpubBook::open(&path).unwrap();
    (dir, book)
}

#[cfg_attr(windows, ignore)]
#[test]
fn no02_rejects_corrupt_mislabelled_and_oversized_imports() {
    let (_dir, mut book) = plain_book();
    // Corrupt bytes with a PNG name.
    assert!(book
        .add_image_bytes("x.png", "image/png", b"not an image".to_vec(), false, true)
        .is_err());
    // Real PNG mislabelled as JPEG (extension and declared type agree, content does not).
    assert!(book
        .add_image_bytes("x.jpg", "image/jpeg", MIN_PNG.to_vec(), false, true)
        .is_err());
    // Declared type disagrees with extension.
    assert!(book
        .add_image_bytes("x.png", "image/jpeg", MIN_PNG.to_vec(), false, true)
        .is_err());
    // Truncated PNG header only.
    assert!(book
        .add_image_bytes(
            "x.png",
            "image/png",
            vec![137, 80, 78, 71, 13, 10, 26, 10],
            false,
            true
        )
        .is_err());
    // Oversized (> 64 MiB entry cap).
    assert!(book
        .add_image_bytes(
            "big.png",
            "image/png",
            vec![0u8; 64 * 1024 * 1024 + 1],
            false,
            true
        )
        .is_err());
    assert!(!book.is_dirty());
    assert!(book.list_images().is_empty());
}

#[cfg_attr(windows, ignore)]
#[test]
fn no02_accepts_valid_png_svg_and_avif_rejects_svg_entities() {
    let (_dir, mut book) = plain_book();
    book.add_image_bytes("ok.png", "image/png", MIN_PNG.to_vec(), false, true)
        .unwrap();
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>"#;
    book.add_image_bytes("ok.svg", "image/svg+xml", svg.to_vec(), false, true)
        .unwrap();
    let evil_svg =
        br#"<!DOCTYPE svg [<!ENTITY x "y">]><svg xmlns="http://www.w3.org/2000/svg"></svg>"#;
    assert!(book
        .add_image_bytes("evil.svg", "image/svg+xml", evil_svg.to_vec(), false, true)
        .is_err());
    // Minimal AVIF: ftyp brand + meta/iprp/ipco/ispe dimensions.
    let mut avif = Vec::new();
    avif.extend_from_slice(&[0, 0, 0, 24]);
    avif.extend_from_slice(b"ftypavif");
    avif.extend_from_slice(&[0, 0, 0, 0]);
    avif.extend_from_slice(b"avifmif1");
    // meta (FullBox: 4-byte version/flags) wrapping iprp > ipco > ispe.
    avif.extend_from_slice(&48u32.to_be_bytes());
    avif.extend_from_slice(b"meta");
    avif.extend_from_slice(&[0, 0, 0, 0]);
    avif.extend_from_slice(&36u32.to_be_bytes());
    avif.extend_from_slice(b"iprp");
    avif.extend_from_slice(&28u32.to_be_bytes());
    avif.extend_from_slice(b"ipco");
    avif.extend_from_slice(&20u32.to_be_bytes());
    avif.extend_from_slice(b"ispe");
    avif.extend_from_slice(&[0, 0, 0, 0]);
    avif.extend_from_slice(&100u32.to_be_bytes());
    avif.extend_from_slice(&200u32.to_be_bytes());
    book.add_image_bytes("ok.avif", "image/avif", avif, false, true)
        .unwrap();
    assert_eq!(book.list_images().len(), 3);
}

#[cfg_attr(windows, ignore)]
#[test]
fn no02_add_image_from_path_caps_and_validates() {
    let (dir, mut book) = plain_book();
    let bad = dir.path().join("fake.png");
    std::fs::write(&bad, b"hello").unwrap();
    assert!(book.add_image_from_path(&bad, false, true).is_err());
    let good = dir.path().join("real.png");
    std::fs::write(&good, MIN_PNG).unwrap();
    assert!(book.add_image_from_path(&good, false, true).is_ok());
}

#[cfg_attr(windows, ignore)]
#[test]
fn no06_remove_image_cleans_duplicates_attrs_and_warns() {
    let manifest = r#"<item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover" href="images/cover.png" media-type="image/png" properties="cover-image" media-overlay="overlay1"/>
    <item id="cover2" href="images/cover.png" media-type="image/png" fallback="ch1"/>"#;
    let (_dir, path) = fixture(
        manifest,
        &[
            ("OEBPS/images/cover.png", MIN_PNG.to_vec()),
            (
                "OEBPS/styles.css",
                b"body{background:url(images/cover.png)}".to_vec(),
            ),
        ],
    );
    let mut book = EpubBook::open(&path).unwrap();
    let warnings = book.remove_image("OEBPS/images/cover.png").unwrap();
    assert!(
        warnings.iter().any(|w| w.to_string().contains("guide")),
        "guide warning: {warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.to_string().contains("styles.css")),
        "css warning: {warnings:?}"
    );
    assert!(
        warnings.iter().any(|w| w.to_string().contains("ch1.xhtml")),
        "xhtml warning: {warnings:?}"
    );
    assert!(book.opf().manifest.iter().all(|i| !i.is_image()));
    assert!(book.opf().active_cover_id().is_none());
    let xml = book.serialized_opf_xml().unwrap();
    assert!(!xml.contains("media-overlay"), "extra attrs purged: {xml}");
    assert!(
        !xml.contains("fallback=\"ch1\""),
        "extra attrs purged: {xml}"
    );
    // Re-adding a file that reuses the removed ID must not resurrect attrs.
    let id = book
        .add_image_bytes("cover.png", "image/png", MIN_PNG.to_vec(), false, true)
        .unwrap();
    assert_eq!(id, "cover");
    let xml = book.serialized_opf_xml().unwrap();
    assert!(!xml.contains("media-overlay"), "no ghost attrs: {xml}");
}

#[cfg_attr(windows, ignore)]
#[test]
fn no07_promote_orphan_to_cover_roundtrip() {
    let (_dir, path) = fixture(
        r#"<item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>"#,
        &[("images/orphan.png", MIN_PNG.to_vec())],
    );
    let mut book = EpubBook::open(&path).unwrap();
    let images = book.list_images();
    assert_eq!(images.len(), 1);
    assert!(images[0].is_orphan);
    let id = book
        .promote_orphan_image("images/orphan.png", true, true)
        .unwrap();
    assert_eq!(book.opf().active_cover_id().as_deref(), Some(id.as_str()));
    let item = book.opf().manifest.iter().find(|i| i.id == id).unwrap();
    assert_eq!(item.href, "../images/orphan.png");
    assert!(!book.list_images()[0].is_orphan);
    // Promoting again is idempotent; missing/corrupt orphans are rejected.
    assert_eq!(
        book.promote_orphan_image("images/orphan.png", false, true)
            .unwrap(),
        id
    );
    assert!(book
        .promote_orphan_image("images/nope.png", false, true)
        .is_err());
    book.try_insert_archive_entry("images/bad.png", b"junk".to_vec())
        .unwrap();
    assert!(book
        .promote_orphan_image("images/bad.png", false, true)
        .is_err());
}

#[cfg_attr(windows, ignore)]
#[test]
fn no16_atomic_prefs_roundtrip_and_failure() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sub/settings.cfg");
    let prefs = Prefs {
        theme: AppTheme::Dark,
        language: Some(Language::Pl),
        auto_update_modified: false,
        write_epub2_cover_meta: false,
        ..Default::default()
    };
    save_prefs_to(&path, &prefs).unwrap();
    let loaded = parse_prefs(&std::fs::read_to_string(&path).unwrap());
    assert_eq!(loaded, prefs);
    // Overwrite replaces cleanly and leaves no temp files behind.
    save_prefs_to(&path, &Prefs::default()).unwrap();
    let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name() != "settings.cfg")
        .collect();
    assert!(leftovers.is_empty(), "temp leftovers: {leftovers:?}");
    // Failure (parent is a file) errors without touching the target.
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"x").unwrap();
    assert!(save_prefs_to(&blocker.join("settings.cfg"), &prefs).is_err());
}

#[cfg_attr(windows, ignore)]
#[test]
fn wave1_new_ui_strings_present_in_all_44_languages() {
    for lang in Language::ALL {
        let tr = lang.tr();
        assert!(!tr.btn_apply.trim().is_empty(), "{lang:?} btn_apply");
        assert!(
            !tr.label_orphan_badge.trim().is_empty(),
            "{lang:?} orphan badge"
        );
    }
}
