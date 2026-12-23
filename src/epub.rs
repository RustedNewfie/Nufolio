use crate::{
    cover::{
        build_image_inventory, extract_document_references, next_unique_image_location,
        next_unique_manifest_id, validate_imported_image,
    },
    error::{EpubError, Result},
    i18n::{fill, Translations},
    metadata::{decode_xml_text, parse_opf_document, serialize_opf_document, OpfDocument},
    types::{
        checked_resolve_opf_href, is_safe_zip_path, mime_for_image_path, percent_decode_path,
        resolve_opf_href, ImageAsset, ManifestItem, MetaEntry, MetaKind, Prefs, SaveReport,
        ValidationIssue,
    },
};
use quick_xml::{events::Event, Reader, XmlVersion};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};
use tempfile::NamedTempFile;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

pub const MIMETYPE_BYTES: &[u8] = b"application/epub+zip";
pub const MAX_DEFLATE_LEVEL: i64 = 9;
const MAX_PREALLOC_BYTES: usize = 4 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 10_000;
const MAX_ENTRY_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;

/// Non-fatal book warning, rendered localized in the UI (NO-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BookWarning {
    DanglingReference { path: String, image: String },
    GuideReference { image: String },
    NestedFlatten { name: String },
    MissingMimetype,
}

impl BookWarning {
    pub fn localize(&self, tr: &Translations) -> String {
        match self {
            Self::DanglingReference { path, image } => {
                fill(tr.warn_dangling_ref, &[("path", path), ("image", image)])
            }
            Self::GuideReference { image } => fill(tr.warn_guide_ref, &[("image", image)]),
            Self::NestedFlatten { name } => fill(tr.warn_nested_flatten, &[("name", name)]),
            Self::MissingMimetype => tr.err_invalid_mimetype.to_string(),
        }
    }
}

impl std::fmt::Display for BookWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DanglingReference { path, image } => {
                write!(f, "'{path}' still references removed image '{image}'")
            }
            Self::GuideReference { image } => {
                write!(f, "OPF guide still references removed image '{image}'")
            }
            Self::NestedFlatten { name } => {
                write!(f, "Editing {name} discards its nested XML markup.")
            }
            Self::MissingMimetype => write!(f, "EPUB is missing the mimetype entry"),
        }
    }
}

/// On-disk identity captured at open/save for external-change detection
/// (NO-01): length + mtime + content hash, so same-size same-mtime edits
/// are still caught.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SourceFingerprint {
    len: u64,
    modified: Option<SystemTime>,
    hash: u64,
}

fn fingerprint_file(path: &Path) -> Result<SourceFingerprint> {
    let meta = fs::metadata(path).map_err(|e| {
        EpubError::io(format!(
            "Unable to read file metadata {}: {e}",
            path.display()
        ))
    })?;
    let mut file = File::open(path)
        .map_err(|e| EpubError::io(format!("Unable to open EPUB file {}: {e}", path.display())))?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut buf = [0u8; 8192];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    Ok(SourceFingerprint {
        len: meta.len(),
        modified: meta.modified().ok(),
        hash,
    })
}

#[derive(Clone, Debug)]
struct UndoSnapshot {
    opf: OpfDocument,
    entries: BTreeMap<String, Vec<u8>>,
}

const MAX_UNDO_SNAPSHOTS: usize = 30;

/// In-memory representation of a single open EPUB file.
#[derive(Clone, Debug)]
pub struct EpubBook {
    source_path: PathBuf,
    original_size_bytes: u64,
    opf_path: String,
    opf: OpfDocument,
    /// All archive entries keyed by normalized archive path (excluding `mimetype`, which is always written first).
    entries: BTreeMap<String, Vec<u8>>,
    dirty: bool,
    fingerprint: Option<SourceFingerprint>,
    warnings: Vec<BookWarning>,
    undo_stack: Vec<UndoSnapshot>,
}

