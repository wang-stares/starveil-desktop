use crate::ffmpeg::{command, ffmpeg_or_err};
use crate::model::*;
use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

/* ============================ 几何 / 缩放（与前端 TS 保持一致） ============================ */

#[inline]
fn clamp(v: f64, a: f64, b: f64) -> f64 {
    v.max(a).min(b)
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    if b <= a {
        return if x >= b { 1.0 } else { 0.0 };
    }
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn smootherstep(a: f64, b: f64, x: f64) -> f64 {
    if b <= a {
        return if x >= b { 1.0 } else { 0.0 };
    }
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn easing_params(easing: &str) -> (f64, f64, f64) {
    match easing {
        "snappy" => (0.27, 0.36, 0.36),
        "gentle" => (0.62, 0.82, 0.72),
        _ => (0.46, 0.62, 0.58),
    }
}

#[derive(Clone, Copy)]
struct ZoomSample {
    z: f64,
    fx: f64,
    fy: f64,
}

fn zoom_at_ext(t: f64, clicks: &[ClickEvent], style: &ZoomStyle, timeline_t: f64, duration: f64) -> ZoomSample {
    if !style.enabled {
        return ZoomSample { z: 1.0, fx: 0.5, fy: 0.5 };
    }
    // 缓慢推进：不依赖点击，按成片时间从 1.0× 推进到设定倍率，焦点保持在画面中心
    if style.mode == "push" {
        if duration <= 0.001 {
            return ZoomSample { z: 1.0, fx: 0.5, fy: 0.5 };
        }
        let p = clamp(timeline_t / duration, 0.0, 1.0);
        let k = smootherstep(0.0, 1.0, p);
        let peak = style.scale.max(1.02);
        return ZoomSample { z: 1.0 + (peak - 1.0) * k, fx: 0.5, fy: 0.5 };
    }
    let (zoom_in_d, zoom_out_d, pan_d) = easing_params(&style.easing);
    let mut enabled: Vec<&ClickEvent> = clicks.iter().filter(|c| c.enabled).collect();
    enabled.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    if enabled.is_empty() {
        return ZoomSample { z: 1.0, fx: 0.5, fy: 0.5 };
    }
    // 合并相邻点击为运镜会话
    let mut groups: Vec<Vec<&ClickEvent>> = Vec::new();
    let mut current: Vec<&ClickEvent> = Vec::new();
    for c in &enabled {
        if current.is_empty() {
            current.push(*c);
            continue;
        }
        let last = *current.last().unwrap();
        if c.t - last.t <= style.dwell + zoom_out_d * 0.55 {
            current.push(*c);
        } else {
            groups.push(std::mem::take(&mut current));
            current.push(*c);
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }
    for g in &groups {
        let first = g[0];
        let last = *g.last().unwrap();
        let start = first.t.max(0.0);
        let hold_end = last.t + style.dwell;
        let end = hold_end + zoom_out_d;
        if t < start || t > end {
            continue;
        }
        let zin = smootherstep(start, start + zoom_in_d, t);
        let zout = 1.0 - smootherstep(hold_end, end, t);
        let k = clamp(zin * zout, 0.0, 1.0);
        let z = 1.0 + (style.scale - 1.0) * k;
        let mut fx = clamp(g[0].x, 0.0, 1.0);
        let mut fy = clamp(g[0].y, 0.0, 1.0);
        for c in g.iter().skip(1) {
            let a = smootherstep(c.t - pan_d * 0.35, c.t + pan_d * 0.65, t);
            fx = fx + (clamp(c.x, 0.0, 1.0) - fx) * a;
            fy = fy + (clamp(c.y, 0.0, 1.0) - fy) * a;
        }
        // flow 模式：在连续点击之间平移时额外推进 0.08×，镜头更贴近内容；classic 保持克制
        let mut pan_boost = 0.0f64;
        if style.mode == "flow" {
            for c in g.iter().skip(1) {
                let a = smootherstep(c.t - pan_d * 0.35, c.t + pan_d * 0.65, t);
                if a > pan_boost {
                    pan_boost = a;
                }
            }
        }
        let effective = (z + 0.08 * pan_boost).min(3.2);
        return ZoomSample { z: effective, fx, fy };
    }
    ZoomSample { z: 1.0, fx: 0.5, fy: 0.5 }
}

/// 兼容旧调用与单元测试：不带时间线时长时 push 模式退回 1.0×。
#[allow(dead_code)]
fn zoom_at(t: f64, clicks: &[ClickEvent], style: &ZoomStyle) -> ZoomSample {
    zoom_at_ext(t, clicks, style, t, 0.0)
}

fn visible_rect(s: ZoomSample) -> (f64, f64, f64, f64) {
    let w = 1.0 / s.z;
    let h = 1.0 / s.z;
    let x = clamp(s.fx - w / 2.0, 0.0, 1.0 - w);
    let y = clamp(s.fy - h / 2.0, 0.0, 1.0 - h);
    (x, y, w, h)
}

/// 画布宽高：以 1080p 基准尺寸按所选高度档位等比缩放（与前端 src/lib/scene.ts、Android Geometry.kt 一致）。
/// 竖屏 9:16 选 1080p 得到 1080×1920，而不是 608×1080。
fn canvas_size(ratio: &str, height: u32) -> (u32, u32) {
    let (bw, bh) = match ratio {
        "9:16" => (1080.0f64, 1920.0f64),
        "1:1" => (1080.0, 1080.0),
        "4:3" => (1440.0, 1080.0),
        "3:4" => (1080.0, 1440.0),
        "21:9" => (2520.0, 1080.0),
        "2.39:1" => (2580.0, 1080.0),
        "1:2.39" => (1080.0, 2580.0),
        _ => (1920.0, 1080.0),
    };
    let k = height.max(240) as f64 / 1080.0;
    let even = |v: f64| -> u32 { (((v * k) / 2.0).round() as u32 * 2).max(16) };
    (even(bw), even(bh))
}

/// 某一段画面在成片里占多少帧（四舍五入到整帧）。
/// 输出帧率与录制端、前端滑杆保持一致：15–60 fps 无级调节
fn clamp_out_fps(fps: u32) -> u32 {
    fps.clamp(15, 60)
}

fn seg_out_frames(len: f64, fps: f64) -> u64 {
    (len.max(0.0) * fps).round() as u64
}

/// 每一段画面在成片时间轴上的起始时间（秒）。字幕、动画与画面都以这张表为准。
fn timeline_offsets(segments: &[Segment], fps: f64) -> Vec<f64> {
    let mut acc = 0.0f64;
    let mut out = Vec::with_capacity(segments.len());
    for s in segments {
        out.push(acc);
        acc += seg_out_frames(s.end - s.start, fps) as f64 / fps;
    }
    out
}

#[derive(Clone)]
struct Layout {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    shadow_blur: f64,
    shadow_offset_y: f64,
    shadow_alpha: f64,
    outer_x: f64,
    outer_y: f64,
    outer_w: f64,
    outer_h: f64,
    outer_radius: f64,
    frame: String,
    bar_height: f64,
    bezel: f64,
    min_side: f64,
}

fn compute_layout(cw: u32, ch: u32, scene: &Scene, src_aspect: f64) -> Layout {
    let wf = cw as f64;
    let hf = ch as f64;
    let min_side = wf.min(hf);
    let pad = scene.padding / 100.0 * min_side;
    let frame = scene.frame.as_str();
    let is_window = frame == "window-light" || frame == "window-dark";
    let is_browser = frame == "browser-light" || frame == "browser-dark";
    let is_bar_frame = is_window || is_browser;
    let is_phone = frame == "phone";
    let is_tablet = frame == "tablet";
    let bar_height = if is_bar_frame { min_side * 0.046 } else { 0.0 };
    let bezel = if is_phone {
        min_side * 0.024
    } else if is_tablet {
        min_side * 0.03
    } else {
        0.0
    };
    let inset_top = if is_bar_frame { bar_height } else { bezel };
    let inset_side = if is_bar_frame { 0.0 } else { bezel };
    let inset_bottom = if is_bar_frame { 0.0 } else { bezel };
    let box_x = pad + inset_side;
    let box_y = pad + inset_top;
    let box_w = (wf - pad * 2.0 - inset_side * 2.0).max(1.0);
    let box_h = (hf - pad * 2.0 - inset_top - inset_bottom).max(1.0);
    let mut c_w = box_w;
    let mut c_h = c_w / src_aspect.max(0.01);
    if c_h > box_h {
        c_h = box_h;
        c_w = c_h * src_aspect.max(0.01);
    }
    let x = box_x + (box_w - c_w) / 2.0;
    let y = box_y + (box_h - c_h) / 2.0;
    let radius = (scene.radius / 100.0) * c_w.min(c_h);
    let (outer_x, outer_y, outer_w, outer_h, outer_radius) = if is_bar_frame {
        let oh = c_h + bar_height;
        (x, y - bar_height, c_w, oh, (radius + min_side * 0.006).min(c_w.min(oh) / 2.0))
    } else if bezel > 0.0 {
        let ow = c_w + bezel * 2.0;
        let oh = c_h + bezel * 2.0;
        (x - bezel, y - bezel, ow, oh, (radius + bezel * 1.6).min(ow.min(oh) / 2.0))
    } else {
        (x, y, c_w, c_h, radius)
    };
    let strength = scene.shadow / 100.0;
    Layout {
        x,
        y,
        w: c_w,
        h: c_h,
        radius,
        shadow_blur: strength * min_side * 0.075,
        shadow_offset_y: strength * min_side * 0.028,
        shadow_alpha: strength * 0.62,
        outer_x,
        outer_y,
        outer_w,
        outer_h,
        outer_radius,
        frame: scene.frame.clone(),
        bar_height,
        bezel,
        min_side,
    }
}

fn hex_rgb(s: &str) -> [u8; 3] {
    let h = s.trim().trim_start_matches('#');
    let full = if h.len() == 3 {
        h.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        h.to_string()
    };
    let n = u32::from_str_radix(&full.chars().take(6).collect::<String>(), 16).unwrap_or(0xFFFFFF);
    [((n >> 16) & 255) as u8, ((n >> 8) & 255) as u8, (n & 255) as u8]
}

/* ============================ 背景 ============================ */

fn apply_background_image(out: &mut [u8], w: u32, h: u32, dir: &std::path::Path, file_name: &str) {
    if file_name.trim().is_empty() {
        return;
    }
    let path = dir.join(file_name);
    let img = match image::open(&path) {
        Ok(im) => im.to_rgb8(),
        Err(_) => return,
    };
    let (iw, ih) = img.dimensions();
    if iw == 0 || ih == 0 {
        return;
    }
    // cover：等比铺满画布并居中裁切，与前端 drawBackground 的 cover 规则一致
    let scale = (w as f64 / iw as f64).max(h as f64 / ih as f64);
    let crop_w = ((w as f64 / scale).round() as u32).clamp(1, iw);
    let crop_h = ((h as f64 / scale).round() as u32).clamp(1, ih);
    let crop_x = (iw - crop_w) / 2;
    let crop_y = (ih - crop_h) / 2;
    let cropped = image::imageops::crop_imm(&img, crop_x, crop_y, crop_w, crop_h).to_image();
    let resized = image::imageops::resize(&cropped, w, h, image::imageops::FilterType::Triangle);
    let raw = resized.as_raw();
    if raw.len() == out.len() {
        out.copy_from_slice(raw);
    }
}

fn build_background(w: u32, h: u32, scene: &Scene, dir: Option<&std::path::Path>) -> Vec<u8> {
    let (wf, hf) = (w as f64, h as f64);
    let c0 = hex_rgb(&scene.bg_from);
    let c1 = hex_rgb(&scene.bg_to);
    let rad = (scene.bg_angle - 90.0).to_radians();
    let dx = rad.cos();
    let dy = rad.sin();
    let half = wf.max(hf) * 0.62;
    let cx = wf / 2.0;
    let cy = hf / 2.0;
    let max_side = wf.max(hf);
    // 紫星光晕
    let gx = wf * 0.78;
    let gy = hf * 0.16;
    let gr = max_side * 0.55;
    // 月银余辉
    let mx = wf * 0.08;
    let my = hf * 0.96;
    let mr = max_side * 0.42;

    let mut out = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        let py = y as f64 + 0.5;
        for x in 0..w {
            let px = x as f64 + 0.5;
            let t = clamp(((px - cx) * dx + (py - cy) * dy) / (2.0 * half) + 0.5, 0.0, 1.0);
            let mut r = c0[0] as f64 + (c1[0] as f64 - c0[0] as f64) * t;
            let mut g = c0[1] as f64 + (c1[1] as f64 - c0[1] as f64) * t;
            let mut b = c0[2] as f64 + (c1[2] as f64 - c0[2] as f64) * t;

            let d = ((px - gx).powi(2) + (py - gy).powi(2)).sqrt();
            if d < gr {
                let k = 1.0 - d / gr;
                let a = if k > 0.5 { 0.16 + (0.04 - 0.16) * ((k - 0.5) / 0.5) } else { 0.04 * (k / 0.5) };
                r = r * (1.0 - a) + 46.0 * a;
                g = g * (1.0 - a) + 107.0 * a;
                b = b * (1.0 - a) + 255.0 * a;
            }
            let dm = ((px - mx).powi(2) + (py - my).powi(2)).sqrt();
            if dm < mr {
                let a = 0.08 * (1.0 - dm / mr).powi(2);
                r = r * (1.0 - a) + 207.0 * a;
                g = g * (1.0 - a) + 224.0 * a;
                b = b * (1.0 - a) + 255.0 * a;
            }
            let i = ((y * w + x) * 3) as usize;
            out[i] = r.round().clamp(0.0, 255.0) as u8;
            out[i + 1] = g.round().clamp(0.0, 255.0) as u8;
            out[i + 2] = b.round().clamp(0.0, 255.0) as u8;
        }
    }
    if let Some(d) = dir {
        apply_background_image(&mut out, w, h, d, &scene.bg_image);
    }
    out
}

/* ============================ 像素混合工具 ============================ */

#[inline]
fn blend_px(canvas: &mut [u8], i: usize, r: f32, g: f32, b: f32, a: f32) {
    if a <= 0.001 {
        return;
    }
    let a = a.min(1.0);
    let ia = 1.0 - a;
    canvas[i] = (canvas[i] as f32 * ia + r * a) as u8;
    canvas[i + 1] = (canvas[i + 1] as f32 * ia + g * a) as u8;
    canvas[i + 2] = (canvas[i + 2] as f32 * ia + b * a) as u8;
}

#[inline]
fn rrect_dist(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    let hx = (w / 2.0 - r).max(0.0);
    let hy = (h / 2.0 - r).max(0.0);
    let dx = (px - cx).abs() - hx;
    let dy = (py - cy).abs() - hy;
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - r
}

fn draw_shadow(canvas: &mut [u8], cw: u32, ch: u32, l: &Layout) {
    if l.shadow_alpha <= 0.004 {
        return;
    }
    let blur = l.shadow_blur.max(1.0);
    let ext = blur * 1.75;
    let x0 = (l.outer_x - ext).floor().max(0.0) as u32;
    let x1 = ((l.outer_x + l.outer_w + ext).ceil()).min(cw as f64).max(0.0) as u32;
    let y0 = (l.outer_y + l.shadow_offset_y - ext).floor().max(0.0) as u32;
    let y1 = ((l.outer_y + l.outer_h + l.shadow_offset_y + ext).ceil()).min(ch as f64).max(0.0) as u32;
    let ex = ext as f32;
    let (lx, ly, lw, lh, lr) = (
        l.outer_x as f32,
        (l.outer_y + l.shadow_offset_y) as f32,
        l.outer_w as f32,
        l.outer_h as f32,
        l.outer_radius as f32,
    );
    let base_alpha = l.shadow_alpha as f32;
    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        let row = (py * cw) as usize * 3;
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let d = rrect_dist(fx, fy, lx, ly, lw, lh, lr);
            if d >= ex {
                continue;
            }
            let s = (1.0 - d / ex).clamp(0.0, 1.0);
            let a = base_alpha * s * s * (3.0 - 2.0 * s);
            if a > 0.002 {
                blend_px(canvas, row + px as usize * 3, 2.0, 1.0, 8.0, a);
            }
        }
    }
}

