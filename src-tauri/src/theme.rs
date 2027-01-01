//! 星幕经典浅色视觉主题：还原重写前的创作台 / 剪辑台风格。

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, TextStyle, Ui, Vec2};

pub const BG: Color32 = Color32::from_rgb(243, 244, 246);
pub const SURFACE: Color32 = Color32::from_rgb(255, 255, 255);
pub const SURFACE_SOFT: Color32 = Color32::from_rgb(250, 251, 252);
pub const HOVER: Color32 = Color32::from_rgb(238, 241, 246);
pub const TITLEBAR: Color32 = Color32::from_rgb(238, 240, 244);
pub const BORDER: Color32 = Color32::from_rgb(232, 233, 236);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(216, 220, 227);
pub const TEXT: Color32 = Color32::from_rgb(22, 22, 20);
pub const TEXT2: Color32 = Color32::from_rgb(95, 98, 110);
pub const MUTED: Color32 = Color32::from_rgb(140, 143, 156);
pub const FAINT: Color32 = Color32::from_rgb(168, 171, 181);
pub const PRIMARY: Color32 = Color32::from_rgb(46, 107, 255);
pub const PRIMARY_DARK: Color32 = Color32::from_rgb(36, 84, 199);
pub const PRIMARY_DEEP: Color32 = Color32::from_rgb(31, 86, 224);
pub const PRIMARY_SOFT: Color32 = Color32::from_rgb(232, 239, 255);
pub const DANGER: Color32 = Color32::from_rgb(194, 54, 41);
pub const DANGER_SOFT: Color32 = Color32::from_rgb(253, 238, 237);
pub const SUCCESS: Color32 = Color32::from_rgb(12, 122, 72);
pub const SUCCESS_SOFT: Color32 = Color32::from_rgb(230, 245, 237);
pub const WARN: Color32 = Color32::from_rgb(154, 92, 0);
pub const WARN_SOFT: Color32 = Color32::from_rgb(255, 245, 224);
pub const DARK_BG: Color32 = Color32::from_rgb(13, 15, 20);

pub const BOLD: &str = "starveil-bold";

pub type IconFn = fn(&Painter, Rect, Color32);

pub fn bold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).family(FontFamily::Name(BOLD.into())).size(size).color(color)
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

fn read_font(paths: &[&str]) -> Option<Vec<u8>> {
    for p in paths {
        if let Ok(bytes) = std::fs::read(p) {
            if bytes.len() > 1024 {
                return Some(bytes);
            }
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
        if cfg!(target_os = "linux") {
            data.index = 2;
        }
        defs.font_data.insert("sv-sans".into(), std::sync::Arc::new(data));
        let fam = defs.families.entry(FontFamily::Proportional).or_default();
        fam.insert(0, "sv-sans".into());
    }
    let mut bold_list: Vec<String> = Vec::new();
    if let Some(bytes) = bold {
        let mut data = egui::FontData::from_owned(bytes);
        if cfg!(target_os = "linux") {
            data.index = 2;
        }
        defs.font_data.insert("sv-sans-bold".into(), std::sync::Arc::new(data));
        bold_list.push("sv-sans-bold".into());
    }
    for f in base_prop {
        if !bold_list.contains(&f) {
            bold_list.push(f);
        }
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
        (TextStyle::Body, FontId::new(13.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size = egui::vec2(34.0, 30.0);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.window_margin = Margin::same(14);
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

/// 整窗背景：浅灰底 + 右上与左下柔和蓝光（对应旧版 radial-gradient）。
pub fn paint_backdrop(ui: &Ui) {
    let rect = ui.max_rect();
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, BG);
    let w = rect.width();
    let h = rect.height();
    radial_glow(painter, rect, egui::pos2(rect.left() + w * 0.84, rect.top() - h * 0.12), w * 0.76, Color32::from_rgba_unmultiplied(46, 107, 255, 28));
    radial_glow(painter, rect, egui::pos2(rect.left() + w * 0.02, rect.top() + h * 1.06), w * 0.52, Color32::from_rgba_unmultiplied(255, 244, 224, 16));
}

fn radial_glow(painter: &Painter, clip: Rect, center: Pos2, radius: f32, color: Color32) {
    let steps = 48;
    let base = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), ((color.a() as f32) / steps as f32 * 2.2).clamp(1.0, 11.0) as u8);
    for i in (1..=steps).rev() {
        let t = i as f32 / steps as f32;
        let r = radius * t;
        let alpha = (base.a() as f32 * (1.0 - t * 0.55)).min(14.0) as u8;
        if alpha == 0 {
            continue;
        }
        let c = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
        let _ = clip;
        painter.circle_filled(center, r, c);
    }
}

/// 若干层偏移圆角矩形模拟柔和投影。
pub fn soft_shadow(painter: &Painter, rect: Rect, radius: u8, strength: u8) {
    for i in 1..=7u8 {
        let grow = i as f32 * 1.1;
        let alpha = ((strength as f32) * (8.0 - i as f32) / 28.0 * 0.55).max(0.0) as u8;
        if alpha == 0 {
            continue;
        }
        let r = Rect::from_min_max(rect.min + Vec2::new(-grow * 0.35, grow * 0.45), rect.max + Vec2::new(grow * 0.35, grow * 0.7));
        painter.rect_filled(r, CornerRadius::same(radius), Color32::from_black_alpha(alpha));
    }
}

pub fn card() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(16))
}

