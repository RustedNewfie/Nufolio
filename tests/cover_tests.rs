use nufolio_epub_editor::metadata::OpfDocument;
use nufolio_epub_editor::types::ImageAsset;
use nufolio_epub_editor::{
    cover::{
        build_image_inventory_lazy, extract_document_references, next_unique_image_location_paths,
        next_unique_manifest_id, preview_image_limits, sniff_image_media_type,
        validate_imported_image, MAX_IMAGE_DIMENSION,
    },
    metadata::parse_opf_document,
    types::{checked_resolve_opf_href, is_safe_zip_path, percent_decode_path, resolve_opf_href},
};
use std::collections::{BTreeMap, BTreeSet};

// NO2-09: the non-lazy inventory/location helpers were deleted from the
// library; tests adapt the lazy/paths variants over in-memory entries.
fn build_image_inventory(
    opf_path: &str,
    opf: &OpfDocument,
    entries: &BTreeMap<String, Vec<u8>>,
) -> Vec<ImageAsset> {
    let sizes: BTreeMap<String, u64> = entries
        .iter()
        .map(|(path, data)| (path.clone(), data.len() as u64))
        .collect();
    build_image_inventory_lazy(opf_path, opf, &sizes, &|path| entries.get(path).cloned())
}

fn next_unique_image_location(
    opf_path: &str,
    opf: &OpfDocument,
    entries: &BTreeMap<String, Vec<u8>>,
    raw_name: &str,
) -> (String, String) {
    let paths: BTreeSet<String> = entries.keys().cloned().collect();
    next_unique_image_location_paths(opf_path, opf, &paths, raw_name)
}

fn make_opf() -> nufolio_epub_editor::metadata::OpfDocument {
    parse_opf_document(
        br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:test</dc:identifier>
    <dc:title>Cover Test</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="cover" href="images/cover.png" media-type="image/png" properties="cover-image"/>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/></spine>
</package>"#,
    )
    .unwrap()
}

#[cfg_attr(windows, ignore)]
#[test]
fn detects_manifest_images_orphans_and_xhtml_refs() {
    let opf = make_opf();
    let mut entries = BTreeMap::new();
    entries.insert("OEBPS/images/cover.png".into(), vec![1, 2, 3, 4]);
    entries.insert("OEBPS/images/orphan.jpg".into(), vec![5, 6, 7]);
    entries.insert(
        "OEBPS/text/ch1.xhtml".into(),
        b"<img src=\"../images/cover.png\"/>".to_vec(),
    );

    let inv = build_image_inventory("OEBPS/content.opf", &opf, &entries);
    assert_eq!(inv.len(), 2);
    assert!(inv[0].is_cover);
    assert_eq!(inv[0].xhtml_refs, 1);
    assert!(inv[1].is_orphan);
    assert_eq!(inv[1].archive_path, "OEBPS/images/orphan.jpg");
}

#[cfg_attr(windows, ignore)]
#[test]
fn generates_collision_free_paths_and_manifest_ids() {
    let opf = make_opf();
    let mut entries = BTreeMap::new();
    entries.insert("OEBPS/images/cover.png".into(), vec![0u8]);

    let (href, archive_path) =
        next_unique_image_location("OEBPS/content.opf", &opf, &entries, "cover.png");
    assert_eq!(href, "images/cover-1.png");
    assert_eq!(archive_path, "OEBPS/images/cover-1.png");

    let id = next_unique_manifest_id(&opf, "cover.png");
    assert_eq!(id, "cover_1");
}

#[cfg_attr(windows, ignore)]
#[test]
fn matches_xhtml_refs_case_insensitively_with_boundaries_and_counts_orphans() {
    let opf = make_opf();
    let mut entries = BTreeMap::new();
    entries.insert("OEBPS/images/cover.png".into(), vec![1, 2]);
    entries.insert("OEBPS/images/orphan.jpg".into(), vec![3, 4]);
    entries.insert(
        "OEBPS/text/CH1.XHTML".into(),
        b"<img src=\"../images/my-cover.png\"/><img src=\"../images/orphan.jpg\"/>".to_vec(),
    );

    let inv = build_image_inventory("OEBPS/content.opf", &opf, &entries);
    let cover = inv.iter().find(|a| a.id == "cover").unwrap();
    assert_eq!(cover.xhtml_refs, 0);

    let orphan = inv.iter().find(|a| a.is_orphan).unwrap();
    assert_eq!(orphan.xhtml_refs, 1);
}

