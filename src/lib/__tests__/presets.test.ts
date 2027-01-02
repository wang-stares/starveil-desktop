import { beforeEach, describe, expect, it } from "vitest";
import { allPresets, loadUserPresets, makeUserPreset, MAX_USER_PRESETS, saveUserPresets } from "../presets";
import { DEFAULT_SCENE, SCENE_PRESETS } from "../scene";

class MemoryStorage {
  private map = new Map<string, string>();
  getItem(k: string) {
    return this.map.has(k) ? this.map.get(k)! : null;
  }
  setItem(k: string, v: string) {
    this.map.set(k, String(v));
  }
  removeItem(k: string) {
    this.map.delete(k);
  }
  clear() {
    this.map.clear();
  }
}

beforeEach(() => {
  (globalThis as unknown as { localStorage: MemoryStorage }).localStorage = new MemoryStorage();
});

describe("user scene presets", () => {
  it("saves, reloads and combines with built-in presets", () => {
    const p = makeUserPreset("我的深蓝", { ...DEFAULT_SCENE, bgFrom: "#112233", bgImage: "background.jpg" }, []);
    expect(p.id.startsWith("upre_")).toBe(true);
    expect(p.scene.bgImage).toBe("");
    saveUserPresets([p]);
    const loaded = loadUserPresets();
    expect(loaded).toHaveLength(1);
    expect(loaded[0].scene.bgFrom).toBe("#112233");
    expect(allPresets()).toHaveLength(SCENE_PRESETS.length + 1);
  });

  it("renames duplicates with a numeric suffix", () => {
    const a = makeUserPreset("深蓝", DEFAULT_SCENE, []);
    const b = makeUserPreset("深蓝", DEFAULT_SCENE, [a]);
    const c = makeUserPreset("深蓝", DEFAULT_SCENE, [a, b]);
    expect(a.name).toBe("深蓝");
    expect(b.name).toBe("深蓝 2");
    expect(c.name).toBe("深蓝 3");
  });

  it("trims names to 14 chars and falls back to a default", () => {
    expect(makeUserPreset("  一个名字非常非常非常长的场景预设  ", DEFAULT_SCENE, []).name).toHaveLength(14);
    expect(makeUserPreset("   ", DEFAULT_SCENE, []).name).toBe("我的预设");
  });

  it("drops malformed and built-in-id entries and caps the list at 12", () => {
    const builtin = SCENE_PRESETS[0];
    const many = Array.from({ length: 20 }, (_, i) => ({
      id: `upre_${i}`,
      name: `p${i}`,
      scene: DEFAULT_SCENE,
    }));
    localStorage.setItem("starveil.scenePresets", JSON.stringify([builtin, { bad: true }, ...many]));
    const loaded = loadUserPresets();
    expect(loaded).toHaveLength(MAX_USER_PRESETS);
    expect(loaded.some((p) => p.id === builtin.id)).toBe(false);
  });

  it("falls back to empty on corrupt JSON", () => {
    localStorage.setItem("starveil.scenePresets", "{not json");
    expect(loadUserPresets()).toEqual([]);
  });
});
