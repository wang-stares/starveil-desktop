import type { TitleAlign, TitleAnim, TitleLayer } from "./types";
import { clamp } from "./zoom";

export const TITLE_ANIM_MIN = 0.15;
export const TITLE_ANIM_MAX = 1.2;
export const TITLE_SIZE_MIN = 2.2;
export const TITLE_SIZE_MAX = 18;
export const TITLE_MIN_LEN = 0.4;
export const TITLE_DEFAULT_ANIM_DURATION = 0.45;
export const TITLE_DEFAULT_BG = "#0B1220";

/** 缩放、上浮动画的起始比例；三端（预览 / 桌面导出 / Android）共用同一组常量。 */
export const TITLE_SCALE_FROM = 0.86;
export const TITLE_SCALE_EXIT_TO = 0.86;
export const TITLE_RISE_EM = 0.55;
export const TITLE_RISE_EXIT_EM = 0.35;

export const TITLE_ENTER_OPTIONS: { value: TitleAnim; label: string }[] = [
  { value: "none", label: "无" },
  { value: "fade", label: "淡入" },
  { value: "rise", label: "上浮" },
  { value: "scale", label: "缩放" },
];

export const TITLE_EXIT_OPTIONS: { value: TitleAnim; label: string }[] = [
  { value: "none", label: "无" },
  { value: "fade", label: "淡出" },
  { value: "rise", label: "上浮" },
  { value: "scale", label: "缩放" },
];

export interface TitlePreset {
  id: string;
  name: string;
  blurb: string;
  text: string;
  subtext: string;
  x: number;
  y: number;
  size: number;
  color: string;
  bgColor: string;
  bgOpacity: number;
  bold: boolean;
  align: TitleAlign;
  enter: TitleAnim;
  exit: TitleAnim;
  animDuration: number;
}

export const TITLE_PRESETS: TitlePreset[] = [
  {
    id: "hero",
    name: "居中大标题",
    blurb: "大字上浮 · 开场点题",
    text: "在这里输入标题",
    subtext: "一句话补充说明",
    x: 50,
    y: 40,
    size: 8.4,
    color: "#FFFFFF",
    bgColor: TITLE_DEFAULT_BG,
    bgOpacity: 0,
    bold: true,
    align: "center",
    enter: "rise",
    exit: "fade",
    animDuration: 0.45,
  },
  {
    id: "lower",
    name: "左下标语",
    blurb: "深色底条 · 讲解字幕",
    text: "一句话重点",
    subtext: "补充说明文字",
    x: 28,
    y: 80,
    size: 4.8,
    color: "#FFFFFF",
    bgColor: TITLE_DEFAULT_BG,
    bgOpacity: 70,
    bold: true,
    align: "left",
    enter: "rise",
    exit: "fade",
    animDuration: 0.42,
  },
  {
    id: "tag",
    name: "角标标签",
    blurb: "圆角小标 · 缩放弹出",
    text: "星幕小课堂",
    subtext: "",
    x: 17,
    y: 12,
    size: 3.3,
    color: "#FFFFFF",
    bgColor: "#14265A",
    bgOpacity: 82,
    bold: true,
    align: "center",
    enter: "scale",
    exit: "fade",
    animDuration: 0.32,
  },
  {
    id: "quote",
    name: "底部金句",
    blurb: "居中金句 · 缩放强调",
    text: "把这一刻，留在星幕里",
    subtext: "",
    x: 50,
    y: 83,
    size: 5.6,
    color: "#FFFFFF",
    bgColor: TITLE_DEFAULT_BG,
    bgOpacity: 0,
    bold: true,
    align: "center",
    enter: "scale",
    exit: "fade",
    animDuration: 0.4,
  },
];

export interface TitleSpot {
  id: string;
  label: string;
  x: number;
  y: number;
}

/** 九宫格快速定位：左侧 / 顶部位置留出边距，避免文字贴边。 */
export const TITLE_SPOTS: TitleSpot[] = [
  { id: "tl", label: "左上", x: 20, y: 16 },
  { id: "tc", label: "上中", x: 50, y: 14 },
  { id: "tr", label: "右上", x: 80, y: 16 },
  { id: "ml", label: "左中", x: 20, y: 50 },
  { id: "mc", label: "居中", x: 50, y: 44 },
  { id: "mr", label: "右中", x: 80, y: 50 },
  { id: "bl", label: "左下", x: 24, y: 82 },
  { id: "bc", label: "下中", x: 50, y: 84 },
  { id: "br", label: "右下", x: 76, y: 82 },
];

export function titlePreset(id: string): TitlePreset {
  return TITLE_PRESETS.find((p) => p.id === id) ?? TITLE_PRESETS[0];
}

function styleFromPreset(p: TitlePreset) {
  return {
    x: p.x,
    y: p.y,
    size: p.size,
    color: p.color,
    bgColor: p.bgColor,
    bgOpacity: p.bgOpacity,
    bold: p.bold,
    align: p.align,
    enter: p.enter,
    exit: p.exit,
    animDuration: p.animDuration,
  };
}

