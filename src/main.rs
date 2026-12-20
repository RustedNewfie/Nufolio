#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use nufolio_epub_editor::app::{load_app_icon_data, App};

fn main() -> eframe::Result<()> {
    let icon = load_app_icon_data();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Nufolio - EPUB Metadata & Cover Editor")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([920.0, 620.0])
            .with_drag_and_drop(true)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "Nufolio - EPUB Metadata & Cover Editor",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
