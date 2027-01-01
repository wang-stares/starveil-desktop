//! Miuix 浅色视觉主题与原生控件封装。

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, Response, RichText, Sense, Stroke, TextStyle, Ui};

pub const BG: Color32 = Color32::from_rgb(244, 246, 251);
pub const SURFACE: Color32 = Color32::from_rgb(255, 255, 255);
pub const SURFACE_SOFT: Color32 = Color32::from_rgb(248, 250, 254);
pub const BORDER: Color32 = Color32::from_rgb(229, 234, 243);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(209, 217, 231);
pub const TEXT: Color32 = Color32::from_rgb(27, 34, 51);
pub const MUTED: Color32 = Color32::from_rgb(108, 119, 139);
pub const FAINT: Color32 = Color32::from_rgb(154, 163, 181);
pub const PRIMARY: Color32 = Color32::from_rgb(52, 130, 255);
pub const PRIMARY_DARK: Color32 = Color32::from_rgb(30, 102, 230);
pub const PRIMARY_SOFT: Color32 = Color32::from_rgb(233, 241, 255);
pub const DANGER: Color32 = Color32::from_rgb(226, 70, 78);
pub const DANGER_SOFT: Color32 = Color32::from_rgb(255, 240, 241);
pub const SUCCESS: Color32 = Color32::from_rgb(32, 158, 94);
pub const SUCCESS_SOFT: Color32 = Color32::from_rgb(233, 249, 240);
pub const WARN: Color32 = Color32::from_rgb(196, 128, 22);
pub const WARN_SOFT: Color32 = Color32::from_rgb(255, 247, 230);
pub const DARK_BG: Color32 = Color32::from_rgb(13, 15, 20);

pub fn setup(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Light);
    let mut style = (*ctx.global_style()).clone();
    style.text_styles = [
        (TextStyle::Heading, FontId::new(22.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.interact_size = egui::vec2(36.0, 32.0);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.window_margin = Margin::same(16);
    style.spacing.menu_margin = Margin::same(6);

    let mut v = egui::Visuals::light();
    v.override_text_color = Some(TEXT);
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = SURFACE_SOFT;
    v.faint_bg_color = SURFACE_SOFT;
    v.selection.bg_fill = PRIMARY_SOFT;
    v.selection.stroke = Stroke::new(1.0, PRIMARY);
    v.hyperlink_color = PRIMARY;
    v.widgets.noninteractive.bg_fill = SURFACE;
    v.widgets.noninteractive.weak_bg_fill = SURFACE;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(10);

    // 滑杆轨道 / 滑块使用 inactive.bg_fill，给一个比白底更清晰的浅蓝灰
    v.widgets.inactive.bg_fill = Color32::from_rgb(219, 228, 243);
    v.widgets.inactive.weak_bg_fill = SURFACE_SOFT;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = CornerRadius::same(9);

    v.widgets.hovered.bg_fill = Color32::from_rgb(241, 246, 255);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(241, 246, 255);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(180, 207, 255));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.corner_radius = CornerRadius::same(9);

    v.widgets.active.bg_fill = PRIMARY_SOFT;
    v.widgets.active.weak_bg_fill = PRIMARY_SOFT;
    v.widgets.active.bg_stroke = Stroke::new(1.0, PRIMARY);
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.active.corner_radius = CornerRadius::same(9);

    v.widgets.open.bg_fill = SURFACE;
    v.widgets.open.weak_bg_fill = SURFACE;
    v.widgets.open.bg_stroke = Stroke::new(1.0, PRIMARY);
    v.widgets.open.corner_radius = CornerRadius::same(9);
    style.visuals = v.clone();
    ctx.set_global_style(style);
    ctx.set_visuals(v);
}

pub fn card() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(14))
}

pub fn soft_card() -> Frame {
    Frame::new()
        .fill(SURFACE_SOFT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::same(11))
}

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(PRIMARY)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10));
    ui.add(btn)
}

pub fn primary_button_sized(ui: &mut Ui, text: &str, w: f32, h: f32) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(PRIMARY)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10))
        .min_size(egui::vec2(w, h));
    ui.add(btn)
}

pub fn secondary_button(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(TEXT))
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER_STRONG))
        .corner_radius(CornerRadius::same(10));
    ui.add(btn)
}

pub fn soft_button(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(TEXT))
        .fill(SURFACE_SOFT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(9));
    ui.add(btn)
}

pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(DANGER))
        .fill(DANGER_SOFT)
        .stroke(Stroke::new(1.0, Color32::from_rgb(250, 205, 208)))
        .corner_radius(CornerRadius::same(9));
    ui.add(btn)
}

pub fn pill(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let (fill, fg, stroke) = if selected {
        (PRIMARY_SOFT, PRIMARY_DARK, Stroke::new(1.0, Color32::from_rgb(161, 196, 255)))
    } else {
        (Color32::TRANSPARENT, MUTED, Stroke::new(1.0, Color32::TRANSPARENT))
    };
    let btn = egui::Button::new(RichText::new(text).color(fg).size(13.0))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(9));
    ui.add(btn)
}

