import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import {
  Activity,
  Bookmark,
  Captions as CaptionsIcon,
  Copy,
  Film,
  Flag,
  Magnet,
  Maximize2,
  Minus,
  MousePointer2,
  Plus,
  Redo2,
  Scissors,
  Sparkles,
  Trash2,
  Type,
  Undo2,
} from "lucide-react";
import { useEditor } from "../store/editor";
import { useMedia } from "../store/media";
import { ClipWaveform } from "./ClipWaveform";
import { snapCandidates, snapMoveStart, snapTime } from "../lib/snap";
import { projectAssets } from "../lib/assets";
import { buildZoomSessions, clamp, sourceToTimeline, timelineDuration } from "../lib/zoom";
import { buildTimelineLayout, defaultTransition, TRANSITIONS } from "../lib/timeline";
import { fmtClock, fmtTimecode } from "../lib/format";
import { moveMarker } from "../lib/edit";
import type { Caption, Project, TitleLayer } from "../lib/types";

const GUTTER = 92;
const RULER_H = 36;
const CAP_H = 28;
const TITLE_H = 28;
const VIDEO_H = 62;
const MOTION_H = 26;
const ROW_GAP = 8;
const TOP = RULER_H + 4;
const CAP_Y = TOP;
const TITLE_Y = CAP_Y + CAP_H + ROW_GAP;
const VIDEO_Y = TITLE_Y + TITLE_H + ROW_GAP;
const MOTION_Y = VIDEO_Y + VIDEO_H + ROW_GAP;
const TRACKS_H = MOTION_Y + MOTION_H + 10;
const MIN_CAP = 0.2;

const NICE_STEPS = [0.25, 0.5, 1, 2, 5, 10, 15, 30, 60, 120];

