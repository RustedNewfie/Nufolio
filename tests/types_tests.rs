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