impl EpubBook {
    pub fn source_path(&self) -> &Path {
        &self.source_path
    }
    pub fn original_size_bytes(&self) -> u64 {
        self.original_size_bytes
    }
    pub fn opf_path(&self) -> &str {
        &self.opf_path
    }
    pub fn opf(&self) -> &OpfDocument {
        &self.opf
    }
    pub(crate) fn opf_mut(&mut self) -> &mut OpfDocument {
        self.dirty = true;
        &mut self.opf
    }
    pub fn entries(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.entries
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn warnings(&self) -> &[BookWarning] {
        &self.warnings
    }
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Mutable OPF access for edits: snapshots for undo and marks dirty
    /// internally (NO-05/NO-15), so callers cannot forget either.
    pub fn edit_opf(&mut self, edit: impl FnOnce(&mut OpfDocument)) {
        self.push_undo_snapshot();
        edit(&mut self.opf);
        self.dirty = true;
    }

    /// Snapshots current state for undo without otherwise changing it.
    /// Discrete actions call this via the mutating methods; text editing
    /// calls it once per edit session from the UI.
    pub fn push_undo_snapshot(&mut self) {
        self.undo_stack.push(UndoSnapshot {
            opf: self.opf.clone(),
            entries: self.entries.clone(),
        });
        if self.undo_stack.len() > MAX_UNDO_SNAPSHOTS {
            self.undo_stack.remove(0);
        }
    }

    /// Restores the most recent snapshot (NO-05). Returns false when empty.
    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.undo_stack.pop() else {
            return false;
        };
        self.opf = snapshot.opf;
        self.entries = snapshot.entries;
        self.dirty = true;
        true
    }

    /// Pre-save validation (NO-05): required Dublin Core fields, empty
    /// values, duplicate manifest IDs, missing manifest files, dangling
    /// cover, and a unique-identifier that resolves to no metadata entry.
    pub fn validate(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        for tag in ["dc:identifier", "dc:title", "dc:language"] {
            match self.opf.first_dc(tag) {
                None => issues.push(ValidationIssue::MissingField {
                    field: tag.to_string(),
                }),
                Some(value) if value.trim().is_empty() => {
                    issues.push(ValidationIssue::EmptyField {
                        field: tag.to_string(),
                    })
                }
                Some(_) => {}
            }
        }
        if let Some(uid) = self.opf.unique_identifier_id() {
            if !self.opf.metadata.iter().any(|m| m.id() == Some(uid)) {
                issues.push(ValidationIssue::MissingField {
                    field: "unique-identifier".to_string(),
                });
            }
        }
        for entry in &self.opf.metadata {
            let is_cover_meta = entry.kind == MetaKind::Meta && entry.meta_name() == Some("cover");
            if !is_cover_meta
                && entry.kind == MetaKind::DublinCore
                && entry.value.trim().is_empty()
                && !matches!(
                    entry.name.as_str(),
                    "dc:identifier" | "dc:title" | "dc:language"
                )
            {
                issues.push(ValidationIssue::EmptyField {
                    field: entry.name.clone(),
                });
            }
        }
        let mut seen_ids: BTreeSet<&str> = BTreeSet::new();
        for item in &self.opf.manifest {
            if item.id.is_empty() || item.href.trim().is_empty() {
                issues.push(ValidationIssue::EmptyField {
                    field: "manifest item".to_string(),
                });
                continue;
            }
            if !seen_ids.insert(item.id.as_str()) {
                issues.push(ValidationIssue::DuplicateManifestId {
                    id: item.id.clone(),
                });
            }
            let href = item.href.trim();
            if href.contains("://") || href.starts_with("data:") || href.starts_with('#') {
                continue;
            }
            match checked_resolve_opf_href(&self.opf_path, href) {
                Some(path) if !self.entries.contains_key(&path) => {
                    issues.push(ValidationIssue::MissingManifestFile { path })
                }
                None => issues.push(ValidationIssue::MissingManifestFile {
                    path: item.href.clone(),
                }),
                Some(_) => {}
            }
        }
        if let Some(cover_id) = self.opf.active_cover_id() {
            if !self.opf.manifest.iter().any(|i| i.id == cover_id) {
                issues.push(ValidationIssue::DanglingCover { id: cover_id });
            }
        }
        issues
    }

