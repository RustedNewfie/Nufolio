//! NO2 wave 1 (P1) regression tests: NO2-01 header-prefix inventory,
//! NO2-02 DRM/encryption/font-obfuscation detection and edit blocks,
//! NO2-06 unreadable referencing documents surfaced as warnings.
use nufolio_epub_editor::{
    cover::ReferenceIndex,
    epub::{write_max_compressed_epub, BookWarning, EpubBook},
    error::EpubError,
    i18n::Language,
    types::Prefs,
};
use std::{collections::BTreeMap, fs::File};
use tempfile::tempdir;

const CONTAINER: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

const OPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:no2-wave1</dc:identifier>
    <dc:title>Wave1</dc:title><dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover" href="images/cover.png" media-type="image/png" properties="cover-image"/>
    <item id="font" href="fonts/book.otf" media-type="font/otf"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;

// Valid 1x1 RGBA PNG.
const PNG_1X1: [u8; 68] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 96, 0, 2, 0, 0, 5, 0, 1,
    122, 94, 171, 63, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn fixture(extra: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, std::path::PathBuf, EpubBook) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let mut entries = BTreeMap::new();
    entries.insert("META-INF/container.xml".into(), CONTAINER.to_vec());
    entries.insert("OEBPS/content.opf".into(), OPF.as_bytes().to_vec());
    entries.insert(
        "OEBPS/text/ch1.xhtml".into(),
        b"<html><body><img src=\"../images/cover.png\"/></body></html>".to_vec(),
    );
    entries.insert("OEBPS/images/cover.png".into(), PNG_1X1.to_vec());
    entries.insert("OEBPS/fonts/book.otf".into(), b"fake-font-bytes".to_vec());
    for (name, bytes) in extra {
        entries.insert(name.to_string(), bytes.clone());
    }
    write_max_compressed_epub(File::create(&path).unwrap(), &entries).unwrap();
    let book = EpubBook::open(&path).unwrap();
    (dir, path, book)
}

