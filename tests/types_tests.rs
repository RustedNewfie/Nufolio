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
        ..Default::default()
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

#[test]
fn metadata_tags_sigil_labels_hints_and_raw_tooltips() {
    use nufolio_epub_editor::i18n::Language;
    use nufolio_epub_editor::types::{
        language_name, marc_role_name, metadata_attr_label, metadata_attr_value_hint,
        metadata_entry_label, metadata_entry_raw_label, metadata_value_hint, MetaEntry,
    };
    let tr = Language::En.tr();
    let dc = |tag: &str, value: &str| MetaEntry::new_dc(1, tag, value);
    assert_eq!(metadata_entry_label(&dc("dc:title", "T"), tr), "Title");
    assert_eq!(metadata_entry_label(&dc("dc:creator", "A"), tr), "Creator");
    assert_eq!(
        metadata_entry_label(&dc("dc:publisher", "P"), tr),
        "Publisher"
    );
    assert_eq!(metadata_entry_label(&dc("dc:relation", ""), tr), "Relation");
    assert_eq!(metadata_entry_label(&dc("dc:rights", ""), tr), "Rights");
    assert_eq!(metadata_entry_label(&dc("dc:date", ""), tr), "Date");
    assert_eq!(
        metadata_entry_label(&dc("dc:language", "pl"), tr),
        "Language"
    );
    assert_eq!(metadata_entry_label(&dc("dc:subject", ""), tr), "Subject");
    assert_eq!(
        metadata_entry_label(&dc("dc:description", ""), tr),
        "Description"
    );
    assert_eq!(
        metadata_entry_label(&dc("dc:contributor", ""), tr),
        "Contributor"
    );
    assert_eq!(metadata_entry_label(&dc("dc:type", ""), tr), "Type");
    assert_eq!(metadata_entry_label(&dc("dc:format", ""), tr), "Format");
    assert_eq!(metadata_entry_label(&dc("dc:source", ""), tr), "Source");
    assert_eq!(metadata_entry_label(&dc("dc:coverage", ""), tr), "Coverage");
    // Sigil keeps the raw identifier name.
    assert_eq!(
        metadata_entry_label(&dc("dc:identifier", "urn:uuid:x"), tr),
        "dc:identifier"
    );
    assert_eq!(metadata_entry_raw_label(&dc("dc:title", "T")), "dc:title");

    let meta2 = |name: &str| MetaEntry::new_meta_epub2(2, name, "v");
    assert_eq!(metadata_entry_label(&meta2("generator"), tr), "generator");
    assert_eq!(
        metadata_entry_label(&meta2("distributor"), tr),
        "distributor"
    );
    assert_eq!(
        metadata_entry_label(&meta2("calibre:title_sort"), tr),
        "Title for Sorting"
    );
    assert_eq!(
        metadata_entry_raw_label(&meta2("calibre:title_sort")),
        "meta[calibre:title_sort]"
    );
    assert_eq!(metadata_entry_label(&meta2("calibre:series"), tr), "Series");
    assert_eq!(
        metadata_entry_label(&meta2("calibre:series_index"), tr),
        "Series Index"
    );

    let role = MetaEntry::new_meta_epub3(3, "role", "aut", Some("#creator-1"));
    assert_eq!(metadata_entry_label(&role, tr), "Role");
    assert_eq!(metadata_value_hint(&role, "aut"), Some("Author"));
    let file_as = MetaEntry::new_meta_epub3(4, "file-as", "Doe, Jane", Some("#creator-1"));
    assert_eq!(metadata_entry_label(&file_as, tr), "File As");

    assert_eq!(
        metadata_attr_label("opf:file-as", "Doe, Jane", tr),
        "File As"
    );
    assert_eq!(metadata_attr_label("opf:role", "aut", tr), "Role");
    assert_eq!(metadata_attr_label("id", "uid", tr), "Id Attribute");
    assert_eq!(metadata_attr_label("opf:scheme", "ISBN", tr), "Scheme");
    assert_eq!(
        metadata_attr_label("opf:scheme", "calibre", tr),
        "Custom Scheme"
    );
    assert_eq!(metadata_attr_label("refines", "#creator-1", tr), "Refines");

    // Hints annotate the raw code; the stored value is untouched.
    assert_eq!(
        metadata_value_hint(&dc("dc:language", "pl"), "pl"),
        Some("Polish")
    );
    assert_eq!(language_name("pl-PL"), Some("Polish"));
    assert_eq!(language_name("pol"), Some("Polish"));
    assert_eq!(language_name("xx"), None);
    assert_eq!(marc_role_name("aut"), Some("Author"));
    assert_eq!(marc_role_name("edt"), Some("Editor"));
    assert_eq!(marc_role_name("ill"), Some("Illustrator"));
    assert_eq!(marc_role_name("trl"), Some("Translator"));
    assert_eq!(marc_role_name("zzz"), None);
    assert_eq!(metadata_attr_value_hint("opf:role", "aut"), Some("Author"));
    assert_eq!(metadata_attr_value_hint("xml:lang", "pl"), Some("Polish"));

    // Labels are localized, not English everywhere.
    let pl = Language::Pl.tr();
    assert_eq!(
        metadata_entry_label(&dc("dc:title", "T"), pl),
        pl.meta_item_names[25]
    );
    assert_ne!(pl.tab_metadata_tags, tr.tab_metadata_tags);
}

