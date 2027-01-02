import { describe, expect, it } from "vitest";
import { clampFps, FPS_DEFAULT, FPS_MAX, FPS_MIN, FPS_PRESETS, fpsFromAsset } from "../fps";

describe("fps helpers", () => {
  it("clamps below min and above max", () => {
    expect(clampFps(0)).toBe(FPS_MIN);
    expect(clampFps(14)).toBe(FPS_MIN);
    expect(clampFps(60)).toBe(60);
    expect(clampFps(61)).toBe(61);
    expect(clampFps(120)).toBe(120);
    expect(clampFps(165)).toBe(165);
    expect(clampFps(185)).toBe(185);
    expect(clampFps(240)).toBe(240);
    expect(clampFps(241)).toBe(FPS_MAX);
    expect(clampFps(480)).toBe(FPS_MAX);
  });

  it("rounds fractional fps and keeps in-range integers", () => {
    expect(clampFps(29.97)).toBe(30);
    expect(clampFps(44.6)).toBe(45);
    expect(clampFps(37)).toBe(37);
  });

  it("falls back to 30 for non-finite input", () => {
    expect(clampFps(Number.NaN)).toBe(FPS_DEFAULT);
    expect(clampFps(Number.POSITIVE_INFINITY)).toBe(FPS_DEFAULT);
  });

  it("derives export default from asset fps", () => {
    expect(fpsFromAsset(29.97)).toBe(30);
    expect(fpsFromAsset(59.94)).toBe(60);
    expect(fpsFromAsset(119.88)).toBe(120);
    expect(fpsFromAsset(144)).toBe(144);
    expect(fpsFromAsset(185)).toBe(185);
    expect(fpsFromAsset(240)).toBe(240);
    expect(fpsFromAsset(300)).toBe(FPS_MAX);
    expect(fpsFromAsset(12)).toBe(FPS_DEFAULT);
    expect(fpsFromAsset(Number.NaN)).toBe(FPS_DEFAULT);
  });

  it("offers sane unique presets inside the slider range", () => {
    expect(new Set(FPS_PRESETS).size).toBe(FPS_PRESETS.length);
    expect(FPS_MAX).toBe(240);
    expect(FPS_PRESETS).toContain(120);
    expect(FPS_PRESETS).toContain(165);
    expect(FPS_PRESETS).toContain(185);
    expect(FPS_PRESETS).toContain(240);
    for (const n of FPS_PRESETS) {
      expect(n).toBeGreaterThanOrEqual(FPS_MIN);
      expect(n).toBeLessThanOrEqual(FPS_MAX);
    }
  });
});