fn encryption_xml(algorithm: &str, uri: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"
  xmlns:enc="http://www.w3.org/2001/04/xmlenc#">
  <enc:EncryptedData>
    <enc:EncryptionMethod Algorithm="{algorithm}"/>
    <enc:CipherData><enc:CipherReference URI="{uri}"/></enc:CipherData>
  </enc:EncryptedData>
</encryption>"#
    )
    .into_bytes()
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_02_encrypted_book_detected_and_save_blocked() {
    let (_dir, path, mut book) = fixture(&[(
        "META-INF/encryption.xml",
        encryption_xml(
            "http://www.w3.org/2001/04/xmlenc#aes256-cbc",
            "OEBPS/images/cover.png",
        ),
    )]);
    assert!(book.protection().is_protected());
    assert!(book.protection().blocks_save());
    assert!(book
        .protection()
        .encrypted_entries
        .contains("OEBPS/images/cover.png"));
    assert!(book.warnings().contains(&BookWarning::ProtectedBook));
    // Warning is localized in every language.
    for lang in Language::ALL {
        assert!(!BookWarning::ProtectedBook.localize(lang.tr()).is_empty());
        assert!(!EpubError::ProtectedBook.localize(lang.tr()).is_empty());
    }
    assert!(matches!(
        book.save_to(&path, &Prefs::default()),
        Err(EpubError::ProtectedBook)
    ));
    assert!(matches!(
        book.remove_image("OEBPS/images/cover.png"),
        Err(EpubError::ProtectedBook)
    ));
    assert!(matches!(
        book.set_cover("cover", true),
        Err(EpubError::ProtectedBook)
    ));
    assert!(matches!(
        book.promote_orphan_image("OEBPS/images/cover.png", true, true),
        Err(EpubError::ProtectedBook)
    ));
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_02_rights_xml_blocks_save() {
    let (_dir, path, mut book) = fixture(&[(
        "META-INF/rights.xml",
        b"<rights xmlns=\"http://ns.adobe.com/adept\"/>".to_vec(),
    )]);
    assert!(book.protection().has_rights);
    assert!(matches!(
        book.save_to(&path, &Prefs::default()),
        Err(EpubError::ProtectedBook)
    ));
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_02_obfuscated_font_allows_save_until_identifier_changes() {
    let (_dir, path, mut book) = fixture(&[(
        "META-INF/encryption.xml",
        encryption_xml("http://www.idpf.org/2008/embedding", "OEBPS/fonts/book.otf"),
    )]);
    assert!(book.protection().is_protected());
    assert!(!book.protection().blocks_save());
    assert!(book
        .protection()
        .obfuscated_fonts
        .contains("OEBPS/fonts/book.otf"));
    // Unchanged identifier: save succeeds.
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Retitled"));
    book.save_to(&path, &Prefs::default()).unwrap();
    // Changing the identifier would break the obfuscated font key.
    book.edit_opf(|opf| opf.set_first_dc("dc:identifier", "urn:uuid:changed"));
    assert!(matches!(
        book.save_to(&path, &Prefs::default()),
        Err(EpubError::ProtectedBook)
    ));
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_02_unprotected_book_unaffected() {
    let (_dir, path, mut book) = fixture(&[]);
    assert!(!book.protection().is_protected());
    assert!(!book.warnings().contains(&BookWarning::ProtectedBook));
    book.save_to(&path, &Prefs::default()).unwrap();
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_01_prefix_read_is_bounded_and_inventory_uses_header() {
    let mut big_png = PNG_1X1.to_vec();
    big_png.resize(3 * 1024 * 1024, 0);
    let dir = tempdir().unwrap();
    let path = dir.path().join("book.epub");
    let mut entries = BTreeMap::new();
    entries.insert("META-INF/container.xml".into(), CONTAINER.to_vec());
    entries.insert("OEBPS/content.opf".into(), OPF.as_bytes().to_vec());
    entries.insert(
        "OEBPS/text/ch1.xhtml".into(),
        b"<html><body><img src=\"../images/cover.png\"/></body></html>".to_vec(),
    );
    entries.insert("OEBPS/images/cover.png".into(), big_png);
    entries.insert("OEBPS/fonts/book.otf".into(), b"fake".to_vec());
    write_max_compressed_epub(File::create(&path).unwrap(), &entries).unwrap();
    let book = EpubBook::open(&path).unwrap();

    let prefix = book
        .read_entry_prefix("OEBPS/images/cover.png", 64)
        .unwrap()
        .unwrap();
    assert_eq!(prefix.len(), 64);
    assert_eq!(book.read_entry_prefix("nope", 64).unwrap(), None);

    let (assets, warnings) = book.list_images_with_warnings();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].dimensions, Some((1, 1)));
    assert_eq!(assets[0].xhtml_refs, 1);
    // Inventory equivalence with the plain wrapper.
    assert_eq!(book.list_images().len(), assets.len());
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_06_unreadable_referencing_doc_is_reported() {
    let paths = ["OEBPS/text/ch1.xhtml", "OEBPS/text/ch2.xhtml"];
    let index = ReferenceIndex::build_lazy(paths.iter().copied(), &|path| {
        if path.ends_with("ch1.xhtml") {
            Some(b"<html><img src=\"../images/cover.png\"/></html>".to_vec())
        } else {
            None // exists in the index but cannot be read
        }
    });
    assert_eq!(index.count_for("OEBPS/images/cover.png"), 1);
    assert_eq!(index.unreadable_docs(), ["OEBPS/text/ch2.xhtml"]);
    let warning = BookWarning::UnreadableDocument {
        path: "OEBPS/text/ch2.xhtml".into(),
    };
    for lang in Language::ALL {
        let msg = warning.localize(lang.tr());
        assert!(msg.contains("ch2.xhtml"), "{msg}");
        assert!(!msg.contains("{path}"), "{msg}");
    }
}
