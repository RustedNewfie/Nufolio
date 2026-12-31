use nufolio_epub_editor::{
    cover::{extract_document_references, sniff_image_media_type, validate_imported_image},
    epub::{write_max_compressed_epub, EpubBook},
    error::EpubError,
    i18n::Language,
    metadata::{parse_opf_document, serialize_opf_document},
    types::{resolve_archive_href, resolve_opf_href, MetaKind, Prefs},
};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::Path,
};
use tempfile::tempdir;

const MIN_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 8, 215, 99, 248, 255, 255, 63, 0, 5, 254,
    2, 254, 167, 53, 129, 132, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn container_xml(opf_path: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="{opf_path}" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#
    )
    .into_bytes()
}

fn minimal_opf(extra_manifest: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:rv-tests</dc:identifier>
    <dc:title>Review Tests</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    {extra_manifest}
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#
    )
    .into_bytes()
}

fn write_epub(path: &Path, opf_path: &str, opf_bytes: Vec<u8>, extras: Vec<(&str, Vec<u8>)>) {
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".to_string(),
        container_xml(opf_path),
    );
    entries.insert(opf_path.to_string(), opf_bytes);
    entries.insert(
        "OEBPS/text/ch1.xhtml".to_string(),
        b"<html><body><p>Chapter 1</p></body></html>".to_vec(),
    );
    for (p, data) in extras {
        entries.insert(p.to_string(), data);
    }
    write_max_compressed_epub(File::create(path).unwrap(), &entries).unwrap();
}

fn box_bytes(box_type: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let len = (8 + payload.len()) as u32;
    let mut out = Vec::with_capacity(len as usize);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(box_type);
    out.extend_from_slice(payload);
    out
}

