import { useEffect, useState } from "react";
import {
  ChevronDown,
  Flag,
  GripVertical,
  Mic,
  MicOff,
  MousePointer2,
  Pause,
  Play,
  Square,
  Volume2,
  VolumeX,
} from "lucide-react";
import type { RecordingSnapshot } from "../lib/types";
import { fmtClock } from "../lib/format";

interface RecordingIslandProps {
  snap: RecordingSnapshot;
  expanded: boolean;
  onExpandedChange: (expanded: boolean) => void;
  onTogglePause: () => void;
  onMarker: () => void;
  onStop: () => void;
  onCancel: () => void;
  stopping?: boolean;
  busy?: boolean;
  error?: string | null;
}

/** 录制悬浮岛：小巧的深色胶囊，可拖动，展开后能看录制详情与放弃录制。 */
export function RecordingIsland({
  snap,
  expanded,
  onExpandedChange,
  onTogglePause,
  onMarker,
  onStop,
  onCancel,
  stopping = false,
  busy = false,
  error,
}: RecordingIslandProps) {
  const [confirmCancel, setConfirmCancel] = useState(false);

  useEffect(() => {
    if (!expanded) setConfirmCancel(false);
  }, [expanded]);

  useEffect(() => {
    if (!confirmCancel) return;
    const t = window.setTimeout(() => setConfirmCancel(false), 3200);
    return () => window.clearTimeout(t);
  }, [confirmCancel]);

  const targetText = error || snap.targetLabel || "正在录制";

  return (
    <div className={`island-card ${expanded ? "is-expanded" : ""}`}>
      <div className="island-row" data-tauri-drag-region>
        <div className="island-main" data-tauri-drag-region title={`${snap.title || "星幕录制"} · 按住可拖动悬浮岛`}>
          <span className={`island-rec-dot ${snap.paused ? "is-paused" : ""}`} />
          <span className="island-timer mono">{fmtClock(snap.elapsed)}</span>
          <span className={`island-state ${snap.paused ? "is-paused" : ""}`}>{snap.paused ? "已暂停" : "录制中"}</span>
          <span className={`island-target ${error ? "is-error" : ""}`}>{targetText}</span>
        </div>
        <div className="island-actions">
          <button
            type="button"
            className="island-icon-btn"
            onClick={onMarker}
            disabled={stopping || busy}
            title="添加标记（快捷键 M）"
            aria-label="添加标记"
          >
            <Flag size={14} />
          </button>
          <button
            type="button"
            className="island-icon-btn"
            onClick={onTogglePause}
            disabled={stopping || busy}
            title={snap.paused ? "继续录制" : "暂停录制"}
            aria-label={snap.paused ? "继续录制" : "暂停录制"}
          >
            {snap.paused ? <Play size={13} fill="currentColor" /> : <Pause size={14} fill="currentColor" />}
          </button>
          <button
            type="button"
            className="island-icon-btn island-stop-btn"
            onClick={onStop}
            disabled={stopping}
            title="结束录制并进入剪辑"
            aria-label="结束录制"
          >
            {stopping ? <span className="island-spinner" /> : <Square size={11} fill="currentColor" />}
          </button>
          <button
            type="button"
            className={`island-icon-btn island-chevron ${expanded ? "is-open" : ""}`}
            onClick={() => onExpandedChange(!expanded)}
            title={expanded ? "收起悬浮岛" : "展开录制详情"}
            aria-label={expanded ? "收起悬浮岛" : "展开录制详情"}
          >
            <ChevronDown size={15} />
          </button>
        </div>
      </div>

      {expanded && (
        <div className="island-details">
          <div className="island-meta">
            <span className="island-chip mono">
              {snap.resLabel || "--"} · {snap.fps} fps
            </span>
            <span className="island-chip">
              <MousePointer2 size={11} /> 点击 {snap.clicks}
            </span>
            <span className="island-chip">
              <Flag size={11} /> 标记 {snap.markers}
            </span>
            <span className="island-chip">
              {snap.mic ? <Mic size={11} /> : <MicOff size={11} />} {snap.mic ? "麦克风开" : "麦克风关"}
            </span>
            <span className="island-chip">
              {snap.systemAudio ? <Volume2 size={11} /> : <VolumeX size={11} />} {snap.systemAudio ? "系统声音开" : "系统声音关"}
            </span>
          </div>
          {!error && (
            <div className="island-tip">
              {snap.paused
                ? "已暂停：画面与计时停在这一刻，点继续接着录"
                : "每次点击自动生成运镜，按 M 给这一刻打个标记"}
            </div>
          )}
          {error && <div className="island-error">{error}</div>}
          <div className="island-detail-foot">
            <span className="island-drag-hint">
              <GripVertical size={12} /> 按住左侧拖动
            </span>
            {stopping ? (
              <span className="island-stopping">正在整理成片…</span>
            ) : (
              <button
                type="button"
                className={`island-cancel-btn ${confirmCancel ? "is-confirm" : ""}`}
                onClick={() => {
                  if (confirmCancel) onCancel();
                  else setConfirmCancel(true);
                }}
                disabled={busy}
              >
                {confirmCancel ? "再点一次确认放弃" : "放弃本次录制"}
              </button>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
