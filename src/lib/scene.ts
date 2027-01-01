import type { FrameStyle, Project, Ratio, Scene, ScenePreset, ZoomStyle } from "./types";
import { defaultSegment } from "./timeline";

export const RATIOS: { id: Ratio; label: string; value: number; w: number; h: number }[] = [
  { id: "16:9", label: "16:9", value: 16 / 9, w: 1920, h: 1080 },
  { id: "9:16", label: "9:16", value: 9 / 16, w: 1080, h: 1920 },
  { id: "1:1", label: "1:1", value: 1, w: 1080, h: 1080 },
  { id: "4:3", label: "4:3", value: 4 / 3, w: 1440, h: 1080 },
  { id: "3:4", label: "3:4", value: 3 / 4, w: 1080, h: 1440 },
  { id: "21:9", label: "21:9", value: 21 / 9, w: 2520, h: 1080 },
  { id: "2.39:1", label: "2.39:1", value: 2.39, w: 2580, h: 1080 },
  { id: "1:2.39", label: "1:2.39", value: 1 / 2.39, w: 1080, h: 2580 },
];

export const FRAME_STYLES: { id: FrameStyle; label: string; short: string }[] = [
  { id: "none", label: "无外框", short: "无" },
  { id: "window-light", label: "浅色窗口", short: "窗" },
  { id: "window-dark", label: "深色窗口", short: "窗" },
  { id: "browser-light", label: "浅色浏览器", short: "览" },
  { id: "browser-dark", label: "深色浏览器", short: "览" },
  { id: "phone", label: "手机样机", short: "机" },
  { id: "tablet", label: "平板样机", short: "板" },
];

export function ratioInfo(ratio: Ratio) {
  return RATIOS.find((r) => r.id === ratio) ?? RATIOS[0];
}

/**
 * 画布宽高：以 1080p 基准尺寸（16:9 = 1920×1080，9:16 = 1080×1920 …）按所选档位等比缩放，
 * 与 Rust 导出器 canvas_size、Android 端 core/Geometry.kt 的 canvasSize 完全一致。
 * 这样竖屏选 1080p 得到 1080×1920，而不是 608×1080。
 */
export function canvasSize(ratio: Ratio, height?: number) {
  const info = ratioInfo(ratio);
  const h = height && height > 0 ? height : 1080;
  const k = h / 1080;
  const even = (v: number) => Math.max(16, Math.round((v * k) / 2) * 2);
  return { w: even(info.w), h: even(info.h) };
}

export const BACKGROUNDS: { name: string; from: string; to: string; angle: number }[] = [
  { name: "星夜蓝", from: "#22397D", to: "#080D1F", angle: 160 },
  { name: "极光青", from: "#0C3A56", to: "#101A3B", angle: 140 },
  { name: "月白", from: "#F1F5FF", to: "#D6E2FA", angle: 160 },
  { name: "靛紫雾", from: "#35275F", to: "#0C0F24", angle: 155 },
  { name: "墨黑", from: "#12141C", to: "#05060B", angle: 180 },
  { name: "暮光暖栗", from: "#3D2C2F", to: "#130E12", angle: 160 },
];

export const DEFAULT_SCENE: Scene = {
  ratio: "16:9",
  bgName: "星夜蓝",
  bgFrom: "#22397D",
  bgTo: "#080D1F",
  bgAngle: 160,
  bgImage: "",
  padding: 3.2,
  radius: 2.2,
  shadow: 45,
  showClicks: true,
  captionSize: 4.4,
  captionBg: 73,
  captionBottom: 88.5,
  captionColor: "#FFFFFF",
  frame: "none",
  vignette: 0,
  grain: 0,
  spotlight: 0,
  filterId: "none",
  brightness: 0,
  contrast: 0,
  saturation: 0,
  hue: 0,
  flipH: false,
  flipV: false,
};

export const DEFAULT_ZOOM: ZoomStyle = {
  enabled: true,
  mode: "classic",
  scale: 1.9,
  dwell: 2.4,
  easing: "silky",
};

export const SCENE_PRESETS: ScenePreset[] = [
  { id: "default", name: "星幕默认", scene: { ...DEFAULT_SCENE } },
  {
    id: "midnight",
    name: "极夜影院",
    scene: { ...DEFAULT_SCENE, bgName: "墨黑", bgFrom: "#12141C", bgTo: "#05060B", padding: 0, radius: 0, shadow: 0 },
  },
  {
    id: "moon",
    name: "月白卡片",
    scene: {
      ...DEFAULT_SCENE,
      bgName: "月白",
      bgFrom: "#EDF3FF",
      bgTo: "#CFDEF9",
      padding: 5,
      radius: 3.2,
      shadow: 52,
    },
  },
  {
    id: "vertical",
    name: "竖屏星语",
    scene: {
      ...DEFAULT_SCENE,
      ratio: "9:16",
      bgName: "极光青",
      bgFrom: "#0C3A56",
      bgTo: "#101A3B",
      bgAngle: 140,
      padding: 5.5,
      radius: 3,
      shadow: 50,
    },
  },
  {
    id: "square",
    name: "方寸星河",
    scene: {
      ...DEFAULT_SCENE,
      ratio: "1:1",
      bgName: "靛紫雾",
      bgFrom: "#35275F",
      bgTo: "#0C0F24",
      padding: 5,
      radius: 3.5,
      shadow: 52,
    },
  },
  {
    id: "clean",
    name: "素净教程",
    scene: {
      ...DEFAULT_SCENE,
      bgName: "月白",
      bgFrom: "#F4F7FF",
      bgTo: "#DCE7FB",
      padding: 4,
      radius: 2,
      shadow: 26,
      showClicks: true,
    },
  },
  {
    id: "story-phone",
    name: "掌中故事",
    scene: {
      ...DEFAULT_SCENE,
      ratio: "3:4",
      frame: "phone",
      bgName: "极光青",
      bgFrom: "#0C3A56",
      bgTo: "#101A3B",
      bgAngle: 150,
      padding: 4.5,
      radius: 3,
      shadow: 54,
      grain: 10,
    },
  },
  {
    id: "cinema-wide",
    name: "宽银幕影院",
    scene: {
      ...DEFAULT_SCENE,
      ratio: "2.39:1",
      bgName: "墨黑",
      bgFrom: "#12141C",
      bgTo: "#05060B",
      padding: 4,
      radius: 1.5,
      shadow: 0,
      vignette: 45,
      grain: 18,
    },
  },
  {
    id: "browser-clear",
    name: "澄明窗口",
    scene: {
      ...DEFAULT_SCENE,
      frame: "browser-light",
      bgName: "月白",
      bgFrom: "#EDF3FF",
      bgTo: "#CFDEF9",
      padding: 5,
      radius: 2.4,
      shadow: 40,
      spotlight: 25,
    },
  },
];

