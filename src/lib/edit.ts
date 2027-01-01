import type { Asset, Caption, Marker, Project, Segment, TitleLayer } from "./types";
import { clamp } from "./zoom";
import { clampAssetIndex, projectAssets, segmentAsset } from "./assets";
import { DEFAULT_SCENE, DEFAULT_ZOOM, newId } from "./scene";
import { sanitizeTitle } from "./titles";
import {
  buildTimelineLayout,
  clipSpeed,
  defaultAnimation,
  defaultTransition,
  sanitizeCrop,
  sanitizeSegment,
  timelineDuration,
  timelineHits,
} from "./timeline";

const MIN_SEG = 0.35;
const MIN_CAP = 0.2;

export function normalizeProject(p: Project): Project {
  const rawAssets = Array.isArray(p.assets) && p.assets.length ? p.assets : p.asset ? [p.asset] : [];
  const assets: Asset[] = rawAssets.filter((a) => a && typeof a.file === "string" && a.file);
  if (!assets.length && p.asset) assets.push(p.asset);
  const primary = assets[0] ?? p.asset;
  const durationOf = (i: number) => Math.max(0, assets[i]?.duration ?? primary?.duration ?? 0);
  const duration = durationOf(0);
  let segments = Array.isArray(p.segments) && p.segments.length ? p.segments : [defaultSegmentFor(duration, 0)];
  segments = segments
    .map((s) => {
      const ai = clampAssetIndex(s.assetIndex ?? 0, assets);
      return sanitizeSegment({ ...s, assetIndex: ai }, durationOf(ai), assets.length);
    })
    .filter((s) => s.end - s.start > 0.02);
  if (!segments.length) segments = [defaultSegmentFor(duration, 0)];
  segments = segments.map((s, i) => (i === 0 ? { ...s, transition: defaultTransition("none") } : s));
  const total = timelineDuration({ segments });
  return {
    ...p,
    asset: primary,
    assets,
    clicks: (p.clicks ?? []).map((c) => ({
      ...c,
      assetIndex: clampAssetIndex(c.assetIndex ?? 0, assets),
      enabled: c.enabled !== false,
    })),
    segments,
    captions: (p.captions ?? [])
      .map((c) => {
        const start = clamp(Number.isFinite(c.start) ? c.start : 0, 0, total);
        const end = clamp(Number.isFinite(c.end) ? c.end : start + 2, start, total);
        return { ...c, start, end };
      })
      .filter((c) => c.end - c.start > 0.05),
    titles: (p.titles ?? [])
      .map((t) => sanitizeTitle(t, total))
      .filter((t): t is TitleLayer => t !== null)
      .sort((a, b) => a.start - b.start),
    markers: (p.markers ?? []).map((m) => ({ ...m, t: clamp(Number.isFinite(m.t) ? m.t : 0, 0, total) })),
    scene: {
      ...DEFAULT_SCENE,
      ...(p.scene ?? {}),
      filterId: (p.scene?.filterId ?? "none") || "none",
      brightness: clamp(Number.isFinite(p.scene?.brightness) ? p.scene!.brightness : 0, -100, 100),
      contrast: clamp(Number.isFinite(p.scene?.contrast) ? p.scene!.contrast : 0, -100, 100),
      saturation: clamp(Number.isFinite(p.scene?.saturation) ? p.scene!.saturation : 0, -100, 100),
      hue: clamp(Number.isFinite(p.scene?.hue) ? p.scene!.hue : 0, -180, 180),
      flipH: p.scene?.flipH === true,
      flipV: p.scene?.flipV === true,
    },
    zoom: { ...DEFAULT_ZOOM, ...(p.zoom ?? {}) },
    audioMute: p.audioMute === true,
    originalVolume: clamp(Number.isFinite(p.originalVolume) ? p.originalVolume : 100, 0, 100),
    music: p.music && typeof p.music.file === "string" && p.music.file
      ? {
          file: p.music.file,
          name: p.music.name || "未命名配乐",
          duration: Number.isFinite(p.music.duration) ? Math.max(0, p.music.duration) : 0,
          volume: clamp(Number.isFinite(p.music.volume) ? p.music.volume : 80, 0, 100),
          fadeIn: clamp(Number.isFinite(p.music.fadeIn) ? p.music.fadeIn : 0, 0, 5),
          fadeOut: clamp(Number.isFinite(p.music.fadeOut) ? p.music.fadeOut : 0, 0, 5),
          libraryId: p.music.libraryId || "",
        }
      : null,
  };
}

function defaultSegmentFor(duration: number, assetIndex = 0): Segment {
  return sanitizeSegment(
    {
      id: newId("seg"),
      assetIndex,
      start: 0,
      end: duration,
      speed: 1,
      crop: sanitizeCrop(undefined),
      rotation: 0,
      enter: defaultAnimation("none"),
      exit: defaultAnimation("none"),
      transition: defaultTransition("none"),
    },
    duration
  );
}

type MarkLoc = { time: number | null; spanStart: number; spanEnd: number; atTrimEdge: boolean };

