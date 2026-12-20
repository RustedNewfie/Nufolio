use eframe::egui;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct LogLine {
    pub kind: LogKind,
    pub message: String,
}

pub fn log_line_color(kind: LogKind, is_dark: bool) -> egui::Color32 {
    match (kind, is_dark) {
        (LogKind::Error, false) => egui::Color32::from_rgb(185, 28, 28),
        (LogKind::Error, true) => egui::Color32::from_rgb(248, 113, 113),
        (LogKind::Warning, false) => egui::Color32::from_rgb(146, 64, 14),
        (LogKind::Warning, true) => egui::Color32::from_rgb(251, 191, 36),
        (LogKind::Success, false) => egui::Color32::from_rgb(22, 101, 52),
        (LogKind::Success, true) => egui::Color32::from_rgb(134, 239, 172),
        (LogKind::Info, false) => egui::Color32::BLACK,
        (LogKind::Info, true) => egui::Color32::WHITE,
    }
}
