use crate::{
    cover::{
        build_image_inventory_lazy_mut, extract_document_references, has_valid_gzip_header,
        is_referencing_doc, next_unique_image_location_paths, next_unique_manifest_id,
        validate_imported_image,
    },
    error::{EpubError, Result},
    i18n::{fill, Translations},
    metadata::{decode_xml_text, parse_opf_document, serialize_opf_document, OpfDocument},
    types::{
        checked_resolve_opf_href, is_safe_zip_path, mime_for_image_path, percent_decode_path,
        resolve_opf_href, strip_verbatim_prefix, ImageAsset, ManifestItem, MetaEntry, MetaKind,
        Prefs, SaveReport, ValidationIssue,
    },
};
use quick_xml::{events::Event, Reader, XmlVersion};
use std::sync::Arc;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

pub const MIMETYPE_BYTES: &[u8] = b"application/epub+zip";
pub const MAX_DEFLATE_LEVEL: i64 = 9;
const MAX_ARCHIVE_ENTRIES: usize = 10_000;
const MAX_ENTRY_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;
/// Raw on-disk archive copy cap (RV-04): uncompressed cap plus generous ZIP
/// container/header headroom so valid 256 MiB books open while huge corrupt
/// files cannot fill `/tmp`.
const MAX_RAW_ARCHIVE_BYTES: u64 = MAX_TOTAL_UNCOMPRESSED_BYTES + 16 * 1024 * 1024;

/// Non-fatal book warning, rendered localized in the UI (NO-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BookWarning {
    DanglingReference {
        path: String,
        image: String,
    },
    GuideReference {
        image: String,
    },
    NestedFlatten {
        name: String,
    },
    MissingMimetype,
    /// DRM/encryption/font-obfuscation detected at open (NO2-02).
    ProtectedBook,
    /// A referencing document could not be scanned (NO2-06); image
    /// reference counts are partial.
    UnreadableDocument {
        path: String,
    },
}

/// DRM / encryption / font-obfuscation state detected at open (NO2-02).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BookProtection {
    /// Entries listed in `META-INF/encryption.xml` under a real
    /// encryption algorithm (not font obfuscation).
    pub encrypted_entries: BTreeSet<String>,
    /// Font entries obfuscated with the IDPF/Adobe embedding algorithms;
    /// their key derives from `dc:identifier`, so changing the identifier
    /// would break them.
    pub obfuscated_fonts: BTreeSet<String>,
    /// `META-INF/rights.xml` present (Adobe DRM rights document).
    pub has_rights: bool,
}

impl BookProtection {
    pub fn is_protected(&self) -> bool {
        self.has_rights || !self.encrypted_entries.is_empty() || !self.obfuscated_fonts.is_empty()
    }
    /// Whole-save block: recompressing/rewriting a DRM book can corrupt
    /// it. Font-obfuscation-only books may still be saved as long as the
    /// identifier is unchanged (checked separately).
    pub fn blocks_save(&self) -> bool {
        self.has_rights || !self.encrypted_entries.is_empty()
    }
    pub fn is_entry_protected(&self, path: &str) -> bool {
        let normalized = normalize_encryption_uri(path);
        let matches_set = |set: &BTreeSet<String>| {
            set.contains(path)
                || set.contains(&normalized)
                || set
                    .iter()
                    .any(|entry| entry.eq_ignore_ascii_case(&normalized))
        };
        matches_set(&self.encrypted_entries) || matches_set(&self.obfuscated_fonts)
    }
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
            Self::ProtectedBook => tr.warn_protected_book.to_string(),
            Self::UnreadableDocument { path } => fill(tr.warn_unreadable_doc, &[("path", path)]),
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
            Self::ProtectedBook => write!(
                f,
                "Book is protected (DRM/encryption/obfuscated fonts); corrupting edits are blocked"
            ),
            Self::UnreadableDocument { path } => {
                write!(
                    f,
                    "'{path}' could not be scanned; reference counts are partial"
                )
            }
        }
    }
}

/// Removes directories created for a save target when the save does not
/// complete (NO2-15). Only empty directories are removed (`remove_dir`
/// fails on non-empty), deepest first.
struct CreatedDirsGuard {
    dirs: Vec<PathBuf>,
    armed: bool,
}

