//! Background workers for the editor UI (NO2-09 split from `app/mod.rs`):
//! save, open, inventory, preview decode and thumbnail decode. Workers own
//! only `Arc`-shared state / book clones, never borrow the UI, and detach
//! on drop where a join could hang shutdown (NO2-08).

use crate::{
    epub::EpubBook,
    error::Result as EpubResult,
    i18n,
    metadata::has_invalid_xml10_char,
    types::{
        metadata_attr_label, metadata_attr_value_hint, metadata_entry_label,
        metadata_entry_raw_label, metadata_value_hint, ImageAsset, MetaKind, SaveReport,
    },
};
use eframe::egui;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Condvar, Mutex,
    },
};

pub(super) struct SaveProgress {
    pub(super) done: AtomicUsize,
    pub(super) total: AtomicUsize,
    pub(super) cancel: AtomicBool,
}

pub(super) struct ActiveSave {
    pub(super) progress: Arc<SaveProgress>,
    pub(super) rx: Receiver<EpubResult<(EpubBook, SaveReport)>>,
    pub(super) thread: Option<std::thread::JoinHandle<()>>,
}

impl ActiveSave {
    pub(super) fn take_and_join(&mut self) {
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

pub(super) type OpenResult = EpubResult<(EpubBook, Vec<ImageAsset>, Vec<crate::epub::BookWarning>)>;

/// Background book open + image inventory (NO2-01): opening and the
/// inventory scan never run on the UI thread.
pub(super) struct ActiveOpen {
    pub(super) path: PathBuf,
    pub(super) extra_instances: Vec<PathBuf>,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) rx: Receiver<OpenResult>,
    pub(super) thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for ActiveOpen {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        // Detach rather than join: a pathological archive must not hang
        // shutdown (NO2-08); the worker only owns its own book/clone.
        let _ = self.thread.take();
    }
}

pub(super) struct ActiveInventory {
    pub(super) rx: Receiver<(u64, Vec<ImageAsset>, Vec<crate::epub::BookWarning>)>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum ActiveTextField {
    TagsValue { uid: u64 },
    TagsAttr { uid: u64, attr: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MetadataTagsAttrRow {
    /// Raw attribute name (`opf:role`), shown as the hover tooltip.
    pub(super) name: String,
    /// Sigil-style human-readable localized label (`Role`).
    pub(super) label: String,
    pub(super) value: String,
    /// Human-readable annotation for the raw value (`aut` -> "Author").
    pub(super) value_hint: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MetadataTagsRow {
    pub(super) uid: u64,
    /// Sigil-style human-readable localized label (`Title`).
    pub(super) label: String,
    /// Raw tag (`dc:title`, `meta[calibre:title_sort]`), hover tooltip.
    pub(super) raw_label: String,
    pub(super) value: String,
    /// Human-readable annotation for the raw value (`pl` -> "Polish").
    pub(super) value_hint: Option<&'static str>,
    pub(super) is_content: bool,
    pub(super) attrs: Vec<MetadataTagsAttrRow>,
}

/// Deterministic rendered height of one metadata row (NO2-04
/// virtualization): frame margins 10+10, primary row 34, each attribute
/// row 8 spacing + 34, invalid-XML labels 8 spacing + ~18, plus the 1px
/// hairline separator above every row after the first.
pub(super) fn metadata_row_height(idx: usize, row: &MetadataTagsRow) -> f32 {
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

pub(super) fn build_metadata_tags_rows(
    book: &EpubBook,
    tr: &i18n::Translations,
) -> Vec<MetadataTagsRow> {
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

pub(super) struct PendingPreviewDecode {
    pub(super) path: String,
    pub(super) generation: u64,
    pub(super) cancel: Arc<AtomicBool>,
}

pub(super) enum JobSource {
    /// Entry handle into a shared book snapshot (NO2-01): the worker
    /// decompresses, the UI thread never materializes entry bytes.
    Book(Arc<EpubBook>),
    #[cfg(test)]
    Bytes(Vec<u8>),
}

impl JobSource {
    pub(super) fn read(&self, path: &str) -> Result<Vec<u8>, String> {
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

pub(super) struct PreviewDecodeJob {
    pub(super) generation: u64,
    pub(super) path: String,
    pub(super) source: JobSource,
    pub(super) ctx: egui::Context,
    pub(super) cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub(super) struct PreviewWorkerShared {
    pub(super) next_job: Option<PreviewDecodeJob>,
    pub(super) shutdown: bool,
}

pub(super) type PreviewDecodeResult = (u64, String, Result<egui::ColorImage, String>);

pub(super) struct PreviewDecodeWorker {
    pub(super) shared: Arc<(Mutex<PreviewWorkerShared>, Condvar)>,
    pub(super) result_tx: Sender<PreviewDecodeResult>,
    pub(super) result_rx: Receiver<PreviewDecodeResult>,
    pub(super) next_generation: u64,
    pub(super) thread: Option<std::thread::JoinHandle<()>>,
}

impl PreviewDecodeWorker {
    pub(super) fn new() -> Self {
        let (result_tx, result_rx) = mpsc::channel();
        Self {
            shared: Arc::new((Mutex::new(PreviewWorkerShared::default()), Condvar::new())),
            result_tx,
            result_rx,
            next_generation: 0,
            thread: None,
        }
    }

    pub(super) fn ensure_started(&mut self) -> bool {
        if self.thread.is_some() {
            return true;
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
            Ok(handle) => {
                self.thread = Some(handle);
                true
            }
            Err(err) => {
                eprintln!("nufolio: failed to spawn preview worker thread: {err}");
                false
            }
        }
    }

    pub(super) fn submit(
        &mut self,
        path: String,
        book: Arc<EpubBook>,
        ctx: egui::Context,
    ) -> PendingPreviewDecode {
        self.submit_source(path, JobSource::Book(book), ctx)
    }

    #[cfg(test)]
    pub(super) fn submit_bytes(
        &mut self,
        path: String,
        bytes: Vec<u8>,
        ctx: egui::Context,
    ) -> PendingPreviewDecode {
        self.submit_source(path, JobSource::Bytes(bytes), ctx)
    }

    pub(super) fn submit_source(
        &mut self,
        path: String,
        source: JobSource,
        ctx: egui::Context,
    ) -> PendingPreviewDecode {
        let started = self.ensure_started();
        self.next_generation = self.next_generation.wrapping_add(1).max(1);
        let generation = self.next_generation;
        let cancel = Arc::new(AtomicBool::new(false));
        if !started {
            let _ = self.result_tx.send((
                generation,
                path.clone(),
                Err("Failed to start preview worker thread".to_string()),
            ));
            ctx.request_repaint();
            return PendingPreviewDecode {
                path,
                generation,
                cancel,
            };
        }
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

pub(super) fn decode_preview_color_image(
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

pub(super) type ThumbnailDecodeResult = (u64, String, Option<egui::ColorImage>);

pub(super) struct ThumbnailJob {
    pub(super) epoch: u64,
    pub(super) path: String,
    pub(super) source: JobSource,
    pub(super) size_bytes: usize,
    pub(super) ctx: egui::Context,
}

#[derive(Default)]
pub(super) struct ThumbnailWorkerShared {
    pub(super) epoch: u64,
    pub(super) queue: VecDeque<ThumbnailJob>,
    pub(super) queued_bytes: usize,
    pub(super) shutdown: bool,
}

/// Bounded single-thread background thumbnail decoder for the image inventory cards.
pub(super) struct ThumbnailWorker {
    pub(super) shared: Arc<(Mutex<ThumbnailWorkerShared>, Condvar)>,
    pub(super) result_tx: Sender<ThumbnailDecodeResult>,
    pub(super) result_rx: Receiver<ThumbnailDecodeResult>,
    pub(super) epoch: u64,
    pub(super) thread: Option<std::thread::JoinHandle<()>>,
}

impl ThumbnailWorker {
    pub(super) fn new() -> Self {
        let (result_tx, result_rx) = mpsc::channel();
        Self {
            shared: Arc::new((Mutex::new(ThumbnailWorkerShared::default()), Condvar::new())),
            result_tx,
            result_rx,
            epoch: 0,
            thread: None,
        }
    }

    pub(super) fn ensure_started(&mut self) -> bool {
        if self.thread.is_some() {
            return true;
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
            Ok(handle) => {
                self.thread = Some(handle);
                true
            }
            Err(err) => {
                eprintln!("nufolio: failed to spawn thumbnail worker thread: {err}");
                false
            }
        }
    }

    pub(super) fn queued_bytes(&self) -> usize {
        let (lock, _) = &*self.shared;
        let state = match lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.queued_bytes
    }

    pub(super) fn submit(
        &mut self,
        path: String,
        book: Arc<EpubBook>,
        size_bytes: usize,
        ctx: egui::Context,
    ) {
        self.submit_source(path, JobSource::Book(book), size_bytes, ctx)
    }

    #[cfg(test)]
    pub(super) fn submit_bytes(&mut self, path: String, bytes: Vec<u8>, ctx: egui::Context) {
        let size = bytes.len();
        self.submit_source(path, JobSource::Bytes(bytes), size, ctx)
    }

    pub(super) fn submit_source(
        &mut self,
        path: String,
        source: JobSource,
        size_bytes: usize,
        ctx: egui::Context,
    ) {
        if !self.ensure_started() {
            let _ = self.result_tx.send((self.epoch, path, None));
            ctx.request_repaint();
            return;
        }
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

    pub(super) fn reset(&mut self) {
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

pub(super) fn decode_thumbnail_color_image(bytes: &[u8]) -> Option<egui::ColorImage> {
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
