use crate::types::AppTheme;
use eframe::egui;

pub const DEFAULT_APP_ICON_BYTES: &[u8] = include_bytes!("../../assets/icon.png");

pub struct AppIcons {
    pub book: egui::TextureHandle,
    pub settings: egui::TextureHandle,
    pub about: egui::TextureHandle,
    pub add_files: egui::TextureHandle,
    pub clear: egui::TextureHandle,
    pub folder: egui::TextureHandle,
    pub preview: egui::TextureHandle,
    pub compress: egui::TextureHandle,
    pub layout: egui::TextureHandle,
    pub translate: egui::TextureHandle,
    pub sliders: egui::TextureHandle,
}

fn load_icon_texture(ctx: &egui::Context, name: &str, png_bytes: &[u8]) -> egui::TextureHandle {
    let decoded = image::load_from_memory(png_bytes)
        .expect("bundled Lucide PNG icon must decode")
        .to_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
    ctx.load_texture(
        format!("lucide_{name}"),
        color_image,
        egui::TextureOptions::LINEAR,
    )
}

impl AppIcons {
    pub fn load(ctx: &egui::Context) -> Self {
        Self {
            book: load_icon_texture(ctx, "book", include_bytes!("../../assets/icons/book.png")),
            settings: load_icon_texture(
                ctx,
                "settings",
                include_bytes!("../../assets/icons/settings.png"),
            ),
            about: load_icon_texture(ctx, "about", include_bytes!("../../assets/icons/about.png")),
            add_files: load_icon_texture(
                ctx,
                "add_files",
                include_bytes!("../../assets/icons/add_files.png"),
            ),
            clear: load_icon_texture(ctx, "clear", include_bytes!("../../assets/icons/clear.png")),
            folder: load_icon_texture(
                ctx,
                "folder",
                include_bytes!("../../assets/icons/folder.png"),
            ),
            preview: load_icon_texture(
                ctx,
                "preview",
                include_bytes!("../../assets/icons/preview.png"),
            ),
            compress: load_icon_texture(
                ctx,
                "compress",
                include_bytes!("../../assets/icons/compress.png"),
            ),
            layout: load_icon_texture(
                ctx,
                "layout",
                include_bytes!("../../assets/icons/layout.png"),
            ),
            translate: load_icon_texture(
                ctx,
                "translate",
                include_bytes!("../../assets/icons/translate.png"),
            ),
            sliders: load_icon_texture(
                ctx,
                "sliders",
                include_bytes!("../../assets/icons/sliders.png"),
            ),
        }
    }
}

fn decode_app_icon() -> image::RgbaImage {
    image::load_from_memory(DEFAULT_APP_ICON_BYTES)
        .expect("bundled app icon PNG must decode")
        .to_rgba8()
}

fn cached_startup_icon() -> &'static std::sync::Mutex<Option<image::RgbaImage>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<image::RgbaImage>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

pub fn load_app_icon_data() -> std::sync::Arc<egui::IconData> {
    let decoded = decode_app_icon();
    if let Ok(mut guard) = cached_startup_icon().lock() {
        *guard = Some(decoded.clone());
    }
    let (width, height) = decoded.dimensions();
    std::sync::Arc::new(egui::IconData {
        rgba: decoded.into_raw(),
        width,
        height,
    })
}

pub fn load_app_icon_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let decoded = cached_startup_icon()
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
        .unwrap_or_else(decode_app_icon);
    let size = [decoded.width() as usize, decoded.height() as usize];
    let img = egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
    ctx.load_texture("nufolio_app_icon", img, egui::TextureOptions::LINEAR)
}

fn icon_tint(ui: &egui::Ui) -> egui::Color32 {
    ui.visuals().text_color()
}

fn icon_widget(
    tex: Option<&egui::TextureHandle>,
    size: f32,
    tint: egui::Color32,
) -> Option<egui::Image<'static>> {
    tex.map(|handle| {
        let sized = egui::load::SizedTexture::new(handle.id(), egui::vec2(size, size));
        egui::Image::from_texture(sized)
            .fit_to_exact_size(egui::vec2(size, size))
            .tint(tint)
    })
}

pub fn draw_icon(ui: &mut egui::Ui, tex: Option<&egui::TextureHandle>, size: f32) {
    if let Some(img) = icon_widget(tex, size, icon_tint(ui)) {
        ui.add(img.alt_text(""));
    }
}

