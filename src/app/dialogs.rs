use super::{
    console::{log_line_color, LogKind},
    flags::paint_flag_icon_static,
    theme::{draw_icon, eink_card_frame, eink_visuals, primary_icon_button},
    App,
};
use crate::{
    error::EpubError,
    i18n,
    types::{
        is_valid_xml_ncname, is_valid_xml_qname, meta_entry_for_item, property_attr_for_item,
        save_prefs, AppTheme, Prefs, APP_NAME, AUTHOR_EMAIL, AUTHOR_WEBSITE, META_PICKER_CUSTOM,
        PROP_PICKER_CUSTOM,
    },
};
use eframe::egui;

pub const ABOUT_HEART_COLOR: egui::Color32 = egui::Color32::from_rgb(220, 38, 38);

pub fn made_with_layout_job(
    label: &str,
    font_id: egui::FontId,
    text_color: egui::Color32,
) -> egui::text::LayoutJob {
    made_with_layout_job_themed(label, font_id, text_color, false)
}

pub fn made_with_layout_job_themed(
    label: &str,
    font_id: egui::FontId,
    text_color: egui::Color32,
    is_dark: bool,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let normal_fmt = egui::TextFormat {
        font_id: font_id.clone(),
        color: text_color,
        ..Default::default()
    };
    let heart_color = if is_dark {
        log_line_color(LogKind::Error, true)
    } else {
        ABOUT_HEART_COLOR
    };
    let heart_fmt = egui::TextFormat {
        font_id,
        color: heart_color,
        ..Default::default()
    };
    let (token, found_idx) = if let Some(idx) = label.find("\u{2764}\u{FE0F}") {
        ("\u{2764}\u{FE0F}", Some(idx))
    } else if let Some(idx) = label.find('\u{2764}') {
        ("\u{2764}", Some(idx))
    } else if let Some(idx) = label.find('♥') {
        ("♥", Some(idx))
    } else {
        ("", None)
    };
    if let Some(idx) = found_idx {
        let before = &label[..idx];
        let after = &label[idx + token.len()..];
        if !before.is_empty() {
            job.append(before, 0.0_f32, normal_fmt.clone());
        }
        job.append(token, 0.0_f32, heart_fmt);
        if !after.is_empty() {
            job.append(after, 0.0_f32, normal_fmt);
        }
    } else {
        job.append(label, 0.0_f32, normal_fmt);
    }
    job
}

