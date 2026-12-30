import { describe, expect, it } from "vitest";
import { clampFps, FPS_DEFAULT, FPS_MAX, FPS_MIN, FPS_PRESETS, fpsFromAsset } from "../fps";

describe("fps helpers", () => {
  it("clamps below min and above max", () => {
    expect(clampFps(0)).toBe(FPS_MIN);
    expect(clampFps(14)).toBe(FPS_MIN);
    expect(clampFps(61)).toBe(FPS_MAX);
    expect(clampFps(240)).toBe(FPS_MAX);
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
    expect(fpsFromAsset(12)).toBe(FPS_DEFAULT);
    expect(fpsFromAsset(Number.NaN)).toBe(FPS_DEFAULT);
  });

  it("offers sane unique presets inside the slider range", () => {
    expect(new Set(FPS_PRESETS).size).toBe(FPS_PRESETS.length);
    for (const n of FPS_PRESETS) {
      expect(n).toBeGreaterThanOrEqual(FPS_MIN);
      expect(n).toBeLessThanOrEqual(FPS_MAX);
    }
  });
});
