use eframe::egui;
use nufolio_epub_editor::app::{
    eink_visuals, made_with_layout_job, ABOUT_HEART_COLOR, DEFAULT_APP_ICON_BYTES,
};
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
}

#[test]
fn bundled_app_icon_is_valid_png() {
    assert!(DEFAULT_APP_ICON_BYTES.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
}
