import { describe, expect, it } from "vitest";
import { canvasSize, computeLayout, DEFAULT_SCENE, hexToRgba, RATIOS } from "../scene";

describe("canvas & layout geometry", () => {
  it("computes canvas sizes matching the Rust exporter and Android", () => {
    expect(canvasSize("16:9", 1080)).toEqual({ w: 1920, h: 1080 });
    expect(canvasSize("16:9", 720)).toEqual({ w: 1280, h: 720 });
    expect(canvasSize("9:16", 1080)).toEqual({ w: 1080, h: 1920 });
    expect(canvasSize("9:16", 720)).toEqual({ w: 720, h: 1280 });
    expect(canvasSize("1:1", 1080)).toEqual({ w: 1080, h: 1080 });
    expect(canvasSize("1:1", 720)).toEqual({ w: 720, h: 720 });
    expect(canvasSize("4:3", 1080)).toEqual({ w: 1440, h: 1080 });
    expect(canvasSize("4:3", 720)).toEqual({ w: 960, h: 720 });
    expect(canvasSize("21:9", 1080)).toEqual({ w: 2520, h: 1080 });
    expect(canvasSize("16:9", 2160)).toEqual({ w: 3840, h: 2160 });
    expect(canvasSize("9:16", 2160)).toEqual({ w: 2160, h: 3840 });
    expect(canvasSize("21:9", 720)).toEqual({ w: 1680, h: 720 });
    expect(canvasSize("3:4", 1080)).toEqual({ w: 1080, h: 1440 });
    expect(canvasSize("2.39:1", 1080)).toEqual({ w: 2580, h: 1080 });
    expect(canvasSize("1:2.39", 1080)).toEqual({ w: 1080, h: 2580 });
    expect(RATIOS.map((r) => r.id)).toEqual(["16:9", "9:16", "1:1", "4:3", "3:4", "21:9", "2.39:1", "1:2.39"]);
  });

  it("lays out a 16:9 source inside a 16:9 canvas with 5% padding", () => {
    const scene = { ...DEFAULT_SCENE, padding: 5, radius: 2 };
    const layout = computeLayout(1920, 1080, scene, 16 / 9);
    // 四边各留 54px，内容区 1812×972；16:9 源按高度撑满，左右各多出 42px
    expect(layout.content.x).toBeCloseTo(96, 6);
    expect(layout.content.y).toBeCloseTo(54, 6);
    expect(layout.content.w).toBeCloseTo(1728, 6);
    expect(layout.content.h).toBeCloseTo(972, 6);
    expect(layout.radius).toBeGreaterThan(0);
  });

  it("letterboxes a vertical source inside a horizontal canvas", () => {
    const scene = { ...DEFAULT_SCENE, padding: 5, radius: 2 };
    const layout = computeLayout(1920, 1080, scene, 9 / 16);
    expect(layout.content.h).toBeCloseTo(972, 6);
    expect(layout.content.w).toBeCloseTo(972 * (9 / 16), 6);
    // 水平居中
    expect(layout.content.x + layout.content.w / 2).toBeCloseTo(960, 6);
  });

  it("expands a window/device frame around the content and shrinks the stage", () => {
    const base = computeLayout(1920, 1080, { ...DEFAULT_SCENE, padding: 5, radius: 2 }, 16 / 9);
    const win = computeLayout(1920, 1080, { ...DEFAULT_SCENE, padding: 5, radius: 2, frame: "window-dark" }, 16 / 9);
    expect(win.barHeight).toBeGreaterThan(0);
    expect(win.content.h).toBeLessThan(base.content.h);
    expect(win.outer.y).toBeCloseTo(win.content.y - win.barHeight, 6);
    expect(win.outer.h).toBeCloseTo(win.content.h + win.barHeight, 6);
    const phone = computeLayout(1920, 1080, { ...DEFAULT_SCENE, padding: 5, radius: 2, frame: "phone" }, 16 / 9);
    expect(phone.bezel).toBeGreaterThan(0);
    expect(phone.outer.x).toBeCloseTo(phone.content.x - phone.bezel, 6);
    expect(phone.outer.w).toBeCloseTo(phone.content.w + phone.bezel * 2, 6);
    expect(phone.outer.y).toBeCloseTo(phone.content.y - phone.bezel, 6);
  });

  it("shadow strength scales with the scene slider", () => {
    const none = computeLayout(1920, 1080, { ...DEFAULT_SCENE, shadow: 0 }, 16 / 9);
    const strong = computeLayout(1920, 1080, { ...DEFAULT_SCENE, shadow: 80 }, 16 / 9);
    expect(none.shadowAlpha).toBe(0);
    expect(strong.shadowAlpha).toBeCloseTo(0.496, 6);
    expect(strong.shadowBlur).toBeGreaterThan(0);
  });

  it("converts hex colors to rgba", () => {
    expect(hexToRgba("#2E6BFF")).toBe("rgba(46, 107, 255, 1)");
    expect(hexToRgba("#fff", 0.5)).toBe("rgba(255, 255, 255, 0.5)");
  });
});
