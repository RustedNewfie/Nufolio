//! Typed core errors (NO-08/NO-15). The library API returns [`EpubError`]
//! instead of `anyhow`; the UI renders it localized via
//! [`EpubError::localize`], while `Display` keeps an English form for logs
//! and tests. Free-form `detail` payloads carry the underlying OS/parser
//! message, which cannot be translated, inside a localized template.

use crate::i18n::{fill, Translations};
use std::fmt;

pub type Result<T> = std::result::Result<T, EpubError>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EpubError {
    Io {
        detail: String,
    },
    InvalidArchive {
        detail: String,
    },
    UnsafePath {
        path: String,
    },
    DuplicateEntry {
        path: String,
    },
    TooLarge {
        detail: String,
    },
    Missing {
        path: String,
    },
    InvalidOpf {
        detail: String,
    },
    InvalidContainer {
        detail: String,
    },
    UnsupportedImage {
        path: String,
    },
    ImageRejected {
        detail: String,
    },
    ExternalChange {
        path: String,
    },
    InvalidMimetype,
    EmptyImage {
        path: String,
    },
    SaveFailed {
        detail: String,
    },
    NotFound {
        path: String,
    },
    /// Save cancelled via the progress callback (NO-04); original intact.
    Cancelled,
    /// Book is DRM/encryption/font-obfuscation protected (NO2-02); the
    /// requested edit/save could corrupt it and was refused.
    ProtectedBook,
}

/// Stable machine-readable error category (NO2-17), independent of the
/// localized message and of `detail` payload wording.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EpubErrorKind {
    Io,
    InvalidArchive,
    UnsafePath,
    DuplicateEntry,
    TooLarge,
    Missing,
    InvalidOpf,
    InvalidContainer,
    UnsupportedImage,
    ImageRejected,
    ExternalChange,
    InvalidMimetype,
    EmptyImage,
    SaveFailed,
    NotFound,
    Cancelled,
    ProtectedBook,
}

impl EpubError {
    /// Category of this error (NO2-17).
    pub fn kind(&self) -> EpubErrorKind {
        match self {
            Self::Io { .. } => EpubErrorKind::Io,
            Self::InvalidArchive { .. } => EpubErrorKind::InvalidArchive,
            Self::UnsafePath { .. } => EpubErrorKind::UnsafePath,
            Self::DuplicateEntry { .. } => EpubErrorKind::DuplicateEntry,
            Self::TooLarge { .. } => EpubErrorKind::TooLarge,
            Self::Missing { .. } => EpubErrorKind::Missing,
            Self::InvalidOpf { .. } => EpubErrorKind::InvalidOpf,
            Self::InvalidContainer { .. } => EpubErrorKind::InvalidContainer,
            Self::UnsupportedImage { .. } => EpubErrorKind::UnsupportedImage,
            Self::ImageRejected { .. } => EpubErrorKind::ImageRejected,
            Self::ExternalChange { .. } => EpubErrorKind::ExternalChange,
            Self::InvalidMimetype => EpubErrorKind::InvalidMimetype,
            Self::EmptyImage { .. } => EpubErrorKind::EmptyImage,
            Self::SaveFailed { .. } => EpubErrorKind::SaveFailed,
            Self::NotFound { .. } => EpubErrorKind::NotFound,
            Self::Cancelled => EpubErrorKind::Cancelled,
            Self::ProtectedBook => EpubErrorKind::ProtectedBook,
        }
    }

