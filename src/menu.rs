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
}

#[cfg(target_os = "macos")]
pub struct NativeMenu {
    _menu: muda::Menu,
    about_id: muda::MenuId,
    settings_id: muda::MenuId,
    open_id: muda::MenuId,
    save_id: muda::MenuId,
    save_as_id: muda::MenuId,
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
            }
        }
        actions
    }
}

#[cfg(target_os = "macos")]
pub fn setup_macos_menu(ctx: &egui::Context, tr: &crate::i18n::Translations) -> Option<NativeMenu> {
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    let menu = Menu::new();
    let app_submenu = Submenu::new(crate::types::APP_NAME, true);
    let about_item = MenuItem::new(tr.about_title, true, None);
    let about_id = about_item.id().clone();
    let settings_item = MenuItem::new(tr.menu_settings, true, None);
    let settings_id = settings_item.id().clone();

    let _ = app_submenu.append(&about_item);
    let _ = app_submenu.append(&PredefinedMenuItem::separator());
    let _ = app_submenu.append(&settings_item);
    let _ = app_submenu.append(&PredefinedMenuItem::separator());
    let _ = app_submenu.append(&PredefinedMenuItem::services(None));
    let _ = app_submenu.append(&PredefinedMenuItem::separator());
    let _ = app_submenu.append(&PredefinedMenuItem::hide(Some(tr.menu_hide)));
    let _ = app_submenu.append(&PredefinedMenuItem::hide_others(None));
    let _ = app_submenu.append(&PredefinedMenuItem::show_all(None));
    let _ = app_submenu.append(&PredefinedMenuItem::separator());
    let _ = app_submenu.append(&PredefinedMenuItem::quit(Some(tr.menu_quit)));

    let file_submenu = Submenu::new(tr.menu_file, true);
    let open_label = format!("{}…", tr.btn_open_epub);
    let save_as_label = format!("{}…", tr.btn_save_as);
    let open_item = MenuItem::new(&open_label, true, "meta+KeyO".parse().ok());
    let open_id = open_item.id().clone();
    let save_item = MenuItem::new(tr.btn_save, true, "meta+KeyS".parse().ok());
    let save_id = save_item.id().clone();
    let save_as_item = MenuItem::new(&save_as_label, true, "meta+shift+KeyS".parse().ok());
    let save_as_id = save_as_item.id().clone();
    let _ = file_submenu.append(&open_item);
    let _ = file_submenu.append(&PredefinedMenuItem::separator());
    let _ = file_submenu.append(&save_item);
    let _ = file_submenu.append(&save_as_item);

    let edit_submenu = Submenu::with_items(
        tr.menu_edit,
        true,
        &[
            &PredefinedMenuItem::cut(None),
            &PredefinedMenuItem::copy(None),
            &PredefinedMenuItem::paste(None),
            &PredefinedMenuItem::select_all(None),
        ],
    )
    .ok();

    let _ = menu.append(&app_submenu);
    let _ = menu.append(&file_submenu);
    if let Some(edit) = edit_submenu {
        let _ = menu.append(&edit);
    }
    menu.init_for_nsapp();

    let (tx, rx) = mpsc::channel();
    let repaint_ctx = Arc::new(ctx.clone());
    let _ = MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = tx.send(event);
        repaint_ctx.request_repaint();
    })));

    Some(NativeMenu {
        _menu: menu,
        about_id,
        settings_id,
        open_id,
        save_id,
        save_as_id,
        rx,
    })
}
