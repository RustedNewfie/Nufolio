use nufolio_epub_editor::open_instances::{bundle_path, dedupe, epub_args, plan, INSTANCE_FLAG};
use std::path::PathBuf;

fn p(name: &str) -> PathBuf {
    PathBuf::from(name)
}

#[cfg_attr(windows, ignore)]
#[test]
fn plan_first_here_rest_spawn() {
    let (first, extra) = plan(vec![p("a.epub"), p("b.epub"), p("c.epub")], false);
    assert_eq!(first, Some(p("a.epub")));
    assert_eq!(extra, vec![p("b.epub"), p("c.epub")]);
}

#[cfg_attr(windows, ignore)]
#[test]
fn plan_spawned_instance_never_respawns() {
    let (first, extra) = plan(vec![p("a.epub"), p("b.epub")], true);
    assert_eq!(first, Some(p("a.epub")));
    assert!(extra.is_empty());
}

#[cfg_attr(windows, ignore)]
#[test]
fn plan_dedupes_and_handles_empty() {
    let (first, extra) = plan(vec![p("a.epub"), p("a.epub")], false);
    assert_eq!(first, Some(p("a.epub")));
    assert!(extra.is_empty());
    assert_eq!(plan(Vec::new(), false), (None, Vec::new()));
    assert_eq!(dedupe(vec![p("b"), p("a"), p("b")]), vec![p("b"), p("a")]);
}

#[cfg_attr(windows, ignore)]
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

#[cfg_attr(windows, ignore)]
#[test]
fn bundle_path_detects_app_bundle_only() {
    assert_eq!(
        bundle_path(&p("/Applications/Nufolio.app/Contents/MacOS/nufolio")),
        Some(p("/Applications/Nufolio.app"))
    );
    assert_eq!(bundle_path(&p("/usr/local/bin/nufolio")), None);
    assert_eq!(bundle_path(&p("/opt/Nufolio/Contents/MacOS/nufolio")), None);
}

#[cfg_attr(windows, ignore)]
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