impl CreatedDirsGuard {
    fn for_parent(parent: &Path) -> Self {
        let mut dirs = Vec::new();
        let mut current = Some(parent);
        while let Some(dir) = current {
            if dir.exists() {
                break;
            }
            dirs.push(dir.to_path_buf());
            current = dir.parent().filter(|p| !p.as_os_str().is_empty());
        }
        Self { dirs, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for CreatedDirsGuard {
    fn drop(&mut self) {
        if self.armed {
            for dir in &self.dirs {
                // Retry briefly: on Windows a just-closed temp file can
                // keep its directory busy for a moment.
                for _ in 0..5 {
                    if fs::remove_dir(dir).is_ok() || !dir.exists() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        }
    }
}

/// On-disk identity captured at open/save for external-change detection
/// (NO-01 / RV-16): byte length + mtime + dual independent 64-bit hashes
/// (128-bit digest) with zero extra dependencies.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SourceFingerprint {
    len: u64,
    hash: (u64, u64),
}

struct Digest128 {
    a: u64,
    b: u64,
}

impl Digest128 {
    fn new() -> Self {
        Self {
            a: 0xcbf2_9ce4_8422_2325,
            b: 0x9e37_79b9_7f4a_7c15,
        }
    }
    fn update(&mut self, bytes: &[u8]) {
        // 8-byte lanes (NO2-15): the byte-wise loop was the slowest part
        // of open/save fingerprinting on large books. Hash values are
        // session-local (open/save comparison), so the change is safe.
        let (chunks, remainder) = bytes.as_chunks::<8>();
        for chunk in chunks {
            let lane = u64::from_le_bytes(*chunk);
            self.a = (self.a ^ lane).wrapping_mul(0x0000_0100_0000_01b3);
            self.b = (self.b.rotate_left(7) ^ lane.wrapping_mul(0xbf58_476d_1ce4_e5b9))
                .wrapping_mul(0x94d0_49bb_1331_11eb);
        }
        for &byte in remainder {
            self.a ^= u64::from(byte);
            self.a = self.a.wrapping_mul(0x0000_0100_0000_01b3);
            self.b = self.b.rotate_left(7) ^ u64::from(byte).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            self.b = self.b.wrapping_mul(0x94d0_49bb_1331_11eb);
        }
    }
    fn finish(self) -> (u64, u64) {
        (self.a, self.b)
    }
}

fn fingerprint_reader<R: Read>(mut reader: R) -> Result<(u64, (u64, u64))> {
    let mut hasher = Digest128::new();
    let mut total = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total = total.saturating_add(n as u64);
    }
    Ok((total, hasher.finish()))
}

fn fingerprint_matches(path: &Path, expected: &SourceFingerprint) -> Result<bool> {
    let file = File::open(path)
        .map_err(|e| EpubError::io(format!("Unable to open EPUB file {}: {e}", path.display())))?;
    let meta = file.metadata().map_err(|e| {
        EpubError::io(format!(
            "Unable to read file metadata {}: {e}",
            path.display()
        ))
    })?;
    if meta.len() > MAX_RAW_ARCHIVE_BYTES || meta.len() != expected.len {
        return Ok(false);
    }
    let (len, hash) = fingerprint_reader(file.take(MAX_RAW_ARCHIVE_BYTES + 1))?;
    Ok(len == expected.len && hash == expected.hash)
}

/// Where an entry's bytes live (NO-04 / RV-02). Unmodified entries stay in
/// the source archive and are read on demand; in-memory entries are shared
/// via `Arc<[u8]>` so cloning an `UndoSnapshot` is truly O(1) for both
/// `Archive` and `Memory` entries.
#[derive(Clone, Debug)]
enum EntryData {
    Archive { index: usize, size: u64 },
    Memory(Arc<[u8]>),
}

impl EntryData {
    fn size(&self) -> u64 {
        match self {
            Self::Archive { size, .. } => *size,
            Self::Memory(bytes) => bytes.len() as u64,
        }
    }
    fn memory_entry(&self) -> Option<(usize, u64)> {
        match self {
            Self::Archive { .. } => None,
            Self::Memory(bytes) => {
                Some((Arc::as_ptr(bytes) as *const u8 as usize, bytes.len() as u64))
            }
        }
    }
}

/// Metadata index entry for one archive member (NO-04).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryMeta {
    pub path: String,
    pub size: u64,
    pub in_memory: bool,
}

/// Persistent (functional) ordered map from archive path to entry data,
/// implemented as a treap with path-copying updates (NO2-03). Cloning is
/// O(1) — undo snapshots share the tree — and insert/remove copy only the
/// O(log n) nodes on the search path, so a snapshot per edit stays cheap
/// even for 10,000-entry books. Iteration is in sorted key order, matching
/// the previous `BTreeMap` behaviour (save order, inventory order).
#[derive(Clone, Debug, Default)]
struct EntryMap {
    root: Option<Arc<EntryNode>>,
    len: usize,
}

#[derive(Debug)]
struct EntryNode {
    key: String,
    data: EntryData,
    priority: u64,
    left: Option<Arc<EntryNode>>,
    right: Option<Arc<EntryNode>>,
}

/// Deterministic priority from the key (FNV-1a + splitmix64 finalizer) so
/// tree shape depends only on the key set, never on insertion order.
fn entry_priority(key: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash ^= hash >> 30;
    hash = hash.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash ^= hash >> 27;
    hash = hash.wrapping_mul(0x94d0_49bb_1331_11eb);
    hash ^ (hash >> 31)
}

fn treap_insert(
    node: &Option<Arc<EntryNode>>,
    key: String,
    data: EntryData,
) -> (Arc<EntryNode>, Option<EntryData>) {
    match node {
        None => {
            let priority = entry_priority(&key);
            (
                Arc::new(EntryNode {
                    key,
                    data,
                    priority,
                    left: None,
                    right: None,
                }),
                None,
            )
        }
        Some(current) => {
            if key == current.key {
                let old = current.data.clone();
                (
                    Arc::new(EntryNode {
                        key,
                        data,
                        priority: current.priority,
                        left: current.left.clone(),
                        right: current.right.clone(),
                    }),
                    Some(old),
                )
            } else if entry_priority(&key) > current.priority {
                // New node becomes root; split existing tree around key.
                let (left, right) = treap_split(node, &key);
                let priority = entry_priority(&key);
                (
                    Arc::new(EntryNode {
                        key,
                        data,
                        priority,
                        left,
                        right,
                    }),
                    None,
                )
            } else if key < current.key {
                let (left, old) = treap_insert(&current.left, key, data);
                (
                    Arc::new(EntryNode {
                        key: current.key.clone(),
                        data: current.data.clone(),
                        priority: current.priority,
                        left: Some(left),
                        right: current.right.clone(),
                    }),
                    old,
                )
            } else {
                let (right, old) = treap_insert(&current.right, key, data);
                (
                    Arc::new(EntryNode {
                        key: current.key.clone(),
                        data: current.data.clone(),
                        priority: current.priority,
                        left: current.left.clone(),
                        right: Some(right),
                    }),
                    old,
                )
            }
        }
    }
}

/// Splits into (< key, > key); `key` itself is dropped (insert replaces).
fn treap_split(
    node: &Option<Arc<EntryNode>>,
    key: &str,
) -> (Option<Arc<EntryNode>>, Option<Arc<EntryNode>>) {
    match node {
        None => (None, None),
        Some(current) => {
            if key == current.key {
                (current.left.clone(), current.right.clone())
            } else if key < current.key.as_str() {
                let (left, right) = treap_split(&current.left, key);
                (
                    left,
                    Some(Arc::new(EntryNode {
                        key: current.key.clone(),
                        data: current.data.clone(),
                        priority: current.priority,
                        left: right,
                        right: current.right.clone(),
                    })),
                )
            } else {
                let (left, right) = treap_split(&current.right, key);
                (
                    Some(Arc::new(EntryNode {
                        key: current.key.clone(),
                        data: current.data.clone(),
                        priority: current.priority,
                        left: current.left.clone(),
                        right: left,
                    })),
                    right,
                )
            }
        }
    }
}

fn treap_merge(
    left: &Option<Arc<EntryNode>>,
    right: &Option<Arc<EntryNode>>,
) -> Option<Arc<EntryNode>> {
    match (left, right) {
        (None, _) => right.clone(),
        (_, None) => left.clone(),
        (Some(l), Some(r)) => {
            if l.priority > r.priority {
                Some(Arc::new(EntryNode {
                    key: l.key.clone(),
                    data: l.data.clone(),
                    priority: l.priority,
                    left: l.left.clone(),
                    right: treap_merge(&l.right, right),
                }))
            } else {
                Some(Arc::new(EntryNode {
                    key: r.key.clone(),
                    data: r.data.clone(),
                    priority: r.priority,
                    left: treap_merge(left, &r.left),
                    right: r.right.clone(),
                }))
            }
        }
    }
}

fn treap_remove(
    node: &Option<Arc<EntryNode>>,
    key: &str,
) -> (Option<Arc<EntryNode>>, Option<EntryData>) {
    match node {
        None => (None, None),
        Some(current) => {
            if key == current.key {
                (
                    treap_merge(&current.left, &current.right),
                    Some(current.data.clone()),
                )
            } else if key < current.key.as_str() {
                let (left, old) = treap_remove(&current.left, key);
                (
                    Some(Arc::new(EntryNode {
                        key: current.key.clone(),
                        data: current.data.clone(),
                        priority: current.priority,
                        left,
                        right: current.right.clone(),
                    })),
                    old,
                )
            } else {
                let (right, old) = treap_remove(&current.right, key);
                (
                    Some(Arc::new(EntryNode {
                        key: current.key.clone(),
                        data: current.data.clone(),
                        priority: current.priority,
                        left: current.left.clone(),
                        right,
                    })),
                    old,
                )
            }
        }
    }
}

struct EntryIter<'a> {
    stack: Vec<&'a EntryNode>,
}

impl<'a> Iterator for EntryIter<'a> {
    type Item = (&'a String, &'a EntryData);

    fn next(&mut self) -> Option<Self::Item> {
        let node = self.stack.pop()?;
        let mut current = node.right.as_deref();
        while let Some(next) = current {
            self.stack.push(next);
            current = next.left.as_deref();
        }
        Some((&node.key, &node.data))
    }
}

impl EntryMap {
    fn len(&self) -> usize {
        self.len
    }

    fn get(&self, key: &str) -> Option<&EntryData> {
        let mut current = self.root.as_deref();
        while let Some(node) = current {
            match key.cmp(node.key.as_str()) {
                std::cmp::Ordering::Equal => return Some(&node.data),
                std::cmp::Ordering::Less => current = node.left.as_deref(),
                std::cmp::Ordering::Greater => current = node.right.as_deref(),
            }
        }
        None
    }

    fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    fn insert(&mut self, key: String, data: EntryData) -> Option<EntryData> {
        let (root, old) = treap_insert(&self.root, key, data);
        if old.is_none() {
            self.len += 1;
        }
        self.root = Some(root);
        old
    }

    fn remove(&mut self, key: &str) -> Option<EntryData> {
        let (root, old) = treap_remove(&self.root, key);
        if old.is_some() {
            self.len -= 1;
        }
        self.root = root;
        old
    }

    fn iter(&self) -> EntryIter<'_> {
        let mut stack = Vec::new();
        let mut current = self.root.as_deref();
        while let Some(node) = current {
            stack.push(node);
            current = node.left.as_deref();
        }
        EntryIter { stack }
    }

    fn keys(&self) -> impl Iterator<Item = &String> {
        self.iter().map(|(key, _)| key)
    }

    fn values(&self) -> impl Iterator<Item = &EntryData> {
        self.iter().map(|(_, data)| data)
    }
}

#[derive(Clone, Debug)]
struct UndoSnapshot {
    opf: Arc<OpfDocument>,
    entries: EntryMap,
}

const MAX_UNDO_SNAPSHOTS: usize = 30;