pub fn secondary_icon_button(
    tex: Option<&egui::TextureHandle>,
    label: &str,
    ui: &egui::Ui,
    enabled: bool,
) -> egui::Button<'static> {
    let is_dark = ui.visuals().dark_mode;
    let bg = if is_dark {
        egui::Color32::from_rgb(0, 0, 0)
    } else {
        egui::Color32::from_rgb(255, 255, 255)
    };
    let fg = if !enabled {
        if is_dark {
            egui::Color32::from_gray(166)
        } else {
            egui::Color32::from_gray(89)
        }
    } else if is_dark {
        egui::Color32::from_rgb(255, 255, 255)
    } else {
        egui::Color32::from_rgb(0, 0, 0)
    };
    let border = if !enabled {
        if is_dark {
            egui::Color32::from_gray(60)
        } else {
            egui::Color32::from_gray(200)
        }
    } else if is_dark {
        egui::Color32::from_rgb(255, 255, 255)
    } else {
        egui::Color32::from_rgb(0, 0, 0)
    };
    let text = egui::RichText::new(label).color(fg).size(12.0);
    let img = icon_widget(tex, 14.0, fg);
    egui::Button::opt_image_and_text(img, Some(text.into()))
        .fill(bg)
        .stroke(egui::Stroke::new(1.0_f32, border))
        .corner_radius(egui::CornerRadius::ZERO)
        .min_size(egui::vec2(0.0, 26.0))
}

pub fn primary_icon_button(
    tex: Option<&egui::TextureHandle>,
    label: &str,
    ui: &egui::Ui,
    enabled: bool,
) -> egui::Button<'static> {
    let is_dark = ui.visuals().dark_mode;
    let (fill, fg) = if !enabled {
        (
            if is_dark {
                egui::Color32::from_gray(30)
            } else {
                egui::Color32::from_gray(230)
            },
            if is_dark {
                egui::Color32::from_gray(200)
            } else {
                egui::Color32::from_gray(89)
            },
        )
    } else if is_dark {
        (egui::Color32::WHITE, egui::Color32::BLACK)
    } else {
        (egui::Color32::BLACK, egui::Color32::WHITE)
    };
    let border = if is_dark {
        egui::Color32::WHITE
    } else {
        egui::Color32::BLACK
    };
    let text = egui::RichText::new(label)
        .color(fg)
        .family(egui::FontFamily::Name("BitterBold".into()))
        .size(12.0);
    let img = icon_widget(tex, 14.0, fg);
    egui::Button::opt_image_and_text(img, Some(text.into()))
        .fill(fill)
        .stroke(egui::Stroke::new(1.0_f32, border))
        .corner_radius(egui::CornerRadius::ZERO)
        .min_size(egui::vec2(0.0, 26.0))
}

pub fn eink_card_frame(ui: &egui::Ui) -> egui::Frame {
    let ink = ui.visuals().widgets.noninteractive.fg_stroke.color;
    let bg = ui.visuals().panel_fill;
    egui::Frame::NONE
        .fill(bg)
        .stroke(egui::Stroke::new(1.0_f32, ink))
        .inner_margin(egui::Margin::same(12))
}

/// Exact Nuflow monochrome E-Ink dual-theme visuals: zero rounding, zero shadows, 1px solid hairline borders.
pub fn eink_visuals(theme: AppTheme) -> egui::Visuals {
    let mut visuals = if theme.is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let (bg, ink, hover_bg, track_bg) = if theme.is_dark() {
        (
            egui::Color32::from_rgb(0, 0, 0),
            egui::Color32::from_rgb(255, 255, 255),
            egui::Color32::from_gray(38),
            egui::Color32::from_gray(72),
        )
    } else {
        (
            egui::Color32::from_rgb(255, 255, 255),
            egui::Color32::from_rgb(0, 0, 0),
            egui::Color32::from_gray(232),
            egui::Color32::from_gray(216),
        )
    };
    visuals.dark_mode = theme.is_dark();
    visuals.override_text_color = None;
    visuals.button_frame = true;
    visuals.panel_fill = bg;
    visuals.window_fill = bg;
    visuals.window_stroke = egui::Stroke::new(1.5_f32, ink);
    visuals.window_corner_radius = egui::CornerRadius::ZERO;
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.popup_shadow = egui::Shadow::NONE;

    visuals.widgets.noninteractive.bg_fill = bg;
    visuals.widgets.noninteractive.weak_bg_fill = bg;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, ink);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, ink);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = track_bg;
    visuals.widgets.inactive.weak_bg_fill = bg;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, ink);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, ink);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = hover_bg;
    visuals.widgets.hovered.weak_bg_fill = hover_bg;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.5_f32, ink);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.5_f32, ink);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = hover_bg;
    visuals.widgets.active.weak_bg_fill = hover_bg;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(2.5_f32, ink);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(2.0_f32, ink);
    visuals.widgets.active.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = bg;
    visuals.widgets.open.weak_bg_fill = bg;
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.5_f32, ink);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, ink);
    visuals.widgets.open.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.open.expansion = 0.0;

    visuals.selection.bg_fill = ink;
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, bg);
    visuals.extreme_bg_color = bg;
    visuals.faint_bg_color = bg;
    visuals
}
