use nufolio_epub_editor::types::{
    is_safe_zip_path, parse_prefs, resolve_opf_href, serialize_prefs, AppTheme, Prefs,
};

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
