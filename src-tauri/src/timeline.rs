//! 成片时间线：与前端 timeline.ts / 导出器保持一致的多段、变速、转场与动画计算。

use crate::model::*;

pub const SPEED_MIN: f64 = 0.25;
pub const SPEED_MAX: f64 = 4.0;
pub const ROTATION_LIMIT: f64 = 45.0;
pub const TRANSITION_MIN: f64 = 0.2;
pub const TRANSITION_MAX: f64 = 1.5;
pub const ANIMATION_MIN: f64 = 0.2;
pub const ANIMATION_MAX: f64 = 2.0;
pub const DEFAULT_ANIM_DURATION: f64 = 0.5;
pub const DEFAULT_TRANSITION_DURATION: f64 = 0.5;

pub const TRANSITIONS: &[(&str, &str)] = &[
    ("none", "无转场"),
    ("dissolve", "叠化"),
    ("black", "闪黑"),
    ("white", "闪白"),
    ("push-left", "左推"),
    ("push-right", "右推"),
];

pub const ENTER_ANIMATIONS: &[(&str, &str)] = &[
    ("none", "无"),
    ("fade", "淡入"),
    ("zoom", "放大"),
    ("slide-up", "上滑"),
    ("slide-left", "左滑"),
];

pub const EXIT_ANIMATIONS: &[(&str, &str)] = &[
    ("none", "无"),
    ("fade", "淡出"),
    ("zoom", "缩小"),
    ("slide-down", "下滑"),
    ("slide-right", "右滑"),
];

pub const CROP_PRESETS: &[(&str, &str, f64, f64)] = &[
    ("original", "原始", 1.0, 1.0),
    ("16:9", "16:9", 16.0, 9.0),
    ("9:16", "9:16", 9.0, 16.0),
    ("1:1", "1:1", 1.0, 1.0),
    ("4:3", "4:3", 4.0, 3.0),
    ("3:4", "3:4", 3.0, 4.0),
];

pub fn clamp_num(v: f64, a: f64, b: f64) -> f64 {
    v.max(a).min(b)
}

pub fn sanitize_crop(raw: &CropRect) -> CropRect {
    let w = clamp_num(if raw.w.is_finite() { raw.w } else { 1.0 }, 0.05, 1.0);
    let h = clamp_num(if raw.h.is_finite() { raw.h } else { 1.0 }, 0.05, 1.0);
    let x = clamp_num(if raw.x.is_finite() { raw.x } else { 0.0 }, 0.0, 1.0 - w);
    let y = clamp_num(if raw.y.is_finite() { raw.y } else { 0.0 }, 0.0, 1.0 - h);
    CropRect { x, y, w, h }
}

pub fn clip_speed(seg: &Segment) -> f64 {
    clamp_num(if seg.speed.is_finite() { seg.speed } else { 1.0 }, SPEED_MIN, SPEED_MAX)
}

pub fn clip_out_duration(seg: &Segment) -> f64 {
    ((seg.end - seg.start).max(0.0)) / clip_speed(seg)
}

pub fn effective_transition_duration(segments: &[Segment], index: usize) -> f64 {
    if index == 0 || index >= segments.len() {
        return 0.0;
    }
    let tr = &segments[index].transition;
    if tr.r#type == "none" {
        return 0.0;
    }
    let want = if tr.duration.is_finite() { tr.duration } else { DEFAULT_TRANSITION_DURATION };
    let max = clip_out_duration(&segments[index - 1]).min(clip_out_duration(&segments[index])) * 0.5;
    if max < TRANSITION_MIN {
        return 0.0;
    }
    clamp_num(want, TRANSITION_MIN, max)
}

#[derive(Debug, Clone)]
pub struct TimelineSpan {
    pub index: usize,
    pub asset_index: usize,
    pub start: f64,
    pub end: f64,
    pub duration: f64,
    pub source_start: f64,
    pub source_end: f64,
    pub speed: f64,
    pub transition_type: String,
    pub transition_duration: f64,
    pub transition_start: f64,
    pub transition_end: f64,
}

