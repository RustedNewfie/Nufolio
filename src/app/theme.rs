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
    #[allow(dead_code)]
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

/// Refined monochrome E-Ink palette for the main workspace panes,
/// mirroring `src/preview/themeTokens.ts` without altering the top bar visuals.
#[derive(Clone, Copy, Debug)]
pub struct WorkspacePalette {
    #[allow(dead_code)]
    pub is_dark: bool,
    pub bg: egui::Color32,
    pub subtle_bg: egui::Color32,
    pub tab_track_bg: egui::Color32,
    pub ink: egui::Color32,
    pub muted: egui::Color32,
    pub divider: egui::Color32,
    pub card_border: egui::Color32,
    pub input_border: egui::Color32,
    pub btn_border: egui::Color32,
    pub hover_bg: egui::Color32,
    pub active_bg: egui::Color32,
    pub active_fg: egui::Color32,
    pub active_muted: egui::Color32,
    pub active_hover_bg: egui::Color32,
    pub disabled_fg: egui::Color32,
    pub disabled_border: egui::Color32,
    pub ok_green: egui::Color32,
    pub warn_amber: egui::Color32,
    pub err_red: egui::Color32,
}

impl WorkspacePalette {
    pub fn from_dark(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark: true,
                bg: egui::Color32::from_rgb(0, 0, 0),
                subtle_bg: egui::Color32::from_rgb(12, 12, 12),
                tab_track_bg: egui::Color32::from_rgb(14, 14, 14),
                ink: egui::Color32::from_rgb(255, 255, 255),
                muted: egui::Color32::from_rgb(200, 200, 200),
                divider: egui::Color32::from_rgb(51, 51, 51),
                card_border: egui::Color32::from_rgb(66, 66, 66),
                input_border: egui::Color32::from_rgb(112, 112, 112),
                btn_border: egui::Color32::from_rgb(185, 185, 185),
                hover_bg: egui::Color32::from_rgb(28, 28, 28),
                active_bg: egui::Color32::from_rgb(255, 255, 255),
                active_fg: egui::Color32::from_rgb(0, 0, 0),
                active_muted: egui::Color32::from_rgb(74, 74, 74),
                active_hover_bg: egui::Color32::from_rgb(228, 228, 228),
                disabled_fg: egui::Color32::from_rgb(112, 112, 112),
                disabled_border: egui::Color32::from_rgb(56, 56, 56),
                ok_green: egui::Color32::from_rgb(134, 239, 172),
                warn_amber: egui::Color32::from_rgb(251, 191, 36),
                err_red: egui::Color32::from_rgb(248, 113, 113),
            }
        } else {
            Self {
                is_dark: false,
                bg: egui::Color32::from_rgb(255, 255, 255),
                subtle_bg: egui::Color32::from_rgb(250, 250, 250),
                tab_track_bg: egui::Color32::from_rgb(245, 245, 245),
                ink: egui::Color32::from_rgb(0, 0, 0),
                muted: egui::Color32::from_rgb(82, 82, 82),
                divider: egui::Color32::from_rgb(218, 218, 218),
                card_border: egui::Color32::from_rgb(198, 198, 198),
                input_border: egui::Color32::from_rgb(172, 172, 172),
                btn_border: egui::Color32::from_rgb(64, 64, 64),
                hover_bg: egui::Color32::from_rgb(242, 242, 242),
                active_bg: egui::Color32::from_rgb(0, 0, 0),
                active_fg: egui::Color32::from_rgb(255, 255, 255),
                active_muted: egui::Color32::from_rgb(208, 208, 208),
                active_hover_bg: egui::Color32::from_rgb(38, 38, 38),
                disabled_fg: egui::Color32::from_rgb(160, 160, 160),
                disabled_border: egui::Color32::from_rgb(214, 214, 214),
                ok_green: egui::Color32::from_rgb(22, 101, 52),
                warn_amber: egui::Color32::from_rgb(146, 64, 14),
                err_red: egui::Color32::from_rgb(185, 28, 28),
            }
        }
    }
}

pub fn bold_text(text: impl Into<String>, size: f32, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text)
        .family(egui::FontFamily::Name("BitterBold".into()))
        .size(size)
        .color(color)
}

