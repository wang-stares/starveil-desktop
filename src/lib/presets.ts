import type { Scene, ScenePreset } from "./types";
import { DEFAULT_SCENE, SCENE_PRESETS, newId } from "./scene";

const KEY = "starveil.scenePresets";
export const MAX_USER_PRESETS = 12;
const BUILTIN_IDS = new Set(SCENE_PRESETS.map((p) => p.id));

export function isBuiltinPreset(id: string) {
  return BUILTIN_IDS.has(id);
}

function sanitizePreset(raw: unknown): ScenePreset | null {
  if (!raw || typeof raw !== "object") return null;
  const item = raw as Partial<ScenePreset>;
  if (!item.id || !item.name || !item.scene || typeof item.scene !== "object") return null;
  return {
    id: String(item.id),
    name: String(item.name).slice(0, 20),
    scene: {
      ...DEFAULT_SCENE,
      ...(item.scene as Partial<Scene>),
      bgImage: "",
      filterId: "none", brightness: 0, contrast: 0, saturation: 0, hue: 0,
      flipH: false, flipV: false,
    },
  };
}

export function loadUserPresets(): ScenePreset[] {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return [];
    const arr = JSON.parse(raw);
    if (!Array.isArray(arr)) return [];
    return arr
      .map(sanitizePreset)
      .filter((p): p is ScenePreset => !!p && !isBuiltinPreset(p.id))
      .slice(0, MAX_USER_PRESETS);
  } catch {
    return [];
  }
}

export function saveUserPresets(list: ScenePreset[]) {
  try {
    localStorage.setItem(KEY, JSON.stringify(list.slice(0, MAX_USER_PRESETS)));
  } catch {
    /* localStorage 不可用时静默降级 */
  }
}

export function allPresets(): ScenePreset[] {
  return [...SCENE_PRESETS, ...loadUserPresets()];
}

/** 生成新的用户预设：名字去空格、限 14 字、重名自动追加序号（"名字 2"）。 */
export function makeUserPreset(name: string, scene: Scene, existing: ScenePreset[]): ScenePreset {
  const base = (name ?? "").trim().slice(0, 14) || "我的预设";
  let candidate = base;
  let n = 2;
  while (existing.some((p) => p.name === candidate) && n < 1000) {
    candidate = `${base.slice(0, 11)} ${n}`;
    n++;
  }
  return {
    id: newId("upre"),
    name: candidate,
    scene: {
      ...scene,
      bgImage: "",
      filterId: "none", brightness: 0, contrast: 0, saturation: 0, hue: 0,
      flipH: false, flipV: false,
    },
  };
}