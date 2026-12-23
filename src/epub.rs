use crate::{
    cover::{
        build_image_inventory, next_unique_image_location, next_unique_manifest_id,
        validate_imported_image,
    },
    metadata::{parse_opf_document, serialize_opf_document, OpfDocument},
    types::{
        checked_resolve_opf_href, is_safe_zip_path, mime_for_image_path, percent_decode_path,
        resolve_opf_href, ImageAsset, ManifestItem, MetaEntry, Prefs, SaveReport,
    },
};
use anyhow::{bail, Context, Result};
use quick_xml::{events::Event, Reader, XmlVersion};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

pub const MIMETYPE_BYTES: &[u8] = b"application/epub+zip";
pub const MAX_DEFLATE_LEVEL: i64 = 9;
const MAX_PREALLOC_BYTES: usize = 4 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 10_000;
const MAX_ENTRY_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;

/// In-memory representation of a single open EPUB file.
#[derive(Clone, Debug)]
pub struct EpubBook {
    pub source_path: PathBuf,
    pub original_size_bytes: u64,
    pub opf_path: String,
    pub opf: OpfDocument,
    /// All archive entries keyed by normalized archive path (excluding `mimetype`, which is always written first).
    pub entries: BTreeMap<String, Vec<u8>>,
    pub dirty: bool,
}

impl EpubBook {
    pub fn open(path: &Path) -> Result<Self> {
        let meta = fs::metadata(path)
            .with_context(|| format!("Unable to read file metadata: {}", path.display()))?;
        let file = File::open(path)
            .with_context(|| format!("Unable to open EPUB file: {}", path.display()))?;
        let mut archive = ZipArchive::new(file)
            .with_context(|| format!("Not a valid ZIP/EPUB archive: {}", path.display()))?;

        if archive.len() > MAX_ARCHIVE_ENTRIES {
            bail!(
                "EPUB archive contains too many entries ({}, max {})",
                archive.len(),
                MAX_ARCHIVE_ENTRIES
            );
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
                bail!("Rejected unsafe ZIP entry path: {name}");
            }
            if name.eq_ignore_ascii_case("mimetype") {
                if name != "mimetype" {
                    bail!("Rejected non-canonical mimetype entry path: {name}");
                }
                if saw_mimetype {
                    bail!("Rejected duplicate mimetype entry in EPUB archive");
                }
                saw_mimetype = true;
                continue;
            }
            if entries.contains_key(&name) {
                bail!("Rejected duplicate ZIP entry path: {name}");
            }
            if !seen_lower.insert(name.to_ascii_lowercase()) {
                bail!("Rejected case-colliding ZIP entry path: {name}");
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
                bail!(
                    "ZIP entry '{name}' exceeds maximum allowed uncompressed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)"
                );
            }
            total_bytes = total_bytes
                .checked_add(entry_len)
                .ok_or_else(|| anyhow::anyhow!("EPUB total uncompressed size overflowed"))?;
            if total_bytes > MAX_TOTAL_UNCOMPRESSED_BYTES {
                bail!(
                    "EPUB archive exceeds maximum allowed total uncompressed size ({MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)"
                );
            }
            entries.insert(name, buf);
        }

        let container_xml = entries
            .get("META-INF/container.xml")
            .ok_or_else(|| anyhow::anyhow!("EPUB is missing META-INF/container.xml"))?;
        let raw_opf_path = parse_container_rootfile(container_xml)?;
        let opf_path = percent_decode_path(&raw_opf_path).ok_or_else(|| {
            anyhow::anyhow!("Invalid percent-encoding in OPF rootfile path: {raw_opf_path}")
        })?;
        if !is_safe_zip_path(&opf_path) {
            bail!("Unsafe OPF rootfile path in container.xml: {raw_opf_path}");
        }
        let opf_bytes = entries
            .get(&opf_path)
            .ok_or_else(|| anyhow::anyhow!("OPF rootfile '{opf_path}' not found in archive"))?;
        let opf = parse_opf_document(opf_bytes)?;
        for item in &opf.manifest {
            let href = item.href.trim();
            if href.contains("://") || href.starts_with("data:") || href.starts_with('#') {
                continue;
            }
            if checked_resolve_opf_href(&opf_path, href).is_none() {
                bail!("Unsafe manifest href '{}' in OPF '{opf_path}'", item.href);
            }
        }

