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
        format_bytes, load_saved_prefs_with_warning, metadata_attr_label, metadata_attr_value_hint,
        metadata_entry_label, metadata_entry_raw_label, metadata_value_hint, ImageAsset, MetaKind,
        Prefs, SaveReport, ValidationIssue, APP_NAME, APP_SHORT_NAME,
    },
};
use eframe::egui;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};
use theme::{
    bold_text, draw_icon, eink_card_frame, load_app_icon_texture, paint_alert_triangle_icon,
    paint_arrow_down_icon, paint_arrow_up_icon, paint_check_circle_icon, paint_check_icon,
    paint_code_icon, paint_copy_icon, paint_file_image_icon, paint_hairline_h,
    paint_image_plus_icon, paint_plus_icon, paint_trash_icon, primary_icon_button,
    secondary_icon_button, workspace_ghost_button, workspace_icon_button, workspace_outline_button,
    workspace_text_edit, AppIcons, IconButtonStyle, OutlineButtonStyle, WorkspacePalette,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EditorTab {
    #[default]
    MetadataTags,
    OpfXml,
}

#[derive(Clone, Debug)]
enum PendingBookAction {
    OpenPath(PathBuf, Vec<PathBuf>),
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
    Opening,
}

struct SaveProgress {
    done: AtomicUsize,
    total: AtomicUsize,
    cancel: AtomicBool,
}

struct ActiveSave {
    progress: Arc<SaveProgress>,
    rx: Receiver<EpubResult<(EpubBook, SaveReport)>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ActiveSave {
    fn take_and_join(&mut self) {
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ActiveSave {
    fn drop(&mut self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
        self.take_and_join();
    }
}

type OpenResult = EpubResult<(EpubBook, Vec<ImageAsset>, Vec<crate::epub::BookWarning>)>;

/// Background book open + image inventory (NO2-01): opening and the
/// inventory scan never run on the UI thread.
struct ActiveOpen {
    path: PathBuf,
    extra_instances: Vec<PathBuf>,
    cancel: Arc<AtomicBool>,
    rx: Receiver<OpenResult>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for ActiveOpen {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        // Detach rather than join: a pathological archive must not hang
        // shutdown (NO2-08); the worker only owns its own book/clone.
        let _ = self.thread.take();
    }
}

struct ActiveInventory {
    rx: Receiver<(u64, Vec<ImageAsset>, Vec<crate::epub::BookWarning>)>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum ActiveTextField {
    TagsValue { uid: u64 },
    TagsAttr { uid: u64, attr: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MetadataTagsAttrRow {
    /// Raw attribute name (`opf:role`), shown as the hover tooltip.
    name: String,
    /// Sigil-style human-readable localized label (`Role`).
    label: String,
    value: String,
    /// Human-readable annotation for the raw value (`aut` -> "Author").
    value_hint: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MetadataTagsRow {
    uid: u64,
    /// Sigil-style human-readable localized label (`Title`).
    label: String,
    /// Raw tag (`dc:title`, `meta[calibre:title_sort]`), hover tooltip.
    raw_label: String,
    value: String,
    /// Human-readable annotation for the raw value (`pl` -> "Polish").
    value_hint: Option<&'static str>,
    is_content: bool,
    attrs: Vec<MetadataTagsAttrRow>,
}

/// Deterministic rendered height of one metadata row (NO2-04
/// virtualization): frame margins 10+10, primary row 34, each attribute
/// row 8 spacing + 34, invalid-XML labels 8 spacing + ~18, plus the 1px
/// hairline separator above every row after the first.
fn metadata_row_height(idx: usize, row: &MetadataTagsRow) -> f32 {
    let mut height = 20.0 + 34.0;
    if has_invalid_xml10_char(&row.value) {
        height += 8.0 + 18.0;
    }
    for attr in &row.attrs {
        height += 8.0 + 34.0;
        if has_invalid_xml10_char(&attr.value) {
            height += 8.0 + 18.0;
        }
    }
    if idx > 0 {
        height += 1.0;
    }
    height
}

fn build_metadata_tags_rows(book: &EpubBook, tr: &i18n::Translations) -> Vec<MetadataTagsRow> {
    book.opf()
        .metadata
        .iter()
        .map(|entry| {
            let is_content = entry.kind == MetaKind::Meta && entry.attrs.contains_key("content");
            let value = if is_content {
                entry.attrs.get("content").cloned().unwrap_or_default()
            } else {
                entry.value.clone()
            };
            let attrs: Vec<MetadataTagsAttrRow> = entry
                .attrs
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "name" | "content" | "property"))
                .map(|(k, v)| MetadataTagsAttrRow {
                    label: metadata_attr_label(k, v, tr),
                    value_hint: metadata_attr_value_hint(k, v),
                    name: k.clone(),
                    value: v.clone(),
                })
                .collect();
            MetadataTagsRow {
                uid: entry.uid,
                label: metadata_entry_label(entry, tr),
                raw_label: metadata_entry_raw_label(entry),
                value_hint: metadata_value_hint(entry, &value),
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

enum JobSource {
    /// Entry handle into a shared book snapshot (NO2-01): the worker
    /// decompresses, the UI thread never materializes entry bytes.
    Book(Arc<EpubBook>),
    #[cfg(test)]
    Bytes(Vec<u8>),
}

impl JobSource {
    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        match self {
            Self::Book(book) => book
                .read_entry(path)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("entry not found: {path}")),
            #[cfg(test)]
            Self::Bytes(bytes) => Ok(bytes.clone()),
        }
    }
}

struct PreviewDecodeJob {
    generation: u64,
    path: String,
    source: JobSource,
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
        match std::thread::Builder::new()
            .name("nufolio-preview".into())
            .spawn(move || loop {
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
                let decode_result = job
                    .source
                    .read(&job.path)
                    .and_then(|bytes| decode_preview_color_image(&bytes, &job.cancel));
                if !job.cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((job.generation, job.path, decode_result));
                    job.ctx.request_repaint();
                }
            }) {
            Ok(handle) => self.thread = Some(handle),
            Err(err) => eprintln!("nufolio: failed to spawn preview worker thread: {err}"),
        }
    }

    fn submit(
        &mut self,
        path: String,
        book: Arc<EpubBook>,
        ctx: egui::Context,
    ) -> PendingPreviewDecode {
        self.submit_source(path, JobSource::Book(book), ctx)
    }

    #[cfg(test)]
    fn submit_bytes(
        &mut self,
        path: String,
        bytes: Vec<u8>,
        ctx: egui::Context,
    ) -> PendingPreviewDecode {
        self.submit_source(path, JobSource::Bytes(bytes), ctx)
    }

    fn submit_source(
        &mut self,
        path: String,
        source: JobSource,
        ctx: egui::Context,
    ) -> PendingPreviewDecode {
        self.ensure_started();
        self.next_generation = self.next_generation.wrapping_add(1).max(1);
        let generation = self.next_generation;
        let cancel = Arc::new(AtomicBool::new(false));
        let job = PreviewDecodeJob {
            generation,
            path: path.clone(),
            source,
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
        {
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
        // Detach instead of joining (NO2-08): a decode already in flight
        // cannot be interrupted, and joining would hang shutdown on it.
        // The worker owns only Arc-shared state and its result send is
        // ignored once the receiver is gone.
        let _ = self.thread.take();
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
    let preview = if decoded.width() > MAX_PREVIEW_TEXTURE_DIM
        || decoded.height() > MAX_PREVIEW_TEXTURE_DIM
    {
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

type ThumbnailDecodeResult = (u64, String, Option<egui::ColorImage>);

struct ThumbnailJob {
    epoch: u64,
    path: String,
    source: JobSource,
    size_bytes: usize,
    ctx: egui::Context,
}

#[derive(Default)]
struct ThumbnailWorkerShared {
    epoch: u64,
    queue: VecDeque<ThumbnailJob>,
    queued_bytes: usize,
    shutdown: bool,
}

/// Bounded single-thread background thumbnail decoder for the image inventory cards.
struct ThumbnailWorker {
    shared: Arc<(Mutex<ThumbnailWorkerShared>, Condvar)>,
    result_tx: Sender<ThumbnailDecodeResult>,
    result_rx: Receiver<ThumbnailDecodeResult>,
    epoch: u64,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ThumbnailWorker {
    fn new() -> Self {
        let (result_tx, result_rx) = mpsc::channel();
        Self {
            shared: Arc::new((Mutex::new(ThumbnailWorkerShared::default()), Condvar::new())),
            result_tx,
            result_rx,
            epoch: 0,
            thread: None,
        }
    }

    fn ensure_started(&mut self) {
        if self.thread.is_some() {
            return;
        }
        let shared = Arc::clone(&self.shared);
        let tx = self.result_tx.clone();
        match std::thread::Builder::new()
            .name("nufolio-thumbs".into())
            .spawn(move || loop {
                let (job, current_epoch) = {
                    let (lock, cvar) = &*shared;
                    let mut state = match lock.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    while !state.shutdown && state.queue.is_empty() {
                        state = match cvar.wait(state) {
                            Ok(guard) => guard,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                    }
                    if state.shutdown {
                        return;
                    }
                    let popped = state.queue.pop_front();
                    if let Some(ref j) = popped {
                        state.queued_bytes = state.queued_bytes.saturating_sub(j.size_bytes);
                    }
                    (popped, state.epoch)
                };
                let Some(job) = job else {
                    continue;
                };
                if job.epoch != current_epoch {
                    continue;
                }
                let decoded = job
                    .source
                    .read(&job.path)
                    .ok()
                    .and_then(|bytes| decode_thumbnail_color_image(&bytes));
                let _ = tx.send((job.epoch, job.path, decoded));
                job.ctx.request_repaint();
            }) {
            Ok(handle) => self.thread = Some(handle),
            Err(err) => eprintln!("nufolio: failed to spawn thumbnail worker thread: {err}"),
        }
    }

    fn queued_bytes(&self) -> usize {
        let (lock, _) = &*self.shared;
        let state = match lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.queued_bytes
    }

    fn submit(&mut self, path: String, book: Arc<EpubBook>, size_bytes: usize, ctx: egui::Context) {
        self.submit_source(path, JobSource::Book(book), size_bytes, ctx)
    }

    #[cfg(test)]
    fn submit_bytes(&mut self, path: String, bytes: Vec<u8>, ctx: egui::Context) {
        let size = bytes.len();
        self.submit_source(path, JobSource::Bytes(bytes), size, ctx)
    }

    fn submit_source(
        &mut self,
        path: String,
        source: JobSource,
        size_bytes: usize,
        ctx: egui::Context,
    ) {
        self.ensure_started();
        let (lock, cvar) = &*self.shared;
        let mut state = match lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.queued_bytes = state.queued_bytes.saturating_add(size_bytes);
        state.queue.push_back(ThumbnailJob {
            epoch: self.epoch,
            path,
            source,
            size_bytes,
            ctx,
        });
        cvar.notify_one();
    }

    fn reset(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        let (lock, _) = &*self.shared;
        let mut state = match lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.epoch = self.epoch;
        state.queue.clear();
        state.queued_bytes = 0;
    }
}

impl Drop for ThumbnailWorker {
    fn drop(&mut self) {
        {
            let (lock, cvar) = &*self.shared;
            let mut state = match lock.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            state.shutdown = true;
            state.queue.clear();
            state.queued_bytes = 0;
            cvar.notify_all();
        }
        // Detach instead of joining (NO2-08), see PreviewDecodeWorker.
        let _ = self.thread.take();
    }
}

fn decode_thumbnail_color_image(bytes: &[u8]) -> Option<egui::ColorImage> {
    const MAX_THUMB_DIM: u32 = 96;
    // Header-only dimension check first (NO2-08): reject pathological
    // dimensions before any pixel allocation, then decode under the
    // tighter thumbnail allocation cap.
    let mut probe = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    probe.limits(crate::cover::thumbnail_image_limits());
    let (width, height) = probe.into_dimensions().ok()?;
    if u64::from(width) * u64::from(height) > 8 * 1024 * 1024 {
        return None;
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.limits(crate::cover::thumbnail_image_limits());
    let decoded = reader.decode().ok()?;
    let thumb = if decoded.width() > MAX_THUMB_DIM || decoded.height() > MAX_THUMB_DIM {
        decoded.thumbnail(MAX_THUMB_DIM, MAX_THUMB_DIM)
    } else {
        decoded
    };
    let rgba = thumb.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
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
    thumb_textures: HashMap<String, Option<egui::TextureHandle>>,
    thumb_pending: HashSet<String>,
    thumb_worker: ThumbnailWorker,
    cached_images: Vec<ImageAsset>,
    cached_validation: Option<(u64, Vec<ValidationIssue>, Vec<String>)>,
    cached_opf_xml: Option<(u64, Result<String, String>)>,
    cached_metadata_tags: Option<(u64, i18n::Language, Vec<MetadataTagsRow>)>,
    cached_remove_warnings: CachedRemoveWarnings,
    pending_preview_decode: Option<PendingPreviewDecode>,
    preview_worker: PreviewDecodeWorker,
    header_buttons_w: f32,
    active_save: Option<ActiveSave>,
    active_open: Option<ActiveOpen>,
    active_inventory: Option<ActiveInventory>,
    inventory_refresh_pending: bool,
    pending_extra_instances: Vec<PathBuf>,
    pending_dropped_instances: usize,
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
            active_tab: EditorTab::MetadataTags,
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
            thumb_textures: HashMap::new(),
            thumb_pending: HashSet::new(),
            thumb_worker: ThumbnailWorker::new(),
            cached_images: Vec::new(),
            cached_validation: None,
            cached_opf_xml: None,
            cached_metadata_tags: None,
            cached_remove_warnings: None,
            pending_preview_decode: None,
            preview_worker: PreviewDecodeWorker::new(),
            header_buttons_w: 580.0,
            active_save: None,
            active_open: None,
            active_inventory: None,
            inventory_refresh_pending: false,
            pending_extra_instances: Vec::new(),
            pending_dropped_instances: 0,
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

    /// Requests an asynchronous image-inventory refresh (NO2-01). The
    /// scan (referencing documents + image headers) runs on a worker;
    /// results for a stale edit revision are discarded and re-requested.
    fn refresh_image_cache(&mut self) {
        let Some(book) = self.book.as_ref() else {
            self.cached_images.clear();
            return;
        };
        if self.active_inventory.is_some() {
            self.inventory_refresh_pending = true;
            return;
        }
        let revision = book.edit_revision();
        let snapshot = book.clone_without_undo();
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("nufolio-inventory".into())
            .spawn(move || {
                let (assets, warnings) = snapshot.list_images_with_warnings();
                let _ = tx.send((revision, assets, warnings));
            });
        match spawned {
            Ok(_) => {
                self.active_inventory = Some(ActiveInventory { rx });
            }
            Err(err) => {
                eprintln!("nufolio: failed to spawn inventory worker: {err}");
            }
        }
    }

    fn poll_active_inventory(&mut self, ctx: &egui::Context) {
        let Some(active) = self.active_inventory.as_ref() else {
            return;
        };
        match active.rx.try_recv() {
            Ok((revision, assets, warnings)) => {
                self.active_inventory = None;
                let current_revision = self.book.as_ref().map(EpubBook::edit_revision);
                if current_revision == Some(revision) && !self.inventory_refresh_pending {
                    self.cached_images = assets;
                    let live: HashSet<String> = self
                        .cached_images
                        .iter()
                        .map(|a| a.archive_path.clone())
                        .collect();
                    self.thumb_textures.retain(|path, _| live.contains(path));
                    self.thumb_worker.reset();
                    self.thumb_pending.clear();
                    for warning in warnings {
                        let msg = warning.localize(self.lang.tr());
                        self.push_log(LogKind::Warning, msg);
                    }
                    if self
                        .selected_image_path
                        .as_deref()
                        .is_some_and(|sel| !live.contains(sel))
                    {
                        self.selected_image_path = self
                            .cached_images
                            .iter()
                            .find(|i| i.is_cover)
                            .or_else(|| self.cached_images.first())
                            .map(|i| i.archive_path.clone());
                        self.cover_texture = None;
                        self.failed_preview_path = None;
                        self.clear_pending_preview_decode();
                    }
                } else {
                    // Stale result: book changed while scanning.
                    self.inventory_refresh_pending = false;
                    self.refresh_image_cache();
                }
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            Err(TryRecvError::Disconnected) => {
                self.active_inventory = None;
                self.inventory_refresh_pending = false;
            }
        }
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
        } else if self.active_open.is_some() {
            Some(TopModal::Opening)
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
            || self.active_open.is_some()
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
        self.cached_metadata_tags = None;
        self.cached_remove_warnings = None;
        self.clear_pending_preview_decode();
        self.thumb_textures.clear();
        self.thumb_pending.clear();
        self.thumb_worker.reset();
        self.active_tab = EditorTab::MetadataTags;
    }

    /// Extra instances from a multi-file launch, spawned only after the
    /// first book opens successfully (NO2-07).
    pub fn set_pending_extra_instances(&mut self, extra: Vec<PathBuf>) {
        self.pending_extra_instances = extra;
    }

    /// Extra argv files dropped by the instance cap (NO2-07); logged once
    /// the first book is open so the warning lands in the visible log.
    pub fn set_pending_dropped_instances(&mut self, dropped: usize) {
        self.pending_dropped_instances = dropped;
    }

    fn log_instances_capped(&mut self, dropped: usize) {
        if dropped > 0 {
            let tr = self.lang.tr();
            self.push_log(
                LogKind::Warning,
                i18n::fill(tr.log_instances_capped, &[("count", &dropped.to_string())]),
            );
        }
    }

    pub fn open_epub_path(&mut self, path: &Path) {
        let extra = std::mem::take(&mut self.pending_extra_instances);
        self.start_open(path.to_path_buf(), extra, None);
    }

    fn start_open(
        &mut self,
        path: PathBuf,
        extra_instances: Vec<PathBuf>,
        ctx: Option<egui::Context>,
    ) {
        if self.active_open.is_some() || self.active_save.is_some() {
            return;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("book.epub")
            .to_string();
        self.push_log(
            LogKind::Info,
            i18n::fill(self.lang.tr().log_opening, &[("name", &name)]),
        );
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_path = path.clone();
        let (tx, rx) = mpsc::channel();
        let handle = match std::thread::Builder::new()
            .name("nufolio-open".into())
            .spawn(move || {
                let result = EpubBook::open(&worker_path).and_then(|book| {
                    if worker_cancel.load(Ordering::Relaxed) {
                        return Err(EpubError::Cancelled);
                    }
                    let (images, warnings) = book.list_images_with_warnings();
                    if worker_cancel.load(Ordering::Relaxed) {
                        return Err(EpubError::Cancelled);
                    }
                    Ok((book, images, warnings))
                });
                let _ = tx.send(result);
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
            }) {
            Ok(h) => h,
            Err(err) => {
                let tr = self.lang.tr();
                self.push_log(
                    LogKind::Error,
                    i18n::fill(tr.log_open_failed, &[("err", &err.to_string())]),
                );
                return;
            }
        };
        self.active_open = Some(ActiveOpen {
            path,
            extra_instances,
            cancel,
            rx,
            thread: Some(handle),
        });
    }

    fn poll_active_open(&mut self, ctx: &egui::Context) {
        let Some(active) = self.active_open.as_ref() else {
            return;
        };
        match active.rx.try_recv() {
            Ok(Ok((book, images, inventory_warnings))) => {
                let finished = self.active_open.take().expect("checked above");
                let path = finished.path.clone();
                let extra = finished.extra_instances.clone();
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
                let book_warnings: Vec<String> = book
                    .warnings()
                    .iter()
                    .map(|w| w.localize(self.lang.tr()))
                    .collect();
                self.book = Some(book);
                self.cached_images = images;
                self.cached_validation = None;
                self.cached_opf_xml = None;
                self.cached_metadata_tags = None;
                self.push_log(LogKind::Info, msg);
                for warning in book_warnings {
                    self.push_log(LogKind::Warning, warning);
                }
                for warning in inventory_warnings {
                    let msg = warning.localize(self.lang.tr());
                    self.push_log(LogKind::Warning, msg);
                }
                // NO2-07: extras spawn only after the first book opened.
                if !extra.is_empty() {
                    self.spawn_extra_instances(&extra);
                }
            }
            Ok(Err(err)) => {
                self.active_open = None;
                if matches!(err, EpubError::Cancelled) {
                    self.push_log(LogKind::Info, err.localize(self.lang.tr()));
                } else {
                    self.push_log(
                        LogKind::Error,
                        i18n::fill(
                            self.lang.tr().log_open_failed,
                            &[("err", &err.localize(self.lang.tr()))],
                        ),
                    );
                }
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            Err(TryRecvError::Disconnected) => {
                self.active_open = None;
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
            PendingBookAction::OpenPath(path, extra) => {
                self.start_open(path, extra, Some(ctx.clone()))
            }
            PendingBookAction::PickOpen => self.pick_open_file(ctx),
            PendingBookAction::CloseBook => {
                self.book = None;
                self.selected_image_path = None;
                self.cover_texture = None;
                self.failed_preview_path = None;
                self.cached_images.clear();
                self.cached_validation = None;
                self.cached_opf_xml = None;
                self.cached_metadata_tags = None;
                self.reset_transient_book_state();
                self.push_log(LogKind::Info, self.lang.tr().log_closed);
            }
            PendingBookAction::CloseWindow => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn pick_open_file(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("EPUB eBook", &["epub"])
            .pick_file()
        {
            self.start_open(path, Vec::new(), Some(ctx.clone()));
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
        let mut book_clone = book.clone_without_undo();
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
        let handle = match std::thread::Builder::new()
            .name("nufolio-save".into())
            .spawn(move || {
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
            }) {
            Ok(h) => h,
            Err(err) => {
                let tr = self.lang.tr();
                self.push_log(
                    LogKind::Error,
                    i18n::fill(tr.log_save_failed, &[("err", &err.to_string())]),
                );
                return;
            }
        };
        self.active_save = Some(ActiveSave {
            progress,
            rx,
            thread: Some(handle),
        });
    }

    fn poll_active_save(&mut self, ctx: &egui::Context) {
        let Some(active) = self.active_save.as_ref() else {
            return;
        };
        match active.rx.try_recv() {
            Ok(Ok((saved_book, report))) => {
                if let Some(mut finished) = self.active_save.take() {
                    finished.take_and_join();
                }
                let close_after = self.close_requested_while_saving;
                self.close_requested_while_saving = false;
                self.active_edit_field = None;
                self.book = Some(saved_book);
                self.cached_validation = None;
                self.cached_opf_xml = None;
                self.cached_metadata_tags = None;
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
                if let Some(mut finished) = self.active_save.take() {
                    finished.take_and_join();
                }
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
                if let Some(mut finished) = self.active_save.take() {
                    finished.take_and_join();
                }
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
        self.cached_metadata_tags = None;
        self.cached_remove_warnings = None;
        self.refresh_image_cache();
        // Inventory refresh is async (NO2-01); selection validity is
        // checked against the book itself, and poll_active_inventory
        // re-selects once fresh assets land.
        let selected_valid = self.selected_image_path.as_deref().is_some_and(|sel| {
            self.book
                .as_ref()
                .is_some_and(|book| book.contains_entry(sel))
        });
        if !selected_valid {
            self.selected_image_path = None;
            self.cover_texture = None;
            self.failed_preview_path = None;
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
                    let selected =
                        book.opf().manifest.iter().find(|i| i.id == id).map(|item| {
                            crate::types::resolve_opf_href(book.opf_path(), &item.href)
                        });
                    if let Some(selected) = selected {
                        self.clear_pending_preview_decode();
                        self.selected_image_path = Some(selected);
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
        while let Ok((generation, path, decode_result)) = self.preview_worker.result_rx.try_recv() {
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
        // NO2-01: hand the worker an entry handle (shared book
        // snapshot); decompression happens off the UI thread.
        let Some(book) = self.book.as_ref() else {
            return;
        };
        if !book.contains_entry(&path) {
            self.cover_texture = None;
            self.failed_preview_path = Some(path);
            return;
        }
        let snapshot = Arc::new(book.clone_without_undo());
        self.clear_pending_preview_decode();
        self.pending_preview_decode = Some(self.preview_worker.submit(path, snapshot, ctx.clone()));
    }

    fn poll_thumbnails(&mut self, ctx: &egui::Context) {
        while let Ok((epoch, path, decoded)) = self.thumb_worker.result_rx.try_recv() {
            if epoch != self.thumb_worker.epoch {
                continue;
            }
            self.thumb_pending.remove(&path);
            if !self.cached_images.iter().any(|a| a.archive_path == path) {
                continue;
            }
            let tex = decoded.map(|img| {
                ctx.load_texture(format!("thumb_{path}"), img, egui::TextureOptions::LINEAR)
            });
            self.thumb_textures.insert(path, tex);
        }
    }

    fn ensure_thumbnails(&mut self, ctx: &egui::Context) {
        self.poll_thumbnails(ctx);
        if self.book.is_none() || self.cached_images.is_empty() {
            return;
        }
        // Bound both in-flight jobs/bytes and total cached GPU textures so
        // image-heavy archives cannot exhaust RAM or VRAM (AUD-03).
        const MAX_IN_FLIGHT: usize = 12;
        const MAX_THUMB_QUEUE_BYTES: usize = 32 * 1024 * 1024;
        const MAX_THUMB_TEXTURES: usize = 256;
        let gpu_textures = self.thumb_textures.values().filter(|v| v.is_some()).count();
        if self.thumb_pending.len() >= MAX_IN_FLIGHT || gpu_textures >= MAX_THUMB_TEXTURES {
            return;
        }
        let mut to_queue = Vec::new();
        let mut queued_bytes = self.thumb_worker.queued_bytes();
        let remaining_slots = MAX_THUMB_TEXTURES.saturating_sub(gpu_textures);
        for asset in &self.cached_images {
            if self.thumb_textures.contains_key(&asset.archive_path)
                || self.thumb_pending.contains(&asset.archive_path)
            {
                continue;
            }
            let lower = asset.archive_path.to_ascii_lowercase();
            let is_svg = lower.ends_with(".svg")
                || lower.ends_with(".svgz")
                || asset.media_type.eq_ignore_ascii_case("image/svg+xml");
            if is_svg {
                self.thumb_textures.insert(asset.archive_path.clone(), None);
                continue;
            }
            if (!to_queue.is_empty() || queued_bytes > 0)
                && queued_bytes.saturating_add(asset.size_bytes) > MAX_THUMB_QUEUE_BYTES
            {
                break;
            }
            queued_bytes = queued_bytes.saturating_add(asset.size_bytes);
            to_queue.push(asset.archive_path.clone());
            if self.thumb_pending.len() + to_queue.len() >= MAX_IN_FLIGHT
                || to_queue.len() >= remaining_slots
            {
                break;
            }
        }
        if to_queue.is_empty() {
            return;
        }
        // NO2-01: workers receive entry handles into one shared book
        // snapshot and decompress off the UI thread.
        let Some(book) = self.book.as_ref() else {
            return;
        };
        let snapshot = Arc::new(book.clone_without_undo());
        let sizes: std::collections::HashMap<&str, usize> = self
            .cached_images
            .iter()
            .map(|a| (a.archive_path.as_str(), a.size_bytes))
            .collect();
        for path in to_queue {
            let size = sizes.get(path.as_str()).copied().unwrap_or(0);
            self.thumb_pending.insert(path.clone());
            self.thumb_worker
                .submit(path, Arc::clone(&snapshot), size, ctx.clone());
        }
    }

    fn spawn_extra_instances(&mut self, extra: &[PathBuf]) {
        let dropped = std::mem::take(&mut self.pending_dropped_instances);
        self.log_instances_capped(dropped);
        for (path, err) in crate::open_instances::spawn_instances(extra) {
            let tr = self.lang.tr();
            self.push_log(
                LogKind::Error,
                i18n::fill(
                    tr.log_open_failed,
                    &[("err", &format!("{}: {err}", path.display()))],
                ),
            );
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
        if dropped.is_empty() {
            return;
        }
        let epubs: Vec<PathBuf> = dropped
            .into_iter()
            .filter(|p| crate::open_instances::is_epub_path(p))
            .collect();
        let (first, extra, dropped) = crate::open_instances::plan_capped(epubs, false);
        self.log_instances_capped(dropped);
        if let Some(first) = first {
            // NO2-07: extras spawn after the first book opens and the
            // unsaved-changes guard passes, not before.
            self.request_action(PendingBookAction::OpenPath(first, extra), ctx);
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
        let palette = WorkspacePalette::from_dark(self.prefs.theme.is_dark());
        ui.centered_and_justified(|ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                draw_icon(ui, self.icons.as_ref().map(|i| &i.book), 36.0);
                ui.add_space(12.0);
                ui.label(bold_text(tr.heading_drop_epub, 18.0, palette.ink));
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(tr.drop_hint)
                        .size(13.0)
                        .color(palette.muted),
                );
                ui.add_space(18.0);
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
                    self.pick_open_file(ui.ctx());
                }
            });
        });
    }

    fn render_cover_panel(&mut self, ui: &mut egui::Ui) {
        let tr = self.lang.tr();
        let palette = WorkspacePalette::from_dark(self.prefs.theme.is_dark());
        let mut set_cover_req: Option<(String, String)> = None;
        let mut select_req: Option<String> = None;
        let mut remove_req: Option<String> = None;

        egui::Frame::NONE
            .fill(palette.bg)
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                let inner_w = ui.available_width();
                // Header row: bold title left, crisp outlined "+ Add image" right.
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(bold_text(tr.heading_cover_images, 15.5, palette.ink))
                            .truncate(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let add_style = OutlineButtonStyle {
                            height: 34.0,
                            pad_x: 12.0,
                            bg: palette.bg,
                            hover_bg: palette.hover_bg,
                            border: palette.btn_border,
                            hover_border: palette.ink,
                            fg: palette.ink,
                            enabled: true,
                        };
                        if workspace_outline_button(
                            ui,
                            tr.btn_add_image,
                            add_style,
                            Some(paint_image_plus_icon),
                        )
                        .clicked()
                        {
                            self.pick_add_image();
                        }
                    });
                });
                ui.add_space(10.0);
                paint_hairline_h(ui, palette.divider);
                ui.add_space(16.0);

                // Primary cover preview framed cleanly with centered caption underneath.
                let avail_h = ui.available_height();
                let preview_max_w = (inner_w - 40.0).clamp(160.0, 260.0);
                let preview_max_h = (avail_h * 0.54).clamp(140.0, 340.0);
                let selected_asset = self
                    .selected_image_path
                    .as_deref()
                    .and_then(|sel| self.cached_images.iter().find(|a| a.archive_path == sel));

                ui.vertical_centered(|ui| {
                    let frame_rect_min_h = preview_max_h.min(260.0);
                    if let Some((_, tex)) = &self.cover_texture {
                        let nat = tex.resolution_vec2();
                        let sized = egui::load::SizedTexture::new(tex.id(), nat);
                        let frame_stroke = egui::Stroke::new(1.0_f32, palette.ink);
                        egui::Frame::NONE
                            .fill(palette.subtle_bg)
                            .stroke(frame_stroke)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Image::from_texture(sized)
                                        .max_size(egui::vec2(preview_max_w, preview_max_h))
                                        .maintain_aspect_ratio(true)
                                        .alt_text(tr.label_cover_preview),
                                );
                            });
                    } else if self.pending_preview_decode.is_some() {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(preview_max_w.min(220.0), frame_rect_min_h),
                            egui::Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(rect, egui::CornerRadius::ZERO, palette.subtle_bg);
                        ui.painter().rect_stroke(
                            rect,
                            egui::CornerRadius::ZERO,
                            egui::Stroke::new(1.0_f32, palette.card_border),
                            egui::StrokeKind::Inside,
                        );
                        ui.put(rect, egui::Spinner::new());
                    } else {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(preview_max_w.min(220.0), frame_rect_min_h),
                            egui::Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(rect, egui::CornerRadius::ZERO, palette.subtle_bg);
                        ui.painter().rect_stroke(
                            rect,
                            egui::CornerRadius::ZERO,
                            egui::Stroke::new(1.0_f32, palette.card_border),
                            egui::StrokeKind::Inside,
                        );
                        let icon_rect = egui::Rect::from_center_size(
                            rect.center() - egui::vec2(0.0, 12.0),
                            egui::vec2(32.0, 32.0),
                        );
                        paint_file_image_icon(ui.painter(), icon_rect, palette.muted);
                        let hint = selected_asset
                            .map(|a| a.media_type.as_str())
                            .unwrap_or(tr.label_no_image);
                        let g = ui.painter().layout_no_wrap(
                            hint.to_string(),
                            egui::FontId::monospace(11.0),
                            palette.muted,
                        );
                        ui.painter().galley(
                            egui::pos2(
                                rect.center().x - g.size().x * 0.5,
                                icon_rect.bottom() + 8.0,
                            ),
                            g,
                            palette.muted,
                        );
                    }

                    if let Some(asset) = selected_asset {
                        ui.add_space(10.0);
                        let status_label = if asset.is_cover {
                            tr.label_cover_badge
                                .trim()
                                .trim_start_matches('[')
                                .trim_end_matches(']')
                        } else if asset.is_orphan {
                            tr.label_orphan_badge
                                .trim()
                                .trim_start_matches('[')
                                .trim_end_matches(']')
                        } else {
                            tr.label_cover_preview
                        };
                        let dims = asset
                            .dimensions
                            .map(|(w, h)| format!("{w}\u{d7}{h} px"))
                            .unwrap_or_else(|| asset.media_type.clone());
                        ui.label(bold_text(
                            format!("{status_label} \u{b7} {dims}"),
                            12.0,
                            palette.ink,
                        ));
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{} \u{b7} {}",
                                    asset.archive_path,
                                    format_bytes(asset.size_bytes as u64)
                                ))
                                .monospace()
                                .size(11.0)
                                .color(palette.muted),
                            )
                            .wrap(),
                        );
                    }
                });

                ui.add_space(14.0);
                paint_hairline_h(ui, palette.divider);
                ui.add_space(12.0);

                // Section header row above the image cards.
                ui.horizontal(|ui| {
                    let section_title = tr.heading_cover_images.to_uppercase();
                    ui.add(
                        egui::Label::new(bold_text(section_title, 11.0, palette.ink)).truncate(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{}", self.cached_images.len()))
                                .monospace()
                                .size(11.5)
                                .color(palette.muted),
                        );
                    });
                });
                ui.add_space(8.0);

                // Scrollable bordered image cards with real thumbnails.
                // Virtualized (NO2-04): cards are a fixed 62px + 8px
                // spacing, so only the visible range is laid out/painted
                // however many images the book has.
                let list_max_h = (ui.available_height() - 2.0).max(80.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                let image_count = self.cached_images.len();
                egui::ScrollArea::vertical()
                    .id_salt("image_list_scroll")
                    .max_height(list_max_h)
                    .show_rows(ui, 62.0, image_count, |ui, range| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let card_w = ui.available_width();
                        for idx in range {
                            let asset = &self.cached_images[idx];
                            let selected = self.selected_image_path.as_deref()
                                == Some(asset.archive_path.as_str());
                            let card_bg = if selected {
                                palette.active_bg
                            } else {
                                palette.bg
                            };
                            let card_border = if selected {
                                palette.active_bg
                            } else {
                                palette.card_border
                            };
                            let primary_fg = if selected {
                                palette.active_fg
                            } else {
                                palette.ink
                            };
                            let secondary_fg = if selected {
                                palette.active_muted
                            } else {
                                palette.muted
                            };
                            let card_btn_border = if selected {
                                palette.active_fg
                            } else {
                                palette.btn_border
                            };
                            let card_btn_hover_bg = if selected {
                                palette.active_hover_bg
                            } else {
                                palette.hover_bg
                            };

                            let card_h = 62.0;
                            let (card_rect, _) = ui.allocate_exact_size(
                                egui::vec2(card_w, card_h),
                                egui::Sense::hover(),
                            );
                            let card_hovered = ui.rect_contains_pointer(card_rect);
                            let border_color = if !selected && card_hovered {
                                palette.ink
                            } else {
                                card_border
                            };
                            ui.painter()
                                .rect_filled(card_rect, egui::CornerRadius::ZERO, card_bg);
                            ui.painter().rect_stroke(
                                card_rect,
                                egui::CornerRadius::ZERO,
                                egui::Stroke::new(1.0_f32, border_color),
                                egui::StrokeKind::Inside,
                            );

                            let file_name = asset
                                .archive_path
                                .rsplit('/')
                                .next()
                                .unwrap_or(asset.archive_path.as_str());
                            let badge = if asset.is_cover {
                                tr.label_cover_badge
                            } else if asset.is_orphan {
                                tr.label_orphan_badge
                            } else {
                                ""
                            };
                            let dims_short = asset
                                .dimensions
                                .map(|(w, h)| format!(" \u{b7} {w}\u{d7}{h}"))
                                .unwrap_or_default();
                            let meta_line = format!(
                                "{badge}{}{dims_short}",
                                format_bytes(asset.size_bytes as u64)
                            );

                            // Measure right-side action cluster width first.
                            let remove_size = 30.0;
                            let btn_gap = 6.0;
                            let right_pad = 10.0;
                            let set_cover_w = if asset.is_cover {
                                28.0
                            } else {
                                let font_id = egui::FontId::new(
                                    11.5,
                                    egui::FontFamily::Name("BitterBold".into()),
                                );
                                let g = ui.painter().layout_no_wrap(
                                    tr.btn_set_cover.to_string(),
                                    font_id,
                                    primary_fg,
                                );
                                (g.size().x + 18.0).ceil().min(card_w * 0.44)
                            };
                            let right_cluster_w = set_cover_w + btn_gap + remove_size + right_pad;

                            // Left clickable region (thumbnail + filename + metadata).
                            let left_rect = egui::Rect::from_min_max(
                                card_rect.min,
                                egui::pos2(
                                    (card_rect.right() - right_cluster_w - 4.0)
                                        .max(card_rect.left() + 60.0),
                                    card_rect.bottom(),
                                ),
                            );
                            let select_id =
                                ui.scope_id().with(("img_card_select", &asset.archive_path));
                            let select_resp =
                                ui.interact(left_rect, select_id, egui::Sense::click());
                            if select_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let a11y_sel = asset.archive_path.clone();
                            select_resp.widget_info(move || {
                                egui::WidgetInfo::labeled(
                                    egui::accesskit::Role::Button,
                                    true,
                                    a11y_sel.clone(),
                                )
                            });
                            if select_resp
                                .on_hover_text(asset.archive_path.as_str())
                                .clicked()
                            {
                                select_req = Some(asset.archive_path.clone());
                            }

                            // Thumbnail inside card.
                            let thumb_rect = egui::Rect::from_min_size(
                                egui::pos2(card_rect.left() + 10.0, card_rect.center().y - 22.0),
                                egui::vec2(36.0, 44.0),
                            );
                            ui.painter().rect_filled(
                                thumb_rect,
                                egui::CornerRadius::ZERO,
                                egui::Color32::WHITE,
                            );
                            if let Some(Some(tex)) = self.thumb_textures.get(&asset.archive_path) {
                                let nat = tex.resolution_vec2();
                                let aspect = if nat.y > 0.0 { nat.x / nat.y } else { 1.0 };
                                let box_aspect = thumb_rect.width() / thumb_rect.height();
                                let draw_size = if aspect > box_aspect {
                                    egui::vec2(thumb_rect.width(), thumb_rect.width() / aspect)
                                } else {
                                    egui::vec2(thumb_rect.height() * aspect, thumb_rect.height())
                                };
                                let img_rect =
                                    egui::Rect::from_center_size(thumb_rect.center(), draw_size);
                                let uv = egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                );
                                ui.painter()
                                    .image(tex.id(), img_rect, uv, egui::Color32::WHITE);
                            } else {
                                paint_file_image_icon(
                                    ui.painter(),
                                    thumb_rect.shrink(6.0),
                                    egui::Color32::from_gray(96),
                                );
                            }
                            ui.painter().rect_stroke(
                                thumb_rect,
                                egui::CornerRadius::ZERO,
                                egui::Stroke::new(
                                    1.0_f32,
                                    if selected {
                                        palette.active_muted
                                    } else {
                                        palette.card_border
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );

                            // Filename and metadata lines clipped to the text region.
                            let text_left = thumb_rect.right() + 10.0;
                            let text_right = (left_rect.right() - 4.0).max(text_left + 10.0);
                            let text_w = (text_right - text_left).max(10.0);
                            let mut name_job = egui::text::LayoutJob::single_section(
                                file_name.to_string(),
                                egui::TextFormat {
                                    font_id: egui::FontId::new(
                                        12.0,
                                        egui::FontFamily::Name("BitterBold".into()),
                                    ),
                                    color: primary_fg,
                                    ..Default::default()
                                },
                            );
                            name_job.wrap = egui::text::TextWrapping {
                                max_width: text_w,
                                max_rows: 1,
                                break_anywhere: true,
                                overflow_character: Some('\u{2026}'),
                            };
                            let name_galley = ui.painter().layout_job(name_job);
                            ui.painter().galley(
                                egui::pos2(text_left, card_rect.center().y - 16.0),
                                name_galley,
                                primary_fg,
                            );

                            let mut meta_job = egui::text::LayoutJob::single_section(
                                meta_line,
                                egui::TextFormat {
                                    font_id: egui::FontId::monospace(10.5),
                                    color: secondary_fg,
                                    ..Default::default()
                                },
                            );
                            meta_job.wrap = egui::text::TextWrapping {
                                max_width: text_w,
                                max_rows: 1,
                                break_anywhere: true,
                                overflow_character: Some('\u{2026}'),
                            };
                            let meta_galley = ui.painter().layout_job(meta_job);
                            ui.painter().galley(
                                egui::pos2(text_left, card_rect.center().y + 3.0),
                                meta_galley,
                                secondary_fg,
                            );

                            // Right-side actions: Set Cover / Check + Trash icon button.
                            let remove_rect = egui::Rect::from_min_size(
                                egui::pos2(
                                    card_rect.right() - right_pad - remove_size,
                                    card_rect.center().y - remove_size * 0.5,
                                ),
                                egui::vec2(remove_size, remove_size),
                            );
                            let remove_resp = ui.interact(
                                remove_rect,
                                ui.scope_id().with(("img_remove", &asset.archive_path)),
                                egui::Sense::click(),
                            );
                            let rem_hovered = remove_resp.hovered();
                            ui.painter().rect_filled(
                                remove_rect,
                                egui::CornerRadius::ZERO,
                                if rem_hovered {
                                    card_btn_hover_bg
                                } else {
                                    card_bg
                                },
                            );
                            ui.painter().rect_stroke(
                                remove_rect,
                                egui::CornerRadius::ZERO,
                                egui::Stroke::new(
                                    1.0_f32,
                                    if rem_hovered {
                                        primary_fg
                                    } else {
                                        card_btn_border
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            paint_trash_icon(ui.painter(), remove_rect.shrink(7.0), primary_fg);
                            if rem_hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let remove_a11y = format!("{}: {}", tr.btn_remove, asset.archive_path);
                            let remove_a11y_clone = remove_a11y.clone();
                            remove_resp.widget_info(move || {
                                egui::WidgetInfo::labeled(
                                    egui::accesskit::Role::Button,
                                    true,
                                    remove_a11y_clone.clone(),
                                )
                            });
                            if remove_resp.on_hover_text(remove_a11y).clicked() {
                                remove_req = Some(asset.archive_path.clone());
                            }

                            if asset.is_cover {
                                let check_rect = egui::Rect::from_center_size(
                                    egui::pos2(
                                        remove_rect.left() - btn_gap - 14.0,
                                        card_rect.center().y,
                                    ),
                                    egui::vec2(16.0, 16.0),
                                );
                                paint_check_icon(ui.painter(), check_rect, primary_fg);
                            } else {
                                let sc_rect = egui::Rect::from_min_size(
                                    egui::pos2(
                                        remove_rect.left() - btn_gap - set_cover_w,
                                        card_rect.center().y - remove_size * 0.5,
                                    ),
                                    egui::vec2(set_cover_w, remove_size),
                                );
                                let sc_resp = ui.interact(
                                    sc_rect,
                                    ui.scope_id().with(("img_set_cover", &asset.archive_path)),
                                    egui::Sense::click(),
                                );
                                let sc_hovered = sc_resp.hovered();
                                ui.painter().rect_filled(
                                    sc_rect,
                                    egui::CornerRadius::ZERO,
                                    if sc_hovered {
                                        card_btn_hover_bg
                                    } else {
                                        card_bg
                                    },
                                );
                                ui.painter().rect_stroke(
                                    sc_rect,
                                    egui::CornerRadius::ZERO,
                                    egui::Stroke::new(
                                        1.0_f32,
                                        if sc_hovered {
                                            primary_fg
                                        } else {
                                            card_btn_border
                                        },
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                                let mut sc_job = egui::text::LayoutJob::single_section(
                                    tr.btn_set_cover.to_string(),
                                    egui::TextFormat {
                                        font_id: egui::FontId::new(
                                            11.5,
                                            egui::FontFamily::Name("BitterBold".into()),
                                        ),
                                        color: primary_fg,
                                        ..Default::default()
                                    },
                                );
                                sc_job.wrap = egui::text::TextWrapping {
                                    max_width: (sc_rect.width() - 10.0).max(10.0),
                                    max_rows: 1,
                                    break_anywhere: true,
                                    overflow_character: Some('\u{2026}'),
                                };
                                let sc_galley = ui.painter().layout_job(sc_job);
                                ui.painter().galley(
                                    egui::pos2(
                                        sc_rect.center().x - sc_galley.size().x * 0.5,
                                        sc_rect.center().y - sc_galley.size().y * 0.5,
                                    ),
                                    sc_galley,
                                    primary_fg,
                                );
                                if sc_hovered {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let sc_a11y =
                                    format!("{}: {}", tr.btn_set_cover, asset.archive_path);
                                let sc_a11y_clone = sc_a11y.clone();
                                sc_resp.widget_info(move || {
                                    egui::WidgetInfo::labeled(
                                        egui::accesskit::Role::Button,
                                        true,
                                        sc_a11y_clone.clone(),
                                    )
                                });
                                if sc_resp.on_hover_text(sc_a11y).clicked() {
                                    set_cover_req =
                                        Some((asset.id.clone(), asset.archive_path.clone()));
                                }
                            }
                        }
                    });
            });

        if let Some(path) = select_req {
            self.selected_image_path = Some(path);
        }
        if let Some(path) = remove_req {
            self.pending_remove_image = Some(path);
        }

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
        let palette = WorkspacePalette::from_dark(self.prefs.theme.is_dark());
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
        let tag_count = self
            .book
            .as_ref()
            .map(|b| b.opf().metadata.len())
            .unwrap_or(0);
        let has_dc_identifier = self.book.as_ref().is_some_and(|b| {
            b.opf()
                .metadata
                .iter()
                .any(|m| m.kind == MetaKind::DublinCore && m.name == "dc:identifier")
        });

        egui::Frame::NONE
            .fill(palette.bg)
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                // Segmented tab control + ghost "Close book" action.
                let prev_tab = self.active_tab;
                ui.horizontal(|ui| {
                    egui::Frame::NONE
                        .fill(palette.tab_track_bg)
                        .stroke(egui::Stroke::new(1.0_f32, palette.card_border))
                        .inner_margin(egui::Margin::same(3))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let tags_label = format!("{} ({tag_count})", tr.tab_metadata_tags);
                            for (tab, label) in [
                                (EditorTab::MetadataTags, tags_label),
                                (EditorTab::OpfXml, tr.tab_opf_xml.to_string()),
                            ] {
                                let active = self.active_tab == tab;
                                let fg = if active {
                                    palette.active_fg
                                } else {
                                    palette.muted
                                };
                                let fill = if active {
                                    palette.active_bg
                                } else {
                                    egui::Color32::TRANSPARENT
                                };
                                let font_id = egui::FontId::new(
                                    12.0,
                                    egui::FontFamily::Name("BitterBold".into()),
                                );
                                let g = ui
                                    .painter()
                                    .layout_no_wrap(label.clone(), font_id.clone(), fg);
                                let size = egui::vec2(g.size().x + 24.0, 30.0);
                                let (rect, resp) =
                                    ui.allocate_exact_size(size, egui::Sense::click());
                                let hovered = resp.hovered();
                                let draw_fg = if !active && hovered {
                                    palette.ink
                                } else {
                                    fg
                                };
                                ui.painter()
                                    .rect_filled(rect, egui::CornerRadius::ZERO, fill);
                                let dg = ui.painter().layout_no_wrap(
                                    label.clone(),
                                    font_id,
                                    draw_fg,
                                );
                                ui.painter().galley(
                                    egui::pos2(
                                        rect.center().x - dg.size().x * 0.5,
                                        rect.center().y - dg.size().y * 0.5,
                                    ),
                                    dg,
                                    draw_fg,
                                );
                                if hovered {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let a11y_label = label.clone();
                                resp.widget_info(move || {
                                    egui::WidgetInfo::selected(
                                        egui::accesskit::Role::Tab,
                                        true,
                                        active,
                                        a11y_label.clone(),
                                    )
                                });
                                if resp.clicked() {
                                    self.active_tab = tab;
                                }
                            }
                        });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if workspace_ghost_button(
                            ui,
                            tr.btn_close_book,
                            palette.muted,
                            palette.ink,
                        )
                        .clicked()
                        {
                            close_book_clicked = true;
                        }
                    });
                });
                if self.active_tab != prev_tab {
                    self.active_edit_field = None;
                }

                ui.add_space(10.0);
                paint_hairline_h(ui, palette.divider);
                ui.add_space(10.0);

                // Live pre-save validation bar.
                if let Some((_, issues, flatten)) = &self.cached_validation {
                    if issues.is_empty() && flatten.is_empty() {
                        ui.horizontal(|ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                            paint_check_circle_icon(ui.painter(), icon_rect, palette.ok_green);
                            ui.add_space(4.0);
                            ui.label(bold_text(tr.validation_ok, 12.0, palette.ok_green));
                        });
                    } else {
                        if !issues.is_empty() {
                            ui.horizontal(|ui| {
                                let (icon_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(16.0, 16.0),
                                    egui::Sense::hover(),
                                );
                                paint_alert_triangle_icon(
                                    ui.painter(),
                                    icon_rect,
                                    palette.err_red,
                                );
                                ui.add_space(4.0);
                                ui.label(bold_text(
                                    format!("{} ({})", tr.heading_validation, issues.len()),
                                    12.0,
                                    palette.err_red,
                                ));
                            });
                            for issue in issues {
                                ui.horizontal_wrapped(|ui| {
                                    ui.add_space(22.0);
                                    ui.label(
                                        egui::RichText::new(issue.localize(tr))
                                            .size(12.0)
                                            .color(palette.err_red),
                                    );
                                    if matches!(
                                        issue,
                                        ValidationIssue::DanglingUniqueIdentifier { .. }
                                    ) && has_dc_identifier
                                    {
                                        let fix_style = OutlineButtonStyle {
                                            height: 24.0,
                                            pad_x: 8.0,
                                            bg: palette.bg,
                                            hover_bg: palette.hover_bg,
                                            border: palette.btn_border,
                                            hover_border: palette.ink,
                                            fg: palette.ink,
                                            enabled: true,
                                        };
                                        if workspace_outline_button(
                                            ui,
                                            tr.validation_fix,
                                            fix_style,
                                            None,
                                        )
                                        .clicked()
                                        {
                                            fix_unique_id_clicked = true;
                                        }
                                    }
                                });
                            }
                        }
                        for name in flatten {
                            ui.label(bold_text(
                                i18n::fill(tr.warn_nested_flatten, &[("name", name)]),
                                12.0,
                                palette.warn_amber,
                            ));
                        }
                    }
                    ui.add_space(10.0);
                    paint_hairline_h(ui, palette.divider);
                    ui.add_space(12.0);
                }

                match self.active_tab {
                    EditorTab::MetadataTags => {
                        let mut remove_idx: Option<usize> = None;
                        let mut move_req: Option<(usize, usize)> = None;
                        let mut text_change: Option<(usize, u64, String, bool)> = None;
                        let mut attr_change: Option<(usize, u64, String, String)> = None;
                        let mut attr_remove: Option<(usize, String)> = None;
                        let mut lost_focus = false;

                        ui.horizontal(|ui| {
                            let add_meta_style = OutlineButtonStyle {
                                height: 34.0,
                                pad_x: 12.0,
                                bg: palette.bg,
                                hover_bg: palette.hover_bg,
                                border: palette.btn_border,
                                hover_border: palette.ink,
                                fg: palette.ink,
                                enabled: true,
                            };
                            if workspace_outline_button(
                                ui,
                                tr.btn_add_metadata,
                                add_meta_style,
                                Some(paint_plus_icon),
                            )
                            .clicked()
                            {
                                self.add_meta_selected = 0;
                                self.add_meta_checked = [false; crate::types::META_PICKER_ITEMS];
                                self.add_meta_custom.clear();
                                self.scroll_meta_to_selected = false;
                                self.show_add_metadata = true;
                            }
                            ui.add_space(4.0);
                            let can_add_property = self.selected_entry_uid.is_some()
                                && self.book.as_ref().is_some_and(|b| {
                                    b.opf()
                                        .metadata
                                        .iter()
                                        .any(|e| Some(e.uid) == self.selected_entry_uid)
                                });
                            let add_prop_style = OutlineButtonStyle {
                                height: 34.0,
                                pad_x: 12.0,
                                bg: palette.bg,
                                hover_bg: palette.hover_bg,
                                border: if can_add_property {
                                    palette.btn_border
                                } else {
                                    palette.disabled_border
                                },
                                hover_border: palette.ink,
                                fg: if can_add_property {
                                    palette.ink
                                } else {
                                    palette.disabled_fg
                                },
                                enabled: can_add_property,
                            };
                            if workspace_outline_button(
                                ui,
                                tr.btn_add_property,
                                add_prop_style,
                                Some(paint_plus_icon),
                            )
                            .on_disabled_hover_text(format!(
                                "{} — {}",
                                tr.btn_add_property, tr.tab_metadata_tags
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
                        ui.add_space(12.0);

                        if let Some(book) = self.book.as_ref() {
                            let rev = book.edit_revision();
                            if self
                                .cached_metadata_tags
                                .as_ref()
                                .map(|(r, lang, _)| (*r, *lang))
                                != Some((rev, self.lang))
                            {
                                self.cached_metadata_tags =
                                    Some((rev, self.lang, build_metadata_tags_rows(book, tr)));
                            }
                        }
                        if let Some(cached_rows) = self.cached_metadata_tags.take() {
                            let total_rows = cached_rows.2.len();
                            egui::Frame::NONE
                                .fill(palette.bg)
                                .stroke(egui::Stroke::new(1.0_f32, palette.card_border))
                                .show(ui, |ui| {
                                    // Virtualized (NO2-04): row heights are
                                    // deterministic (see metadata_row_height),
                                    // so only rows intersecting the viewport
                                    // (plus a small margin) are rendered;
                                    // spacers preserve total scroll height.
                                    let row_heights: Vec<f32> = cached_rows
                                        .2
                                        .iter()
                                        .enumerate()
                                        .map(|(i, row)| metadata_row_height(i, row))
                                        .collect();
                                    egui::ScrollArea::vertical()
                                        .id_salt("metadata_tags_scroll")
                                        .auto_shrink([false, false])
                                        .show_viewport(ui, |ui, viewport| {
                                            ui.spacing_mut().item_spacing.y = 0.0;
                                            let total_h: f32 = row_heights.iter().sum();
                                            ui.set_height(total_h);
                                            let mut start = 0usize;
                                            let mut offset = 0.0f32;
                                            while start < row_heights.len()
                                                && offset + row_heights[start] < viewport.min.y
                                            {
                                                offset += row_heights[start];
                                                start += 1;
                                            }
                                            let mut end = start;
                                            let mut y = offset;
                                            while end < row_heights.len() && y < viewport.max.y {
                                                y += row_heights[end];
                                                end += 1;
                                            }
                                            let start = start.saturating_sub(2);
                                            let end = (end + 2).min(row_heights.len());
                                            let top_spacer: f32 =
                                                row_heights[..start].iter().sum();
                                            if top_spacer > 0.0 {
                                                ui.add_space(top_spacer);
                                            }
                                            for (idx, row) in cached_rows
                                                .2
                                                .iter()
                                                .enumerate()
                                                .skip(start)
                                                .take(end - start)
                                            {
                                                let MetadataTagsRow {
                                                    uid,
                                                    label,
                                                    raw_label,
                                                    value,
                                                    value_hint,
                                                    is_content,
                                                    attrs,
                                                } = row;
                                                if idx > 0 {
                                                    paint_hairline_h(ui, palette.divider);
                                                }
                                                ui.push_id(*uid, |ui| {
                                                    let bad_value_xml =
                                                        has_invalid_xml10_char(value);
                                                    egui::Frame::NONE
                                                        .fill(palette.bg)
                                                        .inner_margin(egui::Margin::symmetric(
                                                            12, 10,
                                                        ))
                                                        .show(ui, |ui| {
                                                            ui.spacing_mut().item_spacing.y = 8.0;
                                                            // Primary metadata row.
                                                            ui.horizontal(|ui| {
                                                                ui.spacing_mut().item_spacing.x =
                                                                    8.0;
                                                                let selected =
                                                                    self.selected_entry_uid
                                                                        == Some(*uid);
                                                                let label_w = 148.0;
                                                                let label_h = 34.0;
                                                                let (lrect, label_resp) = ui
                                                                    .allocate_exact_size(
                                                                        egui::vec2(
                                                                            label_w, label_h,
                                                                        ),
                                                                        egui::Sense::click(),
                                                                    );
                                                                let lhovered =
                                                                    label_resp.hovered();
                                                                if selected {
                                                                    ui.painter().rect_filled(
                                                                        lrect,
                                                                        egui::CornerRadius::ZERO,
                                                                        palette.active_bg,
                                                                    );
                                                                } else if lhovered {
                                                                    ui.painter().rect_filled(
                                                                        lrect,
                                                                        egui::CornerRadius::ZERO,
                                                                        palette.hover_bg,
                                                                    );
                                                                }
                                                                let lcolor = if selected {
                                                                    palette.active_fg
                                                                } else {
                                                                    palette.ink
                                                                };
                                                                let mut ljob =
                                                                    egui::text::LayoutJob::single_section(
                                                                        label.clone(),
                                                                        egui::TextFormat {
                                                                            font_id: egui::FontId::new(
                                                                                12.5,
                                                                                egui::FontFamily::Name(
                                                                                    "BitterBold".into(),
                                                                                ),
                                                                            ),
                                                                            color: lcolor,
                                                                            ..Default::default()
                                                                        },
                                                                    );
                                                                ljob.wrap =
                                                                    egui::text::TextWrapping {
                                                                        max_width: label_w - 12.0,
                                                                        max_rows: 1,
                                                                        break_anywhere: true,
                                                                        overflow_character: Some(
                                                                            '\u{2026}',
                                                                        ),
                                                                    };
                                                                let lgalley =
                                                                    ui.painter().layout_job(ljob);
                                                                ui.painter().galley(
                                                                    egui::pos2(
                                                                        lrect.left() + 6.0,
                                                                        lrect.center().y
                                                                            - lgalley.size().y
                                                                                * 0.5,
                                                                    ),
                                                                    lgalley,
                                                                    lcolor,
                                                                );
                                                                if lhovered {
                                                                    ui.ctx().set_cursor_icon(
                                                                        egui::CursorIcon::PointingHand,
                                                                    );
                                                                }
                                                                let label_id = label_resp.id;
                                                                let label_a11y = raw_label.clone();
                                                                label_resp.widget_info(move || {
                                                                    egui::WidgetInfo::selected(
                                                                        egui::accesskit::Role::Button,
                                                                        true,
                                                                        selected,
                                                                        label_a11y.clone(),
                                                                    )
                                                                });
                                                                if label_resp
                                                                    .on_hover_text(
                                                                        raw_label.as_str(),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    self.selected_entry_uid =
                                                                        Some(*uid);
                                                                }

                                                                let hint_w = value_hint
                                                                    .map(|h| {
                                                                        (h.chars().count() as f32
                                                                            * 7.0
                                                                            + 14.0)
                                                                            .min(130.0)
                                                                    })
                                                                    .unwrap_or(0.0);
                                                                // Reserve space for [↑] [↓] [🗑] buttons + spacing.
                                                                let actions_w =
                                                                    32.0 * 3.0 + 4.0 * 2.0 + 8.0;
                                                                let edit_w = (ui.available_width()
                                                                    - actions_w
                                                                    - hint_w)
                                                                    .max(120.0);
                                                                let mut val = value.clone();
                                                                let resp = workspace_text_edit(
                                                                    ui,
                                                                    &mut val,
                                                                    edit_w,
                                                                    34.0,
                                                                    palette,
                                                                    label_id,
                                                                );
                                                                if resp.gained_focus() {
                                                                    self.selected_entry_uid =
                                                                        Some(*uid);
                                                                }
                                                                if resp.changed() {
                                                                    self.selected_entry_uid =
                                                                        Some(*uid);
                                                                    text_change = Some((
                                                                        idx,
                                                                        *uid,
                                                                        val,
                                                                        *is_content,
                                                                    ));
                                                                }
                                                                self.text_edit_has_focus |=
                                                                    resp.has_focus();
                                                                lost_focus |= resp.lost_focus();
                                                                if let Some(hint) = value_hint {
                                                                    ui.add_sized(
                                                                        [hint_w - 6.0, 34.0],
                                                                        egui::Label::new(
                                                                            egui::RichText::new(
                                                                                *hint,
                                                                            )
                                                                            .size(11.5)
                                                                            .color(palette.muted),
                                                                        )
                                                                        .truncate(),
                                                                    )
                                                                    .on_hover_text(*hint);
                                                                }

                                                                ui.spacing_mut().item_spacing.x =
                                                                    4.0;
                                                                let can_up = idx > 0;
                                                                let can_down = idx + 1 < total_rows;
                                                                let up_style = IconButtonStyle {
                                                                    size: 32.0,
                                                                    border: if can_up {
                                                                        palette.card_border
                                                                    } else {
                                                                        palette.disabled_border
                                                                    },
                                                                    hover_border: palette.ink,
                                                                    bg: palette.bg,
                                                                    hover_bg: palette.hover_bg,
                                                                    icon_color: if can_up {
                                                                        palette.ink
                                                                    } else {
                                                                        palette.disabled_fg
                                                                    },
                                                                    enabled: can_up,
                                                                };
                                                                if workspace_icon_button(
                                                                    ui,
                                                                    up_style,
                                                                    format!("\u{2191}: {label}"),
                                                                    paint_arrow_up_icon,
                                                                )
                                                                .clicked()
                                                                {
                                                                    move_req = Some((idx, idx - 1));
                                                                }
                                                                let down_style = IconButtonStyle {
                                                                    size: 32.0,
                                                                    border: if can_down {
                                                                        palette.card_border
                                                                    } else {
                                                                        palette.disabled_border
                                                                    },
                                                                    hover_border: palette.ink,
                                                                    bg: palette.bg,
                                                                    hover_bg: palette.hover_bg,
                                                                    icon_color: if can_down {
                                                                        palette.ink
                                                                    } else {
                                                                        palette.disabled_fg
                                                                    },
                                                                    enabled: can_down,
                                                                };
                                                                if workspace_icon_button(
                                                                    ui,
                                                                    down_style,
                                                                    format!("\u{2193}: {label}"),
                                                                    paint_arrow_down_icon,
                                                                )
                                                                .clicked()
                                                                {
                                                                    move_req = Some((idx, idx + 1));
                                                                }
                                                                let trash_style = IconButtonStyle {
                                                                    size: 32.0,
                                                                    border: palette.card_border,
                                                                    hover_border: palette.ink,
                                                                    bg: palette.bg,
                                                                    hover_bg: palette.hover_bg,
                                                                    icon_color: palette.ink,
                                                                    enabled: true,
                                                                };
                                                                if workspace_icon_button(
                                                                    ui,
                                                                    trash_style,
                                                                    format!(
                                                                        "{}: {label}",
                                                                        tr.btn_remove_entry
                                                                    ),
                                                                    paint_trash_icon,
                                                                )
                                                                .clicked()
                                                                {
                                                                    remove_idx = Some(idx);
                                                                }
                                                            });

                                                            if bad_value_xml {
                                                                ui.colored_label(
                                                                    palette.err_red,
                                                                    i18n::fill(
                                                                        tr.err_invalid_opf,
                                                                        &[(
                                                                            "detail",
                                                                            "XML 1.0 control character",
                                                                        )],
                                                                    ),
                                                                );
                                                            }

                                                            // Nested attribute rows aligned under the primary input.
                                                            for attr_row in attrs {
                                                                let (
                                                                    attr_name,
                                                                    attr_label,
                                                                    attr_value,
                                                                    attr_hint,
                                                                ) = (
                                                                    &attr_row.name,
                                                                    &attr_row.label,
                                                                    &attr_row.value,
                                                                    attr_row.value_hint,
                                                                );
                                                                let bad_attr_xml =
                                                                    has_invalid_xml10_char(
                                                                        attr_value,
                                                                    );
                                                                ui.horizontal(|ui| {
                                                                    ui.spacing_mut()
                                                                        .item_spacing
                                                                        .x = 8.0;
                                                                    ui.add_space(28.0);
                                                                    let attr_label_resp = ui
                                                                        .add_sized(
                                                                            [120.0, 34.0],
                                                                            egui::Label::new(
                                                                                egui::RichText::new(
                                                                                    attr_label
                                                                                        .clone(),
                                                                                )
                                                                                .size(12.0)
                                                                                .color(
                                                                                    palette.muted,
                                                                                ),
                                                                            )
                                                                            .truncate(),
                                                                        )
                                                                        .on_hover_text(
                                                                            attr_name.as_str(),
                                                                        );
                                                                    let hint_w = attr_hint
                                                                        .map(|h| {
                                                                            (h.chars().count()
                                                                                as f32
                                                                                * 7.0
                                                                                + 14.0)
                                                                                .min(130.0)
                                                                        })
                                                                        .unwrap_or(0.0);
                                                                    let edit_w =
                                                                        (ui.available_width()
                                                                            - 40.0
                                                                            - hint_w)
                                                                            .max(120.0);
                                                                    let mut val =
                                                                        attr_value.clone();
                                                                    let resp = workspace_text_edit(
                                                                        ui,
                                                                        &mut val,
                                                                        edit_w,
                                                                        34.0,
                                                                        palette,
                                                                        attr_label_resp.id,
                                                                    );
                                                                    if resp.changed() {
                                                                        attr_change = Some((
                                                                            idx,
                                                                            *uid,
                                                                            attr_name.clone(),
                                                                            val,
                                                                        ));
                                                                    }
                                                                    self.text_edit_has_focus |=
                                                                        resp.has_focus();
                                                                    lost_focus |=
                                                                        resp.lost_focus();
                                                                    if let Some(hint) = attr_hint {
                                                                        ui.add_sized(
                                                                            [hint_w - 6.0, 34.0],
                                                                            egui::Label::new(
                                                                                egui::RichText::new(
                                                                                    hint,
                                                                                )
                                                                                .size(11.5)
                                                                                .color(
                                                                                    palette.muted,
                                                                                ),
                                                                            )
                                                                            .truncate(),
                                                                        )
                                                                        .on_hover_text(hint);
                                                                    }
                                                                    let trash_style =
                                                                        IconButtonStyle {
                                                                            size: 32.0,
                                                                            border: palette
                                                                                .card_border,
                                                                            hover_border: palette
                                                                                .ink,
                                                                            bg: palette.bg,
                                                                            hover_bg: palette
                                                                                .hover_bg,
                                                                            icon_color: palette.ink,
                                                                            enabled: true,
                                                                        };
                                                                    if workspace_icon_button(
                                                                        ui,
                                                                        trash_style,
                                                                        format!(
                                                                            "{}: {attr_name}",
                                                                            tr.btn_remove_entry
                                                                        ),
                                                                        paint_trash_icon,
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        attr_remove = Some((
                                                                            idx,
                                                                            attr_name.clone(),
                                                                        ));
                                                                    }
                                                                });
                                                                if bad_attr_xml {
                                                                    ui.horizontal(|ui| {
                                                                        ui.add_space(28.0);
                                                                        ui.colored_label(
                                                                            palette.err_red,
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
                                                });
                                            }
                                            let bottom_spacer: f32 =
                                                row_heights[end..].iter().sum();
                                            if bottom_spacer > 0.0 {
                                                ui.add_space(bottom_spacer);
                                            }
                                        });
                                });
                            self.cached_metadata_tags = Some(cached_rows);
                        }
                        if lost_focus && text_change.is_none() && attr_change.is_none() {
                            self.active_edit_field = None;
                        }
                        if let Some(book) = self.book.as_mut() {
                            if let Some((idx, uid, val, is_content)) = text_change {
                                let field = ActiveTextField::TagsValue { uid };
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
                                let field = ActiveTextField::TagsAttr {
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
                            if let Some((a, b)) = move_req {
                                self.active_edit_field = None;
                                book.edit_opf(|opf| {
                                    if a < opf.metadata.len() && b < opf.metadata.len() {
                                        opf.metadata.swap(a, b);
                                    }
                                });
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
                                    let (icon_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(16.0, 16.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_code_icon(ui.painter(), icon_rect, palette.muted);
                                    if let Some(path) = opf_path.as_deref() {
                                        let max_path_w = (ui.available_width() - 120.0).max(60.0);
                                        ui.scope(|ui| {
                                            ui.set_max_width(max_path_w);
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(path)
                                                        .monospace()
                                                        .size(12.0)
                                                        .color(palette.muted),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(path);
                                        });
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let copy_label = if copied_active {
                                                self.lang.copied_label()
                                            } else {
                                                self.lang.copy_label()
                                            };
                                            let copy_style = OutlineButtonStyle {
                                                height: 32.0,
                                                pad_x: 12.0,
                                                bg: palette.bg,
                                                hover_bg: palette.hover_bg,
                                                border: palette.btn_border,
                                                hover_border: palette.ink,
                                                fg: palette.ink,
                                                enabled: true,
                                            };
                                            let copy_icon = if copied_active {
                                                paint_check_icon
                                            } else {
                                                paint_copy_icon
                                            };
                                            if workspace_outline_button(
                                                ui,
                                                copy_label,
                                                copy_style,
                                                Some(copy_icon),
                                            )
                                            .clicked()
                                            {
                                                ui.ctx().copy_text(xml.clone());
                                                self.opf_xml_copied_at =
                                                    Some(std::time::Instant::now());
                                                ui.ctx().request_repaint_after(
                                                    Duration::from_millis(1500),
                                                );
                                            }
                                        },
                                    );
                                });
                                ui.add_space(10.0);
                                egui::Frame::NONE
                                    .fill(palette.subtle_bg)
                                    .stroke(egui::Stroke::new(1.0_f32, palette.card_border))
                                    .inner_margin(egui::Margin::same(14))
                                    .show(ui, |ui| {
                                        egui::ScrollArea::both()
                                            .id_salt("opf_xml_scroll")
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(xml.as_str())
                                                            .monospace()
                                                            .size(12.0)
                                                            .color(palette.ink),
                                                    )
                                                    .selectable(true),
                                                );
                                            });
                                    });
                            }
                            Some((_, Err(err))) => {
                                ui.colored_label(palette.err_red, err);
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
                    self.cached_metadata_tags = None;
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

    fn render_opening_dialog(&mut self, ctx: &egui::Context) {
        let Some(active) = self.active_open.as_ref() else {
            return;
        };
        let tr = self.lang.tr();
        let name = active
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("book.epub")
            .to_string();
        let cancelling = active.cancel.load(Ordering::Relaxed);
        let mut cancel_clicked = false;
        egui::Window::new(i18n::fill(tr.log_opening, &[("name", &name)]))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(260.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(i18n::fill(tr.log_opening, &[("name", &name)]));
                });
                ui.add_space(6.0);
                if ui
                    .add_enabled(!cancelling, egui::Button::new(tr.btn_cancel))
                    .clicked()
                {
                    cancel_clicked = true;
                }
            });
        if cancel_clicked {
            active.cancel.store(true, Ordering::Relaxed);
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
        self.poll_active_open(&ctx);
        self.poll_active_inventory(&ctx);
        let saving = self.active_save.is_some() || self.active_open.is_some();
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
                // Finder multi-select: first EPUB here (unsaved-changes
                // guard applies), each additional one in a new instance.
                let pending = crate::macos_open::take_pending();
                if !pending.is_empty() {
                    let (first, extra, dropped) =
                        crate::open_instances::plan_capped(pending, false);
                    self.log_instances_capped(dropped);
                    if let Some(first) = first {
                        self.request_action(PendingBookAction::OpenPath(first, extra), &ctx);
                    }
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
        self.ensure_thumbnails(&ctx);
        let palette = WorkspacePalette::from_dark(self.prefs.theme.is_dark());

        egui::Panel::top("nufolio_header").show(ui, |ui| {
            ui.add_enabled_ui(!ui_blocked, |ui| self.render_header(ui));
        });

        egui::Panel::bottom("nufolio_log")
            .frame(egui::Frame::NONE.fill(palette.bg))
            .show(ui, |ui| {
                paint_hairline_h(ui, palette.divider);
                egui::Frame::NONE
                    .fill(palette.bg)
                    .inner_margin(egui::Margin::symmetric(16, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let label = if self.log_expanded {
                                        tr.label_collapse_log
                                    } else {
                                        tr.label_expand_log
                                    };
                                    if ui.small_button(label).clicked() {
                                        self.log_expanded = !self.log_expanded;
                                    }
                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            if let Some(last) = self.log.last() {
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(&last.message)
                                                            .monospace()
                                                            .size(11.5)
                                                            .color(log_line_color(
                                                                last.kind,
                                                                self.prefs.theme.is_dark(),
                                                            )),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(&last.message);
                                            } else {
                                                ui.label(
                                                    egui::RichText::new(tr.status_ready)
                                                        .monospace()
                                                        .size(11.5)
                                                        .color(palette.muted),
                                                );
                                            }
                                        },
                                    );
                                },
                            );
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
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(log_line_color(line.kind, is_dark)),
                                            )
                                            .selectable(true)
                                            .wrap(),
                                        );
                                    }
                                });
                        }
                    });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.bg))
            .show(ui, |ui| {
                ui.add_enabled_ui(!ui_blocked, |ui| {
                    if self.book.is_none() {
                        self.render_empty_state(ui);
                        return;
                    }
                    let full_rect = ui.max_rect();
                    let total_w = full_rect.width().max(1.0);
                    let total_h = full_rect.height().max(1.0);
                    let left_w = if total_w >= 680.0 {
                        (total_w * 0.34).clamp(300.0, 390.0)
                    } else {
                        let min_pane = (total_w * 0.5).min(200.0);
                        (total_w * 0.42).clamp(min_pane, (total_w - min_pane).max(min_pane))
                    };
                    let divider_x = (full_rect.left() + left_w).round() + 0.5;
                    let right_w = (total_w - left_w - 1.0).max(1.0);

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.allocate_ui_with_layout(
                            egui::vec2(left_w, total_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                self.render_cover_panel(ui);
                            },
                        );
                        ui.add_space(1.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(right_w, total_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                self.render_metadata_panel(ui);
                            },
                        );
                    });

                    ui.painter().line_segment(
                        [
                            egui::pos2(divider_x, full_rect.top()),
                            egui::pos2(divider_x, full_rect.bottom()),
                        ],
                        egui::Stroke::new(1.0_f32, palette.divider),
                    );
                });
            });

        if !ui_blocked && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            egui::Area::new(egui::Id::unique("nufolio_drop_overlay"))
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
        self.render_opening_dialog(&ctx);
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
            active_tab: EditorTab::MetadataTags,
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
            thumb_textures: HashMap::new(),
            thumb_pending: HashSet::new(),
            thumb_worker: ThumbnailWorker::new(),
            cached_images: Vec::new(),
            cached_validation: None,
            cached_opf_xml: None,
            cached_metadata_tags: None,
            cached_remove_warnings: None,
            pending_preview_decode: None,
            preview_worker: PreviewDecodeWorker::new(),
            header_buttons_w: 580.0,
            active_save: None,
            active_open: None,
            active_inventory: None,
            inventory_refresh_pending: false,
            pending_extra_instances: Vec::new(),
            pending_dropped_instances: 0,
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
        entries.insert(
            "META-INF/container.xml".to_string(),
            container.as_bytes().to_vec(),
        );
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
            thread: None,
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
            thread: None,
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
        // Valid 1x1 RGBA PNG (the previous fixture had a corrupt IDAT stream).
        let tiny_png = [
            137u8, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 96, 0, 2,
            0, 0, 5, 0, 1, 122, 94, 171, 63, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];
        let p1 = worker.submit_bytes("a.png".into(), tiny_png.to_vec(), ctx.clone());
        p1.cancel.store(true, Ordering::Relaxed);
        let p2 = worker.submit_bytes("b.png".into(), tiny_png.to_vec(), ctx);
        assert!(p2.generation > p1.generation);
        let (_generation, path, res) = worker
            .result_rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        assert_eq!(path, "b.png");
        assert!(res.is_ok(), "decode failed: {:?}", res.err());
    }

    #[test]
    fn imp11_top_modal_priority_and_build_metadata_tags_rows() {
        let (_dir, book) = sample_book();
        let rows = build_metadata_tags_rows(&book, i18n::Language::En.tr());
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].label, "dc:identifier");
        assert_eq!(rows[3].label, "Modified");
        assert_eq!(rows[3].raw_label, "meta[dcterms:modified]");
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

    #[test]
    fn no2_01_open_runs_on_worker_and_poll_installs_book() {
        let (dir, _book) = sample_book();
        let path = dir.path().join("sample.epub");
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.open_epub_path(&path);
        assert!(app.active_open.is_some(), "open must be asynchronous");
        assert!(app.book.is_none(), "book not installed before poll");
        for _ in 0..200 {
            app.poll_active_open(&ctx);
            if app.book.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(app.book.is_some(), "worker result installed by poll");
        assert!(app.active_open.is_none());
    }

    #[test]
    fn aud03_04_08_thumbnail_worker_resets_bytes_and_active_save_joins_cleanly() {
        let mut worker = ThumbnailWorker::new();
        let ctx = egui::Context::default();
        worker.submit_bytes("a.png".into(), vec![0u8; 16], ctx);
        worker.reset();
        assert_eq!(worker.queued_bytes(), 0);
        drop(worker);

        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            drop(tx);
        });
        let active = ActiveSave {
            progress: Arc::new(SaveProgress {
                done: AtomicUsize::new(0),
                total: AtomicUsize::new(1),
                cancel: AtomicBool::new(false),
            }),
            rx,
            thread: Some(handle),
        };
        drop(active);
    }
}
