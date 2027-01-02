use nufolio_epub_editor::{
    error::EpubError,
    i18n::{detect_language_from_candidates, parse_macos_apple_languages, Language},
};

#[test]
fn exposes_all_44_nuflow_languages_with_unique_codes() {
    assert_eq!(Language::ALL.len(), 44);
    let mut seen = std::collections::BTreeSet::new();
    for lang in Language::ALL {
        assert!(seen.insert(lang.code()), "duplicate code: {}", lang.code());
        assert!(!lang.native_name().is_empty());
        let tr = lang.tr();
        assert!(!tr.settings_title.is_empty());
        assert!(!tr.menu_file.is_empty());
        assert!(!tr.btn_open_epub.is_empty());
        assert!(!tr.btn_save.is_empty());
        assert!(!tr.btn_save_as.is_empty());
        assert!(!tr.btn_close_book.is_empty());
        assert!(!tr.tab_metadata_tags.trim().is_empty());
        assert!(tr.tag_label_names.iter().all(|v| !v.trim().is_empty()));
        assert!(!tr.unsaved_title.is_empty());
        assert!(!tr.unsaved_prompt.is_empty());
        assert!(!tr.btn_discard.is_empty());
        assert!(!tr.label_companion_apps.trim().is_empty());
        assert!(!tr.heading_cover_images.is_empty());
        assert!(!tr.heading_save_behavior.is_empty());
        assert!(!tr.err_cancelled.is_empty());
        assert_eq!(EpubError::Cancelled.localize(tr), tr.err_cancelled);
        assert!(!lang.theme_light_label().is_empty());
        assert!(!lang.theme_dark_label().is_empty());
    }
}

#[test]
fn parses_locale_tags_and_aliases() {
    assert_eq!(Language::from_locale("pl_PL.UTF-8"), Some(Language::Pl));
    assert_eq!(Language::from_locale("cz"), Some(Language::Cs));
    assert_eq!(Language::from_locale("no-NO"), Some(Language::Nb));
    assert_eq!(Language::from_locale("tl-PH"), Some(Language::Fil));
    assert_eq!(Language::from_locale("uk_UA"), Some(Language::Uk));
    assert_eq!(Language::from_locale("ka-GE"), Some(Language::Ka));
    assert_eq!(Language::from_locale("xx_ZZ"), None);
}

#[test]
fn parses_macos_apple_languages_plist_output() {
    let raw = "(\n    \"de-DE\",\n    \"en-US\"\n)";
    assert_eq!(parse_macos_apple_languages(raw), Some(Language::De));
    assert_eq!(
        detect_language_from_candidates(&["zz-ZZ", "fr-CA", "en-US"]),
        Some(Language::Fr)
    );
}

#[test]
fn dangling_unique_id_message_uses_localized_placeholders() {
    use nufolio_epub_editor::types::ValidationIssue;
    let issue = ValidationIssue::DanglingUniqueIdentifier {
        uid: "bookid".into(),
    };
    for lang in Language::ALL {
        let tr = lang.tr();
        assert!(
            !tr.validation_dangling_unique_id.contains("All Tags"),
            "{lang:?} still hardcodes All Tags"
        );
        assert!(
            !tr.validation_dangling_unique_id
                .contains("Add Property -> Id Attribute"),
            "{lang:?} still hardcodes Add Property -> Id Attribute"
        );
        for ph in ["{uid}", "{tab}", "{add_prop}", "{id_attr}", "{fix}"] {
            assert!(
                tr.validation_dangling_unique_id.contains(ph),
                "{lang:?} missing placeholder {ph}"
            );
        }
        let msg = issue.localize(tr);
        assert!(msg.contains("bookid"), "{lang:?} dropped uid");
        assert!(
            msg.contains(tr.tab_metadata_tags),
            "{lang:?} missing tab label"
        );
        assert!(
            msg.contains(tr.btn_add_property),
            "{lang:?} missing add_prop label"
        );
        assert!(
            msg.contains(tr.prop_item_names[4]),
            "{lang:?} missing id_attr label"
        );
        assert!(
            msg.contains(tr.validation_fix),
            "{lang:?} missing fix label"
        );
        assert!(!tr.validation_duplicate_meta_id.is_empty());
        assert!(!tr.validation_dangling_spine_idref.is_empty());
        assert!(!tr.validation_unsafe_href.is_empty());
        assert!(!tr.validation_missing_remote_resources.is_empty());
        assert!(!tr.err_invalid_xml_name.is_empty());
        assert!(!tr.err_invalid_xml_attr_name.is_empty());
    }
}

#[test]
fn imp08_validation_and_xml_error_keys_are_localized_with_placeholders() {
    let en = Language::En.tr();
    for lang in Language::ALL {
        let tr = lang.tr();
        assert!(
            tr.validation_duplicate_meta_id.contains("{id}"),
            "{lang:?} validation_duplicate_meta_id missing {{id}}"
        );
        assert!(
            tr.validation_dangling_spine_idref.contains("{idref}"),
            "{lang:?} validation_dangling_spine_idref missing {{idref}}"
        );
        assert!(
            tr.validation_unsafe_href.contains("{path}"),
            "{lang:?} validation_unsafe_href missing {{path}}"
        );
        assert!(
            tr.validation_missing_remote_resources.contains("{id}"),
            "{lang:?} validation_missing_remote_resources missing {{id}}"
        );
        if lang != Language::En {
            assert_ne!(
                tr.validation_duplicate_meta_id, en.validation_duplicate_meta_id,
                "{lang:?}"
            );
            assert_ne!(
                tr.validation_dangling_spine_idref, en.validation_dangling_spine_idref,
                "{lang:?}"
            );
            assert_ne!(
                tr.validation_unsafe_href, en.validation_unsafe_href,
                "{lang:?}"
            );
            assert_ne!(
                tr.validation_missing_remote_resources, en.validation_missing_remote_resources,
                "{lang:?}"
            );
            assert_ne!(tr.err_invalid_xml_name, en.err_invalid_xml_name, "{lang:?}");
            assert_ne!(
                tr.err_invalid_xml_attr_name, en.err_invalid_xml_attr_name,
                "{lang:?}"
            );
        }
    }
}