/** 把旧成片时间映射到新片段集合下的成片时间（按源时间保持字幕 / 标记与画面同步）。 */
function remapMarks(
  oldSegments: Segment[],
  newSegments: Segment[],
  captions: Caption[],
  markers: Marker[],
  titles: TitleLayer[] = []
): { captions: Caption[]; markers: Marker[]; titles: TitleLayer[] } {
  const newLayout = buildTimelineLayout(newSegments);
  const spanById = new Map<string, { start: number; end: number; speed: number; seg: Segment }>();
  for (const sp of newLayout.spans) {
    spanById.set(newSegments[sp.index].id, {
      start: sp.start,
      end: sp.end,
      speed: sp.speed,
      seg: newSegments[sp.index],
    });
  }
  const locate = (t: number): MarkLoc => {
    const { hits } = timelineHits(oldSegments, t);
    if (!hits.length) return { time: null, spanStart: 0, spanEnd: newLayout.total, atTrimEdge: false };
    for (let i = hits.length - 1; i >= 0; i--) {
      const h = hits[i];
      const target = spanById.get(h.segmentId);
      if (!target) continue;
      // 时间点落在已被裁掉的源内容里：视为不可见，由调用方按相邻段的边界截断
      if (h.sourceT < target.seg.start - 1e-6 || h.sourceT > target.seg.end + 1e-6) {
        return { time: null, spanStart: target.start, spanEnd: target.end, atTrimEdge: true };
      }
      const out = target.start + (h.sourceT - target.seg.start) / clipSpeed(target.seg);
      const oldSeg = oldSegments[h.index];
      const mapped = clamp(out, target.start, target.end);
      const oldT = h.span.start + h.localOut;
      const atTrimEdge =
        (target.seg.start > oldSeg.start + 1e-6 && Math.abs(mapped - target.start) < 1e-6 && oldT <= target.start + 1e-6) ||
        (target.seg.end < oldSeg.end - 1e-6 && Math.abs(mapped - target.end) < 1e-6 && oldT >= target.end - 1e-6);
      return {
        time: mapped,
        spanStart: target.start,
        spanEnd: target.end,
        atTrimEdge,
      };
    }
    return { time: null, spanStart: 0, spanEnd: newLayout.total, atTrimEdge: false };
  };
  const remapSpans = <T extends { start: number; end: number }>(items: T[]): T[] => {
    const out: T[] = [];
    for (const c of items) {
      const ls = locate(c.start);
      const le = locate(c.end);
      if (ls.time === null && le.time === null) {
        // 两个端点都在被删除 / 裁掉的区域里 → 整条丢弃
        if (ls.spanStart === le.spanStart && ls.spanEnd === le.spanEnd) continue;
        const at = le.spanEnd;
        if (at > 0.05) out.push({ ...c, start: 0, end: at });
        continue;
      }
      const start = ls.time ?? Math.min(le.spanStart, le.time ?? le.spanStart);
      const end = le.time ?? ls.spanEnd;
      const total = newLayout.total;
      const ns = clamp(start, 0, total);
      const ne = clamp(end, 0, total);
      const a = Math.min(ns, ne);
      const b = Math.max(ns, ne);
      if (b - a > 0.05) out.push({ ...c, start: a, end: b });
    }
    return out;
  };
  const nextCaptions = remapSpans(captions);
  const nextTitles = remapSpans(titles);
  const nextMarkers: Marker[] = [];
  for (const m of markers) {
    const loc = locate(m.t);
    if (loc.time !== null && !loc.atTrimEdge) nextMarkers.push({ ...m, t: loc.time });
  }
  return { captions: nextCaptions, markers: nextMarkers, titles: nextTitles };
}

/** 在成片时间的播放头处切开片段，返回新的工程副本；无法切分或正处转场时返回 null。 */
export function splitProjectAt(project: Project, timelineT: number): Project | null {
  const { hits, transition } = timelineHits(project.segments, timelineT);
  if (!hits.length || transition) return null;
  const hit = hits[0];
  const seg = project.segments[hit.index];
  const margin = 0.08;
  if (hit.sourceT - seg.start < margin || seg.end - hit.sourceT < margin) return null;
  const left: Segment = { ...seg, end: hit.sourceT, exit: defaultAnimation("none") };
  const right: Segment = {
    ...seg,
    id: newId("seg"),
    start: hit.sourceT,
    enter: defaultAnimation("none"),
    transition: defaultTransition("none"),
  };
  const segments = [...project.segments.slice(0, hit.index), left, right, ...project.segments.slice(hit.index + 1)];
  const remapped = remapMarks(project.segments, segments, project.captions, project.markers, project.titles ?? []);
  return { ...project, segments, captions: remapped.captions, markers: remapped.markers, titles: remapped.titles };
}

/**
 * 删除片段，并同步重排字幕与标记。
 * 删除后新的相邻片段之间不继承旧转场；原第二段的转场清空。
 */