    pub fn open(path: &Path) -> Result<Self> {
        let fingerprint = fingerprint_file(path)?;
        let meta = fs::metadata(path).map_err(|e| {
            EpubError::io(format!(
                "Unable to read file metadata {}: {e}",
                path.display()
            ))
        })?;
        let file = File::open(path).map_err(|e| {
            EpubError::io(format!("Unable to open EPUB file {}: {e}", path.display()))
        })?;
        let mut archive = ZipArchive::new(file).map_err(|e| EpubError::InvalidArchive {
            detail: format!("{}: {e}", path.display()),
        })?;

        if archive.len() > MAX_ARCHIVE_ENTRIES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "EPUB archive contains too many entries ({}, max {})",
                    archive.len(),
                    MAX_ARCHIVE_ENTRIES
                ),
            });
        }

        let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut seen_lower: BTreeSet<String> = BTreeSet::new();
        let mut saw_mimetype = false;
        let mut total_bytes = 0u64;
        for idx in 0..archive.len() {
            let entry = archive.by_index(idx)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name()?.into_owned();
            if !is_safe_zip_path(&name) {
                return Err(EpubError::UnsafePath { path: name });
            }
            if name.eq_ignore_ascii_case("mimetype") {
                if name != "mimetype" {
                    return Err(EpubError::UnsafePath { path: name });
                }
                if saw_mimetype {
                    return Err(EpubError::DuplicateEntry { path: name });
                }
                saw_mimetype = true;
                // NO-11: validate mimetype content, not just its name.
                let mut mime = Vec::new();
                entry.take(1024).read_to_end(&mut mime)?;
                if mime.trim_ascii() != MIMETYPE_BYTES {
                    return Err(EpubError::InvalidMimetype);
                }
                continue;
            }
            if entries.contains_key(&name) {
                return Err(EpubError::DuplicateEntry { path: name });
            }
            if !seen_lower.insert(name.to_ascii_lowercase()) {
                return Err(EpubError::DuplicateEntry { path: name });
            }
            let prealloc = usize::try_from(entry.size())
                .unwrap_or(MAX_PREALLOC_BYTES)
                .min(MAX_PREALLOC_BYTES)
                .min(MAX_ENTRY_UNCOMPRESSED_BYTES as usize);
            let mut buf = Vec::with_capacity(prealloc);
            entry
                .take(MAX_ENTRY_UNCOMPRESSED_BYTES + 1)
                .read_to_end(&mut buf)?;
            let entry_len = buf.len() as u64;
            if entry_len > MAX_ENTRY_UNCOMPRESSED_BYTES {
                return Err(EpubError::TooLarge {
                    detail: format!(
                        "ZIP entry '{name}' exceeds maximum allowed uncompressed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)"
                    ),
                });
            }
            total_bytes =
                total_bytes
                    .checked_add(entry_len)
                    .ok_or_else(|| EpubError::TooLarge {
                        detail: "EPUB total uncompressed size overflowed".to_string(),
                    })?;
            if total_bytes > MAX_TOTAL_UNCOMPRESSED_BYTES {
                return Err(EpubError::TooLarge {
                    detail: format!(
                        "EPUB archive exceeds maximum allowed total uncompressed size ({MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)"
                    ),
                });
            }
            entries.insert(name, buf);
        }

        let container_xml =
            entries
                .get("META-INF/container.xml")
                .ok_or_else(|| EpubError::Missing {
                    path: "META-INF/container.xml".to_string(),
                })?;
        let raw_opf_path = parse_container_rootfile(container_xml)?;
        let opf_path =
            percent_decode_path(&raw_opf_path).ok_or_else(|| EpubError::InvalidContainer {
                detail: format!("Invalid percent-encoding in OPF rootfile path: {raw_opf_path}"),
            })?;
        if !is_safe_zip_path(&opf_path) {
            return Err(EpubError::UnsafePath { path: raw_opf_path });
        }
        let opf_bytes = entries.get(&opf_path).ok_or_else(|| EpubError::Missing {
            path: opf_path.clone(),
        })?;
        let opf = parse_opf_document(opf_bytes)?;
        for item in &opf.manifest {
            let href = item.href.trim();
            if href.contains("://") || href.starts_with("data:") || href.starts_with('#') {
                continue;
            }
            if checked_resolve_opf_href(&opf_path, href).is_none() {
                return Err(EpubError::UnsafePath {
                    path: item.href.clone(),
                });
            }
        }

        let mut warnings = Vec::new();
        if !saw_mimetype {
            // Missing mimetype is repairable on save (written correctly),
            // so warn instead of rejecting; wrong content rejects above.
            warnings.push(BookWarning::MissingMimetype);
        }
        Ok(Self {
            source_path: path.to_path_buf(),
            original_size_bytes: meta.len(),
            opf_path,
            opf,
            entries,
            dirty: false,
            fingerprint: Some(fingerprint),
            warnings,
            undo_stack: Vec::new(),
        })
    }

    /// Returns all image files inside the EPUB (manifest images plus any orphan image files).
    pub fn list_images(&self) -> Vec<ImageAsset> {
        build_image_inventory(&self.opf_path, &self.opf, &self.entries)
    }

    /// Sets the active cover image using Sigil-compatible EPUB 2 & 3 semantics.
    pub fn set_cover(&mut self, manifest_id: &str, write_epub2_fallback: bool) -> Result<()> {
        if !self
            .opf
            .manifest
            .iter()
            .any(|item| item.id == manifest_id && item.is_image())
        {
            return Err(EpubError::NotFound {
                path: manifest_id.to_string(),
            });
        }
        self.push_undo_snapshot();
        self.opf.set_cover_id(manifest_id, write_epub2_fallback);
        self.dirty = true;
        Ok(())
    }

    /// Imports a new image file from disk into the EPUB and registers it in the OPF manifest.
    pub fn add_image_from_path(
        &mut self,
        image_path: &Path,
        make_cover: bool,
        write_epub2_fallback: bool,
    ) -> Result<String> {
        let media_type =
            mime_for_image_path(image_path).ok_or_else(|| EpubError::UnsupportedImage {
                path: image_path.display().to_string(),
            })?;
        let meta = fs::metadata(image_path).map_err(|e| {
            EpubError::io(format!(
                "Unable to read image {}: {e}",
                image_path.display()
            ))
        })?;
        if meta.len() > MAX_ENTRY_UNCOMPRESSED_BYTES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "Image exceeds maximum allowed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes): {}",
                    image_path.display()
                ),
            });
        }
        let mut bytes = Vec::new();
        File::open(image_path)
            .map_err(|e| {
                EpubError::io(format!(
                    "Unable to read image {}: {e}",
                    image_path.display()
                ))
            })?
            .take(MAX_ENTRY_UNCOMPRESSED_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| {
                EpubError::io(format!(
                    "Unable to read image {}: {e}",
                    image_path.display()
                ))
            })?;
        let file_name = image_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image.png");
        self.add_image_bytes(
            file_name,
            media_type,
            bytes,
            make_cover,
            write_epub2_fallback,
        )
    }

    /// Adds raw image bytes into the EPUB archive and OPF manifest.
    pub fn add_image_bytes(
        &mut self,
        file_name: &str,
        media_type: &str,
        bytes: Vec<u8>,
        make_cover: bool,
        write_epub2_fallback: bool,
    ) -> Result<String> {
        if bytes.is_empty() {
            return Err(EpubError::EmptyImage {
                path: file_name.to_string(),
            });
        }
        if bytes.len() as u64 > MAX_ENTRY_UNCOMPRESSED_BYTES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "Image '{file_name}' exceeds maximum allowed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)"
                ),
            });
        }
        if self.entries.len() >= MAX_ARCHIVE_ENTRIES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "EPUB already contains the maximum of {MAX_ARCHIVE_ENTRIES} entries"
                ),
            });
        }
        let current_total: u64 = self.entries.values().map(|v| v.len() as u64).sum();
        if current_total.saturating_add(bytes.len() as u64) > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "Adding '{file_name}' would exceed the maximum total uncompressed size ({MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)"
                ),
            });
        }
        if let Some(expected) = mime_for_image_path(Path::new(file_name)) {
            if expected != media_type {
                return Err(EpubError::image_rejected(format!(
                    "Image '{file_name}' extension implies {expected}, not declared {media_type}"
                )));
            }
        }
        validate_imported_image(media_type, &bytes).map_err(|e| match e {
            EpubError::ImageRejected { detail } => {
                EpubError::image_rejected(format!("{file_name}: {detail}"))
            }
            other => other,
        })?;
        let (href, archive_path) =
            next_unique_image_location(&self.opf_path, &self.opf, &self.entries, file_name);
        let id = next_unique_manifest_id(&self.opf, file_name);

        self.push_undo_snapshot();
        self.entries.insert(archive_path, bytes);
        self.opf.manifest.push(ManifestItem {
            id: id.clone(),
            href,
            media_type: media_type.to_string(),
            properties: None,
        });

        if make_cover {
            self.opf.set_cover_id(&id, write_epub2_fallback);
        }
        self.dirty = true;
        Ok(id)
    }

    /// Promotes an orphan image file into the OPF manifest (NO-07),
    /// optionally making it the active cover. Returns the manifest ID.
    pub fn promote_orphan_image(
        &mut self,
        archive_path: &str,
        make_cover: bool,
        write_epub2_fallback: bool,
    ) -> Result<String> {
        if let Some(item) = self
            .opf
            .manifest
            .iter()
            .find(|item| resolve_opf_href(&self.opf_path, &item.href) == archive_path)
        {
            let id = item.id.clone();
            if make_cover {
                self.set_cover(&id, write_epub2_fallback)?;
            }
            return Ok(id);
        }
        let bytes = self
            .entries
            .get(archive_path)
            .ok_or_else(|| EpubError::NotFound {
                path: archive_path.to_string(),
            })?;
        let media_type = mime_for_image_path(Path::new(archive_path)).ok_or_else(|| {
            EpubError::UnsupportedImage {
                path: archive_path.to_string(),
            }
        })?;
        validate_imported_image(media_type, bytes).map_err(|e| match e {
            EpubError::ImageRejected { detail } => {
                EpubError::image_rejected(format!("{archive_path}: {detail}"))
            }
            other => other,
        })?;
        let file_name = archive_path.rsplit('/').next().unwrap_or(archive_path);
        let id = next_unique_manifest_id(&self.opf, file_name);
        let href = relative_href(&self.opf_path, archive_path);
        self.push_undo_snapshot();
        self.opf.manifest.push(ManifestItem {
            id: id.clone(),
            href,
            media_type: media_type.to_string(),
            properties: None,
        });
        if make_cover {
            self.opf.set_cover_id(&id, write_epub2_fallback);
        }
        self.dirty = true;
        Ok(id)
    }

    /// Removes any image file (manifest-tracked or orphan) from the EPUB,
    /// removing *all* manifest items for the path, purging their preserved
    /// extra attributes, cleaning cover references, and returning warnings
    /// for guide/XHTML/CSS/NCX references that would dangle (NO-06).
    pub fn remove_image(&mut self, archive_path: &str) -> Result<Vec<BookWarning>> {
        let removed_ids: Vec<String> = self
            .opf
            .manifest
            .iter()
            .filter(|item| resolve_opf_href(&self.opf_path, &item.href) == archive_path)
            .map(|item| item.id.clone())
            .collect();

        if !self.entries.contains_key(archive_path) && removed_ids.is_empty() {
            return Err(EpubError::NotFound {
                path: archive_path.to_string(),
            });
        }

        let warnings = self.dangling_reference_warnings(archive_path);
        self.push_undo_snapshot();

        self.entries.remove(archive_path);
        if !removed_ids.is_empty() {
            self.opf
                .manifest
                .retain(|item| !removed_ids.contains(&item.id));
            for id in &removed_ids {
                self.opf.clear_cover_if_matches(id);
            }
            self.opf.purge_manifest_extra_attrs(&removed_ids);
        }
        self.dirty = true;
        Ok(warnings)
    }

    fn dangling_reference_warnings(&self, archive_path: &str) -> Vec<BookWarning> {
        // NO-10 extraction: only real references count, not filename mentions.
        let mut warnings = Vec::new();
        if let Some(guide) = &self.opf.guide_raw {
            if extract_document_references(&self.opf_path, guide)
                .iter()
                .any(|r| r == archive_path)
            {
                warnings.push(BookWarning::GuideReference {
                    image: archive_path.to_string(),
                });
            }
        }
        for (path, data) in &self.entries {
            if path == archive_path || path == &self.opf_path {
                continue;
            }
            let lower = path.to_ascii_lowercase();
            if !(lower.ends_with(".xhtml")
                || lower.ends_with(".html")
                || lower.ends_with(".htm")
                || lower.ends_with(".css")
                || lower.ends_with(".ncx")
                || lower.ends_with(".svg"))
            {
                continue;
            }
            let text = String::from_utf8_lossy(data);
            if extract_document_references(path, &text)
                .iter()
                .any(|r| r == archive_path)
            {
                warnings.push(BookWarning::DanglingReference {
                    path: path.clone(),
                    image: archive_path.to_string(),
                });
            }
        }
        warnings
    }

    /// Refreshes the serialized OPF bytes preview without mutating disk.
    pub fn serialized_opf_xml(&self) -> Result<String> {
        let bytes = serialize_opf_document(&self.opf)?;
        Ok(String::from_utf8(bytes)?)
    }

    /// Saves atomically to the original source file using maximum DEFLATE level 9 compression.
    pub fn save_in_place(&mut self, prefs: &Prefs) -> Result<SaveReport> {
        let target = self.source_path.clone();
        self.save_to(&target, prefs)
    }

    /// Saves atomically to a chosen destination path using maximum DEFLATE
    /// level 9 compression. NO-01: saving over the source file refuses when
    /// it changed on disk since open/last save; a symlinked target is
    /// resolved so the link survives; original permissions are preserved;
    /// the parent directory is fsynced on Unix after the rename.
    pub fn save_to(&mut self, target_path: &Path, prefs: &Prefs) -> Result<SaveReport> {
        let resolved_target = resolve_save_target(target_path);
        let saving_over_source = same_file_path(&resolved_target, &self.source_path);
        if saving_over_source {
            if let Some(expected) = &self.fingerprint {
                let current =
                    fingerprint_file(&resolved_target).map_err(|_| EpubError::ExternalChange {
                        path: self.source_path.display().to_string(),
                    })?;
                if current.len != expected.len || current.hash != expected.hash {
                    return Err(EpubError::ExternalChange {
                        path: self.source_path.display().to_string(),
                    });
                }
            }
        }
        let original_permissions = fs::metadata(&resolved_target).ok().map(|m| m.permissions());

        let mut staged_opf = self.opf.clone();
        if prefs.auto_update_modified {
            staged_opf.touch_modified_now();
        }
        let opf_bytes = serialize_opf_document(&staged_opf)?;

        let parent_dir = resolved_target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        fs::create_dir_all(&parent_dir)?;

        let mut tmp = NamedTempFile::new_in(&parent_dir).map_err(|e| EpubError::SaveFailed {
            detail: format!(
                "Unable to create temp file in {}: {e}",
                parent_dir.display()
            ),
        })?;
        let entry_count = write_max_compressed_epub_with_override(
            tmp.as_file_mut(),
            &self.entries,
            Some((&self.opf_path, &opf_bytes)),
        )?;
        tmp.as_file_mut().flush()?;
        tmp.as_file().sync_all()?;
        if let Some(permissions) = original_permissions {
            // Preserve mode (and read-only flag on Windows); ownership/xattrs
            // are not portable and remain a documented limitation.
            let _ = tmp.as_file().set_permissions(permissions);
        }

        let saved_bytes = tmp.as_file().metadata()?.len();
        let original_bytes = self.original_size_bytes;
        tmp.persist(&resolved_target)
            .map_err(|e| EpubError::SaveFailed {
                detail: format!("Atomic save failed: {}", e.error),
            })?;
        sync_parent_dir(&parent_dir);

        self.opf = staged_opf;
        self.entries.insert(self.opf_path.clone(), opf_bytes);
        self.source_path = target_path.to_path_buf();
        self.original_size_bytes = saved_bytes;
        self.dirty = false;
        self.fingerprint = fingerprint_file(&resolved_target).ok();
        self.warnings.retain(|w| *w != BookWarning::MissingMimetype);

        Ok(SaveReport {
            path: target_path.to_path_buf(),
            original_bytes,
            saved_bytes,
            compression_level: MAX_DEFLATE_LEVEL as u8,
            entry_count,
        })
    }

    /// Inserts/replaces a raw archive entry, marking the book dirty.
    pub fn insert_archive_entry(&mut self, path: String, bytes: Vec<u8>) {
        self.push_undo_snapshot();
        self.entries.insert(path, bytes);
        self.dirty = true;
    }

    pub fn add_meta_entry(&mut self, entry: MetaEntry) {
        self.push_undo_snapshot();
        self.opf.metadata.push(entry);
        self.dirty = true;
    }
}

