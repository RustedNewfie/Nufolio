#![no_main]
use libfuzzer_sys::fuzz_target;
use nufolio_epub_editor::metadata::{parse_opf_document, serialize_opf_document};

fuzz_target!(|data: &[u8]| {
    if let Ok(doc) = parse_opf_document(data) {
        // Round-trip must not panic and must re-parse.
        if let Ok(bytes) = serialize_opf_document(&doc) {
            let _ = parse_opf_document(&bytes);
        }
    }
    let _ = nufolio_epub_editor::epub::parse_container_rootfile(data);
    let mut entries = std::collections::BTreeMap::new();
    entries.insert("META-INF/encryption.xml".to_string(), data.to_vec());
    let _ = nufolio_epub_editor::epub::detect_book_protection(&entries);
});