#[cfg_attr(windows, ignore)]
#[test]
fn sanitizes_dotfiles_and_defaults_empty_manifest_image_dir() {
    let empty_opf = parse_opf_document(
        br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:empty</dc:identifier>
    <dc:title>Empty</dc:title>
    <dc:language>en</dc:language>
  </metadata>
  <manifest/>
  <spine/>
</package>"#,
    )
    .unwrap();
    let entries = BTreeMap::new();

    let (href, archive_path) =
        next_unique_image_location("OEBPS/content.opf", &empty_opf, &entries, ".png");
    assert_eq!(href, "images/image.png");
    assert_eq!(archive_path, "OEBPS/images/image.png");

    let (special_href, _) = next_unique_image_location(
        "OEBPS/content.opf",
        &empty_opf,
        &entries,
        "my cover (final)!.JPG",
    );
    assert_eq!(special_href, "images/my_cover__final__.jpg");

    assert_eq!(next_unique_manifest_id(&empty_opf, ".png"), "image");
    assert_eq!(next_unique_manifest_id(&empty_opf, "123.png"), "img_123");
}

#[cfg_attr(windows, ignore)]
#[test]
fn reads_png_dimensions_from_header_and_ignores_invalid_bytes() {
    const MIN_PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2,
        0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 8, 215, 99, 248, 255, 255, 63, 0,
        5, 254, 2, 254, 167, 53, 129, 132, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let opf = make_opf();
    let mut entries = BTreeMap::new();
    entries.insert("OEBPS/images/cover.png".into(), MIN_PNG.to_vec());
    entries.insert("OEBPS/images/broken.jpg".into(), b"not-a-jpeg".to_vec());

    let inv = build_image_inventory("OEBPS/content.opf", &opf, &entries);
    let cover = inv.iter().find(|a| a.id == "cover").unwrap();
    assert_eq!(cover.dimensions, Some((1, 1)));

    let broken = inv.iter().find(|a| a.is_orphan).unwrap();
    assert_eq!(broken.dimensions, None);
}

#[cfg_attr(windows, ignore)]
#[test]
fn avoids_case_colliding_image_locations() {
    let opf = make_opf();
    let mut entries = BTreeMap::new();
    entries.insert("OEBPS/images/Cover.png".into(), vec![0u8]);

    let (href, archive_path) =
        next_unique_image_location("OEBPS/content.opf", &opf, &entries, "cover.png");
    assert_eq!(href, "images/cover-1.png");
    assert_eq!(archive_path, "OEBPS/images/cover-1.png");
}

#[cfg_attr(windows, ignore)]
#[test]
fn rejects_oversized_png_dimensions_with_image_limits() {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }

    let limits = preview_image_limits();
    assert_eq!(limits.max_image_width, Some(MAX_IMAGE_DIMENSION));
    assert_eq!(limits.max_image_height, Some(MAX_IMAGE_DIMENSION));

    let oversized_w = MAX_IMAGE_DIMENSION + 1;
    let mut ihdr = Vec::with_capacity(17);
    ihdr.extend_from_slice(b"IHDR");
    ihdr.extend_from_slice(&oversized_w.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let crc = crc32(&ihdr);

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(&ihdr);
    png.extend_from_slice(&crc.to_be_bytes());

    let opf = make_opf();
    let mut entries = BTreeMap::new();
    entries.insert("OEBPS/images/cover.png".into(), png);

    let inv = build_image_inventory("OEBPS/content.opf", &opf, &entries);
    let cover = inv.iter().find(|a| a.id == "cover").unwrap();
    assert_eq!(cover.dimensions, None);
}

#[cfg_attr(windows, ignore)]
#[test]
fn rev07_extract_document_references_skips_dtd_subset_angle_brackets() {
    let xhtml = concat!(
        r#"<!DOCTYPE html [<!ENTITY foo "a>b"><!ENTITY bar "c>d">]>"#,
        r#"<html><body><img src="../images/cover.png"/></body></html>"#
    );
    let refs = extract_document_references("OEBPS/text/ch1.xhtml", xhtml);
    assert_eq!(refs, vec!["OEBPS/images/cover.png".to_string()]);
}