/// In-memory representation of a single open EPUB file.
#[derive(Clone, Debug)]
pub struct EpubBook {
    source_path: PathBuf,
    original_size_bytes: u64,
    opf_path: String,
    opf: Arc<OpfDocument>,
    /// Entry index keyed by normalized archive path (excluding
    /// `mimetype`, which is always written first). Unmodified entries
    /// are lazy references into the source archive (NO-04).
    entries: EntryMap,
    dirty: bool,
    /// Immutable snapshot of the source archive on disk (NO-04): lazy
    /// entries read from here, so external edits to the source cannot
    /// change bytes under the book and Save-As still works (NO-01).
    /// Tradeoff: one archive-sized temp file instead of RAM copies.
    backing: Option<Arc<NamedTempFile>>,
    fingerprint: Option<SourceFingerprint>,
    warnings: Vec<BookWarning>,
    protection: BookProtection,
    original_identifier: Option<String>,
    undo_stack: std::collections::VecDeque<UndoSnapshot>,
    edit_revision: u64,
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
        self.edit_revision = self.edit_revision.wrapping_add(1);
        Arc::make_mut(&mut self.opf)
    }
    /// Monotonic revision counter bumped on every book mutation/undo/save so
    /// UI caches (validation, OPF XML preview) skip per-frame work (RV-14).
    pub(crate) fn edit_revision(&self) -> u64 {
        self.edit_revision
    }
    /// Applies post-save state from an undo-less save worker clone while
    /// keeping `self.undo_stack` intact (R3-01).
    pub(crate) fn apply_saved_state(&mut self, saved: EpubBook) {
        self.opf = saved.opf;
        self.entries = saved.entries;
        self.source_path = saved.source_path;
        self.original_size_bytes = saved.original_size_bytes;
        self.dirty = saved.dirty;
        self.edit_revision = saved.edit_revision;
        self.fingerprint = saved.fingerprint;
        self.warnings = saved.warnings;
    }
    /// Entry metadata index (NO-04): paths and sizes without loading bytes.
    pub fn entry_index(&self) -> Vec<EntryMeta> {
        self.entries
            .iter()
            .map(|(path, data)| EntryMeta {
                path: path.clone(),
                size: data.size(),
                in_memory: matches!(data, EntryData::Memory(_)),
            })
            .collect()
    }
    pub fn contains_entry(&self, path: &str) -> bool {
        self.entries.contains_key(path)
    }
    pub fn entry_size(&self, path: &str) -> Option<u64> {
        self.entries.get(path).map(EntryData::size)
    }
    /// Distinct bytes currently held in RAM for entries (NO-04 / RV-02):
    /// deduplicates `Arc` allocations shared across undo snapshots.
    pub fn materialized_entry_bytes(&self) -> u64 {
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        let mut total = 0u64;
        for data in self
            .entries
            .values()
            .chain(self.undo_stack.iter().flat_map(|s| s.entries.values()))
        {
            if let Some((ptr, len)) = data.memory_entry() {
                if seen.insert(ptr) {
                    total = total.saturating_add(len);
                }
            }
        }
        total
    }
    /// Reads one entry on demand (NO-04), verifying the per-entry cap on
    /// the actual bytes, not only the archive header.
    pub fn read_entry(&self, path: &str) -> Result<Option<Vec<u8>>> {
        let mut archive = None;
        self.read_entry_with_archive(&mut archive, path)
    }
    /// Reads at most `max_bytes` from the start of an entry (NO2-01):
    /// image-header sniffing must not decompress a whole image.
    pub fn read_entry_prefix(&self, path: &str, max_bytes: usize) -> Result<Option<Vec<u8>>> {
        let mut archive = None;
        self.read_entry_prefix_with_archive(&mut archive, path, max_bytes)
    }

    fn read_entry_prefix_with_archive(
        &self,
        archive: &mut Option<ZipArchive<BufReader<File>>>,
        path: &str,
        max_bytes: usize,
    ) -> Result<Option<Vec<u8>>> {
        match self.entries.get(path) {
            None => Ok(None),
            Some(EntryData::Memory(bytes)) => {
                Ok(Some(bytes[..bytes.len().min(max_bytes)].to_vec()))
            }
            Some(EntryData::Archive { index, .. }) => {
                if archive.is_none() {
                    *archive = Some(self.open_source_archive()?);
                }
                let zip = archive.as_mut().expect("archive opened above");
                let entry = zip.by_index(*index)?;
                let mut buf = Vec::new();
                entry.take(max_bytes as u64).read_to_end(&mut buf)?;
                Ok(Some(buf))
            }
        }
    }

    /// Internal reader that reuses a single open `ZipArchive` across loops (RV-03).
    fn read_entry_with_archive(
        &self,
        archive: &mut Option<ZipArchive<BufReader<File>>>,
        path: &str,
    ) -> Result<Option<Vec<u8>>> {
        match self.entries.get(path) {
            None => Ok(None),
            Some(EntryData::Memory(bytes)) => Ok(Some(bytes.to_vec())),
            Some(EntryData::Archive { index, .. }) => {
                if archive.is_none() {
                    *archive = Some(self.open_source_archive()?);
                }
                let zip = archive.as_mut().expect("archive opened above");
                let entry = zip.by_index(*index)?;
                Ok(Some(read_entry_capped(entry, path)?))
            }
        }
    }
    fn open_source_archive(&self) -> Result<ZipArchive<BufReader<File>>> {
        let path = match &self.backing {
            Some(backing) => backing.path().to_path_buf(),
            None => self.source_path.clone(),
        };
        let file = File::open(&path).map_err(|e| {
            EpubError::io(format!("Unable to open EPUB file {}: {e}", path.display()))
        })?;
        ZipArchive::new(BufReader::new(file)).map_err(|e| EpubError::InvalidArchive {
            detail: format!("{}: {e}", path.display()),
        })
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn warnings(&self) -> &[BookWarning] {
        &self.warnings
    }
    /// DRM/encryption/font-obfuscation state detected at open (NO2-02).
    pub fn protection(&self) -> &BookProtection {
        &self.protection
    }
    /// Clone for background workers/save without the undo stack
    /// (NO2-03): snapshots are not needed off-thread and cloning them
    /// was pure allocation.
    pub fn clone_without_undo(&self) -> Self {
        let mut clone = self.clone();
        clone.undo_stack.clear();
        clone.undo_stack.shrink_to_fit();
        clone
    }
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Mutable OPF access for edits: snapshots for undo and marks dirty
    /// internally (NO-05/NO-15), so callers cannot forget either.
    pub fn edit_opf(&mut self, edit: impl FnOnce(&mut OpfDocument)) {
        self.push_undo_snapshot();
        edit(Arc::make_mut(&mut self.opf));
        self.dirty = true;
        self.edit_revision = self.edit_revision.wrapping_add(1);
    }

    /// Snapshots current state for undo without otherwise changing it.
    /// Discrete actions call this via the mutating methods; text editing
    /// calls it once per edit session from the UI.
    pub fn push_undo_snapshot(&mut self) {
        self.undo_stack.push_back(UndoSnapshot {
            opf: self.opf.clone(),
            entries: self.entries.clone(),
        });
        if self.undo_stack.len() > MAX_UNDO_SNAPSHOTS {
            self.undo_stack.pop_front();
        }
    }

    /// Restores the most recent snapshot (NO-05). Returns false when empty.
    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.undo_stack.pop_back() else {
            return false;
        };
        self.opf = snapshot.opf;
        self.entries = snapshot.entries;
        self.dirty = true;
        self.edit_revision = self.edit_revision.wrapping_add(1);
        true
    }

    /// Pre-save validation (NO-05): required Dublin Core fields, empty
    /// values, duplicate manifest IDs, missing manifest files, dangling
    /// cover, and a unique-identifier that resolves to no metadata entry.
    pub fn validate(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        for tag in ["dc:identifier", "dc:title", "dc:language"] {
            if !self
                .opf
                .metadata
                .iter()
                .any(|m| m.kind == MetaKind::DublinCore && m.name == tag)
            {
                issues.push(ValidationIssue::MissingField {
                    field: tag.to_string(),
                });
            }
        }
        if let Some(uid) = self.opf.unique_identifier_id() {
            if !self.opf.metadata.iter().any(|m| m.id() == Some(uid)) {
                issues.push(ValidationIssue::DanglingUniqueIdentifier {
                    uid: uid.to_string(),
                });
            }
        }
        let mut seen_meta_ids: BTreeSet<&str> = BTreeSet::new();
        for entry in &self.opf.metadata {
            if let Some(id) = entry.id() {
                if !seen_meta_ids.insert(id) {
                    issues.push(ValidationIssue::DuplicateMetadataId { id: id.to_string() });
                }
            }
            if entry.kind == MetaKind::DublinCore && entry.value.trim().is_empty() {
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
            if item.media_type.trim().is_empty() {
                issues.push(ValidationIssue::EmptyField {
                    field: "manifest item media-type".to_string(),
                });
            }
            if !seen_ids.insert(item.id.as_str()) {
                issues.push(ValidationIssue::DuplicateManifestId {
                    id: item.id.clone(),
                });
            }
            let href = item.href.trim();
            if href.starts_with('#') {
                continue;
            }
            if let Some(scheme) = uri_scheme(href) {
                if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
                    if !item.has_property("remote-resources") {
                        issues.push(ValidationIssue::MissingRemoteResourcesProperty {
                            id: item.id.clone(),
                        });
                    }
                } else if !scheme.eq_ignore_ascii_case("data") {
                    issues.push(ValidationIssue::UnsafeManifestHref {
                        path: item.href.clone(),
                    });
                }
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
        for idref in parse_spine_idrefs(self.opf.spine_raw()) {
            if !seen_ids.contains(idref.as_str()) {
                issues.push(ValidationIssue::DanglingSpineIdref { idref });
            }
        }
        if let Some(cover_id) = self.opf.active_cover_id() {
            if !self.opf.manifest.iter().any(|i| i.id == cover_id) {
                issues.push(ValidationIssue::DanglingCover { id: cover_id });
            }
        }
        issues
    }

    /// One-click repair for `DanglingUniqueIdentifier`: set `id` on an
    /// un-ID'd (or unrefined) `dc:identifier` entry to the package
    /// unique-identifier value. Refuses to overwrite an `id` that is already
    /// targeted by `<meta refines="#...">`.
    pub fn fix_dangling_unique_identifier(&mut self) -> bool {
        let Some(uid) = self.opf.unique_identifier_id().map(str::to_string) else {
            return false;
        };
        if self
            .opf
            .metadata
            .iter()
            .any(|m| m.id() == Some(uid.as_str()))
        {
            return false;
        }
        let refined_ids: BTreeSet<String> = self
            .opf
            .metadata
            .iter()
            .filter_map(|m| m.refines())
            .map(|r| r.trim().trim_start_matches('#').to_string())
            .collect();
        let target_uid = self
            .opf
            .metadata
            .iter()
            .find(|m| {
                m.kind == MetaKind::DublinCore && m.name == "dc:identifier" && m.id().is_none()
            })
            .or_else(|| {
                self.opf.metadata.iter().find(|m| {
                    m.kind == MetaKind::DublinCore
                        && m.name == "dc:identifier"
                        && m.id().is_some_and(|id| !refined_ids.contains(id))
                })
            })
            .map(|m| m.uid);
        let Some(target_uid) = target_uid else {
            return false;
        };
        self.edit_opf(|opf| {
            if let Some(entry) = opf.metadata.iter_mut().find(|m| m.uid == target_uid) {
                entry.attrs.insert("id".to_string(), uid);
            }
        });
        true
    }

    pub fn open(path: &Path) -> Result<Self> {
        // RV-04: single open, single streaming read into temp backing file,
        // hashing inline while enforcing a raw archive copy cap. Eliminates
        // the double full-file read and the check-then-copy TOCTOU window.
        let mut src = File::open(path).map_err(|e| {
            EpubError::io(format!("Unable to open EPUB file {}: {e}", path.display()))
        })?;
        let meta = src.metadata().map_err(|e| {
            EpubError::io(format!(
                "Unable to read file metadata {}: {e}",
                path.display()
            ))
        })?;
        if meta.len() > MAX_RAW_ARCHIVE_BYTES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "EPUB file exceeds maximum allowed archive size ({MAX_RAW_ARCHIVE_BYTES} bytes)"
                ),
            });
        }
        let mut backing = NamedTempFile::new().map_err(|e| EpubError::io(e.to_string()))?;
        let (copied_bytes, hash) = {
            let mut hasher = Digest128::new();
            let mut buf = [0u8; 64 * 1024];
            let mut total = 0u64;
            let dst = backing.as_file_mut();
            loop {
                let n = src.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                total = total
                    .checked_add(n as u64)
                    .ok_or_else(|| EpubError::TooLarge {
                        detail: "EPUB file size overflowed".to_string(),
                    })?;
                if total > MAX_RAW_ARCHIVE_BYTES {
                    return Err(EpubError::TooLarge {
                        detail: format!(
                            "EPUB file exceeds maximum allowed archive size ({MAX_RAW_ARCHIVE_BYTES} bytes)"
                        ),
                    });
                }
                hasher.update(&buf[..n]);
                dst.write_all(&buf[..n])?;
            }
            dst.flush()?;
            (total, hasher.finish())
        };
        let fingerprint = SourceFingerprint {
            len: copied_bytes,
            hash,
        };
        let backing = Arc::new(backing);
        let file = File::open(backing.path()).map_err(|e| {
            EpubError::io(format!("Unable to open EPUB file {}: {e}", path.display()))
        })?;
        let mut archive =
            ZipArchive::new(BufReader::new(file)).map_err(|e| EpubError::InvalidArchive {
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

        // NO-04: build the entry index from archive headers; only
        // mimetype/container/OPF bytes are read at open. Header sizes are
        // pre-checked here and re-verified against actual bytes on every
        // read/save, so a lying header cannot bypass the caps.
        let mut entries = EntryMap::default();
        let mut seen_lower: BTreeSet<String> = BTreeSet::new();
        let mut saw_mimetype = false;
        let mut total_bytes = 0u64;
        let mut container_idx: Option<usize> = None;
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
            if !seen_lower.insert(name.to_lowercase()) {
                return Err(EpubError::DuplicateEntry { path: name });
            }
            let entry_len = entry.size();
            track_zip_entry_bytes(&name, entry_len, &mut total_bytes)?;
            if name == "META-INF/container.xml" {
                container_idx = Some(idx);
            }
            entries.insert(
                name,
                EntryData::Archive {
                    index: idx,
                    size: entry_len,
                },
            );
        }

        let container_idx = container_idx.ok_or_else(|| EpubError::Missing {
            path: "META-INF/container.xml".to_string(),
        })?;
        let container_xml =
            read_entry_capped(archive.by_index(container_idx)?, "META-INF/container.xml")?;
        let raw_opf_path = parse_container_rootfile(&container_xml)?;
        let opf_path =
            percent_decode_path(&raw_opf_path).ok_or_else(|| EpubError::InvalidContainer {
                detail: format!("Invalid percent-encoding in OPF rootfile path: {raw_opf_path}"),
            })?;
        if !is_safe_zip_path(&opf_path) {
            return Err(EpubError::UnsafePath { path: raw_opf_path });
        }
        let opf_idx = match entries.get(&opf_path) {
            Some(EntryData::Archive { index, .. }) => *index,
            _ => {
                return Err(EpubError::Missing {
                    path: opf_path.clone(),
                })
            }
        };
        let opf_bytes = read_entry_capped(archive.by_index(opf_idx)?, &opf_path)?;
        let opf = parse_opf_document(&opf_bytes)?;
        for item in &opf.manifest {
            let href = item.href.trim();
            if href.starts_with('#') || uri_scheme(href).is_some() {
                continue;
            }
            if checked_resolve_opf_href(&opf_path, href).is_none() {
                return Err(EpubError::UnsafePath {
                    path: item.href.clone(),
                });
            }
        }

        // NO2-02: detect DRM/encryption/font-obfuscation before any edit.
        let protection = detect_protection(&entries, &mut archive);
        let original_identifier = unique_identifier_value(&opf);
        let mut warnings = Vec::new();
        if protection.is_protected() {
            warnings.push(BookWarning::ProtectedBook);
        }
        if !saw_mimetype {
            // Missing mimetype is repairable on save (written correctly),
            // so warn instead of rejecting; wrong content rejects above.
            warnings.push(BookWarning::MissingMimetype);
        }
        Ok(Self {
            source_path: path.to_path_buf(),
            original_size_bytes: copied_bytes,
            opf_path,
            opf: Arc::new(opf),
            entries,
            dirty: false,
            backing: Some(backing),
            fingerprint: Some(fingerprint),
            warnings,
            protection,
            original_identifier,
            undo_stack: std::collections::VecDeque::new(),
            edit_revision: 0,
        })
    }

    /// Returns all image files inside the EPUB (manifest images plus any orphan image files).
    pub fn list_images(&self) -> Vec<ImageAsset> {
        self.list_images_with_warnings().0
    }

    /// Image inventory plus scan warnings (NO2-01/NO2-06): image
    /// dimensions come from a bounded header prefix, referencing
    /// documents are read once, and documents that cannot be read are
    /// reported instead of silently undercounting references. Callers
    /// on the UI thread should run this on a worker.
    pub fn list_images_with_warnings(&self) -> (Vec<ImageAsset>, Vec<BookWarning>) {
        let sizes: BTreeMap<String, u64> = self
            .entries
            .iter()
            .map(|(path, data)| (path.clone(), data.size()))
            .collect();
        // RV-03: reuse one open ZipArchive across the entire inventory pass.
        let mut archive = None;
        let (assets, unreadable) = {
            // Two closures cannot both mutably borrow `archive`; read
            // documents first into the reference index via one closure
            // that also serves prefixes by reopening lazily is wasteful,
            // so use a RefCell for the shared handle.
            let archive_cell = std::cell::RefCell::new(&mut archive);
            let mut read = |path: &str| {
                let mut guard = archive_cell.borrow_mut();
                self.read_entry_with_archive(&mut guard, path)
                    .ok()
                    .flatten()
            };
            let mut read_prefix = |path: &str, max: usize| {
                let mut guard = archive_cell.borrow_mut();
                self.read_entry_prefix_with_archive(&mut guard, path, max)
                    .ok()
                    .flatten()
            };
            build_image_inventory_lazy_mut(
                &self.opf_path,
                &self.opf,
                &sizes,
                &mut read,
                &mut read_prefix,
            )
        };
        let warnings = unreadable
            .into_iter()
            .map(|path| BookWarning::UnreadableDocument { path })
            .collect();
        (assets, warnings)
    }

    /// Sets the active cover image using Sigil-compatible EPUB 2 & 3 semantics.
    pub fn set_cover(&mut self, manifest_id: &str, write_epub2_fallback: bool) -> Result<()> {
        // NO2-02: never re-point the cover at an encrypted entry.
        if let Some(item) = self.opf.manifest.iter().find(|i| i.id == manifest_id) {
            let path = resolve_opf_href(&self.opf_path, &item.href);
            if self.protection.is_entry_protected(&path) {
                return Err(EpubError::ProtectedBook);
            }
        }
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
        Arc::make_mut(&mut self.opf).set_cover_id(manifest_id, write_epub2_fallback);
        self.dirty = true;
        self.edit_revision = self.edit_revision.wrapping_add(1);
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
        if !meta.is_file() {
            return Err(EpubError::io(format!(
                "Image path is not a regular file: {}",
                image_path.display()
            )));
        }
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
        if bytes.len() as u64 > MAX_ENTRY_UNCOMPRESSED_BYTES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "Image exceeds maximum allowed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes): {}",
                    image_path.display()
                ),
            });
        }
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
        let current_total: u64 = self
            .entries
            .values()
            .map(EntryData::size)
            .try_fold(0u64, |acc, s| acc.checked_add(s))
            .ok_or_else(|| EpubError::TooLarge {
                detail: "EPUB total uncompressed size overflowed".to_string(),
            })?;
        let next_total = current_total
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| EpubError::TooLarge {
                detail: "EPUB total uncompressed size overflowed".to_string(),
            })?;
        if next_total > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "EPUB archive exceeds maximum allowed total uncompressed size ({MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)"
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
        check_svg_extension_match(file_name, media_type, &bytes)?;
        validate_imported_image(media_type, &bytes).map_err(|e| match e {
            EpubError::ImageRejected { detail } => {
                EpubError::image_rejected(format!("{file_name}: {detail}"))
            }
            other => other,
        })?;
        let existing_paths: BTreeSet<String> = self.entries.keys().cloned().collect();
        let (href, archive_path) =
            next_unique_image_location_paths(&self.opf_path, &self.opf, &existing_paths, file_name);
        let id = next_unique_manifest_id(&self.opf, file_name);

        self.push_undo_snapshot();
        self.entries
            .insert(archive_path, EntryData::Memory(Arc::from(bytes)));
        Arc::make_mut(&mut self.opf).manifest.push(ManifestItem {
            id: id.clone(),
            href,
            media_type: media_type.to_string(),
            properties: None,
        });

        if make_cover {
            Arc::make_mut(&mut self.opf).set_cover_id(&id, write_epub2_fallback);
        }
        self.dirty = true;
        self.edit_revision = self.edit_revision.wrapping_add(1);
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
        if self.protection.is_entry_protected(archive_path) {
            return Err(EpubError::ProtectedBook);
        }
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
            .read_entry(archive_path)?
            .ok_or_else(|| EpubError::NotFound {
                path: archive_path.to_string(),
            })?;
        let media_type = mime_for_image_path(Path::new(archive_path)).ok_or_else(|| {
            EpubError::UnsupportedImage {
                path: archive_path.to_string(),
            }
        })?;
        check_svg_extension_match(archive_path, media_type, &bytes)?;
        validate_imported_image(media_type, &bytes).map_err(|e| match e {
            EpubError::ImageRejected { detail } => {
                EpubError::image_rejected(format!("{archive_path}: {detail}"))
            }
            other => other,
        })?;
        let file_name = archive_path.rsplit('/').next().unwrap_or(archive_path);
        let id = next_unique_manifest_id(&self.opf, file_name);
        let href = relative_href(&self.opf_path, archive_path);
        self.push_undo_snapshot();
        Arc::make_mut(&mut self.opf).manifest.push(ManifestItem {
            id: id.clone(),
            href,
            media_type: media_type.to_string(),
            properties: None,
        });
        if make_cover {
            Arc::make_mut(&mut self.opf).set_cover_id(&id, write_epub2_fallback);
        }
        self.dirty = true;
        self.edit_revision = self.edit_revision.wrapping_add(1);
        Ok(id)
    }

    /// Removes any image file (manifest-tracked or orphan) from the EPUB,
    /// removing *all* manifest items for the path, purging their preserved
    /// extra attributes, cleaning cover references, and returning warnings
    /// for guide/XHTML/CSS/NCX references that would dangle (NO-06).
    pub fn remove_image(&mut self, archive_path: &str) -> Result<Vec<BookWarning>> {
        if self.protection.is_entry_protected(archive_path) {
            return Err(EpubError::ProtectedBook);
        }
        let mut id_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut removed_occurrences: Vec<(String, usize)> = Vec::new();
        let mut removed_indices: BTreeSet<usize> = BTreeSet::new();
        let mut removed_ids: BTreeSet<String> = BTreeSet::new();
        for (idx, item) in self.opf.manifest.iter().enumerate() {
            let occ = *id_counts
                .entry(item.id.clone())
                .and_modify(|c| *c += 1)
                .or_insert(0);
            if resolve_opf_href(&self.opf_path, &item.href) == archive_path {
                removed_occurrences.push((item.id.clone(), occ));
                removed_indices.insert(idx);
                removed_ids.insert(item.id.clone());
            }
        }

        if !self.entries.contains_key(archive_path) && removed_indices.is_empty() {
            return Err(EpubError::NotFound {
                path: archive_path.to_string(),
            });
        }

        let warnings = self.dangling_reference_warnings(archive_path);
        self.push_undo_snapshot();

        self.entries.remove(archive_path);
        if !removed_indices.is_empty() {
            let mut idx = 0usize;
            Arc::make_mut(&mut self.opf).manifest.retain(|_| {
                let keep = !removed_indices.contains(&idx);
                idx += 1;
                keep
            });
            for id in &removed_ids {
                // Keep cover references if another manifest item at a different
                // path still shares the same duplicate ID.
                if !self.opf.manifest.iter().any(|item| item.id == *id) {
                    Arc::make_mut(&mut self.opf).clear_cover_if_matches(id);
                }
            }
            Arc::make_mut(&mut self.opf)
                .purge_and_reindex_manifest_extra_attrs(&removed_occurrences);
        }
        self.dirty = true;
        self.edit_revision = self.edit_revision.wrapping_add(1);
        Ok(warnings)
    }

    pub(crate) fn has_guide_reference(&self, archive_path: &str) -> bool {
        self.opf.guide_raw().is_some_and(|guide| {
            extract_document_references(&self.opf_path, guide)
                .iter()
                .any(|r| r == archive_path)
        })
    }

    fn dangling_reference_warnings(&self, archive_path: &str) -> Vec<BookWarning> {
        // NO-10 / RV-03 / RV-17: reuse cover::is_referencing_doc and one
        // ZipArchive handle across the whole scan.
        let mut warnings = Vec::new();
        if self.has_guide_reference(archive_path) {
            warnings.push(BookWarning::GuideReference {
                image: archive_path.to_string(),
            });
        }
        let mut archive = None;
        for path in self.entries.keys() {
            if path == archive_path || path == &self.opf_path || !is_referencing_doc(path) {
                continue;
            }
            let data = match self.read_entry_with_archive(&mut archive, path) {
                Ok(Some(data)) => data,
                // NO2-06: an unreadable referencing document may still
                // reference the image; warn instead of silently treating
                // the scan as complete.
                _ => {
                    warnings.push(BookWarning::UnreadableDocument { path: path.clone() });
                    continue;
                }
            };
            let text = decode_xml_text(&data)
                .unwrap_or_else(|_| String::from_utf8_lossy(&data).into_owned());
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
        self.save_to_with_progress(target_path, prefs, &mut |_, _| true)
    }

    /// Streaming save (NO-04): entries are copied archive→archive (or
    /// memory→archive) one at a time, never materializing the whole
    /// book. `progress(done, total)` runs after each entry; returning
    /// `false` cancels before the atomic rename, leaving the original
    /// file intact.
    pub fn save_to_with_progress(
        &mut self,
        target_path: &Path,
        prefs: &Prefs,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<SaveReport> {
        // NO2-02: refuse saves that could corrupt a protected book.
        if self.protection.blocks_save() {
            return Err(EpubError::ProtectedBook);
        }
        if !self.protection.obfuscated_fonts.is_empty()
            && unique_identifier_value(&self.opf) != self.original_identifier
        {
            return Err(EpubError::ProtectedBook);
        }
        let resolved_target = resolve_save_target(target_path);
        let saving_over_source = same_file_path(&resolved_target, &self.source_path);
        if saving_over_source {
            if let Some(expected) = &self.fingerprint {
                let matches = match fingerprint_matches(&resolved_target, expected) {
                    Ok(m) => m,
                    Err(err) => {
                        if matches!(
                            fs::metadata(&resolved_target),
                            Err(ref io_err) if io_err.kind() == std::io::ErrorKind::NotFound
                        ) {
                            false
                        } else {
                            return Err(err);
                        }
                    }
                };
                if !matches {
                    return Err(EpubError::ExternalChange {
                        path: self.source_path.display().to_string(),
                    });
                }
            }
        }
        let target_meta = fs::metadata(&resolved_target).ok();
        let pre_save_meta = target_meta.as_ref().map(|m| (m.len(), m.modified().ok()));
        let original_permissions = target_meta.map(|m| m.permissions());

        let mut staged_opf = (*self.opf).clone();
        if prefs.auto_update_modified {
            staged_opf.touch_modified_now();
        }
        let opf_bytes = serialize_opf_document(&staged_opf)?;

        let parent_dir = resolved_target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        // NO2-15: remember which ancestors we create so a cancelled or
        // failed save removes them again (only while still empty)
        // instead of leaving stray directories behind. The guard drops
        // after `tmp`, so the temp file is gone before removal.
        let mut created_dirs_guard = CreatedDirsGuard::for_parent(&parent_dir);
        fs::create_dir_all(&parent_dir)?;

        let mut tmp = match NamedTempFile::new_in(&parent_dir) {
            Ok(t) => t,
            Err(e) => {
                return Err(EpubError::SaveFailed {
                    detail: format!(
                        "Unable to create temp file in {}: {e}",
                        parent_dir.display()
                    ),
                });
            }
        };
        let entry_count = self.write_streaming(tmp.as_file_mut(), &opf_bytes, progress)?;
        tmp.as_file_mut().flush()?;
        tmp.as_file().sync_all()?;
        if let Some(permissions) = original_permissions {
            // Preserve mode (and read-only flag on Windows); ownership/xattrs
            // are not portable and remain a documented limitation.
            if let Err(err) = tmp.as_file().set_permissions(permissions) {
                eprintln!("nufolio: failed to preserve file permissions: {err}");
            }
        }

        let saved_bytes = tmp.as_file().metadata()?.len();
        // RV-16: compute fingerprint from the finalized temp file before persist
        // so a post-rename read error can never silently disable external-change
        // detection. ZipWriter seeks back to patch local headers/CRCs, so hashing
        // must happen after finish()/sync_all() on the finalized bytes.
        tmp.as_file_mut().seek(SeekFrom::Start(0))?;
        let (hashed_len, hash) = fingerprint_reader(tmp.as_file_mut())?;
        if saved_bytes != hashed_len {
            return Err(EpubError::SaveFailed {
                detail: format!(
                    "Saved file size mismatch (metadata {saved_bytes} != hashed {hashed_len})"
                ),
            });
        }
        // AUD-07: narrow the portable TOCTOU window if the source changed during save.
        // A tiny residual window between this stat and `tmp.persist` remains on
        // filesystems without compare-and-swap rename.
        if saving_over_source {
            if let Some(before) = pre_save_meta {
                let now = fs::metadata(&resolved_target)
                    .ok()
                    .map(|m| (m.len(), m.modified().ok()));
                if now != Some(before) {
                    return Err(EpubError::ExternalChange {
                        path: self.source_path.display().to_string(),
                    });
                }
            }
        }
        let original_bytes = self.original_size_bytes;
        tmp.persist(&resolved_target)
            .map_err(|e| EpubError::SaveFailed {
                detail: format!("Atomic save failed: {}", e.error),
            })?;
        created_dirs_guard.disarm();
        sync_parent_dir(&parent_dir);

        self.opf = Arc::new(staged_opf);
        // Lazy entries keep referencing the immutable backing snapshot,
        // so undo snapshots stay valid across saves (NO-04).
        self.entries.insert(
            self.opf_path.clone(),
            EntryData::Memory(Arc::from(opf_bytes)),
        );
        self.source_path = target_path.to_path_buf();
        self.original_size_bytes = saved_bytes;
        self.dirty = false;
        self.edit_revision = self.edit_revision.wrapping_add(1);
        self.fingerprint = Some(SourceFingerprint {
            len: saved_bytes,
            hash,
        });
        self.warnings.retain(|w| *w != BookWarning::MissingMimetype);

        Ok(SaveReport {
            path: target_path.to_path_buf(),
            original_bytes,
            saved_bytes,
            compression_level: MAX_DEFLATE_LEVEL as u8,
            entry_count,
        })
    }

    /// Streams entries into `writer` (NO-04): mimetype stored first,
    /// pre-compressed media stored, everything else DEFLATE-9. Actual
    /// uncompressed sizes are counted while copying and caps enforced.
    fn write_streaming<W: Write + std::io::Seek>(
        &self,
        writer: W,
        opf_bytes: &[u8],
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<usize> {
        let mut zip = ZipWriter::new(BufWriter::new(writer));
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file("mimetype", stored)?;
        zip.write_all(MIMETYPE_BYTES)?;

        let total = self.entries.len();
        let mut seen_lower: BTreeSet<String> = BTreeSet::new();
        let mut total_bytes = 0u64;
        let mut count = 1usize;
        let mut archive: Option<ZipArchive<BufReader<File>>> = None;
        for (done, (path, data)) in self.entries.iter().enumerate() {
            if path == "mimetype" {
                continue;
            }
            validate_zip_entry_header(path, count, &mut seen_lower)?;
            // NO2-05: reject known-oversized entries before any of their
            // bytes are written (declared archive size / memory length /
            // serialized OPF length are all known up front). Actual bytes
            // are still counted while copying as a backstop.
            let declared = if path == &self.opf_path {
                opf_bytes.len() as u64
            } else {
                data.size()
            };
            if declared > MAX_ENTRY_UNCOMPRESSED_BYTES {
                return Err(EpubError::TooLarge {
                    detail: format!(
                        "ZIP entry '{path}' exceeds maximum allowed uncompressed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)"
                    ),
                });
            }
            if total_bytes.saturating_add(declared) > MAX_TOTAL_UNCOMPRESSED_BYTES {
                return Err(EpubError::TooLarge {
                    detail: format!(
                        "ZIP archive exceeds maximum allowed total uncompressed size ({MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)"
                    ),
                });
            }
            zip.start_file(path, entry_options(path))?;
            let written = if path == &self.opf_path {
                zip.write_all(opf_bytes)?;
                opf_bytes.len() as u64
            } else {
                match data {
                    EntryData::Memory(bytes) => {
                        zip.write_all(bytes)?;
                        bytes.len() as u64
                    }
                    EntryData::Archive { index, .. } => {
                        let source = match archive.as_mut() {
                            Some(a) => a,
                            None => archive.insert(self.open_source_archive()?),
                        };
                        let entry = source.by_index(*index)?;
                        let mut limited = entry.take(MAX_ENTRY_UNCOMPRESSED_BYTES + 1);
                        std::io::copy(&mut limited, &mut zip)?
                    }
                }
            };
            track_zip_entry_bytes(path, written, &mut total_bytes)?;
            count += 1;
            if !progress(done + 1, total) {
                return Err(EpubError::Cancelled);
            }
        }
        let mut buf = zip.finish()?;
        buf.flush()?;
        Ok(count)
    }

    /// Inserts/replaces a raw archive entry, marking the book dirty.
    ///
    /// Crate-internal only (NO2-05): it bypasses path-safety, `mimetype`,
    /// case-collision, and archive size checks, so external callers must use
    /// [`Self::try_insert_archive_entry`].
    pub(crate) fn insert_archive_entry(&mut self, path: String, bytes: Vec<u8>) {
        self.push_undo_snapshot();
        self.entries
            .insert(path, EntryData::Memory(Arc::from(bytes)));
        self.dirty = true;
        self.edit_revision = self.edit_revision.wrapping_add(1);
    }

    /// Validated insertion enforcing ZIP path safety, case-collision, and archive caps (REV-04).
    pub fn try_insert_archive_entry(
        &mut self,
        path: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Result<()> {
        let path = path.into();
        if path.eq_ignore_ascii_case("mimetype") || !is_safe_zip_path(&path) {
            return Err(EpubError::UnsafePath { path });
        }
        // Case-collision check without allocating a lowercase copy of
        // every existing path (NO2-03: filling to the entry cap must not
        // be quadratic in allocations). Non-ASCII paths keep the full
        // Unicode lowercase comparison.
        let collides = if path.is_ascii() {
            self.entries
                .keys()
                .any(|existing| existing != &path && existing.eq_ignore_ascii_case(&path))
        } else {
            let lower = path.to_lowercase();
            self.entries
                .keys()
                .any(|existing| existing != &path && existing.to_lowercase() == lower)
        };
        if collides {
            return Err(EpubError::DuplicateEntry { path });
        }
        if !self.entries.contains_key(&path) && self.entries.len() >= MAX_ARCHIVE_ENTRIES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "EPUB archive contains too many entries (max {MAX_ARCHIVE_ENTRIES})"
                ),
            });
        }
        let new_len = bytes.len() as u64;
        if new_len > MAX_ENTRY_UNCOMPRESSED_BYTES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "ZIP entry '{path}' exceeds maximum allowed uncompressed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)"
                ),
            });
        }
        let current_total: u64 = self
            .entries
            .iter()
            .filter(|(k, _)| k.as_str() != path.as_str())
            .map(|(_, data)| data.size())
            .try_fold(0u64, |acc, s| acc.checked_add(s))
            .ok_or_else(|| EpubError::TooLarge {
                detail: "EPUB total uncompressed size overflowed".to_string(),
            })?;
        let next_total = current_total
            .checked_add(new_len)
            .ok_or_else(|| EpubError::TooLarge {
                detail: "EPUB total uncompressed size overflowed".to_string(),
            })?;
        if next_total > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(EpubError::TooLarge {
                detail: format!(
                    "EPUB archive exceeds maximum allowed total uncompressed size ({MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)"
                ),
            });
        }
        self.insert_archive_entry(path, bytes);
        Ok(())
    }

    pub fn add_meta_entry(&mut self, entry: MetaEntry) {
        self.push_undo_snapshot();
        Arc::make_mut(&mut self.opf).metadata.push(entry);
        self.dirty = true;
        self.edit_revision = self.edit_revision.wrapping_add(1);
    }
}