/// Paints a crisp 1px horizontal hairline across the available width.
pub fn paint_hairline_h(ui: &mut egui::Ui, color: egui::Color32) {
    let width = ui.available_width().max(0.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    let y = rect.center().y.round() + 0.5;
    ui.painter().line_segment(
        [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
        egui::Stroke::new(1.0_f32, color),
    );
}

/// Paints a crisp Lucide-style `+` icon.
pub fn paint_plus_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.5_f32, color);
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.36).max(3.5);
    p.line_segment([egui::pos2(c.x - r, c.y), egui::pos2(c.x + r, c.y)], s);
    p.line_segment([egui::pos2(c.x, c.y - r), egui::pos2(c.x, c.y + r)], s);
}

/// Paints a crisp Lucide-style `ImagePlus` icon.
pub fn paint_image_plus_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.25_f32, color);
    let b = rect.shrink(rect.width().min(rect.height()) * 0.14);
    let frame = egui::Rect::from_min_max(
        egui::pos2(b.left(), b.top() + b.height() * 0.16),
        egui::pos2(b.right() - b.width() * 0.14, b.bottom()),
    );
    // Top, left, bottom, right edges (leaving gap top-right for plus badge)
    p.line_segment(
        [
            frame.left_top(),
            egui::pos2(frame.center().x + 0.5, frame.top()),
        ],
        s,
    );
    p.line_segment([frame.left_top(), frame.left_bottom()], s);
    p.line_segment([frame.left_bottom(), frame.right_bottom()], s);
    p.line_segment(
        [
            egui::pos2(frame.right(), frame.center().y),
            frame.right_bottom(),
        ],
        s,
    );
    // Tiny sun dot
    p.circle_filled(
        egui::pos2(
            frame.left() + frame.width() * 0.32,
            frame.top() + frame.height() * 0.34,
        ),
        1.1,
        color,
    );
    // Mountain zig-zag
    let m1 = egui::pos2(frame.left() + 1.0, frame.bottom() - 1.5);
    let m2 = egui::pos2(
        frame.left() + frame.width() * 0.42,
        frame.top() + frame.height() * 0.56,
    );
    let m3 = egui::pos2(frame.right() - 1.0, frame.bottom() - 1.5);
    p.line_segment([m1, m2], s);
    p.line_segment([m2, m3], s);
    // Plus badge at top-right
    let pc = egui::pos2(b.right() - 2.0, b.top() + 2.2);
    let pr = 2.4_f32;
    p.line_segment(
        [egui::pos2(pc.x - pr, pc.y), egui::pos2(pc.x + pr, pc.y)],
        s,
    );
    p.line_segment(
        [egui::pos2(pc.x, pc.y - pr), egui::pos2(pc.x, pc.y + pr)],
        s,
    );
}

/// Paints a crisp Lucide-style `Trash2` icon.
pub fn paint_trash_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.25_f32, color);
    let c = rect.center();
    let w = (rect.width().min(rect.height()) * 0.72).max(9.0);
    let h = w;
    let left = c.x - w * 0.5;
    let right = c.x + w * 0.5;
    let top = c.y - h * 0.5;
    let bot = c.y + h * 0.5;
    let lid_y = top + h * 0.24;
    // Handle
    p.line_segment(
        [
            egui::pos2(c.x - w * 0.18, top + 0.5),
            egui::pos2(c.x + w * 0.18, top + 0.5),
        ],
        s,
    );
    p.line_segment(
        [
            egui::pos2(c.x - w * 0.18, top + 0.5),
            egui::pos2(c.x - w * 0.18, lid_y),
        ],
        s,
    );
    p.line_segment(
        [
            egui::pos2(c.x + w * 0.18, top + 0.5),
            egui::pos2(c.x + w * 0.18, lid_y),
        ],
        s,
    );
    // Lid bar
    p.line_segment([egui::pos2(left, lid_y), egui::pos2(right, lid_y)], s);
    // Bin body
    let bl = left + w * 0.14;
    let br = right - w * 0.14;
    p.line_segment([egui::pos2(bl, lid_y), egui::pos2(bl, bot)], s);
    p.line_segment([egui::pos2(br, lid_y), egui::pos2(br, bot)], s);
    p.line_segment([egui::pos2(bl, bot), egui::pos2(br, bot)], s);
    // Inner slats
    let sy0 = lid_y + h * 0.20;
    let sy1 = bot - h * 0.18;
    p.line_segment(
        [
            egui::pos2(c.x - w * 0.14, sy0),
            egui::pos2(c.x - w * 0.14, sy1),
        ],
        s,
    );
    p.line_segment(
        [
            egui::pos2(c.x + w * 0.14, sy0),
            egui::pos2(c.x + w * 0.14, sy1),
        ],
        s,
    );
}

