import type { Caption } from "./types";

/** 在全部字幕（含双语副行）里查找替换文字，返回新数组与替换次数。 */
export function replaceCaptionText(
  captions: Caption[],
  find: string,
  replace: string,
): { captions: Caption[]; count: number } {
  if (!find) return { captions, count: 0 };
  let count = 0;
  const next = captions.map((cap) => {
    let changed = false;
    const swap = (text: string | undefined): string | undefined => {
      if (!text) return text;
      if (!text.includes(find)) return text;
      const parts = text.split(find);
      count += parts.length - 1;
      changed = true;
      return parts.join(replace);
    };
    const text = swap(cap.text) ?? cap.text;
    const text2 = swap(cap.text2);
    return changed ? { ...cap, text, text2 } : cap;
  });
  return { captions: next, count };
}

function clampNum(v: number, lo: number, hi: number) {
  return Math.min(hi, Math.max(lo, v));
}

/**
 * 全部字幕整体时间平移 delta 秒，保持每条字幕时长并限制在 [0, total] 内。
 * 如果所有字幕都已经顶到边界、没有任何变化，返回的 changed 为 false。
 */
export function shiftCaptions(
  captions: Caption[],
  delta: number,
  total: number,
): { captions: Caption[]; changed: boolean } {
  if (!captions.length || !Number.isFinite(delta) || delta === 0) return { captions, changed: false };
  const dur = Math.max(0, total);
  let any = false;
  const next = captions.map((cap) => {
    const len = Math.max(0.05, cap.end - cap.start);
    let start = clampNum(cap.start + delta, 0, Math.max(0, dur - Math.min(len, Math.max(0.05, dur))));
    if (start + len > dur) start = Math.max(0, dur - len);
    let end = Math.min(dur, start + len);
    if (end - start < Math.min(0.05, dur) && dur >= 0.05) {
      end = Math.min(dur, start + 0.05);
      start = Math.max(0, end - 0.05);
    }
    const moved = Math.abs(start - cap.start) > 1e-6 || Math.abs(end - cap.end) > 1e-6;
    if (!moved) return cap;
    any = true;
    return { ...cap, start, end };
  });
  return { captions: any ? next : captions, changed: any };
}

/** 复制字幕 / 标题时的顺延起点：接在原条目后，末尾放不下就收回时间线内，至少挪开 0.2s。 */
export function duplicateStartAfter(start: number, end: number, total: number, minLen: number): number {
  const dur = Math.max(minLen, end - start);
  let ns = end;
  if (ns + dur > total) ns = Math.max(0, total - dur);
  if (Math.abs(ns - start) < 1e-4) ns = Math.min(start + 0.2, Math.max(0, total - dur));
  return clampNum(ns, 0, Math.max(0, total - minLen));
}
