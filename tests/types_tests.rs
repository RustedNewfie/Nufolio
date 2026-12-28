use nufolio_epub_editor::types::{
    checked_resolve_opf_href, format_bytes, is_safe_zip_path, mime_for_image_path, parse_prefs,
    percent_decode_path, resolve_opf_href, serialize_prefs, AppTheme, ManifestItem, Prefs,
    SaveReport,
};
use std::path::{Path, PathBuf};

#[test]
fn guards_against_posix_and_windows_zip_traversal() {
    assert!(is_safe_zip_path("OEBPS/images/cover.jpg"));
    assert!(is_safe_zip_path("META-INF/container.xml"));
    assert!(!is_safe_zip_path("../evil.xml"));
    assert!(!is_safe_zip_path("OEBPS/../../secret"));
    assert!(!is_safe_zip_path("/etc/passwd"));
    assert!(!is_safe_zip_path("C:\\Windows\\system32"));
    assert!(!is_safe_zip_path("OEBPS\\images\\cover.jpg"));
}

#[test]
fn resolves_relative_opf_hrefs_cleanly() {
    assert_eq!(
        resolve_opf_href("OEBPS/content.opf", "images/cover.jpg"),
        "OEBPS/images/cover.jpg"
    );
    assert_eq!(
        resolve_opf_href("OEBPS/package/content.opf", "../images/cover.jpg#frag"),
        "OEBPS/images/cover.jpg"
    );
    assert_eq!(
        resolve_opf_href("OEBPS/content.opf", "images/my%20caf%C3%A9.jpg#top"),
        "OEBPS/images/my café.jpg"
    );
    assert_eq!(
        percent_decode_path("images/my%20cover.jpg").as_deref(),
        Some("images/my cover.jpg")
    );
    assert_eq!(percent_decode_path("bad%ZZ.jpg"), None);
    assert_eq!(percent_decode_path("trunc%2"), None);
    assert_eq!(percent_decode_path("bad%FF.jpg"), None);
    assert_eq!(
        checked_resolve_opf_href("OEBPS/package/content.opf", "../images/cover.jpg#frag?v=1"),
        Some("OEBPS/images/cover.jpg".into())
    );
    assert_eq!(
        checked_resolve_opf_href("OEBPS/content.opf", "images/my%20cover.jpg"),
        Some("OEBPS/images/my cover.jpg".into())
    );
    assert_eq!(
        checked_resolve_opf_href("OEBPS/content.opf", "%2e%2e/%2e%2e/secret.xhtml"),
        None
    );
    assert_eq!(
        checked_resolve_opf_href("OEBPS/content.opf", "images%5Csecret.jpg"),
        None
    );
    assert_eq!(
        checked_resolve_opf_href("OEBPS/content.opf", "images/bad%00.jpg"),
        None
    );
    assert_eq!(
        checked_resolve_opf_href("OEBPS/content.opf", "images/bad%ZZ.jpg"),
        None
    );
    assert_eq!(
        checked_resolve_opf_href("OEBPS/content.opf", "../../escape.xhtml"),
        None
    );
    assert_eq!(checked_resolve_opf_href("content.opf", "/etc/passwd"), None);
    assert_eq!(
        checked_resolve_opf_href("OEBPS/content.opf", "C:\\secret.jpg"),
        None
    );
    assert_eq!(
        checked_resolve_opf_href("OEBPS/content.opf", "images\\cover.jpg"),
        None
    );
    assert_eq!(checked_resolve_opf_href("OEBPS/content.opf", ""), None);
}

#[test]
fn roundtrips_settings_cfg_prefs_and_theme_aliases() {
    assert_eq!(AppTheme::from_key("paper"), Some(AppTheme::Light));
    assert_eq!(AppTheme::from_key("inverted"), Some(AppTheme::Dark));
    let prefs = Prefs {
        theme: AppTheme::Dark,
        language: Some(nufolio_epub_editor::i18n::Language::Pl),
        auto_update_modified: false,
        write_epub2_cover_meta: true,
    };
    let text = serialize_prefs(&prefs);
    assert_eq!(parse_prefs(&text), prefs);
}

#[test]
fn preserves_defaults_for_invalid_bools_comments_and_unknown_keys() {
    let raw = r#"
# Nufolio settings
unknown_key = something
auto_update_modified = maybe
write_epub2_cover_meta = no
theme = inverted
"#;
    let parsed = parse_prefs(raw);
    assert_eq!(parsed.theme, AppTheme::Dark);
    assert!(parsed.auto_update_modified);
    assert!(!parsed.write_epub2_cover_meta);
}