/** 用预设新建一条标题，自动落在 [0, total] 内并至少保留 0.4 秒。 */
export function buildTitleFromPreset(presetId: string, id: string, start: number, total: number, text?: string): TitleLayer {
  const preset = titlePreset(presetId);
  const safeTotal = Math.max(total, TITLE_MIN_LEN);
  const s = clamp(start, 0, Math.max(0, safeTotal - TITLE_MIN_LEN));
  const end = Math.min(safeTotal, Math.max(s + TITLE_MIN_LEN, s + 3.2));
  return {
    id,
    text: text ?? preset.text,
    subtext: preset.subtext,
    start: s,
    end,
    ...styleFromPreset(preset),
  };
}

/** 套用另一个预设的外观，只改样式，保留文字与起止时间。 */
export function applyTitlePresetStyle(title: TitleLayer, presetId: string): TitleLayer {
  return { ...title, ...styleFromPreset(titlePreset(presetId)) };
}

function easeOutCubic(p: number): number {
  const q = 1 - p;
  return 1 - q * q * q;
}

function easeInCubic(p: number): number {
  return p * p * p;
}

export interface TitleAnimState {
  alpha: number;
  /** 竖直偏移，单位为主标题字号（em）；正值向下 */
  dyEm: number;
  scale: number;
}

/**
 * 标题在时间 t 的动画状态；不在标题区间内返回 null。
 * 入场用 easeOutCubic（快速起步再缓缓落定）；出场把剩余比例做 easeInCubic，尾声更快淡出。
 * 和 Rust 导出器、Android FrameRenderer 保持一致。
 */
export function titleAnimState(title: TitleLayer, time: number): TitleAnimState | null {
  if (time < title.start || time > title.end) return null;
  const dur = clamp(Number.isFinite(title.animDuration) ? title.animDuration : TITLE_DEFAULT_ANIM_DURATION, TITLE_ANIM_MIN, TITLE_ANIM_MAX);
  const enterP = clamp((time - title.start) / dur, 0, 1);
  const exitR = clamp((title.end - time) / dur, 0, 1);
  let alpha = 1;
  let dyEm = 0;
  let scale = 1;

  if (title.enter === "fade") {
    alpha *= enterP;
  } else if (title.enter === "rise") {
    const a = easeOutCubic(enterP);
    alpha *= a;
    dyEm += (1 - a) * TITLE_RISE_EM;
  } else if (title.enter === "scale") {
    const a = easeOutCubic(enterP);
    alpha *= a;
    scale *= TITLE_SCALE_FROM + (1 - TITLE_SCALE_FROM) * a;
  }

  const k = easeInCubic(clamp(1 - exitR, 0, 1));
  if (title.exit === "fade") {
    alpha *= 1 - k;
  } else if (title.exit === "rise") {
    alpha *= 1 - k;
    dyEm -= TITLE_RISE_EXIT_EM * k;
  } else if (title.exit === "scale") {
    alpha *= 1 - k;
    scale *= 1 - (1 - TITLE_SCALE_EXIT_TO) * k;
  }

  const clampedAlpha = clamp(alpha, 0, 1);
  if (clampedAlpha <= 0.001) return null;
  return { alpha: clampedAlpha, dyEm, scale: Math.max(0.05, scale) };
}

const HEX_COLOR = /^#[0-9a-fA-F]{6}$/;
const TITLE_ANIMS = new Set(["none", "fade", "rise", "scale"]);
const TITLE_ALIGNS = new Set(["left", "center", "right"]);

/** 规整一条标题：时间夹在成片内、数值限幅、颜色与枚举兜底；时间无效时返回 null。 */
export function sanitizeTitle(raw: TitleLayer, total: number): TitleLayer | null {
  const start = clamp(Number.isFinite(raw.start) ? raw.start : 0, 0, total);
  const end = clamp(Number.isFinite(raw.end) ? raw.end : start + 3, start, total);
  if (end - start <= 0.05) return null;
  return {
    id: raw.id || "ttl",
    text: typeof raw.text === "string" ? raw.text : "",
    subtext: typeof raw.subtext === "string" ? raw.subtext : "",
    start,
    end,
    x: clamp(Number.isFinite(raw.x) ? raw.x : 50, 0, 100),
    y: clamp(Number.isFinite(raw.y) ? raw.y : 40, 0, 100),
    size: clamp(Number.isFinite(raw.size) ? raw.size : 6, TITLE_SIZE_MIN, TITLE_SIZE_MAX),
    color: HEX_COLOR.test(raw.color || "") ? raw.color : "#FFFFFF",
    bgColor: HEX_COLOR.test(raw.bgColor || "") ? raw.bgColor : TITLE_DEFAULT_BG,
    bgOpacity: clamp(Number.isFinite(raw.bgOpacity) ? raw.bgOpacity : 0, 0, 100),
    bold: raw.bold !== false,
    align: TITLE_ALIGNS.has(raw.align) ? raw.align : "center",
    enter: TITLE_ANIMS.has(raw.enter) ? raw.enter : "rise",
    exit: TITLE_ANIMS.has(raw.exit) ? raw.exit : "fade",
    animDuration: clamp(
      Number.isFinite(raw.animDuration) ? raw.animDuration : TITLE_DEFAULT_ANIM_DURATION,
      TITLE_ANIM_MIN,
      TITLE_ANIM_MAX
    ),
  };
}