/// Paints a crisp Lucide-style `Check` icon.
pub fn paint_check_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.6_f32, color);
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.34).max(3.5);
    let a = egui::pos2(c.x - r, c.y + r * 0.05);
    let b = egui::pos2(c.x - r * 0.25, c.y + r * 0.78);
    let d = egui::pos2(c.x + r, c.y - r * 0.65);
    p.line_segment([a, b], s);
    p.line_segment([b, d], s);
}

/// Paints a crisp Lucide-style `CheckCircle2` icon.
pub fn paint_check_circle_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.35_f32, color);
    let r = (rect.width().min(rect.height()) * 0.44).max(5.0);
    p.circle_stroke(rect.center(), r, s);
    let inner = egui::Rect::from_center_size(rect.center(), egui::vec2(r * 1.15, r * 1.15));
    paint_check_icon(p, inner, color);
}

/// Paints a crisp Lucide-style `AlertTriangle` icon.
pub fn paint_alert_triangle_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.35_f32, color);
    let b = rect.shrink(1.5);
    let top = egui::pos2(b.center().x, b.top());
    let bl = egui::pos2(b.left(), b.bottom() - 0.5);
    let br = egui::pos2(b.right(), b.bottom() - 0.5);
    p.line_segment([top, bl], s);
    p.line_segment([bl, br], s);
    p.line_segment([br, top], s);
    p.line_segment(
        [
            egui::pos2(b.center().x, b.top() + b.height() * 0.36),
            egui::pos2(b.center().x, b.top() + b.height() * 0.66),
        ],
        s,
    );
    p.circle_filled(
        egui::pos2(b.center().x, b.top() + b.height() * 0.81),
        0.95,
        color,
    );
}

/// Paints a crisp Lucide-style `ArrowUp` icon.
pub fn paint_arrow_up_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.35_f32, color);
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.32).max(3.5);
    let top = egui::pos2(c.x, c.y - r);
    let bot = egui::pos2(c.x, c.y + r);
    p.line_segment([bot, top], s);
    p.line_segment([top, egui::pos2(c.x - r * 0.72, c.y - r * 0.28)], s);
    p.line_segment([top, egui::pos2(c.x + r * 0.72, c.y - r * 0.28)], s);
}

/// Paints a crisp Lucide-style `ArrowDown` icon.
pub fn paint_arrow_down_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.35_f32, color);
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.32).max(3.5);
    let top = egui::pos2(c.x, c.y - r);
    let bot = egui::pos2(c.x, c.y + r);
    p.line_segment([top, bot], s);
    p.line_segment([bot, egui::pos2(c.x - r * 0.72, c.y + r * 0.28)], s);
    p.line_segment([bot, egui::pos2(c.x + r * 0.72, c.y + r * 0.28)], s);
}

/// Paints a crisp Lucide-style `FileImage` placeholder icon.
pub fn paint_file_image_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.2_f32, color);
    let b = rect.shrink(rect.width().min(rect.height()) * 0.16);
    p.rect_stroke(b, egui::CornerRadius::ZERO, s, egui::StrokeKind::Inside);
    p.circle_filled(
        egui::pos2(b.left() + b.width() * 0.32, b.top() + b.height() * 0.32),
        (b.width() * 0.09).max(1.0),
        color,
    );
    p.line_segment(
        [
            egui::pos2(b.left() + 1.0, b.bottom() - 1.5),
            egui::pos2(b.left() + b.width() * 0.45, b.top() + b.height() * 0.56),
        ],
        s,
    );
    p.line_segment(
        [
            egui::pos2(b.left() + b.width() * 0.45, b.top() + b.height() * 0.56),
            egui::pos2(b.right() - 1.0, b.bottom() - 1.5),
        ],
        s,
    );
}