export function Timeline() {
  const project = useEditor((s) => s.project)!;
  const playing = useEditor((s) => s.playing);
  const selectedCaptionId = useEditor((s) => s.selectedCaptionId);
  const selectedTitleId = useEditor((s) => s.selectedTitleId);
  const selectedSegmentId = useEditor((s) => s.selectedSegmentId);
  const selectedZoomId = useEditor((s) => s.selectedZoomId);
  const selectedMarkerId = useEditor((s) => s.selectedMarkerId);
  const past = useEditor((s) => s.past.length);
  const future = useEditor((s) => s.future.length);
  const thumbsByAsset = useMedia((s) => s.thumbsByAsset);
  const postersByAsset = useMedia((s) => s.postersByAsset);
  const peaksByAsset = useMedia((s) => s.peaksByAsset);
  const assets = projectAssets(project);

  const [zoom, setZoom] = useState(1);
  const [showWaveform, setShowWaveform] = useState(() => {
    try {
      return localStorage.getItem("starveil.timelineWaveform") !== "0";
    } catch {
      return true;
    }
  });
  const [snapEnabled, setSnapEnabled] = useState(() => {
    try {
      return localStorage.getItem("starveil.timelineSnap") !== "0";
    } catch {
      return true;
    }
  });
  const toggleWaveform = () =>
    setShowWaveform((v) => {
      const next = !v;
      try {
        localStorage.setItem("starveil.timelineWaveform", next ? "1" : "0");
      } catch {
        /* ignore */
      }
      return next;
    });
  const toggleSnap = () =>
    setSnapEnabled((v) => {
      const next = !v;
      try {
        localStorage.setItem("starveil.timelineSnap", next ? "1" : "0");
      } catch {
        /* ignore */
      }
      return next;
    });
  const [viewW, setViewW] = useState(760);
  const [hint, setHint] = useState<string | null>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const innerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setViewW(Math.max(320, el.clientWidth)));
    ro.observe(el);
    setViewW(Math.max(320, el.clientWidth));
    return () => ro.disconnect();
  }, []);

  const total = Math.max(0.1, timelineDuration(project));
  const usable = Math.max(100, viewW - GUTTER - 12);
  const basePps = usable / total;
  const pps = basePps * zoom;
  const innerW = Math.max(usable, total * pps) + 12;

  const sessions = useMemo(() => buildZoomSessions(project.clicks, project.zoom), [project.clicks, project.zoom]);

  const step = NICE_STEPS.find((s) => s * pps >= 64) ?? 120;
  const ticks: { t: number; major: boolean }[] = [];
  for (let x = 0; x <= total + 0.001; x += step / 2) {
    const rounded = Math.round(x * 100) / 100;
    ticks.push({ t: rounded, major: Math.abs(rounded / step - Math.round(rounded / step)) < 0.001 });
  }

  const seekFromEvent = (clientX: number, el: HTMLElement) => {
    const rect = el.getBoundingClientRect();
    const x = clientX - rect.left;
    const nt = clamp(x / pps, 0, total);
    useEditor.getState().setT(nt, false);
  };

  const onRulerPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest(".tl-marker")) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    useEditor.getState().setPlaying(false);
    seekFromEvent(e.clientX, e.currentTarget);
  };
  const onRulerPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.buttons !== 1) return;
    if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
    seekFromEvent(e.clientX, e.currentTarget);
  };

  /** 画面片段左右手柄：实时修剪，并吸附到播放头；字幕与标记随修剪一起平移。 */
  const startTrim = (e: React.PointerEvent, segId: string, edge: "left" | "right") => {
    e.stopPropagation();
    e.preventDefault();
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    useEditor.getState().setPlaying(false);
    useEditor.getState().selectSegment(segId);
    const inner = innerRef.current;
    if (!inner) return;
    let moved = false;
    const snapTol = 8 / pps;
    const gesture = `trim-${segId}-${edge}`;
    const baseProj = useEditor.getState().project;
    const snapTargets = baseProj ? snapCandidates(baseProj, useEditor.getState().t, { kind: "segment", id: segId }) : [];
    const onMove = (ev: PointerEvent) => {
      const rect = inner.getBoundingClientRect();
      // 不把时间夹死在 [0, total]：手柄拖出片段边界时可以把修剪掉的画面接回来
      let tlT = (ev.clientX - rect.left) / pps;
      tlT = clamp(tlT, -10, total + 10);
      if (snapEnabled) tlT = snapTime(tlT, snapTargets, snapTol);
      moved = true;
      useEditor.getState().trimSegment(segId, edge, tlT, gesture);
      setHint(`${edge === "left" ? "片段起点" : "片段终点"} ${fmtTimecode(tlT)}`);
    };
    const onUp = () => {
      target.removeEventListener("pointermove", onMove);
      target.removeEventListener("pointerup", onUp);
      target.removeEventListener("pointercancel", onUp);
      if (moved) useEditor.getState().endGesture();
      setHint(null);
    };
    target.addEventListener("pointermove", onMove);
    target.addEventListener("pointerup", onUp);
    target.addEventListener("pointercancel", onUp);
  };

  /** 字幕条：按住平移改出现时间；选中后拖两端手柄改起点 / 终点，靠近播放头自动吸附。 */
  const startCaptionDrag = (e: React.PointerEvent, cap: Caption, mode: "move" | "left" | "right") => {
    e.stopPropagation();
    e.preventDefault();
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    const st = useEditor.getState();
    st.setPlaying(false);
    st.selectCaption(cap.id, false, false);
    const baseStart = cap.start;
    const baseEnd = cap.end;
    const startX = e.clientX;
    const snapTol = 8 / pps;
    const gesture = `cap-${cap.id}`;
    const capProject = st.project ?? useEditor.getState().project;
    const snapTargets = capProject ? snapCandidates(capProject, st.t, { kind: "caption", id: cap.id }) : [];
    let moved = false;

    const onMove = (ev: PointerEvent) => {
      const dx = ev.clientX - startX;
      if (!moved && Math.abs(dx) < 4) return;
      moved = true;
      const cur = useEditor.getState();
      const proj = cur.project;
      if (!proj) return;
      const dur = timelineDuration(proj);
      const delta = dx / pps;
      let ns = baseStart;
      let ne = baseEnd;

      if (mode === "move") {
        const len = baseEnd - baseStart;
        const maxStart = Math.max(0, dur - len);
        let raw = clamp(baseStart + delta, 0, maxStart);
        if (snapEnabled) raw = clamp(snapMoveStart(raw, len, snapTargets, snapTol), 0, maxStart);
        ns = raw;
        ne = ns + len;
        setHint(`字幕 ${fmtTimecode(ns)} → ${fmtTimecode(ne)}`);
      } else if (mode === "left") {
        ns = clamp(baseStart + delta, 0, baseEnd - MIN_CAP);
        if (snapEnabled) ns = clamp(snapTime(ns, snapTargets, snapTol), 0, baseEnd - MIN_CAP);
        ne = baseEnd;
        setHint(`字幕起点 ${fmtTimecode(ns)}`);
      } else {
        const maxEnd = Math.max(baseStart + MIN_CAP, dur);
        ne = clamp(baseEnd + delta, baseStart + MIN_CAP, maxEnd);
        if (snapEnabled) ne = clamp(snapTime(ne, snapTargets, snapTol), baseStart + MIN_CAP, maxEnd);
        ns = baseStart;
        setHint(`字幕终点 ${fmtTimecode(ne)}`);
      }
      cur.mutate(
        (draft) => {
          draft.captions = draft.captions.map((c) => (c.id === cap.id ? { ...c, start: ns, end: ne } : c));
        },
        { gesture }
      );
    };
    const onUp = () => {
      target.removeEventListener("pointermove", onMove);
      target.removeEventListener("pointerup", onUp);
      target.removeEventListener("pointercancel", onUp);
      setHint(null);
      if (moved) {
        useEditor.getState().endGesture();
      } else {
        // 没有拖动就当作轻点：跳到字幕开头并在右侧打开编辑
        useEditor.getState().selectCaption(cap.id);
      }
    };
    target.addEventListener("pointermove", onMove);
    target.addEventListener("pointerup", onUp);
    target.addEventListener("pointercancel", onUp);
  };

  /** 标题条：与字幕条一致，按住平移，选中后拖两端手柄改起点 / 终点，靠近播放头自动吸附。 */
  const startTitleDrag = (e: React.PointerEvent, title: TitleLayer, mode: "move" | "left" | "right") => {
    e.stopPropagation();
    e.preventDefault();
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    const st = useEditor.getState();
    st.setPlaying(false);
    st.selectTitle(title.id, false);
    const baseStart = title.start;
    const baseEnd = title.end;
    const startX = e.clientX;
    const snapTol = 8 / pps;
    const gesture = `ttl-${title.id}`;
    const titleProject = st.project ?? useEditor.getState().project;
    const snapTargets = titleProject ? snapCandidates(titleProject, st.t, { kind: "title", id: title.id }) : [];
    let moved = false;

    const onMove = (ev: PointerEvent) => {
      const dx = ev.clientX - startX;
      if (!moved && Math.abs(dx) < 4) return;
      moved = true;
      const cur = useEditor.getState();
      const proj = cur.project;
      if (!proj) return;
      const dur = timelineDuration(proj);
      const delta = dx / pps;
      let ns = baseStart;
      let ne = baseEnd;

      if (mode === "move") {
        const len = baseEnd - baseStart;
        const maxStart = Math.max(0, dur - len);
        let raw = clamp(baseStart + delta, 0, maxStart);
        if (snapEnabled) raw = clamp(snapMoveStart(raw, len, snapTargets, snapTol), 0, maxStart);
        ns = raw;
        ne = ns + len;
        setHint(`标题 ${fmtTimecode(ns)} → ${fmtTimecode(ne)}`);
      } else if (mode === "left") {
        ns = clamp(baseStart + delta, 0, baseEnd - MIN_CAP);
        if (snapEnabled) ns = clamp(snapTime(ns, snapTargets, snapTol), 0, baseEnd - MIN_CAP);
        ne = baseEnd;
        setHint(`标题起点 ${fmtTimecode(ns)}`);
      } else {
        const maxEnd = Math.max(baseStart + MIN_CAP, dur);
        ne = clamp(baseEnd + delta, baseStart + MIN_CAP, maxEnd);
        if (snapEnabled) ne = clamp(snapTime(ne, snapTargets, snapTol), baseStart + MIN_CAP, maxEnd);
        ns = baseStart;
        setHint(`标题终点 ${fmtTimecode(ne)}`);
      }
      cur.mutate(
        (draft) => {
          const item = (draft.titles ?? []).find((x) => x.id === title.id);
          if (item) {
            item.start = ns;
            item.end = ne;
          }
        },
        { gesture }
      );
    };
    const onUp = () => {
      target.removeEventListener("pointermove", onMove);
      target.removeEventListener("pointerup", onUp);
      target.removeEventListener("pointercancel", onUp);
      setHint(null);
      if (moved) {
        useEditor.getState().endGesture();
      } else {
        useEditor.getState().selectTitle(title.id, true);
      }
    };
    target.addEventListener("pointermove", onMove);
    target.addEventListener("pointerup", onUp);
    target.addEventListener("pointercancel", onUp);
  };

  const startMarkerDrag = (e: React.PointerEvent, id: string) => {
    e.stopPropagation();
    e.preventDefault();
    useEditor.getState().selectMarker(id);
    useEditor.getState().setPlaying(false);
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    const inner = innerRef.current;
    if (!inner) return;
    const gesture = `marker-${id}`;
    let moved = false;
    const baseProj = useEditor.getState().project;
    const snapTargets = baseProj ? snapCandidates(baseProj, useEditor.getState().t, { kind: "marker", id }) : [];
    const onMove = (ev: PointerEvent) => {
      const rect = inner.getBoundingClientRect();
      let tlT = clamp((ev.clientX - rect.left) / pps, 0, total);
      if (snapEnabled) tlT = clamp(snapTime(tlT, snapTargets, 8 / pps), 0, total);
      moved = true;
      useEditor.getState().mutate(
        (draft) => {
          const next = moveMarker(draft, id, tlT);
          draft.markers = next.markers;
        },
        { gesture }
      );
      setHint(`标记 ${fmtTimecode(tlT)}`);
    };
    const onUp = () => {
      target.removeEventListener("pointermove", onMove);
      target.removeEventListener("pointerup", onUp);
      target.removeEventListener("pointercancel", onUp);
      if (moved) useEditor.getState().endGesture();
      setHint(null);
    };
    target.addEventListener("pointermove", onMove);
    target.addEventListener("pointerup", onUp);
    target.addEventListener("pointercancel", onUp);
  };

  // 变速 / 转场重叠由统一布局计算，时间线、点击定位和缩略图共用同一套区间
  const layout = buildTimelineLayout(project.segments);
  const segOffsets = layout.spans.map((s) => s.start);

  const addTransition = (segId: string, current: string) => {
    useEditor.getState().setPlaying(false);
    const st = useEditor.getState();
    if (current === "none") {
      st.mutate((d) => {
        const seg = d.segments.find((x) => x.id === segId);
        if (seg) seg.transition = defaultTransition("dissolve");
      });
    }
    st.selectSegment(segId);
  };

  return (
    <div className="timeline">
      <div className="tl-toolbar">
        <div className="tl-tools-left">
          <button type="button" className="tl-btn" onClick={() => useEditor.getState().splitAtPlayhead()} title="在播放头切开（S）">
            <Scissors size={15} />
            <span>分割</span>
          </button>
          <button type="button" className="tl-btn" onClick={() => useEditor.getState().deleteSelection()} title="删除所选（D）">
            <Trash2 size={15} />
            <span>删除</span>
          </button>
          <button type="button" className="tl-btn" onClick={() => useEditor.getState().duplicateSelection()} title="复制所选字幕、标题或片段（Ctrl+D）">
            <Copy size={14} />
            <span>复制</span>
          </button>
          <span className="tl-divider" />
          <button type="button" className="icon-btn" onClick={() => useEditor.getState().undo()} disabled={!past} title="撤销（Ctrl+Z）">
            <Undo2 size={15} />
          </button>
          <button type="button" className="icon-btn" onClick={() => useEditor.getState().redo()} disabled={!future} title="重做（Ctrl+Y）">
            <Redo2 size={15} />
          </button>
          <span className="tl-divider" />
          <button type="button" className="tl-btn" onClick={() => useEditor.getState().addCaption()} title="在播放头添加字幕">
            <CaptionsIcon size={15} />
            <span>字幕</span>
          </button>
          <button type="button" className="tl-btn" onClick={() => useEditor.getState().addTitle("hero")} title="在播放头添加文字标题">
            <Type size={15} />
            <span>标题</span>
          </button>
          <button type="button" className="tl-btn" onClick={() => useEditor.getState().addMarker()} title="在播放头添加标记（M）">
            <Flag size={15} />
            <span>标记</span>
          </button>
        </div>
        <div className="tl-tools-right">
          <button
            type="button"
            className={`tl-btn tl-switch-btn ${showWaveform ? "is-on" : ""}`}
            aria-pressed={showWaveform}
            onClick={toggleWaveform}
            title={showWaveform ? "隐藏原声波形" : "显示原声波形"}
          >
            <Activity size={14} />
            <span>波形</span>
          </button>
          <button
            type="button"
            className={`tl-btn tl-switch-btn ${snapEnabled ? "is-on" : ""}`}
            aria-pressed={snapEnabled}
            onClick={toggleSnap}
            title={snapEnabled ? "关闭拖动吸附" : "开启拖动吸附"}
          >
            <Magnet size={14} />
            <span>吸附</span>
          </button>
          <span className="tl-divider" />
          <button type="button" className="icon-btn" onClick={() => setZoom((z) => Math.max(1, +(z / 1.35).toFixed(2)))} title="缩小时间线">
            <Minus size={14} />
          </button>
          <input
            type="range"
            className="slider slider-tl"
            min={1}
            max={6}
            step={0.05}
            value={zoom}
            onChange={(e) => setZoom(Number(e.target.value))}
            style={{ ["--fill" as string]: `${((zoom - 1) / 5) * 100}%` }}
          />
          <button type="button" className="icon-btn" onClick={() => setZoom((z) => Math.min(6, +(z * 1.35).toFixed(2)))} title="放大时间线">
            <Plus size={14} />
          </button>
          <button type="button" className="icon-btn" onClick={() => setZoom(1)} title="全览（关掉放大）">
            <Maximize2 size={14} />
          </button>
        </div>
      </div>

      <div className="tl-body" ref={wrapRef}>
        <div className="tl-gutter" style={{ height: TRACKS_H }}>
          <div className="tl-gutter-spacer" style={{ height: RULER_H }} />
          <div className="tl-label" style={{ top: CAP_Y, height: CAP_H }}>
            <CaptionsIcon size={13} />
            <span>字幕</span>
            {project.captions.length > 0 && <em className="mono">{project.captions.length}</em>}
          </div>
          <div className="tl-label" style={{ top: TITLE_Y, height: TITLE_H }}>
            <Type size={13} />
            <span>标题</span>
            {(project.titles ?? []).length > 0 && <em className="mono">{project.titles!.length}</em>}
          </div>
          <div className="tl-label" style={{ top: VIDEO_Y, height: VIDEO_H }}>
            <Film size={13} />
            <span>画面</span>
          </div>
          <div className="tl-label" style={{ top: MOTION_Y, height: MOTION_H }}>
            <Sparkles size={13} />
            <span>运镜</span>
            {sessions.length > 0 && <em className="mono">{sessions.length}</em>}
          </div>
        </div>

        <div className="tl-scroll" ref={scrollRef}>
          <div className="tl-inner" ref={innerRef} style={{ width: innerW, height: TRACKS_H }}>
            {/* 标尺 */}
            <div
              className="tl-ruler"
              style={{ height: RULER_H, width: innerW }}
              onPointerDown={onRulerPointerDown}
              onPointerMove={onRulerPointerMove}
            >
              {ticks.map((tk) => (
                <div key={tk.t} className={`tl-tick ${tk.major ? "is-major" : ""}`} style={{ left: tk.t * pps }}>
                  {tk.major && <span className="tl-tick-label mono">{fmtClock(tk.t)}</span>}
                </div>
              ))}
            </div>

            {/* 轨道底板 */}
            <div
              className="tl-lanes"
              style={{ top: TOP, height: TRACKS_H - TOP }}
              onPointerDown={(e) => {
                if (e.target === e.currentTarget) {
                  useEditor.getState().setPlaying(false);
                  seekFromEvent(e.clientX, e.currentTarget);
                }
              }}
            >
              <div className="tl-lane lane-cap" style={{ top: 0, height: CAP_H }} />
              <div className="tl-lane lane-title" style={{ top: TITLE_Y - TOP, height: TITLE_H }} />
              <div className="tl-lane lane-video" style={{ top: VIDEO_Y - TOP, height: VIDEO_H }} />
              <div className="tl-lane lane-motion" style={{ top: MOTION_Y - TOP, height: MOTION_H }} />
            </div>

            {/* 字幕轨 */}
            {project.captions.map((c) => {
              const selected = selectedCaptionId === c.id;
              return (
                <div
                  key={c.id}
                  role="button"
                  tabIndex={0}
                  className={`tl-caption ${selected ? "is-selected" : ""}`}
                  style={{ top: CAP_Y, height: CAP_H, left: c.start * pps, width: Math.max(20, (c.end - c.start) * pps) }}
                  onPointerDown={(e) => startCaptionDrag(e, c, "move")}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      useEditor.getState().selectCaption(c.id);
                    }
                  }}
                  title={`${fmtTimecode(c.start)} → ${fmtTimecode(c.end)} · 拖动移动，拖两端改起止 · ${c.text}`}
                >
                  <span className="tl-caption-text">{c.text || "（空字幕）"}</span>
                  {selected && (
                    <>
                      <span
                        className="tl-cap-handle tl-cap-handle-left"
                        onPointerDown={(e) => startCaptionDrag(e, c, "left")}
                        title="拖动修改字幕起点"
                      />
                      <span
                        className="tl-cap-handle tl-cap-handle-right"
                        onPointerDown={(e) => startCaptionDrag(e, c, "right")}
                        title="拖动修改字幕终点"
                      />
                    </>
                  )}
                </div>
              );
            })}
            {project.captions.length === 0 && (
              <button
                type="button"
                className="tl-empty-hint"
                style={{ top: CAP_Y, height: CAP_H }}
                onClick={() => useEditor.getState().addCaption()}
              >
                <Plus size={13} /> 在播放头添加第一条字幕
              </button>
            )}

            {/* 标题轨 */}
            {(project.titles ?? []).map((title) => {
              const selected = selectedTitleId === title.id;
              return (
                <div
                  key={title.id}
                  role="button"
                  tabIndex={0}
                  className={`tl-caption tl-title-bar ${selected ? "is-selected" : ""}`}
                  style={{ top: TITLE_Y, height: TITLE_H, left: title.start * pps, width: Math.max(20, (title.end - title.start) * pps) }}
                  onPointerDown={(e) => startTitleDrag(e, title, "move")}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      useEditor.getState().selectTitle(title.id, true);
                    }
                  }}
                  title={`${fmtTimecode(title.start)} → ${fmtTimecode(title.end)} · 拖动移动，拖两端改起止 · ${title.text || "（空标题）"}`}
                >
                  <span className="tl-caption-text">
                    <b className="tl-title-tag">T</b>
                    {title.text.split(/\r?\n/)[0] || "（空标题）"}
                  </span>
                  {selected && (
                    <>
                      <span
                        className="tl-cap-handle tl-cap-handle-left"
                        onPointerDown={(e) => startTitleDrag(e, title, "left")}
                        title="拖动修改标题起点"
                      />
                      <span
                        className="tl-cap-handle tl-cap-handle-right"
                        onPointerDown={(e) => startTitleDrag(e, title, "right")}
                        title="拖动修改标题终点"
                      />
                    </>
                  )}
                </div>
              );
            })}
            {(project.titles ?? []).length === 0 && (
              <button
                type="button"
                className="tl-empty-hint"
                style={{ top: TITLE_Y, height: TITLE_H }}
                onClick={() => useEditor.getState().addTitle("hero")}
              >
                <Plus size={13} /> 在播放头添加第一条标题
              </button>
            )}

            {/* 画面轨（按变速后的成片时长排布；转场处两段重叠显示） */}
            {project.segments.map((seg, i) => {
              const span = layout.spans[i];
              if (!span) return null;
              const left = span.start * pps;
              const w = Math.max(18, span.duration * pps);
              const selected = selectedSegmentId === seg.id;
              const segAssetIndex = Math.max(0, Math.floor(seg.assetIndex ?? 0));
              const segAsset = assets[segAssetIndex] ?? project.asset;
              const strip = thumbsByAsset[segAssetIndex] ?? [];
              const poster = postersByAsset[segAssetIndex];
              const peaks = peaksByAsset[segAssetIndex] ?? [];
              const thumbs = strip.length ? strip : poster ? [poster] : [];
              const count = Math.max(1, Math.min(thumbs.length || 1, Math.round(w / 76)));
              const blockThumbs: string[] = [];
              if (thumbs.length) {
                const srcLen = Math.max(0.001, span.sourceEnd - span.sourceStart);
                for (let k = 0; k < count; k++) {
                  const srcT = span.sourceStart + ((k + 0.5) / count) * srcLen;
                  const idx = Math.min(thumbs.length - 1, Math.max(0, Math.floor((srcT / Math.max(0.001, segAsset.duration)) * thumbs.length)));
                  blockThumbs.push(thumbs[idx]);
                }
              }
              const speedLabel = Math.abs(span.speed - 1) > 0.01 ? `${span.speed.toFixed(2).replace(/0+$/, "").replace(/\.$/, "")}×` : "";
              const cropped = seg.crop && (seg.crop.x !== 0 || seg.crop.y !== 0 || seg.crop.w !== 1 || seg.crop.h !== 1);
              const hasAnim = seg.enter?.type !== "none" || seg.exit?.type !== "none";
              return (
                <div
                  key={seg.id}
                  className={`tl-clip ${selected ? "is-selected" : ""}`}
                  style={{ top: VIDEO_Y, height: VIDEO_H, left, width: w, zIndex: selected ? 4 : 1 + i * 0.01 }}
                  onPointerDown={(e) => {
                    if ((e.target as HTMLElement).closest(".tl-handle, .tl-transition")) return;
                    e.stopPropagation();
                    useEditor.getState().setPlaying(false);
                    useEditor.getState().selectSegment(seg.id);
                    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
                    const frac = clamp((e.clientX - rect.left) / rect.width, 0, 1);
                    useEditor.getState().setT(span.start + frac * span.duration, false);
                  }}
                  title={`第 ${i + 1} 段 · 成片 ${span.duration.toFixed(1)} 秒${speedLabel ? ` · 速度 ${speedLabel}` : ""}`}
                >
                  <div className="tl-clip-thumbs">
                    {blockThumbs.length ? (
                      blockThumbs.map((url, k) => <img key={k} src={url} alt="" draggable={false} />)
                    ) : (
                      <div className="tl-clip-placeholder">
                        <Sparkles size={18} />
                      </div>
                    )}
                  </div>
                  {showWaveform && peaks.length > 0 && (
                    <ClipWaveform
                      peaks={peaks}
                      sourceStart={span.sourceStart}
                      sourceEnd={span.sourceEnd}
                      assetDuration={segAsset.duration}
                    />
                  )}
                  <span className="tl-clip-label">
                    第 {i + 1} 段
                    <em>{span.duration.toFixed(1)}s</em>
                  </span>
                  <span className="tl-clip-badges">
                    {assets.length > 1 && <b className="tl-badge tl-asset-badge">素材 {segAssetIndex + 1}</b>}
                    {speedLabel && <b className="tl-badge is-speed">{speedLabel}</b>}
                    {cropped && <b className="tl-badge">裁剪</b>}
                    {hasAnim && <b className="tl-badge">动画</b>}
                  </span>
                  {selected && (
                    <>
                      <span
                        className="tl-handle tl-handle-left"
                        onPointerDown={(e) => startTrim(e, seg.id, "left")}
                        title="拖动修剪片头"
                      />
                      <span
                        className="tl-handle tl-handle-right"
                        onPointerDown={(e) => startTrim(e, seg.id, "right")}
                        title="拖动修剪片尾"
                      />
                    </>
                  )}
                </div>
              );
            })}

            {/* 转场接缝：点一下选中后一段并在右侧调整转场 */}
            {layout.spans.map((span, i) => {
              if (i === 0) return null;
              const seg = project.segments[i];
              const active = span.transitionDuration > 0;
              const info = TRANSITIONS.find((t) => t.id === span.transitionType);
              const left = active
                ? (span.transitionStart + span.transitionDuration / 2) * pps
                : span.start * pps;
              const adjacentSelected = selectedSegmentId === seg.id || selectedSegmentId === project.segments[i - 1]?.id;
              return (
                <button
                  key={`tr-${seg.id}`}
                  type="button"
                  className={`tl-transition ${active ? "is-active" : "is-empty"} ${adjacentSelected ? "is-near" : ""}`}
                  style={{ left, top: VIDEO_Y + 5 }}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={(e) => {
                    e.stopPropagation();
                    addTransition(seg.id, active ? span.transitionType : "none");
                  }}
                  title={active ? `转场：${info?.label ?? span.transitionType} ${span.transitionDuration.toFixed(1)}s（点击调整）` : "点击添加转场（叠化）"}
                >
                  {active ? (
                    <span className="tl-transition-glyph">
                      {span.transitionType === "dissolve" ? "叠" : span.transitionType === "black" ? "黑" : span.transitionType === "white" ? "白" : span.transitionType === "push-left" ? "左" : "右"}
                    </span>
                  ) : (
                    <Plus size={10} />
                  )}
                </button>
              );
            })}

            {/* 运镜轨（每项自己订阅播放头，只重绘高亮状态，不带动整条时间线重渲染） */}
            {sessions.map((s) => (
              <MotionBar key={s.id} project={project} session={s} pps={pps} />
            ))}

            {/* 标记 */}
            {project.markers.map((m) => (
              <div
                key={m.id}
                className={`tl-marker ${selectedMarkerId === m.id ? "is-selected" : ""}`}
                style={{ left: m.t * pps }}
                onPointerDown={(e) => startMarkerDrag(e, m.id)}
                title={m.label ? `${m.label} · ${fmtTimecode(m.t)}` : fmtTimecode(m.t)}
              >
                <Bookmark size={13} fill="currentColor" />
                {m.label && <span className="tl-marker-label">{m.label}</span>}
              </div>
            ))}

            {/* 播放头 */}
            <TimelinePlayhead pps={pps} scrollRef={scrollRef} innerW={innerW} />
          </div>
        </div>
        {hint && <div className="tl-drag-hint mono">{hint}</div>}
      </div>

      {/* 总览条 */}
      <div className="tl-overview" onClick={(e) => {
        const rect = e.currentTarget.getBoundingClientRect();
        const x = clamp((e.clientX - rect.left - GUTTER) / (rect.width - GUTTER), 0, 1);
        useEditor.getState().setT(x * total, false);
      }}>
        <span className="tl-overview-label">全览</span>
        <div className="tl-overview-track">
          {project.segments.map((seg, i) => {
            const sp = layout.spans[i];
            return (
              <span
                key={seg.id}
                className="tl-overview-seg"
                style={{
                  left: `${((sp?.start ?? 0) / total) * 100}%`,
                  width: `${(((sp?.duration ?? 0.1) / total) * 100)}%`,
                }}
              />
            );
          })}
          <OverviewHead total={total} />
        </div>
      </div>
    </div>
  );
}

