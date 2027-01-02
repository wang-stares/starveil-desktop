import type { Project } from "./types";
import { buildTimelineLayout } from "./timeline";
import { timelineDuration } from "./zoom";

/** 把 value 吸附到 tolerance 范围内最近的候选点；没有命中则原样返回。 */
export function snapTime(value: number, candidates: number[], tolerance: number): number {
  let best = value;
  let bestDist = tolerance + 1e-9;
  for (const c of candidates) {
    if (!Number.isFinite(c)) continue;
    const d = Math.abs(c - value);
    if (d <= tolerance && d < bestDist) {
      best = c;
      bestDist = d;
    }
  }
  return best;
}

export type SnapExcludeKind = "segment" | "caption" | "title" | "marker";

/** 收集时间线上可吸附的边界：首尾、播放头、标记、其它片段 / 字幕 / 标题的起止点。 */
export function snapCandidates(
  project: Project,
  playhead: number,
  exclude?: { kind: SnapExcludeKind; id: string },
): number[] {
  const out: number[] = [0, timelineDuration(project)];
  if (Number.isFinite(playhead) && playhead > 0) out.push(playhead);
  for (const m of project.markers) {
    if (!(exclude?.kind === "marker" && m.id === exclude.id)) out.push(m.t);
  }
  const layout = buildTimelineLayout(project.segments);
  project.segments.forEach((seg, i) => {
    if (exclude?.kind === "segment" && seg.id === exclude.id) return;
    const span = layout.spans[i];
    if (span) out.push(span.start, span.end);
  });
  for (const c of project.captions) {
    if (exclude?.kind === "caption" && c.id === exclude.id) continue;
    out.push(c.start, c.end);
  }
  for (const t of project.titles ?? []) {
    if (exclude?.kind === "title" && t.id === exclude.id) continue;
    out.push(t.start, t.end);
  }
  return out;
}

/** 拖动整段字幕 / 标题时同时尝试起点和终点吸附，选择离原始位置更近的结果。 */
export function snapMoveStart(rawStart: number, length: number, candidates: number[], tolerance: number): number {
  const rawEnd = rawStart + length;
  const a = snapTime(rawStart, candidates, tolerance);
  const bEnd = snapTime(rawEnd, candidates, tolerance);
  const aHit = a !== rawStart;
  const bHit = bEnd !== rawEnd;
  if (!aHit && !bHit) return rawStart;
  if (!aHit) return bEnd - length;
  if (!bHit) return a;
  return Math.abs(a - rawStart) <= Math.abs(bEnd - length - rawStart) ? a : bEnd - length;
}