fn make_valid_avif(width: u32, height: u32) -> Vec<u8> {
    let mut ftyp_payload = Vec::new();
    ftyp_payload.extend_from_slice(b"avif");
    ftyp_payload.extend_from_slice(&0u32.to_be_bytes());
    ftyp_payload.extend_from_slice(b"avifmif1");

    let mut ispe_payload = Vec::new();
    ispe_payload.extend_from_slice(&0u32.to_be_bytes()); // version + flags
    ispe_payload.extend_from_slice(&width.to_be_bytes());
    ispe_payload.extend_from_slice(&height.to_be_bytes());
    let ispe = box_bytes(b"ispe", &ispe_payload);
    let ipco = box_bytes(b"ipco", &ispe);
    let iprp = box_bytes(b"iprp", &ipco);
    let mut meta_payload = Vec::new();
    meta_payload.extend_from_slice(&0u32.to_be_bytes()); // FullBox version + flags
    meta_payload.extend_from_slice(&iprp);
    let meta = box_bytes(b"meta", &meta_payload);

    let mut avif = box_bytes(b"ftyp", &ftyp_payload);
    avif.extend_from_slice(&meta);
    avif
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv01_promote_orphan_with_reserved_chars_percent_encodes_href() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src.epub");
    let out = dir.path().join("out.epub");
    let orphan_path = "OEBPS/images/cover 1#2?3%4.png";
    write_epub(
        &src,
        "OEBPS/content.opf",
        minimal_opf(""),
        vec![(orphan_path, MIN_PNG.to_vec())],
    );

    let mut book = EpubBook::open(&src).unwrap();
    let id = book.promote_orphan_image(orphan_path, true, true).unwrap();
    let item = book.opf().manifest.iter().find(|i| i.id == id).unwrap();
    assert_eq!(item.href, "images/cover%201%232%3F3%254.png");
    assert!(book.validate().is_empty());

    book.save_to(&out, &Prefs::default()).unwrap();
    let reopened = EpubBook::open(&out).unwrap();
    assert!(reopened.validate().is_empty());
    assert!(reopened.contains_entry(orphan_path));
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv02_undo_snapshots_share_memory_entries_via_arc() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src.epub");
    write_epub(&src, "OEBPS/content.opf", minimal_opf(""), vec![]);

    let mut book = EpubBook::open(&src).unwrap();
    book.add_image_bytes("big.png", "image/png", MIN_PNG.to_vec(), false, false)
        .unwrap();
    let baseline = book.materialized_entry_bytes();
    assert_eq!(baseline, MIN_PNG.len() as u64);

    for i in 0..30 {
        let title = format!("Title {i}");
        book.edit_opf(|opf| opf.set_first_dc("dc:title", &title));
    }
    assert_eq!(book.materialized_entry_bytes(), baseline);
    assert!(book.undo());
    assert_eq!(book.opf().first_dc("dc:title"), Some("Title 28"));
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv03_large_archive_inventory_and_remove_stay_consistent() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("large.epub");
    let mut extras = Vec::new();
    let mut manifest = String::new();
    for i in 0..150 {
        let p = format!("OEBPS/text/ch_{i}.xhtml");
        let body = if i == 42 {
            b"<html><body><img src=\"../images/shared.png\"/></body></html>".to_vec()
        } else {
            b"<html><body><p>Plain chapter</p></body></html>".to_vec()
        };
        extras.push((p, body));
        manifest.push_str(&format!(
            r#"<item id="ch_{i}" href="text/ch_{i}.xhtml" media-type="application/xhtml+xml"/>"#
        ));
    }
    manifest.push_str(
        r#"<item id="shared" href="images/shared.png" media-type="image/png" properties="cover-image"/>"#,
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".to_string(),
        container_xml("OEBPS/content.opf"),
    );
    entries.insert("OEBPS/content.opf".to_string(), minimal_opf(&manifest));
    entries.insert("OEBPS/images/shared.png".to_string(), MIN_PNG.to_vec());
    for (p, data) in extras {
        entries.insert(p, data);
    }
    write_max_compressed_epub(File::create(&src).unwrap(), &entries).unwrap();

    let mut book = EpubBook::open(&src).unwrap();
    let images = book.list_images();
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].xhtml_refs, 1);
    let warnings = book.remove_image("OEBPS/images/shared.png").unwrap();
    assert_eq!(warnings.len(), 1);
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv04_and_rv16_fingerprint_tracks_save_and_detects_external_change() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("book.epub");
    write_epub(&src, "OEBPS/content.opf", minimal_opf(""), vec![]);

    let mut book = EpubBook::open(&src).unwrap();
    assert_eq!(
        book.original_size_bytes(),
        fs::metadata(&src).unwrap().len()
    );

    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Saved Once"));
    book.save_in_place(&Prefs::default()).unwrap();

    // Saving again immediately succeeds because fingerprint updated pre-persist.
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Saved Twice"));
    book.save_in_place(&Prefs::default()).unwrap();

    // External modification must cause save_in_place to fail with ExternalChange.
    let mut f = fs::OpenOptions::new().append(true).open(&src).unwrap();
    f.write_all(b"external-change").unwrap();
    drop(f);

    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Conflict"));
    let err = book.save_in_place(&Prefs::default()).unwrap_err();
    assert!(
        matches!(err, EpubError::ExternalChange { .. }),
        "got {err:?}"
    );
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv05_and_rv17_percent25_dir_and_opf_fallback_preserve_directory() {
    assert_eq!(
        resolve_archive_href("dir%25a/ch1.xhtml", "../img.png").as_deref(),
        Some("img.png")
    );
    assert_eq!(
        resolve_archive_href("100%dir/sub/ch1.xhtml", "pic.png").as_deref(),
        Some("100%dir/sub/pic.png")
    );
    assert_eq!(
        resolve_opf_href("OEBPS/content.opf", "images/cover.png?v=1#frag"),
        "OEBPS/images/cover.png"
    );
    assert_eq!(
        resolve_opf_href("OEBPS/content.opf", "images/bad%ZZ.png?query=1"),
        "OEBPS/images/bad%ZZ.png"
    );

    let dir = tempdir().unwrap();
    let src = dir.path().join("pct.epub");
    let mut entries = BTreeMap::new();
    entries.insert(
        "META-INF/container.xml".to_string(),
        container_xml("100%25dir/content.opf"),
    );
    entries.insert("100%dir/content.opf".to_string(), minimal_opf(""));
    entries.insert(
        "100%dir/text/ch1.xhtml".to_string(),
        b"<html><body>ok</body></html>".to_vec(),
    );
    write_max_compressed_epub(File::create(&src).unwrap(), &entries).unwrap();
    let book = EpubBook::open(&src).unwrap();
    assert_eq!(book.opf_path(), "100%dir/content.opf");
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv06_duplicate_manifest_ids_preserve_distinct_extra_attrs() {
    let opf_xml = br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:dup-id</dc:identifier>
    <dc:title>Dup IDs</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="dup" href="a.png" media-type="image/png" fallback="fb-a"/>
    <item id="dup" href="b.png" media-type="image/png" media-overlay="mo-b"/>
  </manifest>
  <spine/>
</package>"#;

    let doc = parse_opf_document(opf_xml).unwrap();
    let serialized = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(serialized.contains(r#"href="a.png""#) && serialized.contains(r#"fallback="fb-a""#));
    assert!(
        serialized.contains(r#"href="b.png""#) && serialized.contains(r#"media-overlay="mo-b""#)
    );
    assert!(!serialized.contains(r#"href="a.png" media-type="image/png" media-overlay="mo-b""#));
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv07_svg_and_svgz_validation_enforces_root_extension_and_doctype() {
    let safe_svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><text>Solar System</text></svg>"#;
    assert_eq!(sniff_image_media_type(safe_svg), Some("image/svg+xml"));
    assert!(validate_imported_image("image/svg+xml", safe_svg).is_ok());

    let html_with_svg = b"<html><body><svg></svg></body></html>";
    assert_eq!(sniff_image_media_type(html_with_svg), None);

    let ext_doctype_svg = br#"<!DOCTYPE svg SYSTEM "http://example.com/evil.dtd"><svg xmlns="http://www.w3.org/2000/svg"/>"#;
    assert!(validate_imported_image("image/svg+xml", ext_doctype_svg).is_err());

    let truncated_gz = &[0x1F, 0x8B, 0x08, 0x00, 0x00];
    assert!(validate_imported_image("image/svg+xml", truncated_gz).is_err());

    let fake_gz = [
        0x1F, 0x8B, 0x08, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let dir = tempdir().unwrap();
    let src = dir.path().join("svg.epub");
    write_epub(&src, "OEBPS/content.opf", minimal_opf(""), vec![]);
    let mut book = EpubBook::open(&src).unwrap();
    assert!(book
        .add_image_bytes("bad.svg", "image/svg+xml", fake_gz.to_vec(), false, false)
        .is_err());
    assert!(book
        .add_image_bytes("bad.svgz", "image/svg+xml", safe_svg.to_vec(), false, false)
        .is_err());
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv08_all_languages_define_localized_subject_label() {
    // The simple Metadata form tab is gone; dc:subject is labelled via the
    // localized picker/tag names in the Metadata tags tab.
    for lang in Language::ALL {
        let tr = lang.tr();
        assert!(
            !tr.meta_item_names[24].trim().is_empty(),
            "{lang:?} has empty subject label"
        );
        assert_ne!(
            tr.meta_item_names[24], tr.btn_add_metadata,
            "{lang:?} still aliases subject label to btn_add_metadata"
        );
    }
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv10_reference_extractor_ignores_comments_prose_and_handles_css_and_entities() {
    let xhtml = r#"
    <!-- <img src="../images/commented.png"/> -->
    <style>
      /* background: url(../images/css-comment.png); */
      .hero { background: url("../images/a)b.png"); }
      .bad { content: myurl(../images/nope.png); }
    </style>
    <p>In prose: src="../images/prose.png"</p>
    <img src="../images/fish&amp;chips.png" style="background-image: url('../images/inline.png')"/>
    "#;
    let refs = extract_document_references("OEBPS/text/ch1.xhtml", xhtml);
    assert!(
        refs.contains(&"OEBPS/images/a)b.png".to_string()),
        "refs={refs:?}"
    );
    assert!(
        refs.contains(&"OEBPS/images/fish&chips.png".to_string()),
        "refs={refs:?}"
    );
    assert!(
        refs.contains(&"OEBPS/images/inline.png".to_string()),
        "refs={refs:?}"
    );
    assert!(!refs.contains(&"OEBPS/images/commented.png".to_string()));
    assert!(!refs.contains(&"OEBPS/images/css-comment.png".to_string()));
    assert!(!refs.contains(&"OEBPS/images/prose.png".to_string()));
    assert!(!refs.contains(&"OEBPS/images/nope.png".to_string()));
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv13_avif_requires_real_isobmff_ispe_box() {
    let valid = make_valid_avif(320, 240);
    assert_eq!(sniff_image_media_type(&valid), Some("image/avif"));
    assert!(validate_imported_image("image/avif", &valid).is_ok());

    let mut fake = box_bytes(b"ftyp", b"avif\0\0\0\0avif");
    fake.extend_from_slice(&box_bytes(b"free", b"ispe\0\0\0\0\0\0\x01\0\0\0\x01\0"));
    assert_eq!(sniff_image_media_type(&fake), Some("image/avif"));
    assert!(validate_imported_image("image/avif", &fake).is_err());

    let missing_ispe = box_bytes(b"ftyp", b"avif\0\0\0\0avif");
    assert!(validate_imported_image("image/avif", &missing_ispe).is_err());
}

#[cfg_attr(windows, ignore)]
#[test]
fn rv18_nested_dc_text_inserts_space_when_flattened_after_edit() {
    let opf_xml = br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:nested</dc:identifier>
    <dc:title>Nested</dc:title>
    <dc:language>en</dc:language>
    <dc:description><p>One</p><p>Two</p></dc:description>
  </metadata>
  <manifest/>
  <spine/>
</package>"#;

    let mut doc = parse_opf_document(opf_xml).unwrap();
    let desc = doc
        .metadata
        .iter()
        .find(|m| m.kind == MetaKind::DublinCore && m.name == "dc:description")
        .unwrap();
    assert_eq!(desc.value, "One Two");

    // Unedited round-trip still emits raw nested markup verbatim.
    let unedited = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(unedited.contains("<p>One</p><p>Two</p>"));

    // Editing replaces it with the flattened spaced value.
    doc.set_first_dc("dc:description", "One Two Updated");
    let edited = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(edited.contains("<dc:description>One Two Updated</dc:description>"));
}

#[cfg_attr(windows, ignore)]
#[test]
fn aud02_svg_doctype_multibyte_prefix_does_not_panic() {
    // Byte index 9 falls inside the 3-byte UTF-8 em-dash sequence below.
    let bytes = "<!--x-->\u{2014}\u{2014}\u{2014}\u{2014}".as_bytes();
    assert!(bytes.len() >= 9);
    assert_eq!(sniff_image_media_type(bytes), None);
    assert!(validate_imported_image("image/svg+xml", bytes).is_err());

    let raw_multibyte = "\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}".as_bytes();
    assert!(raw_multibyte.len() >= 9);
    assert_eq!(sniff_image_media_type(raw_multibyte), None);
    assert!(validate_imported_image("image/svg+xml", raw_multibyte).is_err());
}

#[cfg(unix)]
#[cfg_attr(windows, ignore)]
#[test]
fn aud03_cyclic_symlink_save_does_not_stack_overflow() {
    let dir = tempdir().unwrap();
    let epub_path = dir.path().join("book.epub");
    write_epub(&epub_path, "OEBPS/content.opf", minimal_opf(""), vec![]);

    let link_a = dir.path().join("cycle_a.epub");
    let link_b = dir.path().join("cycle_b.epub");
    std::os::unix::fs::symlink(&link_b, &link_a).unwrap();
    std::os::unix::fs::symlink(&link_a, &link_b).unwrap();

    let mut book = EpubBook::open(&epub_path).unwrap();
    // Must terminate cleanly without infinite recursion or stack overflow.
    let _ = book.save_to(&link_a, &Prefs::default());
}

#[cfg_attr(windows, ignore)]
#[test]
fn aud17_remove_image_duplicate_id_preserves_other_item_extra_attrs() {
    let dir = tempdir().unwrap();
    let epub_path = dir.path().join("dup.epub");
    let manifest_extra = r#"
    <item id="dup" href="images/a.png" media-type="image/png" fallback="fb-a"/>
    <item id="dup" href="images/b.png" media-type="image/png" fallback="fb-b"/>"#;
    write_epub(
        &epub_path,
        "OEBPS/content.opf",
        minimal_opf(manifest_extra),
        vec![
            ("OEBPS/images/a.png", MIN_PNG.to_vec()),
            ("OEBPS/images/b.png", MIN_PNG.to_vec()),
        ],
    );

    let mut book = EpubBook::open(&epub_path).unwrap();
    book.remove_image("OEBPS/images/a.png").unwrap();

    let opf_xml = book.serialized_opf_xml().unwrap();
    assert!(!opf_xml.contains("images/a.png"));
    assert!(!opf_xml.contains("fallback=\"fb-a\""));
    assert!(opf_xml.contains("images/b.png"));
    assert!(opf_xml.contains("fallback=\"fb-b\""));
}

#[cfg_attr(windows, ignore)]
#[test]
fn rev04_try_insert_archive_entry_validates_safety_collisions_and_caps() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src.epub");
    let out = dir.path().join("out.epub");
    write_epub(&src, "OEBPS/content.opf", minimal_opf(""), vec![]);

    let mut book = EpubBook::open(&src).unwrap();
    assert!(matches!(
        book.try_insert_archive_entry("../evil.txt", b"x".to_vec()),
        Err(EpubError::UnsafePath { .. })
    ));
    assert!(matches!(
        book.try_insert_archive_entry("Mimetype", b"x".to_vec()),
        Err(EpubError::UnsafePath { .. })
    ));
    assert!(matches!(
        book.try_insert_archive_entry("OEBPS/text/CH1.XHTML", b"x".to_vec()),
        Err(EpubError::DuplicateEntry { .. })
    ));
    book.try_insert_archive_entry("OEBPS/extra.txt", b"ok".to_vec())
        .unwrap();
    assert!(book.contains_entry("OEBPS/extra.txt"));

    // NO2-05: the unchecked insert is crate-private now, so the public
    // path enforces the entry cap at insertion time; filling to the cap
    // succeeds and one more entry is rejected before it can reach save.
    let existing = book.entry_index().len();
    for idx in 0..(10_000 - existing) {
        book.try_insert_archive_entry(format!("OEBPS/many/{idx}.txt"), Vec::new())
            .unwrap();
    }
    assert!(matches!(
        book.try_insert_archive_entry("OEBPS/many/one-too-many.txt", Vec::new()),
        Err(EpubError::TooLarge { .. })
    ));
    // Saving an at-cap book still fails the streaming entry-count guard
    // (mimetype + 10,000 entries exceeds the archive cap).
    assert!(matches!(
        book.save_to(&out, &Prefs::default()),
        Err(EpubError::TooLarge { .. })
    ));
}

#[cfg_attr(windows, ignore)]
#[test]
fn rev05_external_change_detects_oversized_source_without_full_read() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src.epub");
    write_epub(&src, "OEBPS/content.opf", minimal_opf(""), vec![]);

    let mut book = EpubBook::open(&src).unwrap();
    book.edit_opf(|opf| opf.set_first_dc("dc:title", "Edited"));

    let replacement = File::create(&src).unwrap();
    replacement.set_len(300 * 1024 * 1024).unwrap();

    assert!(matches!(
        book.save_to(&src, &Prefs::default()),
        Err(EpubError::ExternalChange { .. })
    ));
}

#[cfg_attr(windows, ignore)]
#[test]
fn rev08_nested_empty_inline_element_adds_word_separator() {
    let opf = parse_opf_document(
        br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:rev08</dc:identifier>
    <dc:title>Nested Break</dc:title>
    <dc:language>en</dc:language>
    <dc:description>One<br/>Two</dc:description>
  </metadata>
  <manifest/>
  <spine/>
</package>"#,
    )
    .unwrap();
    assert_eq!(opf.first_dc("dc:description"), Some("One Two"));
    assert!(opf.nested_flatten_warnings().is_empty());
}

#[cfg_attr(windows, ignore)]
#[test]
fn aud02_svg_allows_entity_literal_in_text_and_comment_but_rejects_dtd_entity() {
    let prose_svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><!-- <!ENTITY example> --><text>Literal &lt;!ENTITY</text></svg>"#;
    assert!(validate_imported_image("image/svg+xml", prose_svg).is_ok());

    let dtd_entity_svg =
        br#"<!DOCTYPE svg [ <!ENTITY xxe "boom"> ]><svg xmlns="http://www.w3.org/2000/svg"/>"#;
    assert!(validate_imported_image("image/svg+xml", dtd_entity_svg).is_err());
}

#[cfg_attr(windows, ignore)]
#[test]
fn aud18_extract_refs_handles_srcset_css_import_and_style_boundary() {
    let xhtml = r#"
    <style>
      @import "../styles/theme.css";
      /* fake close </stylefoo> */
      .hero { background: url("../images/after-fake.png"); }
    </style>
    <img srcset="../images/small.png 1x, ../images/large.png 2x"/>
    "#;
    let refs = extract_document_references("OEBPS/text/ch1.xhtml", xhtml);
    assert!(refs.contains(&"OEBPS/styles/theme.css".to_string()));
    assert!(refs.contains(&"OEBPS/images/after-fake.png".to_string()));
    assert!(refs.contains(&"OEBPS/images/small.png".to_string()));
    assert!(refs.contains(&"OEBPS/images/large.png".to_string()));
}

#[cfg_attr(windows, ignore)]
#[test]
fn aud11_reference_index_decodes_utf16le_xhtml() {
    use nufolio_epub_editor::cover::ReferenceIndex;
    let xhtml = r#"<html><body><img src="../images/utf16.png"/></body></html>"#;
    let mut bytes = vec![0xFF, 0xFE];
    for unit in xhtml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let mut entries = BTreeMap::new();
    entries.insert("OEBPS/text/ch1.xhtml".to_string(), bytes);
    let idx = ReferenceIndex::build_lazy(entries.keys().map(String::as_str), &|path| {
        entries.get(path).cloned()
    });
    assert_eq!(idx.count_for("OEBPS/images/utf16.png"), 1);
}
