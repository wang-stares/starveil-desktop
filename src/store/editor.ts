import { create } from "zustand";
import type { Project } from "../lib/types";
import { api } from "../lib/tauri";
import { deleteSegment, splitProjectAt } from "../lib/edit";
import { buildZoomSessions, clamp, sourceToTimeline, timelineDuration, timelineToSource } from "../lib/zoom";
import { newId } from "../lib/scene";
import { useApp } from "./app";

export type LeftTab = "media" | "captions" | "motion" | "scenes" | "assistant";
export type InspectorFocus = "canvas" | "motion" | "captions";

interface EditorState {
  project: Project | null;
  past: Project[];
  future: Project[];
  saved: boolean;
  t: number;
  playing: boolean;
  speed: number;
  selectedCaptionId: string | null;
  selectedSegmentId: string | null;
  selectedMarkerId: string | null;
  selectedZoomId: string | null;
  leftTab: LeftTab;
  inspectorFocus: InspectorFocus;
  revision: number;
  lastCoalesce: { key: string; time: number } | null;

  init: (p: Project) => void;
  mutate: (fn: (draft: Project) => void, opts?: { history?: boolean; coalesce?: string }) => void;
  undo: () => void;
  redo: () => void;
  setT: (t: number, clampToDuration?: boolean) => void;
  stepFrame: (dir: 1 | -1) => void;
  setPlaying: (b: boolean) => void;
  setSpeed: (s: number) => void;
  setLeftTab: (tab: LeftTab) => void;
  setInspectorFocus: (focus: InspectorFocus) => void;
  selectCaption: (id: string | null, focus?: boolean) => void;
  selectSegment: (id: string | null) => void;
  selectMarker: (id: string | null) => void;
  selectZoom: (id: string | null, focus?: boolean) => void;
  splitAtPlayhead: () => void;
  deleteSelection: () => void;
  addCaption: () => void;
  addMarker: () => void;
  jumpToSource: (sourceT: number) => void;
  bumpRevision: () => void;
}

let saveTimer: number | undefined;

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
    selectedSegmentId: null,
    selectedMarkerId: null,
    selectedZoomId: null,
    leftTab: "media",
    inspectorFocus: "canvas",
    revision: 0,
    lastCoalesce: null,

    init(p) {
      window.clearTimeout(saveTimer);
      set({
        project: p,
        past: [],
        future: [],
        saved: true,
        t: 0,
        playing: false,
        speed: 1,
        selectedCaptionId: null,
        selectedSegmentId: p.segments[0]?.id ?? null,
        selectedMarkerId: null,
        selectedZoomId: null,
        leftTab: "media",
        inspectorFocus: "canvas",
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
        const now = performance.now();
        const coalesced =
          !!opts.coalesce && lastCoalesce?.key === opts.coalesce && now - lastCoalesce.time < 850;
        if (!coalesced) {
          past = [...state.past, structuredClone(cur) as Project].slice(-80);
        }
        lastCoalesce = opts.coalesce ? { key: opts.coalesce, time: now } : null;
        future = [];
      }
      const t = clamp(state.t, 0, dur);
      set({
        project: draft,
        past,
        future,
        lastCoalesce,
        saved: false,
        t,
        revision: state.revision + 1,
      });
      scheduleSave(draft);
    },

    undo() {
      const s = get();
      if (!s.project || !s.past.length) return;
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
      });
      scheduleSave(prev);
    },

    redo() {
      const s = get();
      if (!s.project || !s.future.length) return;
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
      const fps = p.asset.fps || 30;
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

    setInspectorFocus(focus) {
      set({ inspectorFocus: focus });
    },

    selectCaption(id, focus = true) {
      selectExclusive({ selectedCaptionId: id });
      if (id) {
        const p = get().project;
        const cap = p?.captions.find((c) => c.id === id);
        if (cap) get().setT(cap.start + 0.01);
      }
      if (focus) set({ inspectorFocus: "captions" });
    },

    selectSegment(id) {
      selectExclusive({ selectedSegmentId: id });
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
      const right = hit ? split.segments.find((seg) => Math.abs(seg.start - hit.sourceT) < 1e-4) : null;
      s.mutate((d) => {
        d.segments = split.segments;
      });
      if (right) get().selectSegment(right.id);
    },

    deleteSelection() {
      const s = get();
      const p = s.project;
      if (!p) return;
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

    jumpToSource(sourceT) {
      const p = get().project;
      if (!p) return;
      const tt = sourceToTimeline(p, sourceT);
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