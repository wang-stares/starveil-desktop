//! Lucide 风格的线性图标，全部用 egui Painter 矢量绘制，避免依赖字体符号。

use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};

fn p(rect: Rect, x: f32, y: f32) -> Pos2 {
    let s = rect.width().min(rect.height());
    let ox = rect.center().x - s * 0.5;
    let oy = rect.center().y - s * 0.5;
    egui::pos2(ox + x * s / 24.0, oy + y * s / 24.0)
}

fn line(painter: &Painter, rect: Rect, pts: &[(f32, f32)], color: Color32, w: f32) {
    let pts: Vec<Pos2> = pts.iter().map(|(x, y)| p(rect, *x, *y)).collect();
    painter.add(egui::Shape::line(pts, Stroke::new(w, color)));
}
fn seg(painter: &Painter, rect: Rect, a: (f32, f32), b: (f32, f32), color: Color32, w: f32) {
    painter.line_segment([p(rect, a.0, a.1), p(rect, b.0, b.1)], Stroke::new(w, color));
}
fn circle(painter: &Painter, rect: Rect, cx: f32, cy: f32, r: f32, color: Color32, w: f32) {
    let s = rect.width().min(rect.height()) / 24.0;
    painter.circle_stroke(p(rect, cx, cy), r * s, Stroke::new(w, color));
}
fn rrect(painter: &Painter, rect: Rect, x: f32, y: f32, w2: f32, h2: f32, rad: f32, color: Color32, sw: f32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let r = Rect::from_min_size(p(rect, x, y), Vec2::new(w2 * s, h2 * s));
    painter.rect_stroke(r, CornerRadius::same((rad * s) as u8), Stroke::new(sw, color), egui::StrokeKind::Inside);
}