#[cfg_attr(windows, ignore)]
#[test]
fn rev13_matches_shared_parity_contract_vectors() {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/parity_vectors.tsv"
    ))
    .expect("read parity_vectors.tsv");
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('\t').collect();
        match cols[0] {
            "RESOLVE_OPF_HREF" => {
                assert_eq!(resolve_opf_href(cols[1], cols[2]), cols[3]);
            }
            "CHECKED_RESOLVE_OPF_HREF" => {
                assert_eq!(
                    checked_resolve_opf_href(cols[1], cols[2])
                        .as_deref()
                        .unwrap_or("NONE"),
                    cols[3]
                );
            }
            "SAFE_ZIP_PATH" => {
                assert_eq!(is_safe_zip_path(cols[1]).to_string(), cols[2]);
            }
            "PERCENT_DECODE" => {
                assert_eq!(
                    percent_decode_path(cols[1]).as_deref().unwrap_or("NONE"),
                    cols[2]
                );
            }
            "EXTRACT_REFS" => {
                let text = cols[2].replace("\\n", "\n");
                let mut refs = extract_document_references(cols[1], &text);
                refs.sort();
                assert_eq!(refs.join(","), cols[3]);
            }
            "SNIFF_SVG" => {
                let text = cols[1].replace("\\n", "\n");
                assert_eq!(
                    sniff_image_media_type(text.as_bytes()).unwrap_or("NONE"),
                    cols[2]
                );
            }
            "PROTECTION" => {
                use nufolio_epub_editor::epub::detect_book_protection;
                let mut entries = BTreeMap::new();
                if cols[1] != "NONE" {
                    entries.insert(
                        "META-INF/encryption.xml".to_string(),
                        cols[1].as_bytes().to_vec(),
                    );
                }
                if cols[2] == "1" {
                    entries.insert("META-INF/rights.xml".to_string(), b"<rights/>".to_vec());
                }
                let protection = detect_book_protection(&entries);
                let got = format!(
                    "{}|{}|{}",
                    protection
                        .encrypted_entries
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(","),
                    protection
                        .obfuscated_fonts
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(","),
                    u8::from(protection.has_rights)
                );
                assert_eq!(got, cols[3]);
            }
            "FILL" => {
                let pairs: Vec<(&str, &str)> = cols[2]
                    .split(',')
                    .filter_map(|pair| pair.split_once('='))
                    .collect();
                assert_eq!(nufolio_epub_editor::i18n::fill(cols[1], &pairs), cols[3]);
            }
            "UTC_FORMAT" => {
                let secs: i64 = cols[1].parse().unwrap();
                assert_eq!(
                    nufolio_epub_editor::metadata::format_utc_iso8601(secs),
                    cols[2]
                );
            }
            "OPF_MANIFEST_ATTRS" => {
                let doc = parse_opf_document(cols[1].as_bytes()).unwrap();
                let out = String::from_utf8(
                    nufolio_epub_editor::metadata::serialize_opf_document(&doc).unwrap(),
                )
                .unwrap();
                assert!(
                    out.contains(cols[2]),
                    "serialized OPF missing {}: {out}",
                    cols[2]
                );
                // Metadata value whitespace preserved (NO2-10).
                assert!(out.contains("  Spaced Title  "), "{out}");
            }
            other => panic!("Unknown parity vector kind: {other}"),
        }
    }
}

#[cfg_attr(windows, ignore)]
#[test]
fn imp10_extract_document_references_recovers_from_unclosed_style_comment_or_quote() {
    let unclosed_comment = concat!(
        r#"<html><head><style>/* unclosed comment"#,
        r#"</style></head><body><img src="../images/cover.png"/></body></html>"#,
    );
    let refs_comment = extract_document_references("OEBPS/text/ch1.xhtml", unclosed_comment);
    assert_eq!(refs_comment, vec!["OEBPS/images/cover.png".to_string()]);

    let unclosed_quote = concat!(
        r#"<html><head><style>.x { content: "unclosed; }"#,
        r#"</style></head><body><img src="../images/cover.png"/></body></html>"#,
    );
    let refs_quote = extract_document_references("OEBPS/text/ch1.xhtml", unclosed_quote);
    assert_eq!(refs_quote, vec!["OEBPS/images/cover.png".to_string()]);
}

#[cfg_attr(windows, ignore)]
#[test]
fn aud11_12_14_svg_root_notation_uri_schemes_and_dot_filenames() {
    let ns_svg = br#"<svg:svg xmlns:svg="http://www.w3.org/2000/svg"></svg:svg>"#;
    assert_eq!(sniff_image_media_type(ns_svg), Some("image/svg+xml"));
    assert!(validate_imported_image("image/svg+xml", ns_svg).is_ok());

    let multi_root = br#"<svg xmlns="http://www.w3.org/2000/svg"/><svg/>"#;
    assert!(validate_imported_image("image/svg+xml", multi_root).is_err());

    let ext_notation = br#"<!DOCTYPE svg [ <!NOTATION n SYSTEM "http://example.com/x"> ]><svg/>"#;
    assert!(validate_imported_image("image/svg+xml", ext_notation).is_err());

    let xhtml = concat!(
        r#"<html><body>"#,
        r#"<img src="DATA:image/png;base64,AAA"/>"#,
        r#"<a href="MAILTO:a@example.com">x</a>"#,
        r#"<a href="JavaScript:void(0)">y</a>"#,
        r#"<img src="../images/real.png"/>"#,
        r#"</body></html>"#,
    );
    assert_eq!(
        extract_document_references("OEBPS/text/ch1.xhtml", xhtml),
        vec!["OEBPS/images/real.png".to_string()]
    );

    let opf = make_opf();
    let entries = BTreeMap::new();
    let (href, archive_path) =
        next_unique_image_location("OEBPS/content.opf", &opf, &entries, "..png");
    assert_eq!(href, "images/image.png");
    assert_eq!(archive_path, "OEBPS/images/image.png");
}