/** 播放头与自动滚动：单独订阅 t，播放时只重绘这一根线和移动滚动条，时间线其余 DOM 不跟着 60fps 重渲染。 */
function TimelinePlayhead({ pps, scrollRef, innerW }: { pps: number; scrollRef: RefObject<HTMLDivElement>; innerW: number }) {
  const t = useEditor((s) => s.t);
  const playing = useEditor((s) => s.playing);
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const maxScroll = el.scrollWidth - el.clientWidth;
    if (maxScroll <= 2) return;
    const x = t * pps;
    const margin = 56;
    if (x < el.scrollLeft + margin || x > el.scrollLeft + el.clientWidth - margin) {
      const target = clamp(x - el.clientWidth * 0.38, 0, maxScroll);
      el.scrollTo({ left: target, behavior: playing ? "auto" : "smooth" });
    }
  }, [t, pps, innerW, playing, scrollRef]);
  return (
    <div className="tl-playhead" style={{ left: t * pps, height: TRACKS_H }}>
      <span className="tl-playhead-cap" />
    </div>
  );
}

function OverviewHead({ total }: { total: number }) {
  const t = useEditor((s) => s.t);
  return <span className="tl-overview-head" style={{ left: `${(t / Math.max(0.01, total)) * 100}%` }} />;
}