/// Paints a crisp Lucide-style `Copy` icon.
pub fn paint_copy_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.25_f32, color);
    let b = rect.shrink(rect.width().min(rect.height()) * 0.16);
    let back = egui::Rect::from_min_max(
        b.left_top(),
        egui::pos2(b.right() - b.width() * 0.25, b.bottom() - b.height() * 0.25),
    );
    let front = egui::Rect::from_min_max(
        egui::pos2(b.left() + b.width() * 0.25, b.top() + b.height() * 0.25),
        b.right_bottom(),
    );
    p.line_segment([back.left_top(), back.right_top()], s);
    p.line_segment([back.left_top(), back.left_bottom()], s);
    p.rect_stroke(front, egui::CornerRadius::ZERO, s, egui::StrokeKind::Inside);
}

/// Paints a crisp Lucide-style `Code2` (`</>`) icon.
pub fn paint_code_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = egui::Stroke::new(1.3_f32, color);
    let c = rect.center();
    let w = rect.width().min(rect.height()) * 0.42;
    let h = w * 0.62;
    p.line_segment(
        [
            egui::pos2(c.x - w, c.y),
            egui::pos2(c.x - w * 0.45, c.y - h),
        ],
        s,
    );
    p.line_segment(
        [
            egui::pos2(c.x - w, c.y),
            egui::pos2(c.x - w * 0.45, c.y + h),
        ],
        s,
    );
    p.line_segment(
        [
            egui::pos2(c.x + w, c.y),
            egui::pos2(c.x + w * 0.45, c.y - h),
        ],
        s,
    );
    p.line_segment(
        [
            egui::pos2(c.x + w, c.y),
            egui::pos2(c.x + w * 0.45, c.y + h),
        ],
        s,
    );
    p.line_segment(
        [
            egui::pos2(c.x - w * 0.14, c.y + h),
            egui::pos2(c.x + w * 0.14, c.y - h),
        ],
        s,
    );
}

/// Visual style parameters for [`workspace_icon_button`].
#[derive(Clone, Copy, Debug)]
pub struct IconButtonStyle {
    pub size: f32,
    pub border: egui::Color32,
    pub hover_border: egui::Color32,
    pub bg: egui::Color32,
    pub hover_bg: egui::Color32,
    pub icon_color: egui::Color32,
    pub enabled: bool,
}

/// Renders a crisp square outlined icon button (for `↑`, `↓`, `🗑`).
pub fn workspace_icon_button(
    ui: &mut egui::Ui,
    style: IconButtonStyle,
    a11y_label: String,
    paint_icon: impl FnOnce(&egui::Painter, egui::Rect, egui::Color32),
) -> egui::Response {
    let sense = if style.enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(style.size, style.size), sense);
    let hovered = style.enabled && resp.hovered();
    let fill = if hovered { style.hover_bg } else { style.bg };
    let stroke_color = if hovered {
        style.hover_border
    } else {
        style.border
    };
    let p = ui.painter();
    p.rect_filled(rect, egui::CornerRadius::ZERO, fill);
    p.rect_stroke(
        rect,
        egui::CornerRadius::ZERO,
        egui::Stroke::new(1.0_f32, stroke_color),
        egui::StrokeKind::Inside,
    );
    let icon_rect = rect.shrink(style.size * 0.25);
    paint_icon(p, icon_rect, style.icon_color);
    let label_for_info = a11y_label.clone();
    let enabled = style.enabled;
    resp.widget_info(move || {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            enabled,
            label_for_info.clone(),
        )
    });
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(a11y_label)
}

/// Visual style parameters for [`workspace_outline_button`].
#[derive(Clone, Copy, Debug)]
pub struct OutlineButtonStyle {
    pub height: f32,
    pub pad_x: f32,
    pub bg: egui::Color32,
    pub hover_bg: egui::Color32,
    pub border: egui::Color32,
    pub hover_border: egui::Color32,
    pub fg: egui::Color32,
    pub enabled: bool,
}