pub fn soft_card() -> Frame {
    Frame::new()
        .fill(SURFACE_SOFT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
}

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(bold(text, 13.0, Color32::WHITE))
        .fill(PRIMARY)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10));
    ui.add(btn)
}

pub fn primary_button_sized(ui: &mut Ui, text: &str, w: f32, h: f32) -> Response {
    let btn = egui::Button::new(bold(text, 12.5, Color32::WHITE))
        .fill(PRIMARY)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(21))
        .min_size(egui::vec2(w, h));
    ui.add(btn)
}

pub fn secondary_button(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(bold(text, 12.5, TEXT))
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER_STRONG))
        .corner_radius(CornerRadius::same(10));
    ui.add(btn)
}

pub fn soft_button(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(TEXT).size(12.5))
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(9));
    ui.add(btn)
}

pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(bold(text, 12.5, DANGER))
        .fill(DANGER_SOFT)
        .stroke(Stroke::new(1.0, Color32::from_rgb(244, 203, 199)))
        .corner_radius(CornerRadius::same(10));
    ui.add(btn)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PillKind {
    Primary,
    Ghost,
    Soft,
}

/// 旧版风格的胶囊按钮（可带矢量图标）。
pub fn action_pill(ui: &mut Ui, label: &str, icon: Option<IconFn>, width: Option<f32>, height: f32, kind: PillKind) -> Response {
    let font = bold_font(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let text_w = galley.size().x;
    let icon_w = if icon.is_some() { 16.0 } else { 0.0 };
    let gap = if icon.is_some() { 7.0 } else { 0.0 };
    let content_w = icon_w + gap + text_w;
    let auto_w = content_w + 32.0;
    let w = width.unwrap_or(auto_w).max(content_w + 20.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), Sense::click());
    let hovered = resp.hovered();
    let (bg, fg, border) = match kind {
        PillKind::Primary => {
            let bg = if hovered { Color32::from_rgb(37, 94, 235) } else { PRIMARY };
            (bg, Color32::WHITE, Stroke::NONE)
        }
        PillKind::Ghost => (
            if hovered { Color32::from_rgb(248, 250, 255) } else { SURFACE },
            if hovered { PRIMARY_DARK } else { Color32::from_rgb(52, 56, 70) },
            Stroke::new(1.0, if hovered { Color32::from_rgba_unmultiplied(46, 107, 255, 62) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 22) }),
        ),
        PillKind::Soft => (
            if hovered { Color32::from_rgb(232, 237, 248) } else { Color32::from_rgb(241, 243, 247) },
            TEXT2,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 16)),
        ),
    };
    let painter = ui.painter();
    soft_shadow(painter, rect, (height * 0.5).min(24.0) as u8, 18);
    painter.rect(rect, CornerRadius::same((height * 0.5).min(24.0) as u8), bg, border, egui::StrokeKind::Inside);
    let start_x = rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let ir = Rect::from_center_size(egui::pos2(start_x + 8.0, rect.center().y), Vec2::splat(16.0));
        ic(painter, ir, fg);
    }
    let text_pos = egui::pos2(start_x + icon_w + gap + text_w * 0.5, rect.center().y);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, fg);
    painter.galley(text_pos - galley.size() * 0.5, galley, fg);
    resp
}

