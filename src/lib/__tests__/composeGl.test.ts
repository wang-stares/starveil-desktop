import { describe, expect, it } from "vitest";
import { colorMatrixForScene } from "../composeGl";
import { hasStageOverlay } from "../compose";
import { createProject, DEFAULT_SCENE } from "../scene";
import { buildTitleFromPreset } from "../titles";

const asset = { file: "a.mp4", width: 1920, height: 1080, duration: 12, fps: 30, hasAudio: true };

function applyRow(mat: number[], offset: number[], rgb: [number, number, number]) {
  // mat 是列主序 mat3
  return [0, 1, 2].map((r) => mat[r] * rgb[0] + mat[3 + r] * rgb[1] + mat[6 + r] * rgb[2] + offset[r]);
}

describe("WebGL 调色矩阵", () => {
  it("neutral grade is identity", () => {
    const m = colorMatrixForScene({ brightness: 0, contrast: 0, saturation: 0, hue: 0 });
    expect(m.mat).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);
    expect(m.offset).toEqual([0, 0, 0]);
  });

  it("brightness 100 doubles channels, saturation -100 becomes luminance gray", () => {
    const bright = colorMatrixForScene({ brightness: 100, contrast: 0, saturation: 0, hue: 0 });
    expect(applyRow(bright.mat, bright.offset, [0.25, 0.5, 0.1])).toEqual([0.5, 1, 0.2]);

    const mono = colorMatrixForScene({ brightness: 0, contrast: 0, saturation: -100, hue: 0 });
    const out = applyRow(mono.mat, mono.offset, [0.8, 0.4, 0.2]);
    const luma = 0.213 * 0.8 + 0.715 * 0.4 + 0.072 * 0.2;
    out.forEach((v) => expect(v).toBeCloseTo(luma, 9));
  });

  it("respects CSS filter order brightness → contrast", () => {
    // 先提亮 ×2 再提对比 ×2：斜率 4，截距 -0.5；反过来的截距会是 -1。
    const grade = colorMatrixForScene({ brightness: 100, contrast: 100, saturation: 0, hue: 0 });
    expect(grade.offset[0]).toBeCloseTo(-0.5, 9);
    const out = applyRow(grade.mat, grade.offset, [0.5, 0.25, 0]);
    expect(out[0]).toBeCloseTo(1.5, 9);
    expect(out[1]).toBeCloseTo(0.5, 9);
  });
});

describe("叠加层重绘判断", () => {
  it("skips overlay when there are no active captions, titles or ripples", () => {
    const p = createProject({ asset });
    expect(hasStageOverlay(p, 0)).toBe(false);
    const cap = { id: "cap1", start: 2, end: 4, text: "你好", text2: "" };
    p.captions.push(cap);
    expect(hasStageOverlay(p, 1)).toBe(false);
    expect(hasStageOverlay(p, 3)).toBe(true);
  });

  it("detects active title layers and click ripples", () => {
    const p = createProject({ asset, clicks: [{ id: "clk1", t: 1, x: 0.5, y: 0.5, button: "left", enabled: true }] });
    expect(hasStageOverlay(p, 1.2)).toBe(true); // 点击后 0.2s 内涟漪
    expect(hasStageOverlay(p, 3)).toBe(false);
    p.titles = [buildTitleFromPreset("tag", "ttl1", 5, 12, "标题")];
    expect(hasStageOverlay(p, 6)).toBe(true);
    p.scene = { ...DEFAULT_SCENE, showClicks: false };
    expect(hasStageOverlay(p, 6)).toBe(true); // 标题仍活跃
  });
});
