mod console;
mod dialogs;
mod flags;
mod theme;

pub use console::{log_line_color, LogKind, LogLine};
pub use dialogs::{made_with_layout_job, made_with_layout_job_themed, ABOUT_HEART_COLOR};
pub use theme::{eink_visuals, load_app_icon_data, DEFAULT_APP_ICON_BYTES};

#[cfg(target_os = "macos")]
use crate::menu;
use crate::{
    epub::EpubBook,
    error::{EpubError, Result as EpubResult},
    i18n,
    metadata::has_invalid_xml10_char,
    types::{
        format_bytes, load_saved_prefs_with_warning, ImageAsset, MetaEntry, MetaKind, Prefs,
        SaveReport, ValidationIssue, APP_NAME, APP_SHORT_NAME,
    },
};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TopModal {
    AddMetadata,
    AddProperty,
    Settings,
    About,
    RemoveImage,
    Unsaved,
    Validation,
    Saving,
}

struct SaveProgress {
    done: AtomicUsize,
    total: AtomicUsize,
    cancel: AtomicBool,
}

struct ActiveSave {
    progress: Arc<SaveProgress>,
    rx: Receiver<EpubResult<(EpubBook, SaveReport)>>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum ActiveTextField {
    MetadataDc { tag: &'static str, index: usize },
    AllTagsValue { uid: u64 },
    AllTagsAttr { uid: u64, attr: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AllTagsRow {
    uid: u64,
    label: String,
    value: String,
    is_content: bool,
    attrs: Vec<(String, String)>,
}

fn build_all_tags_rows(book: &EpubBook) -> Vec<AllTagsRow> {
    book.opf()
        .metadata
        .iter()
        .map(|entry| {
            let label = match entry
                .attrs
                .get("name")
                .or_else(|| entry.attrs.get("property"))
            {
                Some(attr) => format!("{}[{attr}]", entry.name),
                None => entry.name.clone(),
            };
            let is_content = entry.kind == MetaKind::Meta && entry.attrs.contains_key("content");
            let value = if is_content {
                entry.attrs.get("content").cloned().unwrap_or_default()
            } else {
                entry.value.clone()
            };
            let attrs: Vec<(String, String)> = entry
                .attrs
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "name" | "content" | "property"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            AllTagsRow {
                uid: entry.uid,
                label,
                value,
                is_content,
                attrs,
            }
        })
        .collect()
}

struct PendingPreviewDecode {
    path: String,
    generation: u64,
    cancel: Arc<AtomicBool>,
}

struct PreviewDecodeJob {
    generation: u64,
    path: String,
    bytes: Vec<u8>,
    ctx: egui::Context,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct PreviewWorkerShared {
    next_job: Option<PreviewDecodeJob>,
    shutdown: bool,
}

type PreviewDecodeResult = (u64, String, Result<egui::ColorImage, String>);

struct PreviewDecodeWorker {
    shared: Arc<(Mutex<PreviewWorkerShared>, Condvar)>,
    result_tx: Sender<PreviewDecodeResult>,
    result_rx: Receiver<PreviewDecodeResult>,
    next_generation: u64,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl PreviewDecodeWorker {
    fn new() -> Self {
        let (result_tx, result_rx) = mpsc::channel();
        Self {
            shared: Arc::new((Mutex::new(PreviewWorkerShared::default()), Condvar::new())),
            result_tx,
            result_rx,
            next_generation: 0,
            thread: None,
        }
    }

    fn ensure_started(&mut self) {
        if self.thread.is_some() {
            return;
        }
        let shared = Arc::clone(&self.shared);
        let tx = self.result_tx.clone();
        self.thread = Some(std::thread::spawn(move || loop {
            let job = {
                let (lock, cvar) = &*shared;
                let mut state = match lock.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                while !state.shutdown && state.next_job.is_none() {
                    state = match cvar.wait(state) {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                }
                if state.shutdown {
                    return;
                }
                state.next_job.take()
            };
            let Some(job) = job else {
                continue;
            };
            if job.cancel.load(Ordering::Relaxed) {
                continue;
            }
            let decode_result = decode_preview_color_image(&job.bytes, &job.cancel);
            if !job.cancel.load(Ordering::Relaxed) {
                let _ = tx.send((job.generation, job.path, decode_result));
                job.ctx.request_repaint();
            }
        }));
    }

    fn submit(&mut self, path: String, bytes: Vec<u8>, ctx: egui::Context) -> PendingPreviewDecode {
        self.ensure_started();
        self.next_generation = self.next_generation.wrapping_add(1).max(1);
        let generation = self.next_generation;
        let cancel = Arc::new(AtomicBool::new(false));
        let job = PreviewDecodeJob {
            generation,
            path: path.clone(),
            bytes,
            ctx,
            cancel: Arc::clone(&cancel),
        };
        let (lock, cvar) = &*self.shared;
        let mut state = match lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(prev) = state.next_job.replace(job) {
            prev.cancel.store(true, Ordering::Relaxed);
        }
        cvar.notify_one();
        PendingPreviewDecode {
            path,
            generation,
            cancel,
        }
    }
}

impl Drop for PreviewDecodeWorker {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shared;
        let mut state = match lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.shutdown = true;
        if let Some(pending) = state.next_job.take() {
            pending.cancel.store(true, Ordering::Relaxed);
        }
        cvar.notify_all();
    }
}

fn decode_preview_color_image(
    bytes: &[u8],
    cancel: &AtomicBool,
) -> Result<egui::ColorImage, String> {
    const MAX_PREVIEW_TEXTURE_DIM: u32 = 2048;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".to_string());
    }
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".to_string());
    }
    let mut reader = reader;
    reader.limits(crate::cover::preview_image_limits());
    let decoded = reader.decode().map_err(|e| e.to_string())?;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".to_string());
    }
    let preview =
        if decoded.width() > MAX_PREVIEW_TEXTURE_DIM || decoded.height() > MAX_PREVIEW_TEXTURE_DIM {
            decoded.thumbnail(MAX_PREVIEW_TEXTURE_DIM, MAX_PREVIEW_TEXTURE_DIM)
        } else {
            decoded
        };
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".to_string());
    }
    let rgba = preview.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        size,
        rgba.as_raw(),
    ))
}

/// Returns localized safety warnings shown before deleting an image (NO-08).
pub fn remove_image_warnings(
    tr: &i18n::Translations,
    is_cover: bool,
    xhtml_refs: usize,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if is_cover {
        warnings.push(tr.warn_cover_remove.to_string());
    }
    if xhtml_refs > 0 {
        warnings.push(i18n::fill(
            tr.warn_xhtml_refs,
            &[("count", &xhtml_refs.to_string())],
        ));
    }
    warnings
}

