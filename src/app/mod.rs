mod console;
mod dialogs;
mod flags;
mod theme;

pub use console::{log_line_color, LogKind, LogLine};
pub use dialogs::{made_with_layout_job, ABOUT_HEART_COLOR};
pub use theme::{eink_visuals, load_app_icon_data, DEFAULT_APP_ICON_BYTES};

#[cfg(target_os = "macos")]
use crate::menu;
use crate::{
    epub::EpubBook,
    i18n,
    types::{format_bytes, load_saved_prefs, MetaEntry, MetaKind, Prefs, APP_NAME},
};
use eframe::egui;
use std::path::{Path, PathBuf};
use theme::{
    draw_icon, eink_card_frame, load_app_icon_texture, primary_icon_button, secondary_icon_button,
    AppIcons,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EditorTab {
    #[default]
    Metadata,
    AllTags,
    OpfXml,
}

pub struct App {
    pub book: Option<EpubBook>,
    pub selected_image_path: Option<String>,
    pub active_tab: EditorTab,
    pub lang: i18n::Language,
    pub prefs: Prefs,
    pub show_about: bool,
    pub show_settings: bool,
    pub pending_remove_image: Option<String>,
    pub log: Vec<LogLine>,
    icons: Option<AppIcons>,
    app_icon_texture: Option<egui::TextureHandle>,
    cover_texture: Option<(String, egui::TextureHandle)>,
    #[cfg(target_os = "macos")]
    native_menu: Option<menu::NativeMenu>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "eink_bitter_regular".into(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                "../../assets/BitterPro-Regular.ttf"
            ))),
        );
        fonts.font_data.insert(
            "eink_bitter_bold".into(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                "../../assets/BitterPro-Bold.ttf"
            ))),
        );
        fonts.font_data.insert(
            "unicode".into(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                "../../assets/DejaVuSans.ttf"
            ))),
        );
        let prop = fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default();
        prop.clear();
        prop.push("eink_bitter_regular".into());
        prop.push("unicode".into());
        let bold = fonts
            .families
            .entry(egui::FontFamily::Name("BitterBold".into()))
            .or_default();
        bold.clear();
        bold.push("eink_bitter_bold".into());
        bold.push("unicode".into());
        let mono = fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default();
        mono.insert(0, "unicode".into());
        cc.egui_ctx.set_fonts(fonts);

        let prefs = load_saved_prefs();
        let lang = prefs.language.unwrap_or_else(i18n::detect_system_language);
        cc.egui_ctx.set_visuals(eink_visuals(prefs.theme));

        let icons = Some(AppIcons::load(&cc.egui_ctx));
        let app_icon_texture = Some(load_app_icon_texture(&cc.egui_ctx));
        #[cfg(target_os = "macos")]
        let native_menu = menu::setup_macos_menu(&cc.egui_ctx, lang.tr());

        Self {
            book: None,
            selected_image_path: None,
            active_tab: EditorTab::Metadata,
            lang,
            prefs,
            show_about: false,
            show_settings: false,
            pending_remove_image: None,
            log: Vec::new(),
            icons,
            app_icon_texture,
            cover_texture: None,
            #[cfg(target_os = "macos")]
            native_menu,
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn refresh_native_menu(&mut self, ctx: &egui::Context) {
        self.native_menu = menu::setup_macos_menu(ctx, self.lang.tr());
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn refresh_native_menu(&mut self, _ctx: &egui::Context) {}

    pub(super) fn push_log(&mut self, kind: LogKind, message: impl Into<String>) {
        self.log.push(LogLine {
            kind,
            message: message.into(),
        });
        if self.log.len() > 80 {
            let drain = self.log.len() - 80;
            self.log.drain(..drain);
        }
    }

    pub fn open_epub_path(&mut self, path: &Path) {
        match EpubBook::open(path) {
            Ok(book) => {
                let images = book.list_images();
                self.selected_image_path = images
                    .iter()
                    .find(|i| i.is_cover)
                    .or_else(|| images.first())
                    .map(|i| i.archive_path.clone());
                self.cover_texture = None;
                let msg = format!(
                    "Opened {} · {} · {} images",
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("book.epub"),
                    book.opf.version.label(),
                    images.len()
                );
                self.book = Some(book);
                self.push_log(LogKind::Info, msg);
            }
            Err(err) => {
                self.push_log(LogKind::Error, format!("Failed to open EPUB: {err}"));
            }
        }
    }

    fn pick_open_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("EPUB eBook", &["epub"])
            .pick_file()
        {
            self.open_epub_path(&path);
        }
    }

    fn save_current(&mut self, save_as: bool) {
        let Some(mut book) = self.book.take() else {
            return;
        };
        let target: Option<PathBuf> = if save_as {
            rfd::FileDialog::new()
                .add_filter("EPUB eBook", &["epub"])
                .set_file_name(
                    book.source_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("book.epub"),
                )
                .save_file()
        } else {
            Some(book.source_path.clone())
        };

        if let Some(path) = target {
            match book.save_to(&path, &self.prefs) {
                Ok(report) => {
                    let msg = format!(
                        "Saved {} · {} → {} ({:+.1}%) · DEFLATE level {}",
                        report
                            .path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("book.epub"),
                        format_bytes(report.original_bytes),
                        format_bytes(report.saved_bytes),
                        -report.savings_pct(),
                        report.compression_level
                    );
                    self.push_log(LogKind::Success, msg);
                }
                Err(err) => {
                    self.push_log(LogKind::Error, format!("Save failed: {err}"));
                }
            }
        }
        self.book = Some(book);
    }

    fn pick_add_image(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "svg"])
            .pick_file()
        else {
            return;
        };
        let write_fb = self.prefs.write_epub2_cover_meta;
        if let Some(book) = self.book.as_mut() {
            match book.add_image_from_path(&path, false, write_fb) {
                Ok(id) => {
                    let msg = format!("Added image manifest item '{id}'.");
                    if let Some(item) = book.opf.manifest.iter().find(|i| i.id == id) {
                        self.selected_image_path =
                            Some(crate::types::resolve_opf_href(&book.opf_path, &item.href));
                        self.cover_texture = None;
                    }
                    self.push_log(LogKind::Success, msg);
                }
                Err(err) => {
                    self.push_log(LogKind::Error, format!("Could not add image: {err}"));
                }
            }
        }
    }

    fn ensure_preview_texture(&mut self, ctx: &egui::Context) {
        let Some(path) = self.selected_image_path.clone() else {
            self.cover_texture = None;
            return;
        };
        if self.cover_texture.as_ref().map(|(k, _)| k.as_str()) == Some(path.as_str()) {
            return;
        }
        let Some(bytes) = self.book.as_ref().and_then(|b| b.entries.get(&path)) else {
            self.cover_texture = None;
            return;
        };
        if let Ok(decoded) = image::load_from_memory(bytes) {
            let rgba = decoded.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let tex = ctx.load_texture(
                format!("preview_{path}"),
                egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
                egui::TextureOptions::LINEAR,
            );
            self.cover_texture = Some((path, tex));
        }
    }

    fn poll_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if let Some(first) = dropped.into_iter().find(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("epub"))
                .unwrap_or(false)
        }) {
            self.open_epub_path(&first);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_dropped_files(&ctx);

        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.native_menu {
            for action in menu.poll_actions() {
                match action {
                    menu::MenuAction::About => self.show_about = true,
                    menu::MenuAction::Settings => self.show_settings = true,
                    menu::MenuAction::Open => self.pick_open_file(),
                    menu::MenuAction::Save => self.save_current(false),
                    menu::MenuAction::SaveAs => self.save_current(true),
                }
            }
        }

        self.ensure_preview_texture(&ctx);

        egui::Panel::top("nufolio_header").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if let Some(tex) = self.app_icon_texture.as_ref() {
                    let sized = egui::load::SizedTexture::new(tex.id(), egui::vec2(26.0, 26.0));
                    ui.add(
                        egui::Image::from_texture(sized).fit_to_exact_size(egui::vec2(26.0, 26.0)),
                    );
                }
                ui.heading(APP_NAME);
                if let Some(book) = &self.book {
                    ui.separator();
                    let name = book
                        .source_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("book.epub");
                    ui.monospace(format!(
                        "{name} · {}{}",
                        book.opf.version.label(),
                        if book.dirty { " · Unsaved" } else { "" }
                    ));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let tr = self.lang.tr();
                    if ui
                        .add(secondary_icon_button(
                            self.icons.as_ref().map(|i| &i.about),
                            tr.btn_about,
                            ui,
                            true,
                        ))
                        .clicked()
                    {
                        self.show_about = true;
                    }
                    if ui
                        .add(secondary_icon_button(
                            self.icons.as_ref().map(|i| &i.settings),
                            tr.btn_settings,
                            ui,
                            true,
                        ))
                        .clicked()
                    {
                        self.show_settings = true;
                    }
                    let has_book = self.book.is_some();
                    if ui
                        .add(secondary_icon_button(
                            self.icons.as_ref().map(|i| &i.folder),
                            "Save As",
                            ui,
                            has_book,
                        ))
                        .clicked()
                    {
                        self.save_current(true);
                    }
                    if ui
                        .add(primary_icon_button(
                            self.icons.as_ref().map(|i| &i.compress),
                            "Save",
                            ui,
                            has_book,
                        ))
                        .clicked()
                    {
                        self.save_current(false);
                    }
                    if ui
                        .add(secondary_icon_button(
                            self.icons.as_ref().map(|i| &i.add_files),
                            "Open EPUB",
                            ui,
                            true,
                        ))
                        .clicked()
                    {
                        self.pick_open_file();
                    }
                });
            });
            ui.add_space(6.0);
        });

        egui::Panel::bottom("nufolio_log").show(ui, |ui| {
            ui.add_space(4.0);
            if let Some(last) = self.log.last() {
                ui.colored_label(log_line_color(last.kind, self.prefs.theme.is_dark()), &last.message);
            } else {
                ui.small("Ready · Open or drop a single .epub file to inspect and edit metadata & cover.");
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if self.book.is_none() {
                ui.centered_and_justified(|ui| {
                    eink_card_frame(ui).show(ui, |ui| {
                        ui.set_max_width(440.0);
                        ui.vertical_centered(|ui| {
                            draw_icon(ui, self.icons.as_ref().map(|i| &i.book), 32.0);
                            ui.add_space(8.0);
                            ui.heading("Drop an EPUB file here");
                            ui.add_space(4.0);
                            ui.label("One file at a time. Saves back to the original file with maximum DEFLATE level 9 compression.");
                            ui.add_space(12.0);
                            if ui
                                .add(primary_icon_button(self.icons.as_ref().map(|i| &i.add_files), "Open EPUB…", ui, true))
                                .clicked()
                            {
                                self.pick_open_file();
                            }
                        });
                    });
                });
                return;
            }

            ui.columns(2, |cols| {
                // Left column: Cover Preview & Image Manager
                eink_card_frame(&cols[0]).show(&mut cols[0], |ui| {
                    ui.horizontal(|ui| {
                        draw_icon(ui, self.icons.as_ref().map(|i| &i.preview), 16.0);
                        ui.heading("Cover Preview & Images");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(secondary_icon_button(self.icons.as_ref().map(|i| &i.add_files), "Add Image", ui, true))
                                .clicked()
                            {
                                self.pick_add_image();
                            }
                        });
                    });
                    ui.separator();
                    if let Some((_, tex)) = &self.cover_texture {
                        let sized = egui::load::SizedTexture::new(tex.id(), egui::vec2(260.0, 340.0));
                        ui.centered_and_justified(|ui| {
                            ui.add(egui::Image::from_texture(sized).max_size(egui::vec2(300.0, 380.0)));
                        });
                    } else {
                        ui.label("No cover image selected.");
                    }
                    ui.add_space(8.0);
                    let images = self.book.as_ref().map(|b| b.list_images()).unwrap_or_default();
                    egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                        for asset in images {
                            let selected = self.selected_image_path.as_deref() == Some(asset.archive_path.as_str());
                            ui.horizontal(|ui| {
                                let label = format!(
                                    "{}{}",
                                    if asset.is_cover { "[Cover] " } else { "" },
                                    asset.archive_path
                                );
                                if ui.selectable_label(selected, label).clicked() {
                                    self.selected_image_path = Some(asset.archive_path.clone());
                                }
                                if !asset.is_cover && !asset.is_orphan && ui.small_button("Set Cover").clicked() {
                                    if let Some(book) = self.book.as_mut() {
                                        let _ = book.set_cover(&asset.id, self.prefs.write_epub2_cover_meta);
                                    }
                                }
                                if ui.small_button("Remove").clicked() {
                                    self.pending_remove_image = Some(asset.archive_path.clone());
                                }
                            });
                        }
                    });
                });

                // Right column: Sigil-style Metadata Editor
                eink_card_frame(&cols[1]).show(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.active_tab, EditorTab::Metadata, "Metadata");
                        ui.selectable_value(&mut self.active_tab, EditorTab::AllTags, "All Tags");
                        ui.selectable_value(&mut self.active_tab, EditorTab::OpfXml, "OPF XML");
                    });
                    ui.separator();

                    match self.active_tab {
                        EditorTab::Metadata => {
                            if let Some(book) = self.book.as_mut() {
                                egui::ScrollArea::vertical().show(ui, |ui| {
                                    for (label, tag) in [
                                        ("Title", "dc:title"),
                                        ("Author", "dc:creator"),
                                        ("Language", "dc:language"),
                                        ("Identifier", "dc:identifier"),
                                        ("Publisher", "dc:publisher"),
                                        ("Date", "dc:date"),
                                        ("Rights", "dc:rights"),
                                        ("Description", "dc:description"),
                                    ] {
                                        let mut val = book.opf.first_dc(tag).unwrap_or("").to_string();
                                        ui.label(label);
                                        let changed = if tag == "dc:description" {
                                            ui.text_edit_multiline(&mut val).changed()
                                        } else {
                                            ui.text_edit_singleline(&mut val).changed()
                                        };
                                        if changed {
                                            book.opf.set_first_dc(tag, &val);
                                            book.dirty = true;
                                        }
                                        ui.add_space(4.0);
                                    }
                                });
                            }
                        }
                        EditorTab::AllTags => {
                            if let Some(book) = self.book.as_mut() {
                                if ui.small_button("+ Add Dublin Core Entry").clicked() {
                                    let uid = book.opf.alloc_uid();
                                    book.add_meta_entry(MetaEntry::new_dc(uid, "dc:subject", ""));
                                }
                                let mut remove_idx: Option<usize> = None;
                                egui::ScrollArea::vertical().show(ui, |ui| {
                                    for (idx, entry) in book.opf.metadata.iter_mut().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.monospace(&entry.name);
                                            let changed = if entry.kind == MetaKind::Meta
                                                && entry.attrs.contains_key("content")
                                            {
                                                let mut c = entry.attrs.get("content").cloned().unwrap_or_default();
                                                let res = ui.text_edit_singleline(&mut c).changed();
                                                if res {
                                                    entry.attrs.insert("content".into(), c);
                                                }
                                                res
                                            } else {
                                                ui.text_edit_singleline(&mut entry.value).changed()
                                            };
                                            if changed {
                                                book.dirty = true;
                                            }
                                            if ui.small_button("×").clicked() {
                                                remove_idx = Some(idx);
                                            }
                                        });
                                    }
                                });
                                if let Some(idx) = remove_idx {
                                    book.opf.metadata.remove(idx);
                                    book.dirty = true;
                                }
                            }
                        }
                        EditorTab::OpfXml => {
                            if let Some(book) = &self.book {
                                let xml = book.serialized_opf_xml().unwrap_or_default();
                                egui::ScrollArea::both().show(ui, |ui| {
                                    ui.monospace(xml);
                                });
                            }
                        }
                    }
                });
            });
        });

        if let Some(path_to_remove) = self.pending_remove_image.clone() {
            egui::Window::new("Remove Image")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.label(format!("Remove '{path_to_remove}' from this EPUB archive?"));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(primary_icon_button(
                                self.icons.as_ref().map(|i| &i.clear),
                                "Remove",
                                ui,
                                true,
                            ))
                            .clicked()
                        {
                            if let Some(book) = self.book.as_mut() {
                                let _ = book.remove_image(&path_to_remove);
                            }
                            if self.selected_image_path.as_deref() == Some(path_to_remove.as_str())
                            {
                                self.selected_image_path = None;
                                self.cover_texture = None;
                            }
                            self.pending_remove_image = None;
                        }
                        if ui.button("Cancel").clicked() {
                            self.pending_remove_image = None;
                        }
                    });
                });
        }

        self.render_about_window(&ctx);
        self.render_settings_window(&ctx);
    }
}