#[test]
fn macos_bundle_declares_all_ui_localizations() {
    // The .app Info.plist is generated by scripts/build-universal.sh. Without
    // CFBundleLocalizations macOS treats the bundle as English-only, so system
    // panels and the per-app language setting cannot match the 44 UI languages.
    let script_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("scripts")
        .join("build-universal.sh");
    let script = std::fs::read_to_string(&script_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", script_path.display()))
        .replace("\r\n", "\n");

    assert!(
        script.contains("<key>CFBundleDevelopmentRegion</key><string>en</string>"),
        "Info.plist heredoc must declare CFBundleDevelopmentRegion=en"
    );

    let key = "<key>CFBundleLocalizations</key>";
    let after_key = script
        .split_once(key)
        .unwrap_or_else(|| panic!("Info.plist heredoc must declare {key}"))
        .1;
    let array = after_key
        .split_once("<array>")
        .expect("CFBundleLocalizations must be followed by <array>")
        .1
        .split_once("</array>")
        .expect("CFBundleLocalizations array must be closed")
        .0;

    let declared: Vec<&str> = array
        .split("<string>")
        .skip(1)
        .map(|rest| {
            rest.split_once("</string>")
                .expect("unterminated <string> in CFBundleLocalizations")
                .0
                .trim()
        })
        .collect();
    let expected: Vec<&str> = Language::ALL.iter().map(|lang| lang.code()).collect();
    assert_eq!(
        declared, expected,
        "CFBundleLocalizations must list every Language::ALL code in order"
    );
}

#[test]
fn apply_and_orphan_badge_strings_present_in_all_44_languages() {
    for lang in Language::ALL {
        let tr = lang.tr();
        assert!(!tr.btn_apply.trim().is_empty(), "{lang:?} btn_apply");
        assert!(
            !tr.label_orphan_badge.trim().is_empty(),
            "{lang:?} orphan badge"
        );
    }
}

#[test]
fn no08_typed_errors_localize_in_all_languages() {
    use nufolio_epub_editor::epub::BookWarning;
    let err = EpubError::ExternalChange {
        path: "book.epub".into(),
    };
    for lang in Language::ALL {
        let text = err.localize(lang.tr());
        assert!(text.contains("book.epub"), "{}: {text}", lang.code());
        assert!(!text.contains("{path}"), "{}: {text}", lang.code());
        let tr = lang.tr();
        for template in [
            tr.btn_undo,
            tr.heading_validation,
            tr.validation_missing_field,
            tr.warn_xhtml_refs,
            tr.err_invalid_opf,
        ] {
            assert!(!template.is_empty(), "{}", lang.code());
        }
        assert!(tr.validation_missing_field.contains("{field}"));
        assert!(tr.warn_xhtml_refs.contains("{count}"));
    }
    assert_ne!(
        err.localize(Language::Pl.tr()),
        err.localize(Language::En.tr())
    );
    let warning = BookWarning::GuideReference {
        image: "cover.png".into(),
    };
    assert!(warning.localize(Language::Pl.tr()).contains("cover.png"));
}

#[test]
fn no2_11_fill_is_single_pass() {
    use nufolio_epub_editor::i18n::fill;
    assert_eq!(fill("{a} {b}", &[("a", "{b}"), ("b", "X")]), "{b} X");
    assert_eq!(fill("{unknown}", &[("a", "1")]), "{unknown}");
    assert_eq!(fill("plain", &[("a", "1")]), "plain");
    assert_eq!(fill("{a", &[("a", "1")]), "{a");
    assert_eq!(fill("{{a}}", &[("a", "1")]), "{{a}}");
}

#[test]
fn no2_11_i18n_exhaustive_fields_and_placeholders() {
    use nufolio_epub_editor::i18n::fill;
    use std::collections::BTreeSet;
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
    // Prefs-failed and image-filter strings localized everywhere.
    for lang in Language::ALL {
        let tr = lang.tr();
        assert!(!tr.log_prefs_failed.is_empty(), "{lang:?}");
        assert!(!tr.label_images_filter.is_empty(), "{lang:?}");
        assert!(fill(tr.log_prefs_failed, &[("detail", "x")]).contains('x'));
    }
}

#[test]
fn no2_17_error_kind_detail_and_localization_all_variants() {
    use nufolio_epub_editor::error::EpubErrorKind;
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

#[test]
fn r3_13_language_helper_labels_non_empty_in_all_44_languages() {
    for lang in Language::ALL {
        let copy = lang.copy_label();
        let copied = lang.copied_label();
        let reset = lang.defaults_reset_label();
        assert!(!copy.trim().is_empty(), "{lang:?} copy_label empty");
        assert!(!copied.trim().is_empty(), "{lang:?} copied_label empty");
        assert!(
            !reset.trim().is_empty(),
            "{lang:?} defaults_reset_label empty"
        );
        assert!(!copy.contains('{'), "{lang:?} copy_label placeholder");
        assert!(!copied.contains('{'), "{lang:?} copied_label placeholder");
        assert!(
            !reset.contains('{'),
            "{lang:?} defaults_reset_label placeholder"
        );
    }
}
