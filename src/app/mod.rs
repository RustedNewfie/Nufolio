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
    types::{format_bytes, load_saved_prefs, ImageAsset, MetaEntry, MetaKind, Prefs, APP_NAME},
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

#[derive(Clone, Debug)]
enum PendingBookAction {
    OpenPath(PathBuf),
    PickOpen,
    CloseBook,
    CloseWindow,
}

/// Returns human-readable safety warnings shown before deleting an image from an EPUB.
pub fn remove_image_warnings(is_cover: bool, xhtml_refs: usize) -> Vec<String> {
    let mut warnings = Vec::new();
    if is_cover {
        warnings
            .push("This is the active cover image. Cover pointers will be cleared cleanly.".into());
    }
    if xhtml_refs > 0 {
        warnings.push(format!(
            "Warning: {xhtml_refs} XHTML file(s) currently reference this image."
        ));
    }
    warnings
}

pub struct App {
    pub book: Option<EpubBook>,
    pub selected_image_path: Option<String>,
    pub active_tab: EditorTab,
    pub lang: i18n::Language,
    pub prefs: Prefs,
    pub show_about: bool,
    pub show_settings: bool,
    pub(super) settings_snapshot: Option<(Prefs, i18n::Language)>,
    pub pending_remove_image: Option<String>,
    pending_action: Option<PendingBookAction>,
    pub log: Vec<LogLine>,
    icons: Option<AppIcons>,
    app_icon_texture: Option<egui::TextureHandle>,
    cover_texture: Option<(String, egui::TextureHandle)>,
    failed_preview_path: Option<String>,
    cached_images: Vec<ImageAsset>,
    allow_close: bool,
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
            settings_snapshot: None,
            pending_remove_image: None,
            pending_action: None,
            log: Vec::new(),
            icons,
            app_icon_texture,
            cover_texture: None,
            failed_preview_path: None,
            cached_images: Vec::new(),
            allow_close: false,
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