#[test]
fn formats_bytes_resolves_mimes_and_toggles_manifest_properties() {
    assert_eq!(format_bytes(512), "512 B");
    assert_eq!(format_bytes(2048), "2.0 KB");
    assert_eq!(format_bytes(1024 * 1024 * 2), "2.00 MB");

    assert_eq!(
        mime_for_image_path(Path::new("COVER.JPEG")),
        Some("image/jpeg")
    );
    assert_eq!(mime_for_image_path(Path::new("book.epub")), None);

    let mut item = ManifestItem {
        id: "img1".into(),
        href: "cover.svg".into(),
        media_type: "image/svg+xml".into(),
        properties: Some("svg".into()),
    };
    item.set_property("cover-image", true);
    assert!(item.has_property("svg"));
    assert!(item.has_property("cover-image"));
    item.set_property("cover-image", false);
    assert_eq!(item.properties.as_deref(), Some("svg"));

    let report = SaveReport {
        path: PathBuf::from("out.epub"),
        original_bytes: 1000,
        saved_bytes: 750,
        compression_level: 9,
        entry_count: 5,
    };
    assert_eq!(report.delta_bytes(), -250);
    assert!((report.savings_pct() - 25.0).abs() < 0.01);

    let zero_report = SaveReport {
        path: PathBuf::from("empty.epub"),
        original_bytes: 0,
        saved_bytes: 100,
        compression_level: 9,
        entry_count: 1,
    };
    assert_eq!(zero_report.savings_pct(), 0.0);
}

#[test]
fn meta_picker_items_create_sigil_entries() {
    use nufolio_epub_editor::types::{
        meta_entry_for_item, property_attr_for_item, MetaKind, META_PICKER_ITEMS, PROP_PICKER_ITEMS,
    };
    #[allow(clippy::type_complexity)]
    let expected: [(usize, &str, Option<(&str, &str)>); 28] = [
        (0, "dc:creator", Some(("opf:role", "aut"))),
        (1, "dc:contributor", None),
        (2, "dc:coverage", None),
        (3, "dc:creator", None),
        (4, "dc:custom", None),
        (5, "dc:date", None),
        (6, "dc:date", Some(("opf:event", "creation"))),
        (7, "dc:date", Some(("opf:event", "modification"))),
        (8, "dc:date", Some(("opf:event", "publication"))),
        (9, "dc:description", None),
        (10, "dc:format", None),
        (11, "dc:identifier", Some(("opf:scheme", "ASIN"))),
        (12, "dc:identifier", Some(("opf:scheme", ""))),
        (13, "dc:identifier", Some(("opf:scheme", "DOI"))),
        (14, "dc:identifier", Some(("opf:scheme", "ISBN"))),
        (15, "dc:identifier", Some(("opf:scheme", "ISSN"))),
        (16, "dc:identifier", None),
        (17, "dc:language", None),
        (18, "dc:publisher", None),
        (19, "dc:relation", None),
        (20, "dc:rights", None),
        (21, "meta", Some(("name", "calibre:series"))),
        (22, "meta", Some(("name", "calibre:series_index"))),
        (23, "dc:source", None),
        (24, "dc:subject", None),
        (25, "dc:title", None),
        (26, "meta", Some(("name", "calibre:title_sort"))),
        (27, "dc:type", None),
    ];
    assert_eq!(expected.len(), META_PICKER_ITEMS);
    for (idx, name, attr) in expected {
        let entry = meta_entry_for_item(1, idx, "");
        assert_eq!(entry.name, name, "item {idx}");
        if let Some((k, v)) = attr {
            assert_eq!(
                entry.attrs.get(k).map(String::as_str),
                Some(v),
                "item {idx}"
            );
        }
        if name == "meta" {
            assert_eq!(entry.kind, MetaKind::Meta, "item {idx}");
            assert!(entry.attrs.contains_key("content"), "item {idx}");
        }
    }
    // Custom element name, with and without dc: prefix.
    assert_eq!(meta_entry_for_item(1, 4, "rating").name, "dc:rating");
    assert_eq!(meta_entry_for_item(1, 4, "dc:rating").name, "dc:rating");
    // UUID identifier is prefilled and well-formed.
    let uuid_entry = meta_entry_for_item(1, 16, "");
    assert!(
        uuid_entry.value.starts_with("urn:uuid:"),
        "{}",
        uuid_entry.value
    );
    assert_eq!(uuid_entry.value.len(), "urn:uuid:".len() + 36);
    assert_ne!(
        meta_entry_for_item(1, 16, "").value,
        meta_entry_for_item(1, 16, "").value
    );
    let props = [
        "custom",
        "opf:scheme",
        "opf:event",
        "opf:file-as",
        "id",
        "opf:role",
        "opf:scheme",
        "xml:lang",
    ];
    assert_eq!(props.len(), PROP_PICKER_ITEMS);
    for (idx, attr) in props.iter().enumerate() {
        assert_eq!(property_attr_for_item(idx, ""), *attr, "prop {idx}");
    }
    assert_eq!(
        property_attr_for_item(0, "opf:custom-thing"),
        "opf:custom-thing"
    );
}

