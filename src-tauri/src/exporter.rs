use crate::ffmpeg::{command, ffmpeg_or_err};
use crate::model::*;
use crate::paths::AppPaths;
use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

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
pub(crate) struct ZoomSample {
    pub(crate) z: f64,
    pub(crate) fx: f64,
    pub(crate) fy: f64,
}

fn zoom_at_ext(t: f64, clicks: &[ClickEvent], style: &ZoomStyle, timeline_t: f64, duration: f64) -> ZoomSample {
    zoom_at_for_asset(t, clicks, style, timeline_t, duration, None)
}

pub(crate) fn zoom_at_for_asset(
    t: f64,
    clicks: &[ClickEvent],
    style: &ZoomStyle,
    timeline_t: f64,
    duration: f64,
    asset_index: Option<usize>,
) -> ZoomSample {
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
    let mut enabled: Vec<&ClickEvent> = clicks
        .iter()
        .filter(|c| c.enabled && asset_index.map_or(true, |ai| c.asset_index == ai))
        .collect();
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

pub(crate) fn visible_rect(s: ZoomSample) -> (f64, f64, f64, f64) {
    let w = 1.0 / s.z;
    let h = 1.0 / s.z;
    let x = clamp(s.fx - w / 2.0, 0.0, 1.0 - w);
    let y = clamp(s.fy - h / 2.0, 0.0, 1.0 - h);
    (x, y, w, h)
}

/// 画布宽高：以 1080p 基准尺寸按所选高度档位等比缩放（与前端 src/lib/scene.ts、Android Geometry.kt 一致）。
/// 竖屏 9:16 选 1080p 得到 1080×1920，而不是 608×1080。
pub(crate) fn canvas_size(ratio: &str, height: u32) -> (u32, u32) {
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
/// 输出帧率与录制端、前端滑杆保持一致：15–240 fps 无级调节
fn clamp_out_fps(fps: u32) -> u32 {
    fps.clamp(15, 240)
}

/// 高帧率下逐帧合成已是瓶颈，编码预设按帧率自动加快，避免 120/240 fps 导出被 x264 medium 拖住
fn x264_preset_for_fps(fps: u32) -> &'static str {
    if fps >= 180 {
        "ultrafast"
    } else if fps >= 100 {
        "superfast"
    } else {
        "medium"
    }
}

fn seg_out_frames(len: f64, fps: f64) -> u64 {
    (len.max(0.0) * fps).round() as u64
}

const SPEED_MIN: f64 = 0.25;
const SPEED_MAX: f64 = 4.0;
const TRANSITION_MIN: f64 = 0.2;
const TRANSITION_MAX: f64 = 1.5;
#[allow(dead_code)]
const ANIMATION_MIN: f64 = 0.2;
#[allow(dead_code)]
const ANIMATION_MAX: f64 = 2.0;
const DEFAULT_TRANSITION_DURATION: f64 = 0.5;
#[allow(dead_code)]
const DEFAULT_ANIM_DURATION: f64 = 0.5;

fn clip_speed(seg: &Segment) -> f64 {
    if seg.speed.is_finite() { seg.speed.clamp(SPEED_MIN, SPEED_MAX) } else { 1.0 }
}

/// 片段变速后的成片时长（秒）。
fn clip_out_duration(seg: &Segment) -> f64 {
    let len = (seg.end - seg.start).max(0.0);
    len / clip_speed(seg)
}

fn valid_transition(ty: &str) -> bool {
    matches!(ty, "dissolve" | "black" | "white" | "push-left" | "push-right")
}

/// 与前端 timeline.ts 的 effectiveTransitionDuration 保持一致：转场归属后一段的片头。
fn effective_transition_duration(segments: &[Segment], idx: usize) -> f64 {
    if idx == 0 || idx >= segments.len() {
        return 0.0;
    }
    let tr = &segments[idx].transition;
    if !valid_transition(&tr.r#type) {
        return 0.0;
    }
    let want = if tr.duration.is_finite() {
        tr.duration.clamp(TRANSITION_MIN, TRANSITION_MAX)
    } else {
        DEFAULT_TRANSITION_DURATION
    };
    let max = clip_out_duration(&segments[idx - 1]).min(clip_out_duration(&segments[idx])) * 0.5;
    if max < TRANSITION_MIN {
        return 0.0;
    }
    want.min(max).max(TRANSITION_MIN)
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
struct TimelineSpan {
    index: usize,
    start: f64,
    end: f64,
    duration: f64,
    source_start: f64,
    source_end: f64,
    speed: f64,
    transition_type: String,
    transition_duration: f64,
    transition_start: f64,
}

/// 连续时间版本的时间线布局（用于音频滤镜与单元测试）。
fn build_timeline_layout(segments: &[Segment]) -> (Vec<TimelineSpan>, f64) {
    let mut spans = Vec::with_capacity(segments.len());
    let mut prev_end = 0.0f64;
    for (i, seg) in segments.iter().enumerate() {
        let duration = clip_out_duration(seg);
        let td = effective_transition_duration(segments, i);
        let start = if i == 0 { 0.0 } else { (prev_end - td).max(0.0) };
        let end = start + duration;
        spans.push(TimelineSpan {
            index: i,
            start,
            end,
            duration,
            source_start: seg.start,
            source_end: seg.end,
            speed: clip_speed(seg),
            transition_type: if td > 0.0 { seg.transition.r#type.clone() } else { "none".into() },
            transition_duration: td,
            transition_start: start,
        });
        prev_end = end;
    }
    (spans, prev_end)
}

#[derive(Clone, Debug)]
struct FrameSpan {
    index: usize,
    start_f: u64,
    end_f: u64,
    dur_f: u64,
    speed: f64,
    source_start: f64,
    source_end: f64,
    transition_type: String,
    td_f: u64,
}

/// 逐帧量化的时间线布局：转场让后段起点前移，总帧数相应减少。
fn build_frame_layout(segments: &[Segment], fps: f64) -> Vec<FrameSpan> {
    let fps = fps.max(1.0);
    let mut spans: Vec<FrameSpan> = Vec::with_capacity(segments.len());
    let mut prev_end = 0u64;
    let mut prev_dur = 0u64;
    for (i, seg) in segments.iter().enumerate() {
        let dur_f = seg_out_frames(clip_out_duration(seg), fps);
        let td_sec = effective_transition_duration(segments, i);
        let mut td_f = (td_sec * fps).round() as u64;
        let max_td = prev_dur.min(dur_f) / 2;
        if td_f > max_td {
            td_f = max_td;
        }
        if i == 0 || td_f == 0 || dur_f == 0 {
            td_f = 0;
        }
        let start_f = if i == 0 { 0 } else { prev_end.saturating_sub(td_f) };
        let end_f = start_f + dur_f;
        spans.push(FrameSpan {
            index: i,
            start_f,
            end_f,
            dur_f,
            speed: clip_speed(seg),
            source_start: seg.start,
            source_end: seg.end,
            transition_type: if td_f > 0 { seg.transition.r#type.clone() } else { "none".into() },
            td_f,
        });
        prev_end = end_f;
        prev_dur = dur_f;
    }
    spans
}

fn active_frame_spans(spans: &[FrameSpan], frame: u64) -> Vec<usize> {
    let mut active: Vec<usize> = spans
        .iter()
        .enumerate()
        .filter(|(_, sp)| sp.dur_f > 0 && frame >= sp.start_f && frame < sp.end_f)
        .map(|(i, _)| i)
        .collect();
    if active.len() > 2 {
        active = vec![active[0], *active.last().unwrap()];
    }
    active
}

/// 每一段画面在成片时间轴上的起始时间（秒），按导出帧率量化。
#[allow(dead_code)]
fn timeline_offsets(segments: &[Segment], fps: f64) -> Vec<f64> {
    build_frame_layout(segments, fps)
        .iter()
        .map(|sp| sp.start_f as f64 / fps)
        .collect()
}

#[derive(Clone)]
pub(crate) struct Layout {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
    pub(crate) radius: f64,
    pub(crate) shadow_blur: f64,
    pub(crate) shadow_offset_y: f64,
    pub(crate) shadow_alpha: f64,
    pub(crate) outer_x: f64,
    pub(crate) outer_y: f64,
    pub(crate) outer_w: f64,
    pub(crate) outer_h: f64,
    pub(crate) outer_radius: f64,
    pub(crate) frame: String,
    pub(crate) bar_height: f64,
    pub(crate) bezel: f64,
    pub(crate) min_side: f64,
}

pub(crate) fn compute_layout(cw: u32, ch: u32, scene: &Scene, src_aspect: f64) -> Layout {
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

pub(crate) fn hex_rgb(s: &str) -> [u8; 3] {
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

pub(crate) fn build_background(w: u32, h: u32, scene: &Scene, dir: Option<&std::path::Path>) -> Vec<u8> {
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

pub(crate) fn draw_shadow(canvas: &mut [u8], cw: u32, ch: u32, l: &Layout) {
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

pub(crate) fn draw_frame_back(canvas: &mut [u8], cw: u32, ch: u32, l: &Layout) {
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

pub(crate) fn draw_frame_front(canvas: &mut [u8], cw: u32, ch: u32, l: &Layout) {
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

pub(crate) struct FontSet {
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
    pub(crate) fn load() -> Self {
        let fonts_dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let mut bold_paths = vec![
            format!("{fonts_dir}\\Fonts\\msyhbd.ttc"),
            format!("{fonts_dir}\\Fonts\\msyhbd.ttf"),
            format!("{fonts_dir}\\Fonts\\simhei.ttf"),
        ];
        let mut reg_paths = vec![
            format!("{fonts_dir}\\Fonts\\msyh.ttc"),
            format!("{fonts_dir}\\Fonts\\msyh.ttf"),
            format!("{fonts_dir}\\Fonts\\simhei.ttf"),
            format!("{fonts_dir}\\Fonts\\simsun.ttc"),
        ];
        #[cfg(target_os = "linux")]
        {
            for p in [
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
                "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
                "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
            ] {
                bold_paths.push(p.into());
            }
            for p in [
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Medium.ttc",
                "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
                "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
            ] {
                reg_paths.push(p.into());
            }
        }
        #[cfg(target_os = "macos")]
        {
            for p in ["/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/STHeiti Medium.ttc"] {
                bold_paths.push(p.into());
            }
            for p in ["/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/STHeiti Light.ttc"] {
                reg_paths.push(p.into());
            }
        }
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

pub(crate) struct CaptionLayer {
    pub(crate) box_w: f32,
    pub(crate) box_h: f32,
    pub(crate) lw: usize,
    pub(crate) lh: usize,
    /// 预乘 alpha 的 RGBA f32 图层，四周各留 PAD 像素
    pub(crate) data: Vec<f32>,
}

pub(crate) const CAP_PAD: usize = 6;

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
pub(crate) fn build_caption_layer(W: f64, H: f64, text: &str, text2: Option<&str>, scene: &Scene, fonts: &FontSet) -> CaptionLayer {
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

/* ============================ 独立标题图层 ============================ */

pub(crate) const TITLE_PAD: usize = 8;

#[derive(Debug, Clone, Copy)]
pub(crate) struct TitleAnimState {
    pub(crate) alpha: f32,
    pub(crate) dy_em: f32,
    pub(crate) scale: f32,
}

fn ease_out_cubic(p: f64) -> f64 {
    let q = 1.0 - p;
    1.0 - q * q * q
}

fn ease_in_cubic(p: f64) -> f64 {
    p * p * p
}

/// 与 src/lib/titles.ts 的 titleAnimState、Android core/Titles.kt 保持一致。
pub(crate) fn title_anim_state(title: &TitleLayer, time: f64) -> Option<TitleAnimState> {
    if time < title.start || time > title.end {
        return None;
    }
    let dur = if title.anim_duration.is_finite() { title.anim_duration.clamp(0.15, 1.2) } else { 0.45 };
    let enter_p = ((time - title.start) / dur).clamp(0.0, 1.0);
    let exit_r = ((title.end - time) / dur).clamp(0.0, 1.0);
    let mut alpha = 1.0_f64;
    let mut dy_em = 0.0_f64;
    let mut scale = 1.0_f64;

    match title.enter.as_str() {
        "fade" => alpha *= enter_p,
        "rise" => {
            let a = ease_out_cubic(enter_p);
            alpha *= a;
            dy_em += (1.0 - a) * 0.55;
        }
        "scale" => {
            let a = ease_out_cubic(enter_p);
            alpha *= a;
            scale *= 0.86 + 0.14 * a;
        }
        _ => {}
    }

    let k = ease_in_cubic((1.0 - exit_r).clamp(0.0, 1.0));
    match title.exit.as_str() {
        "fade" => alpha *= 1.0 - k,
        "rise" => {
            alpha *= 1.0 - k;
            dy_em -= 0.35 * k;
        }
        "scale" => {
            alpha *= 1.0 - k;
            scale *= 1.0 - 0.14 * k;
        }
        _ => {}
    }

    if alpha <= 0.001 {
        return None;
    }
    Some(TitleAnimState {
        alpha: alpha.clamp(0.0, 1.0) as f32,
        dy_em: dy_em as f32,
        scale: scale.max(0.05) as f32,
    })
}

pub(crate) struct TitleRaster {
    pub(crate) box_w: f32,
    pub(crate) box_h: f32,
    /// 适配画布宽度后的实际主标题字号（像素），用于计算上浮位移
    pub(crate) fs: f32,
    pub(crate) lw: usize,
    pub(crate) lh: usize,
    /// 预乘 alpha 的 RGBA f32 图层，四周各留 TITLE_PAD 像素
    pub(crate) data: Vec<f32>,
}

#[allow(clippy::too_many_arguments)]
fn draw_title_line_to_layer(
    layer: &mut [f32],
    lw: usize,
    text: &str,
    font: &Font,
    px: f32,
    anchor_x: f32,
    baseline_y: f32,
    color: [f32; 3],
    alpha: f32,
    align: &str,
) {
    if text.is_empty() {
        return;
    }
    let width: f32 = text.chars().map(|ch| font.metrics(ch, px).advance_width).sum();
    let mut pen_x = match align {
        "left" => anchor_x,
        "right" => anchor_x - width,
        _ => anchor_x - width / 2.0,
    };
    for ch in text.chars() {
        let (m, bitmap) = font.rasterize(ch, px);
        let gx = pen_x + m.xmin as f32;
        let gy = baseline_y - (m.ymin as f32 + m.height as f32);
        for row in 0..m.height {
            for col in 0..m.width {
                let cov = bitmap[row * m.width + col] as f32 / 255.0;
                if cov > 0.002 {
                    let px_i = (gx + col as f32).round() as i32;
                    let py_i = (gy + row as f32).round() as i32;
                    layer_blend(layer, lw, px_i, py_i, color[0], color[1], color[2], cov * alpha);
                }
            }
        }
        pen_x += m.advance_width;
    }
}

#[allow(non_snake_case)]
pub(crate) fn build_title_raster(W: f64, H: f64, title: &TitleLayer, fonts: &FontSet) -> Option<TitleRaster> {
    let raw_text = title.text.as_str();
    let raw_sub = title.subtext.trim();
    let lines: Vec<&str> = if raw_text.is_empty() { Vec::new() } else { raw_text.split('\n').collect() };
    let has_sub = !raw_sub.is_empty();
    if !lines.iter().any(|l| !l.trim().is_empty()) && !has_sub {
        return None;
    }
    let bold = title.bold;
    let base_fs = ((H * (title.size.clamp(2.2, 18.0) / 100.0)).max(10.0)) as f32;
    let base_fs2 = base_fs * 0.46;
    let max_m1 = lines.iter().map(|l| fonts.measure(bold, l, base_fs)).fold(0.0_f32, f32::max);
    let max_m2 = if has_sub { fonts.measure(false, raw_sub, base_fs2) } else { 0.0 };
    let max_measured = max_m1.max(max_m2);
    let max_text_w = (W * 0.86) as f32;
    let fit = if max_measured > max_text_w && max_measured > 0.0 { max_text_w / max_measured } else { 1.0 };
    let fs = (base_fs * fit).max(1.0);
    let fs2 = base_fs2 * fit;
    let pad_x = fs * 0.62;
    let pad_y = fs * 0.34;
    let line_h1 = fs * 1.18;
    let line_h2 = fs2 * 1.35;
    let gap = if has_sub && !lines.is_empty() { fs * 0.12 } else { 0.0 };
    let box_w = (max_measured * fit + pad_x * 2.0).max(4.0);
    let box_h = (pad_y * 2.0 + lines.len() as f32 * line_h1 + gap + if has_sub { line_h2 } else { 0.0 }).max(4.0);
    let lw = box_w.ceil() as usize + TITLE_PAD * 2;
    let lh = box_h.ceil() as usize + TITLE_PAD * 2;
    let mut layer = vec![0f32; lw * lh * 4];

    let bg_alpha = clamp(title.bg_opacity / 100.0, 0.0, 1.0) as f32;
    let bg = hex_rgb(&title.bg_color);
    let bgc = [bg[0] as f32 / 255.0, bg[1] as f32 / 255.0, bg[2] as f32 / 255.0];
    let radius = (box_h * 0.34).min(fs * 0.42);
    let stroke = ((H * 0.0014) as f32).max(1.0);
    if bg_alpha > 0.005 {
        for py in 0..lh {
            for px in 0..lw {
                let fx = px as f32 + 0.5 - TITLE_PAD as f32;
                let fy = py as f32 + 0.5 - TITLE_PAD as f32;
                let d = rrect_dist(fx, fy, 0.0, 0.0, box_w, box_h, radius);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                layer_blend(&mut layer, lw, px as i32, py as i32, bgc[0], bgc[1], bgc[2], bg_alpha * cov);
                let band = (stroke * 0.5 + 0.5 - (d + stroke * 0.5).abs()).clamp(0.0, 1.0);
                if band > 0.0 {
                    layer_blend(&mut layer, lw, px as i32, py as i32, 1.0, 1.0, 1.0, 0.08 * band * cov);
                }
            }
        }
    }

    let c = hex_rgb(&title.color);
    let col = [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0];
    let align = title.align.as_str();
    let anchor_x = match align {
        "left" => TITLE_PAD as f32 + pad_x,
        "right" => TITLE_PAD as f32 + box_w - pad_x,
        _ => TITLE_PAD as f32 + box_w / 2.0,
    };
    let main_font = if bold { fonts.bold.as_ref() } else { fonts.regular.as_ref() };
    if let Some(font) = main_font {
        // 先画一层轻投影，再画正文，浅色画面上也能看清
        for (i, line) in lines.iter().enumerate() {
            let center_y = TITLE_PAD as f32 + pad_y + line_h1 * (i as f32 + 0.5);
            draw_title_line_to_layer(
                &mut layer,
                lw,
                line,
                font,
                fs,
                anchor_x + fs * 0.03,
                center_y + fs * 0.045 + fs * 0.36,
                [0.0, 0.0, 0.0],
                0.42,
                align,
            );
        }
        for (i, line) in lines.iter().enumerate() {
            let center_y = TITLE_PAD as f32 + pad_y + line_h1 * (i as f32 + 0.5);
            draw_title_line_to_layer(&mut layer, lw, line, font, fs, anchor_x, center_y + fs * 0.36, col, 1.0, align);
        }
    }
    if has_sub {
        if let Some(font) = fonts.regular.as_ref() {
            let center_y = TITLE_PAD as f32 + pad_y + lines.len() as f32 * line_h1 + gap + line_h2 * 0.5;
            draw_title_line_to_layer(
                &mut layer,
                lw,
                raw_sub,
                font,
                fs2,
                anchor_x + fs2 * 0.03,
                center_y + fs2 * 0.045 + fs2 * 0.36,
                [0.0, 0.0, 0.0],
                0.32,
                align,
            );
            draw_title_line_to_layer(&mut layer, lw, raw_sub, font, fs2, anchor_x, center_y + fs2 * 0.36, col, 0.82, align);
        }
    }
    Some(TitleRaster { box_w, box_h, fs, lw, lh, data: layer })
}

#[inline]
fn title_pixel(layer: &TitleRaster, x: i32, y: i32) -> [f32; 4] {
    if x < 0 || y < 0 || x >= layer.lw as i32 || y >= layer.lh as i32 {
        return [0.0; 4];
    }
    let i = (y as usize * layer.lw + x as usize) * 4;
    [layer.data[i], layer.data[i + 1], layer.data[i + 2], layer.data[i + 3]]
}

fn sample_title_layer(layer: &TitleRaster, fx: f32, fy: f32) -> [f32; 4] {
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let p00 = title_pixel(layer, x0, y0);
    let p10 = title_pixel(layer, x0 + 1, y0);
    let p01 = title_pixel(layer, x0, y0 + 1);
    let p11 = title_pixel(layer, x0 + 1, y0 + 1);
    let mut out = [0.0_f32; 4];
    for k in 0..4 {
        let top = p00[k] + (p10[k] - p00[k]) * tx;
        let bot = p01[k] + (p11[k] - p01[k]) * tx;
        out[k] = top + (bot - top) * ty;
    }
    out
}

fn composite_title(canvas: &mut [u8], w: u32, h: u32, layer: &TitleRaster, title: &TitleLayer, anim: TitleAnimState) {
    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * (title.x.clamp(0.0, 100.0) as f32) / 100.0;
    let cy = hf * (title.y.clamp(0.0, 100.0) as f32) / 100.0 + anim.dy_em * layer.fs;
    let sc = anim.scale.max(0.05);

    // 静止帧走 1:1 直贴，避免每帧对整块标题做双线性采样
    if (sc - 1.0).abs() < 1e-3 && anim.dy_em.abs() < 1e-3 {
        let ox = (cx - layer.box_w / 2.0 - TITLE_PAD as f32).round() as i32;
        let oy = (cy - layer.box_h / 2.0 - TITLE_PAD as f32).round() as i32;
        for ly in 0..layer.lh {
            let y = oy + ly as i32;
            if y < 0 || y >= h as i32 {
                continue;
            }
            let row = (y as usize * w as usize) * 3;
            for lx in 0..layer.lw {
                let x = ox + lx as i32;
                if x < 0 || x >= w as i32 {
                    continue;
                }
                let p = (ly * layer.lw + lx) * 4;
                let la = layer.data[p + 3];
                if la <= 0.001 {
                    continue;
                }
                let a = (la * anim.alpha).clamp(0.0, 1.0);
                let ia = 1.0 - a;
                let di = row + x as usize * 3;
                canvas[di] = ((canvas[di] as f32 * ia + layer.data[p] * anim.alpha * 255.0).clamp(0.0, 255.0)) as u8;
                canvas[di + 1] = ((canvas[di + 1] as f32 * ia + layer.data[p + 1] * anim.alpha * 255.0).clamp(0.0, 255.0)) as u8;
                canvas[di + 2] = ((canvas[di + 2] as f32 * ia + layer.data[p + 2] * anim.alpha * 255.0).clamp(0.0, 255.0)) as u8;
            }
        }
        return;
    }

    let src_cx = TITLE_PAD as f32 + layer.box_w / 2.0;
    let src_cy = TITLE_PAD as f32 + layer.box_h / 2.0;
    let half_w = layer.box_w * sc * 0.5 + 2.0;
    let half_h = layer.box_h * sc * 0.5 + 2.0;
    let x0 = (cx - half_w).floor().max(0.0) as i32;
    let x1 = (cx + half_w).ceil().min(wf) as i32;
    let y0 = (cy - half_h).floor().max(0.0) as i32;
    let y1 = (cy + half_h).ceil().min(hf) as i32;
    for y in y0..y1 {
        let src_y = src_cy + (y as f32 + 0.5 - cy) / sc - 0.5;
        let row = (y as usize * w as usize) * 3;
        for x in x0..x1 {
            let src_x = src_cx + (x as f32 + 0.5 - cx) / sc - 0.5;
            let s = sample_title_layer(layer, src_x, src_y);
            let sa = s[3];
            if sa <= 0.001 {
                continue;
            }
            let a = (sa * anim.alpha).clamp(0.0, 1.0);
            if a <= 0.001 {
                continue;
            }
            let ia = 1.0 - a;
            let di = row + x as usize * 3;
            canvas[di] = ((canvas[di] as f32 * ia + s[0] * anim.alpha * 255.0).clamp(0.0, 255.0)) as u8;
            canvas[di + 1] = ((canvas[di + 1] as f32 * ia + s[1] * anim.alpha * 255.0).clamp(0.0, 255.0)) as u8;
            canvas[di + 2] = ((canvas[di + 2] as f32 * ia + s[2] * anim.alpha * 255.0).clamp(0.0, 255.0)) as u8;
        }
    }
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

#[derive(Clone, Copy)]
struct AnimState {
    alpha: f64,
    scale: f64,
    dx: f64,
    dy: f64,
}

impl Default for AnimState {
    fn default() -> Self {
        Self { alpha: 1.0, scale: 1.0, dx: 0.0, dy: 0.0 }
    }
}

fn smooth_unit(p: f64) -> f64 {
    let c = clamp(p, 0.0, 1.0);
    c * c * (3.0 - 2.0 * c)
}

fn effective_animations(seg: &Segment) -> (ClipAnimation, ClipAnimation) {
    let dur = clip_out_duration(seg).max(0.0);
    let cap = dur * 0.4;
    let mut ent = if seg.enter.r#type == "none" || cap <= 0.0 { 0.0 } else { seg.enter.duration.clamp(0.0, cap) };
    let mut ext = if seg.exit.r#type == "none" || cap <= 0.0 { 0.0 } else { seg.exit.duration.clamp(0.0, cap) };
    let total = ent + ext;
    let max_sum = dur * 0.8;
    if total > max_sum && total > 1e-9 {
        let k = max_sum / total;
        ent *= k;
        ext *= k;
    }
    (
        ClipAnimation { r#type: seg.enter.r#type.clone(), duration: ent },
        ClipAnimation { r#type: seg.exit.r#type.clone(), duration: ext },
    )
}

fn apply_animation(st: &mut AnimState, ty: &str, p: f64, is_enter: bool, canvas_w: f64, canvas_h: f64) {
    let e = smooth_unit(p);
    match ty {
        "fade" => st.alpha *= if is_enter { e } else { 1.0 - e },
        "zoom" => {
            st.alpha *= if is_enter { e } else { 1.0 - e };
            st.scale *= if is_enter { 0.86 + 0.14 * e } else { 1.0 - 0.14 * e };
        }
        "slide-up" => {
            if is_enter {
                st.dy += (1.0 - e) * canvas_h * 0.08;
            }
        }
        "slide-down" => {
            if !is_enter {
                st.dy += e * canvas_h * 0.08;
            }
        }
        "slide-left" => {
            if is_enter {
                st.dx += (1.0 - e) * canvas_w * 0.08;
            }
        }
        "slide-right" => {
            if !is_enter {
                st.dx += e * canvas_w * 0.08;
            }
        }
        _ => {}
    }
}

fn animation_at(seg: &Segment, local_out: f64, canvas_w: f64, canvas_h: f64) -> AnimState {
    let mut st = AnimState::default();
    let (enter, exit) = effective_animations(seg);
    let dur = clip_out_duration(seg);
    if enter.r#type != "none" && enter.duration > 0.0 && local_out < enter.duration {
        apply_animation(&mut st, &enter.r#type, local_out / enter.duration, true, canvas_w, canvas_h);
    }
    if exit.r#type != "none" && exit.duration > 0.0 && local_out > dur - exit.duration {
        apply_animation(&mut st, &exit.r#type, (local_out - (dur - exit.duration)) / exit.duration, false, canvas_w, canvas_h);
    }
    st
}

fn sanitize_crop(crop: &CropRect) -> CropRect {
    let w = if crop.w.is_finite() { crop.w.clamp(0.05, 1.0) } else { 1.0 };
    let h = if crop.h.is_finite() { crop.h.clamp(0.05, 1.0) } else { 1.0 };
    let x = if crop.x.is_finite() { crop.x.clamp(0.0, 1.0 - w) } else { 0.0 };
    let y = if crop.y.is_finite() { crop.y.clamp(0.0, 1.0 - h) } else { 0.0 };
    CropRect { x, y, w, h }
}

/// 把裁剪框与点击缩放合并成最终源矩形（与前端 effectiveSourceRect 同步）。
fn effective_source_rect(crop: &CropRect, vis: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    let crop = sanitize_crop(crop);
    let zoom = 1.0 / clamp(vis.2.min(1.0).max(1e-6), 1e-6, 1.0);
    let cx = clamp(vis.0 + vis.2 / 2.0, 0.0, 1.0);
    let cy = clamp(vis.1 + vis.3 / 2.0, 0.0, 1.0);
    let lx = clamp((cx - crop.x) / crop.w, 0.0, 1.0);
    let ly = clamp((cy - crop.y) / crop.h, 0.0, 1.0);
    let lw = (1.0 / zoom).min(1.0);
    let lh = lw;
    let vx = clamp(lx - lw / 2.0, 0.0, 1.0 - lw);
    let vy = clamp(ly - lh / 2.0, 0.0, 1.0 - lh);
    (crop.x + vx * crop.w, crop.y + vy * crop.h, lw * crop.w, lh * crop.h)
}

fn rotation_cover_scale(rotation_deg: f64, aspect: f64) -> f64 {
    let rad = rotation_deg.abs().to_radians();
    let c = rad.cos();
    let s = rad.sin();
    let a = aspect.max(1e-6);
    c + a.max(1.0 / a) * s
}

fn sample_rgb(src: &[u8], sw: u32, sh: u32, nx: f64, ny: f64) -> (f32, f32, f32) {
    if sw == 0 || sh == 0 || src.len() < 3 {
        return (0.0, 0.0, 0.0);
    }
    let x = clamp(nx, 0.0, 1.0) * (sw.saturating_sub(1)) as f64;
    let y = clamp(ny, 0.0, 1.0) * (sh.saturating_sub(1)) as f64;
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(sw - 1);
    let y1 = (y0 + 1).min(sh - 1);
    let tx = (x - x0 as f64) as f32;
    let ty = (y - y0 as f64) as f32;
    let idx = |px: u32, py: u32| ((py as usize * sw as usize + px as usize) * 3).min(src.len().saturating_sub(3));
    let p00 = idx(x0, y0);
    let p10 = idx(x1, y0);
    let p01 = idx(x0, y1);
    let p11 = idx(x1, y1);
    let lerp = |a: u8, b: u8, c: u8, d: u8| -> f32 {
        let top = a as f32 + (b as f32 - a as f32) * tx;
        let bot = c as f32 + (d as f32 - c as f32) * tx;
        top + (bot - top) * ty
    };
    (
        lerp(src[p00], src[p10], src[p01], src[p11]),
        lerp(src[p00 + 1], src[p10 + 1], src[p01 + 1], src[p11 + 1]),
        lerp(src[p00 + 2], src[p10 + 2], src[p01 + 2], src[p11 + 2]),
    )
}

struct ClipFrame<'a> {
    index: usize,
    source_t: f64,
    local_out: f64,
    src: Option<&'a [u8]>,
}

struct Composer {
    w: u32,
    h: u32,
    /// 每条素材各自的布局与「背景 + 阴影 + 样机背框」预合成底图，按素材画幅切换
    bases: Vec<(Layout, Vec<u8>)>,
    /// 每条素材解码帧的原始像素尺寸（rgb24）
    asset_sizes: Vec<(u32, u32)>,
    scene: Scene,
    zoom: ZoomStyle,
    clicks: Vec<ClickEvent>,
    captions: Vec<Caption>,
    titles: Vec<TitleLayer>,
    segments: Vec<Segment>,
    fonts: FontSet,
    cap_cache: HashMap<String, CaptionLayer>,
    title_cache: HashMap<String, TitleRaster>,
    duration: f64,
}

impl Composer {
    /// 渲染单个片段图层：背景 + 内容（裁剪 / 旋转 / 动画 / 调色 / 质感 / 涟漪 / 玻璃描边 / 样机前框），不含字幕。
    fn render_clip(&self, clip: &ClipFrame, timeline_t: f64) -> Vec<u8> {
        let (w, h) = (self.w, self.h);
        let Some(seg) = self.segments.get(clip.index) else {
            return self.bases.first().map(|(_, b)| b.clone()).unwrap_or_default();
        };
        let ai = seg.asset_index.min(self.bases.len().saturating_sub(1));
        let Some((l, base)) = self.bases.get(ai) else {
            return Vec::new();
        };
        let mut canvas = base.clone();
        let anim = animation_at(seg, clip.local_out, w as f64, h as f64);
        let alpha_anim = clamp(anim.alpha, 0.0, 1.0) as f32;
        let (sw0, sh0) = self.asset_sizes.get(ai).copied().unwrap_or((1920, 1080));
        let (sw, sh) = (sw0.max(16), sh0.max(16));
        let sample = zoom_at_for_asset(
            clip.source_t,
            &self.clicks,
            &self.zoom,
            timeline_t,
            self.duration,
            Some(seg.asset_index),
        );
        let vis = visible_rect(sample);
        let crop = sanitize_crop(&seg.crop);
        let eff = effective_source_rect(&crop, vis);

        // 裁剪后的显示矩形：按裁剪内容宽高比等比放进内容区，多出来的部分用深色底衬住
        let crop_aspect = ((eff.2 * sw as f64).max(1.0)) / ((eff.3 * sh as f64).max(1.0));
        let mut vw = l.w;
        let mut vh = l.w / crop_aspect;
        if vh > l.h {
            vh = l.h;
            vw = l.h * crop_aspect;
        }
        let vx = l.x + (l.w - vw) / 2.0;
        let vy = l.y + (l.h - vh) / 2.0;
        let cx = l.x + l.w / 2.0;
        let cy = l.y + l.h / 2.0;
        let rad = (seg.rotation * std::f64::consts::PI) / 180.0;
        let cos_r = rad.cos();
        let sin_r = rad.sin();
        let rot_scale = if seg.rotation.abs() > 1e-6 { rotation_cover_scale(seg.rotation, crop_aspect) } else { 1.0 };

        let anim_scale = anim.scale.max(1e-4) as f32;
        let grade = ColorGrade::from_scene(&self.scene);
        let vig = clamp(self.scene.vignette / 100.0, 0.0, 1.0) * 0.72;
        let grain = clamp(self.scene.grain / 100.0, 0.0, 1.0) as f32;
        let spot_strength = clamp(self.scene.spotlight / 100.0, 0.0, 1.0);
        let frame_seed = (timeline_t * 1000.0).round() as i64;
        let mut spot: Option<(f32, f32, f64)> = None;
        if spot_strength > 0.0 {
            let mut best: Option<(&ClickEvent, f64)> = None;
            for c in &self.clicks {
                if !c.enabled || c.asset_index != seg.asset_index {
                    continue;
                }
                let dt = clip.source_t - c.t;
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
                    let nx = ((c.x - eff.0) / eff.2.max(1e-4)) as f32;
                    let ny = ((c.y - eff.1) / eff.3.max(1e-4)) as f32;
                    spot = Some((nx, ny, fade));
                }
            }
        }

        if let Some(src) = clip.src {
            if src.len() >= (sw * sh * 3) as usize && alpha_anim > 0.001 {
                let stroke = ((w as f64 * 0.0012) as f32).max(1.0);
                let x0 = l.x.floor().max(0.0) as u32;
                let x1 = (l.x + l.w).ceil().min(w as f64).max(0.0) as u32;
                let y0 = l.y.floor().max(0.0) as u32;
                let y1 = (l.y + l.h).ceil().min(h as f64).max(0.0) as u32;
                let (lx, ly, lwf, lhf, lr) = (l.x as f32, l.y as f32, l.w as f32, l.h as f32, l.radius as f32);
                let matte = (11.0f32, 9.0f32, 19.0f32);
                let (vcx, vcy) = (cx as f32, cy as f32);
                for py in y0..y1 {
                    let fy = py as f32 + 0.5;
                    let row = (py * w) as usize * 3;
                    for px in x0..x1 {
                        let fx = px as f32 + 0.5;
                        let d = rrect_dist(fx, fy, lx, ly, lwf, lhf, lr);
                        if d > 0.5 {
                            continue;
                        }
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        if cov <= 0.0 {
                            continue;
                        }
                        // 反解动画变换，得到内容虚拟坐标（此时仍在“未旋转的裁剪框”坐标里）
                        let ux = (fx - vcx - anim.dx as f32) / anim_scale + vcx;
                        let uy = (fy - vcy - anim.dy as f32) / anim_scale + vcy;
                        // 反解翻转 + 旋转 + 铺满放大
                        let mut u1 = ux - vcx;
                        let mut v1 = uy - vcy;
                        if self.scene.flip_h {
                            u1 = -u1;
                        }
                        if self.scene.flip_v {
                            v1 = -v1;
                        }
                        let rx = cx + (u1 as f64 * cos_r + v1 as f64 * sin_r) / rot_scale;
                        let ry = cy + (-(u1 as f64) * sin_r + v1 as f64 * cos_r) / rot_scale;
                        let mut cr = matte.0;
                        let mut cg = matte.1;
                        let mut cb = matte.2;
                        if rx >= vx && rx < vx + vw && ry >= vy && ry < vy + vh {
                            let nx = eff.0 + ((rx - vx) / vw.max(1e-6)) * eff.2;
                            let ny = eff.1 + ((ry - vy) / vh.max(1e-6)) * eff.3;
                            let (mut rf, mut gf, mut bf) = sample_rgb(src, sw, sh, nx, ny);
                            if grade.active {
                                let (gr, gg, gb) = grade.apply(rf as f32, gf as f32, bf as f32);
                                rf = gr as f32;
                                gf = gg as f32;
                                bf = gb as f32;
                            }
                            if vig > 0.0 || grain > 0.0 || spot.is_some() {
                                let mut mul = 1.0f32;
                                if vig > 0.0 {
                                    let nxv = ((ux - (lx + lwf * 0.5)) / (lwf * 0.5).max(1.0)) as f64;
                                    let nyv = ((uy - (ly + lhf * 0.5)) / (lhf * 0.5).max(1.0)) as f64;
                                    let rr = (nxv * nxv + nyv * nyv).sqrt();
                                    let k = smoothstep(0.35, 1.25, rr) * vig * 0.72;
                                    mul *= (1.0 - k) as f32;
                                }
                                if let Some((snx, sny, sfade)) = spot {
                                    // 聚光位置随动画一起缩放 / 位移
                                    let sx0 = lx + snx * lwf;
                                    let sy0 = ly + sny * lhf;
                                    let sx = vcx + (sx0 - vcx) * anim_scale + anim.dx as f32;
                                    let sy = vcy + (sy0 - vcy) * anim_scale + anim.dy as f32;
                                    let dist = ((fx - sx).powi(2) + (fy - sy).powi(2)).sqrt() as f64;
                                    let radius = (lwf.min(lhf) * 0.34) as f64;
                                    let k = smoothstep(radius, radius * 2.0, dist) * spot_strength * 0.68 * sfade;
                                    mul *= (1.0 - k as f32).clamp(0.0, 1.0);
                                }
                                rf *= mul;
                                gf *= mul;
                                bf *= mul;
                                if grain > 0.0 {
                                    let n = hash_noise(px, py, frame_seed);
                                    let delta = n * grain * 22.0;
                                    rf = (rf + delta).clamp(0.0, 255.0);
                                    gf = (gf + delta).clamp(0.0, 255.0);
                                    bf = (bf + delta).clamp(0.0, 255.0);
                                }
                            }
                            cr = rf;
                            cg = gf;
                            cb = bf;
                        }
                        let a = cov * alpha_anim;
                        let di = row + px as usize * 3;
                        if a >= 0.999 {
                            canvas[di] = cr as u8;
                            canvas[di + 1] = cg as u8;
                            canvas[di + 2] = cb as u8;
                        } else {
                            let ia = 1.0 - a;
                            canvas[di] = (canvas[di] as f32 * ia + cr * a) as u8;
                            canvas[di + 1] = (canvas[di + 1] as f32 * ia + cg * a) as u8;
                            canvas[di + 2] = (canvas[di + 2] as f32 * ia + cb * a) as u8;
                        }
                    }
                }
                // ---------- 玻璃描边 ----------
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
                            blend_px(&mut canvas, row + px as usize * 3, 255.0, 255.0, 255.0, 0.10 * band * alpha_anim);
                        }
                    }
                }
            }
        }

        // ---------- 点击涟漪（跟随裁剪 / 旋转 / 动画） ----------
        if self.scene.show_clicks && alpha_anim > 0.001 && clip.src.is_some() {
            let unit = vw.min(vh);
            for c in &self.clicks {
                if !c.enabled || c.asset_index != seg.asset_index {
                    continue;
                }
                let dt = clip.source_t - c.t;
                if !(0.0..=0.72).contains(&dt) {
                    continue;
                }
                let nx = (c.x - eff.0) / eff.2.max(1e-4);
                let ny = (c.y - eff.1) / eff.3.max(1e-4);
                if nx < -0.04 || nx > 1.04 || ny < -0.04 || ny > 1.04 {
                    continue;
                }
                let p = clamp(dt / 0.72, 0.0, 1.0);
                let eased = 1.0 - (1.0 - p).powi(3);
                let alpha = ((1.0 - p).powf(1.4) as f32) * alpha_anim;
                let mut px0 = vx + clamp(nx, 0.0, 1.0) * vw;
                let mut py0 = vy + clamp(ny, 0.0, 1.0) * vh;
                let dx = (px0 - cx) * rot_scale;
                let dy = (py0 - cy) * rot_scale;
                px0 = cx + dx * cos_r - dy * sin_r;
                py0 = cy + dx * sin_r + dy * cos_r;
                px0 = cx + (px0 - cx) * anim_scale as f64 + anim.dx;
                py0 = cy + (py0 - cy) * anim_scale as f64 + anim.dy;

                let cxp = px0 as f32;
                let cyp = py0 as f32;
                let ring_r = ((0.014 + 0.05 * eased) * unit) as f32;
                let ring_lw = ((unit * 0.0075) as f32).max(1.5);
                let dot_r = (unit * 0.011) as f32;
                let inner_r = ring_r * 0.55;
                let ext = inner_r + 1.5;
                draw_clipped(&mut canvas, w, h, l, cxp - ext, cyp - ext, cxp + ext, cyp + ext, |fx, fy| {
                    let dist = ((fx - cxp).powi(2) + (fy - cyp).powi(2)).sqrt();
                    let cov = (0.5 + inner_r - dist).clamp(0.0, 1.0);
                    (46.0, 107.0, 255.0, 0.16 * alpha * cov)
                });
                let ext = ring_r + ring_lw + 1.5;
                draw_clipped(&mut canvas, w, h, l, cxp - ext, cyp - ext, cxp + ext, cyp + ext, |fx, fy| {
                    let dist = ((fx - cxp).powi(2) + (fy - cyp).powi(2)).sqrt();
                    let cov = (0.5 + ring_lw / 2.0 - (dist - ring_r).abs()).clamp(0.0, 1.0);
                    (86.0, 136.0, 255.0, 0.9 * alpha * cov)
                });
                let ext = dot_r + 1.5;
                draw_clipped(&mut canvas, w, h, l, cxp - ext, cyp - ext, cxp + ext, cyp + ext, |fx, fy| {
                    let dist = ((fx - cxp).powi(2) + (fy - cyp).powi(2)).sqrt();
                    let cov = (0.5 + dot_r - dist).clamp(0.0, 1.0);
                    (255.0, 255.0, 255.0, 0.95 * alpha * cov)
                });
            }
        }
        draw_frame_front(&mut canvas, w, h, l);
        canvas
    }

    /// 合成一帧：叠加转场（叠化 / 闪黑 / 闪白 / 推屏）、字幕与画面外框。
    fn render(&mut self, timeline_t: f64, clips: &[ClipFrame], transition: Option<(&str, f64)>) -> Vec<u8> {
        let (w, h) = (self.w, self.h);
        let mut canvas = if clips.len() >= 2 && transition.is_some() {
            let prev_canvas = self.render_clip(&clips[0], timeline_t);
            let next_canvas = self.render_clip(&clips[1], timeline_t);
            let (ty, p) = transition.unwrap();
            let p = clamp(p, 0.0, 1.0);
            match ty {
                "dissolve" => {
                    let mut out = prev_canvas;
                    for i in 0..out.len() {
                        out[i] = (out[i] as f64 * (1.0 - p) + next_canvas[i] as f64 * p).round().clamp(0.0, 255.0) as u8;
                    }
                    out
                }
                "black" | "white" => {
                    let mut out = if p < 0.5 { prev_canvas } else { next_canvas };
                    let c = if ty == "black" { 0.0f64 } else { 255.0f64 };
                    let a = if p < 0.5 { p * 2.0 } else { (1.0 - p) * 2.0 };
                    if a > 0.0001 {
                        for v in out.iter_mut() {
                            *v = (*v as f64 * (1.0 - a) + c * a).round().clamp(0.0, 255.0) as u8;
                        }
                    }
                    out
                }
                "push-left" | "push-right" => {
                    let dir = if ty == "push-left" { 1.0 } else { -1.0 };
                    let push_ai = clips
                        .last()
                        .and_then(|c| self.segments.get(c.index))
                        .map(|seg| seg.asset_index.min(self.bases.len().saturating_sub(1)))
                        .unwrap_or(0);
                    let mut out = self
                        .bases
                        .get(push_ai)
                        .map(|(_, b)| b.clone())
                        .unwrap_or_else(|| vec![0u8; (w as usize) * (h as usize) * 3]);
                    let shift_prev = -dir * p * w as f64;
                    let shift_next = dir * (1.0 - p) * w as f64;
                    for (src_canvas, dx) in [(&prev_canvas, shift_prev), (&next_canvas, shift_next)] {
                        let offset = dx.round() as i64;
                        let (sx_lo, sx_hi) = if offset >= 0 { (0i64, w as i64) } else { (-offset, w as i64) };
                        let sx_hi = sx_hi.min(w as i64 - offset);
                        let sx_lo = sx_lo.max(0);
                        if sx_lo >= sx_hi {
                            continue;
                        }
                        for y in 0..h {
                            let row = (y as usize * w as usize) * 3;
                            for sx in sx_lo..sx_hi {
                                let tx = sx + offset;
                                if tx < 0 || tx >= w as i64 {
                                    continue;
                                }
                                let si = row + sx as usize * 3;
                                let di = row + tx as usize * 3;
                                out[di..di + 3].copy_from_slice(&src_canvas[si..si + 3]);
                            }
                        }
                    }
                    out
                }
                _ => next_canvas,
            }
        } else if let Some(clip) = clips.last() {
            self.render_clip(clip, timeline_t)
        } else {
            self.bases.first().map(|(_, b)| b.clone()).unwrap_or_default()
        };

        // ---------- 字幕（转场期间只画一次，避免重影） ----------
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

        // ---------- 独立标题图层（叠在画面与字幕之上） ----------
        for title in &self.titles {
            let Some(anim) = title_anim_state(title, timeline_t) else { continue };
            if title.text.trim().is_empty() && title.subtext.trim().is_empty() {
                continue;
            }
            if !self.title_cache.contains_key(&title.id) {
                if let Some(raster) = build_title_raster(wf, hf, title, &self.fonts) {
                    self.title_cache.insert(title.id.clone(), raster);
                }
            }
            if let Some(raster) = self.title_cache.get(&title.id) {
                composite_title(&mut canvas, w, h, raster, title, anim);
            }
        }
        canvas
    }
}

/* ============================ 音频滤镜 ============================ */

fn atempo_filters(speed: f64) -> Vec<String> {
    let mut v = speed.clamp(SPEED_MIN, SPEED_MAX);
    let mut out = Vec::new();
    while v > 2.0 + 1e-9 {
        out.push("atempo=2.0".to_string());
        v /= 2.0;
    }
    while v < 0.5 - 1e-9 {
        out.push("atempo=0.5".to_string());
        v /= 0.5;
    }
    if (v - 1.0).abs() > 1e-4 {
        out.push(format!("atempo={:.4}", v));
    }
    if out.is_empty() {
        out.push("atempo=1.0".to_string());
    }
    out
}

/// 逐段处理原声：裁剪 → 保音高变速 → 对齐成片时长 → 原声音量 → 转场处淡入淡出 → 延迟到片段起点 → 重叠混音。
/// 逐段生成原声滤镜：每个片段按自己的 asset_index 取对应输入音轨。
/// asset_inputs[i] 为 None 表示第 i 条素材没有可用原声（无音轨或工程静音）。
fn build_audio_filter_multi(project: &Project, asset_inputs: &[Option<usize>]) -> Option<(String, String)> {
    let (spans, _) = build_timeline_layout(&project.segments);
    let gain = clamp(project.original_volume / 100.0, 0.0, 2.0);
    let mut parts: Vec<String> = Vec::new();
    let mut labels: Vec<String> = Vec::new();
    let mut idx = 0usize;
    for (i, span) in spans.iter().enumerate() {
        let seg = &project.segments[span.index];
        let out_dur = clip_out_duration(seg);
        if out_dur <= 0.02 {
            continue;
        }
        let Some(Some(input_index)) = asset_inputs.get(seg.asset_index) else {
            continue;
        };
        let start = seg.start.max(0.0);
        let end = seg.end.max(start + 0.01);
        let speed = clip_speed(seg);
        let mut chain = format!(
            "[{}:a]atrim=start={:.4}:end={:.4},asetpts=PTS-STARTPTS",
            input_index, start, end
        );
        for f in atempo_filters(speed) {
            chain.push(',');
            chain.push_str(&f);
        }
        // 不同素材的原声音轨可能采样率 / 声道数不同：统一转成 48k 立体声浮点再混合
        chain.push_str(",aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo");
        // apad 补静音到准确成片时长，再裁掉 atempo 造成的毫秒级偏差
        chain.push_str(&format!(
            ",apad=whole_dur={:.4},atrim=start=0:end={:.4},asetpts=PTS-STARTPTS,volume={:.3}",
            out_dur, out_dur, gain
        ));
        let fade_in = if span.transition_duration > 0.001 { span.transition_duration.min(out_dur * 0.5) } else { 0.0 };
        let fade_out = spans
            .get(i + 1)
            .map(|n| if n.transition_duration > 0.001 { n.transition_duration.min(out_dur * 0.5) } else { 0.0 })
            .unwrap_or(0.0);
        if fade_in > 0.0 {
            chain.push_str(&format!(",afade=t=in:st=0:d={:.4}", fade_in));
        }
        if fade_out > 0.0 {
            chain.push_str(&format!(",afade=t=out:st={:.4}:d={:.4}", (out_dur - fade_out).max(0.0), fade_out));
        }
        let delay_ms = (span.start.max(0.0) * 1000.0).round() as u64;
        if delay_ms > 0 {
            chain.push_str(&format!(",adelay=delays={}:all=1", delay_ms));
        }
        chain.push_str(&format!("[s{}]", idx));
        parts.push(chain);
        labels.push(format!("[s{}]", idx));
        idx += 1;
    }
    if labels.is_empty() {
        return None;
    }
    if idx == 1 {
        parts.push(format!("{}anull[aout]", labels[0]));
    } else {
        parts.push(format!("{}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0[aout]", labels.join(""), idx));
    }
    Some((parts.join(";"), "[aout]".to_string()))
}

/// 兼容单素材调用：所有片段共用同一个原声输入。
#[cfg(test)]
fn build_audio_filter(project: &Project, input_index: usize) -> Option<(String, String)> {
    build_audio_filter_multi(project, &[Some(input_index)])
}

fn build_mix_audio_filter_multi(
    project: &Project,
    orig_inputs: Option<&[Option<usize>]>,
    music_idx: Option<usize>,
    total_duration: f64,
) -> Option<(String, String)> {
    let mut parts: Vec<String> = Vec::new();
    let orig_label = orig_inputs.and_then(|inputs| {
        build_audio_filter_multi(project, inputs).map(|(f, label)| {
            parts.push(f);
            label
        })
    });
    let music_label = music_idx.map(|idx| {
        let music = project.music.as_ref();
        let vol = music.map(|m| m.volume).unwrap_or(80.0).clamp(0.0, 100.0) / 100.0;
        let dur = total_duration.max(0.05);
        let mut chain = format!(
            "[{}:a]atrim=start=0:end={:.4},asetpts=PTS-STARTPTS,volume={:.3}",
            idx, dur, vol
        );
        let fi = music.map(|m| m.fade_in.max(0.0)).unwrap_or(0.0).min(dur);
        let fo = music.map(|m| m.fade_out.max(0.0)).unwrap_or(0.0).min(dur);
        if fi > 0.001 {
            chain.push_str(&format!(",afade=t=in:st=0:d={:.4}", fi));
        }
        if fo > 0.001 {
            chain.push_str(&format!(",afade=t=out:st={:.4}:d={:.4}", (dur - fo).max(0.0), fo));
        }
        chain.push_str("[mout]");
        parts.push(chain);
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

#[cfg(test)]
fn build_mix_audio_filter(
    project: &Project,
    orig_idx: Option<usize>,
    music_idx: Option<usize>,
    total_duration: f64,
) -> Option<(String, String)> {
    let inputs = orig_idx.map(|i| vec![Some(i)]);
    build_mix_audio_filter_multi(project, inputs.as_deref(), music_idx, total_duration)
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

fn emit_progress<F: Fn(ExportProgress) + ?Sized>(progress: &F, percent: u32, stage: &str, message: Option<String>) {
    progress(ExportProgress { percent, stage: stage.into(), message });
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

/// 每个片段按需启动一个顺序解码器，导出时只保留当前活跃（最多两段）的解码进程。
/// 不同片段可以来自不同分辨率 / 帧率的素材，因此帧率与缓冲区尺寸随起始素材确定。
struct SegmentFeed {
    decoder: Option<Decoder>,
    first_idx: i64,
    cur_idx: i64,
    eof: bool,
    got_any: bool,
    buf: Vec<u8>,
    fps: f64,
}

impl SegmentFeed {
    fn new() -> Self {
        Self {
            decoder: None,
            first_idx: 0,
            cur_idx: 0,
            eof: false,
            got_any: false,
            buf: Vec::new(),
            fps: 30.0,
        }
    }

    fn ensure_started(
        &mut self,
        ffmpeg: &Path,
        video: &Path,
        seg_start: f64,
        src_fps: f64,
        frame_w: u32,
        frame_h: u32,
    ) -> Result<(), String> {
        if self.decoder.is_some() {
            return Ok(());
        }
        let fps = if src_fps > 0.5 { src_fps } else { 30.0 };
        let seek = (seg_start - 0.4).max(0.0);
        let first_idx = (seek * fps).round() as i64;
        let decoder = Decoder::spawn(ffmpeg, video, seek)?;
        self.decoder = Some(decoder);
        self.first_idx = first_idx;
        self.cur_idx = first_idx;
        self.eof = false;
        self.got_any = false;
        self.fps = fps;
        self.buf
            .resize((frame_w.max(1) as usize) * (frame_h.max(1) as usize) * 3, 0);
        Ok(())
    }

    /// 读取到最接近 src_t 的源帧；素材耗尽时保持最后一帧，完全解不出时返回 None。
    fn frame_at(&mut self, src_t: f64) -> Option<&[u8]> {
        let target = ((src_t.max(0.0) * self.fps).floor() as i64).max(self.first_idx);
        if !self.got_any && !self.eof {
            let ok = match self.decoder.as_mut() {
                Some(d) => d.read_frame(&mut self.buf),
                None => false,
            };
            self.got_any = ok;
            self.eof = !ok;
        }
        while self.got_any && !self.eof && self.cur_idx < target {
            let ok = match self.decoder.as_mut() {
                Some(d) => d.read_frame(&mut self.buf),
                None => false,
            };
            if ok {
                self.cur_idx += 1;
            } else {
                self.eof = true;
            }
        }
        if self.got_any {
            Some(&self.buf)
        } else {
            None
        }
    }

    fn stop(&mut self) {
        if let Some(d) = self.decoder.take() {
            d.kill();
        }
    }
}

fn get_two_mut<T>(items: &mut [T], i: usize, j: usize) -> (&mut T, &mut T) {
    debug_assert!(i != j && i < items.len() && j < items.len());
    if i < j {
        let (a, b) = items.split_at_mut(j);
        (&mut a[i], &mut b[0])
    } else {
        let (a, b) = items.split_at_mut(i);
        (&mut b[0], &mut a[j])
    }
}

/// 素材自身的像素尺寸（按素材各自画幅渲染，不再要求所有素材同分辨率）。
fn asset_pixel_size(asset: &Asset) -> (u32, u32) {
    if asset.width > 0 && asset.height > 0 {
        (asset.width, asset.height)
    } else {
        (1920, 1080)
    }
}

/// 素材自身的帧率，用于按源时间定位解码帧。
fn asset_frame_rate(asset: &Asset) -> f64 {
    if asset.fps > 0.5 { asset.fps } else { 30.0 }
}

pub fn export_project<F: Fn(ExportProgress) + ?Sized>(
    project: &Project,
    options: &ExportOptions,
    paths: &AppPaths,
    cancel: Arc<AtomicBool>,
    on_progress: &F,
) -> Result<String, String> {
    let ffmpeg = ffmpeg_or_err(paths)?;
    let dir = paths.project_dir(&project.id);
    let assets = project.asset_list();
    for (i, asset) in assets.iter().enumerate() {
        let p = dir.join(&asset.file);
        if !p.is_file() {
            return Err(format!(
                "找不到第 {} 条素材文件（{}），可能已被移动或删除。",
                i + 1,
                asset.file
            ));
        }
    }
    let out_path = PathBuf::from(&options.out_path);
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::remove_file(&out_path);

    emit_progress(on_progress, 0, "准备素材", Some("读取工程与素材".into()));

    // ---------- 仅音频导出 ----------
    if options.format == "m4a" {
        let music_path = resolve_music_path(&dir, project)?;
        let any_asset_audio = assets.iter().any(|a| a.has_audio);
        let mut asset_inputs: Vec<Option<usize>> = vec![None; assets.len()];
        let mut next_input = 0usize;
        let mut cmd = command(&ffmpeg);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
        if !project.audio_mute {
            for (i, asset) in assets.iter().enumerate() {
                if asset.has_audio {
                    cmd.arg("-i").arg(dir.join(&asset.file));
                    asset_inputs[i] = Some(next_input);
                    next_input += 1;
                }
            }
        }
        let has_original = asset_inputs.iter().any(|x| x.is_some());
        if !has_original && music_path.is_none() {
            return Err(if project.audio_mute {
                "工程已静音原声且没有配乐，请先关闭「静音原声」或添加音乐再导出音频。".into()
            } else if !any_asset_audio {
                "工程里的素材都没有音轨，且没有配乐，无法只导出音频。".into()
            } else {
                "源视频没有音轨且没有配乐，无法只导出音频。".into()
            });
        }
        let (_, total_duration) = build_timeline_layout(&project.segments);
        let mut music_idx = None;
        if let Some(mp) = &music_path {
            cmd.args(["-stream_loop", "-1", "-i"]).arg(mp);
            music_idx = Some(next_input);
        }
        let (filter, label) = build_mix_audio_filter_multi(
            project,
            if has_original { Some(asset_inputs.as_slice()) } else { None },
            music_idx,
            total_duration,
        )
        .ok_or_else(|| "时间线为空，无法导出音频。".to_string())?;
        emit_progress(on_progress, 30, "处理音轨", None);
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
                        emit_progress(on_progress, last_percent, "处理音轨", None);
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
        emit_progress(on_progress, 100, "封装完成", None);
        return Ok(out_path.to_string_lossy().to_string());
    }

    // ---------- 视频导出 ----------
    #[allow(non_snake_case)]
    let (W, H) = canvas_size(&project.scene.ratio, options.height);
    let out_fps = clamp_out_fps(options.fps);
    let frame_spans = build_frame_layout(&project.segments, out_fps as f64);
    let total_frames: u64 = frame_spans.iter().map(|s| s.end_f).max().unwrap_or(0);
    if total_frames == 0 {
        return Err("时间线为空，请先在时间线上保留至少一段画面。".into());
    }
    // 多素材可以各自拥有不同画幅与帧率：每条素材按自己的宽高比算布局与背景/样机底图，
    // 解码时保留各自原始像素尺寸，导出逐帧切换对应底图与取样尺寸。
    let base_bg = build_background(W, H, &project.scene, Some(&dir));
    let mut bases: Vec<(Layout, Vec<u8>)> = Vec::with_capacity(assets.len());
    let mut asset_sizes: Vec<(u32, u32)> = Vec::with_capacity(assets.len());
    for asset in &assets {
        let (aw, ah) = asset_pixel_size(asset);
        let layout = compute_layout(W, H, &project.scene, aw as f64 / ah.max(1) as f64);
        let mut base = base_bg.clone();
        draw_shadow(&mut base, W, H, &layout);
        draw_frame_back(&mut base, W, H, &layout);
        bases.push((layout, base));
        asset_sizes.push((aw, ah));
    }
    let mut composer = Composer {
        w: W,
        h: H,
        bases,
        asset_sizes,
        scene: project.scene.clone(),
        zoom: project.zoom.clone(),
        clicks: project.clicks.clone(),
        captions: project.captions.clone(),
        titles: project.titles.clone(),
        segments: project.segments.clone(),
        fonts: FontSet::load(),
        cap_cache: HashMap::new(),
        title_cache: HashMap::new(),
        duration: total_frames as f64 / out_fps as f64,
    };

    let music_path = resolve_music_path(&dir, project)?;
    let total_duration = total_frames as f64 / out_fps as f64;

    // 启动编码器
    let mut enc = command(&ffmpeg);
    enc.args([
        "-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s",
        &format!("{W}x{H}"), "-r", &out_fps.to_string(), "-i", "pipe:0",
    ]);
    let mut next_input = 1usize;
    let mut asset_inputs: Vec<Option<usize>> = vec![None; assets.len()];
    if !project.audio_mute {
        for (i, asset) in assets.iter().enumerate() {
            if asset.has_audio {
                enc.arg("-i").arg(dir.join(&asset.file));
                asset_inputs[i] = Some(next_input);
                next_input += 1;
            }
        }
    }
    let has_original_audio = asset_inputs.iter().any(|x| x.is_some());
    let music_input = if let Some(mp) = &music_path {
        enc.args(["-stream_loop", "-1", "-i"]).arg(mp);
        let idx = next_input;
        let _ = idx;
        Some(idx)
    } else {
        None
    };
    let audio_filter = build_mix_audio_filter_multi(
        project,
        if has_original_audio { Some(asset_inputs.as_slice()) } else { None },
        music_input,
        total_duration,
    );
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
            "-c:v", "libx264", "-preset", x264_preset_for_fps(out_fps), "-crf", &crf, "-pix_fmt", "yuv420p",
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

    let mut done: u64 = 0;
    let mut last_percent: i64 = -1;
    emit_progress(on_progress, 1, "合成画面", Some("逐帧合成画面、运镜与字幕".into()));

    // 逐帧按成片时间线取活跃片段：普通帧 1 路，转场重叠帧 2 路（前一段尾 + 后一段头）。
    let mut feeds: Vec<SegmentFeed> = (0..project.segments.len()).map(|_| SegmentFeed::new()).collect();
    for frame_idx in 0..total_frames {
        if cancel.load(Ordering::Relaxed) {
            for f in feeds.iter_mut() {
                f.stop();
            }
            let _ = encoder.kill();
            let _ = std::fs::remove_file(&out_path);
            return Err("已取消导出".into());
        }
        let active = active_frame_spans(&frame_spans, frame_idx);
        if active.is_empty() {
            continue;
        }
        for &si in &active {
            let seg = &project.segments[si];
            let seg_start = seg.start;
            let seg_asset = assets.get(seg.asset_index).unwrap_or(&assets[0]);
            let seg_video_path = dir.join(&seg_asset.file);
            let seg_fps = asset_frame_rate(seg_asset);
            let (seg_w, seg_h) = asset_pixel_size(seg_asset);
            if let Err(e) = feeds[si].ensure_started(&ffmpeg, &seg_video_path, seg_start, seg_fps, seg_w, seg_h) {
                for f in feeds.iter_mut() {
                    f.stop();
                }
                let _ = encoder.kill();
                let _ = std::fs::remove_file(&out_path);
                return Err(e);
            }
        }
        let timeline_t = frame_idx as f64 / out_fps as f64;
        let prepared: Vec<(usize, f64, f64)> = active
            .iter()
            .map(|&si| {
                let sp = &frame_spans[si];
                let local_out = (frame_idx.saturating_sub(sp.start_f)) as f64 / out_fps as f64;
                let src_t = (sp.source_start + local_out * sp.speed).clamp(sp.source_start, sp.source_end);
                (si, src_t, local_out)
            })
            .collect();

        let frame = if prepared.len() == 2 {
            let (i0, src0, lo0) = prepared[0];
            let (i1, src1, lo1) = prepared[1];
            let (f0, f1) = get_two_mut(&mut feeds, i0, i1);
            let s0 = f0.frame_at(src0);
            let s1 = f1.frame_at(src1);
            let clips = [
                ClipFrame { index: frame_spans[i0].index, source_t: src0, local_out: lo0, src: s0 },
                ClipFrame { index: frame_spans[i1].index, source_t: src1, local_out: lo1, src: s1 },
            ];
            let next_sp = &frame_spans[i1];
            let transition = if next_sp.td_f > 0 && frame_idx >= next_sp.start_f && frame_idx < next_sp.start_f + next_sp.td_f {
                let progress = (frame_idx - next_sp.start_f) as f64 / next_sp.td_f as f64;
                Some((next_sp.transition_type.as_str(), progress))
            } else {
                None
            };
            composer.render(timeline_t, &clips, transition)
        } else {
            let (i0, src0, lo0) = prepared[0];
            let s0 = feeds[i0].frame_at(src0);
            let clips = [ClipFrame { index: frame_spans[i0].index, source_t: src0, local_out: lo0, src: s0 }];
            composer.render(timeline_t, &clips, None)
        };
        if enc_stdin.write_all(&frame).is_err() {
            for f in feeds.iter_mut() {
                f.stop();
            }
            let _ = encoder.wait();
            let _ = std::fs::remove_file(&out_path);
            return Err("编码器意外退出，导出失败。".into());
        }
        done += 1;
        let percent = ((done as f64 / total_frames as f64) * 97.0) as i64 + 2;
        if percent != last_percent && (percent % 2 == 0 || done == total_frames) {
            last_percent = percent;
            emit_progress(on_progress, percent.min(99) as u32, "合成画面", None);
        }
    }
    for f in feeds.iter_mut() {
        f.stop();
    }
    drop(enc_stdin);
    emit_progress(on_progress, 99, "封装完成", Some("正在写入 MP4 容器".into()));
    let status = encoder.wait().map_err(|e| format!("等待编码器失败: {e}"))?;
    if !status.success() || !out_path.is_file() {
        let _ = std::fs::remove_file(&out_path);
        return Err("FFmpeg 编码失败，请检查磁盘空间与素材完整性。".into());
    }
    emit_progress(on_progress, 100, "封装完成", None);
    Ok(out_path.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(id: &str, t: f64, x: f64, y: f64) -> ClickEvent {
        ClickEvent { id: id.into(), t, x, y, button: "left".into(), enabled: true, asset_index: 0 }
    }

    fn style(mode: &str) -> ZoomStyle {
        ZoomStyle { enabled: true, mode: mode.into(), scale: 1.9, dwell: 2.4, easing: "silky".into() }
    }

    fn seg(id: &str, start: f64, end: f64) -> Segment {
        Segment { id: id.into(), start, end, ..Default::default() }
    }

    fn project_with_segments(segments: Vec<Segment>) -> Project {
        let asset = Asset { file: "v.mp4".into(), name: "测试素材".into(), width: 1920, height: 1080, duration: 12.0, fps: 30.0, has_audio: true };
        Project {
            id: "p".into(),
            name: "测试".into(),
            created_at: String::new(),
            updated_at: String::new(),
            asset: asset.clone(),
            assets: vec![asset],
            clicks: vec![],
            segments,
            captions: vec![],
            titles: vec![],
            markers: vec![],
            scene: Scene::default(),
            zoom: ZoomStyle::default(),
            audio_mute: false,
            original_volume: 100.0,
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
        assert!(filter.contains("amix=inputs=2:duration=longest:dropout_transition=0:normalize=0[aout]"));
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
    fn high_fps_export_uses_faster_x264_preset() {
        assert_eq!(x264_preset_for_fps(30), "medium");
        assert_eq!(x264_preset_for_fps(60), "medium");
        assert_eq!(x264_preset_for_fps(99), "medium");
        assert_eq!(x264_preset_for_fps(100), "superfast");
        assert_eq!(x264_preset_for_fps(165), "superfast");
        assert_eq!(x264_preset_for_fps(180), "ultrafast");
        assert_eq!(x264_preset_for_fps(240), "ultrafast");
    }

    #[test]
    fn export_fps_is_clamped_to_continuous_range() {
        assert_eq!(clamp_out_fps(0), 15);
        assert_eq!(clamp_out_fps(14), 15);
        assert_eq!(clamp_out_fps(30), 30);
        assert_eq!(clamp_out_fps(47), 47);
        assert_eq!(clamp_out_fps(60), 60);
        assert_eq!(clamp_out_fps(61), 61);
        assert_eq!(clamp_out_fps(120), 120);
        assert_eq!(clamp_out_fps(165), 165);
        assert_eq!(clamp_out_fps(185), 185);
        assert_eq!(clamp_out_fps(240), 240);
        assert_eq!(clamp_out_fps(241), 240);
        assert_eq!(clamp_out_fps(480), 240);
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
            fade_in: 0.0,
            fade_out: 0.0,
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
            fade_in: 0.0,
            fade_out: 0.0,
            library_id: String::new(),
        });
        let (filter, label) = build_mix_audio_filter(&p, Some(0), Some(1), 3.0).unwrap();
        assert_eq!(label, "[amixout]");
        assert!(filter.contains("apad=whole_dur=2.0000"));
        assert!(filter.contains("[aout][mout]amix=inputs=2:duration=longest:dropout_transition=0:normalize=0,alimiter=limit=0.96[amixout]"));
        let (solo, solo_label) = build_mix_audio_filter(&p, Some(0), None, 3.0).unwrap();
        assert_eq!(solo_label, "[aout]");
        assert!(!solo.contains("alimiter"));
        assert!(!solo.contains("[mout]"));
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
    #[test]
    fn speed_scales_output_duration_and_frames() {
        let mut a = seg("a", 0.0, 4.0);
        a.speed = 2.0;
        assert!((clip_out_duration(&a) - 2.0).abs() < 1e-9);
        let spans = build_frame_layout(&[a], 30.0);
        assert_eq!(spans[0].dur_f, 60);
        assert!((clip_speed(&Segment { speed: 99.0, ..Default::default() }) - 4.0).abs() < 1e-9);
        assert!((clip_speed(&Segment { speed: 0.01, ..Default::default() }) - 0.25).abs() < 1e-9);
    }

    #[test]
    fn transition_overlaps_and_shortens_timeline() {
        let mut b = seg("b", 4.0, 6.0);
        b.transition = ClipTransition { r#type: "dissolve".into(), duration: 0.5 };
        let segs = vec![seg("a", 0.0, 2.0), b];
        let (layout, total) = build_timeline_layout(&segs);
        assert!((total - 3.5).abs() < 1e-9);
        assert!((layout[1].start - 1.5).abs() < 1e-9);
        assert!((layout[1].transition_duration - 0.5).abs() < 1e-9);
        let fps = 30.0;
        let spans = build_frame_layout(&segs, fps);
        assert_eq!(spans[0].dur_f, 60);
        assert_eq!(spans[1].start_f, 45);
        assert_eq!(spans[1].td_f, 15);
        assert_eq!(spans[1].end_f, 105);
        assert_eq!(active_frame_spans(&spans, 44), vec![0]);
        assert_eq!(active_frame_spans(&spans, 45), vec![0, 1]);
        assert_eq!(active_frame_spans(&spans, 59), vec![0, 1]);
        assert_eq!(active_frame_spans(&spans, 60), vec![1]);
        assert_eq!(active_frame_spans(&spans, 104), vec![1]);
    }

    #[test]
    fn transition_clamps_to_half_of_shorter_clip() {
        let mut b = seg("b", 4.0, 4.6); // 0.6s
        b.transition = ClipTransition { r#type: "push-left".into(), duration: 1.5 };
        let segs = vec![seg("a", 0.0, 2.0), b];
        let td = effective_transition_duration(&segs, 1);
        assert!((td - 0.3).abs() < 1e-9, "got {}", td);
        // 片段太短、一半不足 0.2s 时直接不加转场
        let mut c = seg("c", 4.0, 4.2);
        c.transition = ClipTransition { r#type: "dissolve".into(), duration: 0.5 };
        let segs2 = vec![seg("a", 0.0, 2.0), c];
        assert_eq!(effective_transition_duration(&segs2, 1), 0.0);
    }

    #[test]
    fn animation_state_respects_clip_cap_and_slides() {
        let mut a = seg("a", 0.0, 2.0);
        a.enter = ClipAnimation { r#type: "fade".into(), duration: 0.5 };
        a.exit = ClipAnimation { r#type: "slide-right".into(), duration: 0.5 };
        let start = animation_at(&a, 0.0, 1000.0, 500.0);
        assert!(start.alpha.abs() < 1e-6);
        assert!(start.dx.abs() < 1e-6);
        let mid = animation_at(&a, 1.0, 1000.0, 500.0);
        assert!((mid.alpha - 1.0).abs() < 1e-6);
        let end = animation_at(&a, 1.85, 1000.0, 500.0);
        assert!(end.dx > 40.0 && end.dx < 80.0, "slide-right dx = {}", end.dx);
        // 过长动画被压到片段 40%：2 秒片段里入场 fade 最长 0.8s
        a.enter.duration = 5.0;
        let (enter, exit) = effective_animations(&a);
        assert!(enter.duration <= 0.8 + 1e-9);
        assert!(exit.duration <= 0.8 + 1e-9);
    }

    #[test]
    fn crop_rect_is_clamped_and_rotation_cover_scales() {
        let c = sanitize_crop(&CropRect { x: 0.9, y: -1.0, w: 2.0, h: 0.0 });
        assert!((c.w - 1.0).abs() < 1e-9 && (c.x - 0.0).abs() < 1e-9);
        assert!((c.h - 0.05).abs() < 1e-9 && c.y >= 0.0 && c.y <= 1.0 - c.h + 1e-9);
        let eff = effective_source_rect(&CropRect { x: 0.25, y: 0.0, w: 0.5, h: 1.0 }, (0.4, 0.0, 0.2, 0.2));
        assert!(eff.0 >= 0.25 - 1e-9 && eff.0 + eff.2 <= 0.75 + 1e-9);
        assert!(rotation_cover_scale(45.0, 16.0 / 9.0) > 1.0);
        assert!((rotation_cover_scale(0.0, 1.5) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn original_audio_applies_speed_volume_and_transition_fades() {
        let mut a = seg("a", 0.0, 4.0);
        a.speed = 2.0;
        let mut b = seg("b", 6.0, 8.0);
        b.transition = ClipTransition { r#type: "dissolve".into(), duration: 0.5 };
        let mut p = project_with_segments(vec![a, b]);
        p.original_volume = 150.0;
        let (filter, label) = build_audio_filter(&p, 1).unwrap();
        assert_eq!(label, "[aout]");
        assert!(filter.contains("atempo=2.0"));
        assert!(filter.contains("volume=1.500"));
        assert!(filter.contains("afade=t=out:st=1.5000:d=0.5000"));
        assert!(filter.contains("afade=t=in:st=0:d=0.5000"));
        assert_eq!(filter.matches("adelay=delays=1500:all=1").count(), 1);
        assert!(!filter.contains("adelay=delays=3500"));
        assert!(filter.contains("amix=inputs=2:duration=longest"));
        // 0.25× 慢动作使用两级 atempo 保持音高
        let mut slow = seg("slow", 0.0, 1.0);
        slow.speed = 0.25;
        let chain = atempo_filters(clip_speed(&slow)).join(",");
        assert_eq!(chain, "atempo=0.5,atempo=0.5000");
    }

    #[test]
    fn music_fade_in_and_out_are_applied() {
        let mut p = project_with_segments(vec![seg("a", 0.0, 5.0)]);
        p.music = Some(MusicTrack {
            file: "music.mp3".into(),
            name: "配乐".into(),
            duration: 30.0,
            volume: 80.0,
            fade_in: 1.0,
            fade_out: 1.5,
            library_id: String::new(),
        });
        let (filter, label) = build_mix_audio_filter(&p, None, Some(1), 5.0).unwrap();
        assert_eq!(label, "[mout]");
        assert!(filter.contains("afade=t=in:st=0:d=1.0000"));
        assert!(filter.contains("afade=t=out:st=3.5000:d=1.5000"));
    }


    #[test]
    fn heterogeneous_assets_keep_own_size_and_fps() {
        let a = Asset { file: "a.mp4".into(), name: "横屏".into(), width: 1920, height: 1080, duration: 2.0, fps: 30.0, has_audio: true };
        let b = Asset { file: "b.mov".into(), name: "竖屏".into(), width: 1080, height: 1920, duration: 3.0, fps: 0.0, has_audio: false };
        assert_eq!(asset_pixel_size(&a), (1920, 1080));
        assert_eq!(asset_pixel_size(&b), (1080, 1920));
        assert!((asset_frame_rate(&a) - 30.0).abs() < 1e-9);
        assert!((asset_frame_rate(&b) - 30.0).abs() < 1e-9);
    }

    #[test]
    fn multi_asset_audio_filter_uses_each_segments_own_input() {
        let mut p = project_with_segments(vec![
            seg("a", 0.0, 2.0),
            seg("b", 0.0, 3.0),
        ]);
        p.assets = vec![
            p.asset.clone(),
            Asset { file: "source_2.mp4".into(), name: "第二条".into(), width: 1920, height: 1080, duration: 3.0, fps: 30.0, has_audio: true },
        ];
        p.segments[1].asset_index = 1;
        // 输入 2 对应素材 1，输入 5 对应素材 2
        let (filter, label) = build_audio_filter_multi(&p, &[Some(2), Some(5)]).unwrap();
        assert_eq!(label, "[aout]");
        assert!(filter.contains("[2:a]atrim=start=0.0000:end=2.0000"));
        assert!(filter.contains("[5:a]atrim=start=0.0000:end=3.0000"));
        assert!(filter.contains("amix=inputs=2:duration=longest"));
        assert!(filter.contains("adelay=delays=2000:all=1"));

        // 第二条素材没有音轨时，只保留第一条素材的片段，不借用其他素材的音轨
        let (solo, solo_label) = build_audio_filter_multi(&p, &[Some(2), None]).unwrap();
        assert_eq!(solo_label, "[aout]");
        assert!(solo.contains("[2:a]atrim=start=0.0000:end=2.0000"));
        assert!(!solo.contains("[5:a]"));
        assert!(!solo.contains("3.0000"));
    }

}

#[cfg(test)]
mod title_tests {
    use super::*;

    fn title(enter: &str, exit: &str, anim_duration: f64) -> TitleLayer {
        TitleLayer {
            id: "t1".into(),
            text: "标题".into(),
            subtext: "".into(),
            start: 1.0,
            end: 3.0,
            x: 50.0,
            y: 40.0,
            size: 8.0,
            color: "#FFFFFF".into(),
            bg_color: "#0B1220".into(),
            bg_opacity: 0.0,
            bold: true,
            align: "center".into(),
            enter: enter.into(),
            exit: exit.into(),
            anim_duration,
        }
    }

    #[test]
    fn title_is_inactive_outside_its_range() {
        let t = title("fade", "fade", 0.4);
        assert!(title_anim_state(&t, 0.99).is_none());
        assert!(title_anim_state(&t, 3.01).is_none());
    }

    #[test]
    fn title_fade_alpha_ramps_in_and_exits_with_acceleration() {
        let t = title("fade", "fade", 0.4);
        let early = title_anim_state(&t, 1.2).expect("active while entering");
        assert!((early.alpha - 0.5).abs() < 1e-4);
        let hold = title_anim_state(&t, 2.0).expect("active while holding");
        assert!((hold.alpha - 1.0).abs() < 1e-4);
        assert!(hold.dy_em.abs() < 1e-6);
        assert!((hold.scale - 1.0).abs() < 1e-6);
        let late = title_anim_state(&t, 2.8).expect("active while exiting");
        // 出场剩余比例 r=0.5 → q=0.5，easeInCubic(q)=0.125 → alpha 0.875
        assert!((late.alpha - 0.875).abs() < 1e-3);
    }

    #[test]
    fn title_rise_starts_lower_and_settles() {
        let t = title("rise", "none", 0.4);
        let early = title_anim_state(&t, 1.1).expect("active while rising");
        assert!(early.dy_em > 0.0);
        assert!(early.alpha > 0.0 && early.alpha < 1.0);
        let hold = title_anim_state(&t, 2.5).expect("active hold");
        assert!(hold.dy_em.abs() < 1e-6);
        assert!((hold.alpha - 1.0).abs() < 1e-6);
    }

    #[test]
    fn title_scale_enters_smaller_and_exits_smaller() {
        let t = title("scale", "scale", 0.4);
        let early = title_anim_state(&t, 1.1).expect("active while scaling in");
        assert!(early.scale > 0.86 && early.scale < 1.0);
        let hold = title_anim_state(&t, 2.0).expect("active hold");
        assert!((hold.scale - 1.0).abs() < 1e-6);
        let late = title_anim_state(&t, 2.9).expect("active while scaling out");
        assert!(late.scale < 1.0 && late.scale >= 0.86);
    }
}
