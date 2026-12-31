use nufolio_epub_editor::{
    epub::{write_max_compressed_epub, EpubBook, MIMETYPE_BYTES},
    types::{EpubVersion, MetaKind, Prefs},
};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::tempdir;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const MIN_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 8, 215, 99, 248, 255, 255, 63, 0, 5, 254,
    2, 254, 167, 53, 129, 132, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

struct CorpusCase {
    name: &'static str,
    opf_path: &'static str,
    opf_xml: &'static str,
    expected_version: EpubVersion,
    expected_cover: Option<&'static str>,
    expected_images: usize,
    extra_entries: Vec<(&'static str, Vec<u8>)>,
    preserved_token: Option<&'static str>,
}

fn container_xml(opf_path: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="{opf_path}" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#
    )
    .into_bytes()
}

fn assert_ocf_invariants(path: &Path) {
    let mut archive = ZipArchive::new(File::open(path).unwrap()).unwrap();
    assert!(
        archive.len() >= 2,
        "saved EPUB must contain mimetype + content"
    );

    let mut first = archive.by_index(0).unwrap();
    assert_eq!(first.name().unwrap(), "mimetype");
    assert_eq!(first.compression(), CompressionMethod::Stored);
    let mut mime = Vec::new();
    first.read_to_end(&mut mime).unwrap();
    assert_eq!(mime.as_slice(), MIMETYPE_BYTES);
    drop(first);

    for idx in 1..archive.len() {
        let entry = archive.by_index(idx).unwrap();
        let name = entry.name().unwrap_or_default().into_owned();
        // NO-04: pre-compressed media is Stored, everything else DEFLATE
        // (mirrors `is_precompressed_media` in src/epub.rs).
        let lower = name.to_ascii_lowercase();
        let expected = if [
            ".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif", ".jxl", ".heic", ".svgz", ".mp3",
            ".mp4", ".m4a", ".m4v", ".flac", ".webm", ".ogg", ".opus", ".woff", ".woff2",
        ]
        .iter()
        .any(|ext| lower.ends_with(ext))
        {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        assert_eq!(entry.compression(), expected, "entry '{name}' compression");
    }
}

fn synthetic_corpus() -> Vec<CorpusCase> {
    vec![
        CorpusCase {
            name: "minimal_epub3",
            opf_path: "OEBPS/content.opf",
            opf_xml: r##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:corpus-min-3</dc:identifier>
    <dc:title>Minimal Three</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"##,
            expected_version: EpubVersion::V3,
            expected_cover: None,
            expected_images: 0,
            extra_entries: vec![(
                "OEBPS/text/ch1.xhtml",
                b"<html><body><p>Hello world</p></body></html>".to_vec(),
            )],
            preserved_token: None,
        },
        CorpusCase {
            name: "rich_epub3_refines_and_calibre",
            opf_path: "EPUB/package.opf",
            opf_xml: r##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="bookid">urn:isbn:9780000000002</dc:identifier>
    <dc:title id="t1">Harbor &amp; Tide</dc:title>
    <meta refines="#t1" property="title-type">main</meta>
    <dc:creator id="c1">Astrid Solberg</dc:creator>
    <meta refines="#c1" property="role" scheme="marc:relators">aut</meta>
    <dc:language>nb</dc:language>
    <meta property="dcterms:modified">2025-02-01T08:00:00Z</meta>
    <meta property="calibre:series">North Sea</meta>
  </metadata>
  <manifest>
    <item id="cov" href="images/cover.png" media-type="image/png" properties="cover-image"/>
    <item id="alt" href="images/alt.png" media-type="image/png"/>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
  <guide><reference type="cover" title="Cover" href="text/ch1.xhtml"/></guide>
</package>"##,
            expected_version: EpubVersion::V3,
            expected_cover: Some("cov"),
            expected_images: 2,
            extra_entries: vec![
                ("EPUB/images/cover.png", MIN_PNG.to_vec()),
                ("EPUB/images/alt.png", MIN_PNG.to_vec()),
                (
                    "EPUB/text/ch1.xhtml",
                    b"<img src=\"../images/cover.png\"/>".to_vec(),
                ),
            ],
            preserved_token: Some("North Sea"),
        },
        CorpusCase {
            name: "classic_epub2_with_opf_attrs",
            opf_path: "OEBPS/content.opf",
            opf_xml: r##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="BookId">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <dc:title>Fjord Almanac</dc:title>
    <dc:creator opf:role="aut" opf:file-as="Solberg, Astrid">Astrid Solberg</dc:creator>
    <dc:identifier id="BookId">urn:uuid:epub2-corpus</dc:identifier>
    <dc:language>en</dc:language>
    <meta name="cover" content="cover-img"/>
    <meta name="custom:publisher-code" content="KEEP-EPUB2"/>
  </metadata>
  <manifest>
    <item id="cover-img" href="images/cover.png" media-type="image/png"/>
    <item id="ch1" href="ch1.htm" media-type="application/xhtml+xml"/>
  </manifest>
  <spine/>
</package>"##,
            expected_version: EpubVersion::V2,
            expected_cover: Some("cover-img"),
            expected_images: 1,
            extra_entries: vec![
                ("OEBPS/images/cover.png", MIN_PNG.to_vec()),
                ("OEBPS/ch1.htm", b"<p>Classic EPUB 2 chapter</p>".to_vec()),
            ],
            preserved_token: Some("KEEP-EPUB2"),
        },
        CorpusCase {
            name: "nested_opf_dir_and_multi_token_properties",
            opf_path: "OPS/packages/main/package.opf",
            opf_xml: r##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <!-- <spine><itemref idref="decoy"/></spine> -->
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:nested-3</dc:identifier>
    <dc:title>Nested &lt;Package&gt;</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="cov" href="../images/cover.png" media-type="image/png" properties="svg cover-image"/>
    <item id="ch1" href="../text/CH1.XHTML" media-type="application/xhtml+xml"/>
  </manifest>
  <spine-notes>ignore</spine-notes>
  <spine/>
  <guide type="toc" href="../text/CH1.XHTML"/>
</package>"##,
            expected_version: EpubVersion::V3,
            expected_cover: Some("cov"),
            expected_images: 2,
            extra_entries: vec![
                ("OPS/packages/images/cover.png", MIN_PNG.to_vec()),
                ("OPS/packages/images/orphan.png", MIN_PNG.to_vec()),
                (
                    "OPS/packages/text/CH1.XHTML",
                    b"<img src=\"../images/my-cover.png\"/><img src=\"../images/orphan.png\"/>"
                        .to_vec(),
                ),
            ],
            preserved_token: Some("guide type=\"toc\""),
        },
        CorpusCase {
            name: "highly_compressible_chapter",
            opf_path: "OEBPS/content.opf",
            opf_xml: r##"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:compress-9</dc:identifier>
    <dc:title>Compression Stress</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"##,
            expected_version: EpubVersion::V3,
            expected_cover: None,
            expected_images: 0,
            extra_entries: vec![(
                "OEBPS/text/ch1.xhtml",
                "<p>Monochrome E-Ink typography on paper. The Newfoundland dog straightened the hardcover. </p>"
                    .repeat(200)
                    .into_bytes(),
            )],
            preserved_token: None,
        },
    ]
}

#[cfg_attr(windows, ignore)]
#[test]
fn synthetic_epub_corpus_roundtrips_with_ocf_and_metadata_invariants() {
    let dir = tempdir().unwrap();
    let prefs = Prefs::default();

    for case in synthetic_corpus() {
        let src_path = dir.path().join(format!("{}.epub", case.name));
        let out_path = dir.path().join(format!("{}.saved.epub", case.name));

        let mut entries = BTreeMap::new();
        entries.insert(
            "META-INF/container.xml".into(),
            container_xml(case.opf_path),
        );
        entries.insert(case.opf_path.into(), case.opf_xml.as_bytes().to_vec());
        for (p, bytes) in case.extra_entries {
            entries.insert(p.into(), bytes);
        }
        write_max_compressed_epub(File::create(&src_path).unwrap(), &entries).unwrap();

        let mut book = EpubBook::open(&src_path).unwrap();
        assert_eq!(
            book.opf().version,
            case.expected_version,
            "case {}",
            case.name
        );
        assert_eq!(
            book.opf().active_cover_id().as_deref(),
            case.expected_cover,
            "case {}",
            case.name
        );

        let inv = book.list_images();
        assert_eq!(inv.len(), case.expected_images, "case {}", case.name);

        if case.name == "nested_opf_dir_and_multi_token_properties" {
            let cov = inv.iter().find(|i| i.id == "cov").unwrap();
            assert_eq!(
                cov.xhtml_refs, 0,
                "substring trap must not match my-cover.png"
            );
            let orphan = inv.iter().find(|i| i.is_orphan).unwrap();
            assert_eq!(
                orphan.xhtml_refs, 1,
                "orphan uppercase XHTML ref must count"
            );
        }

        // Exercise edit + image import + optional cover switch + Save As
        let edited_title = format!("Edited {}", case.name);
        book.edit_opf(|opf| opf.set_first_dc("dc:title", &edited_title));

        let new_img_id = book
            .add_image_bytes(".png", "image/png", MIN_PNG.to_vec(), true, true)
            .unwrap();
        assert_eq!(
            book.opf().active_cover_id().as_deref(),
            Some(new_img_id.as_str())
        );

        let report = book.save_to(&out_path, &prefs).unwrap();
        assert_eq!(report.compression_level, 9);
        assert!(!book.is_dirty());
        assert_ocf_invariants(&out_path);

        let reopened = EpubBook::open(&out_path).unwrap();
        assert_eq!(
            reopened.opf().first_dc("dc:title"),
            Some(edited_title.as_str())
        );
        assert_eq!(
            reopened.opf().active_cover_id().as_deref(),
            Some(new_img_id.as_str())
        );
        assert_eq!(reopened.list_images().len(), case.expected_images + 1);

        if let Some(token) = case.preserved_token {
            let xml = reopened.serialized_opf_xml().unwrap();
            assert!(
                xml.contains(token),
                "case {} lost preserved token '{token}'",
                case.name
            );
        }

        if case.name == "classic_epub2_with_opf_attrs" {
            assert!(reopened
                .opf()
                .metadata
                .iter()
                .any(|m| m.kind == MetaKind::Meta && m.meta_name() == Some("cover")));
        }

        if case.name == "highly_compressible_chapter" {
            let mut z = ZipArchive::new(File::open(&out_path).unwrap()).unwrap();
            let ch = z.by_name("OEBPS/text/ch1.xhtml").unwrap();
            assert!(ch.compressed_size() < ch.size() / 5);
        }
    }
}

#[cfg_attr(windows, ignore)]
#[test]
fn adversarial_corpus_rejects_malformed_and_traversal_archives_cleanly() {
    let dir = tempdir().unwrap();

    let bad_names = [
        "../escape.xml",
        "OEBPS\\backslash.xml",
        "C:\\Windows\\system.ini",
        "/absolute/path.xml",
    ];
    for (idx, bad_name) in bad_names.iter().enumerate() {
        let p = dir.path().join(format!("bad_{idx}.epub"));
        let mut z = ZipWriter::new(File::create(&p).unwrap());
        z.start_file(*bad_name, SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"nope").unwrap();
        z.finish().unwrap();
        assert!(
            EpubBook::open(&p).is_err(),
            "expected rejection for {bad_name}"
        );
    }

    let missing_opf = dir.path().join("missing_opf.epub");
    {
        let mut z = ZipWriter::new(File::create(&missing_opf).unwrap());
        z.start_file("META-INF/container.xml", SimpleFileOptions::default())
            .unwrap();
        z.write_all(&container_xml("OEBPS/absent.opf")).unwrap();
        z.finish().unwrap();
    }
    assert!(EpubBook::open(&missing_opf).is_err());

    let malformed_opf = dir.path().join("malformed_opf.epub");
    {
        let mut z = ZipWriter::new(File::create(&malformed_opf).unwrap());
        z.start_file("META-INF/container.xml", SimpleFileOptions::default())
            .unwrap();
        z.write_all(&container_xml("OEBPS/bad.opf")).unwrap();
        z.start_file("OEBPS/bad.opf", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"<package><metadata><dc:title>unclosed")
            .unwrap();
        z.finish().unwrap();
    }
    assert!(EpubBook::open(&malformed_opf).is_err());
}

fn collect_epubs(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_epubs(&path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("epub"))
        {
            out.push(path);
        }
    }
}

