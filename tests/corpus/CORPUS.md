# Nufolio Bundled EPUB Test Corpus

This corpus contains **8 verified free and open source EPUB fixtures**, a lean
subset of [Nuflow's 132-book multilingual corpus](https://github.com/RustedNewfie/Nuflow/tree/main/tests/corpus)
(same owner, same public-domain/CC0 licensing — see
[LICENSE-CORPUS.md](LICENSE-CORPUS.md)). It aligns Nufolio with its companions:
Nuflow ships `tests/corpus/` fixtures plus an EPUBCheck CI job, and Nuframe
ships `tests/corpus/` CBZ/CBR fixtures; Nufolio previously only built synthetic
EPUBs in code (`tests/corpus_tests.rs`).

## Purpose

1. **Metadata round-trip on real fixtures**: `bundled_corpus_fixtures_roundtrip_with_metadata_edit`
   in `tests/corpus_tests.rs` opens every fixture, checks a non-empty
   `dc:title`, retitles it, saves to a temp file, and reopens it, asserting the
   edited title, the original `dc:language`, and the image inventory survive,
   with OCF packaging invariants (mimetype first + `Stored`, pre-compressed
   media `Stored`, everything else DEFLATE) on the saved file. Source fixtures
   are never modified.
2. **Multi-script metadata integrity**: Latin (Polish/German/English), Greek,
   Cyrillic, Armenian, Georgian, and Vietnamese diacritics exercise OPF
   parsing/serialization beyond ASCII. EPUB 2/3, cover, series, and refines
   variants remain covered by the synthetic corpus cases in
   `tests/corpus_tests.rs`.
3. **Structural EPUB validation**: the CI job `EPUBCheck (saved corpus round-trip)`
   mirrors Nuflow's — pinned EPUBCheck 5.4.0 (SHA-256 verified) run across all
   exported round-tripped bundled corpus EPUBs (`target/epubcheck-saved/*.epub`,
   exported by the bundled-corpus test with `NUFOLIO_EXPORT_SAVED_DIR`).

For larger ad-hoc runs, the env-gated external runner still applies:
`NUFOLIO_CORPUS_DIR=/path/to/epubs cargo test --test corpus_tests -- --nocapture`.

## Corpus Catalog (8 Books)

| Language | Title | Author | Path | License |
|---|---|---|---|---|
| `pl` | **Pan Tadeusz (Księga I)** | Adam Mickiewicz | `tests/corpus/pl/pan-tadeusz.epub` | Public Domain / CC0 |
| `en` | **Alice's Adventures in Wonderland** | Lewis Carroll | `tests/corpus/en/alices-adventures-in-wonderland.epub` | Public Domain / CC0 |
| `de` | **Faust: Eine Tragödie** | Johann Wolfgang von Goethe | `tests/corpus/de/faust.epub` | Public Domain / CC0 |
| `el` | **Οδύσσεια (Ραψωδία Α)** | Όμηρος | `tests/corpus/el/odyssey.epub` | Public Domain / CC0 |
| `ru` | **Евгений Онегин (Глава первая)** | Александр Пушкин | `tests/corpus/ru/eugene-onegin.epub` | Public Domain / CC0 |
| `hy` | **Գիքորը** | Հովհաննես Թումանյան | `tests/corpus/hy/gikor.epub` | Public Domain / CC0 |
| `ka` | **ვეფხისტყაოსანი** | შოთა რუსთაველი | `tests/corpus/ka/knight-in-the-panthers-skin.epub` | Public Domain / CC0 |
| `vi` | **Đoạn Trường Tân Thanh (Truyện Kiều)** | Nguyễn Du | `tests/corpus/vi/truyen-kieu.epub` | Public Domain / CC0 |
