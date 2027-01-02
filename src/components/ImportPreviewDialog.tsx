import { useEffect, useMemo, useState } from "react";
import { AlertTriangle, Check, Film, Volume2, VolumeX } from "lucide-react";
import { Modal, ModalHeader } from "./ui";
import { api } from "../lib/tauri";
import { fmtClock } from "../lib/format";
import {
  defaultImportSelection,
  importableCandidates,
  selectedImportPaths,
  toggleImportPath,
} from "../lib/importPreview";
import type { ImportVideoCandidate } from "../lib/types";

export function ImportPreviewDialog({
  open,
  loading,
  candidates,
  onClose,
  onConfirm,
}: {
  open: boolean;
  loading: boolean;
  candidates: ImportVideoCandidate[];
  onClose: () => void;
  onConfirm: (paths: string[]) => void;
}) {
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [activeIdx, setActiveIdx] = useState(0);
  const [playError, setPlayError] = useState(false);

  const sig = candidates.map((c) => `${c.path}|${c.error ?? ""}`).join("\n");

  useEffect(() => {
    if (!open) return;
    setSelected(defaultImportSelection(candidates));
    const firstOk = candidates.findIndex((c) => !c.error);
    setActiveIdx(firstOk >= 0 ? firstOk : 0);
    setPlayError(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, sig]);

  useEffect(() => {
    setPlayError(false);
  }, [activeIdx, sig]);

  const valid = useMemo(() => importableCandidates(candidates), [candidates]);
  const active = candidates[activeIdx] ?? candidates[0] ?? null;
  const selectedCount = valid.filter((c) => selected.has(c.path)).length;
  const allSelected = valid.length > 0 && selectedCount === valid.length;

  const activeThumb = active ? api.importThumbSrc(active) : null;

  return (
    <Modal open={open} onClose={loading ? () => {} : onClose} width={900} className="import-preview-modal" dismissable={!loading}>
      <ModalHeader
        title="选择要导入的视频"
        sub="先预览画面，再勾选要加入工程的视频；确认后会按列表顺序接在时间线末尾。"
        onClose={loading ? undefined : onClose}
      />
      <div className="import-preview-body">
        {loading ? (
          <div className="import-preview-loading">
            <span className="stage-spinner is-dark" />
            <div>
              <strong>正在读取视频信息与封面…</strong>
              <p>会为每个视频抽取一帧画面，选得多时需要稍等几秒。</p>
            </div>
          </div>
        ) : candidates.length === 0 ? (
          <div className="import-preview-loading">
            <Film size={22} />
            <div>
              <strong>没有可预览的视频</strong>
              <p>请关闭后重新选择视频文件。</p>
            </div>
          </div>
        ) : (
          <>
            <div className="import-preview-list" role="listbox" aria-label="待导入视频列表">
              <div className="import-list-head">
                <strong>已选 {selectedCount} / {valid.length} 个</strong>
                <button
                  type="button"
                  className="import-select-all"
                  disabled={valid.length === 0}
                  onClick={() => setSelected(allSelected ? new Set() : defaultImportSelection(candidates))}
                >
                  {allSelected ? "取消全选" : "全选"}
                </button>
              </div>
              <div className="import-list-scroll">
                {candidates.map((c, idx) => {
                  const thumb = api.importThumbSrc(c);
                  const checked = !c.error && selected.has(c.path);
                  return (
                    <div
                      key={`${c.path}-${idx}`}
                      role="option"
                      aria-selected={idx === activeIdx}
                      tabIndex={0}
                      className={`import-item ${idx === activeIdx ? "is-active" : ""} ${checked ? "is-checked" : ""} ${c.error ? "is-error" : ""}`}
                      onClick={() => setActiveIdx(idx)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          setActiveIdx(idx);
                        }
                      }}
                    >
                      <button
                        type="button"
                        role="checkbox"
                        aria-checked={checked}
                        aria-label={`${checked ? "取消选择" : "选择"} ${c.name}`}
                        className="import-check"
                        disabled={!!c.error}
                        onClick={(e) => {
                          e.stopPropagation();
                          if (c.error) return;
                          setSelected((prev) => toggleImportPath(prev, c.path));
                        }}
                      >
                        {checked && <Check size={12} strokeWidth={3} />}
                      </button>
                      <div className="import-item-thumb">
                        {thumb ? <img src={thumb} alt="" draggable={false} /> : <Film size={16} />}
                        {!c.error && <span className="mono">{fmtClock(c.duration)}</span>}
                      </div>
                      <div className="import-item-info">
                        <strong title={c.name}>{c.name}</strong>
                        {c.error ? (
                          <span className="import-item-err">{c.error}</span>
                        ) : (
                          <span className="mono">
                            {c.width}×{c.height} · {Number(c.fps.toFixed(2))} fps
                          </span>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>

            <div className="import-preview-stage">
              {active && !active.error ? (
                <>
                  <div className="import-stage-head">
                    <div>
                      <strong title={active.name}>{active.name}</strong>
                      <span className="mono">
                        {active.width}×{active.height} · {fmtClock(active.duration)} · {Number(active.fps.toFixed(2))} fps
                      </span>
                    </div>
                    <span className="mini-tag import-audio-tag">
                      {active.hasAudio ? <Volume2 size={12} /> : <VolumeX size={12} />}
                      {active.hasAudio ? "含原声" : "无原声"}
                    </span>
                  </div>
                  <div className="import-stage-player">
                    {playError ? (
                      <>
                        {activeThumb ? (
                          <img src={activeThumb} alt={`${active.name} 封面`} draggable={false} />
                        ) : (
                          <span className="import-stage-fallback">
                            <Film size={30} />
                            无法在窗口内预览
                          </span>
                        )}
                        <div className="import-stage-note">当前格式无法在窗口内播放，可先看封面与文件信息确认。</div>
                      </>
                    ) : (
                      <video
                        key={`${active.path}-${activeIdx}`}
                        src={api.importPreviewSrc(active)}
                        poster={activeThumb ?? undefined}
                        controls
                        playsInline
                        preload="metadata"
                        onError={() => setPlayError(true)}
                      />
                    )}
                  </div>
                  <p className="import-stage-hint">点左侧任意视频可切换预览；勾选决定是否导入，未勾选的不会加入时间线。</p>
                </>
              ) : (
                <div className="import-stage-error">
                  <AlertTriangle size={22} />
                  <strong>这个文件无法导入</strong>
                  <p>{active?.error || "无法读取该视频"}</p>
                  <span>请返回重新选择其他视频文件。</span>
                </div>
              )}
            </div>
          </>
        )}
      </div>
      <div className="modal-foot import-preview-foot">
        <span className="modal-hint">
          {loading
            ? "正在分析所选文件…"
            : candidates.length
              ? selectedCount > 0
                ? `将导入 ${selectedCount} 个视频，顺序与列表一致`
                : "还没有勾选视频，勾选后即可导入"
              : "未选择任何视频"}
        </span>
        <div className="import-foot-actions">
          <button type="button" className="btn btn-ghost" onClick={onClose} disabled={loading}>
            取消
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={loading || selectedCount === 0}
            onClick={() => onConfirm(selectedImportPaths(candidates, selected))}
          >
            导入所选（{selectedCount}）
          </button>
        </div>
      </div>
    </Modal>
  );
}