export function deleteSegment(project: Project, segmentId: string): Project {
  if (project.segments.length <= 1) return project;
  const idx = project.segments.findIndex((s) => s.id === segmentId);
  if (idx < 0) return project;
  const segments = project.segments
    .filter((_, i) => i !== idx)
    .map((s, i) => {
      if (i === 0) return { ...s, transition: defaultTransition("none") };
      // 被删除片段的后一段现在与新的前一段相邻，不继承旧转场
      if (i === idx) return { ...s, transition: defaultTransition("none") };
      return s;
    });
  const remapped = remapMarks(project.segments, segments, project.captions, project.markers, project.titles ?? []);
  return { ...project, segments, captions: remapped.captions, markers: remapped.markers, titles: remapped.titles };
}

/**
 * 修剪片段边缘到给定的成片时间（自动换算变速与转场重叠）。
 */
export function trimSegmentAt(project: Project, segmentId: string, edge: "left" | "right", timelineT: number): Project {
  const idx = project.segments.findIndex((s) => s.id === segmentId);
  if (idx < 0) return project;
  const seg = project.segments[idx];
  const layout = buildTimelineLayout(project.segments);
  const span = layout.spans[idx];
  const speed = clipSpeed(seg);
  const sourceDelta = (timelineT - span.start) * speed;
  let newStart = seg.start;
  let newEnd = seg.end;
  if (edge === "left") {
    newStart = clamp(seg.start + sourceDelta, 0, seg.end - MIN_SEG);
  } else {
    const assetDur = Math.max(0, segmentAsset(project, seg).duration);
    newEnd = clamp(seg.start + sourceDelta, seg.start + MIN_SEG, assetDur);
  }
  if (Math.abs(newStart - seg.start) < 1e-6 && Math.abs(newEnd - seg.end) < 1e-6) return project;
  const segments = project.segments.map((s, i) => (i === idx ? { ...s, start: newStart, end: newEnd } : s));
  const remapped = remapMarks(project.segments, segments, project.captions, project.markers, project.titles ?? []);
  return { ...project, segments, captions: remapped.captions, markers: remapped.markers, titles: remapped.titles };
}

export function moveMarker(project: Project, id: string, t: number): Project {
  const dur = timelineDuration(project);
  return { ...project, markers: project.markers.map((m) => (m.id === id ? { ...m, t: clamp(t, 0, dur) } : m)) };
}

/** 拖动字幕条：在成片时间上平移或改起止点，最短保留 MIN_CAP 秒并夹在 [0, total] 内。 */
export function moveCaption(
  project: Project,
  id: string,
  mode: "move" | "left" | "right",
  baseStart: number,
  baseEnd: number,
  delta: number,
  total = timelineDuration(project)
): Project {
  const minLen = MIN_CAP;
  let start = baseStart;
  let end = baseEnd;
  if (mode === "move") {
    const len = baseEnd - baseStart;
    const maxStart = Math.max(0, total - len);
    start = clamp(baseStart + delta, 0, maxStart);
    end = start + len;
  } else if (mode === "left") {
    start = clamp(baseStart + delta, 0, baseEnd - minLen);
    end = baseEnd;
  } else {
    end = clamp(baseEnd + delta, baseStart + minLen, Math.max(baseStart + minLen, total));
    start = baseStart;
  }
  return {
    ...project,
    captions: project.captions.map((c) => (c.id === id ? { ...c, start, end } : c)),
  };
}

/** 从成片时间轴移除 [cutStart, cutEnd) 并平移 / 裁切字幕与标记（通用片段级工具）。 */
export function removeTimelineRange(
  project: Pick<Project, "captions" | "markers">,
  cutStart: number,
  cutEnd: number
): { captions: Caption[]; markers: Marker[] } {
  const len = cutEnd - cutStart;
  if (len <= 0) return { captions: project.captions, markers: project.markers };
  const shiftRange = (a: number, b: number): [number, number] | null => {
    if (b <= cutStart) return [a, b];
    if (a >= cutEnd) return [a - len, b - len];
    if (a >= cutStart && b <= cutEnd) return null;
    if (a < cutStart && b > cutEnd) return [a, b - len];
    if (a < cutStart) return [a, cutStart];
    return [cutStart, b - len];
  };
  const captions: Caption[] = [];
  for (const c of project.captions) {
    const r = shiftRange(c.start, c.end);
    if (r && r[1] - r[0] > 0.05) captions.push({ ...c, start: r[0], end: r[1] });
  }
  const markers: Marker[] = [];
  for (const m of project.markers) {
    if (m.t < cutStart) markers.push(m);
    else if (m.t >= cutEnd) markers.push({ ...m, t: m.t - len });
  }
  return { captions, markers };
}

/** 在成片时间轴 at 处插入一段空白时长，后面的字幕与标记顺延。 */
export function insertTimelineGap(
  project: Pick<Project, "captions" | "markers">,
  at: number,
  len: number
): { captions: Caption[]; markers: Marker[] } {
  if (len <= 0) return { captions: project.captions, markers: project.markers };
  const captions = project.captions.map((c) => {
    if (c.end <= at) return c;
    if (c.start >= at) return { ...c, start: c.start + len, end: c.end + len };
    return { ...c, end: c.end + len };
  });
  const markers = project.markers.map((m) => (m.t >= at ? { ...m, t: m.t + len } : m));
  return { captions, markers };
}
