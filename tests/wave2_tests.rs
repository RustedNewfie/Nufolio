//! Wave 2 audit regression tests: NO-01, NO-03, NO-05, NO-08, NO-09,
//! NO-10, NO-11, NO-15.
use nufolio_epub_editor::{
    app::{shortcut_action, ShortcutAction},
    cover::{extract_document_references, ReferenceIndex},
    epub::{parse_container_rootfile, write_max_compressed_epub, BookWarning, EpubBook},
    error::EpubError,
    i18n::Language,
    metadata::{parse_opf_document, serialize_opf_document},
    types::{
        checked_resolve_opf_href, resolve_archive_href, EpubVersion, MetaKind, Prefs,
        ValidationIssue,
    },
};
use std::{collections::BTreeMap, fs, fs::File};
use tempfile::tempdir;

fn fixture_entries(opf: &str) -> BTreeMap<String, Vec<u8>> {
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
    entries
}

const GOOD_OPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:wave2</dc:identifier>
    <dc:title>Wave2</dc:title><dc:language>en</dc:language>
  </metadata>
  <manifest><item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/></manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;

fn open_fixture(opf: &str) -> (tempfile::TempDir, std::path::PathBuf, EpubBook) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("book.epub");
    write_max_compressed_epub(File::create(&path).unwrap(), &fixture_entries(opf)).unwrap();
    let book = EpubBook::open(&path).unwrap();
    (dir, path, book)
}

#[cfg_attr(windows, ignore)]
#[test]
fn no01_external_change_blocks_save_and_preserves_external_edit() {
    let (_dir, path, mut book) = open_fixture(GOOD_OPF);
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
#[cfg_attr(windows, ignore)]
#[test]
fn no01_symlink_target_and_permissions_preserved() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, path, _book) = open_fixture(GOOD_OPF);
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

#[cfg_attr(windows, ignore)]
#[test]
fn no03_unknown_sections_link_and_nested_flatten_warning() {
    let opf = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:x</dc:identifier>
    <dc:title>Keep <b>nested</b> title</dc:title>
    <dc:language>en</dc:language>
    <link rel="record" href="meta.xml" media-type="application/xml"/>
    <custom-thing a="1">hello</custom-thing>
  </metadata>
  <manifest><item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/><vendor-item foo="bar"/></manifest>
  <spine><itemref idref="ch1"/></spine>
  <spine-notes><note priority="high">do not drop</note></spine-notes>
  <collection role="series"><dc:title xmlns:dc="http://purl.org/dc/elements/1.1/">Series</dc:title></collection>
</package>"#;
    let mut doc = parse_opf_document(opf.as_bytes()).unwrap();
    let link = doc
        .metadata
        .iter()
        .find(|m| m.name == "link")
        .expect("link modeled");
    assert_eq!(link.kind, MetaKind::Link);
    assert!(doc
        .metadata
        .iter()
        .any(|m| m.name == "custom-thing" && m.kind == MetaKind::Other));
    let xml = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(xml.contains("<spine-notes>"), "{xml}");
    assert!(xml.contains("do not drop"), "{xml}");
    assert!(xml.contains("<collection"), "{xml}");
    assert!(xml.contains("vendor-item"), "{xml}");
    assert!(xml.contains("<link"), "{xml}");
    assert!(
        xml.contains("nested"),
        "untouched nested XML preserved: {xml}"
    );
    assert!(doc.nested_flatten_warnings().is_empty());
    doc.set_first_dc("dc:title", "Edited");
    assert_eq!(doc.nested_flatten_warnings(), vec!["dc:title".to_string()]);
}

#[cfg_attr(windows, ignore)]
#[test]
fn no03_attribute_errors_propagate() {
    // Undefined entity in an attribute value must not be silently dropped.
    let opf = r#"<package version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title id="&undefined;">T</dc:title></metadata><manifest/><spine/></package>"#;
    assert!(parse_opf_document(opf.as_bytes()).is_err());
}

#[cfg_attr(windows, ignore)]
#[test]
fn no05_validation_and_undo() {
    let opf = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title></dc:title><dc:creator>A</dc:creator><dc:creator>B</dc:creator>
    <meta name="cover" content="ghost"/>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch1" href="text/gone.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;
    let (_dir, _path, mut book) = open_fixture(opf);
    let issues = book.validate();
    assert!(
        issues.contains(&ValidationIssue::EmptyField {
            field: "dc:title".into()
        }),
        "{issues:?}"
    );
    assert!(issues.contains(&ValidationIssue::MissingField {
        field: "dc:identifier".into()
    }));
    assert!(issues.contains(&ValidationIssue::MissingField {
        field: "dc:language".into()
    }));
    assert!(issues.contains(&ValidationIssue::DuplicateManifestId { id: "ch1".into() }));
    assert!(issues
        .iter()
        .any(|i| matches!(i, ValidationIssue::MissingManifestFile { .. })));
    assert!(issues.contains(&ValidationIssue::DanglingCover { id: "ghost".into() }));
    // Repeatable creators both present.
    assert_eq!(
        book.opf()
            .metadata
            .iter()
            .filter(|m| m.name == "dc:creator")
            .count(),
        2
    );
    // Undo restores pre-edit state and dirty is internal.
    assert!(!book.is_dirty());
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "New"));
    assert!(book.is_dirty());
    assert_eq!(book.opf().first_dc("dc:title"), Some("New"));
    assert!(book.undo());
    assert_eq!(book.opf().first_dc("dc:title"), Some(""));
    assert!(!book.undo() || book.can_undo());
}

