use crate::i18n;
use eframe::egui;

pub(super) fn paint_flag_icon(ui: &mut egui::Ui, lang: i18n::Language) -> egui::Response {
    paint_flag_icon_with_sense(
        ui,
        lang,
        egui::Sense::click(),
        egui::accesskit::Role::Button,
    )
}

pub(super) fn paint_flag_icon_static(ui: &mut egui::Ui, lang: i18n::Language) -> egui::Response {
    paint_flag_icon_with_sense(
        ui,
        lang,
        egui::Sense::hover(),
        egui::accesskit::Role::Image,
    )
}

fn paint_flag_icon_with_sense(
    ui: &mut egui::Ui,
    lang: i18n::Language,
    sense: egui::Sense,
    role: egui::accesskit::Role,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(18.0, 12.0), sense);
    let label = lang.native_name().to_string();
    response.widget_info(move || egui::WidgetInfo::labeled(role, true, label.clone()));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let p = ui.painter();
    let r = egui::CornerRadius::same(2);
    let band_h = |top: f32, bot: f32| {
        egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.top() + rect.height() * top),
            egui::pos2(rect.right(), rect.top() + rect.height() * bot),
        )
    };
    let band_v = |left: f32, right: f32| {
        egui::Rect::from_min_max(
            egui::pos2(rect.left() + rect.width() * left, rect.top()),
            egui::pos2(rect.left() + rect.width() * right, rect.bottom()),
        )
    };
    let white = egui::Color32::from_rgb(248, 250, 252);
    let black = egui::Color32::from_rgb(24, 24, 27);
    let red = egui::Color32::from_rgb(214, 40, 40);
    let blue = egui::Color32::from_rgb(29, 78, 216);
    let dark_blue = egui::Color32::from_rgb(17, 56, 130);
    let light_blue = egui::Color32::from_rgb(56, 146, 227);
    let yellow = egui::Color32::from_rgb(250, 204, 21);
    let green = egui::Color32::from_rgb(21, 128, 61);
    let orange = egui::Color32::from_rgb(234, 88, 12);
    let maroon = egui::Color32::from_rgb(140, 30, 60);

    match lang {
        i18n::Language::En => {
            p.rect_filled(rect, r, dark_blue);
            let s_w = egui::Stroke::new(2.2_f32, white);
            let s_r = egui::Stroke::new(1.1_f32, red);
            p.line_segment([rect.left_top(), rect.right_bottom()], s_w);
            p.line_segment([rect.left_bottom(), rect.right_top()], s_w);
            p.line_segment([rect.left_top(), rect.right_bottom()], s_r);
            p.line_segment([rect.left_bottom(), rect.right_top()], s_r);
            p.rect_filled(band_h(0.36, 0.64), 0.0, white);
            p.rect_filled(band_v(0.40, 0.60), 0.0, white);
            p.rect_filled(band_h(0.42, 0.58), 0.0, red);
            p.rect_filled(band_v(0.44, 0.56), 0.0, red);
        }
        i18n::Language::Es => {
            p.rect_filled(band_h(0.0, 0.25), 0.0, red);
            p.rect_filled(band_h(0.25, 0.75), 0.0, yellow);
            p.rect_filled(band_h(0.75, 1.0), 0.0, red);
        }
        i18n::Language::Fr => {
            p.rect_filled(band_v(0.0, 0.34), 0.0, blue);
            p.rect_filled(band_v(0.33, 0.67), 0.0, white);
            p.rect_filled(band_v(0.66, 1.0), 0.0, red);
        }
        i18n::Language::Pt => {
            p.rect_filled(band_v(0.0, 0.40), 0.0, green);
            p.rect_filled(band_v(0.40, 1.0), 0.0, red);
            p.circle_filled(
                egui::pos2(rect.left() + rect.width() * 0.40, rect.center().y),
                2.5,
                yellow,
            );
        }
        i18n::Language::De => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, black);
            p.rect_filled(band_h(0.33, 0.67), 0.0, red);
            p.rect_filled(band_h(0.66, 1.0), 0.0, yellow);
        }
        i18n::Language::Tr => {
            p.rect_filled(rect, r, red);
            let c = egui::pos2(rect.left() + rect.width() * 0.40, rect.center().y);
            p.circle_filled(c, 3.3, white);
            p.circle_filled(egui::pos2(c.x + 1.1, c.y), 2.5, red);
            p.circle_filled(
                egui::pos2(rect.left() + rect.width() * 0.68, rect.center().y),
                1.1,
                white,
            );
        }
        i18n::Language::Pl => {
            p.rect_filled(band_h(0.0, 0.50), 0.0, white);
            p.rect_filled(band_h(0.50, 1.0), 0.0, red);
        }
        i18n::Language::Cs => {
            p.rect_filled(band_h(0.0, 0.50), 0.0, white);
            p.rect_filled(band_h(0.50, 1.0), 0.0, red);
            p.add(egui::Shape::convex_polygon(
                vec![
                    rect.left_top(),
                    egui::pos2(rect.left() + rect.width() * 0.50, rect.center().y),
                    rect.left_bottom(),
                ],
                dark_blue,
                egui::Stroke::NONE,
            ));
        }
        i18n::Language::Sv => {
            p.rect_filled(rect, r, blue);
            p.rect_filled(band_h(0.40, 0.60), 0.0, yellow);
            p.rect_filled(band_v(0.28, 0.41), 0.0, yellow);
        }
        i18n::Language::Fi => {
            p.rect_filled(rect, r, white);
            p.rect_filled(band_h(0.38, 0.62), 0.0, blue);
            p.rect_filled(band_v(0.28, 0.43), 0.0, blue);
        }
        i18n::Language::Nb => {
            p.rect_filled(rect, r, red);
            p.rect_filled(band_h(0.35, 0.65), 0.0, white);
            p.rect_filled(band_v(0.26, 0.44), 0.0, white);
            p.rect_filled(band_h(0.42, 0.58), 0.0, dark_blue);
            p.rect_filled(band_v(0.30, 0.40), 0.0, dark_blue);
        }
        i18n::Language::Da => {
            p.rect_filled(rect, r, red);
            p.rect_filled(band_h(0.41, 0.59), 0.0, white);
            p.rect_filled(band_v(0.28, 0.40), 0.0, white);
        }
        i18n::Language::Sk => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, white);
            p.rect_filled(band_h(0.33, 0.67), 0.0, blue);
            p.rect_filled(band_h(0.66, 1.0), 0.0, red);
            p.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(rect.left() + rect.width() * 0.30, rect.center().y),
                    egui::vec2(4.2, 5.2),
                ),
                1.0,
                red,
            );
        }
        i18n::Language::Sl => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, white);
            p.rect_filled(band_h(0.33, 0.67), 0.0, blue);
            p.rect_filled(band_h(0.66, 1.0), 0.0, red);
            p.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(
                        rect.left() + rect.width() * 0.28,
                        rect.top() + rect.height() * 0.32,
                    ),
                    egui::vec2(3.4, 3.6),
                ),
                0.8,
                dark_blue,
            );
        }
        i18n::Language::Hr => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, red);
            p.rect_filled(band_h(0.33, 0.67), 0.0, white);
            p.rect_filled(band_h(0.66, 1.0), 0.0, blue);
            p.rect_filled(
                egui::Rect::from_center_size(rect.center(), egui::vec2(3.8, 4.4)),
                0.6,
                red,
            );
        }
        i18n::Language::It => {
            p.rect_filled(band_v(0.0, 0.34), 0.0, green);
            p.rect_filled(band_v(0.33, 0.67), 0.0, white);
            p.rect_filled(band_v(0.66, 1.0), 0.0, red);
        }
        i18n::Language::Nl => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, red);
            p.rect_filled(band_h(0.33, 0.67), 0.0, white);
            p.rect_filled(band_h(0.66, 1.0), 0.0, dark_blue);
        }
        i18n::Language::Hu => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, red);
            p.rect_filled(band_h(0.33, 0.67), 0.0, white);
            p.rect_filled(band_h(0.66, 1.0), 0.0, green);
        }
        i18n::Language::Ro => {
            p.rect_filled(band_v(0.0, 0.34), 0.0, dark_blue);
            p.rect_filled(band_v(0.33, 0.67), 0.0, yellow);
            p.rect_filled(band_v(0.66, 1.0), 0.0, red);
        }
        i18n::Language::Lt => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, yellow);
            p.rect_filled(band_h(0.33, 0.67), 0.0, green);
            p.rect_filled(band_h(0.66, 1.0), 0.0, red);
        }
        i18n::Language::Lv => {
            p.rect_filled(band_h(0.0, 0.40), 0.0, maroon);
            p.rect_filled(band_h(0.40, 0.60), 0.0, white);
            p.rect_filled(band_h(0.60, 1.0), 0.0, maroon);
        }
        i18n::Language::Et => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, blue);
            p.rect_filled(band_h(0.33, 0.67), 0.0, black);
            p.rect_filled(band_h(0.66, 1.0), 0.0, white);
        }
        i18n::Language::Is => {
            p.rect_filled(rect, r, blue);
            p.rect_filled(band_h(0.35, 0.65), 0.0, white);
            p.rect_filled(band_v(0.26, 0.44), 0.0, white);
            p.rect_filled(band_h(0.42, 0.58), 0.0, red);
            p.rect_filled(band_v(0.30, 0.40), 0.0, red);
        }
        i18n::Language::Ca => {
            p.rect_filled(rect, r, yellow);
            for i in [1, 3, 5, 7] {
                let t = i as f32 / 9.0;
                let b = (i + 1) as f32 / 9.0;
                p.rect_filled(band_h(t, b), 0.0, red);
            }
        }
        i18n::Language::Eu => {
            p.rect_filled(rect, r, red);
            let s_g = egui::Stroke::new(2.0_f32, green);
            p.line_segment([rect.left_top(), rect.right_bottom()], s_g);
            p.line_segment([rect.left_bottom(), rect.right_top()], s_g);
            p.rect_filled(band_h(0.40, 0.60), 0.0, white);
            p.rect_filled(band_v(0.42, 0.58), 0.0, white);
        }
        i18n::Language::Gl => {
            p.rect_filled(rect, r, white);
            p.line_segment(
                [rect.left_top(), rect.right_bottom()],
                egui::Stroke::new(2.6_f32, light_blue),
            );
        }
        i18n::Language::Cy => {
            p.rect_filled(band_h(0.0, 0.50), 0.0, white);
            p.rect_filled(band_h(0.50, 1.0), 0.0, green);
            p.rect_filled(
                egui::Rect::from_center_size(rect.center(), egui::vec2(7.0, 4.0)),
                1.0,
                red,
            );
        }
        i18n::Language::Ga => {
            p.rect_filled(band_v(0.0, 0.34), 0.0, green);
            p.rect_filled(band_v(0.33, 0.67), 0.0, white);
            p.rect_filled(band_v(0.66, 1.0), 0.0, orange);
        }
        i18n::Language::Mt => {
            p.rect_filled(band_v(0.0, 0.50), 0.0, white);
            p.rect_filled(band_v(0.50, 1.0), 0.0, red);
            p.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 3.2, rect.top() + 3.2),
                    egui::vec2(2.6, 2.6),
                ),
                0.4,
                egui::Color32::from_gray(170),
            );
        }
        i18n::Language::Sq => {
            p.rect_filled(rect, r, red);
            p.rect_filled(
                egui::Rect::from_center_size(rect.center(), egui::vec2(5.2, 5.4)),
                1.0,
                black,
            );
        }
        i18n::Language::Vi => {
            p.rect_filled(rect, r, red);
            p.circle_filled(rect.center(), 2.6, yellow);
        }
        i18n::Language::Id => {
            p.rect_filled(band_h(0.0, 0.50), 0.0, red);
            p.rect_filled(band_h(0.50, 1.0), 0.0, white);
        }
        i18n::Language::Ms => {
            p.rect_filled(rect, r, white);
            for i in [0, 2, 4, 6] {
                let t = i as f32 / 7.0;
                let b = (i + 1) as f32 / 7.0;
                p.rect_filled(band_h(t, b), 0.0, red);
            }
            p.rect_filled(
                egui::Rect::from_min_max(
                    rect.left_top(),
                    egui::pos2(rect.left() + rect.width() * 0.50, rect.center().y),
                ),
                0.0,
                dark_blue,
            );
            p.circle_filled(
                egui::pos2(
                    rect.left() + rect.width() * 0.24,
                    rect.top() + rect.height() * 0.26,
                ),
                1.7,
                yellow,
            );
        }
        i18n::Language::Fil => {
            p.rect_filled(band_h(0.0, 0.50), 0.0, blue);
            p.rect_filled(band_h(0.50, 1.0), 0.0, red);
            p.add(egui::Shape::convex_polygon(
                vec![
                    rect.left_top(),
                    egui::pos2(rect.left() + rect.width() * 0.48, rect.center().y),
                    rect.left_bottom(),
                ],
                white,
                egui::Stroke::NONE,
            ));
            p.circle_filled(
                egui::pos2(rect.left() + rect.width() * 0.17, rect.center().y),
                1.6,
                yellow,
            );
        }
        i18n::Language::Sw => {
            p.rect_filled(band_h(0.0, 0.30), 0.0, black);
            p.rect_filled(band_h(0.30, 0.70), 0.0, red);
            p.rect_filled(band_h(0.70, 1.0), 0.0, green);
            p.rect_filled(band_h(0.30, 0.35), 0.0, white);
            p.rect_filled(band_h(0.65, 0.70), 0.0, white);
        }
        i18n::Language::Uk => {
            p.rect_filled(band_h(0.0, 0.50), 0.0, blue);
            p.rect_filled(band_h(0.50, 1.0), 0.0, yellow);
        }
        i18n::Language::Bg => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, white);
            p.rect_filled(band_h(0.33, 0.67), 0.0, green);
            p.rect_filled(band_h(0.66, 1.0), 0.0, red);
        }
        i18n::Language::Sr => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, red);
            p.rect_filled(band_h(0.33, 0.67), 0.0, blue);
            p.rect_filled(band_h(0.66, 1.0), 0.0, white);
            p.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(rect.left() + rect.width() * 0.33, rect.center().y),
                    egui::vec2(3.6, 4.6),
                ),
                0.7,
                yellow,
            );
        }
        i18n::Language::Ru => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, white);
            p.rect_filled(band_h(0.33, 0.67), 0.0, blue);
            p.rect_filled(band_h(0.66, 1.0), 0.0, red);
        }
        i18n::Language::Be => {
            p.rect_filled(band_h(0.0, 0.66), 0.0, red);
            p.rect_filled(band_h(0.66, 1.0), 0.0, green);
            p.rect_filled(band_v(0.0, 0.16), 0.0, white);
        }
        i18n::Language::Mk => {
            p.rect_filled(rect, r, red);
            let s_y = egui::Stroke::new(1.3_f32, yellow);
            p.line_segment([rect.left_top(), rect.right_bottom()], s_y);
            p.line_segment([rect.left_bottom(), rect.right_top()], s_y);
            p.rect_filled(band_h(0.42, 0.58), 0.0, yellow);
            p.rect_filled(band_v(0.44, 0.56), 0.0, yellow);
            p.circle_filled(rect.center(), 2.6, yellow);
        }
        i18n::Language::El => {
            p.rect_filled(rect, r, white);
            for i in [0, 2, 4, 6, 8] {
                let t = i as f32 / 9.0;
                let b = (i + 1) as f32 / 9.0;
                p.rect_filled(band_h(t, b), 0.0, blue);
            }
            p.rect_filled(
                egui::Rect::from_min_max(
                    rect.left_top(),
                    egui::pos2(
                        rect.left() + rect.width() * 0.44,
                        rect.top() + rect.height() * 0.56,
                    ),
                ),
                0.0,
                blue,
            );
            p.rect_filled(band_h(0.22, 0.34), 0.0, white);
            p.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(rect.left() + rect.width() * 0.17, rect.top()),
                    egui::pos2(
                        rect.left() + rect.width() * 0.27,
                        rect.top() + rect.height() * 0.56,
                    ),
                ),
                0.0,
                white,
            );
        }
        i18n::Language::Hy => {
            p.rect_filled(band_h(0.0, 0.34), 0.0, red);
            p.rect_filled(band_h(0.33, 0.67), 0.0, blue);
            p.rect_filled(band_h(0.66, 1.0), 0.0, orange);
        }
        i18n::Language::Ka => {
            p.rect_filled(rect, r, white);
            p.rect_filled(band_h(0.39, 0.61), 0.0, red);
            p.rect_filled(band_v(0.42, 0.58), 0.0, red);
            for (fx, fy) in [(0.20, 0.20), (0.80, 0.20), (0.20, 0.80), (0.80, 0.80)] {
                p.circle_filled(
                    egui::pos2(
                        rect.left() + rect.width() * fx,
                        rect.top() + rect.height() * fy,
                    ),
                    1.1,
                    red,
                );
            }
        }
    }
    p.rect_stroke(
        rect,
        r,
        egui::Stroke::new(0.6_f32, egui::Color32::from_gray(135)),
        egui::StrokeKind::Middle,
    );
    response
}