/// Returns localized safety warnings paired with their severity so the dialog
/// never has to re-format strings to decide color (RV-19). Also checks OPF
/// guide references to match `EpubBook::remove_image`.
pub(super) fn remove_image_warning_items(
    book: Option<&EpubBook>,
    tr: &i18n::Translations,
    archive_path: &str,
    is_cover: bool,
    xhtml_refs: usize,
) -> Vec<(LogKind, String)> {
    let mut warnings = Vec::new();
    if is_cover {
        warnings.push((LogKind::Warning, tr.warn_cover_remove.to_string()));
    }
    if book.is_some_and(|b| b.has_guide_reference(archive_path)) {
        warnings.push((
            LogKind::Warning,
            i18n::fill(tr.warn_guide_ref, &[("image", archive_path)]),
        ));
    }
    if xhtml_refs > 0 {
        warnings.push((
            LogKind::Error,
            i18n::fill(tr.warn_xhtml_refs, &[("count", &xhtml_refs.to_string())]),
        ));
    }
    warnings
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShortcutAction {
    Open,
    Save,
    SaveAs,
    Undo,
}

/// Maps a key chord to an action (NO-09): Cmd/Ctrl+O open, Cmd/Ctrl+S save,
/// Cmd/Ctrl+Shift+S save-as, Cmd/Ctrl+Z undo.
pub fn shortcut_action(command: bool, shift: bool, key: egui::Key) -> Option<ShortcutAction> {
    if !command {
        return None;
    }
    match (key, shift) {
        (egui::Key::O, false) => Some(ShortcutAction::Open),
        (egui::Key::S, false) => Some(ShortcutAction::Save),
        (egui::Key::S, true) => Some(ShortcutAction::SaveAs),
        (egui::Key::Z, false) => Some(ShortcutAction::Undo),
        _ => None,
    }
}

/// Cached remove-image warnings keyed by (revision, path, language).
type CachedRemoveWarnings = Option<(u64, String, i18n::Language, Vec<(LogKind, String)>)>;

pub struct App {
    pub(crate) book: Option<EpubBook>,
    pub(crate) selected_image_path: Option<String>,
    pub(crate) active_tab: EditorTab,
    pub(crate) lang: i18n::Language,
    pub(crate) prefs: Prefs,
    pub(crate) show_about: bool,
    pub(crate) show_settings: bool,
    pub(crate) show_add_metadata: bool,
    pub(crate) add_meta_selected: usize,
    pub(crate) add_meta_checked: [bool; crate::types::META_PICKER_ITEMS],
    pub(crate) add_meta_custom: String,
    pub(super) scroll_meta_to_selected: bool,
    pub(crate) show_add_property: bool,
    pub(crate) add_prop_selected: usize,
    pub(crate) add_prop_checked: [bool; crate::types::PROP_PICKER_ITEMS],
    pub(crate) add_prop_custom: String,
    pub(super) scroll_prop_to_selected: bool,
    pub(crate) selected_entry_uid: Option<u64>,
    pub(super) settings_snapshot: Option<(Prefs, i18n::Language)>,
    pub(crate) pending_remove_image: Option<String>,
    pending_action: Option<PendingBookAction>,
    close_requested_while_saving: bool,
    pub(crate) log: Vec<LogLine>,
    icons: Option<AppIcons>,
    app_icon_texture: Option<egui::TextureHandle>,
    cover_texture: Option<(String, egui::TextureHandle)>,
    failed_preview_path: Option<String>,
    cached_images: Vec<ImageAsset>,
    cached_validation: Option<(u64, Vec<ValidationIssue>, Vec<String>)>,
    cached_opf_xml: Option<(u64, Result<String, String>)>,
    cached_all_tags: Option<(u64, Vec<AllTagsRow>)>,
    cached_remove_warnings: CachedRemoveWarnings,
    pending_preview_decode: Option<PendingPreviewDecode>,
    preview_worker: PreviewDecodeWorker,
    header_buttons_w: f32,
    active_save: Option<ActiveSave>,
    allow_close: bool,
    #[cfg(target_os = "macos")]
    native_menu: Option<menu::NativeMenu>,
    pub(crate) log_expanded: bool,
    pub(crate) pending_validation_save: Option<bool>,
    opf_xml_copied_at: Option<std::time::Instant>,
    active_edit_field: Option<ActiveTextField>,
    text_edit_has_focus: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        #[cfg(target_os = "macos")]
        {
            crate::macos_open::install();
            crate::macos_open::set_repaint_ctx(cc.egui_ctx.clone());
        }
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

        let (prefs, prefs_warning) = load_saved_prefs_with_warning();
        let lang = prefs.language.unwrap_or_else(i18n::detect_system_language);
        cc.egui_ctx.set_visuals(eink_visuals(prefs.theme));

        let icons = Some(AppIcons::load(&cc.egui_ctx));
        let app_icon_texture = Some(load_app_icon_texture(&cc.egui_ctx));
        #[cfg(target_os = "macos")]
        let native_menu = menu::setup_macos_menu(&cc.egui_ctx, lang.tr());
        let mut log = Vec::new();
        if let Some(warn) = prefs_warning {
            log.push(LogLine {
                kind: LogKind::Warning,
                message: warn,
            });
        }

        Self {
            book: None,
            selected_image_path: None,
            active_tab: EditorTab::Metadata,
            lang,
            prefs,
            show_about: false,
            show_settings: false,
            show_add_metadata: false,
            add_meta_selected: 0,
            add_meta_checked: [false; crate::types::META_PICKER_ITEMS],
            add_meta_custom: String::new(),
            scroll_meta_to_selected: false,
            show_add_property: false,
            add_prop_selected: 0,
            add_prop_checked: [false; crate::types::PROP_PICKER_ITEMS],
            add_prop_custom: String::new(),
            scroll_prop_to_selected: false,
            selected_entry_uid: None,
            settings_snapshot: None,
            pending_remove_image: None,
            pending_action: None,
            close_requested_while_saving: false,
            log,
            icons,
            app_icon_texture,
            cover_texture: None,
            failed_preview_path: None,
            cached_images: Vec::new(),
            cached_validation: None,
            cached_opf_xml: None,
            cached_all_tags: None,
            cached_remove_warnings: None,
            pending_preview_decode: None,
            preview_worker: PreviewDecodeWorker::new(),
            header_buttons_w: 580.0,
            active_save: None,
            allow_close: false,
            log_expanded: false,
            pending_validation_save: None,
            opf_xml_copied_at: None,
            active_edit_field: None,
            text_edit_has_focus: false,
            #[cfg(target_os = "macos")]
            native_menu,
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn refresh_native_menu(&mut self, ctx: &egui::Context) {
        if let Some(m) = &self.native_menu {
            m.update_labels(self.lang.tr());
        } else {
            self.native_menu = menu::setup_macos_menu(ctx, self.lang.tr());
        }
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

    fn clear_pending_preview_decode(&mut self) {
        if let Some(pending) = self.pending_preview_decode.take() {
            pending.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn top_modal(&self) -> Option<TopModal> {
        if self.show_add_metadata {
            Some(TopModal::AddMetadata)
        } else if self.show_add_property {
            Some(TopModal::AddProperty)
        } else if self.show_settings {
            Some(TopModal::Settings)
        } else if self.show_about {
            Some(TopModal::About)
        } else if self.pending_remove_image.is_some() {
            Some(TopModal::RemoveImage)
        } else if self.pending_action.is_some()
            && self.active_save.is_none()
            && self.pending_validation_save.is_none()
        {
            Some(TopModal::Unsaved)
        } else if self.pending_validation_save.is_some() {
            Some(TopModal::Validation)
        } else if self.active_save.is_some() {
            Some(TopModal::Saving)
        } else {
            None
        }
    }

    fn any_modal_open(&self) -> bool {
        self.show_about
            || self.show_settings
            || self.show_add_metadata
            || self.show_add_property
            || self.pending_remove_image.is_some()
            || self.pending_validation_save.is_some()
            || (self.pending_action.is_some() && self.active_save.is_none())
    }

    fn reset_transient_book_state(&mut self) {
        self.selected_entry_uid = None;
        self.show_add_metadata = false;
        self.show_add_property = false;
        self.scroll_meta_to_selected = false;
        self.scroll_prop_to_selected = false;
        self.pending_remove_image = None;
        self.pending_validation_save = None;
        self.close_requested_while_saving = false;
        self.active_edit_field = None;
        self.cached_all_tags = None;
        self.cached_remove_warnings = None;
        self.clear_pending_preview_decode();
        self.active_tab = EditorTab::Metadata;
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
                self.reset_transient_book_state();
                let msg = i18n::fill(
                    self.lang.tr().log_opened,
                    &[
                        (
                            "name",
                            path.file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("book.epub"),
                        ),
                        ("version", book.opf().version.label()),
                        ("count", &images.len().to_string()),
                    ],
                );
                self.book = Some(book);
                self.cached_images = images;
                self.cached_validation = None;
                self.cached_opf_xml = None;
                self.cached_all_tags = None;
                self.push_log(LogKind::Info, msg);
            }
            Err(err) => {
                self.push_log(
                    LogKind::Error,
                    i18n::fill(
                        self.lang.tr().log_open_failed,
                        &[("err", &err.localize(self.lang.tr()))],
                    ),
                );
            }
        }
    }

    fn request_action(&mut self, action: PendingBookAction, ctx: &egui::Context) {
        if self.book.as_ref().is_some_and(|b| b.is_dirty()) {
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
                self.cached_validation = None;
                self.cached_opf_xml = None;
                self.cached_all_tags = None;
                self.reset_transient_book_state();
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

    fn save_current(&mut self, save_as: bool, ctx: &egui::Context) {
        if self.active_save.is_some() {
            return;
        }
        // NO-05 pre-save gate: validation problems require explicit
        // confirmation (Save anyway) instead of silently writing.
        if let Some(book) = &self.book {
            if !book.validate().is_empty() {
                self.pending_validation_save = Some(save_as);
                return;
            }
        }
        self.save_current_forced(save_as, ctx);
    }

    fn save_current_forced(&mut self, save_as: bool, ctx: &egui::Context) {
        if self.active_save.is_some() {
            return;
        }
        let Some(book) = self.book.as_ref() else {
            return;
        };
        let target: Option<PathBuf> = if save_as {
            rfd::FileDialog::new()
                .add_filter("EPUB eBook", &["epub"])
                .set_file_name(
                    book.source_path()
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("book.epub"),
                )
                .save_file()
        } else {
            Some(book.source_path().to_path_buf())
        };

        let Some(path) = target else {
            return;
        };
        // RV-14: clone is O(1) via Arc backing snapshot + Arc<[u8]> memory
        // entries, so streaming DEFLATE-9 compression runs off the UI thread.
        let mut book_clone = book.clone();
        let prefs = self.prefs.clone();
        let total_entries = book_clone.entry_index().len();
        let progress = Arc::new(SaveProgress {
            done: AtomicUsize::new(0),
            total: AtomicUsize::new(total_entries),
            cancel: AtomicBool::new(false),
        });
        let worker_progress = Arc::clone(&progress);
        let repaint_ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut on_progress = |done: usize, total: usize| {
                worker_progress.done.store(done, Ordering::Relaxed);
                worker_progress.total.store(total, Ordering::Relaxed);
                repaint_ctx.request_repaint();
                !worker_progress.cancel.load(Ordering::Relaxed)
            };
            let result = book_clone
                .save_to_with_progress(&path, &prefs, &mut on_progress)
                .map(|report| (book_clone, report));
            let _ = tx.send(result);
            repaint_ctx.request_repaint();
        });
        self.active_save = Some(ActiveSave { progress, rx });
    }

    fn poll_active_save(&mut self, ctx: &egui::Context) {
        let Some(active) = self.active_save.as_ref() else {
            return;
        };
        match active.rx.try_recv() {
            Ok(Ok((saved_book, report))) => {
                self.active_save = None;
                let close_after = self.close_requested_while_saving;
                self.close_requested_while_saving = false;
                self.active_edit_field = None;
                self.book = Some(saved_book);
                self.cached_validation = None;
                self.cached_opf_xml = None;
                self.cached_all_tags = None;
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
                if close_after {
                    self.pending_action = None;
                    self.execute_book_action(PendingBookAction::CloseWindow, ctx);
                } else if let Some(action) = self.pending_action.take() {
                    self.execute_book_action(action, ctx);
                }
            }
            Ok(Err(err)) => {
                self.active_save = None;
                self.pending_action = None;
                self.close_requested_while_saving = false;
                self.active_edit_field = None;
                let tr = self.lang.tr();
                if matches!(err, EpubError::Cancelled) {
                    self.push_log(LogKind::Info, err.localize(tr));
                } else {
                    self.push_log(
                        LogKind::Error,
                        i18n::fill(tr.log_save_failed, &[("err", &err.localize(tr))]),
                    );
                }
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            Err(TryRecvError::Disconnected) => {
                self.active_save = None;
                self.pending_action = None;
                self.close_requested_while_saving = false;
                self.active_edit_field = None;
                let tr = self.lang.tr();
                self.push_log(
                    LogKind::Error,
                    i18n::fill(tr.log_save_failed, &[("err", tr.err_save_failed)]),
                );
            }
        }
    }

    fn perform_undo(&mut self) {
        if self.active_save.is_some() {
            return;
        }
        let reverted = self.book.as_mut().is_some_and(EpubBook::undo);
        if !reverted {
            return;
        }
        self.active_edit_field = None;
        self.clear_pending_preview_decode();
        self.cover_texture = None;
        self.failed_preview_path = None;
        self.cached_validation = None;
        self.cached_opf_xml = None;
        self.cached_all_tags = None;
        self.cached_remove_warnings = None;
        self.refresh_image_cache();
        let selected_valid = self.selected_image_path.as_deref().is_some_and(|sel| {
            self.cached_images
                .iter()
                .any(|asset| asset.archive_path == sel)
        });
        if !selected_valid {
            self.selected_image_path = self
                .cached_images
                .iter()
                .find(|i| i.is_cover)
                .or_else(|| self.cached_images.first())
                .map(|i| i.archive_path.clone());
        }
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
                    if let Some(item) = book.opf().manifest.iter().find(|i| i.id == id) {
                        self.selected_image_path =
                            Some(crate::types::resolve_opf_href(book.opf_path(), &item.href));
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
                            &[("err", &err.localize(self.lang.tr()))],
                        ),
                    );
                }
            }
        }
        if added_ok {
            self.refresh_image_cache();
        }
    }

    fn poll_preview_decode(&mut self, ctx: &egui::Context) {
        let mut stale_selected = false;
        if let Some(pending) = self.pending_preview_decode.as_ref() {
            if self.selected_image_path.as_deref() != Some(pending.path.as_str()) {
                stale_selected = true;
            }
        }
        if stale_selected {
            self.clear_pending_preview_decode();
        }
        while let Ok((generation, path, decode_result)) = self.preview_worker.result_rx.try_recv()
        {
            let matches_pending = self
                .pending_preview_decode
                .as_ref()
                .is_some_and(|p| p.generation == generation && p.path == path);
            if !matches_pending {
                continue;
            }
            self.pending_preview_decode = None;
            match decode_result {
                Ok(color_image) => {
                    let tex = ctx.load_texture(
                        format!("preview_{path}"),
                        color_image,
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
                        i18n::fill(
                            self.lang.tr().err_image_rejected,
                            &[("detail", &format!("{path}: {err}"))],
                        ),
                    );
                }
            }
        }
    }

    fn ensure_preview_texture(&mut self, ctx: &egui::Context) {
        self.poll_preview_decode(ctx);

        let Some(path) = self.selected_image_path.clone() else {
            self.cover_texture = None;
            self.failed_preview_path = None;
            self.clear_pending_preview_decode();
            return;
        };
        if self.cover_texture.as_ref().map(|(k, _)| k.as_str()) == Some(path.as_str()) {
            return;
        }
        if self.failed_preview_path.as_deref() == Some(path.as_str()) {
            return;
        }
        if self
            .pending_preview_decode
            .as_ref()
            .is_some_and(|p| p.path == path)
        {
            return;
        }
        // RV-09: SVG/SVGZ cannot be raster-decoded by `image`; skip silently
        // without spamming a misleading image-rejected warning.
        let lower = path.to_ascii_lowercase();
        let is_svg = lower.ends_with(".svg")
            || lower.ends_with(".svgz")
            || self
                .cached_images
                .iter()
                .find(|a| a.archive_path == path)
                .is_some_and(|a| a.media_type.eq_ignore_ascii_case("image/svg+xml"));
        if is_svg {
            self.cover_texture = None;
            self.failed_preview_path = Some(path);
            return;
        }
        let read_result = self.book.as_ref().map(|b| b.read_entry(&path));
        let bytes = match read_result {
            Some(Ok(Some(bytes))) => bytes,
            Some(Ok(None)) | None => {
                self.cover_texture = None;
                self.failed_preview_path = Some(path);
                return;
            }
            Some(Err(err)) => {
                self.cover_texture = None;
                self.failed_preview_path = Some(path.clone());
                self.push_log(
                    LogKind::Warning,
                    i18n::fill(
                        self.lang.tr().err_image_rejected,
                        &[(
                            "detail",
                            &format!("{path}: {}", err.localize(self.lang.tr())),
                        )],
                    ),
                );
                return;
            }
        };
        // IMP-09: reuse a single bounded PreviewDecodeWorker with generation tracking
        // so rapidly changing selection never spawns unbounded decoder threads.
        self.clear_pending_preview_decode();
        self.pending_preview_decode =
            Some(self.preview_worker.submit(path, bytes, ctx.clone()));
    }

    fn poll_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        if let Some(first) = dropped.into_iter().find(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("epub"))
                .unwrap_or(false)
        }) {
            self.request_action(PendingBookAction::OpenPath(first), ctx);
        } else {
            let tr = self.lang.tr();
            self.push_log(
                LogKind::Warning,
                i18n::fill(tr.log_open_failed, &[("err", tr.heading_drop_epub)]),
            );
        }
    }

    fn render_header(&mut self, ui: &mut egui::Ui) {
        let tr = self.lang.tr();
        ui.add_space(6.0);
        let saving = self.active_save.is_some();
        ui.horizontal(|ui| {
            if let Some(tex) = self.app_icon_texture.as_ref() {
                let sized = egui::load::SizedTexture::new(tex.id(), egui::vec2(26.0, 26.0));
                ui.add(
                    egui::Image::from_texture(sized)
                        .fit_to_exact_size(egui::vec2(26.0, 26.0))
                        .alt_text(APP_NAME),
                );
            }
            ui.heading(if self.book.is_some() {
                APP_SHORT_NAME
            } else {
                APP_NAME
            });
            if let Some(book) = &self.book {
                ui.separator();
                let name = book
                    .source_path()
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("book.epub");
                // Reserve room for the measured header buttons so a long file
                // name truncates with an ellipsis instead of sliding
                // underneath them.
                let suffix = format!(
                    " · {}{}",
                    book.opf().version.label(),
                    if book.is_dirty() {
                        format!(" · {}", tr.label_unsaved)
                    } else {
                        String::new()
                    }
                );
                let max_name_w = (ui.available_width() - self.header_buttons_w).max(60.0);
                ui.scope(|ui| {
                    ui.set_max_width(max_name_w);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("{name}{suffix}")).monospace(),
                        )
                        .truncate(),
                    )
                    .on_hover_text(name);
                });
            }
            let ctx = ui.ctx().clone();
            let mut measured_w = 0.0_f32;
            let spacing = ui.spacing().item_spacing.x;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tr = self.lang.tr();
                let r = ui.add(secondary_icon_button(
                    self.icons.as_ref().map(|i| &i.about),
                    tr.btn_about,
                    ui,
                    true,
                ));
                measured_w += r.rect.width() + spacing;
                if r.clicked() {
                    self.show_about = true;
                }
                let r = ui.add(secondary_icon_button(
                    self.icons.as_ref().map(|i| &i.settings),
                    tr.btn_settings,
                    ui,
                    true,
                ));
                measured_w += r.rect.width() + spacing;
                if r.clicked() {
                    self.show_settings = true;
                }
                let has_book = self.book.is_some() && !saving;
                let can_undo = !saving && self.book.as_ref().is_some_and(|b| b.can_undo());
                let r = ui
                    .add_enabled(
                        can_undo,
                        secondary_icon_button(None, tr.btn_undo, ui, can_undo),
                    )
                    .on_hover_text("Ctrl/Cmd+Z");
                measured_w += r.rect.width() + spacing;
                if r.clicked() {
                    self.perform_undo();
                }
                let r = ui
                    .add_enabled(
                        has_book,
                        secondary_icon_button(
                            self.icons.as_ref().map(|i| &i.folder),
                            tr.btn_save_as,
                            ui,
                            has_book,
                        ),
                    )
                    .on_hover_text("Ctrl/Cmd+Shift+S");
                measured_w += r.rect.width() + spacing;
                if r.clicked() {
                    self.save_current(true, &ctx);
                }
                let r = ui
                    .add_enabled(
                        has_book,
                        primary_icon_button(
                            self.icons.as_ref().map(|i| &i.compress),
                            tr.btn_save,
                            ui,
                            has_book,
                        ),
                    )
                    .on_hover_text("Ctrl/Cmd+S");
                measured_w += r.rect.width() + spacing;
                if r.clicked() {
                    self.save_current(false, &ctx);
                }
                let r = ui
                    .add_enabled(
                        !saving,
                        secondary_icon_button(
                            self.icons.as_ref().map(|i| &i.add_files),
                            tr.btn_open_epub,
                            ui,
                            !saving,
                        ),
                    )
                    .on_hover_text("Ctrl/Cmd+O");
                measured_w += r.rect.width() + spacing;
                if r.clicked() {
                    self.request_action(PendingBookAction::PickOpen, &ctx);
                }
            });
            if measured_w > 0.0 {
                self.header_buttons_w = measured_w + 16.0;
            }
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
                            .maintain_aspect_ratio(true)
                            .alt_text(tr.label_cover_preview),
                    );
                });
            } else if self.pending_preview_decode.is_some() {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Spinner::new());
                    ui.small(tr.label_cover_preview);
                });
            } else if let Some(sel) = self.selected_image_path.as_deref() {
                let media = self
                    .cached_images
                    .iter()
                    .find(|a| a.archive_path == sel)
                    .map(|a| a.media_type.as_str())
                    .unwrap_or("");
                ui.label(tr.label_no_image);
                if !media.is_empty() {
                    ui.small(media);
                }
            } else {
                ui.label(tr.label_no_image);
            }
            ui.add_space(8.0);
            let mut select_req: Option<String> = None;
            let mut remove_req: Option<String> = None;
            egui::ScrollArea::vertical()
                .id_salt("image_list_scroll")
                .max_height((ui.available_height() - 4.0).max(60.0))
                .show(ui, |ui| {
                    for asset in &self.cached_images {
                        let selected = self.selected_image_path.as_deref()
                            == Some(asset.archive_path.as_str());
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
                        if ui
                            .add(egui::Button::selectable(selected, label).wrap())
                            .clicked()
                        {
                            select_req = Some(asset.archive_path.clone());
                        }
                        let dims = asset
                            .dimensions
                            .map(|(w, h)| format!("{w}\u{d7}{h}"))
                            .unwrap_or_else(|| "-".to_string());
                        ui.horizontal_wrapped(|ui| {
                            ui.small(format!(
                                "{} \u{b7} {} \u{b7} {}",
                                asset.media_type,
                                dims,
                                format_bytes(asset.size_bytes as u64)
                            ));
                            if !asset.is_cover {
                                let set_cover_resp = ui.small_button(tr.btn_set_cover);
                                let set_cover_a11y =
                                    format!("{}: {}", tr.btn_set_cover, asset.archive_path);
                                set_cover_resp.widget_info(move || {
                                    egui::WidgetInfo::labeled(
                                        egui::accesskit::Role::Button,
                                        true,
                                        set_cover_a11y.clone(),
                                    )
                                });
                                if set_cover_resp.clicked() {
                                    set_cover_req =
                                        Some((asset.id.clone(), asset.archive_path.clone()));
                                }
                            }
                            let remove_resp = ui.small_button(tr.btn_remove);
                            let remove_a11y = format!("{}: {}", tr.btn_remove, asset.archive_path);
                            remove_resp.widget_info(move || {
                                egui::WidgetInfo::labeled(
                                    egui::accesskit::Role::Button,
                                    true,
                                    remove_a11y.clone(),
                                )
                            });
                            if remove_resp.clicked() {
                                remove_req = Some(asset.archive_path.clone());
                            }
                        });
                        ui.add_space(4.0);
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
                    if id == "(orphan)" {
                        self.refresh_image_cache();
                    } else {
                        for asset in &mut self.cached_images {
                            asset.is_cover = asset.id == id;
                        }
                        self.cached_images.sort_by(|a, b| {
                            b.is_cover
                                .cmp(&a.is_cover)
                                .then(a.archive_path.cmp(&b.archive_path))
                        });
                    }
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
                            &[("err", &err.localize(self.lang.tr()))],
                        ),
                    );
                }
                None => {}
            }
        }
    }

    fn render_metadata_panel(&mut self, ui: &mut egui::Ui) {
        let tr = self.lang.tr();
        // RV-14: refresh revision-keyed caches before rendering so validation
        // and OPF XML serialization never run on every idle repaint.
        if let Some(book) = self.book.as_ref() {
            let rev = book.edit_revision();
            if self.cached_validation.as_ref().map(|(r, _, _)| *r) != Some(rev) {
                self.cached_validation =
                    Some((rev, book.validate(), book.opf().nested_flatten_warnings()));
            }
            if self.active_tab == EditorTab::OpfXml
                && self.cached_opf_xml.as_ref().map(|(r, _)| *r) != Some(rev)
            {
                let xml = book.serialized_opf_xml().map_err(|e| e.to_string());
                self.cached_opf_xml = Some((rev, xml));
            }
        }
        let mut close_book_clicked = false;
        let mut fix_unique_id_clicked = false;
        let has_dc_identifier = self.book.as_ref().is_some_and(|b| {
            b.opf()
                .metadata
                .iter()
                .any(|m| m.kind == MetaKind::DublinCore && m.name == "dc:identifier")
        });
        eink_card_frame(ui).show(ui, |ui| {
            let prev_tab = self.active_tab;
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
            if self.active_tab != prev_tab {
                self.active_edit_field = None;
            }
            ui.separator();

            // NO-05 validation panel: always visible above the editor.
            if let Some((_, issues, flatten)) = &self.cached_validation {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(tr.heading_validation);
                    if issues.is_empty() && flatten.is_empty() {
                        ui.label(tr.validation_ok);
                    }
                });
                for issue in issues {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            log_line_color(LogKind::Error, self.prefs.theme.is_dark()),
                            issue.localize(tr),
                        );
                        if matches!(issue, ValidationIssue::DanglingUniqueIdentifier { .. })
                            && has_dc_identifier
                            && ui.small_button(tr.validation_fix).clicked()
                        {
                            fix_unique_id_clicked = true;
                        }
                    });
                }
                for name in flatten {
                    ui.colored_label(
                        log_line_color(LogKind::Warning, self.prefs.theme.is_dark()),
                        i18n::fill(tr.warn_nested_flatten, &[("name", name)]),
                    );
                }
                ui.separator();
            }

            match self.active_tab {
                EditorTab::Metadata => {
                    // NO-05 repeatable fields: every value of title/creator/
                    // subject/language/... is editable, addable, removable.
                    let is_dark = self.prefs.theme.is_dark();
                    let mut text_change: Option<(&'static str, usize, String)> = None;
                    let mut remove_idx: Option<usize> = None;
                    let mut add_tag: Option<&'static str> = None;
                    let mut lost_focus = false;
                    if let Some(book) = self.book.as_ref() {
                        let fields: [(&str, &'static str); 9] = [
                            (tr.field_title, "dc:title"),
                            (tr.field_author, "dc:creator"),
                            (tr.field_language, "dc:language"),
                            (tr.field_identifier, "dc:identifier"),
                            (tr.field_publisher, "dc:publisher"),
                            (tr.field_date, "dc:date"),
                            (tr.field_rights, "dc:rights"),
                            (tr.field_description, "dc:description"),
                            (tr.field_subject, "dc:subject"),
                        ];
                        egui::ScrollArea::vertical()
                            .id_salt("metadata_scroll")
                            .show(ui, |ui| {
                                for (label, tag) in fields {
                                    let required =
                                        matches!(tag, "dc:title" | "dc:language" | "dc:identifier");
                                    let display_label = if required {
                                        format!("{label} *")
                                    } else {
                                        label.to_string()
                                    };
                                    let label_resp = ui.label(display_label);
                                    let indices: Vec<usize> = book
                                        .opf()
                                        .metadata
                                        .iter()
                                        .enumerate()
                                        .filter(|(_, e)| {
                                            e.kind == MetaKind::DublinCore && e.name == tag
                                        })
                                        .map(|(i, _)| i)
                                        .collect();
                                    if indices.is_empty() {
                                        let mut val = String::new();
                                        ui.push_id((tag, 0usize), |ui| {
                                            ui.horizontal(|ui| {
                                                let edit_w =
                                                    (ui.available_width() - 40.0).max(120.0);
                                                let resp = if tag == "dc:description" {
                                                    ui.add_sized(
                                                        [edit_w, 60.0],
                                                        egui::TextEdit::multiline(&mut val),
                                                    )
                                                } else {
                                                    ui.add_sized(
                                                        [edit_w, 20.0],
                                                        egui::TextEdit::singleline(&mut val),
                                                    )
                                                }
                                                .labelled_by(label_resp.id);
                                                if resp.changed() {
                                                    add_tag = Some(tag);
                                                    text_change = Some((tag, usize::MAX, val));
                                                }
                                                self.text_edit_has_focus |= resp.has_focus();
                                                lost_focus |= resp.lost_focus();
                                            });
                                        });
                                    }
                                    for (pos, idx) in indices.into_iter().enumerate() {
                                        let mut val = book.opf().metadata[idx].value.clone();
                                        let bad_xml = has_invalid_xml10_char(&val);
                                        ui.push_id((tag, pos), |ui| {
                                            ui.horizontal(|ui| {
                                                let edit_w =
                                                    (ui.available_width() - 40.0).max(120.0);
                                                let resp = if tag == "dc:description" {
                                                    ui.add_sized(
                                                        [edit_w, 60.0],
                                                        egui::TextEdit::multiline(&mut val),
                                                    )
                                                } else {
                                                    ui.add_sized(
                                                        [edit_w, 20.0],
                                                        egui::TextEdit::singleline(&mut val),
                                                    )
                                                }
                                                .labelled_by(label_resp.id);
                                                if resp.changed() {
                                                    text_change = Some((tag, idx, val.clone()));
                                                }
                                                self.text_edit_has_focus |= resp.has_focus();
                                                lost_focus |= resp.lost_focus();
                                                let remove_resp = ui.add_sized(
                                                    [24.0, 24.0],
                                                    egui::Button::new("×"),
                                                );
                                                let remove_a11y =
                                                    format!("{}: {label}", tr.btn_remove_entry);
                                                remove_resp.widget_info(move || {
                                                    egui::WidgetInfo::labeled(
                                                        egui::accesskit::Role::Button,
                                                        true,
                                                        remove_a11y.clone(),
                                                    )
                                                });
                                                if remove_resp
                                                    .on_hover_text(format!(
                                                        "{}: {label}",
                                                        tr.btn_remove_entry
                                                    ))
                                                    .clicked()
                                                {
                                                    remove_idx = Some(idx);
                                                }
                                            });
                                            if bad_xml {
                                                ui.colored_label(
                                                    log_line_color(LogKind::Error, is_dark),
                                                    i18n::fill(
                                                        tr.err_invalid_opf,
                                                        &[("detail", "XML 1.0 control character")],
                                                    ),
                                                );
                                            }
                                        });
                                    }
                                    if ui.small_button(tr.btn_add_value).clicked() {
                                        add_tag = Some(tag);
                                    }
                                    ui.add_space(4.0);
                                }
                            });
                    }
                    if lost_focus && text_change.is_none() {
                        self.active_edit_field = None;
                    }
                    if let Some(book) = self.book.as_mut() {
                        if let Some((tag, idx, val)) = text_change {
                            if idx == usize::MAX {
                                if let Some(tag) = add_tag.take() {
                                    book.push_undo_snapshot();
                                    let uid = book.opf_mut().alloc_uid();
                                    let new_idx = book.opf().metadata.len();
                                    book.opf_mut()
                                        .metadata
                                        .push(MetaEntry::new_dc(uid, tag, &val));
                                    self.active_edit_field = Some(ActiveTextField::MetadataDc {
                                        tag,
                                        index: new_idx,
                                    });
                                }
                            } else {
                                let field = ActiveTextField::MetadataDc { tag, index: idx };
                                if self.active_edit_field.as_ref() != Some(&field) {
                                    book.push_undo_snapshot();
                                    self.active_edit_field = Some(field);
                                }
                                if let Some(entry) = book.opf_mut().metadata.get_mut(idx) {
                                    entry.value = val;
                                }
                            }
                        }
                        if let Some(tag) = add_tag {
                            self.active_edit_field = None;
                            book.edit_opf(|opf| {
                                let uid = opf.alloc_uid();
                                opf.metadata.push(MetaEntry::new_dc(uid, tag, ""));
                            });
                        }
                        if let Some(idx) = remove_idx {
                            self.active_edit_field = None;
                            book.edit_opf(|opf| {
                                if idx < opf.metadata.len() {
                                    opf.metadata.remove(idx);
                                }
                            });
                        }
                    }
                }
                EditorTab::AllTags => {
                    let is_dark = self.prefs.theme.is_dark();
                    let mut remove_idx: Option<usize> = None;
                    let mut text_change: Option<(usize, u64, String, bool)> = None;
                    let mut attr_change: Option<(usize, u64, String, String)> = None;
                    let mut attr_remove: Option<(usize, String)> = None;
                    let mut lost_focus = false;
                    ui.horizontal(|ui| {
                        if ui.small_button(tr.btn_add_metadata).clicked() {
                            self.add_meta_selected = 0;
                            self.add_meta_checked = [false; crate::types::META_PICKER_ITEMS];
                            self.add_meta_custom.clear();
                            self.scroll_meta_to_selected = false;
                            self.show_add_metadata = true;
                        }
                        let can_add_property = self.selected_entry_uid.is_some()
                            && self.book.as_ref().is_some_and(|b| {
                                b.opf()
                                    .metadata
                                    .iter()
                                    .any(|e| Some(e.uid) == self.selected_entry_uid)
                            });
                        if ui
                            .add_enabled(
                                can_add_property,
                                egui::Button::new(tr.btn_add_property).small(),
                            )
                            .on_disabled_hover_text(format!(
                                "{} — {}",
                                tr.btn_add_property, tr.tab_all_tags
                            ))
                            .clicked()
                        {
                            self.add_prop_selected = 0;
                            self.add_prop_checked = [false; crate::types::PROP_PICKER_ITEMS];
                            self.add_prop_custom.clear();
                            self.scroll_prop_to_selected = false;
                            self.show_add_property = true;
                        }
                    });
                    if let Some(book) = self.book.as_ref() {
                        let rev = book.edit_revision();
                        if self.cached_all_tags.as_ref().map(|(r, _)| *r) != Some(rev) {
                            self.cached_all_tags = Some((rev, build_all_tags_rows(book)));
                        }
                    }
                    if let Some(cached_rows) = self.cached_all_tags.take() {
                        egui::ScrollArea::vertical()
                            .id_salt("all_tags_scroll")
                            .show(ui, |ui| {
                                for (
                                    idx,
                                    AllTagsRow {
                                        uid,
                                        label,
                                        value,
                                        is_content,
                                        attrs,
                                    },
                                ) in cached_rows.1.iter().enumerate()
                                {
                                    ui.push_id(*uid, |ui| {
                                        let bad_value_xml = has_invalid_xml10_char(value);
                                        ui.horizontal(|ui| {
                                            let selected = self.selected_entry_uid == Some(*uid);
                                            let label_resp = ui
                                                .add_sized(
                                                    [170.0, 20.0],
                                                    egui::Button::selectable(
                                                        selected,
                                                        egui::RichText::new(label.clone())
                                                            .monospace(),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(label.as_str());
                                            if label_resp.clicked() {
                                                self.selected_entry_uid = Some(*uid);
                                            }
                                            let edit_w = (ui.available_width() - 40.0).max(120.0);
                                            let mut val = value.clone();
                                            let resp = ui
                                                .add_sized(
                                                    [edit_w, 20.0],
                                                    egui::TextEdit::singleline(&mut val),
                                                )
                                                .labelled_by(label_resp.id);
                                            if resp.changed() {
                                                text_change = Some((idx, *uid, val, *is_content));
                                            }
                                            self.text_edit_has_focus |= resp.has_focus();
                                            lost_focus |= resp.lost_focus();
                                            let remove_resp =
                                                ui.add_sized([24.0, 24.0], egui::Button::new("×"));
                                            let remove_a11y =
                                                format!("{}: {label}", tr.btn_remove_entry);
                                            remove_resp.widget_info(move || {
                                                egui::WidgetInfo::labeled(
                                                    egui::accesskit::Role::Button,
                                                    true,
                                                    remove_a11y.clone(),
                                                )
                                            });
                                            if remove_resp
                                                .on_hover_text(format!(
                                                    "{}: {label}",
                                                    tr.btn_remove_entry
                                                ))
                                                .clicked()
                                            {
                                                remove_idx = Some(idx);
                                            }
                                        });
                                        if bad_value_xml {
                                            ui.colored_label(
                                                log_line_color(LogKind::Error, is_dark),
                                                i18n::fill(
                                                    tr.err_invalid_opf,
                                                    &[("detail", "XML 1.0 control character")],
                                                ),
                                            );
                                        }
                                        for (attr_name, attr_value) in attrs {
                                            let bad_attr_xml = has_invalid_xml10_char(attr_value);
                                            ui.horizontal(|ui| {
                                                ui.add_space(24.0);
                                                let attr_label_resp = ui
                                                    .add_sized(
                                                        [146.0, 20.0],
                                                        egui::Label::new(
                                                            egui::RichText::new(attr_name.clone())
                                                                .monospace()
                                                                .small(),
                                                        )
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(attr_name.as_str());
                                                let edit_w =
                                                    (ui.available_width() - 40.0).max(120.0);
                                                let mut val = attr_value.clone();
                                                let resp = ui
                                                    .add_sized(
                                                        [edit_w, 20.0],
                                                        egui::TextEdit::singleline(&mut val),
                                                    )
                                                    .labelled_by(attr_label_resp.id);
                                                if resp.changed() {
                                                    attr_change = Some((
                                                        idx,
                                                        *uid,
                                                        attr_name.clone(),
                                                        val,
                                                    ));
                                                }
                                                self.text_edit_has_focus |= resp.has_focus();
                                                lost_focus |= resp.lost_focus();
                                                let remove_resp = ui.add_sized(
                                                    [24.0, 24.0],
                                                    egui::Button::new("×"),
                                                );
                                                let remove_a11y =
                                                    format!("{}: {attr_name}", tr.btn_remove_entry);
                                                remove_resp.widget_info(move || {
                                                    egui::WidgetInfo::labeled(
                                                        egui::accesskit::Role::Button,
                                                        true,
                                                        remove_a11y.clone(),
                                                    )
                                                });
                                                if remove_resp
                                                    .on_hover_text(format!(
                                                        "{}: {attr_name}",
                                                        tr.btn_remove_entry
                                                    ))
                                                    .clicked()
                                                {
                                                    attr_remove = Some((idx, attr_name.clone()));
                                                }
                                            });
                                            if bad_attr_xml {
                                                ui.horizontal(|ui| {
                                                    ui.add_space(24.0);
                                                    ui.colored_label(
                                                        log_line_color(LogKind::Error, is_dark),
                                                        i18n::fill(
                                                            tr.err_invalid_opf,
                                                            &[(
                                                                "detail",
                                                                "XML 1.0 control character",
                                                            )],
                                                        ),
                                                    );
                                                });
                                            }
                                        }
                                    });
                                }
                            });
                        self.cached_all_tags = Some(cached_rows);
                    }
                    if lost_focus && text_change.is_none() && attr_change.is_none() {
                        self.active_edit_field = None;
                    }
                    if let Some(book) = self.book.as_mut() {
                        if let Some((idx, uid, val, is_content)) = text_change {
                            let field = ActiveTextField::AllTagsValue { uid };
                            if self.active_edit_field.as_ref() != Some(&field) {
                                book.push_undo_snapshot();
                                self.active_edit_field = Some(field);
                            }
                            if let Some(entry) = book.opf_mut().metadata.get_mut(idx) {
                                if is_content {
                                    entry.attrs.insert("content".into(), val);
                                } else {
                                    entry.value = val;
                                }
                            }
                        }
                        if let Some((idx, uid, attr_name, val)) = attr_change {
                            let field = ActiveTextField::AllTagsAttr {
                                uid,
                                attr: attr_name.clone(),
                            };
                            if self.active_edit_field.as_ref() != Some(&field) {
                                book.push_undo_snapshot();
                                self.active_edit_field = Some(field);
                            }
                            if let Some(entry) = book.opf_mut().metadata.get_mut(idx) {
                                entry.attrs.insert(attr_name, val);
                            }
                        }
                        if let Some((idx, attr_name)) = attr_remove {
                            self.active_edit_field = None;
                            book.edit_opf(|opf| {
                                if let Some(entry) = opf.metadata.get_mut(idx) {
                                    entry.attrs.remove(&attr_name);
                                }
                            });
                        }
                        if let Some(idx) = remove_idx {
                            self.active_edit_field = None;
                            let mut removed_uid = None;
                            book.edit_opf(|opf| {
                                if idx < opf.metadata.len() {
                                    removed_uid = Some(opf.metadata.remove(idx).uid);
                                }
                            });
                            if removed_uid.is_some() && removed_uid == self.selected_entry_uid {
                                self.selected_entry_uid = None;
                            }
                        }
                    }
                }

                EditorTab::OpfXml => {
                    let opf_path = self.book.as_ref().map(|b| b.opf_path().to_string());
                    let copied_active = self.opf_xml_copied_at.is_some_and(|t| {
                        let elapsed = t.elapsed();
                        if elapsed < Duration::from_millis(1500) {
                            ui.ctx()
                                .request_repaint_after(Duration::from_millis(1500) - elapsed);
                            true
                        } else {
                            false
                        }
                    });
                    if !copied_active {
                        self.opf_xml_copied_at = None;
                    }
                    match &self.cached_opf_xml {
                        Some((_, Ok(xml))) => {
                            ui.horizontal(|ui| {
                                let copy_label = if copied_active {
                                    self.lang.copied_label()
                                } else {
                                    self.lang.copy_label()
                                };
                                if let Some(path) = opf_path.as_deref() {
                                    let max_path_w = (ui.available_width() - 96.0).max(60.0);
                                    ui.scope(|ui| {
                                        ui.set_max_width(max_path_w);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(path).small().monospace(),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(path);
                                    });
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button(copy_label).clicked() {
                                            ui.ctx().copy_text(xml.clone());
                                            self.opf_xml_copied_at =
                                                Some(std::time::Instant::now());
                                            ui.ctx()
                                                .request_repaint_after(Duration::from_millis(1500));
                                        }
                                    },
                                );
                            });
                            egui::ScrollArea::both()
                                .id_salt("opf_xml_scroll")
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(xml.as_str()).monospace(),
                                        )
                                        .selectable(true),
                                    );
                                });
                        }
                        Some((_, Err(err))) => {
                            ui.colored_label(
                                log_line_color(LogKind::Error, self.prefs.theme.is_dark()),
                                err,
                            );
                        }
                        None => {}
                    }
                }
            }
        });
        if fix_unique_id_clicked {
            if let Some(book) = self.book.as_mut() {
                book.fix_dangling_unique_identifier();
            }
        }
        if close_book_clicked {
            let ctx = ui.ctx().clone();
            self.request_action(PendingBookAction::CloseBook, &ctx);
        }
    }

    fn render_remove_image_dialog(&mut self, ctx: &egui::Context, handle_escape: bool) {
        let Some(path_to_remove) = self.pending_remove_image.clone() else {
            return;
        };
        let tr = self.lang.tr();
        let is_dark = self.prefs.theme.is_dark();
        let rev = self.book.as_ref().map(EpubBook::edit_revision).unwrap_or(0);
        let cache_hit = self
            .cached_remove_warnings
            .as_ref()
            .is_some_and(|(r, p, l, _)| *r == rev && p == &path_to_remove && *l == self.lang);
        if !cache_hit {
            let computed = self
                .cached_images
                .iter()
                .find(|a| a.archive_path == path_to_remove)
                .map(|a| {
                    remove_image_warning_items(
                        self.book.as_ref(),
                        tr,
                        &path_to_remove,
                        a.is_cover,
                        a.xhtml_refs,
                    )
                })
                .unwrap_or_default();
            self.cached_remove_warnings = Some((rev, path_to_remove.clone(), self.lang, computed));
        }
        let warnings = self
            .cached_remove_warnings
            .as_ref()
            .map(|(_, _, _, w)| w.as_slice())
            .unwrap_or(&[]);
        let mut removed_result: Option<EpubResult<Vec<crate::epub::BookWarning>>> = None;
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
                for (kind, warning) in warnings {
                    ui.add_space(4.0);
                    ui.colored_label(log_line_color(*kind, is_dark), warning);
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
        let esc = handle_escape
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if esc {
            self.pending_remove_image = None;
        }
        if self.pending_remove_image.is_none() {
            self.cached_remove_warnings = None;
        }

        match removed_result {
            Some(Ok(dangling)) => {
                for warning in dangling {
                    let msg = warning.localize(self.lang.tr());
                    self.push_log(LogKind::Warning, msg);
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
                        &[("err", &err.localize(self.lang.tr()))],
                    ),
                );
            }
            None => {}
        }
    }

    fn render_validation_dialog(&mut self, ctx: &egui::Context, handle_escape: bool) {
        let Some(save_as) = self.pending_validation_save else {
            return;
        };
        let tr = self.lang.tr();
        let is_dark = self.prefs.theme.is_dark();
        if let Some(book) = self.book.as_ref() {
            let rev = book.edit_revision();
            if self.cached_validation.as_ref().map(|(r, _, _)| *r) != Some(rev) {
                self.cached_validation =
                    Some((rev, book.validate(), book.opf().nested_flatten_warnings()));
            }
        }
        let has_dc_identifier = self.book.as_ref().is_some_and(|b| {
            b.opf()
                .metadata
                .iter()
                .any(|m| m.kind == MetaKind::DublinCore && m.name == "dc:identifier")
        });
        let issues: Vec<(bool, String)> = self
            .cached_validation
            .as_ref()
            .map(|(_, list, _)| {
                list.iter()
                    .map(|i| {
                        (
                            matches!(i, ValidationIssue::DanglingUniqueIdentifier { .. }),
                            i.localize(tr),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut fix_unique_id_clicked = false;
        let mut save_anyway = false;
        let mut cancel = false;
        egui::Window::new(tr.heading_validation)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                if issues.is_empty() {
                    ui.label(tr.validation_ok);
                } else {
                    ui.label(tr.validation_save_anyway);
                    egui::ScrollArea::vertical()
                        .id_salt("validation_dialog_scroll")
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for (is_dangling_uid, msg) in &issues {
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(log_line_color(LogKind::Error, is_dark), msg);
                                    if *is_dangling_uid
                                        && has_dc_identifier
                                        && ui.small_button(tr.validation_fix).clicked()
                                    {
                                        fix_unique_id_clicked = true;
                                    }
                                });
                            }
                        });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let confirm_label = if issues.is_empty() {
                        tr.btn_save
                    } else {
                        tr.btn_save_anyway
                    };
                    if ui.button(confirm_label).clicked() {
                        save_anyway = true;
                    }
                    if ui.button(tr.btn_cancel).clicked() {
                        cancel = true;
                    }
                });
            });
        if fix_unique_id_clicked {
            if let Some(book) = self.book.as_mut() {
                if book.fix_dangling_unique_identifier() {
                    self.cached_validation = None;
                    self.cached_opf_xml = None;
                    self.cached_all_tags = None;
                }
            }
        }
        let esc = handle_escape
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if cancel || esc {
            self.pending_validation_save = None;
            self.pending_action = None;
            self.close_requested_while_saving = false;
        } else if save_anyway {
            self.pending_validation_save = None;
            self.save_current_forced(save_as, ctx);
        }
    }

    fn render_saving_dialog(&mut self, ctx: &egui::Context) {
        let Some(active) = self.active_save.as_ref() else {
            return;
        };
        let tr = self.lang.tr();
        let done = active.progress.done.load(Ordering::Relaxed);
        let total = active.progress.total.load(Ordering::Relaxed).max(1);
        let cancelling = active.progress.cancel.load(Ordering::Relaxed);
        let mut cancel_clicked = false;
        egui::Window::new(tr.btn_save)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(260.0);
                let heading = if cancelling {
                    format!("{}…", tr.btn_cancel)
                } else {
                    format!("{}… ({done} / {total})", tr.btn_save)
                };
                ui.label(heading);
                ui.add(egui::ProgressBar::new(
                    (done as f32 / total as f32).clamp(0.0, 1.0),
                ));
                ui.add_space(6.0);
                let cancel_label = if cancelling {
                    format!("{}…", tr.btn_cancel)
                } else {
                    tr.btn_cancel.to_string()
                };
                if ui
                    .add_enabled(!cancelling, egui::Button::new(cancel_label))
                    .clicked()
                {
                    cancel_clicked = true;
                }
            });
        if cancel_clicked {
            active.progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn render_unsaved_dialog(&mut self, ctx: &egui::Context, handle_escape: bool) {
        if self.active_save.is_some() || self.pending_validation_save.is_some() {
            return;
        }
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

        let esc = handle_escape
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if cancel || esc {
            self.pending_action = None;
            self.close_requested_while_saving = false;
        } else if discard_and_continue {
            self.pending_action = None;
            self.close_requested_while_saving = false;
            self.execute_book_action(action, ctx);
        } else if save_and_continue {
            self.save_current(false, ctx);
            if self.active_save.is_none()
                && self.pending_validation_save.is_none()
                && !self.book.as_ref().is_some_and(|b| b.is_dirty())
            {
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
        self.poll_active_save(&ctx);
        let saving = self.active_save.is_some();
        let modal_open = self.any_modal_open();
        let ui_blocked = saving || modal_open;
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            if saving {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.close_requested_while_saving = true;
            } else if self.book.as_ref().is_some_and(|b| b.is_dirty()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.pending_action = Some(PendingBookAction::CloseWindow);
            }
        }
        if !ui_blocked {
            self.poll_dropped_files(&ctx);
            #[cfg(target_os = "macos")]
            {
                let mut pending = crate::macos_open::take_pending();
                if !pending.is_empty() {
                    let first = pending.remove(0);
                    if !pending.is_empty() {
                        self.push_log(
                            LogKind::Warning,
                            format!(
                                "Opening '{}'; ignored {} additional file(s) (single-book editor).",
                                first.display(),
                                pending.len()
                            ),
                        );
                    }
                    self.request_action(PendingBookAction::OpenPath(first), &ctx);
                }
            }
        }
        // NO-09 keyboard shortcuts (macOS menu carries accelerators too).
        let undo_blocked = self.text_edit_has_focus;
        let shortcut = if ui_blocked {
            None
        } else {
            ctx.input_mut(|i| {
                if i.modifiers.alt {
                    return None;
                }
                let command = i.modifiers.command;
                let shift = i.modifiers.shift;
                [egui::Key::O, egui::Key::S, egui::Key::Z]
                    .into_iter()
                    .find_map(|key| {
                        let action = shortcut_action(command, shift, key)?;
                        // Do not steal undo from a focused text field.
                        if action == ShortcutAction::Undo && undo_blocked {
                            return None;
                        }
                        i.consume_key(i.modifiers, key).then_some(action)
                    })
            })
        };
        match shortcut {
            Some(ShortcutAction::Open) => self.request_action(PendingBookAction::PickOpen, &ctx),
            Some(ShortcutAction::Save) => self.save_current(false, &ctx),
            Some(ShortcutAction::SaveAs) => self.save_current(true, &ctx),
            Some(ShortcutAction::Undo) => self.perform_undo(),
            None => {}
        }

        #[cfg(target_os = "macos")]
        {
            if let Some(menu) = &self.native_menu {
                // UX-03: disable native Undo accelerator while a text field has focus
                // or a modal is open so Cmd+Z does not swallow TextEdit undo.
                menu.set_undo_enabled(
                    !ui_blocked
                        && !undo_blocked
                        && self.book.as_ref().is_some_and(|b| b.can_undo()),
                );
            }
            let actions = self
                .native_menu
                .as_ref()
                .map(|m| m.poll_actions())
                .unwrap_or_default();
            for action in actions {
                match action {
                    menu::MenuAction::About if !ui_blocked => self.show_about = true,
                    menu::MenuAction::Settings if !ui_blocked => self.show_settings = true,
                    menu::MenuAction::Open if !ui_blocked => {
                        self.request_action(PendingBookAction::PickOpen, &ctx);
                    }
                    menu::MenuAction::Save if !ui_blocked => self.save_current(false, &ctx),
                    menu::MenuAction::SaveAs if !ui_blocked => self.save_current(true, &ctx),
                    menu::MenuAction::Undo if !ui_blocked && !undo_blocked => {
                        self.perform_undo();
                    }
                    _ => {}
                }
            }
        }
        self.text_edit_has_focus = false;

        self.ensure_preview_texture(&ctx);

        egui::Panel::top("nufolio_header").show(ui, |ui| {
            ui.add_enabled_ui(!modal_open, |ui| self.render_header(ui));
        });

        egui::Panel::bottom("nufolio_log").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.log_expanded {
                        tr.label_collapse_log
                    } else {
                        tr.label_expand_log
                    };
                    if ui.small_button(label).clicked() {
                        self.log_expanded = !self.log_expanded;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if let Some(last) = self.log.last() {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&last.message).color(log_line_color(
                                        last.kind,
                                        self.prefs.theme.is_dark(),
                                    )),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&last.message);
                        } else {
                            ui.small(tr.status_ready);
                        }
                    });
                });
            });
            if self.log_expanded {
                egui::ScrollArea::vertical()
                    .id_salt("log_scroll")
                    .max_height(140.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        let is_dark = self.prefs.theme.is_dark();
                        for line in &self.log {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&line.message)
                                        .color(log_line_color(line.kind, is_dark)),
                                )
                                .selectable(true)
                                .wrap(),
                            );
                        }
                    });
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_enabled_ui(!ui_blocked, |ui| {
                if self.book.is_none() {
                    self.render_empty_state(ui);
                    return;
                }
                ui.columns(2, |cols| {
                    self.render_cover_panel(&mut cols[0]);
                    self.render_metadata_panel(&mut cols[1]);
                });
            });
        });

        if !ui_blocked && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            egui::Area::new(egui::Id::new("nufolio_drop_overlay"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .interactable(false)
                .show(&ctx, |ui| {
                    eink_card_frame(ui).show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.heading(tr.heading_drop_epub);
                            ui.label(tr.drop_hint);
                        });
                    });
                });
        }

        let top_modal = self.top_modal();
        self.render_saving_dialog(&ctx);
        self.render_validation_dialog(&ctx, top_modal == Some(TopModal::Validation));
        self.render_unsaved_dialog(&ctx, top_modal == Some(TopModal::Unsaved));
        self.render_remove_image_dialog(&ctx, top_modal == Some(TopModal::RemoveImage));
        self.render_add_metadata_window(&ctx, top_modal == Some(TopModal::AddMetadata));
        self.render_add_property_window(&ctx, top_modal == Some(TopModal::AddProperty));
        self.render_about_window(&ctx, top_modal == Some(TopModal::About));
        self.render_settings_window(&ctx, top_modal == Some(TopModal::Settings));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::epub::write_max_compressed_epub;
    use std::collections::BTreeMap;

    fn test_app() -> App {
        App {
            book: None,
            selected_image_path: None,
            active_tab: EditorTab::Metadata,
            lang: i18n::Language::En,
            prefs: Prefs::default(),
            show_about: false,
            show_settings: false,
            show_add_metadata: false,
            add_meta_selected: 0,
            add_meta_checked: [false; crate::types::META_PICKER_ITEMS],
            add_meta_custom: String::new(),
            scroll_meta_to_selected: false,
            show_add_property: false,
            add_prop_selected: 0,
            add_prop_checked: [false; crate::types::PROP_PICKER_ITEMS],
            add_prop_custom: String::new(),
            scroll_prop_to_selected: false,
            selected_entry_uid: None,
            settings_snapshot: None,
            pending_remove_image: None,
            pending_action: None,
            close_requested_while_saving: false,
            log: Vec::new(),
            icons: None,
            app_icon_texture: None,
            cover_texture: None,
            failed_preview_path: None,
            cached_images: Vec::new(),
            cached_validation: None,
            cached_opf_xml: None,
            cached_all_tags: None,
            cached_remove_warnings: None,
            pending_preview_decode: None,
            preview_worker: PreviewDecodeWorker::new(),
            header_buttons_w: 580.0,
            active_save: None,
            allow_close: false,
            #[cfg(target_os = "macos")]
            native_menu: None,
            log_expanded: false,
            pending_validation_save: None,
            opf_xml_copied_at: None,
            active_edit_field: None,
            text_edit_has_focus: false,
        }
    }

    fn sample_book() -> (tempfile::TempDir, EpubBook) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.epub");
        let container = r#"<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;
        let opf = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:app-test</dc:identifier>
    <dc:title>Sample Title</dc:title>
    <dc:language>en</dc:language>
    <meta property="dcterms:modified" id="mod">2026-01-01T00:00:00Z</meta>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#;
        let mut entries = BTreeMap::new();
        entries.insert("META-INF/container.xml".to_string(), container.as_bytes().to_vec());
        entries.insert("OEBPS/content.opf".to_string(), opf.as_bytes().to_vec());
        entries.insert(
            "OEBPS/text/ch1.xhtml".to_string(),
            b"<html><body><p>Hi</p></body></html>".to_vec(),
        );
        write_max_compressed_epub(std::fs::File::create(&path).unwrap(), &entries).unwrap();
        let book = EpubBook::open(&path).unwrap();
        (dir, book)
    }

    #[test]
    fn imp04_poll_active_save_closes_window_after_save_without_clobbering_pending_action() {
        let (_dir, book) = sample_book();
        let ctx = egui::Context::default();
        let mut app = test_app();
        let (tx, rx) = mpsc::channel();
        app.active_save = Some(ActiveSave {
            progress: Arc::new(SaveProgress {
                done: AtomicUsize::new(1),
                total: AtomicUsize::new(1),
                cancel: AtomicBool::new(false),
            }),
            rx,
        });
        app.pending_action = Some(PendingBookAction::CloseBook);
        app.close_requested_while_saving = true;
        let report = SaveReport {
            path: book.source_path().to_path_buf(),
            original_bytes: 100,
            saved_bytes: 90,
            compression_level: 9,
            entry_count: 3,
        };
        tx.send(Ok((book, report))).unwrap();

        app.poll_active_save(&ctx);
        assert!(app.active_save.is_none());
        assert!(!app.close_requested_while_saving);
        assert!(app.pending_action.is_none());
        assert!(app.allow_close);
    }

    #[test]
    fn imp04_poll_active_save_executes_preserved_pending_action_when_not_closing() {
        let (_dir, book) = sample_book();
        let ctx = egui::Context::default();
        let mut app = test_app();
        let (tx, rx) = mpsc::channel();
        app.active_save = Some(ActiveSave {
            progress: Arc::new(SaveProgress {
                done: AtomicUsize::new(1),
                total: AtomicUsize::new(1),
                cancel: AtomicBool::new(false),
            }),
            rx,
        });
        app.pending_action = Some(PendingBookAction::CloseBook);
        let report = SaveReport {
            path: book.source_path().to_path_buf(),
            original_bytes: 100,
            saved_bytes: 90,
            compression_level: 9,
            entry_count: 3,
        };
        tx.send(Ok((book, report))).unwrap();

        app.poll_active_save(&ctx);
        assert!(app.active_save.is_none());
        assert!(!app.allow_close);
        assert!(app.book.is_none(), "CloseBook pending action should run");
    }

    #[test]
    fn imp09_preview_worker_drops_stale_generations_and_rejects_cancelled_jobs() {
        let mut worker = PreviewDecodeWorker::new();
        let ctx = egui::Context::default();
        let tiny_png = [
            137u8, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0,
            1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248,
            207, 192, 80, 15, 0, 5, 1, 1, 0, 24, 221, 141, 176, 0, 0, 0, 0, 73, 69, 78, 68, 174,
            66, 96, 130,
        ];
        let p1 = worker.submit("a.png".into(), tiny_png.to_vec(), ctx.clone());
        p1.cancel.store(true, Ordering::Relaxed);
        let p2 = worker.submit("b.png".into(), tiny_png.to_vec(), ctx);
        assert!(p2.generation > p1.generation);
        let (_generation, path, res) = worker
            .result_rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        assert_eq!(path, "b.png");
        assert!(res.is_ok());
    }

    #[test]
    fn imp11_top_modal_priority_and_build_all_tags_rows() {
        let (_dir, book) = sample_book();
        let rows = build_all_tags_rows(&book);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].label, "dc:identifier");
        assert_eq!(rows[3].label, "meta[dcterms:modified]");
        assert_eq!(rows[3].value, "2026-01-01T00:00:00Z");

        let mut app = test_app();
        app.pending_validation_save = Some(false);
        app.pending_remove_image = Some("cover.jpg".into());
        assert_eq!(app.top_modal(), Some(TopModal::RemoveImage));
        app.show_settings = true;
        assert_eq!(app.top_modal(), Some(TopModal::Settings));
        app.show_add_metadata = true;
        assert_eq!(app.top_modal(), Some(TopModal::AddMetadata));
    }
}