/// Optional real-world EPUB corpus runner (mirrors Nuflow's env-gated corpus suite):
/// `NUFOLIO_CORPUS_DIR=/path/to/epubs cargo test --test corpus_tests -- --nocapture`
#[cfg_attr(windows, ignore)]
#[test]
fn external_real_world_epub_corpus_roundtrips_non_destructively() {
    let Ok(corpus_dir) = std::env::var("NUFOLIO_CORPUS_DIR") else {
        return;
    };
    let root = PathBuf::from(corpus_dir);
    assert!(
        root.is_dir(),
        "NUFOLIO_CORPUS_DIR does not exist: {}",
        root.display()
    );

    let mut books = Vec::new();
    collect_epubs(&root, &mut books);
    books.sort();
    assert!(
        !books.is_empty(),
        "No .epub files found in {}",
        root.display()
    );

    let out_dir = tempdir().unwrap();
    let prefs = Prefs {
        auto_update_modified: false,
        write_epub2_cover_meta: false,
        ..Default::default()
    };

    let mut failures = Vec::new();
    for (idx, path) in books.iter().enumerate() {
        let mut book = match EpubBook::open(path) {
            Ok(b) => b,
            Err(err) => {
                failures.push(format!("{}: open failed: {err}", path.display()));
                continue;
            }
        };
        let meta_count = book.opf().metadata.len();
        let img_count = book.list_images().len();
        let target = out_dir.path().join(format!("corpus_{idx}.epub"));

        if let Err(err) = book.save_to(&target, &prefs) {
            failures.push(format!("{}: save_to failed: {err}", path.display()));
            continue;
        }
        assert_ocf_invariants(&target);

        match EpubBook::open(&target) {
            Ok(reopened) => {
                if reopened.opf().metadata.len() != meta_count {
                    failures.push(format!(
                        "{}: metadata count drift ({} -> {})",
                        path.display(),
                        meta_count,
                        reopened.opf().metadata.len()
                    ));
                }
                if reopened.list_images().len() != img_count {
                    failures.push(format!(
                        "{}: image count drift ({} -> {})",
                        path.display(),
                        img_count,
                        reopened.list_images().len()
                    ));
                }
            }
            Err(err) => {
                failures.push(format!("{}: reopen failed: {err}", path.display()));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "Corpus failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Bundled corpus fixtures in `tests/corpus/` (see `tests/corpus/CORPUS.md`):
/// a lean subset of Nuflow's public-domain/CC0 corpus covering Latin,
/// Greek, Cyrillic, Armenian, Georgian, and Vietnamese-diacritic metadata.
/// Each fixture is opened, retitled, saved, and reopened non-destructively.
#[cfg_attr(windows, ignore)]
#[test]
fn bundled_corpus_fixtures_roundtrip_with_metadata_edit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut books = Vec::new();
    collect_epubs(&root, &mut books);
    books.sort();
    assert_eq!(
        books.len(),
        8,
        "expected 8 bundled corpus fixtures, found: {books:?}"
    );

    let out_dir = tempdir().unwrap();
    let prefs = Prefs {
        auto_update_modified: false,
        write_epub2_cover_meta: false,
        ..Default::default()
    };

    let export_dir = std::env::var_os("NUFOLIO_EXPORT_SAVED_DIR").map(PathBuf::from);
    if let Some(dir) = &export_dir {
        fs::create_dir_all(dir)
            .unwrap_or_else(|err| panic!("failed to create {}: {err}", dir.display()));
    }

    for (idx, path) in books.iter().enumerate() {
        let mut book = EpubBook::open(path)
            .unwrap_or_else(|err| panic!("{}: open failed: {err}", path.display()));
        let title = book
            .opf()
            .first_dc("dc:title")
            .unwrap_or_else(|| panic!("{}: missing dc:title", path.display()))
            .to_owned();
        assert!(
            !title.trim().is_empty(),
            "{}: empty dc:title",
            path.display()
        );
        let language = book.opf().first_dc("dc:language").map(str::to_owned);
        let img_count = book.list_images().len();

        let edited_title = format!("{title} (corpus)");
        book.edit_opf(|opf| opf.set_first_dc("dc:title", &edited_title));

        let target = out_dir.path().join(format!("bundled_{idx}.epub"));
        book.save_to(&target, &prefs)
            .unwrap_or_else(|err| panic!("{}: save_to failed: {err}", path.display()));
        assert_ocf_invariants(&target);

        if let Some(dir) = &export_dir {
            let exported = dir.join(format!("bundled_{idx}.epub"));
            fs::copy(&target, &exported)
                .unwrap_or_else(|err| panic!("failed to export {}: {err}", exported.display()));
        }

        let reopened = EpubBook::open(&target)
            .unwrap_or_else(|err| panic!("{}: reopen failed: {err}", path.display()));
        assert_eq!(
            reopened.opf().first_dc("dc:title"),
            Some(edited_title.as_str()),
            "{}: edited title did not round-trip",
            path.display()
        );
        assert_eq!(
            reopened.opf().first_dc("dc:language"),
            language.as_deref(),
            "{}: dc:language drifted",
            path.display()
        );
        assert_eq!(
            reopened.list_images().len(),
            img_count,
            "{}: image count drifted",
            path.display()
        );
    }
}
