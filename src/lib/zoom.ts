import type { ClickEvent, Project, ZoomStyle } from "./types";

export const EASING = {
  silky: { zoomIn: 0.46, zoomOut: 0.62, pan: 0.58, label: "丝滑" },
  snappy: { zoomIn: 0.27, zoomOut: 0.36, pan: 0.36, label: "迅捷" },
  gentle: { zoomIn: 0.62, zoomOut: 0.82, pan: 0.72, label: "柔和" },
} as const;

export const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;

export function smoothstep(a: number, b: number, x: number) {
  if (b <= a) return x >= b ? 1 : 0;
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
}

export function smootherstep(a: number, b: number, x: number) {
  if (b <= a) return x >= b ? 1 : 0;
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * t * (t * (t * 6 - 15) + 10);
}

export interface ZoomSession {
  id: string;
  start: number;
  end: number;
  holdEnd: number;
  clicks: ClickEvent[];
}

/** 把相邻的点击合并成一次「运镜会话」：按住停留时间窗口内继续点击，镜头保持推近并平移焦点。 */
export function buildZoomSessions(clicks: ClickEvent[], style: ZoomStyle): ZoomSession[] {
  if (!style.enabled || style.mode === "push") return [];
  const enabled = clicks.filter((c) => c.enabled).sort((a, b) => a.t - b.t);
  if (!enabled.length) return [];
  const e = EASING[style.easing] ?? EASING.silky;
  const sessions: ZoomSession[] = [];
  let group: ClickEvent[] = [];
  const flush = () => {
    if (!group.length) return;
    const first = group[0];
    const last = group[group.length - 1];
    sessions.push({
      id: first.id,
      start: Math.max(0, first.t),
      end: last.t + style.dwell + e.zoomOut,
      holdEnd: last.t + style.dwell,
      clicks: group,
    });
    group = [];
  };
  for (const c of enabled) {
    if (!group.length) {
      group.push(c);
      continue;
    }
    const last = group[group.length - 1];
    if (c.t - last.t <= style.dwell + e.zoomOut * 0.55) {
      group.push(c);
    } else {
      flush();
      group.push(c);
    }
  }
  flush();
  return sessions;
}

export interface ZoomSample {
  z: number;
  fx: number;
  fy: number;
}

/**
 * 给定源时间，返回镜头倍率 z（1..scale）与焦点（0..1 源画面坐标）。
 * mode = "push" 时不依赖点击，按成片时间从 1.0× 缓慢推进到 scale，焦点保持画面中心。
 */
export function zoomAt(
  t: number,
  clicks: ClickEvent[],
  style: ZoomStyle,
  timelineT: number = t,
  duration: number = 0
): ZoomSample {
  if (!style.enabled) return { z: 1, fx: 0.5, fy: 0.5 };
  if (style.mode === "push") {
    if (duration <= 0.001) return { z: 1, fx: 0.5, fy: 0.5 };
    const p = clamp(timelineT / duration, 0, 1);
    const k = smootherstep(0, 1, p);
    const peak = Math.max(1.02, style.scale);
    return { z: 1 + (peak - 1) * k, fx: 0.5, fy: 0.5 };
  }
  const e = EASING[style.easing] ?? EASING.silky;
  const sessions = buildZoomSessions(clicks, style);
  for (const s of sessions) {
    if (t < s.start || t > s.end) continue;
    const zoomIn = smootherstep(s.start, s.start + e.zoomIn, t);
    const zoomOut = 1 - smootherstep(s.holdEnd, s.end, t);
    const k = clamp(zoomIn * zoomOut, 0, 1);
    const z = 1 + (style.scale - 1) * k;
    let fx = clamp(s.clicks[0].x, 0, 1);
    let fy = clamp(s.clicks[0].y, 0, 1);
    for (let i = 1; i < s.clicks.length; i++) {
      const c = s.clicks[i];
      const a = smootherstep(c.t - e.pan * 0.35, c.t + e.pan * 0.65, t);
      fx = lerp(fx, clamp(c.x, 0, 1), a);
      fy = lerp(fy, clamp(c.y, 0, 1), a);
    }
    // flow 模式：在连续点击之间平移时额外推进 0.08×，镜头更贴近内容；classic 保持克制
    let panBoost = 0;
    if (style.mode === "flow") {
      for (let i = 1; i < s.clicks.length; i++) {
        const c = s.clicks[i];
        panBoost = Math.max(panBoost, smootherstep(c.t - e.pan * 0.35, c.t + e.pan * 0.65, t));
      }
    }
    const effective = Math.min(3.2, z + 0.08 * panBoost);
    return { z: effective, fx, fy };
  }
  return { z: 1, fx: 0.5, fy: 0.5 };
}

export interface VisibleRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** 把焦点限制在画面内，得到可见的源画面归一化矩形。 */
export function visibleRect(sample: ZoomSample): VisibleRect {
  const w = 1 / sample.z;
  const h = 1 / sample.z;
  const x = clamp(sample.fx - w / 2, 0, 1 - w);
  const y = clamp(sample.fy - h / 2, 0, 1 - h);
  return { x, y, w, h };
}

export function timelineDuration(project: Pick<Project, "segments">) {
  return project.segments.reduce((sum, s) => sum + Math.max(0, s.end - s.start), 0);
}

export interface TimelineHit {
  index: number;
  sourceT: number;
  localT: number;
  segmentId: string;
}

/** 成片时间 → 源时间。落在空档时返回 null。 */
export function timelineToSource(segments: Project["segments"], t: number): TimelineHit | null {
  let acc = 0;
  const tt = clamp(t, 0, segments.reduce((s, x) => s + Math.max(0, x.end - x.start), 0));
  for (let i = 0; i < segments.length; i++) {
    const seg = segments[i];
    const len = Math.max(0, seg.end - seg.start);
    if (tt <= acc + len || i === segments.length - 1) {
      const local = clamp(tt - acc, 0, len);
      return {
        index: i,
        localT: local,
        sourceT: clamp(seg.start + local, seg.start, seg.end),
        segmentId: seg.id,
      };
    }
    acc += len;
  }
  return null;
}

/** 源时间 → 成片时间（第一个包含该时间的片段）。 */
export function sourceToTimeline(project: Pick<Project, "segments">, sourceT: number): number | null {
  let acc = 0;
  for (const seg of project.segments) {
    const len = Math.max(0, seg.end - seg.start);
    if (sourceT >= seg.start && sourceT <= seg.end) return acc + (sourceT - seg.start);
    acc += len;
  }
  return null;
}

export function timelineToSourceAlways(segments: Project["segments"], t: number): number {
  const hit = timelineToSource(segments, t);
  return hit ? hit.sourceT : 0;
}