/// Writes an OCF-compliant EPUB ZIP archive:
/// 1. `mimetype` MUST be first, uncompressed (`Stored`), with no extra fields.
/// 2. Every remaining file is compressed with DEFLATE level 9 (maximum compression).
pub fn write_max_compressed_epub<W: Write + std::io::Seek>(
    writer: W,
    entries: &BTreeMap<String, Vec<u8>>,
) -> Result<usize> {
    write_max_compressed_epub_with_override(writer, entries, None)
}

fn write_max_compressed_epub_with_override<W: Write + std::io::Seek>(
    writer: W,
    entries: &BTreeMap<String, Vec<u8>>,
    override_entry: Option<(&str, &[u8])>,
) -> Result<usize> {
    let mut zip = ZipWriter::new(writer);

    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("mimetype", stored)?;
    zip.write_all(MIMETYPE_BYTES)?;

    let deflated = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(MAX_DEFLATE_LEVEL));

    let mut seen_lower: BTreeSet<String> = BTreeSet::new();
    let mut wrote_override = false;
    let mut count = 1usize;

    let write_one = |zip: &mut ZipWriter<W>,
                     seen_lower: &mut BTreeSet<String>,
                     path: &str,
                     data: &[u8]|
     -> Result<bool> {
        if path == "mimetype" {
            return Ok(false);
        }
        if path.eq_ignore_ascii_case("mimetype") {
            return Err(EpubError::UnsafePath {
                path: path.to_string(),
            });
        }
        if !is_safe_zip_path(path) {
            return Err(EpubError::UnsafePath {
                path: path.to_string(),
            });
        }
        if !seen_lower.insert(path.to_ascii_lowercase()) {
            return Err(EpubError::DuplicateEntry {
                path: path.to_string(),
            });
        }
        zip.start_file(path, deflated)?;
        zip.write_all(data)?;
        Ok(true)
    };

    for (path, data) in entries {
        let payload: &[u8] = match override_entry {
            Some((ov_path, ov_data)) if path == ov_path => {
                wrote_override = true;
                ov_data
            }
            _ => data.as_slice(),
        };
        if write_one(&mut zip, &mut seen_lower, path, payload)? {
            count += 1;
        }
    }

    if let Some((ov_path, ov_data)) = override_entry {
        if !wrote_override && write_one(&mut zip, &mut seen_lower, ov_path, ov_data)? {
            count += 1;
        }
    }

    zip.finish()?;
    Ok(count)
}