impl App {
    /// Exact Nuflow-style About dialog.
    pub(super) fn render_about_window(&mut self, ctx: &egui::Context, handle_escape: bool) {
        if !self.show_about {
            return;
        }
        let tr = self.lang.tr();
        let mut open = self.show_about;
        let mut close_clicked = false;
        egui::Window::new(tr.about_title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                // 520pt so the heading ("Nufolio - EPUB Metadata & Cover
                // Editor", ~333pt at the 18pt Heading style, plus the 40pt
                // icon) fits on one line and the longest localized title
                // bar text (Italian, ~470pt) is not truncated.
                ui.set_min_width(520.0);
                ui.set_max_width(520.0);
                ui.horizontal(|ui| {
                    if let Some(handle) = self.app_icon_texture.as_ref() {
                        let sized =
                            egui::load::SizedTexture::new(handle.id(), egui::vec2(40.0, 40.0));
                        ui.add(
                            egui::Image::from_texture(sized)
                                .fit_to_exact_size(egui::vec2(40.0, 40.0))
                                .alt_text(APP_NAME),
                        );
                    } else {
                        draw_icon(ui, self.icons.as_ref().map(|i| &i.book), 26.0);
                    }
                    ui.vertical(|ui| {
                        ui.heading(APP_NAME);
                        ui.small(format!(
                            "{} {} (MIT License)",
                            tr.label_version,
                            env!("CARGO_PKG_VERSION")
                        ));
                    });
                });
                ui.add_space(4.0);
                ui.label(tr.about_desc);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr.label_website);
                    ui.hyperlink_to("RustedNewfie.github.io", AUTHOR_WEBSITE);
                });
                ui.horizontal(|ui| {
                    ui.label(tr.label_email);
                    ui.hyperlink_to(AUTHOR_EMAIL, format!("mailto:{AUTHOR_EMAIL}"));
                });
                ui.horizontal(|ui| {
                    ui.label(tr.label_icons_credit);
                    ui.hyperlink_to("Lucide Icons (ISC)", "https://lucide.dev");
                });
                ui.horizontal(|ui| {
                    ui.label(tr.about_spec_reference);
                    ui.hyperlink_to("Sigil-Ebook/Sigil", "https://github.com/Sigil-Ebook/Sigil");
                });
                ui.horizontal(|ui| {
                    ui.label(tr.label_companion_apps);
                    ui.hyperlink_to("Nuflow", "https://github.com/RustedNewfie/Nuflow");
                    ui.label("·");
                    ui.hyperlink_to("Nuframe", "https://github.com/RustedNewfie/Nuframe");
                });
                ui.add_space(8.0);
                // GitHub star request (modeled on Vorssaint's About), styled
                // as an E-Ink card to match the rest of the window.
                eink_card_frame(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(tr.about_star_text);
                    ui.add_space(6.0);
                    let star_label = format!("\u{2605} {}", tr.btn_star_github);
                    if ui
                        .add(primary_icon_button(None, &star_label, ui, true))
                        .clicked()
                    {
                        ctx.open_url(egui::OpenUrl::new_tab(
                            "https://github.com/RustedNewfie/Nufolio",
                        ));
                    }
                });
                ui.add_space(6.0);
                let body_font = ui
                    .style()
                    .text_styles
                    .get(&egui::TextStyle::Body)
                    .cloned()
                    .unwrap_or_else(|| egui::FontId::new(13.0, egui::FontFamily::Proportional));
                ui.label(made_with_layout_job_themed(
                    tr.label_made_with,
                    body_font,
                    ui.visuals().text_color(),
                    self.prefs.theme.is_dark(),
                ));
                ui.add_space(8.0);
                if ui.button(tr.btn_close).clicked() {
                    close_clicked = true;
                }
            });
        let esc = handle_escape
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        self.show_about = open && !close_clicked && !esc;
    }

    /// Nuflow-style Settings dialog with 44-language picker, flags, 2 E-Ink themes, and Sigil options.
    pub(super) fn render_settings_window(&mut self, ctx: &egui::Context, handle_escape: bool) {
        if !self.show_settings {
            self.settings_snapshot = None;
            return;
        }
        // NO-16: snapshot on open; Close reverts unless Apply/Save/Reset
        // committed the live changes (Apply keeps them for this session only,
        // Save as default also persists them).
        if self.settings_snapshot.is_none() {
            self.settings_snapshot = Some((self.prefs.clone(), self.lang));
        }
        let mut committed = false;
        let tr = self.lang.tr();
        let mut open = self.show_settings;
        let mut close_clicked = false;
        let mut refresh_menu = false;
        egui::Window::new(tr.settings_title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                // 640pt so the longest save-behavior checkbox lines
                // (e.g. Polish) fit on one line without wrapping.
                ui.set_min_width(640.0);
                ui.set_max_width(640.0);
                ui.horizontal(|ui| {
                    draw_icon(ui, self.icons.as_ref().map(|i| &i.translate), 17.0);
                    ui.heading(tr.settings_lang_heading);
                });
                ui.label(tr.settings_lang_desc);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(tr.label_app_language)
                        .on_hover_text(tr.tooltip_app_language);
                    paint_flag_icon_static(ui, self.lang).on_hover_text(self.lang.native_name());
                    egui::ComboBox::from_id_salt("app_language_combo")
                        .width(210.0)
                        .height(260.0)
                        .selected_text(self.lang.native_name())
                        .show_ui(ui, |ui| {
                            // Rows must fill the popup width; otherwise the
                            // scroll area sizes to the widest label and its
                            // scrollbar floats inside the wider popup.
                            let row_width = ui.available_width();
                            for candidate in i18n::Language::ALL {
                                let selected = self.lang == candidate;
                                let clicked = ui
                                    .horizontal(|ui| {
                                        ui.set_min_width(row_width);
                                        paint_flag_icon_static(ui, candidate);
                                        let label_width =
                                            (row_width - 18.0 - ui.spacing().item_spacing.x)
                                                .max(0.0);
                                        ui.add_sized(
                                            [label_width, ui.spacing().interact_size.y],
                                            egui::Button::selectable(
                                                selected,
                                                candidate.native_name(),
                                            ),
                                        )
                                        .clicked()
                                    })
                                    .inner;
                                if clicked && self.lang != candidate {
                                    self.lang = candidate;
                                    self.prefs.language = Some(candidate);
                                    refresh_menu = true;
                                }
                            }
                        })
                        .response
                        .on_hover_text(tr.tooltip_app_language);
                });
                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    draw_icon(ui, self.icons.as_ref().map(|i| &i.layout), 17.0);
                    ui.heading(self.lang.appearance_heading());
                });
                ui.label(self.lang.appearance_desc());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for candidate in AppTheme::ALL {
                        let selected = self.prefs.theme == candidate;
                        let label = match candidate {
                            AppTheme::Light => self.lang.theme_light_label(),
                            AppTheme::Dark => self.lang.theme_dark_label(),
                        };
                        if ui.selectable_label(selected, label).clicked()
                            && self.prefs.theme != candidate
                        {
                            self.prefs.theme = candidate;
                            ctx.set_visuals(eink_visuals(candidate));
                        }
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    draw_icon(ui, self.icons.as_ref().map(|i| &i.sliders), 17.0);
                    ui.heading(tr.heading_save_behavior);
                });
                ui.checkbox(
                    &mut self.prefs.auto_update_modified,
                    tr.settings_auto_modified,
                );
                ui.checkbox(
                    &mut self.prefs.write_epub2_cover_meta,
                    tr.settings_cover_fallback,
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr.btn_apply).clicked() {
                        self.prefs.language = Some(self.lang);
                        committed = true;
                        refresh_menu = true;
                    }
                    if ui
                        .add(primary_icon_button(None, tr.btn_save_default, ui, true))
                        .clicked()
                    {
                        self.prefs.language = Some(self.lang);
                        match save_prefs(&self.prefs) {
                            Ok(()) => {
                                committed = true;
                                self.push_log(
                                    super::console::LogKind::Success,
                                    tr.msg_saved_defaults,
                                );
                            }
                            Err(err) => {
                                let localized = EpubError::io(err.to_string()).localize(tr);
                                self.push_log(
                                    super::console::LogKind::Error,
                                    i18n::fill(tr.log_settings_save_failed, &[("err", &localized)]),
                                );
                            }
                        }
                        refresh_menu = true;
                    }
                    if ui.button(tr.btn_reset_defaults).clicked() {
                        self.prefs = Prefs::default();
                        self.lang = i18n::detect_system_language();
                        ctx.set_visuals(eink_visuals(self.prefs.theme));
                        let reset_tr = self.lang.tr();
                        match save_prefs(&self.prefs) {
                            Ok(()) => {
                                committed = true;
                                self.push_log(
                                    super::console::LogKind::Success,
                                    self.lang.defaults_reset_label(),
                                );
                            }
                            Err(err) => {
                                let localized = EpubError::io(err.to_string()).localize(reset_tr);
                                self.push_log(
                                    super::console::LogKind::Warning,
                                    i18n::fill(
                                        reset_tr.log_settings_reset_failed,
                                        &[("err", &localized)],
                                    ),
                                );
                            }
                        }
                        refresh_menu = true;
                    }
                    if ui.button(tr.btn_close).clicked() {
                        close_clicked = true;
                    }
                });
            });
        let esc = handle_escape
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let closing = !open || close_clicked || esc;
        if closing && !committed {
            if let Some((prefs, lang)) = self.settings_snapshot.take() {
                let changed = prefs != self.prefs || lang != self.lang;
                self.prefs = prefs;
                self.lang = lang;
                if changed {
                    ctx.set_visuals(eink_visuals(self.prefs.theme));
                    refresh_menu = true;
                }
            }
        }
        if committed {
            self.settings_snapshot = Some((self.prefs.clone(), self.lang));
        }
        if refresh_menu {
            self.refresh_native_menu(ctx);
        }
        self.show_settings = !closing;
        if !self.show_settings {
            self.settings_snapshot = None;
        }
    }

    /// Sigil-style "Add Metadata" picker: scrollable element list with a
    /// description of the highlighted item, Cancel/OK, double-click = OK.
    /// Click toggles items for multi-select; OK adds every checked element
    /// (or the highlighted one when nothing is checked) in one undo step.
    pub(super) fn render_add_metadata_window(&mut self, ctx: &egui::Context, handle_escape: bool) {
        if !self.show_add_metadata {
            return;
        }
        let tr = self.lang.tr();
        let is_dark = self.prefs.theme.is_dark();
        let mut open = true;
        let mut confirmed = false;
        let mut double_clicked_idx: Option<usize> = None;
        let mut cancelled = false;
        let any_checked = self.add_meta_checked.iter().any(|&c| c);
        let custom_active = self.add_meta_checked[META_PICKER_CUSTOM]
            || (!any_checked && self.add_meta_selected == META_PICKER_CUSTOM);
        let custom_raw = self.add_meta_custom.trim().to_owned();
        let custom_trimmed = custom_raw.trim_start_matches("dc:").to_owned();
        let mut custom_invalid = custom_active
            && !custom_raw.is_empty()
            && (custom_trimmed.is_empty() || !is_valid_xml_ncname(&custom_trimmed));
        let mut custom_has_focus = false;
        let mut any_checkbox_has_focus = false;
        let mut cancel_has_focus = false;
        let mut ok_has_focus = false;
        let scroll_to_sel = std::mem::take(&mut self.scroll_meta_to_selected);
        egui::Window::new(tr.add_metadata_title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_min_width(420.0);
                let outcome = render_picker_list(
                    ui,
                    "add_metadata_list",
                    &tr.meta_item_names,
                    &mut self.add_meta_checked,
                    &mut self.add_meta_selected,
                    scroll_to_sel,
                );
                double_clicked_idx = outcome.double_clicked;
                any_checkbox_has_focus = outcome.any_checkbox_has_focus;
                ui.add_space(6.0);
                ui.label(
                    tr.meta_item_descs
                        .get(self.add_meta_selected)
                        .copied()
                        .unwrap_or(""),
                );
                if custom_active {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let label_resp = ui.label(tr.label_custom_name);
                        let custom_resp = ui
                            .add(
                                egui::TextEdit::singleline(&mut self.add_meta_custom)
                                    .hint_text("custom"),
                            )
                            .labelled_by(label_resp.id);
                        custom_has_focus = custom_resp.has_focus();
                    });
                    if custom_invalid {
                        ui.colored_label(
                            log_line_color(LogKind::Error, is_dark),
                            tr.err_invalid_xml_name,
                        );
                    }
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let cancel_resp = ui.button(tr.btn_cancel);
                    cancel_has_focus = cancel_resp.has_focus();
                    if cancel_resp.clicked() {
                        cancelled = true;
                    }
                    let ok_enabled = !custom_invalid;
                    let ok_resp = ui.add_enabled(
                        ok_enabled,
                        primary_icon_button(None, tr.btn_ok, ui, ok_enabled),
                    );
                    ok_has_focus = ok_resp.has_focus();
                    if ok_resp.clicked() {
                        confirmed = true;
                    }
                });
            });
        // Re-validate against the text/selection as edited this frame, not
        // the pre-render snapshot, before Enter/OK/double-click can commit.
        let any_checked = self.add_meta_checked.iter().any(|&c| c);
        let custom_active = self.add_meta_checked[META_PICKER_CUSTOM]
            || (!any_checked && self.add_meta_selected == META_PICKER_CUSTOM);
        let custom_raw = self.add_meta_custom.trim().to_owned();
        let custom_trimmed = custom_raw.trim_start_matches("dc:").to_owned();
        custom_invalid = custom_active
            && !custom_raw.is_empty()
            && (custom_trimmed.is_empty() || !is_valid_xml_ncname(&custom_trimmed));
        let esc = handle_escape
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if handle_escape && !custom_has_focus {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
                let next = (self.add_meta_selected + 1).min(crate::types::META_PICKER_ITEMS - 1);
                if next != self.add_meta_selected {
                    self.add_meta_selected = next;
                    self.scroll_meta_to_selected = true;
                }
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
                let prev = self.add_meta_selected.saturating_sub(1);
                if prev != self.add_meta_selected {
                    self.add_meta_selected = prev;
                    self.scroll_meta_to_selected = true;
                }
            }
        }
        if handle_escape
            && !custom_invalid
            && !cancelled
            && !confirmed
            && !cancel_has_focus
            && !ok_has_focus
            && !any_checkbox_has_focus
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
        {
            confirmed = true;
        }
        if let Some(idx) = double_clicked_idx {
            let idx_custom_invalid = idx == META_PICKER_CUSTOM
                && !custom_raw.is_empty()
                && (custom_trimmed.is_empty() || !is_valid_xml_ncname(&custom_trimmed));
            if !idx_custom_invalid {
                let custom = self.add_meta_custom.clone();
                if let Some(book) = self.book.as_mut() {
                    let mut new_uid = None;
                    book.edit_opf(|opf| {
                        let uid = opf.alloc_uid();
                        new_uid = Some(uid);
                        opf.metadata.push(meta_entry_for_item(uid, idx, &custom));
                    });
                    self.selected_entry_uid = new_uid;
                }
                self.reset_add_metadata_dialog();
            }
        } else if confirmed && !custom_invalid {
            let mut items: Vec<usize> = self
                .add_meta_checked
                .iter()
                .enumerate()
                .filter(|(_, checked)| **checked)
                .map(|(idx, _)| idx)
                .collect();
            if items.is_empty() {
                items.push(self.add_meta_selected);
            }
            let custom = self.add_meta_custom.clone();
            if let Some(book) = self.book.as_mut() {
                let mut new_uid = None;
                book.edit_opf(|opf| {
                    for idx in items {
                        let uid = opf.alloc_uid();
                        new_uid = Some(uid);
                        opf.metadata.push(meta_entry_for_item(uid, idx, &custom));
                    }
                });
                self.selected_entry_uid = new_uid;
            }
            self.reset_add_metadata_dialog();
        } else if cancelled || esc || !open {
            self.reset_add_metadata_dialog();
        }
    }

    fn reset_add_metadata_dialog(&mut self) {
        self.show_add_metadata = false;
        self.add_meta_selected = 0;
        self.add_meta_checked = [false; crate::types::META_PICKER_ITEMS];
        self.add_meta_custom.clear();
        self.scroll_meta_to_selected = false;
    }

    fn reset_add_property_dialog(&mut self) {
        self.show_add_property = false;
        self.add_prop_selected = 0;
        self.add_prop_checked = [false; crate::types::PROP_PICKER_ITEMS];
        self.add_prop_custom.clear();
        self.scroll_prop_to_selected = false;
    }

    /// Sigil-style "Add Property" picker for the selected Metadata tags entry.
    pub(super) fn render_add_property_window(&mut self, ctx: &egui::Context, handle_escape: bool) {
        if !self.show_add_property {
            return;
        }
        let tr = self.lang.tr();
        let is_dark = self.prefs.theme.is_dark();
        let mut open = true;
        let mut confirmed = false;
        let mut double_clicked_idx: Option<usize> = None;
        let mut cancelled = false;
        let any_checked = self.add_prop_checked.iter().any(|&c| c);
        let custom_active = self.add_prop_checked[PROP_PICKER_CUSTOM]
            || (!any_checked && self.add_prop_selected == PROP_PICKER_CUSTOM);
        let custom_trimmed = self.add_prop_custom.trim().to_owned();
        let mut custom_invalid =
            custom_active && !custom_trimmed.is_empty() && !is_valid_xml_qname(&custom_trimmed);
        let mut custom_has_focus = false;
        let mut any_checkbox_has_focus = false;
        let mut cancel_has_focus = false;
        let mut ok_has_focus = false;
        let scroll_to_sel = std::mem::take(&mut self.scroll_prop_to_selected);
        egui::Window::new(tr.add_property_title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_min_width(420.0);
                let outcome = render_picker_list(
                    ui,
                    "add_property_list",
                    &tr.prop_item_names,
                    &mut self.add_prop_checked,
                    &mut self.add_prop_selected,
                    scroll_to_sel,
                );
                double_clicked_idx = outcome.double_clicked;
                any_checkbox_has_focus = outcome.any_checkbox_has_focus;
                ui.add_space(6.0);
                ui.label(
                    tr.prop_item_descs
                        .get(self.add_prop_selected)
                        .copied()
                        .unwrap_or(""),
                );
                if custom_active {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let label_resp = ui.label(tr.label_custom_name);
                        let custom_resp = ui
                            .add(
                                egui::TextEdit::singleline(&mut self.add_prop_custom)
                                    .hint_text("custom"),
                            )
                            .labelled_by(label_resp.id);
                        custom_has_focus = custom_resp.has_focus();
                    });
                    if custom_invalid {
                        ui.colored_label(
                            log_line_color(LogKind::Error, is_dark),
                            tr.err_invalid_xml_attr_name,
                        );
                    }
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let cancel_resp = ui.button(tr.btn_cancel);
                    cancel_has_focus = cancel_resp.has_focus();
                    if cancel_resp.clicked() {
                        cancelled = true;
                    }
                    let ok_enabled = !custom_invalid;
                    let ok_resp = ui.add_enabled(
                        ok_enabled,
                        primary_icon_button(None, tr.btn_ok, ui, ok_enabled),
                    );
                    ok_has_focus = ok_resp.has_focus();
                    if ok_resp.clicked() {
                        confirmed = true;
                    }
                });
            });
        // Re-validate against the text/selection as edited this frame, not
        // the pre-render snapshot, before Enter/OK/double-click can commit.
        let any_checked = self.add_prop_checked.iter().any(|&c| c);
        let custom_active = self.add_prop_checked[PROP_PICKER_CUSTOM]
            || (!any_checked && self.add_prop_selected == PROP_PICKER_CUSTOM);
        let custom_trimmed = self.add_prop_custom.trim().to_owned();
        custom_invalid =
            custom_active && !custom_trimmed.is_empty() && !is_valid_xml_qname(&custom_trimmed);
        let esc = handle_escape
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if handle_escape && !custom_has_focus {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
                let next = (self.add_prop_selected + 1).min(crate::types::PROP_PICKER_ITEMS - 1);
                if next != self.add_prop_selected {
                    self.add_prop_selected = next;
                    self.scroll_prop_to_selected = true;
                }
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
                let prev = self.add_prop_selected.saturating_sub(1);
                if prev != self.add_prop_selected {
                    self.add_prop_selected = prev;
                    self.scroll_prop_to_selected = true;
                }
            }
        }
        if handle_escape
            && !custom_invalid
            && !cancelled
            && !confirmed
            && !cancel_has_focus
            && !ok_has_focus
            && !any_checkbox_has_focus
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
        {
            confirmed = true;
        }
        if let Some(idx) = double_clicked_idx {
            if !(idx == PROP_PICKER_CUSTOM
                && !custom_trimmed.is_empty()
                && !is_valid_xml_qname(&custom_trimmed))
            {
                let attr = property_attr_for_item(idx, &self.add_prop_custom);
                if let (Some(book), Some(uid)) = (self.book.as_mut(), self.selected_entry_uid) {
                    book.edit_opf(|opf| {
                        if let Some(entry) = opf.metadata.iter_mut().find(|e| e.uid == uid) {
                            entry.attrs.entry(attr).or_default();
                        }
                    });
                }
                self.reset_add_property_dialog();
            }
        } else if confirmed && !custom_invalid {
            let mut items: Vec<usize> = self
                .add_prop_checked
                .iter()
                .enumerate()
                .filter(|(_, checked)| **checked)
                .map(|(idx, _)| idx)
                .collect();
            if items.is_empty() {
                items.push(self.add_prop_selected);
            }
            let attrs: Vec<String> = items
                .iter()
                .map(|idx| property_attr_for_item(*idx, &self.add_prop_custom))
                .collect();
            if let (Some(book), Some(uid)) = (self.book.as_mut(), self.selected_entry_uid) {
                book.edit_opf(|opf| {
                    if let Some(entry) = opf.metadata.iter_mut().find(|e| e.uid == uid) {
                        for attr in attrs {
                            entry.attrs.entry(attr).or_default();
                        }
                    }
                });
            }
            self.reset_add_property_dialog();
        } else if cancelled || esc || !open {
            self.reset_add_property_dialog();
        }
    }
}