/// Writes an OCF-compliant EPUB ZIP archive:
/// 1. `mimetype` MUST be first, uncompressed (`Stored`), with no extra fields.
/// 2. Pre-compressed media is `Stored`; everything else DEFLATE level 9 (NO-04).
pub fn write_max_compressed_epub<W: Write + std::io::Seek>(
    writer: W,
    entries: &BTreeMap<String, Vec<u8>>,
) -> Result<usize> {
    let mut zip = ZipWriter::new(BufWriter::new(writer));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("mimetype", stored)?;
    zip.write_all(MIMETYPE_BYTES)?;
    let mut seen_lower: BTreeSet<String> = BTreeSet::new();
    let mut total_bytes = 0u64;
    let mut count = 1usize;
    for (path, data) in entries {
        if path == "mimetype" {
            continue;
        }
        validate_zip_entry_header(path, count, &mut seen_lower)?;
        // Size pre-check before writing any bytes (NO2-05).
        track_zip_entry_bytes(path, data.len() as u64, &mut total_bytes)?;
        zip.start_file(path, entry_options(path))?;
        zip.write_all(data)?;
        count += 1;
    }
    let mut buf = zip.finish()?;
    buf.flush()?;
    Ok(count)
}

fn validate_zip_entry_header(
    path: &str,
    count: usize,
    seen_lower: &mut BTreeSet<String>,
) -> Result<()> {
    if path.eq_ignore_ascii_case("mimetype") || !is_safe_zip_path(path) {
        return Err(EpubError::UnsafePath {
            path: path.to_string(),
        });
    }
    if !seen_lower.insert(path.to_lowercase()) {
        return Err(EpubError::DuplicateEntry {
            path: path.to_string(),
        });
    }
    if count >= MAX_ARCHIVE_ENTRIES {
        return Err(EpubError::TooLarge {
            detail: format!("EPUB archive contains too many entries (max {MAX_ARCHIVE_ENTRIES})"),
        });
    }
    Ok(())
}

