import type {
  ClipAnimation,
  ClipAnimationType,
  ClipTransition,
  CropRect,
  Project,
  Segment,
  TransitionType,
} from "./types";

export const SPEED_MIN = 0.25;
export const SPEED_MAX = 4;
export const ROTATION_LIMIT = 45;
export const TRANSITION_MIN = 0.2;
export const TRANSITION_MAX = 1.5;
export const ANIMATION_MIN = 0.2;
export const ANIMATION_MAX = 2.0;
export const DEFAULT_ANIM_DURATION = 0.5;
export const DEFAULT_TRANSITION_DURATION = 0.5;

export const TRANSITIONS: { id: TransitionType; label: string }[] = [
  { id: "none", label: "无转场" },
  { id: "dissolve", label: "叠化" },
  { id: "black", label: "闪黑" },
  { id: "white", label: "闪白" },
  { id: "push-left", label: "左推" },
  { id: "push-right", label: "右推" },
];

export const ENTER_ANIMATIONS: { id: ClipAnimationType; label: string }[] = [
  { id: "none", label: "无" },
  { id: "fade", label: "淡入" },
  { id: "zoom", label: "放大" },
  { id: "slide-up", label: "上滑" },
  { id: "slide-left", label: "左滑" },
];

export const EXIT_ANIMATIONS: { id: ClipAnimationType; label: string }[] = [
  { id: "none", label: "无" },
  { id: "fade", label: "淡出" },
  { id: "zoom", label: "缩小" },
  { id: "slide-down", label: "下滑" },
  { id: "slide-right", label: "右滑" },
];

export const CROP_PRESETS: { id: string; label: string; w: number; h: number }[] = [
  { id: "original", label: "原始", w: 1, h: 1 },
  { id: "16:9", label: "16:9", w: 16, h: 9 },
  { id: "9:16", label: "9:16", w: 9, h: 16 },
  { id: "1:1", label: "1:1", w: 1, h: 1 },
  { id: "4:3", label: "4:3", w: 4, h: 3 },
  { id: "3:4", label: "3:4", w: 3, h: 4 },
];

export const FULL_CROP: CropRect = { x: 0, y: 0, w: 1, h: 1 };

export const clampNum = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));

export function defaultAnimation(type: ClipAnimationType = "none"): ClipAnimation {
  return { type, duration: DEFAULT_ANIM_DURATION };
}

export function defaultTransition(type: TransitionType = "none"): ClipTransition {
  return { type, duration: DEFAULT_TRANSITION_DURATION };
}

export function defaultSegment(id: string, start: number, end: number, assetIndex = 0): Segment {
  return {
    id,
    assetIndex,
    start,
    end,
    speed: 1,
    crop: { ...FULL_CROP },
    rotation: 0,
    enter: defaultAnimation("none"),
    exit: defaultAnimation("none"),
    transition: defaultTransition("none"),
  };
}

export function sanitizeCrop(raw: Partial<CropRect> | undefined): CropRect {
  if (!raw) return { ...FULL_CROP };
  const w = clampNum(Number.isFinite(raw.w) ? (raw.w as number) : 1, 0.05, 1);
  const h = clampNum(Number.isFinite(raw.h) ? (raw.h as number) : 1, 0.05, 1);
  const x = clampNum(Number.isFinite(raw.x) ? (raw.x as number) : 0, 0, 1 - w);
  const y = clampNum(Number.isFinite(raw.y) ? (raw.y as number) : 0, 0, 1 - h);
  return { x, y, w, h };
}

const ENTER_TYPES: ClipAnimationType[] = ["none", "fade", "zoom", "slide-up", "slide-left"];
const EXIT_TYPES: ClipAnimationType[] = ["none", "fade", "zoom", "slide-down", "slide-right"];
const TRANSITION_TYPES: TransitionType[] = ["none", "dissolve", "black", "white", "push-left", "push-right"];

