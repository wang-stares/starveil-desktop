import { describe, expect, it } from "vitest";
import { hexToHsv, hsvToHex, luminance, normalizeHex } from "../color";

describe("color math", () => {
  it("converts primary hues", () => {
    expect(hsvToHex(0, 1, 1)).toBe("#FF0000");
    expect(hsvToHex(120, 1, 1)).toBe("#00FF00");
    expect(hsvToHex(240, 1, 1)).toBe("#0000FF");
    expect(hsvToHex(0, 0, 1)).toBe("#FFFFFF");
    expect(hsvToHex(0, 0, 0)).toBe("#000000");
  });

  it("clamps out-of-range saturation and value", () => {
    // 与 Android ColorMathTest 一致：饱和度和明度夹到 1，而不是变白
    expect(hsvToHex(200, 5, 3)).toBe("#00AAFF");
    expect(hsvToHex(-60, 0.5, 0.5)).toBe("#804080");
  });

  it("round-trips hex ↔ hsv within one step", () => {
    for (const hex of ["#2E6BFF", "#22397D", "#7C5CFF", "#F3F4F6", "#080D1F", "#E8ECFF"]) {
      const hsv = hexToHsv(hex)!;
      expect(hsvToHex(hsv.h, hsv.s, hsv.v)).toBe(hex);
    }
  });

  it("normalizes messy hex inputs", () => {
    expect(normalizeHex("2e6bff")).toBe("#2E6BFF");
    expect(normalizeHex("  #abc ")).toBe("#AABBCC");
    expect(normalizeHex("#12")).toBeNull();
    expect(normalizeHex("zzz")).toBeNull();
    expect(normalizeHex("")).toBeNull();
  });

  it("parses hue around the wheel", () => {
    const hsv = hexToHsv("#2E6BFF")!;
    expect(hsv.h).toBeGreaterThan(218);
    expect(hsv.h).toBeLessThan(226);
    expect(hsv.s).toBeGreaterThan(0.8);
    expect(hsv.v).toBeCloseTo(1, 5);
  });

  it("computes luminance ordering", () => {
    expect(luminance("#FFFFFF")).toBeCloseTo(1, 5);
    expect(luminance("#000000")).toBeCloseTo(0, 5);
    expect(luminance("#2E6BFF")).toBeLessThan(luminance("#E8ECFF"));
  });
});