/// Computes an href for `archive_path` relative to the OPF directory.
fn relative_href(opf_path: &str, archive_path: &str) -> String {
    let opf_dir: Vec<&str> = match opf_path.rsplit_once('/') {
        Some((dir, _)) => dir.split('/').filter(|s| !s.is_empty()).collect(),
        None => Vec::new(),
    };
    let target: Vec<&str> = archive_path.split('/').filter(|s| !s.is_empty()).collect();
    let mut common = 0;
    while common < opf_dir.len() && common < target.len() && opf_dir[common] == target[common] {
        common += 1;
    }
    let mut parts: Vec<&str> = vec![".."; opf_dir.len() - common];
    parts.extend_from_slice(&target[common..]);
    parts.join("/")
}

/// Resolves a save target through symlinks (NO-01) so atomic rename
/// replaces the real file and leaves the link intact. Nonexistent targets
/// resolve through their parent directory.
fn resolve_save_target(target_path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(target_path) {
        return canonical;
    }
    // Broken symlink: follow the link text manually.
    if let Ok(link) = fs::read_link(target_path) {
        let joined = if link.is_absolute() {
            link
        } else {
            target_path
                .parent()
                .map(|parent| parent.join(&link))
                .unwrap_or(link)
        };
        return resolve_save_target(&joined);
    }
    if let (Some(parent), Some(name)) = (target_path.parent(), target_path.file_name()) {
        if let Ok(canonical_parent) = fs::canonicalize(parent) {
            return canonical_parent.join(name);
        }
    }
    target_path.to_path_buf()
}

