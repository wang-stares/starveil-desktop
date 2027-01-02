import type { Scene } from "./types";

export interface ColorFilterPreset {
  id: string;
  name: string;
  blurb: string;
  brightness: number;
  contrast: number;
  saturation: number;
  hue: number;
  swatch: [string, string];
}

/**
 * 剪映式滤镜预设：选择后把一组调色参数写入场景，
 * 之后仍可在下方「调节」里继续微调；参数在预览与导出端共用。
 */
export const FILTER_PRESETS: ColorFilterPreset[] = [
  { id: "none", name: "原图", blurb: "不做调色", brightness: 0, contrast: 0, saturation: 0, hue: 0, swatch: ["#DCE6F4", "#F7F9FE"] },
  { id: "clear", name: "清透", blurb: "提亮、轻提对比", brightness: 4, contrast: 6, saturation: 10, hue: 0, swatch: ["#C9E6FF", "#F2FBFF"] },
  { id: "warm", name: "暖阳", blurb: "微暖肤色与日光", brightness: 5, contrast: 4, saturation: 12, hue: -8, swatch: ["#FFD7A8", "#FFF0D9"] },
  { id: "cool", name: "冷调", blurb: "清冷蓝调", brightness: 0, contrast: 6, saturation: 8, hue: 14, swatch: ["#B8D5FF", "#EAF4FF"] },
  { id: "film", name: "胶片", blurb: "低饱和电影感", brightness: -3, contrast: 10, saturation: -14, hue: -6, swatch: ["#C9B99B", "#EFE6D4"] },
  { id: "vivid", name: "鲜明", blurb: "高对比高饱和", brightness: 3, contrast: 12, saturation: 24, hue: 0, swatch: ["#FF9D7A", "#FFE37A"] },
  { id: "mono", name: "黑白", blurb: "经典灰度", brightness: 0, contrast: 8, saturation: -100, hue: 0, swatch: ["#9FA4AD", "#E5E7EB"] },
  { id: "dusk", name: "暮色", blurb: "压暗、偏紫蓝", brightness: -6, contrast: 10, saturation: 6, hue: -18, swatch: ["#7A78B8", "#D8C7E8"] },
];

export function colorPreset(id: string): ColorFilterPreset {
  return FILTER_PRESETS.find((p) => p.id === id) ?? FILTER_PRESETS[0];
}

/** 把预览端的调色参数写成 Canvas 2D 的 CSS filter，顺序和导出端一致。 */
export function filterCss(scene: Pick<Scene, "brightness" | "contrast" | "saturation" | "hue">): string {
  const b = Math.max(-100, Math.min(100, scene.brightness || 0));
  const c = Math.max(-100, Math.min(100, scene.contrast || 0));
  const s = Math.max(-100, Math.min(100, scene.saturation || 0));
  const h = Math.max(-180, Math.min(180, scene.hue || 0));
  if (b === 0 && c === 0 && s === 0 && h === 0) return "none";
  return `brightness(${(1 + b / 100).toFixed(3)}) contrast(${(1 + c / 100).toFixed(3)}) saturate(${(1 + s / 100).toFixed(3)}) hue-rotate(${h.toFixed(1)}deg)`;
}

export function isNeutralGrade(scene: Pick<Scene, "brightness" | "contrast" | "saturation" | "hue">): boolean {
  return !scene.brightness && !scene.contrast && !scene.saturation && !scene.hue;
}

export function gradeFromPreset(preset: ColorFilterPreset): Pick<Scene, "filterId" | "brightness" | "contrast" | "saturation" | "hue"> {
  return {
    filterId: preset.id,
    brightness: preset.brightness,
    contrast: preset.contrast,
    saturation: preset.saturation,
    hue: preset.hue,
  };
}