pub fn segmented(ui: &mut Ui, value: &mut String, options: &[(&str, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for (id, label) in options {
            if pill(ui, label, value == id).clicked() {
                *value = (*id).to_string();
                changed = true;
            }
        }
    });
    changed
}

/// 圆角胶囊开关。
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let desired = egui::vec2(44.0, 24.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let painter = ui.painter();
    let t = ui.ctx().animate_bool(resp.id, *on);
    let bg = if *on { PRIMARY } else { Color32::from_rgb(210, 216, 228) };
    painter.rect_filled(rect, CornerRadius::same(12), bg);
    let cx = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    painter.circle_filled(egui::pos2(cx, rect.center().y), 9.0, Color32::WHITE);
    resp
}

pub fn switch_row(ui: &mut Ui, title: &str, subtitle: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).strong().size(14.0));
            if !subtitle.is_empty() {
                ui.label(RichText::new(subtitle).size(12.0).color(MUTED));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if switch(ui, on).changed() {
                changed = true;
            }
        });
    });
    changed
}

pub fn section_title(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(text).strong().size(13.0).color(MUTED));
}

pub fn chip(ui: &mut Ui, text: &str, color: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).color(color));
        });
}

/// 行式滑杆：左侧标签、右侧数值，下面是一条滑杆。
pub fn slider_row(ui: &mut Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0).color(MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let text = if suffix.is_empty() {
                format!("{:.2}", value)
            } else {
                format!("{:.0}{}", value, suffix)
            };
            ui.label(RichText::new(text).size(12.5).color(TEXT).strong());
        });
    });
    ui.spacing_mut().slider_width = 250.0;
    let resp = ui.add(egui::Slider::new(value, range).show_value(false));
    if resp.changed() {
        changed = true;
    }
    ui.add_space(2.0);
    changed
}

pub fn slider_row_u32(ui: &mut Ui, label: &str, value: &mut u32, range: std::ops::RangeInclusive<u32>, suffix: &str) -> bool {
    let mut v = *value as f64;
    let changed = slider_row(ui, label, &mut v, (*range.start() as f64)..=(*range.end() as f64), suffix);
    if changed {
        *value = v.round() as u32;
    }
    changed
}

pub fn combo_row(ui: &mut Ui, label: &str, current: &mut String, options: &[(&str, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0).color(MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let current_label = options
                .iter()
                .find(|(id, _)| *id == current.as_str())
                .map(|(_, l)| *l)
                .unwrap_or(current.as_str());
            egui::ComboBox::from_id_salt((label, ui.id().value()))
                .selected_text(RichText::new(current_label).size(13.0))
                .width(124.0)
                .show_ui(ui, |ui| {
                    for (id, l) in options {
                        if ui.selectable_label(current == id, *l).clicked() {
                            *current = (*id).to_string();
                            changed = true;
                        }
                    }
                });
        });
    });
    changed
}

pub fn toast_frame() -> Frame {
    Frame::new()
        .fill(Color32::from_rgb(31, 37, 52))
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::symmetric(16, 10))
        .shadow(egui::epaint::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(70) })
}

/// 画一个简单的星幕 logo：圆角蓝底 + 四角星。
pub fn draw_logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same((size * 0.28) as u8), PRIMARY);
    let c = rect.center();
    let r = size * 0.30;
    let pts = vec![
        c + egui::vec2(0.0, -r),
        c + egui::vec2(r * 0.24, -r * 0.24),
        c + egui::vec2(r, 0.0),
        c + egui::vec2(r * 0.24, r * 0.24),
        c + egui::vec2(0.0, r),
        c + egui::vec2(-r * 0.24, r * 0.24),
        c + egui::vec2(-r, 0.0),
        c + egui::vec2(-r * 0.24, -r * 0.24),
    ];
    painter.add(egui::Shape::convex_polygon(pts, Color32::WHITE, Stroke::NONE));
}

pub fn format_time(sec: f64) -> String {
    let s = if sec.is_finite() && sec > 0.0 { sec } else { 0.0 };
    let m = (s / 60.0).floor() as i64;
    let r = s - m as f64 * 60.0;
    format!("{:02}:{:05.2}", m, r)
}

pub fn format_duration_short(sec: f64) -> String {
    let s = if sec.is_finite() && sec > 0.0 { sec } else { 0.0 };
    if s >= 3600.0 {
        format!("{:.0}:{:02}:{:02}", (s / 3600.0).floor(), ((s % 3600.0) / 60.0).floor(), (s % 60.0).round())
    } else {
        format!("{:02}:{:02}", (s / 60.0).floor(), (s % 60.0).floor())
    }
}

pub fn truncate(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}