export interface StageLayout {
  W: number;
  H: number;
  content: { x: number; y: number; w: number; h: number };
  radius: number;
  shadowBlur: number;
  shadowOffsetY: number;
  shadowAlpha: number;
  /** 外框（样机 / 窗口 / 浏览器）的轮廓；无外框时与 content 相同。 */
  outer: { x: number; y: number; w: number; h: number };
  outerRadius: number;
  frame: FrameStyle;
  barHeight: number;
  bezel: number;
  minSide: number;
}

export function computeLayout(W: number, H: number, scene: Scene, sourceAspect: number): StageLayout {
  const minSide = Math.min(W, H);
  const pad = (scene.padding / 100) * minSide;
  const frame: FrameStyle = scene.frame ?? "none";
  const isWindow = frame === "window-light" || frame === "window-dark";
  const isBrowser = frame === "browser-light" || frame === "browser-dark";
  const isPhone = frame === "phone";
  const isTablet = frame === "tablet";
  const isBarFrame = isWindow || isBrowser;
  const barHeight = isBarFrame ? minSide * 0.046 : 0;
  const bezel = isPhone ? minSide * 0.024 : isTablet ? minSide * 0.03 : 0;
  const insetTop = isBarFrame ? barHeight : bezel;
  const insetSide = isBarFrame ? 0 : bezel;
  const insetBottom = isBarFrame ? 0 : bezel;

  const box = {
    x: pad + insetSide,
    y: pad + insetTop,
    w: Math.max(1, W - pad * 2 - insetSide * 2),
    h: Math.max(1, H - pad * 2 - insetTop - insetBottom),
  };
  let cw = box.w;
  let ch = cw / Math.max(0.01, sourceAspect);
  if (ch > box.h) {
    ch = box.h;
    cw = ch * Math.max(0.01, sourceAspect);
  }
  const x = box.x + (box.w - cw) / 2;
  const y = box.y + (box.h - ch) / 2;
  const radius = (scene.radius / 100) * Math.min(cw, ch);
  let outer: { x: number; y: number; w: number; h: number };
  let outerRadius: number;
  if (isBarFrame) {
    outer = { x, y: y - barHeight, w: cw, h: ch + barHeight };
    outerRadius = Math.min(radius + minSide * 0.006, Math.min(outer.w, outer.h) / 2);
  } else if (bezel > 0) {
    outer = { x: x - bezel, y: y - bezel, w: cw + bezel * 2, h: ch + bezel * 2 };
    outerRadius = Math.min(radius + bezel * 1.6, Math.min(outer.w, outer.h) / 2);
  } else {
    outer = { x, y, w: cw, h: ch };
    outerRadius = radius;
  }
  const strength = scene.shadow / 100;
  return {
    W,
    H,
    content: { x, y, w: cw, h: ch },
    radius,
    shadowBlur: strength * minSide * 0.075,
    shadowOffsetY: strength * minSide * 0.028,
    shadowAlpha: strength * 0.62,
    outer,
    outerRadius,
    frame,
    barHeight,
    bezel,
    minSide,
  };
}

export function hexToRgba(hex: string, alpha = 1) {
  let h = hex.replace("#", "");
  if (h.length === 3) h = h.split("").map((c) => c + c).join("");
  const n = parseInt(h, 16);
  const r = (n >> 16) & 255;
  const g = (n >> 8) & 255;
  const b = n & 255;
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

export function newId(prefix = "id") {
  return `${prefix}_${Math.random().toString(36).slice(2, 9)}${Date.now().toString(36).slice(-3)}`;
}

export function createProject(partial: Partial<Project> & Pick<Project, "asset">): Project {
  const now = new Date().toISOString();
  const { asset, assets, ...rest } = partial;
  return {
    id: newId("prj"),
    name: "未命名录制",
    createdAt: now,
    updatedAt: now,
    clicks: [],
    segments: [defaultSegment(newId("seg"), 0, asset.duration)],
    captions: [],
    titles: [],
    markers: [],
    scene: { ...DEFAULT_SCENE },
    zoom: { ...DEFAULT_ZOOM },
    audioMute: false,
    originalVolume: 100,
    music: null,
    ...rest,
    asset,
    assets: assets ?? [asset],
  };
}