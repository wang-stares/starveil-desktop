import type { ScenePreset } from "./types";
import { SCENE_PRESETS } from "./scene";

const KEY = "starveil.scenePresets";

export function loadUserPresets(): ScenePreset[] {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return [];
    const arr = JSON.parse(raw);
    return Array.isArray(arr) ? arr : [];
  } catch {
    return [];
  }
}

export function saveUserPresets(list: ScenePreset[]) {
  try {
    localStorage.setItem(KEY, JSON.stringify(list));
  } catch {
    /* noop */
  }
}

export function allPresets(): ScenePreset[] {
  return [...SCENE_PRESETS, ...loadUserPresets()];
}