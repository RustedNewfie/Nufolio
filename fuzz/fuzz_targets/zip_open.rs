#![no_main]
use libfuzzer_sys::fuzz_target;
use nufolio_epub_editor::epub::EpubBook;
use std::io::Write;

fuzz_target!(|data: &[u8]| {
    let mut tmp = tempfile::NamedTempFile::new().expect("tempfile");
    let _ = tmp.write_all(data);
    let _ = EpubBook::open(tmp.path());
});