    /// The untranslated detail/path payload, when the variant carries
    /// one. Underlying OS/parser errors are flattened into this string
    /// at construction (they cannot be localized); `kind()` is the
    /// stable programmatic signal, this is for logs/diagnostics.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Self::Io { detail }
            | Self::InvalidArchive { detail }
            | Self::TooLarge { detail }
            | Self::InvalidOpf { detail }
            | Self::InvalidContainer { detail }
            | Self::ImageRejected { detail }
            | Self::SaveFailed { detail } => Some(detail),
            Self::UnsafePath { path }
            | Self::DuplicateEntry { path }
            | Self::Missing { path }
            | Self::UnsupportedImage { path }
            | Self::ExternalChange { path }
            | Self::EmptyImage { path }
            | Self::NotFound { path } => Some(path),
            Self::InvalidMimetype | Self::Cancelled | Self::ProtectedBook => None,
        }
    }

    pub fn io(detail: impl Into<String>) -> Self {
        Self::Io {
            detail: detail.into(),
        }
    }
    pub fn invalid_opf(detail: impl Into<String>) -> Self {
        Self::InvalidOpf {
            detail: detail.into(),
        }
    }
    pub fn image_rejected(detail: impl Into<String>) -> Self {
        Self::ImageRejected {
            detail: detail.into(),
        }
    }

    /// Localized rendering for the UI/log (NO-08).
    pub fn localize(&self, tr: &Translations) -> String {
        match self {
            Self::Io { detail } => fill(tr.err_io, &[("detail", detail)]),
            Self::InvalidArchive { detail } => fill(tr.err_invalid_archive, &[("detail", detail)]),
            Self::UnsafePath { path } => fill(tr.err_unsafe_path, &[("path", path)]),
            Self::DuplicateEntry { path } => fill(tr.err_duplicate_entry, &[("path", path)]),
            Self::TooLarge { detail } => fill(tr.err_too_large, &[("detail", detail)]),
            Self::Missing { path } => fill(tr.err_missing, &[("path", path)]),
            Self::InvalidOpf { detail } => fill(tr.err_invalid_opf, &[("detail", detail)]),
            Self::InvalidContainer { detail } => {
                fill(tr.err_invalid_container, &[("detail", detail)])
            }
            Self::UnsupportedImage { path } => fill(tr.err_unsupported_image, &[("path", path)]),
            Self::ImageRejected { detail } => fill(tr.err_image_rejected, &[("detail", detail)]),
            Self::ExternalChange { path } => fill(tr.err_external_change, &[("path", path)]),
            Self::InvalidMimetype => tr.err_invalid_mimetype.to_string(),
            Self::EmptyImage { path } => fill(tr.err_empty_image, &[("path", path)]),
            Self::SaveFailed { detail } => fill(tr.err_save_failed, &[("detail", detail)]),
            Self::NotFound { path } => fill(tr.err_not_found, &[("path", path)]),
            Self::Cancelled => tr.err_cancelled.to_string(),
            Self::ProtectedBook => tr.err_protected_book.to_string(),
        }
    }
}

impl fmt::Display for EpubError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { detail } => write!(f, "I/O error: {detail}"),
            Self::InvalidArchive { detail } => write!(f, "Invalid EPUB archive: {detail}"),
            Self::UnsafePath { path } => write!(f, "Rejected unsafe path: {path}"),
            Self::DuplicateEntry { path } => {
                write!(f, "Rejected duplicate archive entry: {path}")
            }
            Self::TooLarge { detail } => write!(f, "Size limit exceeded: {detail}"),
            Self::Missing { path } => write!(f, "Missing required file: {path}"),
            Self::InvalidOpf { detail } => write!(f, "Invalid OPF: {detail}"),
            Self::InvalidContainer { detail } => write!(f, "Invalid container.xml: {detail}"),
            Self::UnsupportedImage { path } => write!(f, "Unsupported image: {path}"),
            Self::ImageRejected { detail } => write!(f, "Image rejected: {detail}"),
            Self::ExternalChange { path } => {
                write!(f, "File changed on disk since it was opened: {path}")
            }
            Self::InvalidMimetype => write!(f, "Invalid EPUB mimetype entry"),
            Self::EmptyImage { path } => write!(f, "Cannot add an empty image file: {path}"),
            Self::SaveFailed { detail } => write!(f, "Save failed: {detail}"),
            Self::NotFound { path } => write!(f, "Not found: {path}"),
            Self::Cancelled => write!(f, "Save cancelled"),
            Self::ProtectedBook => write!(
                f,
                "Protected book (DRM/encryption/obfuscated fonts): edit refused to avoid corruption"
            ),
        }
    }
}

impl std::error::Error for EpubError {}

impl From<std::io::Error> for EpubError {
    fn from(e: std::io::Error) -> Self {
        Self::Io {
            detail: e.to_string(),
        }
    }
}

impl From<zip::result::ZipError> for EpubError {
    fn from(e: zip::result::ZipError) -> Self {
        Self::InvalidArchive {
            detail: e.to_string(),
        }
    }
}

impl From<quick_xml::Error> for EpubError {
    fn from(e: quick_xml::Error) -> Self {
        Self::InvalidOpf {
            detail: e.to_string(),
        }
    }
}

impl From<std::str::Utf8Error> for EpubError {
    fn from(e: std::str::Utf8Error) -> Self {
        Self::InvalidOpf {
            detail: e.to_string(),
        }
    }
}

impl From<std::string::FromUtf8Error> for EpubError {
    fn from(e: std::string::FromUtf8Error) -> Self {
        Self::InvalidOpf {
            detail: e.to_string(),
        }
    }
}
