#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use nufolio_epub_editor::{
    app::{load_app_icon_data, App},
    types::APP_NAME,
};
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    // Finder delivers opened EPUBs as an Apple Event, not argv (macOS only).
    // Install early for the cold-launch event, and again in App::new:
    // AppKit overwrites the registration during NSApplication launch, which
    // otherwise shows "cannot open files in the EPUB publication format".
    #[cfg(target_os = "macos")]
    nufolio_epub_editor::macos_open::install();
    let initial_epub = std::env::args_os().skip(1).map(PathBuf::from).find(|path| {
        !path.to_string_lossy().starts_with('-')
            && path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
    });

    let icon = load_app_icon_data();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([920.0, 620.0])
            .with_drag_and_drop(true)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            let mut app = App::new(cc);
            if let Some(path) = initial_epub.as_deref() {
                app.open_epub_path(path);
            }
            Ok(Box::new(app))
        }),
    )
}