fn track_zip_entry_bytes(path: &str, len: u64, total_bytes: &mut u64) -> Result<()> {
    if len > MAX_ENTRY_UNCOMPRESSED_BYTES {
        return Err(EpubError::TooLarge {
            detail: format!(
                "ZIP entry '{path}' exceeds maximum allowed uncompressed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)"
            ),
        });
    }
    *total_bytes = total_bytes
        .checked_add(len)
        .ok_or_else(|| EpubError::TooLarge {
            detail: "EPUB total uncompressed size overflowed".to_string(),
        })?;
    if *total_bytes > MAX_TOTAL_UNCOMPRESSED_BYTES {
        return Err(EpubError::TooLarge {
            detail: format!(
                "EPUB archive exceeds maximum allowed total uncompressed size ({MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)"
            ),
        });
    }
    Ok(())
}

/// Returns the URI scheme (RFC 3986, >= 2 chars so Windows drive letters such
/// as `C:\` still go through path validation) before any `/`, `\`, `?`, or `#`.
fn uri_scheme(href: &str) -> Option<&str> {
    let colon = href.find(':')?;
    let candidate = &href[..colon];
    if candidate.len() < 2 || candidate.contains(['/', '\\', '?', '#']) {
        return None;
    }
    let mut bytes = candidate.bytes();
    let first = bytes.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')) {
        Some(candidate)
    } else {
        None
    }
}