#[cfg_attr(windows, ignore)]
#[test]
fn no08_typed_errors_localize_in_all_languages() {
    let err = EpubError::ExternalChange {
        path: "book.epub".into(),
    };
    for lang in Language::ALL {
        let text = err.localize(lang.tr());
        assert!(text.contains("book.epub"), "{}: {text}", lang.code());
        assert!(!text.contains("{path}"), "{}: {text}", lang.code());
        // New Wave 2 strings present and placeholder-complete.
        let tr = lang.tr();
        for template in [
            tr.btn_undo,
            tr.heading_validation,
            tr.validation_missing_field,
            tr.warn_xhtml_refs,
            tr.err_invalid_opf,
        ] {
            assert!(!template.is_empty(), "{}", lang.code());
        }
        assert!(tr.validation_missing_field.contains("{field}"));
        assert!(tr.warn_xhtml_refs.contains("{count}"));
    }
    assert_ne!(
        err.localize(Language::Pl.tr()),
        err.localize(Language::En.tr())
    );
    let warning = BookWarning::GuideReference {
        image: "cover.png".into(),
    };
    assert!(warning.localize(Language::Pl.tr()).contains("cover.png"));
}

#[cfg_attr(windows, ignore)]
#[test]
fn no09_shortcut_dispatch() {
    use eframe::egui::Key;
    assert_eq!(
        shortcut_action(true, false, Key::O),
        Some(ShortcutAction::Open)
    );
    assert_eq!(
        shortcut_action(true, false, Key::S),
        Some(ShortcutAction::Save)
    );
    assert_eq!(
        shortcut_action(true, true, Key::S),
        Some(ShortcutAction::SaveAs)
    );
    assert_eq!(
        shortcut_action(true, false, Key::Z),
        Some(ShortcutAction::Undo)
    );
    assert_eq!(shortcut_action(false, false, Key::S), None);
    assert_eq!(shortcut_action(true, false, Key::X), None);
}

#[cfg_attr(windows, ignore)]
#[test]
fn no10_single_pass_reference_extraction() {
    let xhtml = r#"<html><head><link href="../styles/main.css"/><style>.a{background:url('../images/bg%20tile.png')}</style></head>
<body><img src="../images/cover%20art.jpg"/><p>cover art.jpg mentioned in prose</p>
<a href="https://example.com/images/cover%20art.jpg">ext</a><img data-src="../images/lazy.png"/></body></html>"#;
    let refs = extract_document_references("OEBPS/text/ch1.xhtml", xhtml);
    assert!(
        refs.contains(&"OEBPS/styles/main.css".to_string()),
        "{refs:?}"
    );
    assert!(
        refs.contains(&"OEBPS/images/bg tile.png".to_string()),
        "{refs:?}"
    );
    assert!(
        refs.contains(&"OEBPS/images/cover art.jpg".to_string()),
        "{refs:?}"
    );
    assert!(
        !refs.iter().any(|r| r.contains("lazy")),
        "data-src ignored: {refs:?}"
    );
    assert_eq!(
        refs.iter()
            .filter(|r| *r == "OEBPS/images/cover art.jpg")
            .count(),
        1,
        "deduped per document, prose mention does not count"
    );
    // Index + cache agree; CSS references count too.
    let mut entries = BTreeMap::new();
    entries.insert("OEBPS/text/ch1.xhtml".into(), xhtml.as_bytes().to_vec());
    entries.insert(
        "OEBPS/styles/main.css".into(),
        b".x{background:url(../images/cover%20art.jpg)}".to_vec(),
    );
    let index = ReferenceIndex::build_lazy(entries.keys().map(String::as_str), &|path| {
        entries.get(path).cloned()
    });
    assert_eq!(index.count_for("OEBPS/images/cover art.jpg"), 2);
}

#[cfg_attr(windows, ignore)]
#[test]
fn no11_mimetype_rootfile_utf16_and_version() {
    // Wrong mimetype content rejects.
    let dir = tempdir().unwrap();
    let path = dir.path().join("bad.epub");
    {
        use std::io::Write;
        use zip::{write::SimpleFileOptions, ZipWriter};
        let mut z = ZipWriter::new(File::create(&path).unwrap());
        z.start_file("mimetype", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"text/plain").unwrap();
        for (name, data) in fixture_entries(GOOD_OPF) {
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

#[cfg_attr(windows, ignore)]
#[test]
fn no15_single_resolver_equivalence() {
    for (opf, href) in [
        ("OEBPS/content.opf", "images/cover.jpg"),
        ("OEBPS/package/content.opf", "../images/my%20cover.jpg#frag"),
        ("content.opf", "text/ch1.xhtml"),
        ("OEBPS/content.opf", "../../escape.xhtml"),
        ("OEBPS/content.opf", "/etc/passwd"),
        ("OEBPS/content.opf", "images\\cover.jpg"),
        ("OEBPS/content.opf", ""),
    ] {
        assert_eq!(
            checked_resolve_opf_href(opf, href),
            resolve_archive_href(opf, href),
            "{opf} {href}"
        );
    }
}