#[test]
fn xml_name_validators_reject_invalid_markup_chars() {
    use nufolio_epub_editor::types::{is_valid_xml_ncname, is_valid_xml_qname};
    assert!(is_valid_xml_ncname("rating"));
    assert!(is_valid_xml_ncname("_custom-1.2"));
    assert!(is_valid_xml_ncname("bücher"));
    assert!(!is_valid_xml_ncname(""));
    assert!(!is_valid_xml_ncname("1bad"));
    assert!(!is_valid_xml_ncname("foo bar"));
    assert!(!is_valid_xml_ncname("a<b"));
    assert!(!is_valid_xml_ncname("a=b"));
    assert!(!is_valid_xml_ncname("dc:title"));

    assert!(is_valid_xml_qname("id"));
    assert!(is_valid_xml_qname("opf:scheme"));
    assert!(is_valid_xml_qname("xml:lang"));
    assert!(!is_valid_xml_qname(""));
    assert!(!is_valid_xml_qname(":local"));
    assert!(!is_valid_xml_qname("prefix:"));
    assert!(!is_valid_xml_qname("a:b:c"));
    assert!(!is_valid_xml_qname("opf:bad attr"));
}

#[test]
fn is_safe_zip_path_rejects_control_chars_dot_segments_and_trailing_slash() {
    assert!(!is_safe_zip_path("OEBPS/bad\nname.xhtml"));
    assert!(!is_safe_zip_path("OEBPS/bad\rname.xhtml"));
    assert!(!is_safe_zip_path("OEBPS/bad\tname.xhtml"));
    assert!(!is_safe_zip_path("./OEBPS/content.opf"));
    assert!(!is_safe_zip_path("OEBPS/./content.opf"));
    assert!(!is_safe_zip_path("OEBPS/images/"));
}

#[test]
fn new_uuid_v4_sets_rfc_version_and_variant_bits() {
    use nufolio_epub_editor::types::new_uuid_v4;
    for _ in 0..16 {
        let u = new_uuid_v4();
        assert_eq!(u.len(), 36);
        assert_eq!(u.as_bytes()[14], b'4', "version nibble: {u}");
        assert!(
            matches!(u.as_bytes()[19], b'8' | b'9' | b'a' | b'b'),
            "variant nibble: {u}"
        );
    }
    let handle = std::thread::spawn(new_uuid_v4);
    assert_ne!(new_uuid_v4(), handle.join().unwrap());
}

#[test]
fn imp18_load_prefs_from_surfaces_warning_on_unreadable_or_invalid_utf8_file() {
    use nufolio_epub_editor::types::load_prefs_from;
    let dir = tempfile::tempdir().unwrap();

    let missing = dir.path().join("does-not-exist.cfg");
    let (prefs_missing, warn_missing) = load_prefs_from(&missing);
    assert_eq!(prefs_missing, Prefs::default());
    assert!(warn_missing.is_none());

    let invalid_utf8 = dir.path().join("corrupt.cfg");
    std::fs::write(&invalid_utf8, [0xFFu8, 0xFE, 0x00, 0x80]).unwrap();
    let (prefs_bad, warn_bad) = load_prefs_from(&invalid_utf8);
    assert_eq!(prefs_bad, Prefs::default());
    assert!(
        warn_bad
            .as_deref()
            .is_some_and(|w| w.contains("corrupt.cfg")),
        "expected warning with path, got {warn_bad:?}"
    );
}
