//! NO2 audit wave 3 (P3) regression tests: NO2-09..NO2-17.

use nufolio_epub_editor::error::{EpubError, EpubErrorKind};
use nufolio_epub_editor::i18n::{fill, Language};
use nufolio_epub_editor::metadata::{
    format_utc_iso8601, parse_opf_document, serialize_opf_document,
};
use nufolio_epub_editor::types::{
    load_prefs_from, parse_prefs, save_prefs_to, serialize_prefs, Prefs,
};
use std::collections::BTreeSet;

#[cfg_attr(windows, ignore)]
#[test]
fn no2_10_opf_roundtrip_preserves_manifest_attrs_comments_and_values() {
    let opf = br#"<?xml version="1.0" encoding="utf-8"?>
<!-- prolog comment -->
<!DOCTYPE package>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <!-- package comment -->
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:x</dc:identifier>
    <dc:title>  Spaced Title  </dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest id="man" data-custom="yes">
    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
  <custom-section foo="bar"/>
</package>
<!-- epilog comment -->
"#;
    let doc = parse_opf_document(opf).unwrap();
    assert_eq!(
        doc.manifest_attrs.get("id").map(String::as_str),
        Some("man")
    );
    assert_eq!(
        doc.manifest_attrs.get("data-custom").map(String::as_str),
        Some("yes")
    );
    assert_eq!(doc.first_dc("dc:title"), Some("  Spaced Title  "));
    let out = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert!(out.contains("<!-- prolog comment -->"), "{out}");
    assert!(out.contains("<!DOCTYPE package>"), "{out}");
    assert!(out.contains("<!-- package comment -->"), "{out}");
    assert!(out.contains("<!-- epilog comment -->"), "{out}");
    assert!(out.contains("custom-section"), "{out}");
    assert!(out.contains("data-custom=\"yes\""), "{out}");
    // Re-parse of the serialized form is stable.
    let doc2 = parse_opf_document(out.as_bytes()).unwrap();
    let out2 = String::from_utf8(serialize_opf_document(&doc2).unwrap()).unwrap();
    assert_eq!(out, out2);
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_10_empty_metadata_and_manifest_are_not_duplicated() {
    let opf =
        br#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"/>
<manifest id="empty-man"/>
<spine/>
</package>"#;
    let doc = parse_opf_document(opf).unwrap();
    assert!(doc.metadata.is_empty());
    assert!(doc.manifest.is_empty());
    assert_eq!(
        doc.manifest_attrs.get("id").map(String::as_str),
        Some("empty-man")
    );
    let out = String::from_utf8(serialize_opf_document(&doc).unwrap()).unwrap();
    assert_eq!(out.matches("<metadata").count(), 1, "{out}");
    assert_eq!(out.matches("<manifest").count(), 1, "{out}");
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_11_fill_is_single_pass() {
    assert_eq!(fill("{a} {b}", &[("a", "{b}"), ("b", "X")]), "{b} X");
    assert_eq!(fill("{unknown}", &[("a", "1")]), "{unknown}");
    assert_eq!(fill("plain", &[("a", "1")]), "plain");
    assert_eq!(fill("{a", &[("a", "1")]), "{a");
    assert_eq!(fill("{{a}}", &[("a", "1")]), "{{a}}");
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_11_i18n_exhaustive_fields_and_placeholders() {
    // Parse the Translations struct + all 44 const blocks from source and
    // verify every field is present, non-empty, and carries the same
    // placeholder set as English.
    // Normalize CRLF: Windows checkouts may convert line endings, and
    // the "\n}" / "\n};" sentinels below must still match.
    let src_owned = include_str!("../src/i18n/mod.rs").replace("\r\n", "\n");
    let src = src_owned.as_str();
    let struct_start = src.find("pub struct Translations {").unwrap();
    let struct_end = src[struct_start..].find("\n}").unwrap() + struct_start;
    let fields: Vec<String> = src[struct_start..struct_end]
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("pub ")
                .and_then(|rest| rest.split(':').next())
                .map(|name| name.trim().to_string())
                .filter(|name| {
                    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                })
        })
        .collect();
    assert!(fields.len() > 100, "fields: {}", fields.len());

    let placeholders = |template: &str| -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut rest = template;
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            match after.find('}') {
                Some(close) => {
                    out.insert(after[..close].to_string());
                    rest = &after[close + 1..];
                }
                None => break,
            }
        }
        out
    };

    let mut blocks: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for chunk in src.split("const TR_").skip(1) {
        let code = chunk[..2].to_string();
        let body_start = chunk.find("Translations {").unwrap();
        let body = &chunk[body_start..];
        let body_end = body.find("\n};").unwrap();
        let mut entries: Vec<(String, String)> = Vec::new();
        for line in body[..body_end].lines() {
            let line = line.trim();
            let field_name = line
                .split_once(':')
                .map(|(name, _)| name.trim())
                .filter(|name| fields.iter().any(|f| f == name));
            match field_name {
                Some(name) => {
                    let rest = line.split_once(':').unwrap().1;
                    entries.push((name.to_string(), rest.trim().to_string()));
                }
                // Continuation of a multi-line value/array.
                None => {
                    if let Some((_, value)) = entries.last_mut() {
                        value.push_str(line);
                    }
                }
            }
        }
        for (_, value) in &mut entries {
            *value = value.trim().trim_end_matches(',').to_string();
        }
        blocks.push((code, entries));
    }
    assert_eq!(blocks.len(), 44, "language blocks");
    let english = &blocks[0].1;
    assert_eq!(english.len(), fields.len(), "en field count");
    for (code, entries) in &blocks {
        assert_eq!(entries.len(), fields.len(), "{code} field count");
        for ((field, value), (_, en_value)) in entries.iter().zip(english.iter()) {
            assert!(
                value.len() > 2 || value == "[",
                "{code}.{field} empty: {value}"
            );
            assert_eq!(
                placeholders(value),
                placeholders(en_value),
                "{code}.{field} placeholders"
            );
        }
    }
    // New wave-3 strings localized everywhere.
    for lang in Language::ALL {
        let tr = lang.tr();
        assert!(!tr.log_prefs_failed.is_empty(), "{lang:?}");
        assert!(!tr.label_images_filter.is_empty(), "{lang:?}");
        assert!(fill(tr.log_prefs_failed, &[("detail", "x")]).contains('x'));
    }
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_12_utc_format_matches_known_timestamps() {
    assert_eq!(format_utc_iso8601(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_utc_iso8601(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(format_utc_iso8601(1_798_761_600), "2027-01-01T00:00:00Z");
    assert_eq!(format_utc_iso8601(4_102_444_800), "2100-01-01T00:00:00Z");
    assert_eq!(format_utc_iso8601(-1), "1969-12-31T23:59:59Z");
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_14_prefs_unknown_keys_bounded_read_and_symlink() {
    // Unknown keys round-trip; known keys are not shadowed.
    let prefs = parse_prefs("theme=dark\nfuture_option=on\nx-custom=hello world\n");
    assert_eq!(prefs.unknown_keys.len(), 2);
    let text = serialize_prefs(&prefs);
    assert!(text.contains("future_option=on"), "{text}");
    assert!(text.contains("x-custom=hello world"), "{text}");
    assert_eq!(parse_prefs(&text), prefs);

    let dir = tempfile::tempdir().unwrap();
    // Oversized settings file is rejected with a warning, defaults used.
    let big = dir.path().join("settings.cfg");
    std::fs::write(&big, "x".repeat(70 * 1024)).unwrap();
    let (loaded, warning) = load_prefs_from(&big);
    assert_eq!(loaded, Prefs::default());
    assert!(warning.is_some());

    // Symlinked settings: save replaces the target, link survives.
    #[cfg(unix)]
    {
        let target = dir.path().join("real.cfg");
        std::fs::write(&target, "theme=light\n").unwrap();
        let link = dir.path().join("link.cfg");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        save_prefs_to(&link, &Prefs::default()).unwrap();
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert!(std::fs::read_to_string(&target).unwrap().contains("theme="));
    }
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_15_cancelled_save_removes_created_parent_dirs() {
    use nufolio_epub_editor::epub::EpubBook;
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("book.epub");
    {
        let file = std::fs::File::create(&src).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("mimetype", stored).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();
        zip.start_file("META-INF/container.xml", deflated).unwrap();
        zip.write_all(br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
        zip.start_file("content.opf", deflated).unwrap();
        zip.write_all(br#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">urn:uuid:x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#).unwrap();
        zip.start_file("ch1.xhtml", deflated).unwrap();
        zip.write_all(b"<html/>").unwrap();
        zip.finish().unwrap();
    }
    let mut book = EpubBook::open(&src).unwrap();
    let target = dir.path().join("new/nested/dir/out.epub");
    let result = book.save_to_with_progress(&target, &Prefs::default(), &mut |_, _| false);
    assert!(matches!(result, Err(EpubError::Cancelled)));
    assert!(!dir.path().join("new").exists(), "created dirs cleaned up");
    // Successful save into a new dir keeps it.
    book.save_to(&target, &Prefs::default()).unwrap();
    assert!(target.exists());
}

#[cfg_attr(windows, ignore)]
#[test]
fn no2_17_error_kind_detail_and_localization_all_variants() {
    let errors = [
        (EpubError::io("x"), EpubErrorKind::Io),
        (
            EpubError::InvalidArchive { detail: "x".into() },
            EpubErrorKind::InvalidArchive,
        ),
        (
            EpubError::UnsafePath { path: "x".into() },
            EpubErrorKind::UnsafePath,
        ),
        (
            EpubError::DuplicateEntry { path: "x".into() },
            EpubErrorKind::DuplicateEntry,
        ),
        (
            EpubError::TooLarge { detail: "x".into() },
            EpubErrorKind::TooLarge,
        ),
        (
            EpubError::Missing { path: "x".into() },
            EpubErrorKind::Missing,
        ),
        (EpubError::invalid_opf("x"), EpubErrorKind::InvalidOpf),
        (
            EpubError::InvalidContainer { detail: "x".into() },
            EpubErrorKind::InvalidContainer,
        ),
        (
            EpubError::UnsupportedImage { path: "x".into() },
            EpubErrorKind::UnsupportedImage,
        ),
        (EpubError::image_rejected("x"), EpubErrorKind::ImageRejected),
        (
            EpubError::ExternalChange { path: "x".into() },
            EpubErrorKind::ExternalChange,
        ),
        (EpubError::InvalidMimetype, EpubErrorKind::InvalidMimetype),
        (
            EpubError::EmptyImage { path: "x".into() },
            EpubErrorKind::EmptyImage,
        ),
        (
            EpubError::SaveFailed { detail: "x".into() },
            EpubErrorKind::SaveFailed,
        ),
        (
            EpubError::NotFound { path: "x".into() },
            EpubErrorKind::NotFound,
        ),
        (EpubError::Cancelled, EpubErrorKind::Cancelled),
        (EpubError::ProtectedBook, EpubErrorKind::ProtectedBook),
    ];
    for (err, kind) in &errors {
        assert_eq!(err.kind(), *kind);
        for lang in Language::ALL {
            let text = err.localize(lang.tr());
            assert!(!text.is_empty(), "{kind:?} {lang:?}");
            assert!(!text.contains("{detail}"), "{kind:?} {lang:?}: {text}");
            assert!(!text.contains("{path}"), "{kind:?} {lang:?}: {text}");
        }
    }
    assert_eq!(EpubError::io("boom").detail(), Some("boom"));
    assert_eq!(EpubError::Cancelled.detail(), None);
}

/// NO2-13 benchmark/timing smoke (ignored by default):
/// `cargo test --locked --test audit2_wave3_tests -- --ignored bench`
#[cfg_attr(windows, ignore)]
#[test]
#[ignore = "benchmark smoke, run manually"]
fn bench_large_book_open_and_inventory() {
    use nufolio_epub_editor::epub::EpubBook;
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("big.epub");
    {
        let file = std::fs::File::create(&src).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("mimetype", stored).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();
        zip.start_file("META-INF/container.xml", deflated).unwrap();
        zip.write_all(br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
        zip.start_file("content.opf", deflated).unwrap();
        zip.write_all(br#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">urn:uuid:x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#).unwrap();
        for i in 0..2000 {
            zip.start_file(format!("text/ch{i}.xhtml"), deflated)
                .unwrap();
            zip.write_all(b"<html><body><p>chapter</p></body></html>")
                .unwrap();
        }
        zip.finish().unwrap();
    }
    let start = std::time::Instant::now();
    let book = EpubBook::open(&src).unwrap();
    let open_elapsed = start.elapsed();
    let start = std::time::Instant::now();
    let (images, _warnings) = book.list_images_with_warnings();
    let inventory_elapsed = start.elapsed();
    eprintln!(
        "bench: open={open_elapsed:?} inventory={inventory_elapsed:?} images={}",
        images.len()
    );
    assert!(open_elapsed.as_secs() < 30);
    assert!(inventory_elapsed.as_secs() < 30);
}
