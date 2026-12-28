#![no_main]
use libfuzzer_sys::fuzz_target;
use nufolio_epub_editor::cover::{
    extract_document_references, sniff_image_media_type, validate_imported_image,
};

fuzz_target!(|data: &[u8]| {
    if let Some(media) = sniff_image_media_type(data) {
        let _ = validate_imported_image(media, data);
    }
    for media in [
        "image/png",
        "image/jpeg",
        "image/webp",
        "image/gif",
        "image/svg+xml",
        "image/avif",
    ] {
        let _ = validate_imported_image(media, data);
    }
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = extract_document_references("OEBPS/text/ch1.xhtml", text);
    }
});
