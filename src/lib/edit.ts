import type { Caption, Marker, Project, Segment } from "./types";
import { clamp, timelineDuration, timelineToSource } from "./zoom";
import { DEFAULT_SCENE, DEFAULT_ZOOM, newId } from "./scene";

const MIN_SEG = 0.35;
const MIN_CAP = 0.2;

export function normalizeProject(p: Project): Project {
  const duration = Math.max(0, p.asset?.duration ?? 0);
  let segments = Array.isArray(p.segments) && p.segments.length ? p.segments : [{ id: newId("seg"), start: 0, end: duration }];
  segments = segments
    .map((s) => ({ ...s, start: clamp(s.start, 0, duration), end: clamp(s.end, 0, duration) }))
    .filter((s) => s.end - s.start > 0.02);
  if (!segments.length) segments = [{ id: newId("seg"), start: 0, end: duration }];
  const total = segments.reduce((sum, s) => sum + Math.max(0, s.end - s.start), 0);
  return {
    ...p,
    clicks: (p.clicks ?? []).map((c) => ({ ...c, enabled: c.enabled !== false })),
    segments,
    captions: (p.captions ?? [])
      .map((c) => {
        const start = clamp(Number.isFinite(c.start) ? c.start : 0, 0, total);
        const end = clamp(Number.isFinite(c.end) ? c.end : start + 2, start, total);
        return { ...c, start, end };
      })
      .filter((c) => c.end - c.start > 0.05),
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
    music: p.music && typeof p.music.file === "string" && p.music.file
      ? {
          file: p.music.file,
          name: p.music.name || "未命名配乐",
          duration: Number.isFinite(p.music.duration) ? Math.max(0, p.music.duration) : 0,
          volume: clamp(Number.isFinite(p.music.volume) ? p.music.volume : 80, 0, 100),
          libraryId: p.music.libraryId || "",
        }
      : null,
  };
}

/** 在成片时间的播放头处切开片段，返回新的工程副本；无法切分时返回 null。 */
export function splitProjectAt(project: Project, timelineT: number): Project | null {
  const hit = timelineToSource(project.segments, timelineT);
  if (!hit) return null;
  const seg = project.segments[hit.index];
  const margin = 0.08;
  if (hit.sourceT - seg.start < margin || seg.end - hit.sourceT < margin) return null;
  const left: Segment = { ...seg, end: hit.sourceT };
  const right: Segment = { id: newId("seg"), start: hit.sourceT, end: seg.end };
  const segments = [...project.segments.slice(0, hit.index), left, right, ...project.segments.slice(hit.index + 1)];
  return { ...project, segments };
}

/**
 * 删除成片时间轴上的一段区间 [cutStart, cutEnd)，并同步平移 / 裁切字幕与标记。
 * 删除片段与修剪片段共用这套规则，保证画面内容和字幕、标记始终对齐。
 */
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
    // 落在被裁掉区间 [cutStart, cutEnd) 里的标记随之移除
  }
  return { captions, markers };
}

/** 在成片时间轴 at 处插入一段空白时长（片段向外扩展时），后面的字幕与标记顺延。 */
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

/** 删除片段，并同步平移/裁切成片时间上的字幕与标记。 */
export function deleteSegment(project: Project, segmentId: string): Project {
  if (project.segments.length <= 1) return project;
  const idx = project.segments.findIndex((s) => s.id === segmentId);
  if (idx < 0) return project;
  let acc = 0;
  for (let i = 0; i < idx; i++) acc += project.segments[i].end - project.segments[i].start;
  const removed = project.segments[idx];
  const len = removed.end - removed.start;
  const segments = project.segments.filter((_, i) => i !== idx);
  const shifted = removeTimelineRange(project, acc, acc + len);
  return { ...project, segments, captions: shifted.captions, markers: shifted.markers };
}

/**
 * 修剪片段边缘到给定的成片时间。
 * 除了新的 segments，还会把字幕与标记一起平移 / 裁切，避免修剪后字幕对不上画面内容。
 */
export function trimSegmentAt(project: Project, segmentId: string, edge: "left" | "right", timelineT: number): Project {
  const idx = project.segments.findIndex((s) => s.id === segmentId);
  if (idx < 0) return project;
  const seg = project.segments[idx];
  const oldLen = seg.end - seg.start;
  let acc = 0;
  for (let i = 0; i < idx; i++) acc += project.segments[i].end - project.segments[i].start;
  let newStart = seg.start;
  let newEnd = seg.end;
  if (edge === "left") {
    // 允许向上游 / 下游扩回：拖到片段起点之前就是把之前修剪掉的开头接回来
    const local = clamp(timelineT - acc, -seg.start, oldLen - MIN_SEG);
    newStart = clamp(seg.start + local, 0, seg.end - MIN_SEG);
  } else {
    const local = clamp(timelineT - acc, MIN_SEG, project.asset.duration - seg.start);
    newEnd = clamp(seg.start + local, seg.start + MIN_SEG, project.asset.duration);
  }
  if (Math.abs(newStart - seg.start) < 1e-6 && Math.abs(newEnd - seg.end) < 1e-6) return project;

  const segments = project.segments.map((s, i) => (i === idx ? { ...s, start: newStart, end: newEnd } : s));
  let captions = project.captions;
  let markers = project.markers;
  if (edge === "left") {
    if (newStart > seg.start + 1e-6) {
      const r = removeTimelineRange(project, acc, acc + (newStart - seg.start));
      captions = r.captions;
      markers = r.markers;
    } else if (newStart < seg.start - 1e-6) {
      const r = insertTimelineGap(project, acc, seg.start - newStart);
      captions = r.captions;
      markers = r.markers;
    }
  } else {
    const oldTlEnd = acc + oldLen;
    const newTlEnd = acc + (newEnd - seg.start);
    if (newEnd < seg.end - 1e-6) {
      const r = removeTimelineRange(project, newTlEnd, oldTlEnd);
      captions = r.captions;
      markers = r.markers;
    } else if (newEnd > seg.end + 1e-6) {
      const r = insertTimelineGap(project, oldTlEnd, newEnd - seg.end);
      captions = r.captions;
      markers = r.markers;
    }
  }
  return { ...project, segments, captions, markers };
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