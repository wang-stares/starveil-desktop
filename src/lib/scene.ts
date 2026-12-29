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
  { name: "午夜星河", from: "#221742", to: "#07060F", angle: 160 },
  { name: "月银光晕", from: "#2B2742", to: "#0F0E1A", angle: 150 },
  { name: "极光垂幕", from: "#0D2F3F", to: "#120C26", angle: 140 },
  { name: "紫罗兰雾", from: "#3B2462", to: "#100B1E", angle: 155 },
  { name: "墨黑", from: "#111017", to: "#050508", angle: 180 },
  { name: "暖月余烬", from: "#3D2C2F", to: "#130E12", angle: 160 },
];

export const DEFAULT_SCENE: Scene = {
  ratio: "16:9",
  bgName: "午夜星河",
  bgFrom: "#221742",
  bgTo: "#07060F",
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
    scene: { ...DEFAULT_SCENE, bgName: "墨黑", bgFrom: "#111017", bgTo: "#050508", padding: 0, radius: 0, shadow: 0 },
  },
  {
    id: "moon",
    name: "月银卡片",
    scene: {
      ...DEFAULT_SCENE,
      bgName: "月银光晕",
      bgFrom: "#2B2742",
      bgTo: "#0F0E1A",
      padding: 5,
      radius: 3.2,
      shadow: 62,
    },
  },
  {
    id: "vertical",
    name: "竖屏星语",
    scene: {
      ...DEFAULT_SCENE,
      ratio: "9:16",
      bgName: "极光垂幕",
      bgFrom: "#0D2F3F",
      bgTo: "#120C26",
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
      bgName: "紫罗兰雾",
      bgFrom: "#3B2462",
      bgTo: "#100B1E",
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
      bgName: "月银光晕",
      bgFrom: "#2B2742",
      bgTo: "#0F0E1A",
      padding: 4,
      radius: 2,
      shadow: 30,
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