function MotionBar({ project, session, pps }: { project: Project; session: ReturnType<typeof buildZoomSessions>[number]; pps: number }) {
  const selectedZoomId = useEditor((s) => s.selectedZoomId);
  const geom = useMemo(() => {
    const assets = projectAssets(project);
    const sai = session.assetIndex ?? 0;
    const sDur = assets[sai]?.duration ?? project.asset.duration;
    const startTl = sourceToTimeline(project, clamp(session.start, 0, sDur), sai);
    if (startTl === null) return null;
    const total = Math.max(0.1, timelineDuration(project));
    const endTlRaw = sourceToTimeline(project, clamp(session.end, 0, sDur), sai);
    const endTl = endTlRaw === null ? Math.min(total, startTl + (session.end - session.start)) : endTlRaw;
    return { startTl, endTl, left: startTl * pps, w: Math.max(26, (endTl - startTl) * pps) };
  }, [project, session, pps]);
  // 只订阅“当前是否落入这个运镜段”的布尔值，播放时所有运镜条不必跟着播放头每帧重渲染。
  const active = useEditor((s) => !!geom && s.t >= geom.startTl && s.t <= geom.endTl);
  if (!geom) return null;
  return (
    <button
      type="button"
      className={`tl-motion ${selectedZoomId === session.id ? "is-selected" : ""} ${active ? "is-live" : ""}`}
      style={{ top: MOTION_Y, height: MOTION_H, left: geom.left, width: geom.w }}
      onClick={(e) => {
        e.stopPropagation();
        useEditor.getState().selectZoom(session.id);
        useEditor.getState().setT(geom.startTl + 0.05, false);
        useEditor.getState().setPlaying(false);
      }}
      title={`自动运镜 ${project.zoom.scale.toFixed(1)}× · ${session.clicks.length} 次点击`}
    >
      <MousePointer2 size={11} />
      <span className="mono">{project.zoom.scale.toFixed(1)}×</span>
      {session.clicks.length > 1 && <em>{session.clicks.length} 击</em>}
    </button>
  );
}