    fn refresh_image_cache(&mut self) {
        self.cached_images = self
            .book
            .as_ref()
            .map(|b| b.list_images())
            .unwrap_or_default();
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
                self.failed_preview_path = None;
                let msg = i18n::fill(
                    self.lang.tr().log_opened,
                    &[
                        (
                            "name",
                            path.file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("book.epub"),
                        ),
                        ("version", book.opf.version.label()),
                        ("count", &images.len().to_string()),
                    ],
                );
                self.book = Some(book);
                self.cached_images = images;
                self.push_log(LogKind::Info, msg);
            }
            Err(err) => {
                self.push_log(
                    LogKind::Error,
                    i18n::fill(self.lang.tr().log_open_failed, &[("err", &err.to_string())]),
                );
            }
        }
    }

    fn request_action(&mut self, action: PendingBookAction, ctx: &egui::Context) {
        if self.book.as_ref().is_some_and(|b| b.dirty) {
            self.pending_action = Some(action);
        } else {
            self.execute_book_action(action, ctx);
        }
    }

    fn execute_book_action(&mut self, action: PendingBookAction, ctx: &egui::Context) {
        match action {
            PendingBookAction::OpenPath(path) => self.open_epub_path(&path),
            PendingBookAction::PickOpen => self.pick_open_file(),
            PendingBookAction::CloseBook => {
                self.book = None;
                self.selected_image_path = None;
                self.cover_texture = None;
                self.failed_preview_path = None;
                self.cached_images.clear();
                self.push_log(LogKind::Info, self.lang.tr().log_closed);
            }
            PendingBookAction::CloseWindow => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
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
                    let msg = i18n::fill(
                        self.lang.tr().log_saved,
                        &[
                            (
                                "name",
                                report
                                    .path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("book.epub"),
                            ),
                            ("from", &format_bytes(report.original_bytes)),
                            ("to", &format_bytes(report.saved_bytes)),
                            ("pct", &format!("{:+.1}", -report.savings_pct())),
                            ("level", &report.compression_level.to_string()),
                        ],
                    );
                    self.push_log(LogKind::Success, msg);
                }
                Err(err) => {
                    self.push_log(
                        LogKind::Error,
                        i18n::fill(self.lang.tr().log_save_failed, &[("err", &err.to_string())]),
                    );
                }
            }
        }
        self.book = Some(book);
    }

    fn pick_add_image(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Images",
                &["png", "jpg", "jpeg", "webp", "gif", "svg", "svgz", "avif"],
            )
            .pick_file()
        else {
            return;
        };
        let write_fb = self.prefs.write_epub2_cover_meta;
        let mut added_ok = false;
        if let Some(book) = self.book.as_mut() {
            match book.add_image_from_path(&path, false, write_fb) {
                Ok(id) => {
                    let msg = i18n::fill(self.lang.tr().log_image_added, &[("id", &id)]);
                    if let Some(item) = book.opf.manifest.iter().find(|i| i.id == id) {
                        self.selected_image_path =
                            Some(crate::types::resolve_opf_href(&book.opf_path, &item.href));
                        self.cover_texture = None;
                        self.failed_preview_path = None;
                    }
                    added_ok = true;
                    self.push_log(LogKind::Success, msg);
                }
                Err(err) => {
                    self.push_log(
                        LogKind::Error,
                        i18n::fill(
                            self.lang.tr().log_image_add_failed,
                            &[("err", &err.to_string())],
                        ),
                    );
                }
            }
        }
        if added_ok {
            self.refresh_image_cache();
        }
    }

    fn ensure_preview_texture(&mut self, ctx: &egui::Context) {
        const MAX_PREVIEW_TEXTURE_DIM: u32 = 2048;

        let Some(path) = self.selected_image_path.clone() else {
            self.cover_texture = None;
            self.failed_preview_path = None;
            return;
        };
        if self.cover_texture.as_ref().map(|(k, _)| k.as_str()) == Some(path.as_str()) {
            return;
        }
        if self.failed_preview_path.as_deref() == Some(path.as_str()) {
            return;
        }
        let decode_result = {
            let Some(bytes) = self.book.as_ref().and_then(|b| b.entries.get(&path)) else {
                self.cover_texture = None;
                self.failed_preview_path = None;
                return;
            };
            image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()
                .map_err(|e| e.to_string())
                .and_then(|mut reader| {
                    reader.limits(crate::cover::preview_image_limits());
                    reader.decode().map_err(|e| e.to_string())
                })
                .map(|decoded| {
                    let preview = if decoded.width() > MAX_PREVIEW_TEXTURE_DIM
                        || decoded.height() > MAX_PREVIEW_TEXTURE_DIM
                    {
                        decoded.thumbnail(MAX_PREVIEW_TEXTURE_DIM, MAX_PREVIEW_TEXTURE_DIM)
                    } else {
                        decoded
                    };
                    preview.to_rgba8()
                })
        };
        match decode_result {
            Ok(rgba) => {
                let size = [rgba.width() as usize, rgba.height() as usize];
                let tex = ctx.load_texture(
                    format!("preview_{path}"),
                    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
                    egui::TextureOptions::LINEAR,
                );
                self.cover_texture = Some((path, tex));
                self.failed_preview_path = None;
            }
            Err(err) => {
                self.cover_texture = None;
                self.failed_preview_path = Some(path.clone());
                self.push_log(
                    LogKind::Warning,
                    format!("Could not decode image preview '{path}': {err}"),
                );
            }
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
            self.request_action(PendingBookAction::OpenPath(first), ctx);
        }
    }

    fn render_header(&mut self, ui: &mut egui::Ui) {
        let tr = self.lang.tr();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if let Some(tex) = self.app_icon_texture.as_ref() {
                let sized = egui::load::SizedTexture::new(tex.id(), egui::vec2(26.0, 26.0));
                ui.add(egui::Image::from_texture(sized).fit_to_exact_size(egui::vec2(26.0, 26.0)));
            }
            ui.heading(APP_NAME);
            if let Some(book) = &self.book {
                ui.separator();
                let name = book
                    .source_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("book.epub");
                // Reserve room for the header buttons so a long file
                // name truncates with an ellipsis instead of sliding
                // underneath them.
                let suffix = format!(
                    " · {}{}",
                    book.opf.version.label(),
                    if book.dirty {
                        format!(" · {}", tr.label_unsaved)
                    } else {
                        String::new()
                    }
                );
                let max_chars = ((ui.available_width() - 580.0) / 7.5).max(8.0) as usize;
                let shown_name: String = if name.chars().count() > max_chars {
                    let keep = max_chars.saturating_sub(1);
                    format!("{}…", name.chars().take(keep).collect::<String>())
                } else {
                    name.to_string()
                };
                ui.monospace(format!("{shown_name}{suffix}"))
                    .on_hover_text(name);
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
                    .add_enabled(
                        has_book,
                        secondary_icon_button(
                            self.icons.as_ref().map(|i| &i.folder),
                            tr.btn_save_as,
                            ui,
                            has_book,
                        ),
                    )
                    .clicked()
                {
                    self.save_current(true);
                }
                if ui
                    .add_enabled(
                        has_book,
                        primary_icon_button(
                            self.icons.as_ref().map(|i| &i.compress),
                            tr.btn_save,
                            ui,
                            has_book,
                        ),
                    )
                    .clicked()
                {
                    self.save_current(false);
                }
                if ui
                    .add(secondary_icon_button(
                        self.icons.as_ref().map(|i| &i.add_files),
                        tr.btn_open_epub,
                        ui,
                        true,
                    ))
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.request_action(PendingBookAction::PickOpen, &ctx);
                }
            });
        });
        ui.add_space(6.0);
    }

    fn render_empty_state(&mut self, ui: &mut egui::Ui) {
        let tr = self.lang.tr();
        ui.centered_and_justified(|ui| {
            eink_card_frame(ui).show(ui, |ui| {
                ui.set_max_width(440.0);
                ui.vertical_centered(|ui| {
                    draw_icon(ui, self.icons.as_ref().map(|i| &i.book), 32.0);
                    ui.add_space(8.0);
                    ui.heading(tr.heading_drop_epub);
                    ui.add_space(4.0);
                    ui.label(tr.drop_hint);
                    ui.add_space(12.0);
                    let open_label = format!("{}…", tr.btn_open_epub);
                    if ui
                        .add(primary_icon_button(
                            self.icons.as_ref().map(|i| &i.add_files),
                            &open_label,
                            ui,
                            true,
                        ))
                        .clicked()
                    {
                        self.pick_open_file();
                    }
                });
            });
        });
    }

    fn render_cover_panel(&mut self, ui: &mut egui::Ui) {
        let tr = self.lang.tr();
        let mut set_cover_req: Option<(String, String)> = None;
        eink_card_frame(ui).show(ui, |ui| {
            ui.horizontal(|ui| {
                draw_icon(ui, self.icons.as_ref().map(|i| &i.preview), 16.0);
                ui.heading(tr.heading_cover_images);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(secondary_icon_button(
                            self.icons.as_ref().map(|i| &i.add_files),
                            tr.btn_add_image,
                            ui,
                            true,
                        ))
                        .clicked()
                    {
                        self.pick_add_image();
                    }
                });
            });
            ui.separator();
            // Fit cover + image list into the panel height so the list
            // buttons are never clipped by the bottom status bar.
            let avail_h = ui.available_height();
            let cover_max_h = (avail_h * 0.58).clamp(160.0, 380.0);
            if let Some((_, tex)) = &self.cover_texture {
                let nat = tex.resolution_vec2();
                let sized = egui::load::SizedTexture::new(tex.id(), nat);
                ui.vertical_centered(|ui| {
                    ui.add(
                        egui::Image::from_texture(sized)
                            .max_size(egui::vec2(300.0, cover_max_h))
                            .maintain_aspect_ratio(true),
                    );
                });
            } else {
                ui.label(tr.label_no_image);
            }
            ui.add_space(8.0);
            let mut select_req: Option<String> = None;
            let mut remove_req: Option<String> = None;
            egui::ScrollArea::vertical()
                .max_height((ui.available_height() - 4.0).max(60.0))
                .show(ui, |ui| {
                    for asset in &self.cached_images {
                        let selected = self.selected_image_path.as_deref()
                            == Some(asset.archive_path.as_str());
                        ui.horizontal(|ui| {
                            let label = format!(
                                "{}{}{}",
                                if asset.is_cover {
                                    tr.label_cover_badge
                                } else {
                                    ""
                                },
                                if asset.is_orphan {
                                    tr.label_orphan_badge
                                } else {
                                    ""
                                },
                                asset.archive_path
                            );
                            if ui.selectable_label(selected, label).clicked() {
                                select_req = Some(asset.archive_path.clone());
                            }
                            if !asset.is_cover && ui.small_button(tr.btn_set_cover).clicked() {
                                set_cover_req =
                                    Some((asset.id.clone(), asset.archive_path.clone()));
                            }
                            if ui.small_button(tr.btn_remove).clicked() {
                                remove_req = Some(asset.archive_path.clone());
                            }
                        });
                        let dims = asset
                            .dimensions
                            .map(|(w, h)| format!("{w}\u{d7}{h}"))
                            .unwrap_or_else(|| "-".to_string());
                        ui.small(format!(
                            "{} \u{b7} {} \u{b7} {}",
                            asset.media_type,
                            dims,
                            format_bytes(asset.size_bytes as u64)
                        ));
                    }
                });
            if let Some(path) = select_req {
                self.selected_image_path = Some(path);
            }
            if let Some(path) = remove_req {
                self.pending_remove_image = Some(path);
            }
        });

        if let Some((id, archive_path)) = set_cover_req {
            let write_fb = self.prefs.write_epub2_cover_meta;
            let result = self.book.as_mut().map(|book| {
                if id == "(orphan)" {
                    book.promote_orphan_image(&archive_path, true, write_fb)
                        .map(|_| ())
                } else {
                    book.set_cover(&id, write_fb)
                }
            });
            match result {
                Some(Ok(())) => {
                    self.selected_image_path = Some(archive_path.clone());
                    self.refresh_image_cache();
                    self.push_log(
                        LogKind::Success,
                        i18n::fill(self.lang.tr().log_cover_set, &[("path", &archive_path)]),
                    );
                }
                Some(Err(err)) => {
                    self.push_log(
                        LogKind::Error,
                        i18n::fill(
                            self.lang.tr().log_cover_set_failed,
                            &[("err", &err.to_string())],
                        ),
                    );
                }
                None => {}
            }
        }
    }

    fn render_metadata_panel(&mut self, ui: &mut egui::Ui) {
        let tr = self.lang.tr();
        let mut close_book_clicked = false;
        eink_card_frame(ui).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.active_tab, EditorTab::Metadata, tr.tab_metadata);
                ui.selectable_value(&mut self.active_tab, EditorTab::AllTags, tr.tab_all_tags);
                ui.selectable_value(&mut self.active_tab, EditorTab::OpfXml, tr.tab_opf_xml);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr.btn_close_book).clicked() {
                        close_book_clicked = true;
                    }
                });
            });
            ui.separator();

            match self.active_tab {
                EditorTab::Metadata => {
                    if let Some(book) = self.book.as_mut() {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for (label, tag) in [
                                (tr.field_title, "dc:title"),
                                (tr.field_author, "dc:creator"),
                                (tr.field_language, "dc:language"),
                                (tr.field_identifier, "dc:identifier"),
                                (tr.field_publisher, "dc:publisher"),
                                (tr.field_date, "dc:date"),
                                (tr.field_rights, "dc:rights"),
                                (tr.field_description, "dc:description"),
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
                        if ui.small_button(tr.btn_add_dc_entry).clicked() {
                            let uid = book.opf.alloc_uid();
                            book.add_meta_entry(MetaEntry::new_dc(uid, "dc:subject", ""));
                        }
                        let mut remove_idx: Option<usize> = None;
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for (idx, entry) in book.opf.metadata.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    // Show which meta this is (name/property
                                    // attribute), not just the bare tag.
                                    let label = match entry
                                        .attrs
                                        .get("name")
                                        .or_else(|| entry.attrs.get("property"))
                                    {
                                        Some(attr) => format!("{}[{attr}]", entry.name),
                                        None => entry.name.clone(),
                                    };
                                    ui.add_sized(
                                        [170.0, 20.0],
                                        egui::Label::new(egui::RichText::new(label).monospace())
                                            .truncate(),
                                    );
                                    let edit_w = (ui.available_width() - 40.0).max(120.0);
                                    let changed = if entry.kind == MetaKind::Meta
                                        && entry.attrs.contains_key("content")
                                    {
                                        let mut c =
                                            entry.attrs.get("content").cloned().unwrap_or_default();
                                        let res = ui
                                            .add_sized(
                                                [edit_w, 20.0],
                                                egui::TextEdit::singleline(&mut c),
                                            )
                                            .changed();
                                        if res {
                                            entry.attrs.insert("content".into(), c);
                                        }
                                        res
                                    } else {
                                        ui.add_sized(
                                            [edit_w, 20.0],
                                            egui::TextEdit::singleline(&mut entry.value),
                                        )
                                        .changed()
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
        if close_book_clicked {
            let ctx = ui.ctx().clone();
            self.request_action(PendingBookAction::CloseBook, &ctx);
        }
    }

    fn render_remove_image_dialog(&mut self, ctx: &egui::Context) {
        let Some(path_to_remove) = self.pending_remove_image.clone() else {
            return;
        };
        let tr = self.lang.tr();
        let is_dark = self.prefs.theme.is_dark();
        let warnings = self
            .cached_images
            .iter()
            .find(|a| a.archive_path == path_to_remove)
            .map(|a| remove_image_warnings(a.is_cover, a.xhtml_refs))
            .unwrap_or_default();
        let mut removed_result: Option<anyhow::Result<Vec<String>>> = None;
        egui::Window::new(tr.remove_image_title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(400.0);
                ui.label(i18n::fill(
                    tr.remove_image_prompt,
                    &[("path", &path_to_remove)],
                ));
                for warning in &warnings {
                    ui.add_space(4.0);
                    let color = if warning.starts_with("Warning:") {
                        log_line_color(LogKind::Error, is_dark)
                    } else {
                        log_line_color(LogKind::Warning, is_dark)
                    };
                    ui.colored_label(color, warning);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(primary_icon_button(
                            self.icons.as_ref().map(|i| &i.clear),
                            tr.btn_remove,
                            ui,
                            true,
                        ))
                        .clicked()
                    {
                        removed_result = self
                            .book
                            .as_mut()
                            .map(|book| book.remove_image(&path_to_remove));
                        if matches!(removed_result, Some(Ok(_)))
                            && self.selected_image_path.as_deref() == Some(path_to_remove.as_str())
                        {
                            self.selected_image_path = None;
                            self.cover_texture = None;
                            self.failed_preview_path = None;
                        }
                        self.pending_remove_image = None;
                    }
                    if ui.button(tr.btn_cancel).clicked() {
                        self.pending_remove_image = None;
                    }
                });
            });

        match removed_result {
            Some(Ok(dangling)) => {
                for warning in dangling {
                    self.push_log(LogKind::Warning, warning);
                }
                self.refresh_image_cache();
                self.push_log(
                    LogKind::Warning,
                    i18n::fill(
                        self.lang.tr().log_image_removed,
                        &[("path", &path_to_remove)],
                    ),
                );
            }
            Some(Err(err)) => {
                self.push_log(
                    LogKind::Error,
                    i18n::fill(
                        self.lang.tr().log_image_remove_failed,
                        &[("err", &err.to_string())],
                    ),
                );
            }
            None => {}
        }
    }

    fn render_unsaved_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending_action.clone() else {
            return;
        };
        let tr = self.lang.tr();
        let mut save_and_continue = false;
        let mut discard_and_continue = false;
        let mut cancel = false;

        egui::Window::new(tr.unsaved_title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(tr.unsaved_prompt);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(primary_icon_button(
                            self.icons.as_ref().map(|i| &i.compress),
                            tr.btn_save,
                            ui,
                            true,
                        ))
                        .clicked()
                    {
                        save_and_continue = true;
                    }
                    if ui.button(tr.btn_discard).clicked() {
                        discard_and_continue = true;
                    }
                    if ui.button(tr.btn_cancel).clicked() {
                        cancel = true;
                    }
                });
            });

        if cancel {
            self.pending_action = None;
        } else if discard_and_continue {
            self.pending_action = None;
            self.execute_book_action(action, ctx);
        } else if save_and_continue {
            self.save_current(false);
            if !self.book.as_ref().is_some_and(|b| b.dirty) {
                self.pending_action = None;
                self.execute_book_action(action, ctx);
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let tr = self.lang.tr();
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.book.as_ref().is_some_and(|b| b.dirty)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending_action = Some(PendingBookAction::CloseWindow);
        }
        self.poll_dropped_files(&ctx);

        #[cfg(target_os = "macos")]
        {
            let actions = self
                .native_menu
                .as_ref()
                .map(|m| m.poll_actions())
                .unwrap_or_default();
            for action in actions {
                match action {
                    menu::MenuAction::About => self.show_about = true,
                    menu::MenuAction::Settings => self.show_settings = true,
                    menu::MenuAction::Open => {
                        self.request_action(PendingBookAction::PickOpen, &ctx);
                    }
                    menu::MenuAction::Save => self.save_current(false),
                    menu::MenuAction::SaveAs => self.save_current(true),
                }
            }
        }

        self.ensure_preview_texture(&ctx);

        egui::Panel::top("nufolio_header").show(ui, |ui| self.render_header(ui));

        egui::Panel::bottom("nufolio_log").show(ui, |ui| {
            ui.add_space(4.0);
            if let Some(last) = self.log.last() {
                ui.colored_label(
                    log_line_color(last.kind, self.prefs.theme.is_dark()),
                    &last.message,
                );
            } else {
                ui.small(tr.status_ready);
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if self.book.is_none() {
                self.render_empty_state(ui);
                return;
            }
            ui.columns(2, |cols| {
                self.render_cover_panel(&mut cols[0]);
                self.render_metadata_panel(&mut cols[1]);
            });
        });

        self.render_unsaved_dialog(&ctx);
        self.render_remove_image_dialog(&ctx);
        self.render_about_window(&ctx);
        self.render_settings_window(&ctx);
    }
}
