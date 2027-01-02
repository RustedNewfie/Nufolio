use crate::i18n::{fill, Language, Translations};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const APP_NAME: &str = "Nufolio - EPUB Metadata & Cover Editor";
pub const APP_SHORT_NAME: &str = "Nufolio";
pub const AUTHOR_NAME: &str = "RustedNewfie";
pub const AUTHOR_WEBSITE: &str = "https://RustedNewfie.github.io";
pub const AUTHOR_EMAIL: &str = "RustedNewfie@iCloud.com";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AppTheme {
    #[default]
    Light,
    Dark,
}

impl AppTheme {
    pub const ALL: [Self; 2] = [Self::Light, Self::Dark];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "light" | "paper" | "white" => Some(Self::Light),
            "dark" | "inverted" | "black" => Some(Self::Dark),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Light => "Paper (Light)",
            Self::Dark => "Inverted (Dark)",
        }
    }

    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EpubVersion {
    V2,
    #[default]
    V3,
}

impl EpubVersion {
    /// Parses an OPF `version` attribute (NO-11): `2`, `2.0`, `2.0.1` map
    /// to EPUB 2 and `3`, `3.0`, `3.2` to EPUB 3; anything else is `None`
    /// so callers can reject instead of silently treating it as EPUB 3.
    pub fn parse_opf_version(raw: &str) -> Option<Self> {
        let mut parts = raw.trim().split('.');
        let major: u32 = parts.next()?.parse().ok()?;
        for part in parts {
            part.parse::<u32>().ok()?;
        }
        match major {
            2 => Some(Self::V2),
            3 => Some(Self::V3),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V2 => "2.0",
            Self::V3 => "3.0",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::V2 => "EPUB 2.0",
            Self::V3 => "EPUB 3.0",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MetaKind {
    DublinCore,
    Meta,
    /// EPUB 3 `<link>` element in metadata (NO-03), modeled separately so it
    /// is never mistaken for a Dublin Core entry.
    Link,
    /// Unknown metadata element, preserved verbatim by name/attrs/value.
    Other,
}

/// Ordered metadata entry mirroring Sigil's EPUB 2 & 3 Metadata Editor table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaEntry {
    pub uid: u64,
    pub kind: MetaKind,
    /// Element tag: e.g. `dc:title`, `dc:creator`, `dc:identifier`, or `meta`.
    pub name: String,
    /// Element text content (used for `<dc:*>` and EPUB 3 `<meta property="...">text</meta>`).
    pub value: String,
    /// XML attributes preserving order (`id`, `xml:lang`, `opf:role`, `opf:file-as`, `property`, `refines`, `name`, `content`, `scheme`).
    pub attrs: BTreeMap<String, String>,
}

impl MetaEntry {
    pub fn new_dc(uid: u64, tag: &str, value: &str) -> Self {
        Self {
            uid,
            kind: MetaKind::DublinCore,
            name: tag.to_string(),
            value: value.to_string(),
            attrs: BTreeMap::new(),
        }
    }

    pub fn new_meta_epub2(uid: u64, meta_name: &str, content: &str) -> Self {
        let mut attrs = BTreeMap::new();
        attrs.insert("name".into(), meta_name.into());
        attrs.insert("content".into(), content.into());
        Self {
            uid,
            kind: MetaKind::Meta,
            name: "meta".into(),
            value: String::new(),
            attrs,
        }
    }

    pub fn new_meta_epub3(uid: u64, property: &str, value: &str, refines: Option<&str>) -> Self {
        let mut attrs = BTreeMap::new();
        attrs.insert("property".into(), property.into());
        if let Some(r) = refines {
            let normalized = if r.starts_with('#') {
                r.to_string()
            } else {
                format!("#{r}")
            };
            attrs.insert("refines".into(), normalized);
        }
        Self {
            uid,
            kind: MetaKind::Meta,
            name: "meta".into(),
            value: value.to_string(),
            attrs,
        }
    }

    pub fn id(&self) -> Option<&str> {
        self.attrs
            .get("id")
            .map(|s| s.as_str())
            .filter(|s| !s.is_empty())
    }

    pub fn property(&self) -> Option<&str> {
        self.attrs.get("property").map(|s| s.as_str())
    }

    pub fn refines(&self) -> Option<&str> {
        self.attrs.get("refines").map(|s| s.as_str())
    }

    pub fn meta_name(&self) -> Option<&str> {
        self.attrs.get("name").map(|s| s.as_str())
    }

    pub fn meta_content(&self) -> Option<&str> {
        self.attrs.get("content").map(|s| s.as_str())
    }
}

/// Number of items in the Sigil-style "Add Metadata" picker. Item names and
/// descriptions live in i18n (`meta_item_names` / `meta_item_descs`), in the
/// same order as [`meta_entry_for_item`].
pub const META_PICKER_ITEMS: usize = 28;
/// Index of the "Custom Element" picker item (name comes from the user).
pub const META_PICKER_CUSTOM: usize = 4;
/// Number of items in the Sigil-style "Add Property" picker.
pub const PROP_PICKER_ITEMS: usize = 8;
/// Index of the "Custom Attribute" picker item.
pub const PROP_PICKER_CUSTOM: usize = 0;

fn dc_with_attr(uid: u64, tag: &str, attr: &str, attr_value: &str) -> MetaEntry {
    let mut entry = MetaEntry::new_dc(uid, tag, "");
    entry.attrs.insert(attr.into(), attr_value.into());
    entry
}

/// Build the metadata entry created by "Add Metadata" picker item `index`
/// (Sigil order). `custom_name` is only used for the Custom Element item.
pub fn meta_entry_for_item(uid: u64, index: usize, custom_name: &str) -> MetaEntry {
    match index {
        0 => dc_with_attr(uid, "dc:creator", "opf:role", "aut"), // Author
        1 => MetaEntry::new_dc(uid, "dc:contributor", ""),
        2 => MetaEntry::new_dc(uid, "dc:coverage", ""),
        3 => MetaEntry::new_dc(uid, "dc:creator", ""),
        4 => {
            let name = custom_name.trim().trim_start_matches("dc:");
            let name = if name.is_empty() { "custom" } else { name };
            MetaEntry::new_dc(uid, &format!("dc:{name}"), "")
        }
        5 => MetaEntry::new_dc(uid, "dc:date", ""),
        6 => dc_with_attr(uid, "dc:date", "opf:event", "creation"),
        7 => dc_with_attr(uid, "dc:date", "opf:event", "modification"),
        8 => dc_with_attr(uid, "dc:date", "opf:event", "publication"),
        9 => MetaEntry::new_dc(uid, "dc:description", ""),
        10 => MetaEntry::new_dc(uid, "dc:format", ""),
        11 => dc_with_attr(uid, "dc:identifier", "opf:scheme", "ASIN"),
        12 => dc_with_attr(uid, "dc:identifier", "opf:scheme", ""),
        13 => dc_with_attr(uid, "dc:identifier", "opf:scheme", "DOI"),
        14 => dc_with_attr(uid, "dc:identifier", "opf:scheme", "ISBN"),
        15 => dc_with_attr(uid, "dc:identifier", "opf:scheme", "ISSN"),
        16 => MetaEntry::new_dc(uid, "dc:identifier", &format!("urn:uuid:{}", new_uuid_v4())),
        17 => MetaEntry::new_dc(uid, "dc:language", ""),
        18 => MetaEntry::new_dc(uid, "dc:publisher", ""),
        19 => MetaEntry::new_dc(uid, "dc:relation", ""),
        20 => MetaEntry::new_dc(uid, "dc:rights", ""),
        21 => MetaEntry::new_meta_epub2(uid, "calibre:series", ""),
        22 => MetaEntry::new_meta_epub2(uid, "calibre:series_index", ""),
        23 => MetaEntry::new_dc(uid, "dc:source", ""),
        24 => MetaEntry::new_dc(uid, "dc:subject", ""),
        25 => MetaEntry::new_dc(uid, "dc:title", ""),
        26 => MetaEntry::new_meta_epub2(uid, "calibre:title_sort", ""),
        _ => MetaEntry::new_dc(uid, "dc:type", ""),
    }
}

/// Validates an XML 1.0 `NCName` (a non-colonized identifier such as a local
/// element name after `dc:`). Rejects whitespace, markup delimiters, leading
/// digits/punctuation, and colons.
pub fn is_valid_xml_ncname(name: &str) -> bool {
    fn is_name_start(c: char) -> bool {
        c.is_ascii_alphabetic()
            || c == '_'
            || matches!(
                c as u32,
                0xC0..=0xD6
                    | 0xD8..=0xF6
                    | 0xF8..=0x2FF
                    | 0x370..=0x37D
                    | 0x37F..=0x1FFF
                    | 0x200C..=0x200D
                    | 0x2070..=0x218F
                    | 0x2C00..=0x2FEF
                    | 0x3001..=0xD7FF
                    | 0xF900..=0xFDCF
                    | 0xFDF0..=0xFFFD
                    | 0x10000..=0xEFFFF
            )
    }
    fn is_name_char(c: char) -> bool {
        is_name_start(c)
            || c.is_ascii_digit()
            || c == '-'
            || c == '.'
            || matches!(c as u32, 0xB7 | 0x0300..=0x036F | 0x203F..=0x2040)
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    is_name_start(first) && chars.all(is_name_char)
}

/// Validates an XML 1.0 qualified name (`NCName` or `prefix:NCName`) suitable
/// for OPF metadata element and attribute names.
pub fn is_valid_xml_qname(name: &str) -> bool {
    match name.split_once(':') {
        Some((prefix, local)) => {
            !local.contains(':') && is_valid_xml_ncname(prefix) && is_valid_xml_ncname(local)
        }
        None => is_valid_xml_ncname(name),
    }
}

/// Attribute name set by "Add Property" picker item `index` (Sigil order).
/// `custom_name` is only used for the Custom Attribute item.
/// Note: both index 1 ("Custom Scheme") and index 6 ("Scheme") intentionally
/// map to `opf:scheme` to preserve Sigil picker parity and 44-locale array layout.
pub fn property_attr_for_item(index: usize, custom_name: &str) -> String {
    match index {
        0 => {
            let name = custom_name.trim();
            if name.is_empty() {
                "custom".to_string()
            } else {
                name.to_string()
            }
        }
        1 => "opf:scheme".to_string(), // Custom Scheme
        2 => "opf:event".to_string(),
        3 => "opf:file-as".to_string(),
        4 => "id".to_string(),
        5 => "opf:role".to_string(),
        6 => "opf:scheme".to_string(), // Scheme
        _ => "xml:lang".to_string(),
    }
}

/// Random UUID v4 without an extra dependency: mixes OS-seeded `RandomState`
/// entropy with time + pid + atomic counter via splitmix64.
/// Not cryptographically secure; intended for local `urn:uuid:` book IDs.
pub fn new_uuid_v4() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let seed_a = {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(nanos);
        h.write_u64(seq);
        h.finish()
    };
    let seed_b = {
        let mut h = RandomState::new().build_hasher();
        h.write_u32(std::process::id());
        h.write_u64(nanos.rotate_left(17));
        h.finish()
    };
    let mut state = seed_a ^ seed_b.rotate_left(13) ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut next = move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&next().to_be_bytes());
    b[8..].copy_from_slice(&next().to_be_bytes());
    b[6] = (b[6] & 0x0f) | 0x40; // version 4
    b[8] = (b[8] & 0x3f) | 0x80; // variant 10xx
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestItem {
    pub id: String,
    pub href: String,
    pub media_type: String,
    pub properties: Option<String>,
}

impl ManifestItem {
    pub fn is_image(&self) -> bool {
        self.media_type.to_ascii_lowercase().starts_with("image/")
    }

    pub fn has_property(&self, prop: &str) -> bool {
        self.properties
            .as_deref()
            .map(|p| p.split_whitespace().any(|tok| tok == prop))
            .unwrap_or(false)
    }

    pub fn set_property(&mut self, prop: &str, enabled: bool) {
        let mut tokens: Vec<String> = self
            .properties
            .as_deref()
            .unwrap_or("")
            .split_whitespace()
            .filter(|tok| *tok != prop)
            .map(str::to_string)
            .collect();
        if enabled {
            tokens.push(prop.to_string());
        }
        self.properties = if tokens.is_empty() {
            None
        } else {
            Some(tokens.join(" "))
        };
    }
}

#[derive(Clone, Debug)]
pub struct ImageAsset {
    pub id: String,
    pub href: String,
    pub archive_path: String,
    pub media_type: String,
    pub size_bytes: usize,
    pub dimensions: Option<(u32, u32)>,
    pub is_cover: bool,
    pub is_orphan: bool,
    pub xhtml_refs: usize,
}

#[derive(Clone, Debug)]
pub struct SaveReport {
    pub path: PathBuf,
    pub original_bytes: u64,
    pub saved_bytes: u64,
    pub compression_level: u8,
    pub entry_count: usize,
}

impl SaveReport {
    pub fn delta_bytes(&self) -> i64 {
        let diff = i128::from(self.saved_bytes) - i128::from(self.original_bytes);
        diff.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    pub fn savings_pct(&self) -> f64 {
        if self.original_bytes == 0 {
            0.0
        } else {
            ((self.original_bytes as f64 - self.saved_bytes as f64) / self.original_bytes as f64)
                * 100.0
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefs {
    pub theme: AppTheme,
    pub language: Option<Language>,
    pub auto_update_modified: bool,
    pub write_epub2_cover_meta: bool,
    /// Unknown `key=value` lines preserved verbatim (NO2-14) so a newer
    /// or older Nufolio never silently drops settings it does not know.
    pub unknown_keys: Vec<(String, String)>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: AppTheme::Light,
            language: None,
            auto_update_modified: true,
            write_epub2_cover_meta: true,
            unknown_keys: Vec::new(),
        }
    }
}

/// Absolute environment path or `None` (NO2-14): a relative
/// `HOME`/`XDG_CONFIG_HOME`/`APPDATA` must never make settings land in
/// whatever directory the process was launched from.
fn absolute_env_path(name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os(name)?);
    path.is_absolute().then_some(path)
}

pub fn prefs_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        Some(
            absolute_env_path("HOME")?
                .join("Library")
                .join("Application Support")
                .join("Nufolio")
                .join("settings.cfg"),
        )
    }
    #[cfg(target_os = "windows")]
    {
        Some(
            absolute_env_path("APPDATA")?
                .join("Nufolio")
                .join("settings.cfg"),
        )
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let base = absolute_env_path("XDG_CONFIG_HOME")
            .or_else(|| absolute_env_path("HOME").map(|h| h.join(".config")))?;
        Some(base.join("nufolio").join("settings.cfg"))
    }
}

pub fn parse_prefs(content: &str) -> Prefs {
    let mut prefs = Prefs::default();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, val)) = trimmed.split_once('=') else {
            continue;
        };
        let raw_key = key.trim();
        let key = raw_key.to_ascii_lowercase();
        let val = val.trim();
        match key.as_str() {
            "theme" => {
                if let Some(theme) = AppTheme::from_key(val) {
                    prefs.theme = theme;
                }
            }
            "language" | "lang" => {
                if let Some(lang) = Language::from_locale(val) {
                    prefs.language = Some(lang);
                }
            }
            "auto_update_modified" => {
                if let Some(enabled) = parse_bool(val) {
                    prefs.auto_update_modified = enabled;
                }
            }
            "write_epub2_cover_meta" => {
                if let Some(enabled) = parse_bool(val) {
                    prefs.write_epub2_cover_meta = enabled;
                }
            }
            _ => {
                // NO2-14: preserve unknown keys for round-trip.
                if let Some(existing) = prefs
                    .unknown_keys
                    .iter_mut()
                    .find(|(k, _)| k.eq_ignore_ascii_case(raw_key))
                {
                    existing.1 = val.to_string();
                } else if prefs.unknown_keys.len() < 256 {
                    prefs
                        .unknown_keys
                        .push((raw_key.to_string(), val.to_string()));
                }
            }
        }
    }
    prefs
}