pub fn upload(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    line(painter, rect, &[(12.0, 15.0), (12.0, 4.0)], color, w);
    line(painter, rect, &[(7.5, 8.5), (12.0, 4.0), (16.5, 8.5)], color, w);
    line(painter, rect, &[(4.5, 15.5), (4.5, 19.0), (19.5, 19.0), (19.5, 15.5)], color, w);
}
pub fn download(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    line(painter, rect, &[(12.0, 4.0), (12.0, 15.0)], color, w);
    line(painter, rect, &[(7.5, 10.5), (12.0, 15.0), (16.5, 10.5)], color, w);
    line(painter, rect, &[(4.5, 15.5), (4.5, 19.0), (19.5, 19.0), (19.5, 15.5)], color, w);
}
pub fn video(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    rrect(painter, rect, 3.0, 6.5, 12.5, 11.0, 2.5, color, w);
    line(painter, rect, &[(15.5, 10.0), (21.0, 7.0), (21.0, 17.0), (15.5, 14.0)], color, w);
}
pub fn sliders(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    for (y, cx) in [(6.0, 9.0), (12.0, 15.0), (18.0, 8.0)] {
        seg(painter, rect, (4.0, y), (20.0, y), color, w);
        let s = rect.width().min(rect.height()) / 24.0;
        painter.circle_filled(p(rect, cx, y), 2.1 * s, color);
    }
}
pub fn arrow_left(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.8;
    line(painter, rect, &[(19.0, 12.0), (5.0, 12.0)], color, w);
    line(painter, rect, &[(11.0, 6.0), (5.0, 12.0), (11.0, 18.0)], color, w);
}
pub fn arrow_right(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.8;
    line(painter, rect, &[(5.0, 12.0), (19.0, 12.0)], color, w);
    line(painter, rect, &[(13.0, 6.0), (19.0, 12.0), (13.0, 18.0)], color, w);
}
pub fn chevron_down(painter: &Painter, rect: Rect, color: Color32) {
    line(painter, rect, &[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)], color, 1.7);
}
pub fn play(painter: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let pts = vec![p(rect, 8.0, 5.0), p(rect, 19.0, 12.0), p(rect, 8.0, 19.0)];
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    let _ = s;
}
pub fn pause(painter: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height()) / 24.0;
    painter.rect_filled(Rect::from_min_size(p(rect, 7.0, 5.0), Vec2::new(3.4 * s, 14.0 * s)), CornerRadius::same(1), color);
    painter.rect_filled(Rect::from_min_size(p(rect, 13.6, 5.0), Vec2::new(3.4 * s, 14.0 * s)), CornerRadius::same(1), color);
}
pub fn plus(painter: &Painter, rect: Rect, color: Color32) {
    seg(painter, rect, (12.0, 5.0), (12.0, 19.0), color, 1.8);
    seg(painter, rect, (5.0, 12.0), (19.0, 12.0), color, 1.8);
}
pub fn folder(painter: &Painter, rect: Rect, color: Color32) {
    line(painter, rect, &[(3.0, 7.0), (3.0, 19.0), (21.0, 19.0), (21.0, 8.5), (11.5, 8.5), (9.5, 5.5), (3.0, 5.5), (3.0, 7.0)], color, 1.6);
}
pub fn clock(painter: &Painter, rect: Rect, color: Color32) {
    circle(painter, rect, 12.0, 12.0, 8.5, color, 1.6);
    line(painter, rect, &[(12.0, 7.5), (12.0, 12.0), (15.5, 14.0)], color, 1.6);
}
pub fn pencil(painter: &Painter, rect: Rect, color: Color32) {
    line(painter, rect, &[(4.0, 20.0), (4.8, 15.5), (16.0, 4.3), (19.7, 8.0), (8.5, 19.2), (4.0, 20.0)], color, 1.6);
}
pub fn trash(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.6;
    line(painter, rect, &[(4.0, 6.5), (20.0, 6.5)], color, w);
    line(painter, rect, &[(9.0, 6.5), (9.5, 4.0), (14.5, 4.0), (15.0, 6.5)], color, w);
    line(painter, rect, &[(6.5, 6.5), (7.5, 20.0), (16.5, 20.0), (17.5, 6.5)], color, w);
    seg(painter, rect, (10.0, 10.0), (10.0, 16.5), color, w);
    seg(painter, rect, (14.0, 10.0), (14.0, 16.5), color, w);
}
pub fn music(painter: &Painter, rect: Rect, color: Color32) {
    line(painter, rect, &[(9.0, 18.0), (9.0, 5.5), (19.0, 3.5), (19.0, 15.5)], color, 1.7);
    let s = rect.width().min(rect.height()) / 24.0;
    painter.circle_stroke(p(rect, 6.5, 18.5), 2.6 * s, Stroke::new(1.7, color));
    painter.circle_stroke(p(rect, 16.5, 16.0), 2.6 * s, Stroke::new(1.7, color));
}
pub fn captions(painter: &Painter, rect: Rect, color: Color32) {
    rrect(painter, rect, 3.0, 5.0, 18.0, 14.0, 2.5, color, 1.6);
    seg(painter, rect, (7.0, 11.0), (10.5, 11.0), color, 1.7);
    seg(painter, rect, (13.5, 11.0), (17.0, 11.0), color, 1.7);
    seg(painter, rect, (7.0, 15.0), (12.0, 15.0), color, 1.7);
    seg(painter, rect, (15.0, 15.0), (17.0, 15.0), color, 1.7);
}
pub fn title(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.8;
    seg(painter, rect, (5.0, 5.5), (19.0, 5.5), color, w);
    seg(painter, rect, (12.0, 5.5), (12.0, 19.0), color, w);
    seg(painter, rect, (9.0, 19.0), (15.0, 19.0), color, w);
}
pub fn sparkle(painter: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let c = p(rect, 12.0, 12.0);
    let r = 8.0 * s;
    let pts = vec![
        c + Vec2::new(0.0, -r),
        c + Vec2::new(r * 0.26, -r * 0.26),
        c + Vec2::new(r, 0.0),
        c + Vec2::new(r * 0.26, r * 0.26),
        c + Vec2::new(0.0, r),
        c + Vec2::new(-r * 0.26, r * 0.26),
        c + Vec2::new(-r, 0.0),
        c + Vec2::new(-r * 0.26, -r * 0.26),
    ];
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}
pub fn layers(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.6;
    line(painter, rect, &[(12.0, 3.5), (21.0, 8.0), (12.0, 12.5), (3.0, 8.0), (12.0, 3.5)], color, w);
    line(painter, rect, &[(3.0, 12.0), (12.0, 16.5), (21.0, 12.0)], color, w);
    line(painter, rect, &[(3.0, 16.0), (12.0, 20.5), (21.0, 16.0)], color, w);
}
pub fn bookmark(painter: &Painter, rect: Rect, color: Color32) {
    line(painter, rect, &[(6.0, 4.0), (18.0, 4.0), (18.0, 20.0), (12.0, 16.0), (6.0, 20.0), (6.0, 4.0)], color, 1.6);
}
pub fn wand(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.6;
    seg(painter, rect, (4.0, 20.0), (15.5, 8.5), color, w);
    seg(painter, rect, (14.0, 7.0), (17.0, 10.0), color, w);
    seg(painter, rect, (18.5, 4.0), (18.5, 8.0), color, w);
    seg(painter, rect, (16.5, 6.0), (20.5, 6.0), color, w);
    seg(painter, rect, (5.5, 5.0), (5.5, 8.0), color, w);
    seg(painter, rect, (4.0, 6.5), (7.0, 6.5), color, w);
}
pub fn refresh(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    line(painter, rect, &[(19.5, 8.0), (19.5, 4.5), (16.0, 4.5)], color, w);
    line(painter, rect, &[(19.0, 9.0), (16.5, 6.0), (12.0, 5.0), (7.0, 6.8), (4.5, 11.0)], color, w);
    line(painter, rect, &[(4.5, 16.0), (4.5, 19.5), (8.0, 19.5)], color, w);
    line(painter, rect, &[(5.0, 15.0), (7.5, 18.0), (12.0, 19.0), (17.0, 17.2), (19.5, 13.0)], color, w);
}
pub fn search(painter: &Painter, rect: Rect, color: Color32) {
    circle(painter, rect, 10.5, 10.5, 6.0, color, 1.7);
    seg(painter, rect, (15.0, 15.0), (20.0, 20.0), color, 1.8);
}
pub fn monitor(painter: &Painter, rect: Rect, color: Color32) {
    rrect(painter, rect, 3.0, 4.5, 18.0, 12.0, 2.0, color, 1.7);
    seg(painter, rect, (8.0, 20.0), (16.0, 20.0), color, 1.7);
    seg(painter, rect, (12.0, 16.5), (12.0, 20.0), color, 1.7);
}
pub fn window(painter: &Painter, rect: Rect, color: Color32) {
    rrect(painter, rect, 3.0, 4.5, 18.0, 15.0, 2.0, color, 1.7);
    seg(painter, rect, (3.0, 9.0), (21.0, 9.0), color, 1.7);
}
pub fn mic(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    rrect(painter, rect, 9.0, 3.0, 6.0, 11.0, 3.0, color, w);
    line(painter, rect, &[(5.5, 11.5), (5.8, 15.0), (9.0, 18.0), (15.0, 18.0), (18.2, 15.0), (18.5, 11.5)], color, w);
    seg(painter, rect, (12.0, 18.0), (12.0, 21.0), color, w);
}
pub fn speaker(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    line(painter, rect, &[(3.5, 9.5), (7.5, 9.5), (12.0, 5.5), (12.0, 18.5), (7.5, 14.5), (3.5, 14.5), (3.5, 9.5)], color, w);
    line(painter, rect, &[(15.5, 9.0), (17.5, 12.0), (15.5, 15.0)], color, w);
    line(painter, rect, &[(18.5, 6.5), (21.0, 12.0), (18.5, 17.5)], color, w);
}
pub fn check(painter: &Painter, rect: Rect, color: Color32) {
    line(painter, rect, &[(5.0, 12.5), (10.0, 17.5), (19.5, 6.5)], color, 2.0);
}
pub fn close(painter: &Painter, rect: Rect, color: Color32) {
    seg(painter, rect, (6.0, 6.0), (18.0, 18.0), color, 1.8);
    seg(painter, rect, (18.0, 6.0), (6.0, 18.0), color, 1.8);
}
pub fn minus(painter: &Painter, rect: Rect, color: Color32) {
    seg(painter, rect, (5.0, 12.0), (19.0, 12.0), color, 1.4);
}
pub fn maximize(painter: &Painter, rect: Rect, color: Color32) {
    rrect(painter, rect, 5.0, 5.0, 14.0, 14.0, 1.0, color, 1.4);
}
pub fn restore(painter: &Painter, rect: Rect, color: Color32) {
    rrect(painter, rect, 4.0, 7.0, 12.0, 12.0, 1.0, color, 1.4);
    line(painter, rect, &[(8.0, 4.5), (19.5, 4.5), (19.5, 16.0)], color, 1.4);
}
pub fn undo(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    line(painter, rect, &[(8.0, 6.0), (4.0, 10.0), (8.0, 14.0)], color, w);
    line(painter, rect, &[(4.0, 10.0), (15.0, 10.0), (19.5, 13.0), (19.5, 17.0), (16.0, 19.5), (10.5, 19.5)], color, w);
}
pub fn redo(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    line(painter, rect, &[(16.0, 6.0), (20.0, 10.0), (16.0, 14.0)], color, w);
    line(painter, rect, &[(20.0, 10.0), (9.0, 10.0), (4.5, 13.0), (4.5, 17.0), (8.0, 19.5), (13.5, 19.5)], color, w);
}
pub fn split(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    seg(painter, rect, (12.0, 4.0), (12.0, 20.0), color, w);
    circle(painter, rect, 6.0, 12.0, 3.0, color, w);
    circle(painter, rect, 18.0, 12.0, 3.0, color, w);
}
pub fn flag(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    seg(painter, rect, (6.0, 21.0), (6.0, 4.0), color, w);
    line(painter, rect, &[(6.0, 5.0), (18.0, 5.0), (15.5, 9.0), (18.0, 13.0), (6.0, 13.0)], color, w);
}
pub fn image(painter: &Painter, rect: Rect, color: Color32) {
    rrect(painter, rect, 3.0, 4.5, 18.0, 15.0, 2.0, color, 1.7);
    circle(painter, rect, 8.5, 9.5, 1.8, color, 1.6);
    line(painter, rect, &[(4.0, 17.5), (10.0, 12.0), (14.0, 15.5), (17.0, 13.0), (20.0, 16.0)], color, 1.6);
}
pub fn palette(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.6;
    line(painter, rect, &[(12.0, 3.5), (7.0, 5.5), (4.0, 10.0), (4.5, 15.0), (8.0, 19.0), (13.0, 20.0), (16.5, 17.5), (15.0, 14.5), (18.0, 12.0), (20.0, 10.0), (18.5, 6.0), (15.0, 4.0), (12.0, 3.5)], color, w);
    let s = rect.width().min(rect.height()) / 24.0;
    for (x, y) in [(8.5, 10.0), (12.0, 7.5), (15.8, 8.5), (10.5, 14.2)] {
        painter.circle_filled(p(rect, x, y), 1.2 * s, color);
    }
}
pub fn shield(painter: &Painter, rect: Rect, color: Color32) {
    line(painter, rect, &[(12.0, 3.0), (19.5, 6.0), (19.5, 11.5), (18.0, 16.0), (12.0, 21.0), (6.0, 16.0), (4.5, 11.5), (4.5, 6.0), (12.0, 3.0)], color, 1.6);
    line(painter, rect, &[(8.5, 12.0), (11.0, 14.5), (15.5, 9.5)], color, 1.6);
}
pub fn timer(painter: &Painter, rect: Rect, color: Color32) {
    circle(painter, rect, 12.0, 13.5, 7.5, color, 1.6);
    seg(painter, rect, (12.0, 13.5), (12.0, 9.0), color, 1.6);
    seg(painter, rect, (9.5, 3.5), (14.5, 3.5), color, 1.6);
    seg(painter, rect, (12.0, 3.5), (12.0, 6.0), color, 1.6);
}

pub fn copy(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.6;
    rrect(painter, rect, 8.5, 8.5, 20.0, 20.0, 2.5, color, w);
    rrect(painter, rect, 4.0, 4.0, 15.5, 15.5, 2.5, color, w);
}
pub fn waveform(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    seg(painter, rect, (4.0, 10.0), (4.0, 14.0), color, w);
    seg(painter, rect, (8.0, 6.0), (8.0, 18.0), color, w);
    seg(painter, rect, (12.0, 3.5), (12.0, 20.5), color, w);
    seg(painter, rect, (16.0, 7.5), (16.0, 16.5), color, w);
    seg(painter, rect, (20.0, 10.0), (20.0, 14.0), color, w);
}
pub fn magnet(painter: &Painter, rect: Rect, color: Color32) {
    let w = 1.7;
    line(painter, rect, &[(5.5, 4.0), (5.5, 13.0), (8.0, 18.5), (12.0, 20.5), (16.0, 18.5), (18.5, 13.0), (18.5, 4.0)], color, w);
    seg(painter, rect, (5.5, 4.0), (5.5, 7.5), color, w);
    seg(painter, rect, (18.5, 4.0), (18.5, 7.5), color, w);
}
