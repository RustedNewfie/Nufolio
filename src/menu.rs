#[cfg(target_os = "macos")]
use eframe::egui;
#[cfg(target_os = "macos")]
use std::sync::{
    mpsc::{self, Receiver},
    Arc,
};

#[cfg(target_os = "macos")]
pub enum MenuAction {
    About,
    Settings,
    Open,
    Save,
    SaveAs,
    Undo,
}

#[cfg(target_os = "macos")]
pub struct NativeMenu {
    _menu: muda::Menu,
    file_submenu: muda::Submenu,
    edit_submenu: Option<muda::Submenu>,
    about_item: muda::MenuItem,
    settings_item: muda::MenuItem,
    hide_item: muda::PredefinedMenuItem,
    quit_item: muda::PredefinedMenuItem,
    open_item: muda::MenuItem,
    save_item: muda::MenuItem,
    save_as_item: muda::MenuItem,
    undo_item: muda::MenuItem,
    about_id: muda::MenuId,
    settings_id: muda::MenuId,
    open_id: muda::MenuId,
    save_id: muda::MenuId,
    save_as_id: muda::MenuId,
    undo_id: muda::MenuId,
    rx: Receiver<muda::MenuEvent>,
}

#[cfg(target_os = "macos")]
impl NativeMenu {
    pub fn poll_actions(&self) -> Vec<MenuAction> {
        let mut actions = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            if event.id == self.about_id {
                actions.push(MenuAction::About);
            } else if event.id == self.settings_id {
                actions.push(MenuAction::Settings);
            } else if event.id == self.open_id {
                actions.push(MenuAction::Open);
            } else if event.id == self.save_id {
                actions.push(MenuAction::Save);
            } else if event.id == self.save_as_id {
                actions.push(MenuAction::SaveAs);
            } else if event.id == self.undo_id {
                actions.push(MenuAction::Undo);
            }
        }
        actions
    }

    /// Updates menu titles in place on language change without re-running
    /// `init_for_nsapp()` or replacing the global `MenuEvent` handler (RV-20).
    pub fn update_labels(&self, tr: &crate::i18n::Translations) {
        self.about_item.set_text(tr.about_title);
        self.settings_item.set_text(tr.menu_settings);
        self.hide_item.set_text(tr.menu_hide);
        self.quit_item.set_text(tr.menu_quit);
        self.file_submenu.set_text(tr.menu_file);
        self.open_item.set_text(format!("{}…", tr.btn_open_epub));
        self.save_item.set_text(tr.btn_save);
        self.save_as_item.set_text(format!("{}…", tr.btn_save_as));
        self.undo_item.set_text(tr.btn_undo);
        if let Some(edit) = &self.edit_submenu {
            edit.set_text(tr.menu_edit);
        }
    }

    pub fn set_undo_enabled(&self, enabled: bool) {
        self.undo_item.set_enabled(enabled);
    }
}

#[cfg(target_os = "macos")]
fn parse_accel(spec: &str) -> Option<muda::accelerator::Accelerator> {
    match spec.parse() {
        Ok(accel) => Some(accel),
        Err(err) => {
            eprintln!("nufolio: failed to parse menu accelerator '{spec}': {err}");
            None
        }
    }
}

#[cfg(target_os = "macos")]
pub fn setup_macos_menu(ctx: &egui::Context, tr: &crate::i18n::Translations) -> Option<NativeMenu> {
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    let menu = Menu::new();
    let app_submenu = Submenu::new(crate::types::APP_SHORT_NAME, true);
    let about_item = MenuItem::new(tr.about_title, true, None);
    let about_id = about_item.id().clone();
    let settings_item = MenuItem::new(tr.menu_settings, true, None);
    let settings_id = settings_item.id().clone();

    let hide_item = PredefinedMenuItem::hide(Some(tr.menu_hide));
    let quit_item = PredefinedMenuItem::quit(Some(tr.menu_quit));
    let app_items: [&dyn muda::IsMenuItem; 11] = [
        &about_item,
        &PredefinedMenuItem::separator(),
        &settings_item,
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::services(None),
        &PredefinedMenuItem::separator(),
        &hide_item,
        &PredefinedMenuItem::hide_others(None),
        &PredefinedMenuItem::show_all(None),
        &PredefinedMenuItem::separator(),
        &quit_item,
    ];
    for item in app_items {
        if let Err(err) = app_submenu.append(item) {
            eprintln!("nufolio: failed to append app menu item: {err}");
        }
    }

    let file_submenu = Submenu::new(tr.menu_file, true);
    let open_label = format!("{}…", tr.btn_open_epub);
    let save_as_label = format!("{}…", tr.btn_save_as);
    let open_item = MenuItem::new(&open_label, true, parse_accel("meta+KeyO"));
    let open_id = open_item.id().clone();
    let save_item = MenuItem::new(tr.btn_save, true, parse_accel("meta+KeyS"));
    let save_id = save_item.id().clone();
    let save_as_item = MenuItem::new(&save_as_label, true, parse_accel("meta+shift+KeyS"));
    let save_as_id = save_as_item.id().clone();
    for item in [
        &open_item as &dyn muda::IsMenuItem,
        &PredefinedMenuItem::separator(),
        &save_item,
        &save_as_item,
    ] {
        if let Err(err) = file_submenu.append(item) {
            eprintln!("nufolio: failed to append file menu item: {err}");
        }
    }

    let undo_item = MenuItem::new(tr.btn_undo, false, parse_accel("meta+KeyZ"));
    let undo_id = undo_item.id().clone();
    let edit_submenu = Submenu::with_items(
        tr.menu_edit,
        true,
        // No predefined cut/copy/paste/select-all items: their AppKit
        // selectors (cut:/copy:/paste:) are swallowed by the responder
        // chain because the egui/winit view does not implement them, which
        // broke Cmd+X/C/V/A in every text field. Without menu accelerators
        // the shortcuts reach egui, whose clipboard handling works.
        &[&undo_item],
    )
    .map_err(|err| {
        eprintln!("nufolio: failed to build edit submenu: {err}");
        err
    })
    .ok();

    if let Err(err) = menu.append(&app_submenu) {
        eprintln!("nufolio: failed to append app submenu: {err}");
    }
    if let Err(err) = menu.append(&file_submenu) {
        eprintln!("nufolio: failed to append file submenu: {err}");
    }
    if let Some(edit) = &edit_submenu {
        if let Err(err) = menu.append(edit) {
            eprintln!("nufolio: failed to append edit submenu: {err}");
        }
    }
    menu.init_for_nsapp();

    let (tx, rx) = mpsc::channel();
    let repaint_ctx = Arc::new(ctx.clone());
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = tx.send(event);
        repaint_ctx.request_repaint();
    })));

    Some(NativeMenu {
        _menu: menu,
        file_submenu,
        edit_submenu,
        about_item,
        settings_item,
        hide_item,
        quit_item,
        open_item,
        save_item,
        save_as_item,
        undo_item,
        about_id,
        settings_id,
        open_id,
        save_id,
        save_as_id,
        undo_id,
        rx,
    })
}
