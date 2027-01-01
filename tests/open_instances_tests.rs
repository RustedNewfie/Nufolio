use nufolio_epub_editor::open_instances::{bundle_path, dedupe, epub_args, plan, INSTANCE_FLAG};
use std::path::PathBuf;

fn p(name: &str) -> PathBuf {
    PathBuf::from(name)
}

#[test]
fn plan_first_here_rest_spawn() {
    let (first, extra) = plan(vec![p("a.epub"), p("b.epub"), p("c.epub")], false);
    assert_eq!(first, Some(p("a.epub")));
    assert_eq!(extra, vec![p("b.epub"), p("c.epub")]);
}

#[test]
fn plan_spawned_instance_never_respawns() {
    let (first, extra) = plan(vec![p("a.epub"), p("b.epub")], true);
    assert_eq!(first, Some(p("a.epub")));
    assert!(extra.is_empty());
}

#[test]
fn plan_dedupes_and_handles_empty() {
    let (first, extra) = plan(vec![p("a.epub"), p("a.epub")], false);
    assert_eq!(first, Some(p("a.epub")));
    assert!(extra.is_empty());
    assert_eq!(plan(Vec::new(), false), (None, Vec::new()));
    assert_eq!(dedupe(vec![p("b"), p("a"), p("b")]), vec![p("b"), p("a")]);
}

#[test]
fn epub_args_filters_flags_and_non_epub() {
    let dir = std::env::temp_dir().join(format!("nufolio-open-args-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let epub = dir.join("book.EPUB");
    let other = dir.join("notes.txt");
    std::fs::write(&epub, b"x").unwrap();
    std::fs::write(&other, b"x").unwrap();
    let (paths, is_instance) = epub_args(vec![
        p(INSTANCE_FLAG),
        p("--unknown-flag"),
        other,
        dir.join("missing.epub"),
        epub.clone(),
        epub.clone(),
    ]);
    assert!(is_instance);
    assert_eq!(paths, vec![epub]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bundle_path_detects_app_bundle_only() {
    assert_eq!(
        bundle_path(&p("/Applications/Nufolio.app/Contents/MacOS/nufolio")),
        Some(p("/Applications/Nufolio.app"))
    );
    assert_eq!(bundle_path(&p("/usr/local/bin/nufolio")), None);
    assert_eq!(bundle_path(&p("/opt/Nufolio/Contents/MacOS/nufolio")), None);
}

#[test]
fn aud07_epub_args_accepts_hyphen_names_and_dedupes_canonical_paths() {
    let dir = std::env::temp_dir().join(format!("nufolio-open-aud07-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let hyphen = dir.join("-book.epub");
    let regular = dir.join("same.epub");
    std::fs::write(&hyphen, b"x").unwrap();
    std::fs::write(&regular, b"x").unwrap();
    let dot_regular = dir.join(".").join("same.epub");
    let (paths, is_instance) = epub_args(vec![
        p("--"),
        p(INSTANCE_FLAG),
        hyphen.clone(),
        regular.clone(),
        dot_regular,
    ]);
    assert!(!is_instance, "marker after -- must not be treated as flag");
    assert_eq!(paths, vec![hyphen, regular]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no2_07_instance_plan_is_capped_and_reports_dropped() {
    use nufolio_epub_editor::{
        i18n::{fill, Language},
        open_instances::{plan_capped, MAX_EXTRA_INSTANCES},
    };
    let paths: Vec<PathBuf> = (0..40)
        .map(|i| PathBuf::from(format!("/tmp/book{i}.epub")))
        .collect();
    let (first, extra, dropped) = plan_capped(paths.clone(), false);
    assert_eq!(first, Some(PathBuf::from("/tmp/book0.epub")));
    assert_eq!(extra.len(), MAX_EXTRA_INSTANCES);
    assert_eq!(dropped, 40 - 1 - MAX_EXTRA_INSTANCES);
    // Order preserved.
    assert_eq!(extra[0], PathBuf::from("/tmp/book1.epub"));
    // plan() wrapper caps too.
    let (_, extra2) = plan(paths, false);
    assert_eq!(extra2.len(), MAX_EXTRA_INSTANCES);
    // Spawned instance keeps only its first file, drops nothing extra.
    let (first3, extra3, dropped3) = plan_capped(
        vec![PathBuf::from("/tmp/a.epub"), PathBuf::from("/tmp/b.epub")],
        true,
    );
    assert_eq!(first3, Some(PathBuf::from("/tmp/a.epub")));
    assert!(extra3.is_empty());
    assert_eq!(dropped3, 0);
    // Cap message localized in all 44 languages with {count} filled.
    for lang in Language::ALL {
        let tr = lang.tr();
        assert!(!tr.log_instances_capped.is_empty(), "{lang:?}");
        let filled = fill(tr.log_instances_capped, &[("count", "7")]);
        assert!(filled.contains('7'), "{lang:?}: {filled}");
        assert!(!filled.contains("{count}"), "{lang:?}");
    }
}

#[test]
fn is_epub_path_is_case_insensitive_and_strict_on_extension() {
    use nufolio_epub_editor::open_instances::is_epub_path;
    assert!(is_epub_path(&p("book.epub")));
    assert!(is_epub_path(&p("book.EPUB")));
    assert!(is_epub_path(&p("/tmp/My.Book.EpUb")));
    assert!(!is_epub_path(&p("book.epub.zip")));
    assert!(!is_epub_path(&p("notes.txt")));
    assert!(!is_epub_path(&p("epub")));
    assert!(!is_epub_path(&p(".epub")));
}
