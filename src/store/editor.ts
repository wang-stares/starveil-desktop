import { create } from "zustand";
import type { LibraryKind, Project } from "../lib/types";
import { api } from "../lib/tauri";
import { deleteSegment, splitProjectAt, trimSegmentAt } from "../lib/edit";
import { buildZoomSessions, clamp, sourceToTimeline, timelineDuration, timelineToSource } from "../lib/zoom";
import { newId } from "../lib/scene";
import { buildTitleFromPreset } from "../lib/titles";
import { segmentAsset } from "../lib/assets";
import { duplicateStartAfter } from "../lib/captionTools";
import { useApp } from "./app";

export type LeftTab = "media" | "music" | "captions" | "titles" | "motion" | "scenes" | "assistant" | "library";
export type InspectorFocus = "canvas" | "motion" | "grade" | "captions" | "clip";

interface EditorState {
  project: Project | null;
  past: Project[];
  future: Project[];
  saved: boolean;
  t: number;
  playing: boolean;
  speed: number;
  selectedCaptionId: string | null;
  selectedTitleId: string | null;
  selectedSegmentId: string | null;
  selectedMarkerId: string | null;
  selectedZoomId: string | null;
  leftTab: LeftTab;
  libraryKind: LibraryKind;
  inspectorFocus: InspectorFocus;
  pickingFocus: boolean;
  revision: number;
  lastCoalesce: { key: string; time: number } | null;

  init: (p: Project) => void;
  mutate: (fn: (draft: Project) => void, opts?: { history?: boolean; coalesce?: string; gesture?: string }) => void;
  endGesture: () => void;
  undo: () => void;
  redo: () => void;
  setT: (t: number, clampToDuration?: boolean) => void;
  stepFrame: (dir: 1 | -1) => void;
  setPlaying: (b: boolean) => void;
  setSpeed: (s: number) => void;
  setLeftTab: (tab: LeftTab) => void;
  setLibraryKind: (kind: LibraryKind) => void;
  setInspectorFocus: (focus: InspectorFocus) => void;
  setPickingFocus: (b: boolean) => void;
  selectCaption: (id: string | null, focus?: boolean, seek?: boolean) => void;
  selectTitle: (id: string | null, seek?: boolean) => void;
  addTitle: (presetId?: string) => string | null;
  selectSegment: (id: string | null) => void;
  selectMarker: (id: string | null) => void;
  selectZoom: (id: string | null, focus?: boolean) => void;
  splitAtPlayhead: () => void;
  trimSegment: (segmentId: string, edge: "left" | "right", timelineT: number, gesture?: string) => void;
  deleteSelection: () => void;
  duplicateSelection: () => void;
  addCaption: () => void;
  addMarker: () => void;
  jumpToSource: (sourceT: number, assetIndex?: number) => void;
  bumpRevision: () => void;
}

let saveTimer: number | undefined;
/** 正在进行的拖拽手势（字幕拖动、片段修剪…）：同一手势内共享一步撤销。 */
let gestureKey: string | null = null;

/** 工程变化后修正失效的选中项，避免右侧面板对着已经不存在的字幕 / 片段编辑。 */
function sanitizedSelection(project: Project, state: EditorState) {
  const captions = new Set(project.captions.map((c) => c.id));
  const titles = new Set((project.titles ?? []).map((t) => t.id));
  const segments = new Set(project.segments.map((s) => s.id));
  const markers = new Set(project.markers.map((m) => m.id));
  const sessions = buildZoomSessions(project.clicks, project.zoom);
  const zooms = new Set(sessions.map((s) => s.id));
  return {
    selectedCaptionId: state.selectedCaptionId && captions.has(state.selectedCaptionId) ? state.selectedCaptionId : null,
    selectedTitleId: state.selectedTitleId && titles.has(state.selectedTitleId) ? state.selectedTitleId : null,
    selectedSegmentId:
      state.selectedSegmentId && segments.has(state.selectedSegmentId) ? state.selectedSegmentId : project.segments[0]?.id ?? null,
    selectedMarkerId: state.selectedMarkerId && markers.has(state.selectedMarkerId) ? state.selectedMarkerId : null,
    selectedZoomId: state.selectedZoomId && zooms.has(state.selectedZoomId) ? state.selectedZoomId : null,
  };
}

