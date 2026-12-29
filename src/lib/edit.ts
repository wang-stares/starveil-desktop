import type { Caption, Marker, Project, Segment } from "./types";
import { clamp, timelineDuration, timelineToSource } from "./zoom";
import { newId } from "./scene";

export function normalizeProject(p: Project): Project {
  const duration = p.asset?.duration ?? 0;
  let segments = Array.isArray(p.segments) && p.segments.length ? p.segments : [{ id: newId("seg"), start: 0, end: duration }];
  segments = segments
    .map((s) => ({ ...s, start: clamp(s.start, 0, duration), end: clamp(s.end, 0, duration) }))
    .filter((s) => s.end - s.start > 0.02);
  if (!segments.length) segments = [{ id: newId("seg"), start: 0, end: duration }];
  return {
    ...p,
    clicks: (p.clicks ?? []).map((c) => ({ ...c, enabled: c.enabled !== false })),
    segments,
    captions: (p.captions ?? []).map((c) => ({ ...c })),
    markers: p.markers ?? [],
    scene: { ...p.scene },
    zoom: { ...p.zoom },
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

/** 删除片段，并同步平移/裁切成片时间上的字幕与标记。 */
export function deleteSegment(project: Project, segmentId: string): Project {
  if (project.segments.length <= 1) return project;
  const idx = project.segments.findIndex((s) => s.id === segmentId);
  if (idx < 0) return project;
  let acc = 0;
  for (let i = 0; i < idx; i++) acc += project.segments[i].end - project.segments[i].start;
  const removed = project.segments[idx];
  const len = removed.end - removed.start;
  const cutStart = acc;
  const cutEnd = acc + len;
  const segments = project.segments.filter((_, i) => i !== idx);

  const shiftRange = (a: number, b: number): [number, number] | null => {
    if (b <= cutStart) return [a, b];
    if (a >= cutEnd) return [a - len, b - len];
    if (a >= cutStart && b <= cutEnd) return null;
    // 跨越切口的区间按保留的一侧裁切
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
    const r = shiftRange(m.t, m.t);
    if (r) markers.push({ ...m, t: r[0] });
  }
  return { ...project, segments, captions, markers };
}

/** 修剪片段边缘到给定的成片时间。 */
export function trimSegmentAt(project: Project, segmentId: string, edge: "left" | "right", timelineT: number): Project {
  const idx = project.segments.findIndex((s) => s.id === segmentId);
  if (idx < 0) return project;
  let acc = 0;
  const setEdge = (newSourceT: number) => {
    const segments = project.segments.map((s, i) => (i === idx ? { ...s } : s));
    const seg = segments[idx];
    const MIN = 0.35;
    if (edge === "left") {
      const maxStart = seg.end - MIN;
      seg.start = clamp(newSourceT, Math.max(0, 0), maxStart);
    } else {
      const minEnd = seg.start + MIN;
      seg.end = clamp(newSourceT, minEnd, project.asset.duration);
    }
    return { ...project, segments };
  };
  for (let i = 0; i < idx; i++) acc += project.segments[i].end - project.segments[i].start;
  const seg = project.segments[idx];
  if (edge === "left") {
    const local = clamp(timelineT - acc, 0, seg.end - seg.start);
    return setEdge(seg.start + local);
  }
  const local = clamp(timelineT - acc, 0, seg.end - seg.start);
  return setEdge(seg.start + local);
}

export function moveMarker(project: Project, id: string, t: number): Project {
  const dur = timelineDuration(project);
  return { ...project, markers: project.markers.map((m) => (m.id === id ? { ...m, t: clamp(t, 0, dur) } : m)) };
}