export function sanitizeSegment(seg: Segment, duration?: number, assetCount = 1): Segment {
  let start = Number.isFinite(seg.start) ? seg.start : 0;
  let end = Number.isFinite(seg.end) ? seg.end : start;
  if (duration !== undefined && duration > 0) {
    start = clampNum(start, 0, duration);
    end = clampNum(end, 0, duration);
  }
  if (end < start) [start, end] = [end, start];
  const enterType = ENTER_TYPES.includes(seg.enter?.type) ? seg.enter!.type : "none";
  const exitType = EXIT_TYPES.includes(seg.exit?.type) ? seg.exit!.type : "none";
  const transType = TRANSITION_TYPES.includes(seg.transition?.type) ? seg.transition!.type : "none";
  const rawAsset = Number.isFinite(seg.assetIndex) ? Math.floor(seg.assetIndex as number) : 0;
  const assetIndex = Math.min(Math.max(0, rawAsset), Math.max(0, assetCount - 1));
  return {
    id: seg.id,
    assetIndex,
    start,
    end,
    speed: clampNum(Number.isFinite(seg.speed) ? seg.speed : 1, SPEED_MIN, SPEED_MAX),
    crop: sanitizeCrop(seg.crop),
    rotation: clampNum(Number.isFinite(seg.rotation) ? seg.rotation : 0, -ROTATION_LIMIT, ROTATION_LIMIT),
    enter: {
      type: enterType,
      duration: clampNum(
        Number.isFinite(seg.enter?.duration) ? seg.enter!.duration : DEFAULT_ANIM_DURATION,
        ANIMATION_MIN,
        ANIMATION_MAX
      ),
    },
    exit: {
      type: exitType,
      duration: clampNum(
        Number.isFinite(seg.exit?.duration) ? seg.exit!.duration : DEFAULT_ANIM_DURATION,
        ANIMATION_MIN,
        ANIMATION_MAX
      ),
    },
    transition: {
      type: transType,
      duration: clampNum(
        Number.isFinite(seg.transition?.duration) ? seg.transition!.duration : DEFAULT_TRANSITION_DURATION,
        TRANSITION_MIN,
        TRANSITION_MAX
      ),
    },
  };
}

export function clipSpeed(seg: Segment): number {
  return clampNum(Number.isFinite(seg.speed) ? seg.speed : 1, SPEED_MIN, SPEED_MAX);
}

/** 片段在成片时间线上的时长（考虑变速）。 */
export function clipOutDuration(seg: Segment): number {
  return Math.max(0, seg.end - seg.start) / clipSpeed(seg);
}

/** 本片段片头转场的实际生效时长（受两侧片段时长限制；过短时自动不启用）。 */
export function effectiveTransitionDuration(segments: Segment[], index: number): number {
  if (index <= 0 || index >= segments.length) return 0;
  const tr = segments[index].transition;
  if (!tr || tr.type === "none") return 0;
  const want = Number.isFinite(tr.duration) ? tr.duration : DEFAULT_TRANSITION_DURATION;
  const max = Math.min(clipOutDuration(segments[index - 1]), clipOutDuration(segments[index])) * 0.5;
  if (max < TRANSITION_MIN) return 0;
  return Math.max(TRANSITION_MIN, Math.min(want, max));
}

export interface TimelineSpan {
  index: number;
  assetIndex: number;
  start: number;
  end: number;
  /** 片段自身成片时长（未扣重叠） */
  duration: number;
  sourceStart: number;
  sourceEnd: number;
  speed: number;
  /** 与上一片段的重叠转场（首段或 none 时 duration=0） */
  transitionType: TransitionType;
  transitionDuration: number;
  transitionStart: number;
  transitionEnd: number;
}

export interface TimelineLayout {
  spans: TimelineSpan[];
  total: number;
}

/** 统一的时间线布局：转场会让后一段起点前移，总时长相应缩短。 */
export function buildTimelineLayout(segments: Segment[]): TimelineLayout {
  const spans: TimelineSpan[] = [];
  let prevEnd = 0;
  for (let i = 0; i < segments.length; i++) {
    const seg = segments[i];
    const duration = clipOutDuration(seg);
    const td = effectiveTransitionDuration(segments, i);
    const start = i === 0 ? 0 : Math.max(0, prevEnd - td);
    const end = start + duration;
    const trType = td > 0 ? seg.transition.type : "none";
    spans.push({
      index: i,
      assetIndex: Math.max(0, Math.floor(seg.assetIndex ?? 0)),
      start,
      end,
      duration,
      sourceStart: seg.start,
      sourceEnd: seg.end,
      speed: clipSpeed(seg),
      transitionType: trType,
      transitionDuration: td,
      transitionStart: start,
      transitionEnd: start + td,
    });
    prevEnd = end;
  }
  const total = spans.length ? spans[spans.length - 1].end : 0;
  return { spans, total };
}

export function timelineDuration(project: Pick<Project, "segments">): number {
  return buildTimelineLayout(project.segments).total;
}

export interface TimelineHit {
  index: number;
  segmentId: string;
  assetIndex: number;
  /** 该片段源视频时间 */
  sourceT: number;
  /** 源片段内偏移（源秒） */
  localT: number;
  /** 成片时间线上该片段内的偏移（成片秒） */
  localOut: number;
  span: TimelineSpan;
}

