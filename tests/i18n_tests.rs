use nufolio_epub_editor::{
    error::EpubError,
    i18n::{detect_language_from_candidates, parse_macos_apple_languages, Language},
};

#[cfg_attr(windows, ignore)]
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

#[cfg_attr(windows, ignore)]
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

#[cfg_attr(windows, ignore)]
#[test]
fn parses_macos_apple_languages_plist_output() {
    let raw = "(\n    \"de-DE\",\n    \"en-US\"\n)";
    assert_eq!(parse_macos_apple_languages(raw), Some(Language::De));
    assert_eq!(
        detect_language_from_candidates(&["zz-ZZ", "fr-CA", "en-US"]),
        Some(Language::Fr)
    );
}

#[cfg_attr(windows, ignore)]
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

#[cfg_attr(windows, ignore)]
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

#[cfg_attr(windows, ignore)]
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
