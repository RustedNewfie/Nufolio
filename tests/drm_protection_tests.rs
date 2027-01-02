//! DRM, encryption.xml, rights.xml, and font-obfuscation detection and edit/save guards.
use nufolio_epub_editor::{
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
    <dc:identifier id="uid">urn:uuid:drm-tests</dc:identifier>
    <dc:title>DRM Protection Tests</dc:title><dc:language>en</dc:language>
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

#[test]
fn no2_02_unprotected_book_unaffected() {
    let (_dir, path, mut book) = fixture(&[]);
    assert!(!book.protection().is_protected());
    assert!(!book.warnings().contains(&BookWarning::ProtectedBook));
    book.save_to(&path, &Prefs::default()).unwrap();
}

#[test]
fn is_entry_protected_matches_encrypted_and_obfuscated_paths() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"
  xmlns:enc="http://www.w3.org/2001/04/xmlenc#">
  <enc:EncryptedData>
    <enc:EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes256-cbc"/>
    <enc:CipherData><enc:CipherReference URI="OEBPS/images/cover.png"/></enc:CipherData>
  </enc:EncryptedData>
  <enc:EncryptedData>
    <enc:EncryptionMethod Algorithm="http://www.idpf.org/2008/embedding"/>
    <enc:CipherData><enc:CipherReference URI="OEBPS/fonts/book.otf"/></enc:CipherData>
  </enc:EncryptedData>
</encryption>"#;
    let (_dir, _path, book) = fixture(&[("META-INF/encryption.xml", xml.to_vec())]);
    let prot = book.protection();
    assert!(prot.is_entry_protected("OEBPS/images/cover.png"));
    assert!(prot.is_entry_protected("OEBPS/fonts/book.otf"));
    assert!(!prot.is_entry_protected("OEBPS/text/ch1.xhtml"));
    assert!(prot.blocks_save());
}

#[test]
fn r3_03_protection_handles_case_variants_and_non_canonical_cipher_uris() {
    use nufolio_epub_editor::epub::detect_book_protection;

    // Case-variant META-INF/rights.xml must still block saves.
    let (_dir, path, mut rights_book) = fixture(&[(
        "meta-inf/Rights.XML",
        b"<rights xmlns=\"http://ns.adobe.com/adept\"/>".to_vec(),
    )]);
    assert!(rights_book.protection().has_rights);
    assert!(matches!(
        rights_book.save_to(&path, &Prefs::default()),
        Err(EpubError::ProtectedBook)
    ));

    // Case-variant META-INF/Encryption.XML with non-canonical CipherReference URIs.
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/Encryption.XML".to_string(),
        encryption_xml(
            "http://www.w3.org/2001/04/xmlenc#aes256-cbc",
            "/OEBPS/Images/../images/./cover.png",
        ),
    );
    let prot = detect_book_protection(&entries);
    assert!(prot.blocks_save());
    assert!(prot.is_entry_protected("OEBPS/images/cover.png"));
    assert!(prot.is_entry_protected("oebps/IMAGES/cover.png"));
    assert!(prot.is_entry_protected("./OEBPS/Images/../images/cover.png"));
    assert!(!prot.is_entry_protected("OEBPS/text/ch1.xhtml"));
}