/// Renders a crisp rectangular outlined button with optional vector icon.
pub fn workspace_outline_button(
    ui: &mut egui::Ui,
    label: &str,
    style: OutlineButtonStyle,
    icon: Option<fn(&egui::Painter, egui::Rect, egui::Color32)>,
) -> egui::Response {
    let font_id = egui::FontId::new(12.0, egui::FontFamily::Name("BitterBold".into()));
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, style.fg);
    let icon_w = if icon.is_some() { 14.0 + 6.0 } else { 0.0 };
    let width = (galley.size().x + icon_w + style.pad_x * 2.0).ceil();
    let sense = if style.enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, style.height), sense);
    let hovered = style.enabled && resp.hovered();
    let p = ui.painter();
    p.rect_filled(
        rect,
        egui::CornerRadius::ZERO,
        if hovered { style.hover_bg } else { style.bg },
    );
    p.rect_stroke(
        rect,
        egui::CornerRadius::ZERO,
        egui::Stroke::new(
            1.0_f32,
            if hovered {
                style.hover_border
            } else {
                style.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    let mut x = rect.left() + style.pad_x;
    if let Some(paint_fn) = icon {
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(x + 7.0, rect.center().y),
            egui::vec2(14.0, 14.0),
        );
        paint_fn(p, icon_rect, style.fg);
        x += 20.0;
    }
    let text_pos = egui::pos2(x, rect.center().y - galley.size().y * 0.5);
    p.galley(text_pos, galley, style.fg);
    let label_owned = label.to_string();
    let enabled = style.enabled;
    resp.widget_info(move || {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, label_owned.clone())
    });
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Renders a borderless ghost text button (used for `Close book` link action).
pub fn workspace_ghost_button(
    ui: &mut egui::Ui,
    label: &str,
    fg: egui::Color32,
    hover_fg: egui::Color32,
) -> egui::Response {
    let font_id = egui::FontId::new(12.0, egui::FontFamily::Name("BitterBold".into()));
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id.clone(), fg);
    let size = egui::vec2(galley.size().x + 8.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let color = if hovered { hover_fg } else { fg };
    let draw_galley = if hovered && hover_fg != fg {
        ui.painter()
            .layout_no_wrap(label.to_string(), font_id, color)
    } else {
        galley
    };
    let text_pos = egui::pos2(
        rect.center().x - draw_galley.size().x * 0.5,
        rect.center().y - draw_galley.size().y * 0.5,
    );
    let text_bottom = text_pos.y + draw_galley.size().y + 1.0;
    let text_left = text_pos.x;
    let text_right = text_pos.x + draw_galley.size().x;
    ui.painter().galley(text_pos, draw_galley, color);
    if hovered {
        ui.painter().line_segment(
            [
                egui::pos2(text_left, text_bottom),
                egui::pos2(text_right, text_bottom),
            ],
            egui::Stroke::new(1.0_f32, color),
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let label_owned = label.to_string();
    resp.widget_info(move || {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label_owned.clone())
    });
    resp
}

/// Renders a spacious monospace single-line text input with subtle hairline border
/// matching the web preview's clean editorial input styling.
pub fn workspace_text_edit(
    ui: &mut egui::Ui,
    value: &mut String,
    width: f32,
    height: f32,
    palette: WorkspacePalette,
    label_id: egui::Id,
) -> egui::Response {
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        visuals.widgets.inactive.bg_fill = palette.bg;
        visuals.widgets.inactive.weak_bg_fill = palette.bg;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, palette.input_border);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, palette.ink);
        visuals.widgets.hovered.bg_fill = palette.bg;
        visuals.widgets.hovered.weak_bg_fill = palette.bg;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, palette.ink);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, palette.ink);
        visuals.widgets.active.bg_fill = palette.bg;
        visuals.widgets.active.weak_bg_fill = palette.bg;
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.5_f32, palette.ink);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, palette.ink);
        visuals.extreme_bg_color = palette.bg;
        visuals.selection.stroke = egui::Stroke::new(1.5_f32, palette.ink);
        ui.add_sized(
            [width, height],
            egui::TextEdit::singleline(value)
                .font(egui::TextStyle::Monospace)
                .margin(egui::Margin::symmetric(10, 8)),
        )
        .labelled_by(label_id)
    })
    .inner
}