/// 在任意圆角矩形内裁剪绘制，回调返回 (r,g,b,a)。
#[allow(clippy::too_many_arguments)]
fn draw_rrect<F: Fn(f32, f32) -> (f32, f32, f32, f32)>(
    canvas: &mut [u8],
    cw: u32,
    ch: u32,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    rr: f32,
    alpha_at: F,
) {
    let x0 = rx.floor().max(0.0) as u32;
    let x1 = (rx + rw).ceil().min(cw as f32 - 1.0).max(0.0) as u32;
    let y0 = ry.floor().max(0.0) as u32;
    let y1 = (ry + rh).ceil().min(ch as f32 - 1.0).max(0.0) as u32;
    for py in y0..=y1 {
        let fy = py as f32 + 0.5;
        let row = (py * cw) as usize * 3;
        for px in x0..=x1 {
            let fx = px as f32 + 0.5;
            let clip = (0.5 - rrect_dist(fx, fy, rx, ry, rw, rh, rr)).clamp(0.0, 1.0);
            if clip <= 0.0 {
                continue;
            }
            let (r, g, b, a) = alpha_at(fx, fy);
            if a > 0.001 {
                blend_px(canvas, row + px as usize * 3, r, g, b, a * clip);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_disc(canvas: &mut [u8], cw: u32, ch: u32, cx: f32, cy: f32, radius: f32, rgb: (f32, f32, f32), alpha: f32) {
    let ext = radius + 1.0;
    let x0 = (cx - ext).floor().max(0.0) as u32;
    let x1 = (cx + ext).ceil().min(cw as f32 - 1.0).max(0.0) as u32;
    let y0 = (cy - ext).floor().max(0.0) as u32;
    let y1 = (cy + ext).ceil().min(ch as f32 - 1.0).max(0.0) as u32;
    for py in y0..=y1 {
        let fy = py as f32 + 0.5;
        let row = (py * cw) as usize * 3;
        for px in x0..=x1 {
            let fx = px as f32 + 0.5;
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let cov = (0.5 + radius - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_px(canvas, row + px as usize * 3, rgb.0, rgb.1, rgb.2, alpha * cov);
            }
        }
    }
}

/// 在画面圆角矩形内裁剪绘制，回调返回 (r,g,b,a)。
/// 在画面圆角矩形内裁剪绘制，回调返回 (r,g,b,a)。
#[allow(clippy::too_many_arguments)]
fn draw_clipped<F: Fn(f32, f32) -> (f32, f32, f32, f32)>(
    canvas: &mut [u8],
    cw: u32,
    ch: u32,
    l: &Layout,
    bx0: f32,
    by0: f32,
    bx1: f32,
    by1: f32,
    alpha_at: F,
) {
    let x0 = bx0.floor().max(0.0) as u32;
    let x1 = bx1.ceil().min(cw as f32 - 1.0).max(0.0) as u32;
    let y0 = by0.floor().max(0.0) as u32;
    let y1 = by1.ceil().min(ch as f32 - 1.0).max(0.0) as u32;
    let (lx, ly, lw, lh, lr) = (l.x as f32, l.y as f32, l.w as f32, l.h as f32, l.radius as f32);
    for py in y0..=y1 {
        let fy = py as f32 + 0.5;
        let row = (py * cw) as usize * 3;
        for px in x0..=x1 {
            let fx = px as f32 + 0.5;
            let clip = (0.5 - rrect_dist(fx, fy, lx, ly, lw, lh, lr)).clamp(0.0, 1.0);
            if clip <= 0.0 {
                continue;
            }
            let (r, g, b, a) = alpha_at(fx, fy);
            if a > 0.001 {
                blend_px(canvas, row + px as usize * 3, r, g, b, a * clip);
            }
        }
    }
}

/* ============================ 场景外框 ============================ */

#[inline]
fn hash_noise(x: u32, y: u32, seed: i64) -> f32 {
    let mut h = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (seed as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    ((h & 0xFFFF) as f32 / 32767.5) - 1.0
}

fn draw_frame_back(canvas: &mut [u8], cw: u32, ch: u32, l: &Layout) {
    let f = l.frame.as_str();
    if f == "none" {
        return;
    }
    let body: (f32, f32, f32) = match f {
        "window-light" => (242.0, 244.0, 249.0),
        "window-dark" => (29.0, 32.0, 43.0),
        "browser-light" => (233.0, 237.0, 245.0),
        "browser-dark" => (32.0, 36.0, 49.0),
        _ => (17.0, 19.0, 24.0),
    };
    let (ox, oy, ow, oh, orr) = (
        l.outer_x as f32,
        l.outer_y as f32,
        l.outer_w as f32,
        l.outer_h as f32,
        l.outer_radius as f32,
    );
    draw_rrect(canvas, cw, ch, ox, oy, ow, oh, orr, |_, _| (body.0, body.1, body.2, 1.0));

    if f == "phone" || f == "tablet" {
        let stroke = ((l.min_side * 0.002) as f32).max(1.0);
        draw_rrect(canvas, cw, ch, ox, oy, ow, oh, orr, |fx, fy| {
            let d = rrect_dist(fx, fy, ox, oy, ow, oh, orr);
            let band = (stroke * 0.5 + 0.5 - (d + stroke * 0.5).abs()).clamp(0.0, 1.0);
            (255.0, 255.0, 255.0, 0.14 * band)
        });
    }

    let bar = l.bar_height as f32;
    if bar > 0.0 {
        let cy = oy + bar * 0.5;
        let dr = ((l.min_side as f32) * 0.0062).max(2.0);
        let gap = (dr * 2.6).max((l.min_side as f32) * 0.018);
        let start_x = ox + bar * 0.62 + dr;
        let dots = [(255.0, 95.0, 87.0), (254.0, 188.0, 46.0), (40.0, 200.0, 64.0)];
        let ring_w = ((l.min_side as f32) * 0.0007).max(0.6);
        for (i, col) in dots.iter().enumerate() {
            let cx = start_x + i as f32 * gap;
            draw_disc(canvas, cw, ch, cx, cy, dr + ring_w, (0.0, 0.0, 0.0), 0.16);
            draw_disc(canvas, cw, ch, cx, cy, dr, *col, 1.0);
        }
        if f.starts_with("browser") {
            let light = f == "browser-light";
            let ax = ox + ow * 0.2;
            let aw = ow * 0.6;
            let ah = bar * 0.56;
            let ay = oy + bar * 0.22;
            let fill = if light { (255.0, 255.0, 255.0) } else { (20.0, 23.0, 34.0) };
            draw_rrect(canvas, cw, ch, ax, ay, aw, ah, ah * 0.5, |_, _| (fill.0, fill.1, fill.2, 1.0));
            // 地址栏细描边
            let sw = ((l.min_side * 0.001) as f32).max(1.0);
            let edge = if light { (20.0, 30.0, 50.0, 0.10) } else { (255.0, 255.0, 255.0, 0.08) };
            draw_rrect(canvas, cw, ch, ax, ay, aw, ah, ah * 0.5, |fx, fy| {
                let d = rrect_dist(fx, fy, ax, ay, aw, ah, ah * 0.5);
                let band = (sw * 0.5 + 0.5 - (d + sw * 0.5).abs()).clamp(0.0, 1.0);
                (edge.0, edge.1, edge.2, edge.3 * band)
            });
            let dot = if light { (166.0, 178.0, 198.0) } else { (91.0, 102.0, 122.0) };
            draw_disc(canvas, cw, ch, ax + ah * 0.58, ay + ah * 0.5, ah * 0.13, dot, 1.0);
        }
    }
    if f == "tablet" {
        let portrait = l.w <= l.h;
        let cx = if portrait { l.x + l.w / 2.0 } else { l.x - l.bezel / 2.0 } as f32;
        let cy = if portrait { l.y - l.bezel / 2.0 } else { l.y + l.h / 2.0 } as f32;
        let cr = ((l.bezel as f32) * 0.3).max(1.5);
        draw_disc(canvas, cw, ch, cx, cy, cr, (38.0, 43.0, 56.0), 1.0);
        draw_disc(canvas, cw, ch, cx, cy, cr * 0.45, (12.0, 18.0, 32.0), 1.0);
    }
}

fn draw_frame_front(canvas: &mut [u8], cw: u32, ch: u32, l: &Layout) {
    if l.frame != "phone" {
        return;
    }
    let (cxf, cyf, cwf, chf) = (l.x as f32, l.y as f32, l.w as f32, l.h as f32);
    let portrait = l.w <= l.h;
    let margin = cwf.min(chf) * 0.02;
    let (px, py, pw, ph) = if portrait {
        let pw = cwf * 0.25;
        let ph = (cwf * 0.07).min(chf * 0.045).max(6.0);
        (cxf + (cwf - pw) / 2.0, cyf + margin, pw, ph)
    } else {
        let ph = chf * 0.25;
        let pw = (chf * 0.07).min(cwf * 0.045).max(6.0);
        (cxf + margin, cyf + (chf - ph) / 2.0, pw, ph)
    };
    let pr = pw.min(ph) * 0.5;
    draw_rrect(canvas, cw, ch, px, py, pw, ph, pr, |_, _| (5.0, 6.0, 8.0, 1.0));
    let m = pw.min(ph);
    draw_disc(canvas, cw, ch, px + pw - m * 0.62, py + ph * 0.5, m * 0.16, (54.0, 72.0, 110.0), 0.5);
    let hh = (cwf.min(chf) * 0.005).max(2.0);
    let hw = (cwf * 0.34).min(cwf - margin * 2.0);
    let hx = cxf + (cwf - hw) / 2.0;
    let hy = cyf + chf - margin - hh;
    draw_rrect(canvas, cw, ch, hx, hy, hw, hh, hh * 0.5, |_, _| (255.0, 255.0, 255.0, 0.62));
}

/* ============================ 字幕 ============================ */

struct FontSet {
    bold: Option<Font>,
    regular: Option<Font>,
}

fn load_font(paths: &[&str]) -> Option<Font> {
    for p in paths {
        if let Ok(bytes) = std::fs::read(p) {
            if let Ok(f) = Font::from_bytes(bytes, FontSettings { collection_index: 0, scale: 40.0, ..Default::default() }) {
                return Some(f);
            }
        }
    }
    None
}

impl FontSet {
    fn load() -> Self {
        let fonts_dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let bold_paths = [
            format!("{fonts_dir}\\Fonts\\msyhbd.ttc"),
            format!("{fonts_dir}\\Fonts\\msyhbd.ttf"),
            format!("{fonts_dir}\\Fonts\\simhei.ttf"),
        ];
        let reg_paths = [
            format!("{fonts_dir}\\Fonts\\msyh.ttc"),
            format!("{fonts_dir}\\Fonts\\msyh.ttf"),
            format!("{fonts_dir}\\Fonts\\simhei.ttf"),
            format!("{fonts_dir}\\Fonts\\simsun.ttc"),
        ];
        let bp: Vec<&str> = bold_paths.iter().map(|s| s.as_str()).collect();
        let rp: Vec<&str> = reg_paths.iter().map(|s| s.as_str()).collect();
        Self { bold: load_font(&bp), regular: load_font(&rp) }
    }

    fn measure(&self, bold: bool, text: &str, px: f32) -> f32 {
        let font = if bold { self.bold.as_ref() } else { self.regular.as_ref() };
        match font {
            Some(f) => text.chars().map(|ch| f.metrics(ch, px).advance_width).sum(),
            None => text.chars().count() as f32 * px,
        }
    }
}

struct CaptionLayer {
    box_w: f32,
    box_h: f32,
    lw: usize,
    lh: usize,
    /// 预乘 alpha 的 RGBA f32 图层，四周各留 PAD 像素
    data: Vec<f32>,
}

const CAP_PAD: usize = 6;

#[inline]
fn layer_blend(layer: &mut [f32], lw: usize, x: i32, y: i32, r: f32, g: f32, b: f32, a: f32) {
    if a <= 0.0 || x < 0 || y < 0 {
        return;
    }
    let (ux, uy) = (x as usize, y as usize);
    if ux >= lw || uy >= layer.len() / (lw * 4) {
        return;
    }
    let i = (uy * lw + ux) * 4;
    let ia = 1.0 - a;
    layer[i] = r * a + layer[i] * ia;
    layer[i + 1] = g * a + layer[i + 1] * ia;
    layer[i + 2] = b * a + layer[i + 2] * ia;
    layer[i + 3] = a + layer[i + 3] * ia;
}

#[allow(clippy::too_many_arguments)]
fn draw_text_to_layer(
    layer: &mut [f32],
    lw: usize,
    _lh: usize,
    text: &str,
    font: &Font,
    px: f32,
    center_x: f32,
    baseline_y: f32,
    color: [f32; 3],
    alpha: f32,
    max_width: f32,
) {
    if text.is_empty() {
        return;
    }
    let mut width: f32 = text.chars().map(|ch| font.metrics(ch, px).advance_width).sum();
    let mut px_eff = px;
    if width > max_width && width > 0.0 {
        px_eff = px * (max_width / width);
        width = text.chars().map(|ch| font.metrics(ch, px_eff).advance_width).sum();
    }
    let mut pen_x = center_x - width / 2.0;
    for ch in text.chars() {
        let (m, bitmap) = font.rasterize(ch, px_eff);
        let gx = pen_x + m.xmin as f32;
        let gy = baseline_y - (m.ymin as f32 + m.height as f32);
        for row in 0..m.height {
            for col in 0..m.width {
                let cov = bitmap[row * m.width + col] as f32 / 255.0;
                if cov > 0.002 {
                    let px_i = (gx + col as f32).round() as i32;
                    let py_i = (gy + row as f32).round() as i32;
                    let a = cov * alpha;
                    layer_blend(layer, lw, lw as i32 - lw as i32 + px_i, py_i, color[0], color[1], color[2], a);
                }
            }
        }
        pen_x += m.advance_width;
    }
}

#[allow(non_snake_case)]
fn build_caption_layer(W: f64, H: f64, text: &str, text2: Option<&str>, scene: &Scene, fonts: &FontSet) -> CaptionLayer {
    let fs = ((H * (scene.caption_size / 100.0)).round() as f32).max(10.0);
    let fs2 = (fs * 0.68).round().max(7.0);
    let has2 = text2.map(|t| !t.trim().is_empty()).unwrap_or(false);
    let t2 = text2.unwrap_or("");
    let w1 = fonts.measure(true, text, fs);
    let w2 = if has2 { fonts.measure(false, t2, fs2) } else { 0.0 };
    let pad_x = fs * 0.55;
    let pad_y = fs * 0.30;
    let line_h1 = fs * 1.22;
    let line_h2 = fs2 * 1.35;
    let box_w = ((W * 0.92).min((w1.max(w2) + pad_x * 2.0) as f64)).max(4.0) as f32;
    let box_h = (pad_y * 2.0 + line_h1 + if has2 { line_h2 * 0.92 } else { 0.0 }).max(4.0) as f32;
    let lw = box_w.ceil() as usize + CAP_PAD * 2;
    let lh = box_h.ceil() as usize + CAP_PAD * 2;
    let box_wf = box_w;
    let box_hf = box_h;
    let mut layer = vec![0f32; lw * lh * 4];

    let bg_alpha = clamp((scene.caption_bg) / 100.0, 0.0, 1.0) as f32;
    let radius = fs * 0.26;
    let lw_stroke = ((H * 0.0014) as f32).max(1.0);
    // 底框
    {
        let bx = CAP_PAD as f32;
        let by = CAP_PAD as f32;
        for py in 0..lh {
            for px in 0..lw {
                let fx = px as f32 + 0.5 - bx;
                let fy = py as f32 + 0.5 - by;
                let d = rrect_dist(fx, fy, 0.0, 0.0, box_wf, box_hf, radius);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                if bg_alpha > 0.005 {
                    layer_blend(&mut layer, lw, px as i32, py as i32, 9.0 / 255.0, 7.0 / 255.0, 18.0 / 255.0, bg_alpha * cov);
                }
                // 玻璃描边
                let band = (lw_stroke / 2.0 + 0.5 - (d + lw_stroke / 2.0).abs()).clamp(0.0, 1.0);
                if band > 0.0 {
                    layer_blend(&mut layer, lw, px as i32, py as i32, 1.0, 1.0, 1.0, 0.08 * band * cov);
                }
            }
        }
    }

    let color = hex_rgb(&scene.caption_color);
    let col = [color[0] as f32 / 255.0, color[1] as f32 / 255.0, color[2] as f32 / 255.0];
    let max_w = (W * 0.88) as f32;
    let center_x = CAP_PAD as f32 + box_wf / 2.0;
    if let Some(font) = fonts.bold.as_ref() {
        let baseline1 = CAP_PAD as f32 + pad_y + line_h1 * 0.46 + fs * 0.36;
        draw_text_to_layer(&mut layer, lw, lh, text, font, fs, center_x, baseline1, col, 1.0, max_w);
    }
    if has2 {
        if let Some(font) = fonts.regular.as_ref() {
            let baseline2 = CAP_PAD as f32 + pad_y + line_h1 + line_h2 * 0.42 + fs2 * 0.36;
            draw_text_to_layer(&mut layer, lw, lh, t2, font, fs2, center_x, baseline2, col, 0.82, max_w);
        }
    }
    CaptionLayer { box_w, box_h, lw, lh, data: layer }
}

/* ============================ 调色（与预览端一致的亮度/对比度/饱和度/色相顺序） ============================ */

#[derive(Debug, Clone, Copy)]
struct ColorGrade {
    bf: f32,
    cf: f32,
    sat: f32,
    hue_cos: f32,
    hue_sin: f32,
    active: bool,
}

impl ColorGrade {
    fn from_scene(scene: &Scene) -> Self {
        let b = clamp(scene.brightness, -100.0, 100.0) / 100.0;
        let c = clamp(scene.contrast, -100.0, 100.0) / 100.0;
        let s = clamp(scene.saturation, -100.0, 100.0) / 100.0;
        let h = clamp(scene.hue, -180.0, 180.0).to_radians() as f32;
        Self {
            bf: (1.0 + b) as f32,
            cf: (1.0 + c) as f32,
            sat: (1.0 + s) as f32,
            hue_cos: h.cos(),
            hue_sin: h.sin(),
            active: b != 0.0 || c != 0.0 || s != 0.0 || h != 0.0,
        }
    }

    #[inline]
    fn apply(&self, r: f32, g: f32, b: f32) -> (f32, f32, f32) {
        if !self.active {
            return (r, g, b);
        }
        // 1) 亮度（0..255 域直接乘系数）
        let mut rr = r * self.bf;
        let mut gg = g * self.bf;
        let mut bb = b * self.bf;
        // 2) 对比度（围绕 127.5 拉伸）
        let mid = 127.5f32;
        rr = (rr - mid) * self.cf + mid;
        gg = (gg - mid) * self.cf + mid;
        bb = (bb - mid) * self.cf + mid;
        // 3) 饱和度（CSS 同款亮度系数）
        let s = self.sat;
        let nr = (0.213 + 0.787 * s) * rr + (0.715 - 0.715 * s) * gg + (0.072 - 0.072 * s) * bb;
        let ng = (0.213 - 0.213 * s) * rr + (0.715 + 0.285 * s) * gg + (0.072 - 0.072 * s) * bb;
        let nb = (0.213 - 0.213 * s) * rr + (0.715 - 0.715 * s) * gg + (0.072 + 0.928 * s) * bb;
        // 4) 色相旋转（CSS hue-rotate 同款矩阵）
        let (cos, sin) = (self.hue_cos, self.hue_sin);
        let hr = (0.213 + cos * 0.787 - sin * 0.213) * nr
            + (0.715 - cos * 0.715 - sin * 0.715) * ng
            + (0.072 - cos * 0.072 + sin * 0.928) * nb;
        let hg = (0.213 - cos * 0.213 + sin * 0.143) * nr
            + (0.715 + cos * 0.285 + sin * 0.140) * ng
            + (0.072 - cos * 0.072 - sin * 0.283) * nb;
        let hb = (0.213 - cos * 0.213 - sin * 0.787) * nr
            + (0.715 - cos * 0.715 + sin * 0.715) * ng
            + (0.072 + cos * 0.928 + sin * 0.072) * nb;
        (hr.clamp(0.0, 255.0), hg.clamp(0.0, 255.0), hb.clamp(0.0, 255.0))
    }
}

/* ============================ 合成一帧 ============================ */

struct Composer {
    w: u32,
    h: u32,
    /// 背景 + 阴影已经预先合成好，每帧直接克隆，省掉逐帧重画阴影
    base: Vec<u8>,
    layout: Layout,
    scene: Scene,
    zoom: ZoomStyle,
    clicks: Vec<ClickEvent>,
    captions: Vec<Caption>,
    src_w: u32,
    src_h: u32,
    fonts: FontSet,
    cap_cache: HashMap<String, CaptionLayer>,
    duration: f64,
}

impl Composer {
    #[allow(clippy::too_many_arguments)]
    fn render(&mut self, src_t: f64, timeline_t: f64, src: Option<&[u8]>) -> Vec<u8> {
        let (w, h) = (self.w, self.h);
        let mut canvas = self.base.clone();
        let l = &self.layout;

        // ---------- 画面 ----------
        let (sw, sh) = if src.is_some() && self.src_w > 0 && self.src_h > 0 {
            (self.src_w, self.src_h)
        } else {
            (self.src_w.max(16), self.src_h.max(16))
        };
        let src_aspect = sw as f64 / sh.max(1) as f64;
        let sample = zoom_at_ext(src_t, &self.clicks, &self.zoom, timeline_t, self.duration);
        let (vx, vy, vw, vh) = visible_rect(sample);
        let grade = ColorGrade::from_scene(&self.scene);
        let vig = clamp(self.scene.vignette / 100.0, 0.0, 1.0) * 0.72;
        let grain = clamp(self.scene.grain / 100.0, 0.0, 1.0) as f32;
        let spot_strength = clamp(self.scene.spotlight / 100.0, 0.0, 1.0);
        let frame_seed = (timeline_t * 1000.0).round() as i64;
        let mut spot: Option<(f32, f32, f64)> = None;
        if spot_strength > 0.0 {
            let mut best: Option<(&ClickEvent, f64)> = None;
            for c in &self.clicks {
                if !c.enabled {
                    continue;
                }
                let dt = src_t - c.t;
                if !(0.0..=1.2).contains(&dt) {
                    continue;
                }
                if best.map_or(true, |(bc, _)| c.t > bc.t) {
                    best = Some((c, dt));
                }
            }
            if let Some((c, dt)) = best {
                let fade = smoothstep(0.0, 0.12, dt) * (1.0 - smoothstep(0.75, 1.2, dt));
                if fade > 0.002 {
                    let nx = ((c.x - vx) / vw.max(1e-4)) as f32;
                    let ny = ((c.y - vy) / vh.max(1e-4)) as f32;
                    if (-0.25..=1.25).contains(&nx) && (-0.25..=1.25).contains(&ny) {
                        spot = Some((nx, ny, fade));
                    }
                }
            }
        }

        if let Some(src) = src {
            if src.len() >= (sw * sh * 3) as usize {
                let sx0 = ((vx * sw as f64).round() as i64).clamp(0, sw as i64 - 1) as u32;
                let sy0 = ((vy * sh as f64).round() as i64).clamp(0, sh as i64 - 1) as u32;
                let cw_src = ((vw * sw as f64).round() as u32).max(1).min(sw - sx0);
                let ch_src = ((vh * sh as f64).round() as u32).max(1).min(sh - sy0);
                let row_bytes = (cw_src * 3) as usize;
                let mut crop = image::RgbImage::new(cw_src, ch_src);
                let dst = crop.as_mut();
                for row in 0..ch_src as usize {
                    let s0 = (((sy0 as usize + row) * sw as usize) + sx0 as usize) * 3;
                    let d0 = row * row_bytes;
                    dst[d0..d0 + row_bytes].copy_from_slice(&src[s0..s0 + row_bytes]);
                }
                let out_w = (l.w.round() as u32).max(2);
                let out_h = (l.h.round() as u32).max(2);
                let mut resized = image::imageops::resize(&crop, out_w, out_h, image::imageops::FilterType::CatmullRom);
                if self.scene.flip_h {
                    resized = image::imageops::flip_horizontal(&resized);
                }
                if self.scene.flip_v {
                    resized = image::imageops::flip_vertical(&resized);
                }
                let rbuf = resized.as_raw();
                let ox = l.x.round() as i32;
                let oy = l.y.round() as i32;
                let (lx, ly, lwf, lhf, lr) = (l.x as f32, l.y as f32, l.w as f32, l.h as f32, l.radius as f32);
                for row in 0..out_h {
                    let cy = oy + row as i32;
                    if cy < 0 || cy >= h as i32 {
                        continue;
                    }
                    let fy = cy as f32 + 0.5;
                    for col in 0..out_w {
                        let cx = ox + col as i32;
                        if cx < 0 || cx >= w as i32 {
                            continue;
                        }
                        let fx = cx as f32 + 0.5;
                        let d = rrect_dist(fx, fy, lx, ly, lwf, lhf, lr);
                        if d > 0.5 {
                            continue;
                        }
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        let si = ((row * out_w + col) * 3) as usize;
                        let di = ((cy as u32 * w + cx as u32) * 3) as usize;
                        let mut rf = rbuf[si] as f32;
                        let mut gf = rbuf[si + 1] as f32;
                        let mut bf = rbuf[si + 2] as f32;
                        if grade.active {
                            let (gr, gg, gb) = grade.apply(rf, gf, bf);
                            rf = gr;
                            gf = gg;
                            bf = gb;
                        }
                        if vig > 0.0 || grain > 0.0 || spot.is_some() {
                            let mut mul = 1.0f32;
                            if vig > 0.0 {
                                let nx = ((fx - (lx + lwf * 0.5)) / (lwf * 0.5).max(1.0)) as f64;
                                let ny = ((fy - (ly + lhf * 0.5)) / (lhf * 0.5).max(1.0)) as f64;
                                let rr = (nx * nx + ny * ny).sqrt();
                                let k = smoothstep(0.35, 1.25, rr) * vig * 0.72;
                                mul *= (1.0 - k) as f32;
                            }
                            if let Some((snx, sny, sfade)) = spot {
                                let sx = lx + snx * lwf;
                                let sy = ly + sny * lhf;
                                let dist = ((fx - sx).powi(2) + (fy - sy).powi(2)).sqrt() as f64;
                                let radius = (lwf.min(lhf) * 0.34) as f64;
                                let k = smoothstep(radius, radius * 2.0, dist) * spot_strength * 0.68 * sfade;
                                mul *= (1.0 - k as f32).clamp(0.0, 1.0);
                            }
                            rf = (rf * mul).clamp(0.0, 255.0);
                            gf = (gf * mul).clamp(0.0, 255.0);
                            bf = (bf * mul).clamp(0.0, 255.0);
                            if grain > 0.0 {
                                let n = hash_noise(cx as u32, cy as u32, frame_seed);
                                let delta = n * grain * 22.0;
                                rf = (rf + delta).clamp(0.0, 255.0);
                                gf = (gf + delta).clamp(0.0, 255.0);
                                bf = (bf + delta).clamp(0.0, 255.0);
                            }
                        }
                        if cov >= 0.999 {
                            canvas[di] = rf as u8;
                            canvas[di + 1] = gf as u8;
                            canvas[di + 2] = bf as u8;
                        } else {
                            let ia = 1.0 - cov;
                            canvas[di] = (canvas[di] as f32 * ia + rf * cov) as u8;
                            canvas[di + 1] = (canvas[di + 1] as f32 * ia + gf * cov) as u8;
                            canvas[di + 2] = (canvas[di + 2] as f32 * ia + bf * cov) as u8;
                        }
                    }
                }
                // ---------- 玻璃描边 ----------
                let stroke = ((w as f64 * 0.0012) as f32).max(1.0);
                let x0 = (l.x - 2.0).floor().max(0.0) as u32;
                let x1 = (l.x + l.w + 2.0).ceil().min(w as f64).max(0.0) as u32;
                let y0 = (l.y - 2.0).floor().max(0.0) as u32;
                let y1 = (l.y + l.h + 2.0).ceil().min(h as f64).max(0.0) as u32;
                for py in y0..y1 {
                    let fy = py as f32 + 0.5;
                    let row = (py * w) as usize * 3;
                    for px in x0..x1 {
                        let fx = px as f32 + 0.5;
                        let d = rrect_dist(fx, fy, lx, ly, lwf, lhf, lr);
                        if d > 1.0 || d < -stroke - 1.0 {
                            continue;
                        }
                        let band = (stroke / 2.0 + 0.5 - (d + stroke / 2.0).abs()).clamp(0.0, 1.0);
                        if band > 0.0 {
                            blend_px(&mut canvas, row + px as usize * 3, 255.0, 255.0, 255.0, 0.10 * band);
                        }
                    }
                }
            }
        }

        // ---------- 点击涟漪 ----------
        if self.scene.show_clicks {
            let unit = if l.w / src_aspect > l.h { l.h } else { l.w / src_aspect };
            for c in &self.clicks {
                if !c.enabled {
                    continue;
                }
                let dt = src_t - c.t;
                if !(0.0..=0.72).contains(&dt) {
                    continue;
                }
                if c.x < vx || c.x > vx + vw || c.y < vy || c.y > vy + vh {
                    continue;
                }
                let nx = (c.x - vx) / vw;
                let ny = (c.y - vy) / vh;
                if nx < -0.08 || nx > 1.08 || ny < -0.08 || ny > 1.08 {
                    continue;
                }
                let p = clamp(dt / 0.72, 0.0, 1.0);
                let eased = 1.0 - (1.0 - p).powi(3);
                let alpha = (1.0 - p).powf(1.4) as f32;
                let cxp = (l.x + nx * l.w) as f32;
                let cyp = (l.y + ny * l.h) as f32;
                let ring_r = ((0.014 + 0.05 * eased) * unit) as f32;
                let ring_lw = ((unit * 0.0075) as f32).max(1.5);
                let dot_r = (unit * 0.011) as f32;
                // 内圈柔光
                let inner_r = ring_r * 0.55;
                let ext = inner_r + 1.5;
                draw_clipped(&mut canvas, w, h, l, cxp - ext, cyp - ext, cxp + ext, cyp + ext, |fx, fy| {
                    let dist = ((fx - cxp).powi(2) + (fy - cyp).powi(2)).sqrt();
                    let cov = (0.5 + inner_r - dist).clamp(0.0, 1.0);
                    (46.0, 107.0, 255.0, 0.16 * alpha * cov)
                });
                // 外环
                let ext = ring_r + ring_lw + 1.5;
                draw_clipped(&mut canvas, w, h, l, cxp - ext, cyp - ext, cxp + ext, cyp + ext, |fx, fy| {
                    let dist = ((fx - cxp).powi(2) + (fy - cyp).powi(2)).sqrt();
                    let cov = (0.5 + ring_lw / 2.0 - (dist - ring_r).abs()).clamp(0.0, 1.0);
                    (86.0, 136.0, 255.0, 0.9 * alpha * cov)
                });
                // 中心星点
                let ext = dot_r + 1.5;
                draw_clipped(&mut canvas, w, h, l, cxp - ext, cyp - ext, cxp + ext, cyp + ext, |fx, fy| {
                    let dist = ((fx - cxp).powi(2) + (fy - cyp).powi(2)).sqrt();
                    let cov = (0.5 + dot_r - dist).clamp(0.0, 1.0);
                    (255.0, 255.0, 255.0, 0.95 * alpha * cov)
                });
            }
        }

        // ---------- 字幕 ----------
        let wf = w as f64;
        let hf = h as f64;
        for cap in &self.captions {
            if timeline_t < cap.start || timeline_t > cap.end {
                continue;
            }
            let enter = smoothstep(cap.start, cap.start + 0.18, timeline_t);
            let exit = 1.0 - smoothstep(cap.end - 0.16, cap.end, timeline_t);
            let alpha = clamp(enter * exit, 0.0, 1.0) as f32;
            if alpha <= 0.001 {
                continue;
            }
            if !self.cap_cache.contains_key(&cap.id) {
                let layer = build_caption_layer(wf, hf, &cap.text, cap.text2.as_deref(), &self.scene, &self.fonts);
                self.cap_cache.insert(cap.id.clone(), layer);
            }
            let layer = self.cap_cache.get(&cap.id).unwrap();
            let offset_y = (1.0 - enter) * hf * 0.012;
            let bottom = hf * (self.scene.caption_bottom / 100.0);
            let bx = wf / 2.0 - layer.box_w as f64 / 2.0;
            let by = bottom - layer.box_h as f64 + offset_y;
            let ox = bx.round() as i32 - CAP_PAD as i32;
            let oy = by.round() as i32 - CAP_PAD as i32;
            let lw = layer.lw;
            let lh = layer.lh;
            for ly in 0..lh {
                let y = oy + ly as i32;
                if y < 0 || y >= h as i32 {
                    continue;
                }
                let row = (y as u32 * w) as usize * 3;
                for lx in 0..lw {
                    let x = ox + lx as i32;
                    if x < 0 || x >= w as i32 {
                        continue;
                    }
                    let p = (ly * lw + lx) * 4;
                    let la = layer.data[p + 3];
                    if la <= 0.001 {
                        continue;
                    }
                    let a = la * alpha;
                    let di = row + x as usize * 3;
                    let ia = 1.0 - a;
                    canvas[di] = ((canvas[di] as f32 * ia + layer.data[p] * alpha * 255.0).clamp(0.0, 255.0)) as u8;
                    canvas[di + 1] = ((canvas[di + 1] as f32 * ia + layer.data[p + 1] * alpha * 255.0).clamp(0.0, 255.0)) as u8;
                    canvas[di + 2] = ((canvas[di + 2] as f32 * ia + layer.data[p + 2] * alpha * 255.0).clamp(0.0, 255.0)) as u8;
                }
            }
        }
        draw_frame_front(&mut canvas, w, h, l);
        canvas
    }
}

/* ============================ 音频滤镜 ============================ */

fn build_audio_filter(project: &Project, input_index: usize) -> Option<(String, String)> {
    let mut parts: Vec<String> = Vec::new();
    let mut labels: Vec<String> = Vec::new();
    let mut idx = 0usize;
    for seg in &project.segments {
        let len = seg.end - seg.start;
        if len <= 0.02 {
            continue;
        }
        let start = seg.start.max(0.0);
        let end = seg.end.max(start + 0.01);
        // apad 把比画面短的音轨补静音到与片段等长，避免逐段拼接后音画漂移
        parts.push(format!(
            "[{}:a]atrim=start={:.4}:end={:.4},asetpts=PTS-STARTPTS,apad=whole_dur={:.4}[s{}]",
            input_index, start, end, len, idx
        ));
        labels.push(format!("[s{}]", idx));
        idx += 1;
    }
    if labels.is_empty() {
        return None;
    }
    parts.push(format!("{}concat=n={}:v=0:a=1[aout]", labels.join(""), idx));
    Some((parts.join(";"), "[aout]".to_string()))
}

/// 把原声（按片段重排）与配乐（自动循环并裁到成片时长）混合成一条音轨。
/// `orig_idx` 是原视频输入索引，`music_idx` 是配乐输入索引；两者可为 None。
fn build_mix_audio_filter(
    project: &Project,
    orig_idx: Option<usize>,
    music_idx: Option<usize>,
    total_duration: f64,
) -> Option<(String, String)> {
    let mut parts: Vec<String> = Vec::new();
    let orig_label = orig_idx.and_then(|idx| {
        build_audio_filter(project, idx).map(|(f, label)| {
            parts.push(f);
            label
        })
    });
    let music_label = music_idx.map(|idx| {
        let vol = project.music.as_ref().map(|m| m.volume).unwrap_or(80.0).clamp(0.0, 100.0) / 100.0;
        let dur = total_duration.max(0.05);
        parts.push(format!(
            "[{}:a]atrim=start=0:end={:.4},asetpts=PTS-STARTPTS,volume={:.3}[mout]",
            idx, dur, vol
        ));
        "[mout]".to_string()
    });
    match (orig_label, music_label) {
        (Some(_o), Some(_m)) => {
            parts.push("[aout][mout]amix=inputs=2:duration=longest:dropout_transition=0:normalize=0,alimiter=limit=0.96[amixout]".into());
            Some((parts.join(";"), "[amixout]".into()))
        }
        (Some(o), None) => Some((parts.join(";"), o)),
        (None, Some(m)) => Some((parts.join(";"), m)),
        (None, None) => None,
    }
}

fn resolve_music_path(dir: &Path, project: &Project) -> Result<Option<PathBuf>, String> {
    let Some(music) = project.music.as_ref() else { return Ok(None) };
    let path = dir.join(&music.file);
    if path.is_file() {
        Ok(Some(path))
    } else {
        Err("找不到工程配乐文件，请重新选择配乐。".into())
    }
}

fn emit_progress(app: &AppHandle, percent: u32, stage: &str, message: Option<String>) {
    let _ = app.emit("export:progress", ExportProgress { percent, stage: stage.into(), message });
}

/* ============================ 导出主流程 ============================ */

struct Decoder {
    child: Child,
    stdout: std::process::ChildStdout,
}

impl Decoder {
    fn spawn(ffmpeg: &Path, video: &Path, seek: f64) -> Result<Self, String> {
        let mut cmd = command(ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-i"]).arg(video);
        if seek > 0.001 {
            cmd.arg("-ss").arg(format!("{:.3}", seek));
        }
        cmd.args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|e| format!("无法启动解码器: {e}"))?;
        let stdout = child.stdout.take().ok_or_else(|| "解码器没有输出".to_string())?;
        Ok(Self { child, stdout })
    }

    fn read_frame(&mut self, buf: &mut [u8]) -> bool {
        self.stdout.read_exact(buf).is_ok()
    }

    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn export_project(
    app: &AppHandle,
    project: &Project,
    options: &ExportOptions,
    cancel: Arc<AtomicBool>,
) -> Result<String, String> {
    let ffmpeg = ffmpeg_or_err(app)?;
    let base = app.path().app_data_dir().map_err(|e| format!("无法定位数据目录: {e}"))?;
    let dir = base.join("projects").join(&project.id);
    let video_path = dir.join(&project.asset.file);
    if !video_path.is_file() {
        return Err("找不到工程素材文件，可能已被移动或删除。".into());
    }
    let out_path = PathBuf::from(&options.out_path);
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::remove_file(&out_path);

    emit_progress(app, 0, "准备素材", Some("读取工程与素材".into()));

    // ---------- 仅音频导出 ----------
    if options.format == "m4a" {
        let has_original = project.asset.has_audio && !project.audio_mute;
        let music_path = resolve_music_path(&dir, project)?;
        if !has_original && music_path.is_none() {
            return Err(if project.audio_mute {
                "工程已静音原声且没有配乐，请先关闭「静音原声」或添加音乐再导出音频。".into()
            } else {
                "源视频没有音轨且没有配乐，无法只导出音频。".into()
            });
        }
        let total_duration: f64 = project.segments.iter().map(|s| (s.end - s.start).max(0.0)).sum();
        let mut cmd = command(&ffmpeg);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-i"]).arg(&video_path);
        let mut music_idx = None;
        if let Some(mp) = &music_path {
            cmd.args(["-stream_loop", "-1", "-i"]).arg(mp);
            music_idx = Some(1usize);
        }
        let (filter, label) = build_mix_audio_filter(
            project,
            if has_original { Some(0) } else { None },
            music_idx,
            total_duration,
        )
        .ok_or_else(|| "时间线为空，无法导出音频。".to_string())?;
        emit_progress(app, 30, "处理音轨", None);
        cmd.args(["-filter_complex", &filter, "-map", &label, "-c:a", "aac", "-b:a", "192k", "-ar", "48000"])
            .arg(&out_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|e| format!("导出音频失败: {e}"))?;
        let mut last_percent = 30u32;
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) => {
                    if cancel.load(Ordering::Relaxed) {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = std::fs::remove_file(&out_path);
                        return Err("已取消导出".into());
                    }
                    // 仅音频导出没有逐帧进度，按时间推进一条平滑进度条（最高 95%）
                    if last_percent < 95 {
                        last_percent = (last_percent + 1).min(95);
                        emit_progress(app, last_percent, "处理音轨", None);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(350));
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&out_path);
                    return Err(format!("等待音频编码器失败: {e}"));
                }
            }
        };
        if !status.success() || !out_path.is_file() {
            let _ = std::fs::remove_file(&out_path);
            return Err("FFmpeg 导出音频失败，请检查素材音轨与配乐是否完整。".into());
        }
        emit_progress(app, 100, "封装完成", None);
        return Ok(out_path.to_string_lossy().to_string());
    }

    // ---------- 视频导出 ----------
    #[allow(non_snake_case)]
    let (W, H) = canvas_size(&project.scene.ratio, options.height);
    let out_fps = clamp_out_fps(options.fps);
    let src_fps = if project.asset.fps > 0.5 { project.asset.fps } else { 30.0 };
    let (sw, sh) = if project.asset.width > 0 && project.asset.height > 0 {
        (project.asset.width, project.asset.height)
    } else {
        (1920, 1080)
    };
    let out_offsets = timeline_offsets(&project.segments, out_fps as f64);
    let total_frames: u64 = project
        .segments
        .iter()
        .map(|s| seg_out_frames(s.end - s.start, out_fps as f64))
        .sum();
    if total_frames == 0 {
        return Err("时间线为空，请先在时间线上保留至少一段画面。".into());
    }
    let src_aspect = sw as f64 / sh.max(1) as f64;
    let layout = compute_layout(W, H, &project.scene, src_aspect);
    let mut base = build_background(W, H, &project.scene, Some(&dir));
    draw_shadow(&mut base, W, H, &layout);
    draw_frame_back(&mut base, W, H, &layout);
    let mut composer = Composer {
        w: W,
        h: H,
        base,
        layout,
        scene: project.scene.clone(),
        zoom: project.zoom.clone(),
        clicks: project.clicks.clone(),
        captions: project.captions.clone(),
        src_w: sw,
        src_h: sh,
        fonts: FontSet::load(),
        cap_cache: HashMap::new(),
        duration: total_frames as f64 / out_fps as f64,
    };

    let has_original_audio = project.asset.has_audio && !project.audio_mute;
    let music_path = resolve_music_path(&dir, project)?;
    let total_duration = total_frames as f64 / out_fps as f64;

    // 启动编码器
    let mut enc = command(&ffmpeg);
    enc.args([
        "-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s",
        &format!("{W}x{H}"), "-r", &out_fps.to_string(), "-i", "pipe:0",
    ]);
    let mut next_input = 1usize;
    let mut orig_input = None;
    if has_original_audio {
        enc.arg("-i").arg(&video_path);
        orig_input = Some(next_input);
        next_input += 1;
    }
    let music_input = if let Some(mp) = &music_path {
        enc.args(["-stream_loop", "-1", "-i"]).arg(mp);
        let idx = next_input;
        let _ = idx;
        Some(idx)
    } else {
        None
    };
    let audio_filter = build_mix_audio_filter(project, orig_input, music_input, total_duration);
    if let Some((filter, label)) = &audio_filter {
        enc.args([
            "-filter_complex", filter, "-map", "0:v:0", "-map", label, "-c:a", "aac", "-b:a", "192k",
            "-ar", "48000",
        ]);
    } else {
        enc.args(["-map", "0:v:0", "-an"]);
    }
    let crf = options.quality.clamp(8, 42).to_string();
    if options.codec == "hevc" {
        enc.args([
            "-c:v", "libx265", "-preset", "medium", "-crf", &crf, "-tag:v", "hvc1", "-x265-params",
            "log-level=error", "-pix_fmt", "yuv420p", "-movflags", "+faststart",
        ]);
    } else {
        enc.args([
            "-c:v", "libx264", "-preset", "medium", "-crf", &crf, "-pix_fmt", "yuv420p",
            "-movflags", "+faststart",
        ]);
    }
    enc
    .arg(&out_path)
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    let mut encoder = enc.spawn().map_err(|e| format!("无法启动 FFmpeg 编码器: {e}"))?;
    let mut enc_stdin = encoder.stdin.take().ok_or_else(|| "无法写入编码器".to_string())?;

    let frame_bytes = (sw as usize) * (sh as usize) * 3;
    let mut src_buf = vec![0u8; frame_bytes];
    let mut done: u64 = 0;
    let mut last_percent: i64 = -1;
    emit_progress(app, 1, "合成画面", Some("逐帧合成画面、运镜与字幕".into()));

    // 成片时间轴的累计偏移：剪掉片头 / 删掉一段后，字幕与动画仍按成片时间出现
    for (seg_idx, seg) in project.segments.iter().enumerate() {
        let seg_len = (seg.end - seg.start).max(0.0);
        let seg_frames = seg_out_frames(seg_len, out_fps as f64);
        if seg_frames == 0 {
            continue;
        }
        let tl_offset = out_offsets[seg_idx];
        let seek = (seg.start - 0.4).max(0.0);
        let first_idx = (seek * src_fps).round() as i64;
        let mut decoder = match Decoder::spawn(&ffmpeg, &video_path, seek) {
            Ok(d) => d,
            Err(e) => {
                let _ = encoder.kill();
                let _ = std::fs::remove_file(&out_path);
                return Err(e);
            }
        };
        let mut cur_idx = first_idx;
        // 某段素材完全解不出帧时不跳过该段，而是按时间线回退成纯背景，避免成片时长和音轨错位
        let have_frame = decoder.read_frame(&mut src_buf);
        let mut eof = !have_frame;
        for j in 0..seg_frames {
            if cancel.load(Ordering::Relaxed) {
                decoder.kill();
                let _ = encoder.kill();
                let _ = std::fs::remove_file(&out_path);
                return Err("已取消导出".into());
            }
            let local_t = j as f64 / out_fps as f64;
            let src_t = (seg.start + local_t).min(seg.end);
            let timeline_t = tl_offset + local_t;
            if have_frame && !eof {
                let target = ((src_t * src_fps).floor() as i64).max(first_idx);
                while cur_idx < target {
                    if decoder.read_frame(&mut src_buf) {
                        cur_idx += 1;
                    } else {
                        // 素材帧耗尽：后续输出帧重复最后一帧
                        eof = true;
                        break;
                    }
                }
            }
            let frame = composer.render(src_t, timeline_t, if have_frame { Some(&src_buf) } else { None });
            if enc_stdin.write_all(&frame).is_err() {
                decoder.kill();
                let _ = encoder.wait();
                let _ = std::fs::remove_file(&out_path);
                return Err("编码器意外退出，导出失败。".into());
            }
            done += 1;
            let percent = ((done as f64 / total_frames as f64) * 97.0) as i64 + 2;
            if percent != last_percent && (percent % 2 == 0 || done == total_frames) {
                last_percent = percent;
                emit_progress(app, percent.min(99) as u32, "合成画面", None);
            }
        }
        decoder.kill();
    }
    drop(enc_stdin);
    emit_progress(app, 99, "封装完成", Some("正在写入 MP4 容器".into()));
    let status = encoder.wait().map_err(|e| format!("等待编码器失败: {e}"))?;
    if !status.success() || !out_path.is_file() {
        let _ = std::fs::remove_file(&out_path);
        return Err("FFmpeg 编码失败，请检查磁盘空间与素材完整性。".into());
    }
    emit_progress(app, 100, "封装完成", None);
    Ok(out_path.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(id: &str, t: f64, x: f64, y: f64) -> ClickEvent {
        ClickEvent { id: id.into(), t, x, y, button: "left".into(), enabled: true }
    }

    fn style(mode: &str) -> ZoomStyle {
        ZoomStyle { enabled: true, mode: mode.into(), scale: 1.9, dwell: 2.4, easing: "silky".into() }
    }

    fn seg(id: &str, start: f64, end: f64) -> Segment {
        Segment { id: id.into(), start, end }
    }

    fn project_with_segments(segments: Vec<Segment>) -> Project {
        Project {
            id: "p".into(),
            name: "测试".into(),
            created_at: String::new(),
            updated_at: String::new(),
            asset: Asset { file: "v.mp4".into(), width: 1920, height: 1080, duration: 12.0, fps: 30.0, has_audio: true },
            clicks: vec![],
            segments,
            captions: vec![],
            markers: vec![],
            scene: Scene::default(),
            zoom: ZoomStyle::default(),
            audio_mute: false,
            music: None,
        }
    }

    #[test]
    fn zoom_disabled_is_identity() {
        let mut st = style("classic");
        st.enabled = false;
        let s = zoom_at(1.0, &[click("a", 0.5, 0.2, 0.3)], &st);
        assert!((s.z - 1.0).abs() < 1e-9);
        assert!((s.fx - 0.5).abs() < 1e-9);
    }

    #[test]
    fn single_click_zooms_in_and_back_out() {
        let st = style("classic");
        let clicks = [click("a", 1.0, 0.25, 0.75)];
        let before = zoom_at(0.5, &clicks, &st);
        assert!((before.z - 1.0).abs() < 1e-6);
        let held = zoom_at(2.2, &clicks, &st);
        assert!((held.z - 1.9).abs() < 1e-6);
        assert!((held.fx - 0.25).abs() < 1e-6);
        assert!((held.fy - 0.75).abs() < 1e-6);
        let after = zoom_at(5.5, &clicks, &st);
        assert!((after.z - 1.0).abs() < 1e-6);
    }

    #[test]
    fn flow_mode_adds_extra_push_while_panning() {
        let clicks = [click("a", 0.5, 0.2, 0.5), click("b", 1.6, 0.8, 0.5)];
        let classic = zoom_at(1.8, &clicks, &style("classic"));
        let flow = zoom_at(1.8, &clicks, &style("flow"));
        assert!(flow.z > classic.z + 0.01, "flow {} should exceed classic {}", flow.z, classic.z);
        assert!(flow.z <= 3.2 + 1e-9);
        // 单次点击时没有平移，flow 与 classic 完全一致
        let single = [click("a", 0.5, 0.2, 0.5)];
        let c1 = zoom_at(1.2, &single, &style("classic"));
        let f1 = zoom_at(1.2, &single, &style("flow"));
        assert!((c1.z - f1.z).abs() < 1e-9);
    }

    #[test]
    fn push_mode_advances_with_timeline_and_ignores_clicks() {
        let mut st = style("classic");
        st.mode = "push".into();
        st.scale = 1.12;
        let clicks = [click("a", 1.0, 0.25, 0.75)];
        let start = zoom_at_ext(0.0, &clicks, &st, 0.0, 8.0);
        assert!((start.z - 1.0).abs() < 1e-9);
        let mid = zoom_at_ext(4.0, &clicks, &st, 4.0, 8.0);
        assert!((mid.z - 1.06).abs() < 1e-3, "mid z = {}", mid.z);
        let end = zoom_at_ext(8.0, &clicks, &st, 8.0, 8.0);
        assert!((end.z - 1.12).abs() < 1e-9);
        assert!((end.fx - 0.5).abs() < 1e-9 && (end.fy - 0.5).abs() < 1e-9);
        // 时长未知时退回 1.0×，不会突然跳到片尾倍率
        let unknown = zoom_at(4.0, &clicks, &st);
        assert!((unknown.z - 1.0).abs() < 1e-9);
    }

    #[test]
    fn window_and_device_frames_expand_outer_rect_and_shrink_content() {
        let mut scene = Scene::default();
        let base = compute_layout(1920, 1080, &scene, 16.0 / 9.0);
        scene.frame = "window-dark".into();
        let win = compute_layout(1920, 1080, &scene, 16.0 / 9.0);
        assert!(win.bar_height > 0.0);
        assert!(win.h < base.h);
        assert!(win.outer_y < win.y);
        assert!((win.outer_h - (win.h + win.bar_height)).abs() < 1e-6);
        assert!((win.outer_w - win.w).abs() < 1e-6);

        scene.frame = "phone".into();
        let phone = compute_layout(1920, 1080, &scene, 16.0 / 9.0);
        assert!(phone.bezel > 0.0);
        assert!(phone.w < base.w && phone.h < base.h);
        assert!((phone.outer_x - (phone.x - phone.bezel)).abs() < 1e-6);
        assert!((phone.outer_w - (phone.w + phone.bezel * 2.0)).abs() < 1e-6);
        assert!((phone.outer_y - (phone.y - phone.bezel)).abs() < 1e-6);
    }

    #[test]
    fn visible_rect_clamps_focus_to_bounds() {
        let s = ZoomSample { z: 2.0, fx: 0.0, fy: 1.0 };
        let (x, y, w, h) = visible_rect(s);
        assert!((x - 0.0).abs() < 1e-9);
        assert!((y - 0.5).abs() < 1e-9);
        assert!((w - 0.5).abs() < 1e-9);
        assert!((h - 0.5).abs() < 1e-9);
    }

    #[test]
    fn canvas_sizes_match_frontend() {
        assert_eq!(canvas_size("16:9", 1080), (1920, 1080));
        assert_eq!(canvas_size("9:16", 1080), (1080, 1920));
        assert_eq!(canvas_size("9:16", 720), (720, 1280));
        assert_eq!(canvas_size("1:1", 1080), (1080, 1080));
        assert_eq!(canvas_size("1:1", 720), (720, 720));
        assert_eq!(canvas_size("4:3", 720), (960, 720));
        assert_eq!(canvas_size("3:4", 1080), (1080, 1440));
        assert_eq!(canvas_size("3:4", 720), (720, 960));
        assert_eq!(canvas_size("21:9", 1080), (2520, 1080));
        assert_eq!(canvas_size("2.39:1", 1080), (2580, 1080));
        assert_eq!(canvas_size("1:2.39", 1080), (1080, 2580));
        assert_eq!(canvas_size("16:9", 2160), (3840, 2160));
        assert_eq!(canvas_size("9:16", 2160), (2160, 3840));
        assert_eq!(canvas_size("未知比例", 1080), (1920, 1080));
    }

    #[test]
    fn layout_respects_padding_and_aspect() {
        let mut scene = Scene::default();
        scene.padding = 5.0;
        scene.radius = 2.0;
        // 四边各留 5%×1080 = 54px，内容区 1812×972；16:9 源按高度撑满，左右各多出 42px
        let l = compute_layout(1920, 1080, &scene, 16.0 / 9.0);
        assert!((l.x - 96.0).abs() < 1e-6, "x = {}", l.x);
        assert!((l.y - 54.0).abs() < 1e-6);
        assert!((l.w - 1728.0).abs() < 1e-6, "w = {}", l.w);
        assert!((l.h - 972.0).abs() < 1e-6);
        assert!(l.radius > 0.0);
        // 竖屏源放进横屏画布：高度撑满、左右居中
        let l2 = compute_layout(1920, 1080, &scene, 9.0 / 16.0);
        assert!((l2.h - 972.0).abs() < 1e-6);
        assert!((l2.w - 972.0 * 9.0 / 16.0).abs() < 1e-6);
        assert!((l2.x - (54.0 + (1812.0 - l2.w) / 2.0)).abs() < 1e-6);
    }

    #[test]
    fn hex_parsing_is_forgiving() {
        assert_eq!(hex_rgb("#2E6BFF"), [46, 107, 255]);
        assert_eq!(hex_rgb("2e6bff"), [46, 107, 255]);
        assert_eq!(hex_rgb("#abc"), [170, 187, 204]);
        assert_eq!(hex_rgb("not-a-color"), [255, 255, 255]);
    }

    #[test]
    fn audio_filter_pads_each_segment_to_exact_length() {
        let project = project_with_segments(vec![
            seg("a", 1.0, 3.5),
            seg("b", 5.0, 6.0),
            seg("zero", 8.0, 8.0),
        ]);
        let (filter, label) = build_audio_filter(&project, 1).expect("filter");
        assert_eq!(label, "[aout]");
        assert!(filter.contains("atrim=start=1.0000:end=3.5000"));
        assert!(filter.contains("apad=whole_dur=2.5000"));
        assert!(filter.contains("atrim=start=5.0000:end=6.0000"));
        assert!(filter.contains("apad=whole_dur=1.0000"));
        assert!(filter.contains("concat=n=2:v=0:a=1[aout]"));
        assert!(!filter.contains("8.0000"));
    }

    #[test]
    fn timeline_offsets_follow_output_frames_not_source_time() {
        // 剪掉片头 2 秒、再拼接后面两段：字幕要按成片时间对齐，而不是源时间
        let segs = vec![seg("a", 2.0, 4.0), seg("b", 10.0, 11.5)];
        let off = timeline_offsets(&segs, 30.0);
        assert_eq!(off.len(), 2);
        assert!((off[0] - 0.0).abs() < 1e-9);
        assert!((off[1] - 2.0).abs() < 1e-9, "second segment starts at 2s in the output, got {}", off[1]);
        let frames: u64 = segs.iter().map(|s| seg_out_frames(s.end - s.start, 30.0)).sum();
        assert_eq!(frames, 105);
    }

    #[test]
    fn export_fps_is_clamped_to_continuous_range() {
        assert_eq!(clamp_out_fps(0), 15);
        assert_eq!(clamp_out_fps(14), 15);
        assert_eq!(clamp_out_fps(30), 30);
        assert_eq!(clamp_out_fps(47), 47);
        assert_eq!(clamp_out_fps(60), 60);
        assert_eq!(clamp_out_fps(61), 60);
        assert_eq!(clamp_out_fps(240), 60);
    }

    #[test]
    fn small_segment_rounding_stays_consistent() {
        let segs = vec![seg("a", 0.0, 0.51), seg("b", 1.0, 1.51), seg("c", 2.0, 2.51)];
        let fps = 30.0;
        let off = timeline_offsets(&segs, fps);
        for (i, o) in off.iter().enumerate() {
            assert!((*o - i as f64 * (seg_out_frames(0.51, fps) as f64 / fps)).abs() < 1e-9);
        }
    }

    #[test]
    fn music_only_mix_loops_and_trims_to_timeline() {
        let mut p = project_with_segments(vec![seg("a", 0.0, 2.5), seg("b", 5.0, 6.0)]);
        p.music = Some(MusicTrack {
            file: "music.mp3".into(),
            name: "配乐".into(),
            duration: 30.0,
            volume: 50.0,
            library_id: "lib_x".into(),
        });
        let (filter, label) = build_mix_audio_filter(&p, None, Some(1), 3.5).unwrap();
        assert_eq!(label, "[mout]");
        assert!(filter.contains("[1:a]atrim=start=0:end=3.5000"));
        assert!(filter.contains("volume=0.500"));
        assert!(!filter.contains("amix"));
    }

    #[test]
    fn original_plus_music_uses_normalized_mix_and_limiter() {
        let mut p = project_with_segments(vec![seg("a", 0.0, 2.0), seg("b", 4.0, 5.0)]);
        p.music = Some(MusicTrack {
            file: "music.wav".into(),
            name: "配乐".into(),
            duration: 8.0,
            volume: 80.0,
            library_id: String::new(),
        });
        let (filter, label) = build_mix_audio_filter(&p, Some(0), Some(1), 3.0).unwrap();
        assert_eq!(label, "[amixout]");
        assert!(filter.contains("apad=whole_dur=2.0000"));
        assert!(filter.contains("[aout][mout]amix=inputs=2:duration=longest:dropout_transition=0:normalize=0,alimiter=limit=0.96[amixout]"));
        let (solo, solo_label) = build_mix_audio_filter(&p, Some(0), None, 3.0).unwrap();
        assert_eq!(solo_label, "[aout]");
        assert!(!solo.contains("amix"));
    }

    #[test]
    fn color_grade_neutral_is_identity() {
        let s = Scene::default();
        let g = ColorGrade::from_scene(&s);
        assert!(!g.active);
        let (r, gg, b) = g.apply(12.0, 128.0, 240.0);
        assert_eq!((r, gg, b), (12.0, 128.0, 240.0));
    }

    #[test]
    fn color_grade_mono_and_contrast_are_clamped() {
        let mut s = Scene::default();
        s.saturation = -100.0;
        let g = ColorGrade::from_scene(&s);
        assert!(g.active);
        let (r, gg, b) = g.apply(255.0, 100.0, 20.0);
        assert!((r - gg).abs() < 0.01 && (gg - b).abs() < 0.01, "saturation -100 should be grayscale");
        assert!(r >= 0.0 && r <= 255.0);

        s = Scene::default();
        s.contrast = 50.0;
        s.brightness = 100.0;
        let g = ColorGrade::from_scene(&s);
        let (r, gg, b) = g.apply(250.0, 250.0, 250.0);
        assert!((r - 255.0).abs() < 0.01 && (gg - 255.0).abs() < 0.01 && (b - 255.0).abs() < 0.01);
    }
}