export const useEditor = create<EditorState>((set, get) => {
  const scheduleSave = (p: Project) => {
    window.clearTimeout(saveTimer);
    saveTimer = window.setTimeout(async () => {
      try {
        await api.saveProject(p);
        const cur = get().project;
        if (cur && cur.updatedAt === p.updatedAt) set({ saved: true });
      } catch (err) {
        useApp.getState().toast(`保存失败：${String(err)}`, "warn");
      }
    }, 520);
  };

  const selectExclusive = (patch: Partial<EditorState>) =>
    set({
      selectedCaptionId: null,
      selectedTitleId: null,
      selectedSegmentId: null,
      selectedMarkerId: null,
      selectedZoomId: null,
      ...patch,
    });

  return {
    project: null,
    past: [],
    future: [],
    saved: true,
    t: 0,
    playing: false,
    speed: 1,
    selectedCaptionId: null,
    selectedTitleId: null,
    selectedSegmentId: null,
    selectedMarkerId: null,
    selectedZoomId: null,
    leftTab: "media",
    libraryKind: "video",
    inspectorFocus: "canvas",
    pickingFocus: false,
    revision: 0,
    lastCoalesce: null,

    init(p) {
      window.clearTimeout(saveTimer);
      gestureKey = null;
      set({
        project: p,
        past: [],
        future: [],
        saved: true,
        t: 0,
        playing: false,
        speed: 1,
        selectedCaptionId: null,
        selectedTitleId: null,
        selectedSegmentId: p.segments[0]?.id ?? null,
        selectedMarkerId: null,
        selectedZoomId: null,
        leftTab: "media",
        inspectorFocus: "canvas",
        pickingFocus: false,
        revision: get().revision + 1,
        lastCoalesce: null,
      });
    },

    mutate(fn, opts = {}) {
      const state = get();
      const cur = state.project;
      if (!cur) return;
      const draft = structuredClone(cur) as Project;
      fn(draft);
      draft.updatedAt = new Date().toISOString();
      const dur = timelineDuration(draft);

      let past = state.past;
      let future = state.future;
      let lastCoalesce = state.lastCoalesce;
      const history = opts.history !== false;
      if (history) {
        if (opts.gesture) {
          // 一次连续拖拽只记一步撤销，不受拖动时长影响
          if (gestureKey !== opts.gesture) {
            past = [...state.past, structuredClone(cur) as Project].slice(-80);
            future = [];
            gestureKey = opts.gesture;
          }
          lastCoalesce = null;
        } else {
          gestureKey = null;
          const now = performance.now();
          const coalesced =
            !!opts.coalesce && lastCoalesce?.key === opts.coalesce && now - lastCoalesce.time < 850;
          if (!coalesced) {
            past = [...state.past, structuredClone(cur) as Project].slice(-80);
          }
          lastCoalesce = opts.coalesce ? { key: opts.coalesce, time: now } : null;
          future = [];
        }
      }
      const t = clamp(state.t, 0, dur);
      const sel = sanitizedSelection(draft, state);
      set({
        project: draft,
        past,
        future,
        lastCoalesce,
        saved: false,
        t,
        revision: state.revision + 1,
        ...sel,
      });
      scheduleSave(draft);
    },

    endGesture() {
      gestureKey = null;
    },

    undo() {
      const s = get();
      if (!s.project || !s.past.length) return;
      gestureKey = null;
      const prev = s.past[s.past.length - 1];
      const dur = timelineDuration(prev);
      set({
        project: prev,
        past: s.past.slice(0, -1),
        future: [structuredClone(s.project) as Project, ...s.future].slice(0, 80),
        t: clamp(s.t, 0, dur),
        saved: false,
        revision: s.revision + 1,
        lastCoalesce: null,
        ...sanitizedSelection(prev, s),
      });
      scheduleSave(prev);
    },

    redo() {
      const s = get();
      if (!s.project || !s.future.length) return;
      gestureKey = null;
      const next = s.future[0];
      const dur = timelineDuration(next);
      set({
        project: next,
        past: [...s.past, structuredClone(s.project) as Project].slice(-80),
        future: s.future.slice(1),
        t: clamp(s.t, 0, dur),
        saved: false,
        revision: s.revision + 1,
        lastCoalesce: null,
        ...sanitizedSelection(next, s),
      });
      scheduleSave(next);
    },

    setT(t, clampToDuration = true) {
      const p = get().project;
      const dur = p ? timelineDuration(p) : 0;
      const nt = clampToDuration ? clamp(t, 0, dur) : Math.max(0, t);
      set({ t: nt, revision: get().revision + 1 });
    },

    stepFrame(dir) {
      const p = get().project;
      if (!p) return;
      const hit = timelineToSource(p.segments, get().t);
      const asset = hit ? segmentAsset(p, p.segments[hit.index]) : p.asset;
      const fps = asset.fps || p.asset.fps || 30;
      get().setT(get().t + dir / fps);
      set({ playing: false });
    },

    setPlaying(b) {
      set({ playing: b });
    },

    setSpeed(s) {
      set({ speed: s });
    },

    setLeftTab(tab) {
      set({ leftTab: tab });
    },
    setLibraryKind(kind) {
      set({ libraryKind: kind });
    },

    setInspectorFocus(focus) {
      set({ inspectorFocus: focus });
    },

    setPickingFocus(b) {
      set({ pickingFocus: b, playing: false });
    },

    selectCaption(id, focus = true, seek = true) {
      selectExclusive({ selectedCaptionId: id });
      if (id && seek) {
        const p = get().project;
        const cap = p?.captions.find((c) => c.id === id);
        if (cap) {
          set({ playing: false });
          get().setT(cap.start + 0.01);
        }
      }
      if (id && focus) set({ inspectorFocus: "captions" });
    },

    selectTitle(id, seek = true) {
      selectExclusive({ selectedTitleId: id });
      if (id) {
        const title = get().project?.titles?.find((t) => t.id === id);
        if (title && seek) {
          set({ playing: false });
          // 跳到入场动画完成后的位置，选中即可看到完整标题，而不是停在透明度为 0 的起始帧
          const showAt = Math.min(0.45, Math.max(0.05, (title.end - title.start) * 0.35));
          get().setT(title.start + showAt, false);
        }
        set({ leftTab: "titles" });
      }
    },

    addTitle(presetId = "hero") {
      const s = get();
      const p = s.project;
      if (!p) return null;
      const total = timelineDuration(p);
      if (total <= 0.05) {
        useApp.getState().toast("时间线太短，暂时无法添加标题", "warn");
        return null;
      }
      const id = newId("ttl");
      const title = buildTitleFromPreset(presetId, id, s.t, total);
      s.mutate((d) => {
        d.titles = [...(d.titles ?? []), title].sort((a, b) => a.start - b.start);
      });
      s.selectTitle(id, true);
      useApp.getState().toast("已在播放头添加标题，可在左侧直接编辑", "ok");
      return id;
    },

    selectSegment(id) {
      selectExclusive({ selectedSegmentId: id });
      if (id) set({ inspectorFocus: "clip" });
    },

    selectMarker(id) {
      selectExclusive({ selectedMarkerId: id });
    },

    selectZoom(id, focus = true) {
      selectExclusive({ selectedZoomId: id });
      if (focus) set({ inspectorFocus: "motion", leftTab: "motion" });
    },

    splitAtPlayhead() {
      const s = get();
      if (!s.project) return;
      const split = splitProjectAt(s.project, s.t);
      if (!split) {
        useApp.getState().toast("播放头太靠近片段边缘，无法切开", "warn");
        return;
      }
      const hit = timelineToSource(s.project.segments, s.t);
      const right = hit ? split.segments[hit.index + 1] ?? null : null;
      s.mutate((d) => {
        d.segments = split.segments;
      });
      if (right) get().selectSegment(right.id);
      useApp.getState().toast("已在播放头切开画面", "ok");
    },

    trimSegment(segmentId, edge, timelineT, gesture) {
      const s = get();
      const p = s.project;
      if (!p) return;
      // 旧片段起点 / 终点是改之前的值，trimSegmentAt 内部会同步平移字幕与标记
      const seg = p.segments.find((x) => x.id === segmentId);
      if (!seg) return;
      s.mutate(
        (d) => {
          const target = d.segments.find((x) => x.id === segmentId);
          if (!target) return;
          target.start = seg.start;
          target.end = seg.end;
          const next = trimSegmentAt(d, segmentId, edge, timelineT);
          d.segments = next.segments;
          d.captions = next.captions;
          d.markers = next.markers;
        },
        gesture ? { gesture } : undefined
      );
    },

    deleteSelection() {
      const s = get();
      const p = s.project;
      if (!p) return;
      if (s.selectedTitleId) {
        const id = s.selectedTitleId;
        s.mutate((d) => {
          d.titles = (d.titles ?? []).filter((t) => t.id !== id);
        });
        set({ selectedTitleId: null });
        return;
      }
      if (s.selectedCaptionId) {
        const id = s.selectedCaptionId;
        s.mutate((d) => {
          d.captions = d.captions.filter((c) => c.id !== id);
        });
        set({ selectedCaptionId: null });
        return;
      }
      if (s.selectedZoomId) {
        const session = buildZoomSessions(p.clicks, p.zoom).find((x) => x.id === s.selectedZoomId);
        if (session) {
          const ids = new Set(session.clicks.map((c) => c.id));
          s.mutate((d) => {
            d.clicks.forEach((c) => {
              if (ids.has(c.id)) c.enabled = false;
            });
          });
        }
        set({ selectedZoomId: null });
        return;
      }
      if (s.selectedMarkerId) {
        const id = s.selectedMarkerId;
        s.mutate((d) => {
          d.markers = d.markers.filter((m) => m.id !== id);
        });
        set({ selectedMarkerId: null });
        return;
      }
      if (s.selectedSegmentId) {
        if (p.segments.length <= 1) {
          useApp.getState().toast("至少保留一段画面，可以先在开头结尾修剪", "warn");
          return;
        }
        const id = s.selectedSegmentId;
        const next = deleteSegment(p, id);
        s.mutate((d) => {
          d.segments = next.segments;
          d.captions = next.captions;
          d.markers = next.markers;
        });
        set({ selectedSegmentId: get().project?.segments[0]?.id ?? null });
      }
    },

    duplicateSelection() {
      const s = get();
      const p = s.project;
      if (!p) return;
      const total = timelineDuration(p);
      if (s.selectedCaptionId) {
        const idx = p.captions.findIndex((c) => c.id === s.selectedCaptionId);
        if (idx >= 0) {
          const orig = p.captions[idx];
          const dur = Math.max(0.1, orig.end - orig.start);
          const ns = duplicateStartAfter(orig.start, orig.end, total, 0.1);
          const copy = { ...orig, id: newId("cap"), start: ns, end: Math.min(total, ns + dur) };
          if (copy.end <= copy.start + 0.01) copy.end = Math.min(total, copy.start + 0.1);
          s.mutate((d) => {
            d.captions.splice(idx + 1, 0, copy);
          });
          get().selectCaption(copy.id);
          useApp.getState().toast("已复制字幕", "ok");
          return;
        }
      }
      if (s.selectedTitleId) {
        const titles = p.titles ?? [];
        const idx = titles.findIndex((t) => t.id === s.selectedTitleId);
        if (idx >= 0) {
          const orig = titles[idx];
          const dur = Math.max(0.2, orig.end - orig.start);
          const ns = duplicateStartAfter(orig.start, orig.end, total, 0.2);
          const copy = { ...orig, id: newId("ttl"), start: ns, end: Math.min(total, ns + dur) };
          if (copy.end <= copy.start + 0.01) copy.end = Math.min(total, copy.start + 0.2);
          s.mutate((d) => {
            const list = d.titles ?? [];
            list.splice(idx + 1, 0, copy);
            d.titles = list;
          });
          get().selectTitle(copy.id, true);
          useApp.getState().toast("已复制标题", "ok");
          return;
        }
      }
      if (s.selectedSegmentId) {
        const idx = p.segments.findIndex((x) => x.id === s.selectedSegmentId);
        if (idx >= 0) {
          const copy = { ...structuredClone(p.segments[idx]), id: newId("seg") };
          s.mutate((d) => {
            d.segments.splice(idx + 1, 0, copy);
          });
          get().selectSegment(copy.id);
          useApp.getState().toast("已复制片段", "ok");
          return;
        }
      }
      useApp.getState().toast("先选中一个片段、字幕或标题再复制", "info");
    },

    addCaption() {
      const s = get();
      const p = s.project;
      if (!p) return;
      const dur = timelineDuration(p);
      const start = clamp(s.t, 0, Math.max(0, dur - 0.4));
      const next = p.captions.filter((c) => c.start > start).sort((a, b) => a.start - b.start)[0];
      const end = Math.min(dur, next ? Math.min(next.start, start + 2.6) : start + 2.6);
      const id = newId("cap");
      s.mutate((d) => {
        d.captions.push({ id, start, end: Math.max(start + 0.4, end), text: "在这里输入字幕", text2: "" });
      });
      s.selectCaption(id);
      set({ leftTab: "captions" });
    },

    addMarker() {
      const s = get();
      const p = s.project;
      if (!p) return;
      const id = newId("mk");
      s.mutate((d) => {
        d.markers.push({ id, t: s.t, label: "" });
        d.markers.sort((a, b) => a.t - b.t);
      });
      s.selectMarker(id);
      set({ leftTab: "media" });
    },

    jumpToSource(sourceT, assetIndex = 0) {
      const p = get().project;
      if (!p) return;
      const tt = sourceToTimeline(p, sourceT, assetIndex);
      if (tt === null) {
        useApp.getState().toast("这次点击所在的内容已被剪掉", "info");
        return;
      }
      get().setT(tt + 0.01);
      set({ playing: false });
    },

    bumpRevision() {
      set({ revision: get().revision + 1 });
    },
  };
});