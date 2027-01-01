use eframe::egui;
use nufolio_epub_editor::app::{
    eink_visuals, log_line_color, made_with_layout_job, made_with_layout_job_themed,
    remove_image_warnings, shortcut_action, LogKind, ShortcutAction, ABOUT_HEART_COLOR,
    DEFAULT_APP_ICON_BYTES,
};
use nufolio_epub_editor::i18n::Language;
use nufolio_epub_editor::types::AppTheme;

#[test]
fn eink_themes_use_pure_monochrome_canvas_and_zero_rounding() {
    let light = eink_visuals(AppTheme::Light);
    assert!(!light.dark_mode);
    assert_eq!(light.panel_fill, egui::Color32::WHITE);
    assert_eq!(light.window_corner_radius, egui::CornerRadius::ZERO);

    let dark = eink_visuals(AppTheme::Dark);
    assert!(dark.dark_mode);
    assert_eq!(dark.panel_fill, egui::Color32::BLACK);
    assert_eq!(dark.window_corner_radius, egui::CornerRadius::ZERO);
}

#[test]
fn about_heart_color_matches_nuflow_crimson() {
    let job = made_with_layout_job(
        "Made with ♥ by RustedNewfie",
        egui::FontId::proportional(13.0),
        egui::Color32::BLACK,
    );
    assert!(job
        .sections
        .iter()
        .any(|s| s.format.color == ABOUT_HEART_COLOR));

    let emoji_job = made_with_layout_job(
        "Made with \u{2764}\u{FE0F} by RustedNewfie",
        egui::FontId::proportional(13.0),
        egui::Color32::WHITE,
    );
    assert!(emoji_job
        .sections
        .iter()
        .any(|s| s.format.color == ABOUT_HEART_COLOR));

    let plain_job = made_with_layout_job(
        "Made by RustedNewfie",
        egui::FontId::proportional(13.0),
        egui::Color32::BLACK,
    );
    assert_eq!(plain_job.sections.len(), 1);
    assert_eq!(plain_job.sections[0].format.color, egui::Color32::BLACK);
}

#[test]
fn log_colors_adapt_to_light_and_dark_themes() {
    assert_eq!(log_line_color(LogKind::Info, false), egui::Color32::BLACK);
    assert_eq!(log_line_color(LogKind::Info, true), egui::Color32::WHITE);
    assert_ne!(
        log_line_color(LogKind::Error, false),
        log_line_color(LogKind::Error, true)
    );
    assert_ne!(
        log_line_color(LogKind::Warning, false),
        log_line_color(LogKind::Warning, true)
    );
    assert_ne!(
        log_line_color(LogKind::Success, false),
        log_line_color(LogKind::Success, true)
    );
}

#[test]
fn bundled_app_icon_is_valid_png() {
    assert!(DEFAULT_APP_ICON_BYTES.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
}

#[test]
fn remove_image_warnings_reports_active_cover_and_xhtml_refs() {
    assert!(remove_image_warnings(Language::En.tr(), false, 0).is_empty());

    let cover_only = remove_image_warnings(Language::En.tr(), true, 0);
    assert_eq!(cover_only.len(), 1);
    assert!(cover_only[0].contains("active cover"));

    let refs_only = remove_image_warnings(Language::En.tr(), false, 3);
    assert_eq!(refs_only.len(), 1);
    assert!(refs_only[0].contains("3 document"));

    let both = remove_image_warnings(Language::En.tr(), true, 2);
    assert_eq!(both.len(), 2);
    assert!(both[0].contains("active cover"));
    assert!(both[1].contains("2 document"));
    // Localized (NO-08): Polish rendering differs and is non-empty.
    let pl = remove_image_warnings(Language::Pl.tr(), true, 2);
    assert!(pl[0].contains("okładka"));
}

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

#[test]
fn made_with_layout_job_themed_adapts_heart_color_for_dark_mode() {
    let light = made_with_layout_job_themed(
        "Made with \u{2764} by RustedNewfie",
        egui::FontId::proportional(13.0),
        egui::Color32::BLACK,
        false,
    );
    assert!(light
        .sections
        .iter()
        .any(|s| s.format.color == ABOUT_HEART_COLOR));

    let dark = made_with_layout_job_themed(
        "Made with \u{2764} by RustedNewfie",
        egui::FontId::proportional(13.0),
        egui::Color32::WHITE,
        true,
    );
    let expected_dark_heart = log_line_color(LogKind::Error, true);
    assert!(dark
        .sections
        .iter()
        .any(|s| s.format.color == expected_dark_heart));
}
