//! Miuix 浅色视觉主题与原生控件封装。

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, Response, RichText, Sense, Stroke, TextStyle, Ui};

pub const BG: Color32 = Color32::from_rgb(243, 244, 246);
pub const SURFACE: Color32 = Color32::from_rgb(255, 255, 255);
pub const SURFACE_SOFT: Color32 = Color32::from_rgb(250, 251, 252);
pub const HOVER: Color32 = Color32::from_rgb(238, 241, 246);
pub const BORDER: Color32 = Color32::from_rgb(232, 234, 238);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(214, 217, 224);
pub const TEXT: Color32 = Color32::from_rgb(22, 22, 20);
pub const MUTED: Color32 = Color32::from_rgb(95, 98, 110);
pub const FAINT: Color32 = Color32::from_rgb(154, 157, 170);
pub const PRIMARY: Color32 = Color32::from_rgb(46, 107, 255);
pub const PRIMARY_DARK: Color32 = Color32::from_rgb(31, 86, 224);
pub const PRIMARY_SOFT: Color32 = Color32::from_rgb(232, 239, 255);
pub const DANGER: Color32 = Color32::from_rgb(194, 54, 41);
pub const DANGER_SOFT: Color32 = Color32::from_rgb(253, 238, 237);
pub const SUCCESS: Color32 = Color32::from_rgb(12, 122, 72);
pub const SUCCESS_SOFT: Color32 = Color32::from_rgb(230, 245, 237);
pub const WARN: Color32 = Color32::from_rgb(154, 92, 0);
pub const WARN_SOFT: Color32 = Color32::from_rgb(255, 245, 224);
pub const DARK_BG: Color32 = Color32::from_rgb(13, 15, 20);

pub const BOLD: &str = "starveil-bold";

/// 标题用粗体字族（系统没有粗体字库时自动回退到常规字族）。
pub fn bold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).family(FontFamily::Name(BOLD.into())).size(size).color(color)
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

fn read_font(paths: &[&str]) -> Option<Vec<u8>> {
    for p in paths {
        if let Ok(bytes) = std::fs::read(p) {
            if bytes.len() > 1024 { return Some(bytes); }
        }
    }
    None
}

fn load_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let (regular, bold) = if cfg!(windows) {
        (
            read_font(&["C:/Windows/Fonts/msyh.ttc", "C:/Windows/Fonts/msyh.ttf", "C:/Windows/Fonts/simhei.ttf"]),
            read_font(&["C:/Windows/Fonts/msyhbd.ttc", "C:/Windows/Fonts/msyhbd.ttf", "C:/Windows/Fonts/simhei.ttf"]),
        )
    } else if cfg!(target_os = "macos") {
        (
            read_font(&["/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/STHeiti Light.ttc"]),
            read_font(&["/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/STHeiti Medium.ttc"]),
        )
    } else {
        (
            read_font(&["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/opentype/noto/NotoSansCJK-Medium.ttc", "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"]),
            read_font(&["/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", "/usr/share/fonts/opentype/noto/NotoSansCJK-Black.ttc", "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"]),
        )
    };
    let base_prop = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Some(bytes) = regular {
        let mut data = egui::FontData::from_owned(bytes);
        if cfg!(target_os = "linux") { data.index = 2; }
        defs.font_data.insert("sv-sans".into(), std::sync::Arc::new(data));
        let fam = defs.families.entry(FontFamily::Proportional).or_default();
        fam.insert(0, "sv-sans".into());
    }
    let mut bold_list: Vec<String> = Vec::new();
    if let Some(bytes) = bold {
        let mut data = egui::FontData::from_owned(bytes);
        if cfg!(target_os = "linux") { data.index = 2; }
        defs.font_data.insert("sv-sans-bold".into(), std::sync::Arc::new(data));
        bold_list.push("sv-sans-bold".into());
    }
    for f in base_prop {
        if !bold_list.contains(&f) { bold_list.push(f); }
    }
    if let Some(f) = defs.families.get(&FontFamily::Proportional).and_then(|v| v.first()).cloned() {
        if !bold_list.contains(&f) { bold_list.insert(0, f); }
    }
    defs.families.insert(FontFamily::Name(BOLD.into()), bold_list);
    ctx.set_fonts(defs);
}