#[test]
fn aud14_save_report_delta_bytes_clamps_without_overflow() {
    let max_pos = SaveReport {
        path: PathBuf::from("a.epub"),
        original_bytes: 0,
        saved_bytes: u64::MAX,
        compression_level: 9,
        entry_count: 1,
    };
    assert_eq!(max_pos.delta_bytes(), i64::MAX);

    let max_neg = SaveReport {
        path: PathBuf::from("b.epub"),
        original_bytes: u64::MAX,
        saved_bytes: 0,
        compression_level: 9,
        entry_count: 1,
    };
    assert_eq!(max_neg.delta_bytes(), i64::MIN);
}

#[test]
fn no16_atomic_prefs_roundtrip_and_failure() {
    use nufolio_epub_editor::{i18n::Language, types::save_prefs_to};
    let dir = tempfile::tempdir().unwrap();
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

#[test]
fn no15_single_resolver_equivalence() {
    use nufolio_epub_editor::types::resolve_archive_href;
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

#[test]
fn no2_14_prefs_unknown_keys_bounded_read_and_symlink() {
    use nufolio_epub_editor::types::load_prefs_from;
    #[cfg(unix)]
    use nufolio_epub_editor::types::save_prefs_to;
    // Unknown keys round-trip; known keys are not shadowed.
    let prefs = parse_prefs("theme=dark\nfuture_option=on\nx-custom=hello world\n");
    assert_eq!(prefs.unknown_keys.len(), 2);
    let text = serialize_prefs(&prefs);
    assert!(text.contains("future_option=on"), "{text}");
    assert!(text.contains("x-custom=hello world"), "{text}");
    assert_eq!(parse_prefs(&text), prefs);

    let dir = tempfile::tempdir().unwrap();
    // Oversized settings file is rejected with a warning, defaults used.
    let big = dir.path().join("settings.cfg");
    std::fs::write(&big, "x".repeat(70 * 1024)).unwrap();
    let (loaded, warning) = load_prefs_from(&big);
    assert_eq!(loaded, Prefs::default());
    assert!(warning.is_some());

    // Symlinked settings: save replaces the target, link survives.
    #[cfg(unix)]
    {
        let target = dir.path().join("real.cfg");
        std::fs::write(&target, "theme=light\n").unwrap();
        let link = dir.path().join("link.cfg");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        save_prefs_to(&link, &Prefs::default()).unwrap();
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert!(std::fs::read_to_string(&target).unwrap().contains("theme="));
    }
}

#[test]
fn parse_opf_version_and_theme_is_dark_cover_boundaries() {
    use nufolio_epub_editor::types::EpubVersion;
    assert_eq!(EpubVersion::parse_opf_version("2"), Some(EpubVersion::V2));
    assert_eq!(EpubVersion::parse_opf_version("2.0"), Some(EpubVersion::V2));
    assert_eq!(
        EpubVersion::parse_opf_version(" 2.0.1 "),
        Some(EpubVersion::V2)
    );
    assert_eq!(EpubVersion::parse_opf_version("3"), Some(EpubVersion::V3));
    assert_eq!(EpubVersion::parse_opf_version("3.0"), Some(EpubVersion::V3));
    assert_eq!(EpubVersion::parse_opf_version("3.2"), Some(EpubVersion::V3));
    assert_eq!(EpubVersion::parse_opf_version("1.0"), None);
    assert_eq!(EpubVersion::parse_opf_version("4.0"), None);
    assert_eq!(EpubVersion::parse_opf_version("3.x"), None);
    assert_eq!(EpubVersion::parse_opf_version(""), None);

    assert!(!AppTheme::Light.is_dark());
    assert!(AppTheme::Dark.is_dark());
}
