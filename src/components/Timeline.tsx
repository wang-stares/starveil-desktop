import { useEffect, useMemo, useRef, useState } from "react";
import {
  Bookmark,
  Captions as CaptionsIcon,
  Film,
  Flag,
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
import { buildZoomSessions, clamp, sourceToTimeline, timelineDuration } from "../lib/zoom";
import { fmtClock, fmtTimecode } from "../lib/format";
import { moveMarker, trimSegmentAt } from "../lib/edit";

const GUTTER = 92;
const RULER_H = 36;
const CAP_H = 28;
const VIDEO_H = 62;
const MOTION_H = 26;
const ROW_GAP = 8;
const TOP = RULER_H + 4;
const CAP_Y = TOP;
const VIDEO_Y = CAP_Y + CAP_H + ROW_GAP;
const MOTION_Y = VIDEO_Y + VIDEO_H + ROW_GAP;
const TRACKS_H = MOTION_Y + MOTION_H + 10;

const NICE_STEPS = [0.25, 0.5, 1, 2, 5, 10, 15, 30, 60, 120];

export function Timeline() {
  const project = useEditor((s) => s.project)!;
  const t = useEditor((s) => s.t);
  const selectedCaptionId = useEditor((s) => s.selectedCaptionId);
  const selectedSegmentId = useEditor((s) => s.selectedSegmentId);
  const selectedZoomId = useEditor((s) => s.selectedZoomId);
  const selectedMarkerId = useEditor((s) => s.selectedMarkerId);
  const past = useEditor((s) => s.past.length);
  const future = useEditor((s) => s.future.length);
  const thumbs = useMedia((s) => s.thumbs);

  const [zoom, setZoom] = useState(1);
  const [viewW, setViewW] = useState(760);
  const wrapRef = useRef<HTMLDivElement>(null);
  const innerRef = useRef<HTMLDivElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);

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

  const startTrim = (e: React.PointerEvent, segId: string, edge: "left" | "right") => {
    e.stopPropagation();
    e.preventDefault();
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    useEditor.getState().selectSegment(segId);
    const inner = innerRef.current;
    if (!inner) return;
    const onMove = (ev: PointerEvent) => {
      const rect = inner.getBoundingClientRect();
      const tlT = clamp((ev.clientX - rect.left) / pps, 0, total);
      useEditor.getState().mutate(
        (draft) => {
          const next = trimSegmentAt(draft, segId, edge, tlT);
          draft.segments = next.segments;
        },
        { coalesce: `trim-${segId}-${edge}` }
      );
    };
    const onUp = () => {
      target.removeEventListener("pointermove", onMove);
      target.removeEventListener("pointerup", onUp);
    };
    target.addEventListener("pointermove", onMove);
    target.addEventListener("pointerup", onUp);
  };

  const startMarkerDrag = (e: React.PointerEvent, id: string) => {
    e.stopPropagation();
    e.preventDefault();
    useEditor.getState().selectMarker(id);
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    const inner = innerRef.current;
    if (!inner) return;
    const onMove = (ev: PointerEvent) => {
      const rect = inner.getBoundingClientRect();
      const tlT = clamp((ev.clientX - rect.left) / pps, 0, total);
      useEditor.getState().mutate(
        (draft) => {
          const next = moveMarker(draft, id, tlT);
          draft.markers = next.markers;
        },
        { coalesce: `marker-${id}` }
      );
    };
    const onUp = () => {
      target.removeEventListener("pointermove", onMove);
      target.removeEventListener("pointerup", onUp);
    };
    target.addEventListener("pointermove", onMove);
    target.addEventListener("pointerup", onUp);
  };

  // 每个画面段在成片时间上的起点
  const segOffsets: number[] = [];
  let acc = 0;
  for (const s of project.segments) {
    segOffsets.push(acc);
    acc += s.end - s.start;
  }

  const playheadX = t * pps;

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
          <span className="tl-divider" />
          <button type="button" className="icon-btn" onClick={() => useEditor.getState().undo()} disabled={!past} title="撤销（Ctrl+Z）">
            <Undo2 size={15} />
          </button>
          <button type="button" className="icon-btn" onClick={() => useEditor.getState().redo()} disabled={!future} title="重做（Ctrl+Y）">
            <Redo2 size={15} />
          </button>
          <span className="tl-divider" />
          <button type="button" className="tl-btn" onClick={() => useEditor.getState().addCaption()} title="在播放头添加字幕">
            <Type size={15} />
            <span>字幕</span>
          </button>
          <button type="button" className="tl-btn" onClick={() => useEditor.getState().addMarker()} title="在播放头添加标记（M）">
            <Flag size={15} />
            <span>标记</span>
          </button>
        </div>
        <div className="tl-tools-right">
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
          <button type="button" className="icon-btn" onClick={() => setZoom(1)} title="全览（F）">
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

        <div className="tl-scroll">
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
              <div className="tl-ruler-hint">拖动这里定位播放头</div>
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
              <div className="tl-lane lane-video" style={{ top: VIDEO_Y - TOP, height: VIDEO_H }} />
              <div className="tl-lane lane-motion" style={{ top: MOTION_Y - TOP, height: MOTION_H }} />
            </div>

            {/* 字幕轨 */}
            {project.captions.map((c) => (
              <button
                type="button"
                key={c.id}
                className={`tl-caption ${selectedCaptionId === c.id ? "is-selected" : ""}`}
                style={{ top: CAP_Y, height: CAP_H, left: c.start * pps, width: Math.max(20, (c.end - c.start) * pps) }}
                onClick={(e) => {
                  e.stopPropagation();
                  useEditor.getState().selectCaption(c.id);
                }}
                title={`${fmtTimecode(c.start)} → ${fmtTimecode(c.end)} · ${c.text}`}
              >
                <span>{c.text}</span>
              </button>
            ))}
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

            {/* 画面轨 */}
            {project.segments.map((seg, i) => {
              const left = segOffsets[i] * pps;
              const w = Math.max(18, (seg.end - seg.start) * pps);
              const selected = selectedSegmentId === seg.id;
              const count = Math.max(1, Math.min(thumbs.length || 1, Math.round(w / 76)));
              const blockThumbs: string[] = [];
              if (thumbs.length) {
                for (let k = 0; k < count; k++) {
                  const srcT = seg.start + ((k + 0.5) / count) * (seg.end - seg.start);
                  const idx = Math.min(thumbs.length - 1, Math.max(0, Math.floor((srcT / project.asset.duration) * thumbs.length)));
                  blockThumbs.push(thumbs[idx]);
                }
              }
              return (
                <div
                  key={seg.id}
                  className={`tl-clip ${selected ? "is-selected" : ""}`}
                  style={{ top: VIDEO_Y, height: VIDEO_H, left, width: w }}
                  onPointerDown={(e) => {
                    e.stopPropagation();
                    useEditor.getState().setPlaying(false);
                    useEditor.getState().selectSegment(seg.id);
                    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
                    const frac = clamp((e.clientX - rect.left) / rect.width, 0, 1);
                    useEditor.getState().setT(segOffsets[i] + frac * (seg.end - seg.start), false);
                  }}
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
                  <span className="tl-clip-label">
                    第 {i + 1} 段
                    <em>{(seg.end - seg.start).toFixed(1)}s</em>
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

            {/* 运镜轨 */}
            {sessions.map((s) => {
              const startTl = sourceToTimeline(project, clamp(s.start, 0, project.asset.duration));
              if (startTl === null) return null;
              const endTlRaw = sourceToTimeline(project, clamp(s.end, 0, project.asset.duration));
              const endTl = endTlRaw === null ? Math.min(total, startTl + (s.end - s.start)) : endTlRaw;
              const left = startTl * pps;
              const w = Math.max(26, (endTl - startTl) * pps);
              const active = t >= startTl && t <= endTl;
              return (
                <button
                  type="button"
                  key={s.id}
                  className={`tl-motion ${selectedZoomId === s.id ? "is-selected" : ""} ${active ? "is-live" : ""}`}
                  style={{ top: MOTION_Y, height: MOTION_H, left, width: w }}
                  onClick={(e) => {
                    e.stopPropagation();
                    useEditor.getState().selectZoom(s.id);
                    useEditor.getState().setT(startTl + 0.05, false);
                    useEditor.getState().setPlaying(false);
                  }}
                  title={`自动运镜 ${project.zoom.scale.toFixed(1)}× · ${s.clicks.length} 次点击`}
                >
                  <MousePointer2 size={11} />
                  <span className="mono">{project.zoom.scale.toFixed(1)}×</span>
                  {s.clicks.length > 1 && <em>{s.clicks.length} 击</em>}
                </button>
              );
            })}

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
            <div className="tl-playhead" style={{ left: playheadX, height: TRACKS_H }}>
              <span className="tl-playhead-cap" />
            </div>
          </div>
        </div>
      </div>

      {/* 总览条 */}
      <div className="tl-overview" onClick={(e) => {
        const rect = e.currentTarget.getBoundingClientRect();
        const x = clamp((e.clientX - rect.left - GUTTER) / (rect.width - GUTTER), 0, 1);
        useEditor.getState().setT(x * total, false);
      }}>
        <span className="tl-overview-label">全览</span>
        <div className="tl-overview-track">
          {project.segments.map((seg, i) => (
            <span
              key={seg.id}
              className="tl-overview-seg"
              style={{
                left: `${(segOffsets[i] / total) * 100}%`,
                width: `${((seg.end - seg.start) / total) * 100}%`,
              }}
            />
          ))}
          <span className="tl-overview-head" style={{ left: `${(t / total) * 100}%` }} />
        </div>
      </div>
    </div>
  );
}