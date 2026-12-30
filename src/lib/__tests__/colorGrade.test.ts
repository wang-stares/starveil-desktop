import { describe, expect, it } from "vitest";
import { FILTER_PRESETS, colorPreset, filterCss, gradeFromPreset, isNeutralGrade } from "../colorGrade";
import { DEFAULT_SCENE } from "../scene";
import { normalizeProject } from "../edit";
import { DEMO_PROJECT } from "../demo";

describe("colorGrade", () => {
  it("keeps the original preset neutral", () => {
    const original = colorPreset("none");
    expect(isNeutralGrade(gradeFromPreset(original))).toBe(true);
    expect(filterCss({ brightness: 0, contrast: 0, saturation: 0, hue: 0 })).toBe("none");
  });

  it("maps all filter presets into safe adjustment ranges", () => {
    for (const p of FILTER_PRESETS) {
      expect(p.brightness).toBeGreaterThanOrEqual(-100);
      expect(p.brightness).toBeLessThanOrEqual(100);
      expect(p.contrast).toBeGreaterThanOrEqual(-100);
      expect(p.contrast).toBeLessThanOrEqual(100);
      expect(p.saturation).toBeGreaterThanOrEqual(-100);
      expect(p.saturation).toBeLessThanOrEqual(100);
      expect(p.hue).toBeGreaterThanOrEqual(-180);
      expect(p.hue).toBeLessThanOrEqual(180);
    }
  });

  it("builds a deterministic CSS filter string in brightness-contrast-saturation-hue order", () => {
    const css = filterCss({ brightness: 10, contrast: -20, saturation: 50, hue: -30 });
    expect(css).toBe("brightness(1.100) contrast(0.800) saturate(1.500) hue-rotate(-30.0deg)");
  });

  it("normalizes legacy projects without grade fields and clamps out-of-range values", () => {
    const legacy = { ...DEMO_PROJECT, scene: { ...DEFAULT_SCENE } } as any;
    delete legacy.scene.filterId;
    delete legacy.scene.brightness;
    delete legacy.scene.contrast;
    delete legacy.scene.saturation;
    delete legacy.scene.hue;
    const normalized = normalizeProject(legacy);
    expect(normalized.scene.filterId).toBe("none");
    expect(normalized.scene.brightness).toBe(0);

    const wild = normalizeProject({
      ...DEMO_PROJECT,
      scene: { ...DEFAULT_SCENE, brightness: 999, contrast: -999, saturation: 250, hue: 500 },
    });
    expect(wild.scene.brightness).toBe(100);
    expect(wild.scene.contrast).toBe(-100);
    expect(wild.scene.saturation).toBe(100);
    expect(wild.scene.hue).toBe(180);
  });
});
