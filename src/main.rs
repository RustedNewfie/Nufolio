#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(clippy::all, dead_code, unused_imports, unused_variables, unused_mut)]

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
    // Multi-select Open/Open With (Windows/Linux argv, macOS `open --args`):
    // first EPUB in this window, every additional one in its own instance.
    let (paths, is_instance) = nufolio_epub_editor::open_instances::epub_args(
        std::env::args_os().skip(1).map(PathBuf::from),
    );
    let (initial_epub, extra, dropped) =
        nufolio_epub_editor::open_instances::plan_capped(paths, is_instance);
    // NO2-07: extra instances spawn only after the first book opens
    // successfully (App::poll_active_open), never before.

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
            app.set_pending_extra_instances(extra);
            app.set_pending_dropped_instances(dropped);
            if let Some(path) = initial_epub.as_deref() {
                app.open_epub_path(path);
            }
            Ok(Box::new(app))
        }),
    )
}