struct PickerListOutcome {
    double_clicked: Option<usize>,
    any_checkbox_has_focus: bool,
}

fn render_picker_list(
    ui: &mut egui::Ui,
    scroll_id: &str,
    names: &[&'static str],
    checked: &mut [bool],
    selected: &mut usize,
    scroll_to_selected: bool,
) -> PickerListOutcome {
    let mut double_clicked = None;
    let mut any_checkbox_has_focus = false;
    egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .max_height(320.0)
        .show(ui, |ui| {
            let row_width = ui.available_width();
            let row_h = ui.spacing().interact_size.y;
            for (idx, name) in names.iter().enumerate() {
                ui.horizontal(|ui| {
                    let cb = ui.checkbox(&mut checked[idx], "");
                    let cb_label = (*name).to_string();
                    cb.widget_info(move || {
                        egui::WidgetInfo::labeled(
                            egui::accesskit::Role::CheckBox,
                            true,
                            cb_label.clone(),
                        )
                    });
                    any_checkbox_has_focus |= cb.has_focus();
                    if cb.changed() {
                        *selected = idx;
                    }
                    let resp = ui.add_sized(
                        [(row_width - 30.0).max(120.0), row_h],
                        egui::Button::selectable(*selected == idx, *name),
                    );
                    if scroll_to_selected && *selected == idx {
                        resp.scroll_to_me(Some(egui::Align::Center));
                    }
                    if resp.clicked() {
                        *selected = idx;
                    }
                    if resp.double_clicked() {
                        *selected = idx;
                        double_clicked = Some(idx);
                    }
                });
            }
        });
    PickerListOutcome {
        double_clicked,
        any_checkbox_has_focus,
    }
}