pub fn setup(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Light);
    load_fonts(ctx);
    let mut style = (*ctx.global_style()).clone();
    style.text_styles = [
        (TextStyle::Heading, FontId::new(22.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(10.0, 9.0);
    style.spacing.button_padding = egui::vec2(13.0, 7.0);
    style.spacing.interact_size = egui::vec2(38.0, 34.0);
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
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(20))
}

pub fn soft_card() -> Frame {
    Frame::new()
        .fill(SURFACE_SOFT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(14))
}

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(PRIMARY)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(11));
    ui.add(btn)
}

pub fn secondary_button_sized(ui: &mut Ui, text: &str, w: f32, h: f32) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(TEXT).size(13.5))
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER_STRONG))
        .corner_radius(CornerRadius::same(21))
        .min_size(egui::vec2(w, h));
    ui.add(btn)
}

pub fn primary_pill_button_sized(ui: &mut Ui, text: &str, w: f32, h: f32) -> Response {
    let btn = egui::Button::new(RichText::new(text).family(FontFamily::Name(BOLD.into())).color(Color32::WHITE).size(13.5))
        .fill(PRIMARY)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(21))
        .min_size(egui::vec2(w, h));
    ui.add(btn)
}

pub fn nav_tab(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let (fill, fg) = if selected { (PRIMARY_SOFT, PRIMARY_DARK) } else { (Color32::TRANSPARENT, MUTED) };
    let text = if selected { bold(text, 13.5, fg) } else { RichText::new(text).size(13.5).color(fg) };
    let btn = egui::Button::new(text)
        .fill(fill)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(11))
        .min_size(egui::vec2(74.0, 36.0));
    ui.add(btn)
}

pub fn paint_backdrop(ui: &Ui) {
    let rect = ui.max_rect();
    let mut mesh = egui::Mesh::default();
    let tl = Color32::from_rgb(245, 246, 248);
    let tr = Color32::from_rgb(232, 239, 252);
    let br = Color32::from_rgb(241, 244, 249);
    let bl = Color32::from_rgb(247, 245, 241);
    mesh.colored_vertex(rect.left_top(), tl);
    mesh.colored_vertex(rect.right_top(), tr);
    mesh.colored_vertex(rect.right_bottom(), br);
    mesh.colored_vertex(rect.left_bottom(), bl);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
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
        .corner_radius(CornerRadius::same(11));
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
    ui.add_space(5.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(bold(title, 14.5, TEXT));
            if !subtitle.is_empty() {
                ui.add_space(1.0);
                ui.label(RichText::new(subtitle).size(12.5).color(MUTED));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if switch(ui, on).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(5.0);
    changed
}

pub fn section_title(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(bold(text, 13.5, MUTED));
}

pub fn chip(ui: &mut Ui, text: &str, color: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 3))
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

/// 星幕 logo：圆角蓝渐变底 + 四芒星。
pub fn draw_logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    let r = (size * 0.29) as u8;
    let p = ui.painter();
    p.rect_filled(rect.translate(egui::vec2(0.0, size * 0.05)), CornerRadius::same(r), Color32::from_rgba_unmultiplied(46, 107, 255, 36));
    p.rect_filled(rect, CornerRadius::same(r), PRIMARY);
    let top = egui::Rect::from_min_size(rect.min, egui::vec2(size, size * 0.52));
    p.rect_filled(top, CornerRadius::same(r), Color32::from_rgba_unmultiplied(255, 255, 255, 22));
    let c = rect.center();
    let ro = size * 0.30;
    let ri = size * 0.075;
    let mut pts = Vec::with_capacity(8);
    for i in 0..8 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::FRAC_PI_4;
        let rad = if i % 2 == 0 { ro } else { ri };
        pts.push(egui::pos2(c.x + rad * ang.cos(), c.y + rad * ang.sin()));
    }
    p.add(egui::Shape::Path(egui::epaint::PathShape {
        points: pts,
        closed: true,
        fill: Color32::WHITE,
        stroke: Stroke::NONE.into(),
    }));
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