fn same_file_path(a: &Path, b: &Path) -> bool {
    let ra = resolve_save_target(a);
    let rb = resolve_save_target(b);
    ra == rb
}

#[cfg(unix)]
fn sync_parent_dir(parent_dir: &Path) {
    if let Ok(dir) = File::open(parent_dir) {
        let _ = dir.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_parent_dir(_parent_dir: &Path) {}

/// All `<rootfile>` entries as `(full-path, media-type)` (NO-11).
pub fn parse_container_rootfiles(xml_bytes: &[u8]) -> Result<Vec<(String, Option<String>)>> {
    let text = decode_xml_text(xml_bytes).map_err(|e| EpubError::InvalidContainer {
        detail: e.to_string(),
    })?;
    let mut reader = Reader::from_str(&text);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut rootfiles = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == "rootfile" {
                    let mut full_path = None;
                    let mut media_type = None;
                    for attr in e.attributes() {
                        let attr = attr.map_err(|err| EpubError::InvalidContainer {
                            detail: err.to_string(),
                        })?;
                        let val = attr
                            .normalized_value(XmlVersion::Implicit1_0)
                            .map_err(|err| EpubError::InvalidContainer {
                                detail: err.to_string(),
                            })?
                            .into_owned();
                        match attr.key.as_ref() {
                            "full-path" if !val.trim().is_empty() => {
                                full_path = Some(val.trim().to_string())
                            }
                            "media-type" => media_type = Some(val.trim().to_string()),
                            _ => {}
                        }
                    }
                    if let Some(full_path) = full_path {
                        rootfiles.push((full_path, media_type));
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(EpubError::InvalidContainer {
                    detail: err.to_string(),
                })
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(rootfiles)
}

/// Chooses the OPF rootfile by media type (NO-11):
/// `application/oebps-package+xml` wins over document order.
pub fn parse_container_rootfile(xml_bytes: &[u8]) -> Result<String> {
    let rootfiles = parse_container_rootfiles(xml_bytes)?;
    if let Some((path, _)) = rootfiles.iter().find(|(_, media)| {
        media
            .as_deref()
            .is_some_and(|m| m.eq_ignore_ascii_case("application/oebps-package+xml"))
    }) {
        return Ok(path.clone());
    }
    rootfiles
        .into_iter()
        .next()
        .map(|(path, _)| path)
        .ok_or_else(|| EpubError::InvalidContainer {
            detail: "No <rootfile full-path=\"...\"> found in META-INF/container.xml".to_string(),
        })
}
