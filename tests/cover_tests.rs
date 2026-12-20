use nufolio_epub_editor::{
    cover::{build_image_inventory, next_unique_image_location, next_unique_manifest_id},
    metadata::parse_opf_document,
};
use std::collections::BTreeMap;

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
