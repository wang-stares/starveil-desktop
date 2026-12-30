/**
 * 颜色换算工具（与 Android 端 core/ColorMath.kt 保持同一套算法）。
 * HSV：h ∈ [0,360)、s ∈ [0,1]、v ∈ [0,1]；十六进制统一输出大写 "#RRGGBB"。
 */
export interface Hsv {
  h: number;
  s: number;
  v: number;
}

const clamp01 = (v: number) => Math.min(1, Math.max(0, v));

/** HSV → "#RRGGBB"。超出范围的值会被收敛到合法区间。 */
export function hsvToHex(h: number, s: number, v: number): string {
  const hh = ((h % 360) + 360) % 360;
  const ss = clamp01(s);
  const vv = clamp01(v);
  const c = vv * ss;
  const x = c * (1 - Math.abs(((hh / 60) % 2) - 1));
  const m = vv - c;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hh < 60) [r1, g1, b1] = [c, x, 0];
  else if (hh < 120) [r1, g1, b1] = [x, c, 0];
  else if (hh < 180) [r1, g1, b1] = [0, c, x];
  else if (hh < 240) [r1, g1, b1] = [0, x, c];
  else if (hh < 300) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  const to = (n: number) => Math.min(255, Math.max(0, Math.round((n + m) * 255)));
  return `#${[to(r1), to(g1), to(b1)].map((n) => n.toString(16).padStart(2, "0")).join("").toUpperCase()}`;
}

/** 把任意写法规范成 "#RRGGBB"：支持带不带 #、3 位缩写、大小写、首尾空格；非法返回 null。 */
export function normalizeHex(input: string): string | null {
  let s = (input ?? "").trim();
  if (s.startsWith("#")) s = s.slice(1);
  if (s.length === 3) s = s.split("").map((c) => c + c).join("");
  if (s.length !== 6 || !/^[0-9a-fA-F]{6}$/.test(s)) return null;
  return `#${s.toUpperCase()}`;
}

/** "#RRGGBB" / "RRGGBB" / "#RGB" → HSV；非法输入返回 null。 */
export function hexToHsv(hex: string): Hsv | null {
  const norm = normalizeHex(hex);
  if (!norm) return null;
  const r = parseInt(norm.slice(1, 3), 16) / 255;
  const g = parseInt(norm.slice(3, 5), 16) / 255;
  const b = parseInt(norm.slice(5, 7), 16) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  const v = max;
  const s = max <= 0 ? 0 : d / max;
  let h = 0;
  if (d > 1e-6) {
    if (max === r) h = 60 * (((g - b) / d) % 6);
    else if (max === g) h = 60 * ((b - r) / d + 2);
    else h = 60 * ((r - g) / d + 4);
  }
  if (h < 0) h += 360;
  return { h, s: clamp01(s), v: clamp01(v) };
}

/** 简单相对亮度（0..1），用于决定叠在上面的文字用深色还是浅色。 */
export function luminance(hex: string): number {
  const norm = normalizeHex(hex);
  if (!norm) return 1;
  const r = parseInt(norm.slice(1, 3), 16) / 255;
  const g = parseInt(norm.slice(3, 5), 16) / 255;
  const b = parseInt(norm.slice(5, 7), 16) / 255;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}