pub fn round_icon_button(ui: &mut Ui, size: f32, icon: IconFn) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    soft_shadow(painter, rect, (size * 0.5) as u8, 16);
    painter.rect(
        rect,
        CornerRadius::same((size * 0.5) as u8),
        if hovered { Color32::from_rgb(248, 250, 255) } else { SURFACE },
        Stroke::new(1.0, if hovered { Color32::from_rgba_unmultiplied(46, 107, 255, 70) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 22) }),
        egui::StrokeKind::Inside,
    );
    let ir = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.40));
    icon(painter, ir, if hovered { PRIMARY_DARK } else { Color32::from_rgb(79, 84, 100) });
    resp
}

pub fn pill(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let (fill, fg, stroke) = if selected {
        (PRIMARY_SOFT, PRIMARY_DEEP, Stroke::new(1.0, Color32::from_rgb(161, 196, 255)))
    } else {
        (Color32::TRANSPARENT, MUTED, Stroke::new(1.0, Color32::TRANSPARENT))
    };
    let btn = egui::Button::new(bold(text, 12.0, fg))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(255));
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

/// 白底胶囊分段控件（旧版常用：浅灰槽 + 白色选中块）。
pub fn segmented_pill<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    // v0.18.8 最终样式 .seg：浅灰胶囊轨道（#eef0f4 + 内阴影感）+ 选中蓝胶囊白字
    let mut changed = false;
    let total_w = ui.available_width();
    let h = 30.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(15), Color32::from_rgb(238, 240, 244), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 13)), egui::StrokeKind::Inside);
    let n = options.len().max(1) as f32;
    let item_w = (rect.width() - 4.0) / n;
    for (i, (val, label)) in options.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + Vec2::new(2.0 + i as f32 * item_w, 2.0), Vec2::new(item_w - 1.0, h - 4.0));
        let sel = *value == *val;
        let resp = ui.interact(r, ui.id().with(("segpill", i, label)), Sense::click());
        if sel {
            ui.painter().rect_filled(r, CornerRadius::same(13), Color32::from_rgb(46, 107, 255));
        } else if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(13), Color32::from_rgba_unmultiplied(24, 24, 22, 12));
        }
        let color = if sel { Color32::WHITE } else { Color32::from_rgb(96, 100, 114) };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, *label, if sel { bold_font(11.5) } else { FontId::proportional(11.5) }, color);
        if resp.clicked() && !sel {
            *value = val.clone();
            changed = true;
        }
    }
    changed
}

pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let desired = egui::vec2(44.0, 24.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let painter = ui.painter();
    let t = ui.ctx().animate_bool(resp.id, *on);
    let bg = if *on { PRIMARY } else { Color32::from_rgb(214, 219, 229) };
    painter.rect_filled(rect, CornerRadius::same(12), bg);
    let cx = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    painter.circle_filled(egui::pos2(cx, rect.center().y), 9.5, Color32::WHITE);
    resp
}

pub fn switch_row(ui: &mut Ui, title: &str, subtitle: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(bold(title, 13.0, TEXT));
            if !subtitle.is_empty() {
                ui.add_space(2.0);
                ui.label(RichText::new(subtitle).size(11.0).color(Color32::from_rgb(138, 141, 153)));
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
    ui.label(bold(text, 11.5, Color32::from_rgb(107, 112, 128)));
}

pub fn chip(ui: &mut Ui, text: &str, color: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).color(color));
        });
}

pub fn slider_row(ui: &mut Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(TEXT2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let text = if suffix.is_empty() { format!("{:.2}", value) } else { format!("{:.0}{}", value, suffix) };
            ui.label(bold(text, 11.5, TEXT));
        });
    });
    ui.spacing_mut().slider_width = 230.0;
    let resp = ui.add(egui::Slider::new(value, range).show_value(false));
    if resp.changed() {
        changed = true;
    }
    ui.add_space(1.0);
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
        ui.label(RichText::new(label).size(12.0).color(TEXT2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let current_label = options.iter().find(|(id, _)| *id == current.as_str()).map(|(_, l)| *l).unwrap_or(current.as_str());
            egui::ComboBox::from_id_salt((label, ui.id().value()))
                .selected_text(RichText::new(current_label).size(12.0))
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
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(16, 10))
        .shadow(egui::epaint::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(70) })
}

pub fn draw_logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    draw_logo_at(ui.painter(), rect);
}

pub fn draw_logo_at(painter: &Painter, rect: Rect) {
    let size = rect.width().min(rect.height());
    let c = rect.center();
    painter.rect_filled(rect, CornerRadius::same((size * 0.28) as u8), PRIMARY);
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