/// Reads one archive entry with the per-entry cap enforced on actual
/// bytes (NO-04): headers were pre-checked at open, this catches lies.
fn read_entry_capped<R: Read>(entry: R, name: &str) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    entry
        .take(MAX_ENTRY_UNCOMPRESSED_BYTES + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_ENTRY_UNCOMPRESSED_BYTES {
        return Err(EpubError::TooLarge {
            detail: format!(
                "ZIP entry '{name}' exceeds maximum allowed uncompressed size ({MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)"
            ),
        });
    }
    Ok(buf)
}

/// Already-compressed media is stored, not DEFLATE-9'd (NO-04): recompressing
/// JPEG/PNG/WebP/SVGZ/audio/video/fonts costs CPU for ~no size gain.
fn is_precompressed_media(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [
        ".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif", ".jxl", ".heic", ".svgz", ".mp3",
        ".mp4", ".m4a", ".m4v", ".flac", ".webm", ".ogg", ".opus", ".woff", ".woff2",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

/// Extracts `idref` attributes from `<spine><itemref idref="..."/>` elements.
fn parse_spine_idrefs(spine_raw: &str) -> Vec<String> {
    let mut reader = Reader::from_str(spine_raw);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == "itemref" {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == "idref" {
                            if let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0) {
                                let trimmed = val.trim();
                                if !trimmed.is_empty() {
                                    out.push(trimmed.to_string());
                                }
                            }
                        }
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

fn entry_options(path: &str) -> SimpleFileOptions {
    if is_precompressed_media(path) {
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
    } else {
        SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(MAX_DEFLATE_LEVEL))
    }
}

/// Ensures `.svg` is plain XML and `.svgz` is a valid gzip stream (RV-07).
fn check_svg_extension_match(path_str: &str, media_type: &str, bytes: &[u8]) -> Result<()> {
    if media_type != "image/svg+xml" {
        return Ok(());
    }
    let lower = path_str.to_ascii_lowercase();
    let is_gzip = bytes.starts_with(&[0x1F, 0x8B]);
    if lower.ends_with(".svgz") {
        if !has_valid_gzip_header(bytes) {
            return Err(EpubError::image_rejected(format!(
                "{path_str}: .svgz file must be a valid gzip stream"
            )));
        }
    } else if lower.ends_with(".svg") && is_gzip {
        return Err(EpubError::image_rejected(format!(
            "{path_str}: gzipped content must use the .svgz extension"
        )));
    }
    Ok(())
}

/// Percent-encodes one URI path segment (RFC 3986 unreserved + sub-delims
/// minus `#`, `?`, `%`, space, etc.) so promoted orphan hrefs round-trip
/// through `resolve_archive_href` cleanly (RV-01).
fn percent_encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for &b in segment.as_bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

/// Computes a percent-encoded href for `archive_path` relative to the OPF directory.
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
    let mut parts: Vec<String> = vec!["..".to_string(); opf_dir.len() - common];
    for seg in &target[common..] {
        parts.push(percent_encode_segment(seg));
    }
    parts.join("/")
}

/// Resolves a save target through symlinks (NO-01) so atomic rename
/// replaces the real file and leaves the link intact. Nonexistent targets
/// resolve through their parent directory. Guards against cyclic symlinks
/// iteratively with a visited set and depth cap (AUD-03).
fn resolve_save_target(target_path: &Path) -> PathBuf {
    const MAX_SYMLINK_DEPTH: usize = 32;
    let mut current = target_path.to_path_buf();
    let mut visited: BTreeSet<PathBuf> = BTreeSet::new();
    for _ in 0..MAX_SYMLINK_DEPTH {
        if let Ok(canonical) = fs::canonicalize(&current) {
            return strip_verbatim_prefix(&canonical);
        }
        // Broken symlink: follow the link text iteratively.
        if let Ok(link) = fs::read_link(&current) {
            if !visited.insert(current.clone()) {
                return current;
            }
            let joined = if link.is_absolute() {
                link
            } else {
                current
                    .parent()
                    .map(|parent| parent.join(&link))
                    .unwrap_or(link)
            };
            current = joined;
            continue;
        }
        if let (Some(parent), Some(name)) = (current.parent(), current.file_name()) {
            if let Ok(canonical_parent) = fs::canonicalize(parent) {
                return strip_verbatim_prefix(&canonical_parent).join(name);
            }
        }
        return current;
    }
    current
}

fn same_file_path(a: &Path, b: &Path) -> bool {
    let ra = resolve_save_target(a);
    let rb = resolve_save_target(b);
    if ra == rb {
        return true;
    }
    same_inode(&ra, &rb)
}

#[cfg(unix)]
fn same_inode(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(ma), Ok(mb)) => ma.dev() == mb.dev() && ma.ino() == mb.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_inode(_a: &Path, _b: &Path) -> bool {
    false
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
    // quick-xml reports EOF even with elements still open, so track the
    // element stack ourselves: a truncated container.xml must be rejected
    // as InvalidContainer, not silently yield whatever rootfiles were seen.
    let mut open_elements: Vec<String> = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(event) if matches!(event, Event::Empty(_) | Event::Start(_)) => {
                let is_start = matches!(event, Event::Start(_));
                let e = match event {
                    Event::Empty(e) | Event::Start(e) => e,
                    _ => unreachable!(),
                };
                if is_start {
                    open_elements.push(e.name().as_ref().to_owned());
                }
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
            Ok(Event::End(e)) => {
                let qname = e.name().as_ref().to_owned();
                match open_elements.pop() {
                    Some(open) if open == qname => {}
                    _ => {
                        return Err(EpubError::InvalidContainer {
                            detail: format!(
                                "container.xml parse error: unexpected closing tag </{qname}>"
                            ),
                        })
                    }
                }
            }
            Ok(Event::Eof) => {
                if let Some(unclosed) = open_elements.last() {
                    return Err(EpubError::InvalidContainer {
                        detail: format!("container.xml parse error: unclosed element <{unclosed}>"),
                    });
                }
                break;
            }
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

/// Value of the package unique-identifier entry (or first
/// `dc:identifier`), the key font obfuscation derives from (NO2-02).
fn unique_identifier_value(opf: &OpfDocument) -> Option<String> {
    if let Some(uid) = opf.unique_identifier_id() {
        if let Some(entry) = opf.metadata.iter().find(|m| m.id() == Some(uid)) {
            return Some(entry.value.clone());
        }
    }
    opf.first_dc("dc:identifier").map(str::to_string)
}

const FONT_OBFUSCATION_ALGORITHMS: [&str; 2] = [
    "http://www.idpf.org/2008/embedding",
    "http://ns.adobe.com/pdf/enc#RC",
];

/// Parses `META-INF/encryption.xml` / `rights.xml` from the entry index
/// (NO2-02). Unreadable/malformed encryption metadata is treated as
/// protected (fail closed): a book claiming encryption we cannot parse
/// must not be rewritten blindly.
/// Normalizes a `CipherReference` URI or archive path for DRM matching:
/// trims whitespace, converts `\`, strips leading `/`, percent-decodes,
/// and collapses `.` / `..` segments.
fn normalize_encryption_uri(raw: &str) -> String {
    let trimmed = raw.trim().replace('\\', "/");
    let stripped = trimmed.trim_start_matches('/');
    let decoded = percent_decode_path(stripped).unwrap_or_else(|| stripped.to_string());
    let mut parts: Vec<&str> = Vec::new();
    for seg in decoded.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        stripped.to_string()
    } else {
        parts.join("/")
    }
}

fn populate_protection_from_xml(xml: &[u8], protection: &mut BookProtection, key_name: &str) {
    match decode_xml_text(xml) {
        Ok(text) => parse_encryption_xml(&text, protection),
        Err(_) => {
            protection.encrypted_entries.insert(key_name.to_string());
        }
    }
}

/// DRM/encryption/font-obfuscation detection over in-memory entries
/// (NO2-02/NO2-16 parity surface; `EpubBook::open` uses the same logic
/// against the source archive).
pub fn detect_book_protection(entries: &BTreeMap<String, Vec<u8>>) -> BookProtection {
    let mut protection = BookProtection {
        has_rights: entries
            .keys()
            .any(|k| k.eq_ignore_ascii_case("META-INF/rights.xml")),
        ..Default::default()
    };
    let Some((enc_key, xml)) = entries
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("META-INF/encryption.xml"))
    else {
        return protection;
    };
    populate_protection_from_xml(xml, &mut protection, enc_key);
    protection
}

fn parse_encryption_xml(text: &str, protection: &mut BookProtection) {
    let mut reader = Reader::from_str(text);
    let mut buf = Vec::new();
    let mut current_algorithm: Option<String> = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let local = e.local_name();
                let local = local.as_ref();
                if local == "EncryptionMethod" || local == "CipherReference" {
                    for attr in e.attributes().flatten() {
                        let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0) else {
                            continue;
                        };
                        match (local, attr.key.as_ref()) {
                            ("EncryptionMethod", "Algorithm") => {
                                current_algorithm = Some(val.into_owned());
                            }
                            ("CipherReference", "URI") => {
                                let path = normalize_encryption_uri(&val);
                                if FONT_OBFUSCATION_ALGORITHMS
                                    .contains(&current_algorithm.as_deref().unwrap_or(""))
                                {
                                    protection.obfuscated_fonts.insert(path);
                                } else {
                                    protection.encrypted_entries.insert(path);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                if e.local_name().as_ref() == "EncryptedData" {
                    current_algorithm = None;
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => {
                protection
                    .encrypted_entries
                    .insert("META-INF/encryption.xml".to_string());
                break;
            }
            _ => {}
        }
        buf.clear();
    }
}

fn detect_protection(
    entries: &EntryMap,
    archive: &mut ZipArchive<BufReader<File>>,
) -> BookProtection {
    let mut protection = BookProtection {
        has_rights: entries
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("META-INF/rights.xml")),
        ..Default::default()
    };
    let Some((enc_key, EntryData::Archive { index, .. })) = entries
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("META-INF/encryption.xml"))
    else {
        return protection;
    };
    let xml = archive.by_index(*index).and_then(|entry| {
        read_entry_capped(entry, enc_key).map_err(|_| {
            zip::result::ZipError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "encryption.xml unreadable",
            ))
        })
    });
    let Ok(xml) = xml else {
        protection.encrypted_entries.insert(enc_key.clone());
        return protection;
    };
    populate_protection_from_xml(&xml, &mut protection, enc_key);
    protection
}