export interface TransitionState {
  prev: TimelineHit;
  next: TimelineHit;
  type: TransitionType;
  /** 0..1 */
  progress: number;
  duration: number;
}

function makeHit(segments: Segment[], span: TimelineSpan, t: number): TimelineHit {
  const seg = segments[span.index];
  const localOut = clampNum(t - span.start, 0, span.duration);
  const sourceT = clampNum(span.sourceStart + localOut * span.speed, seg.start, seg.end);
  return {
    index: span.index,
    segmentId: seg.id,
    assetIndex: Math.max(0, Math.floor(seg.assetIndex ?? 0)),
    sourceT,
    localT: sourceT - seg.start,
    localOut,
    span,
  };
}

/**
 * 成片时间 → 当前活动片段（转场重叠时返回 prev/next 两段）。
 */
export function timelineHits(
  segments: Segment[],
  t: number
): { hits: TimelineHit[]; transition: TransitionState | null } {
  const layout = buildTimelineLayout(segments);
  if (!layout.spans.length) return { hits: [], transition: null };
  const tt = clampNum(t, 0, layout.total);
  const active = layout.spans.filter((s, i) => {
    if (i === 0 && tt === 0) return true;
    if (i === layout.spans.length - 1 && tt >= layout.total) return true;
    return tt >= s.start - 1e-9 && tt < s.end - 1e-9;
  });
  // 段尾恰好落在边界时兜底
  if (!active.length) {
    const last = layout.spans[layout.spans.length - 1];
    active.push(last);
  }
  const hits = active.map((sp) => makeHit(segments, sp, tt));
  if (active.length >= 2) {
    const prevSpan = active[0];
    const nextSpan = active[active.length - 1];
    if (
      nextSpan.transitionDuration > 0 &&
      nextSpan.transitionType !== "none" &&
      tt >= nextSpan.transitionStart - 1e-9 &&
      tt <= nextSpan.transitionEnd + 1e-9
    ) {
      const progress = clampNum((tt - nextSpan.transitionStart) / nextSpan.transitionDuration, 0, 1);
      return {
        hits,
        transition: {
          prev: makeHit(segments, prevSpan, tt),
          next: makeHit(segments, nextSpan, tt),
          type: nextSpan.transitionType,
          progress,
          duration: nextSpan.transitionDuration,
        },
      };
    }
  }
  return { hits, transition: null };
}

/** 成片时间 → 主片段（转场重叠时取后一段）；找不到返回 null。 */
export function timelineToSource(segments: Segment[], t: number): TimelineHit | null {
  const { hits } = timelineHits(segments, t);
  if (!hits.length) return null;
  return hits[hits.length - 1];
}

/** 源时间 → 成片时间（第一个包含该时间的片段）。 */
export function sourceToTimeline(project: Pick<Project, "segments">, sourceT: number, assetIndex = 0): number | null {
  const { spans } = buildTimelineLayout(project.segments);
  for (const sp of spans) {
    const seg = project.segments[sp.index];
    if (Math.max(0, Math.floor(seg.assetIndex ?? 0)) !== assetIndex) continue;
    if (sourceT >= seg.start && sourceT <= seg.end) {
      return sp.start + (sourceT - seg.start) / seg.speed;
    }
  }
  return null;
}

export function timelineToSourceAlways(segments: Segment[], t: number): number {
  return timelineToSource(segments, t)?.sourceT ?? 0;
}

/** 返回在片段成片时长约束下实际生效的入场 / 出场动画时长。 */
export function effectiveAnimations(seg: Segment): { enter: ClipAnimation; exit: ClipAnimation } {
  const dur = Math.max(0, clipOutDuration(seg));
  const cap = dur * 0.4;
  let ent = seg.enter.type === "none" || cap <= 0 ? 0 : Math.min(seg.enter.duration, cap);
  let ext = seg.exit.type === "none" || cap <= 0 ? 0 : Math.min(seg.exit.duration, cap);
  const total = ent + ext;
  const maxSum = dur * 0.8;
  if (total > maxSum && total > 1e-9) {
    const k = maxSum / total;
    ent *= k;
    ext *= k;
  }
  return {
    enter: { type: ent > 0.001 ? seg.enter.type : "none", duration: ent },
    exit: { type: ext > 0.001 ? seg.exit.type : "none", duration: ext },
  };
}

export interface AnimationState {
  alpha: number;
  scale: number;
  dx: number;
  dy: number;
}

const smooth = (p: number) => {
  const c = clampNum(p, 0, 1);
  return c * c * (3 - 2 * c);
};