#[derive(Debug, Clone, Default)]
pub struct TimelineLayout {
    pub spans: Vec<TimelineSpan>,
    pub total: f64,
}

pub fn build_timeline_layout(segments: &[Segment]) -> TimelineLayout {
    let mut spans = Vec::new();
    let mut prev_end = 0.0;
    for (i, seg) in segments.iter().enumerate() {
        let duration = clip_out_duration(seg);
        let td = effective_transition_duration(segments, i);
        let start = if i == 0 { 0.0 } else { (prev_end - td).max(0.0) };
        let end = start + duration;
        let tr_type = if td > 0.0 { seg.transition.r#type.clone() } else { "none".into() };
        spans.push(TimelineSpan {
            index: i,
            asset_index: seg.asset_index.max(0),
            start,
            end,
            duration,
            source_start: seg.start,
            source_end: seg.end,
            speed: clip_speed(seg),
            transition_type: tr_type,
            transition_duration: td,
            transition_start: start,
            transition_end: start + td,
        });
        prev_end = end;
    }
    let total = spans.last().map(|s| s.end).unwrap_or(0.0);
    TimelineLayout { spans, total }
}

pub fn timeline_duration(project: &Project) -> f64 {
    build_timeline_layout(&project.segments).total
}

#[derive(Debug, Clone)]
pub struct TimelineHit {
    pub index: usize,
    pub segment_id: String,
    pub asset_index: usize,
    pub source_t: f64,
    pub local_t: f64,
    pub local_out: f64,
    pub span: TimelineSpan,
}

impl TimelineHit {
    pub fn make(segments: &[Segment], span: &TimelineSpan, t: f64) -> Self {
        let seg = &segments[span.index];
        let local_out = clamp_num(t - span.start, 0.0, span.duration);
        let source_t = clamp_num(span.source_start + local_out * span.speed, seg.start, seg.end);
        Self {
            index: span.index,
            segment_id: seg.id.clone(),
            asset_index: span.asset_index,
            source_t,
            local_t: source_t - seg.start,
            local_out,
            span: span.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TransitionState {
    pub prev: TimelineHit,
    pub next: TimelineHit,
    pub r#type: String,
    pub progress: f64,
    pub duration: f64,
}

#[derive(Debug, Clone)]
pub struct TimelineHits {
    pub hits: Vec<TimelineHit>,
    pub transition: Option<TransitionState>,
}

pub fn timeline_hits(segments: &[Segment], t: f64) -> TimelineHits {
    let layout = build_timeline_layout(segments);
    if layout.spans.is_empty() {
        return TimelineHits { hits: Vec::new(), transition: None };
    }
    let tt = clamp_num(t, 0.0, layout.total);
    let mut active: Vec<&TimelineSpan> = layout
        .spans
        .iter()
        .enumerate()
        .filter(|(i, s)| {
            if *i == 0 && tt == 0.0 {
                return true;
            }
            if *i == layout.spans.len() - 1 && tt >= layout.total {
                return true;
            }
            tt >= s.start - 1e-9 && tt < s.end - 1e-9
        })
        .map(|(_, s)| s)
        .collect();
    if active.is_empty() {
        active.push(layout.spans.last().unwrap());
    }
    let hits: Vec<TimelineHit> = active.iter().map(|sp| TimelineHit::make(segments, sp, tt)).collect();
    let mut transition = None;
    if active.len() >= 2 {
        let prev_span = active[0];
        let next_span = active[active.len() - 1];
        if next_span.transition_duration > 0.0
            && next_span.transition_type != "none"
            && tt >= next_span.transition_start - 1e-9
            && tt <= next_span.transition_end + 1e-9
        {
            let progress = clamp_num((tt - next_span.transition_start) / next_span.transition_duration, 0.0, 1.0);
            transition = Some(TransitionState {
                prev: TimelineHit::make(segments, prev_span, tt),
                next: TimelineHit::make(segments, next_span, tt),
                r#type: next_span.transition_type.clone(),
                progress,
                duration: next_span.transition_duration,
            });
        }
    }
    TimelineHits { hits, transition }
}

#[derive(Debug, Clone)]
pub struct EffectiveAnimations {
    pub enter_type: String,
    pub enter_duration: f64,
    pub exit_type: String,
    pub exit_duration: f64,
}

pub fn effective_animations(seg: &Segment) -> EffectiveAnimations {
    let dur = clip_out_duration(seg).max(0.0);
    let cap = dur * 0.4;
    let mut ent = if seg.enter.r#type == "none" || cap <= 0.0 { 0.0 } else { seg.enter.duration.min(cap) };
    let mut ext = if seg.exit.r#type == "none" || cap <= 0.0 { 0.0 } else { seg.exit.duration.min(cap) };
    let total = ent + ext;
    let max_sum = dur * 0.8;
    if total > max_sum && total > 1e-9 {
        let k = max_sum / total;
        ent *= k;
        ext *= k;
    }
    EffectiveAnimations {
        enter_type: if ent > 0.001 { seg.enter.r#type.clone() } else { "none".into() },
        enter_duration: ent,
        exit_type: if ext > 0.001 { seg.exit.r#type.clone() } else { "none".into() },
        exit_duration: ext,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AnimState {
    pub alpha: f32,
    pub scale: f32,
    pub dx: f32,
    pub dy: f32,
}

fn smooth_unit(p: f64) -> f64 {
    let c = clamp_num(p, 0.0, 1.0);
    c * c * (3.0 - 2.0 * c)
}

pub fn animation_at(seg: &Segment, local_out: f64, canvas_w: f64, canvas_h: f64) -> AnimState {
    let mut st = AnimState { alpha: 1.0, scale: 1.0, dx: 0.0, dy: 0.0 };
    let ea = effective_animations(seg);
    let dur = clip_out_duration(seg);
    let mut apply = |ty: &str, p: f64, is_enter: bool| {
        let e = smooth_unit(p);
        match ty {
            "fade" => st.alpha *= if is_enter { e as f32 } else { (1.0 - e) as f32 },
            "zoom" => {
                st.alpha *= if is_enter { e as f32 } else { (1.0 - e) as f32 };
                st.scale *= if is_enter { (0.86 + 0.14 * e) as f32 } else { (1.0 - 0.14 * e) as f32 };
            }
            "slide-up" if is_enter => st.dy += ((1.0 - e) * canvas_h * 0.08) as f32,
            "slide-down" if !is_enter => st.dy += (e * canvas_h * 0.08) as f32,
            "slide-left" if is_enter => st.dx += ((1.0 - e) * canvas_w * 0.08) as f32,
            "slide-right" if !is_enter => st.dx += (e * canvas_w * 0.08) as f32,
            _ => {}
        }
    };
    if ea.enter_type != "none" && ea.enter_duration > 0.0 && local_out < ea.enter_duration {
        apply(&ea.enter_type, local_out / ea.enter_duration, true);
    }
    if ea.exit_type != "none" && ea.exit_duration > 0.0 && local_out > dur - ea.exit_duration {
        apply(&ea.exit_type, (local_out - (dur - ea.exit_duration)) / ea.exit_duration, false);
    }
    st
}

/// 把裁剪框与点击缩放（完整源画面归一化可见矩形）合并为最终源矩形。
pub fn effective_source_rect(crop: &CropRect, vis: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    let (vx, vy, vw, _vh) = vis;
    let zoom = 1.0 / vw.max(1e-6).min(1.0).max(1e-6);
    let cx = clamp_num(vx + vw / 2.0, 0.0, 1.0);
    let cy = clamp_num(vy + vw / 2.0, 0.0, 1.0);
    let lx = clamp_num((cx - crop.x) / crop.w, 0.0, 1.0);
    let ly = clamp_num((cy - crop.y) / crop.h, 0.0, 1.0);
    let lw = (1.0 / zoom).min(1.0);
    let lh = lw;
    let vx2 = clamp_num(lx - lw / 2.0, 0.0, 1.0 - lw);
    let vy2 = clamp_num(ly - lh / 2.0, 0.0, 1.0 - lh);
    (crop.x + vx2 * crop.w, crop.y + vy2 * crop.h, lw * crop.w, lh * crop.h)
}

pub fn rotation_cover_scale(rotation_deg: f64, aspect: f64) -> f64 {
    let rad = (rotation_deg.abs() * std::f64::consts::PI) / 180.0;
    let c = rad.cos();
    let s = rad.sin();
    let a = aspect.max(1e-6);
    c + a.max(1.0 / a) * s
}

pub fn crop_for_aspect(preset_id: &str, source_aspect: f64, offset_x: f64, offset_y: f64) -> CropRect {
    let Some(preset) = CROP_PRESETS.iter().find(|p| p.0 == preset_id) else {
        return CropRect::default();
    };
    if preset.0 == "original" {
        return CropRect::default();
    }
    let target = preset.2 / preset.3;
    let ratio = target / source_aspect.max(1e-6);
    let (mut w, mut h) = (1.0, 1.0);
    if ratio > 1.0 {
        h = 1.0 / ratio;
    } else {
        w = ratio;
    }
    w = clamp_num(w, 0.05, 1.0);
    h = clamp_num(h, 0.05, 1.0);
    let x = clamp_num((1.0 - w) / 2.0 + offset_x * (1.0 - w) * 0.5, 0.0, 1.0 - w);
    let y = clamp_num((1.0 - h) / 2.0 + offset_y * (1.0 - h) * 0.5, 0.0, 1.0 - h);
    CropRect { x, y, w, h }
}

/// 返回当前时间所在的主片段（转场时取后一段）。
pub fn hit_at(project: &Project, t: f64) -> Option<TimelineHit> {
    timeline_hits(&project.segments, t).hits.last().cloned()
}

/// 拆分当前时间播放头所在的片段。
pub fn split_segment_at(project: &mut Project, t: f64) -> Option<usize> {
    let hit = hit_at(project, t)?;
    let idx = hit.index;
    let seg = project.segments.get(idx)?.clone();
    let src_t = hit.source_t;
    if src_t <= seg.start + 0.02 || src_t >= seg.end - 0.02 {
        return None;
    }
    let mut left = seg.clone();
    left.end = src_t;
    let mut right = seg;
    right.id = format!("seg_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    right.start = src_t;
    right.transition = ClipTransition::default();
    project.segments[idx] = left;
    project.segments.insert(idx + 1, right);
    Some(idx + 1)
}

pub fn delete_segment(project: &mut Project, idx: usize) {
    if idx < project.segments.len() {
        project.segments.remove(idx);
    }
}


fn srt_time(sec: f64) -> String {
    let ms = (sec.max(0.0) * 1000.0).round() as i64;
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    let r = ms % 1000;
    format!("{h:02}:{m:02}:{s:02},{r:03}")
}

fn parse_srt_time(s: &str) -> Option<f64> {
    let s = s.trim().replace('.', ",");
    let (hms, ms) = s.split_once(',')?;
    let parts: Vec<&str> = hms.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: f64 = parts[0].trim().parse().ok()?;
    let m: f64 = parts[1].trim().parse().ok()?;
    let sec: f64 = parts[2].trim().parse().ok()?;
    let milli: f64 = ms.trim().parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec + milli / 1000.0)
}

/// 解析 SRT：第一条文本行作为主字幕，其余行合并为双语/补充副行。
pub fn parse_srt(input: &str) -> Vec<Caption> {
    let text = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut out: Vec<Caption> = Vec::new();
    for block in text.split("\n\n").map(|b| b.trim()).filter(|b| !b.is_empty()) {
        let lines: Vec<&str> = block.lines().map(|l| l.trim_end()).collect();
        let Some(timing_idx) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let timing = lines[timing_idx];
        let Some((left, right)) = timing.split_once("-->") else { continue };
        let (Some(start), Some(end)) = (parse_srt_time(left), parse_srt_time(right)) else { continue };
        if end <= start {
            continue;
        }
        let body: Vec<&str> = lines[timing_idx + 1..].iter().filter(|l| !l.trim().is_empty()).copied().collect();
        if body.is_empty() {
            continue;
        }
        let main = body[0].trim().to_string();
        let second = if body.len() > 1 { Some(body[1..].join("\n")) } else { None };
        out.push(Caption {
            id: format!("cap_srt_{}", out.len()),
            start,
            end,
            text: main,
            text2: second,
        });
    }
    out
}

pub fn format_srt(captions: &[Caption]) -> String {
    let mut out = String::new();
    for (i, c) in captions.iter().enumerate() {
        out.push_str(&format!("{}\n{} --> {}\n{}\n", i + 1, srt_time(c.start), srt_time(c.end), c.text));
        if let Some(t2) = c.text2.as_ref().filter(|t| !t.trim().is_empty()) {
            out.push_str(t2.trim());
            out.push('\n');
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(id: &str, start: f64, end: f64) -> Segment {
        Segment { id: id.into(), start, end, ..Default::default() }
    }

    #[test]
    fn layout_respects_transition_overlap() {
        let mut a = seg("a", 0.0, 4.0);
        a.transition = ClipTransition::default();
        let mut b = seg("b", 0.0, 4.0);
        b.transition = ClipTransition { r#type: "dissolve".into(), duration: 0.5 };
        let layout = build_timeline_layout(&[a, b]);
        assert!((layout.total - 7.5).abs() < 1e-6);
        assert!((layout.spans[1].start - 3.5).abs() < 1e-6);
    }

    #[test]
    fn split_segment_preserves_source_ranges() {
        let mut p = Project {
            id: "p".into(), name: "n".into(), created_at: String::new(), updated_at: String::new(),
            asset: Asset::default(), assets: vec![], clicks: vec![], segments: vec![seg("a", 0.0, 10.0)],
            captions: vec![], titles: vec![], markers: vec![], scene: Scene::default(),
            zoom: ZoomStyle::default(), audio_mute: false, original_volume: 100.0, music: None,
        };
        let idx = split_segment_at(&mut p, 4.0).unwrap();
        assert_eq!(idx, 1);
        assert_eq!(p.segments[0].end, 4.0);
        assert_eq!(p.segments[1].start, 4.0);
        assert_eq!(p.segments[1].end, 10.0);
    }

    #[test]
    fn speed_shortens_output_duration() {
        let mut s = seg("a", 0.0, 10.0);
        s.speed = 2.0;
        assert!((clip_out_duration(&s) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn srt_roundtrip_keeps_bilingual_lines() {
        let src = "1\n00:00:00,500 --> 00:00:02,250\n你好\nHello\n\n2\n00:00:03.000 --> 00:00:04.000\n第二句\n";
        let caps = parse_srt(src);
        assert_eq!(caps.len(), 2);
        assert!((caps[0].start - 0.5).abs() < 1e-6);
        assert!((caps[0].end - 2.25).abs() < 1e-6);
        assert_eq!(caps[0].text, "你好");
        assert_eq!(caps[0].text2.as_deref(), Some("Hello"));
        assert_eq!(caps[1].text, "第二句");
        let out = format_srt(&caps);
        assert!(out.contains("00:00:00,500 --> 00:00:02,250"));
        let again = parse_srt(&out);
        assert_eq!(again.len(), 2);
        assert_eq!(again[0].text2.as_deref(), Some("Hello"));
    }

}
