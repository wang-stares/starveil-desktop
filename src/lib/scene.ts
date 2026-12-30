import type { Project, Ratio, Scene, ScenePreset, ZoomStyle } from "./types";

export const RATIOS: { id: Ratio; label: string; value: number; w: number; h: number }[] = [
  { id: "16:9", label: "16:9", value: 16 / 9, w: 1920, h: 1080 },
  { id: "9:16", label: "9:16", value: 9 / 16, w: 1080, h: 1920 },
  { id: "1:1", label: "1:1", value: 1, w: 1080, h: 1080 },
  { id: "4:3", label: "4:3", value: 4 / 3, w: 1440, h: 1080 },
  { id: "21:9", label: "21:9", value: 21 / 9, w: 2520, h: 1080 },
];

export function ratioInfo(ratio: Ratio) {
  return RATIOS.find((r) => r.id === ratio) ?? RATIOS[0];
}

export function canvasSize(ratio: Ratio, height?: number) {
  const info = ratioInfo(ratio);
  if (!height || height === 1080) return { w: info.w, h: info.h };
  if (height === 2160) return { w: info.w * 2, h: info.h * 2 };
  const h = height;
  const w = Math.round((h * info.value) / 2) * 2;
  return { w, h };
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
  padding: 3.2,
  radius: 2.2,
  shadow: 45,
  showClicks: true,
  captionSize: 4.4,
  captionBg: 73,
  captionBottom: 88.5,
  captionColor: "#FFFFFF",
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
];

export interface StageLayout {
  W: number;
  H: number;
  content: { x: number; y: number; w: number; h: number };
  radius: number;
  shadowBlur: number;
  shadowOffsetY: number;
  shadowAlpha: number;
}

export function computeLayout(W: number, H: number, scene: Scene, sourceAspect: number): StageLayout {
  const minSide = Math.min(W, H);
  const pad = (scene.padding / 100) * minSide;
  const box = { x: pad, y: pad, w: Math.max(1, W - pad * 2), h: Math.max(1, H - pad * 2) };
  let cw = box.w;
  let ch = cw / sourceAspect;
  if (ch > box.h) {
    ch = box.h;
    cw = ch * sourceAspect;
  }
  const x = box.x + (box.w - cw) / 2;
  const y = box.y + (box.h - ch) / 2;
  const radius = (scene.radius / 100) * Math.min(cw, ch);
  const strength = scene.shadow / 100;
  return {
    W,
    H,
    content: { x, y, w: cw, h: ch },
    radius,
    shadowBlur: strength * minSide * 0.075,
    shadowOffsetY: strength * minSide * 0.028,
    shadowAlpha: strength * 0.62,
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
  return {
    id: newId("prj"),
    name: "未命名录制",
    createdAt: now,
    updatedAt: now,
    clicks: [],
    segments: [{ id: newId("seg"), start: 0, end: partial.asset.duration }],
    captions: [],
    markers: [],
    scene: { ...DEFAULT_SCENE },
    zoom: { ...DEFAULT_ZOOM },
    ...partial,
  };
}