        Ok(Self {
            source_path: path.to_path_buf(),
            original_size_bytes: meta.len(),
            opf_path,
            opf,
            entries,
            dirty: false,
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
            bail!("Manifest image item '{manifest_id}' not found");
        }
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
        let media_type = mime_for_image_path(image_path).ok_or_else(|| {
            anyhow::anyhow!("Unsupported image extension: {}", image_path.display())
        })?;
        let meta = fs::metadata(image_path)
            .with_context(|| format!("Unable to read image: {}", image_path.display()))?;
        if meta.len() > MAX_ENTRY_UNCOMPRESSED_BYTES {
            bail!(
                "Image exceeds maximum allowed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes): {}",
                image_path.display()
            );
        }
        let mut bytes = Vec::new();
        File::open(image_path)
            .with_context(|| format!("Unable to read image: {}", image_path.display()))?
            .take(MAX_ENTRY_UNCOMPRESSED_BYTES + 1)
            .read_to_end(&mut bytes)
            .with_context(|| format!("Unable to read image: {}", image_path.display()))?;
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
            bail!("Cannot add an empty image file: {file_name}");
        }
        if bytes.len() as u64 > MAX_ENTRY_UNCOMPRESSED_BYTES {
            bail!(
                "Image '{file_name}' exceeds maximum allowed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)"
            );
        }
        if self.entries.len() >= MAX_ARCHIVE_ENTRIES {
            bail!("EPUB already contains the maximum of {MAX_ARCHIVE_ENTRIES} entries");
        }
        let current_total: u64 = self.entries.values().map(|v| v.len() as u64).sum();
        if current_total.saturating_add(bytes.len() as u64) > MAX_TOTAL_UNCOMPRESSED_BYTES {
            bail!(
                "Adding '{file_name}' would exceed the maximum total uncompressed size ({MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)"
            );
        }
        if let Some(expected) = mime_for_image_path(Path::new(file_name)) {
            if expected != media_type {
                bail!(
                    "Image '{file_name}' extension implies {expected}, not declared {media_type}"
                );
            }
        }
        validate_imported_image(media_type, &bytes)
            .with_context(|| format!("Rejected imported image '{file_name}'"))?;
        let (href, archive_path) =
            next_unique_image_location(&self.opf_path, &self.opf, &self.entries, file_name);
        let id = next_unique_manifest_id(&self.opf, file_name);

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
            .ok_or_else(|| anyhow::anyhow!("Image '{archive_path}' not found in EPUB archive"))?;
        let media_type = mime_for_image_path(Path::new(archive_path))
            .ok_or_else(|| anyhow::anyhow!("Unsupported image extension: {archive_path}"))?;
        validate_imported_image(media_type, bytes)
            .with_context(|| format!("Rejected orphan image '{archive_path}'"))?;
        let file_name = archive_path.rsplit('/').next().unwrap_or(archive_path);
        let id = next_unique_manifest_id(&self.opf, file_name);
        let href = relative_href(&self.opf_path, archive_path);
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
    pub fn remove_image(&mut self, archive_path: &str) -> Result<Vec<String>> {
        let removed_ids: Vec<String> = self
            .opf
            .manifest
            .iter()
            .filter(|item| resolve_opf_href(&self.opf_path, &item.href) == archive_path)
            .map(|item| item.id.clone())
            .collect();

        if !self.entries.contains_key(archive_path) && removed_ids.is_empty() {
            bail!("Image '{archive_path}' not found in EPUB archive");
        }

        let warnings = self.dangling_reference_warnings(archive_path, &removed_ids);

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

    fn dangling_reference_warnings(
        &self,
        archive_path: &str,
        removed_ids: &[String],
    ) -> Vec<String> {
        let file_name = archive_path.rsplit('/').next().unwrap_or(archive_path);
        let hrefs: Vec<String> = self
            .opf
            .manifest
            .iter()
            .filter(|item| removed_ids.contains(&item.id))
            .map(|item| item.href.clone())
            .collect();
        let mut warnings = Vec::new();
        if let Some(guide) = &self.opf.guide_raw {
            if guide.contains(archive_path)
                || hrefs.iter().any(|h| guide.contains(h.as_str()))
                || guide.contains(file_name)
            {
                warnings.push(format!(
                    "OPF guide still references removed image '{archive_path}'"
                ));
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
                || lower.ends_with(".ncx"))
            {
                continue;
            }
            let text = String::from_utf8_lossy(data);
            if text.contains(archive_path)
                || hrefs.iter().any(|h| text.contains(h.as_str()))
                || text.contains(file_name)
            {
                warnings.push(format!(
                    "'{path}' still references removed image '{archive_path}'"
                ));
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

    /// Saves atomically to a chosen destination path using maximum DEFLATE level 9 compression.
    pub fn save_to(&mut self, target_path: &Path, prefs: &Prefs) -> Result<SaveReport> {
        let mut staged_opf = self.opf.clone();
        if prefs.auto_update_modified {
            staged_opf.touch_modified_now();
        }
        let opf_bytes = serialize_opf_document(&staged_opf)?;

        let parent_dir = target_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent_dir)?;

        let mut tmp = NamedTempFile::new_in(parent_dir)
            .with_context(|| format!("Unable to create temp file in {}", parent_dir.display()))?;
        let entry_count = write_max_compressed_epub_with_override(
            tmp.as_file_mut(),
            &self.entries,
            Some((&self.opf_path, &opf_bytes)),
        )?;
        tmp.as_file_mut().flush()?;
        tmp.as_file().sync_all()?;

        let saved_bytes = tmp.as_file().metadata()?.len();
        let original_bytes = self.original_size_bytes;
        tmp.persist(target_path)
            .map_err(|e| anyhow::anyhow!("Atomic save failed: {}", e.error))?;

        self.opf = staged_opf;
        self.entries.insert(self.opf_path.clone(), opf_bytes);
        self.source_path = target_path.to_path_buf();
        self.original_size_bytes = saved_bytes;
        self.dirty = false;

        Ok(SaveReport {
            path: target_path.to_path_buf(),
            original_bytes,
            saved_bytes,
            compression_level: MAX_DEFLATE_LEVEL as u8,
            entry_count,
        })
    }

    pub fn add_meta_entry(&mut self, entry: MetaEntry) {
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
            bail!("Refusing to write non-canonical mimetype entry path: {path}");
        }
        if !is_safe_zip_path(path) {
            bail!("Refusing to write unsafe archive path: {path}");
        }
        if !seen_lower.insert(path.to_ascii_lowercase()) {
            bail!("Refusing to write case-colliding archive path: {path}");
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

pub fn parse_container_rootfile(xml_bytes: &[u8]) -> Result<String> {
    let mut reader = Reader::from_reader(xml_bytes);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == "rootfile" {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == "full-path" {
                            let val = attr.normalized_value(XmlVersion::Implicit1_0)?.into_owned();
                            if !val.trim().is_empty() {
                                return Ok(val.trim().to_string());
                            }
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => bail!("Malformed META-INF/container.xml: {err}"),
            _ => {}
        }
        buf.clear();
    }
    bail!("No <rootfile full-path=\"...\"> found in META-INF/container.xml")
}