fn parse_bool(val: &str) -> Option<bool> {
    match val.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

pub fn serialize_prefs(prefs: &Prefs) -> String {
    let lang_line = prefs
        .language
        .map(|l| format!("language={}\n", l.code()))
        .unwrap_or_default();
    let mut out = format!(
        "theme={}\n{lang_line}auto_update_modified={}\nwrite_epub2_cover_meta={}\n",
        prefs.theme.as_str(),
        prefs.auto_update_modified,
        prefs.write_epub2_cover_meta,
    );
    for (key, value) in &prefs.unknown_keys {
        // Only round-trip lines that cannot break the file format or
        // shadow a known key.
        let known = matches!(
            key.to_ascii_lowercase().as_str(),
            "theme" | "language" | "lang" | "auto_update_modified" | "write_epub2_cover_meta"
        );
        if !known
            && !key.is_empty()
            && !key.contains(['=', '\n', '\r'])
            && !value.contains(['\n', '\r'])
        {
            out.push_str(&format!("{key}={value}\n"));
        }
    }
    out
}

/// Maximum accepted `settings.cfg` size (NO2-14).
pub const MAX_PREFS_BYTES: u64 = 64 * 1024;

pub fn load_prefs_from(path: &Path) -> (Prefs, Option<String>) {
    use std::io::Read;
    // Bounded read (NO2-14): a huge or hostile settings file must not be
    // slurped whole. The warning is a detail string; the UI localizes it
    // (NO2-11 `log_prefs_failed`).
    let read = (|| -> std::io::Result<String> {
        let mut file = fs::File::open(path)?;
        let mut buf = Vec::new();
        file.by_ref()
            .take(MAX_PREFS_BYTES + 1)
            .read_to_end(&mut buf)?;
        if buf.len() as u64 > MAX_PREFS_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("settings file exceeds {MAX_PREFS_BYTES} bytes"),
            ));
        }
        String::from_utf8(buf)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))
    })();
    match read {
        Ok(content) => (parse_prefs(&content), None),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => (Prefs::default(), None),
        Err(err) => {
            let detail = format!("{}: {err}", path.display());
            eprintln!("nufolio: failed to read preferences: {detail}");
            (Prefs::default(), Some(detail))
        }
    }
}