/** 计算片段内某个成片局部时刻的入场 / 出场视觉参数（0..1 进度）。 */
export function animationAt(seg: Segment, localOut: number, canvasW: number, canvasH: number): AnimationState {
  const st: AnimationState = { alpha: 1, scale: 1, dx: 0, dy: 0 };
  const { enter, exit } = effectiveAnimations(seg);
  const dur = clipOutDuration(seg);
  const apply = (type: ClipAnimationType, p: number, isEnter: boolean) => {
    const e = smooth(p);
    if (type === "fade") {
      st.alpha *= isEnter ? e : 1 - e;
    } else if (type === "zoom") {
      st.alpha *= isEnter ? e : 1 - e;
      st.scale *= isEnter ? 0.86 + 0.14 * e : 1 - 0.14 * e;
    } else if (type === "slide-up") {
      if (isEnter) st.dy += (1 - e) * canvasH * 0.08;
    } else if (type === "slide-down") {
      if (!isEnter) st.dy += e * canvasH * 0.08;
    } else if (type === "slide-left") {
      if (isEnter) st.dx += (1 - e) * canvasW * 0.08;
    } else if (type === "slide-right") {
      if (!isEnter) st.dx += e * canvasW * 0.08;
    }
  };
  if (enter.type !== "none" && enter.duration > 0 && localOut < enter.duration) {
    apply(enter.type, localOut / enter.duration, true);
  }
  if (exit.type !== "none" && exit.duration > 0 && localOut > dur - exit.duration) {
    apply(exit.type, (localOut - (dur - exit.duration)) / exit.duration, false);
  }
  return st;
}

/** 把裁剪框与点击缩放（完整源画面归一化可见矩形）合并为最终源矩形。 */
export function effectiveSourceRect(crop: CropRect, vis: { x: number; y: number; w: number; h: number }) {
  // 点击焦点按完整源画面归一化；映射到裁剪范围内后，在裁剪局部坐标里应用同样的缩放倍率。
  const zoom = 1 / Math.max(1e-6, Math.min(1, vis.w));
  const cx = clampNum(vis.x + vis.w / 2, 0, 1);
  const cy = clampNum(vis.y + vis.h / 2, 0, 1);
  const lx = clampNum((cx - crop.x) / crop.w, 0, 1);
  const ly = clampNum((cy - crop.y) / crop.h, 0, 1);
  const lw = Math.min(1, 1 / zoom);
  const lh = lw;
  const vx = clampNum(lx - lw / 2, 0, 1 - lw);
  const vy = clampNum(ly - lh / 2, 0, 1 - lh);
  return {
    x: crop.x + vx * crop.w,
    y: crop.y + vy * crop.h,
    w: lw * crop.w,
    h: lh * crop.h,
  };
}

/** 旋转自动铺满系数：把宽高比 aspect 的虚拟内容框旋转后仍能盖满它，避免四角露空。 */
export function rotationCoverScale(rotationDeg: number, aspect = 1): number {
  const rad = (Math.abs(rotationDeg) * Math.PI) / 180;
  const c = Math.cos(rad);
  const s = Math.sin(rad);
  const a = Math.max(1e-6, aspect);
  return c + Math.max(a, 1 / a) * s;
}

/** 按裁剪比例生成居中的裁剪框（保持原图比例则返回整幅）。 */
export function cropForAspect(
  presetId: string,
  sourceAspect: number,
  offsetX = 0,
  offsetY = 0
): CropRect {
  const preset = CROP_PRESETS.find((p) => p.id === presetId);
  if (!preset || preset.id === "original") return { ...FULL_CROP };
  const target = preset.w / preset.h;
  let w = 1;
  let h = 1;
  if (target > sourceAspect) {
    // 目标更宽：高度裁满，宽度变小？等比：内容宽高比 target；源像素宽高比 sourceAspect。
    // 归一化后：w/h = target/sourceAspect。
    const ratio = target / sourceAspect;
    if (ratio > 1) w = 1, h = 1 / ratio;
    else w = ratio, h = 1;
  } else {
    const ratio = target / sourceAspect;
    if (ratio > 1) w = 1, h = 1 / ratio;
    else w = ratio, h = 1;
  }
  // 上面等价于按比例把较长的一边裁到目标
  w = clampNum(w, 0.05, 1);
  h = clampNum(h, 0.05, 1);
  const x = clampNum((1 - w) / 2 + offsetX * (1 - w) * 0.5, 0, 1 - w);
  const y = clampNum((1 - h) / 2 + offsetY * (1 - h) * 0.5, 0, 1 - h);
  return { x, y, w, h };
}