pub fn load_saved_prefs_with_warning() -> (Prefs, Option<String>) {
    let Some(path) = prefs_path() else {
        return (Prefs::default(), None);
    };
    load_prefs_from(&path)
}

pub fn load_saved_prefs() -> Prefs {
    load_saved_prefs_with_warning().0
}

pub fn save_prefs(prefs: &Prefs) -> std::io::Result<()> {
    let Some(path) = prefs_path() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Unable to determine preferences directory",
        ));
    };
    save_prefs_to(&path, prefs)
}

/// Strip the Windows verbatim (`\\?\`) prefix `canonicalize` adds:
/// tempfile persist/rename over an existing file misbehaves with
/// verbatim paths on some Windows setups. UNC verbatim paths
/// (`\\?\UNC\...`) are left untouched.
pub(crate) fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix("\\\\?\\") {
        if !rest.starts_with("UNC\\") {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

/// Atomically writes prefs via a sibling temp file + fsync + rename (NO-16),
/// so an interrupted write never truncates the existing settings file.
pub fn save_prefs_to(path: &Path, prefs: &Prefs) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    // NO2-14: if settings.cfg is a symlink, replace its target instead of
    // replacing the link itself with a regular file.
    let target = fs::canonicalize(path)
        .map(|canonical| strip_verbatim_prefix(&canonical))
        .unwrap_or_else(|_| path.to_path_buf());
    let target_parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(parent);
    let mut tmp = tempfile::NamedTempFile::new_in(target_parent)?;
    tmp.write_all(serialize_prefs(prefs).as_bytes())?;
    tmp.as_file_mut().flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(&target).map_err(|e| e.error)?;
    // Fsync the parent directory so the rename itself is durable.
    #[cfg(unix)]
    {
        if let Ok(dir) = fs::File::open(target_parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

/// Guards against POSIX and Windows backslash/drive-letter ZIP path traversal (carried over from Nuflow).
pub fn is_safe_zip_path(raw: &str) -> bool {
    if raw.is_empty() || raw.contains('\\') || raw.ends_with('/') {
        return false;
    }
    if raw.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return false;
    }
    if raw.starts_with('/') {
        return false;
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }
    !raw.split('/').any(|seg| seg == ".." || seg == ".")
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Strictly percent-decodes a URI path reference into UTF-8.
/// Returns `None` on malformed `%XX` escapes or invalid UTF-8 byte sequences.
pub fn percent_decode_path(raw: &str) -> Option<String> {
    if !raw.contains('%') {
        return Some(raw.to_string());
    }
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0usize;
    while idx < bytes.len() {
        if bytes[idx] == b'%' {
            let hi = hex_val(*bytes.get(idx + 1)?)?;
            let lo = hex_val(*bytes.get(idx + 2)?)?;
            out.push((hi << 4) | lo);
            idx += 3;
        } else {
            out.push(bytes[idx]);
            idx += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Single href resolver (NO-15) shared by OPF manifest hrefs and document
/// references (NO-10). Resolves `href` against the directory of
/// `base_archive_path`, percent-decoding first. Returns `None` for empty,
/// absolute, drive-letter, backslash, NUL, malformed-escape, or
/// archive-root-escaping references.
pub fn resolve_archive_href(base_archive_path: &str, href: &str) -> Option<String> {
    let stripped = href
        .split('#')
        .next()
        .unwrap_or(href)
        .split('?')
        .next()
        .unwrap_or(href);
    let clean = percent_decode_path(stripped)?;
    if clean.is_empty() || clean.contains('\0') || clean.contains('\\') || clean.starts_with('/') {
        return None;
    }
    let bytes = clean.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return None;
    }
    // RV-05: base_archive_path is an already-decoded archive entry path
    // (e.g. OPF path decoded on open or ZIP entry name); do not decode twice
    // or literal '%' characters (from %25) would be rejected.
    let base_dir = base_archive_path
        .rsplit_once('/')
        .map(|(d, _)| d)
        .unwrap_or("");
    let mut parts: Vec<&str> = Vec::new();
    for seg in base_dir.split('/') {
        if !seg.is_empty() && seg != "." {
            if seg == ".." {
                return None;
            }
            parts.push(seg);
        }
    }
    for seg in clean.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return None;
    }
    let resolved = parts.join("/");
    if is_safe_zip_path(&resolved) {
        Some(resolved)
    } else {
        None
    }
}

/// Resolves a relative href against the OPF directory. Lenient display form
/// of [`resolve_archive_href`]: unsafe/escaping hrefs fall back to a plain
/// normalized join so the UI can still show something; validation paths use
/// [`checked_resolve_opf_href`].
pub fn resolve_opf_href(opf_path: &str, href: &str) -> String {
    if let Some(resolved) = resolve_archive_href(opf_path, href) {
        return resolved;
    }
    // RV-17: strip ?query and retain opf_dir in the lenient fallback too.
    let stripped = href
        .split('#')
        .next()
        .unwrap_or(href)
        .split('?')
        .next()
        .unwrap_or(href);
    let clean = percent_decode_path(stripped)
        .unwrap_or_else(|| stripped.to_string())
        .replace('\\', "/");
    let opf_dir = opf_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let mut parts: Vec<&str> = Vec::new();
    for seg in opf_dir.split('/') {
        if !seg.is_empty() && seg != "." {
            parts.push(seg);
        }
    }
    for seg in clean.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// Resolves a relative OPF `href` and returns `None` if it is malformed,
/// unsafe, or escapes the archive root.
pub fn checked_resolve_opf_href(opf_path: &str, href: &str) -> Option<String> {
    resolve_archive_href(opf_path, href)
}

/// Infers image MIME type from a filename extension.
pub fn mime_for_image_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "svg" | "svgz" => Some("image/svg+xml"),
        "avif" => Some("image/avif"),
        _ => None,
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    if bytes as f64 >= MB {
        format!("{:.2} MB", bytes as f64 / MB)
    } else if bytes as f64 >= KB {
        format!("{:.1} KB", bytes as f64 / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Common MARC Relator codes used in Sigil's Metadata Editor.
pub const MARC_RELATORS: &[(&str, &str)] = &[
    ("aut", "Author"),
    ("edt", "Editor"),
    ("ill", "Illustrator"),
    ("trl", "Translator"),
    ("nrt", "Narrator"),
    ("pht", "Photographer"),
    ("bkd", "Book designer"),
    ("cvd", "Cover designer"),
    ("aui", "Author of introduction"),
    ("aft", "Author of afterword"),
    ("ctb", "Contributor"),
    ("pbl", "Publisher"),
    ("adp", "Adapter"),
    ("ann", "Annotator"),
    ("art", "Artist"),
    ("cmp", "Composer"),
    ("cnd", "Conductor"),
    ("cre", "Creator"),
    ("dsr", "Designer"),
    ("fmo", "Former owner"),
    ("hnr", "Honoree"),
    ("ive", "Interviewee"),
    ("ivr", "Interviewer"),
    ("lbt", "Librettist"),
    ("lyr", "Lyricist"),
    ("mus", "Musician"),
    ("prf", "Performer"),
    ("prt", "Printer"),
    ("red", "Editorial director"),
    ("rsp", "Respondent"),
    ("sce", "Scenarist"),
    ("sng", "Singer"),
    ("spk", "Speaker"),
    ("ths", "Thesis advisor"),
    ("wst", "Writer of supplementary textual content"),
];

/// Human-readable (English) name for a MARC relator code, e.g. `aut` ->
/// "Author". Unknown codes return `None` so the UI shows the raw code.
pub fn marc_role_name(code: &str) -> Option<&'static str> {
    let code = code.trim().to_ascii_lowercase();
    MARC_RELATORS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, name)| *name)
}

/// Common language codes (ISO 639-1 and 639-2) with English names, used to
/// annotate `dc:language` values Sigil-style (`pl` -> "Polish") without
/// changing the stored raw code.
pub const LANGUAGE_NAMES: &[(&str, &str)] = &[
    ("en", "English"),
    ("pl", "Polish"),
    ("de", "German"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("nl", "Dutch"),
    ("ru", "Russian"),
    ("uk", "Ukrainian"),
    ("cs", "Czech"),
    ("sk", "Slovak"),
    ("hr", "Croatian"),
    ("sr", "Serbian"),
    ("sl", "Slovenian"),
    ("bg", "Bulgarian"),
    ("mk", "Macedonian"),
    ("be", "Belarusian"),
    ("el", "Greek"),
    ("tr", "Turkish"),
    ("sv", "Swedish"),
    ("da", "Danish"),
    ("nb", "Norwegian"),
    ("no", "Norwegian"),
    ("fi", "Finnish"),
    ("is", "Icelandic"),
    ("et", "Estonian"),
    ("lv", "Latvian"),
    ("lt", "Lithuanian"),
    ("hu", "Hungarian"),
    ("ro", "Romanian"),
    ("ca", "Catalan"),
    ("eu", "Basque"),
    ("gl", "Galician"),
    ("cy", "Welsh"),
    ("ga", "Irish"),
    ("mt", "Maltese"),
    ("sq", "Albanian"),
    ("vi", "Vietnamese"),
    ("id", "Indonesian"),
    ("ms", "Malay"),
    ("fil", "Filipino"),
    ("tl", "Filipino"),
    ("sw", "Swahili"),
    ("hy", "Armenian"),
    ("ka", "Georgian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh", "Chinese"),
    ("ar", "Arabic"),
    ("he", "Hebrew"),
    ("fa", "Persian"),
    ("hi", "Hindi"),
    ("bn", "Bengali"),
    ("ta", "Tamil"),
    ("te", "Telugu"),
    ("th", "Thai"),
    ("la", "Latin"),
    ("eng", "English"),
    ("pol", "Polish"),
    ("deu", "German"),
    ("ger", "German"),
    ("fra", "French"),
    ("fre", "French"),
    ("spa", "Spanish"),
    ("ita", "Italian"),
    ("por", "Portuguese"),
    ("nld", "Dutch"),
    ("dut", "Dutch"),
    ("rus", "Russian"),
    ("ukr", "Ukrainian"),
    ("ces", "Czech"),
    ("cze", "Czech"),
    ("slk", "Slovak"),
    ("hrv", "Croatian"),
    ("srp", "Serbian"),
    ("slv", "Slovenian"),
    ("bul", "Bulgarian"),
    ("mkd", "Macedonian"),
    ("bel", "Belarusian"),
    ("ell", "Greek"),
    ("gre", "Greek"),
    ("tur", "Turkish"),
    ("swe", "Swedish"),
    ("dan", "Danish"),
    ("nor", "Norwegian"),
    ("nob", "Norwegian"),
    ("fin", "Finnish"),
    ("isl", "Icelandic"),
    ("est", "Estonian"),
    ("lav", "Latvian"),
    ("lit", "Lithuanian"),
    ("hun", "Hungarian"),
    ("ron", "Romanian"),
    ("rum", "Romanian"),
    ("cat", "Catalan"),
    ("eus", "Basque"),
    ("baq", "Basque"),
    ("glg", "Galician"),
    ("cym", "Welsh"),
    ("wel", "Welsh"),
    ("gle", "Irish"),
    ("mlt", "Maltese"),
    ("sqi", "Albanian"),
    ("alb", "Albanian"),
    ("vie", "Vietnamese"),
    ("ind", "Indonesian"),
    ("msa", "Malay"),
    ("may", "Malay"),
    ("swa", "Swahili"),
    ("hye", "Armenian"),
    ("arm", "Armenian"),
    ("kat", "Georgian"),
    ("geo", "Georgian"),
    ("jpn", "Japanese"),
    ("kor", "Korean"),
    ("zho", "Chinese"),
    ("chi", "Chinese"),
    ("ara", "Arabic"),
    ("heb", "Hebrew"),
    ("fas", "Persian"),
    ("per", "Persian"),
    ("hin", "Hindi"),
    ("ben", "Bengali"),
    ("tam", "Tamil"),
    ("tel", "Telugu"),
    ("tha", "Thai"),
    ("lat", "Latin"),
];

/// English name for a language tag (`pl`, `pl-PL`, `pol` -> "Polish").
/// Region/script subtags are ignored; unknown codes return `None`.
pub fn language_name(code: &str) -> Option<&'static str> {
    let primary = code
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    LANGUAGE_NAMES
        .iter()
        .find(|(c, _)| *c == primary)
        .map(|(_, name)| *name)
}

/// Raw tag label for tooltips, e.g. `dc:title` or `meta[calibre:title_sort]`.
pub fn metadata_entry_raw_label(entry: &MetaEntry) -> String {
    match entry
        .attrs
        .get("name")
        .or_else(|| entry.attrs.get("property"))
    {
        Some(attr) => format!("{}[{attr}]", entry.name),
        None => entry.name.clone(),
    }
}

/// Sigil-style human-readable, localized label for a metadata element.
/// Reuses the localized Add Metadata / Add Property picker names
/// (`meta_item_names` / `prop_item_names`) plus `tag_label_names` for the
/// few labels the pickers do not have. `dc:identifier` intentionally keeps
/// its raw name, as in Sigil; unknown elements keep their raw/bare name.
pub fn metadata_entry_label(entry: &MetaEntry, tr: &Translations) -> String {
    let meta = &tr.meta_item_names;
    let prop = &tr.prop_item_names;
    let tag = &tr.tag_label_names;
    match entry.kind {
        MetaKind::DublinCore => match entry.name.as_str() {
            "dc:title" => meta[25].into(),
            "dc:creator" => meta[3].into(),
            "dc:contributor" => meta[1].into(),
            "dc:coverage" => meta[2].into(),
            "dc:date" => meta[5].into(),
            "dc:description" => meta[9].into(),
            "dc:format" => meta[10].into(),
            "dc:language" => meta[17].into(),
            "dc:publisher" => meta[18].into(),
            "dc:relation" => meta[19].into(),
            "dc:rights" => meta[20].into(),
            "dc:source" => meta[23].into(),
            "dc:subject" => meta[24].into(),
            "dc:type" => meta[27].into(),
            // Sigil shows the raw name for identifiers.
            _ => entry.name.clone(),
        },
        MetaKind::Meta => {
            if let Some(name) = entry.attrs.get("name") {
                return match name.as_str() {
                    "calibre:title_sort" => meta[26].into(),
                    "calibre:series" => meta[21].into(),
                    "calibre:series_index" => meta[22].into(),
                    "calibre:author_sort" => tag[2].into(),
                    "calibre:rating" => tag[3].into(),
                    "cover" => tag[1].into(),
                    "dcterms:modified" => tag[4].into(),
                    // Sigil shows the bare name (generator, distributor, ...).
                    other => other.to_string(),
                };
            }
            if let Some(property) = entry.attrs.get("property") {
                return match property.as_str() {
                    "role" => prop[5].into(),
                    "file-as" => prop[3].into(),
                    "title-type" => tag[5].into(),
                    "display-seq" => tag[6].into(),
                    "belongs-to-collection" => tag[7].into(),
                    "group-position" => tag[8].into(),
                    "alternate-script" => tag[9].into(),
                    "dcterms:modified" => tag[4].into(),
                    "calibre:title_sort" => meta[26].into(),
                    "calibre:series" => meta[21].into(),
                    "calibre:series_index" => meta[22].into(),
                    other => other.to_string(),
                };
            }
            entry.name.clone()
        }
        MetaKind::Link => tag[10].into(),
        MetaKind::Other => entry.name.clone(),
    }
}

/// Sigil-style human-readable, localized label for an attribute sub-row.
/// A standard identifier scheme (ISBN, DOI, ...) is "Scheme"; anything
/// else (e.g. a calibre scheme) is "Custom Scheme", as in Sigil.
pub fn metadata_attr_label(attr: &str, value: &str, tr: &Translations) -> String {
    let prop = &tr.prop_item_names;
    match attr {
        "id" => prop[4].into(),
        "opf:file-as" | "file-as" => prop[3].into(),
        "opf:role" | "role" => prop[5].into(),
        "opf:scheme" | "scheme" => {
            const STANDARD: &[&str] = &[
                "isbn", "issn", "doi", "asin", "uuid", "urn", "url", "uri", "pmid",
            ];
            if STANDARD.contains(&value.trim().to_ascii_lowercase().as_str()) {
                prop[6].into()
            } else {
                prop[1].into()
            }
        }
        "opf:event" | "event" => prop[2].into(),
        "xml:lang" => prop[7].into(),
        "lang" => tr.meta_item_names[17].into(),
        "refines" => tr.tag_label_names[0].into(),
        other => other.to_string(),
    }
}

/// Human-readable annotation shown next to an element's raw editable value
/// (`pl` -> "Polish", a `role` refinement `aut` -> "Author"). The stored
/// value is never rewritten; unknown codes get no annotation.
pub fn metadata_value_hint(entry: &MetaEntry, value: &str) -> Option<&'static str> {
    if entry.kind == MetaKind::DublinCore && entry.name == "dc:language" {
        return language_name(value);
    }
    if entry.kind == MetaKind::Meta
        && entry.attrs.get("property").map(String::as_str) == Some("role")
    {
        return marc_role_name(value);
    }
    None
}

/// Human-readable annotation for an attribute sub-row value
/// (`opf:role="aut"` -> "Author", `xml:lang="pl"` -> "Polish").
pub fn metadata_attr_value_hint(attr: &str, value: &str) -> Option<&'static str> {
    match attr {
        "opf:role" | "role" => marc_role_name(value),
        "xml:lang" | "lang" => language_name(value),
        _ => None,
    }
}

/// Pre-save validation issue (NO-05). `detail` carries the offending
/// field/id/path; rendering is localized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidationIssue {
    MissingField {
        field: String,
    },
    EmptyField {
        field: String,
    },
    DuplicateManifestId {
        id: String,
    },
    MissingManifestFile {
        path: String,
    },
    DanglingCover {
        id: String,
    },
    /// Package `unique-identifier` points at an id no metadata entry has.
    DanglingUniqueIdentifier {
        uid: String,
    },
    /// Two metadata elements share the same XML `id` attribute.
    DuplicateMetadataId {
        id: String,
    },
    /// A `<spine><itemref idref="...">` does not match any manifest item ID.
    DanglingSpineIdref {
        idref: String,
    },
    /// A manifest `href` uses a disallowed URI scheme (e.g. `file://`).
    UnsafeManifestHref {
        path: String,
    },
    /// A remote `http://`/`https://` manifest item lacks `properties="remote-resources"`.
    MissingRemoteResourcesProperty {
        id: String,
    },
}

impl ValidationIssue {
    pub fn localize(&self, tr: &Translations) -> String {
        match self {
            Self::MissingField { field } => fill(tr.validation_missing_field, &[("field", field)]),
            Self::EmptyField { field } => fill(tr.validation_empty_field, &[("field", field)]),
            Self::DuplicateManifestId { id } => fill(tr.validation_duplicate_id, &[("id", id)]),
            Self::MissingManifestFile { path } => {
                fill(tr.validation_missing_file, &[("path", path)])
            }
            Self::DanglingCover { id } => fill(tr.validation_dangling_cover, &[("id", id)]),
            Self::DanglingUniqueIdentifier { uid } => fill(
                tr.validation_dangling_unique_id,
                &[
                    ("uid", uid),
                    ("tab", tr.tab_metadata_tags),
                    ("add_prop", tr.btn_add_property),
                    ("id_attr", tr.prop_item_names[4]),
                    ("fix", tr.validation_fix),
                ],
            ),
            Self::DuplicateMetadataId { id } => {
                fill(tr.validation_duplicate_meta_id, &[("id", id)])
            }
            Self::DanglingSpineIdref { idref } => {
                fill(tr.validation_dangling_spine_idref, &[("idref", idref)])
            }
            Self::UnsafeManifestHref { path } => fill(tr.validation_unsafe_href, &[("path", path)]),
            Self::MissingRemoteResourcesProperty { id } => {
                fill(tr.validation_missing_remote_resources, &[("id", id)])
            }
        }
    }
}

impl std::fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingField { field } => write!(f, "Missing required field: {field}"),
            Self::EmptyField { field } => write!(f, "Empty field: {field}"),
            Self::DuplicateManifestId { id } => write!(f, "Duplicate manifest ID: {id}"),
            Self::MissingManifestFile { path } => {
                write!(f, "Manifest file missing from archive: {path}")
            }
            Self::DanglingCover { id } => {
                write!(f, "Cover points to missing manifest item: {id}")
            }
            Self::DanglingUniqueIdentifier { uid } => write!(
                f,
                "Package unique-identifier=\"{uid}\" does not match any metadata entry: \
                 no element has id=\"{uid}\". Fix: select a dc:identifier row in Metadata tags, \
                 Add Property -> Id Attribute, set it to \"{uid}\" - or use the Fix button."
            ),
            Self::DuplicateMetadataId { id } => write!(f, "Duplicate metadata ID: {id}"),
            Self::DanglingSpineIdref { idref } => {
                write!(f, "Spine itemref points to missing manifest item: {idref}")
            }
            Self::UnsafeManifestHref { path } => {
                write!(f, "Disallowed manifest href scheme: {path}")
            }
            Self::MissingRemoteResourcesProperty { id } => {
                write!(
                    f,
                    "Remote manifest item '{id}' is missing the remote-resources property"
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r3_07_strip_verbatim_prefix_handles_drive_unc_and_regular_paths() {
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\C:\Users\book.epub")),
            PathBuf::from(r"C:\Users\book.epub")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\UNC\server\share\book.epub")),
            PathBuf::from(r"\\?\UNC\server\share\book.epub")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new("/tmp/book.epub")),
            PathBuf::from("/tmp/book.epub")
        );
    }
}
