import { useEffect, useMemo, useRef, useState } from "react";
import { AudioLines, CheckCircle2, Film, FolderOpen, Sparkles, X } from "lucide-react";
import { useEditor } from "../store/editor";
import { useApp } from "../store/app";
import { api } from "../lib/tauri";
import { estimateSize, fmtBytes, fmtClock, fmtTimecode, safeFileName } from "../lib/format";
import { timelineDuration } from "../lib/zoom";
import { assetHasAudio } from "../lib/assets";
import { ratioInfo } from "../lib/scene";
import type { ExportOptions } from "../lib/types";
import { FpsPicker, Modal, ModalHeader, Segmented } from "./ui";
import { clampFps, fpsFromAsset } from "../lib/fps";

type Stage = "setup" | "exporting" | "done" | "error";
const PREFS_KEY = "starveil.exportPrefs";

interface ExportPrefs {
  format?: "mp4" | "m4a";
  codec?: "h264" | "hevc";
  height?: number;
  fps?: number;
  quality?: number;
}

function loadPrefs(): ExportPrefs {
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    const obj = raw ? (JSON.parse(raw) as ExportPrefs) : {};
    return obj && typeof obj === "object" ? obj : {};
  } catch {
    return {};
  }
}

function fmtWait(sec: number) {
  if (!Number.isFinite(sec) || sec < 1) return "马上就好";
  if (sec < 60) return `约 ${Math.ceil(sec)} 秒`;
  const m = Math.floor(sec / 60);
  const r = Math.ceil(sec % 60);
  return `约 ${m} 分 ${r} 秒`;
}

export function ExportDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const project = useEditor((s) => s.project)!;
  const audioReady = (assetHasAudio(project) && !project.audioMute) || !!project.music;
  const toast = useApp((s) => s.toast);
  const [format, setFormat] = useState<"mp4" | "m4a">("mp4");
  const [codec, setCodec] = useState<"h264" | "hevc">("h264");
  const [height, setHeight] = useState(1080);
  const [fps, setFps] = useState(() => fpsFromAsset(project.asset.fps));
  const [quality, setQuality] = useState(18);
  const [stage, setStage] = useState<Stage>("setup");
  const [progress, setProgress] = useState({ percent: 0, stage: "" });
  const [outPath, setOutPath] = useState("");
  const [error, setError] = useState("");
  const [cancelling, setCancelling] = useState(false);
  const [eta, setEta] = useState("");
  const startedAt = useRef(0);
  /** 打开弹窗时先从 localStorage 读取偏好，避免挂载时用默认值把上次偏好覆盖掉。 */
  const skipSave = useRef(false);

  useEffect(() => {
    if (open) {
      skipSave.current = true;
      setStage("setup");
      setProgress({ percent: 0, stage: "" });
      setError("");
      setOutPath("");
      setCancelling(false);
      setEta("");
      const prefs = loadPrefs();
      setFormat(prefs.format === "m4a" && audioReady ? "m4a" : "mp4");
      setCodec(prefs.codec === "hevc" ? "hevc" : "h264");
      setHeight(prefs.height === 720 || prefs.height === 1080 || prefs.height === 2160 ? prefs.height : 1080);
      setFps(typeof prefs.fps === "number" ? clampFps(prefs.fps, fpsFromAsset(project.asset.fps)) : fpsFromAsset(project.asset.fps));
      setQuality([14, 18, 22, 26].includes(prefs.quality ?? -1) ? (prefs.quality as number) : 18);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    if (skipSave.current) {
      skipSave.current = false;
      return;
    }
    try {
      localStorage.setItem(PREFS_KEY, JSON.stringify({ format, codec, height, fps, quality }));
    } catch {
      /* 偏好保存失败不影响导出 */
    }
  }, [open, format, codec, height, fps, quality]);

  const dur = timelineDuration(project);
  const info = ratioInfo(project.scene.ratio);
  const size = useMemo(
    () => estimateSize(project, { fps, height, quality, format, codec }),
    [project, fps, height, quality, format, codec]
  );

  const baseName = safeFileName(project.name);

  const start = async () => {
    try {
      if (format === "m4a" && !audioReady) {
        toast("工程没有可用音轨，请先关闭静音原声或添加配乐再导出 M4A", "warn");
        return;
      }
      const ext = format === "mp4" ? "mp4" : "m4a";
      const path = await api.pickSavePath(baseName, ext);
      if (!path) return;
      setOutPath(path);
      setStage("exporting");
      setCancelling(false);
      setEta("");
      setProgress({ percent: 0, stage: "准备导出" });
      startedAt.current = Date.now();
      const options: ExportOptions = {
        format,
        codec,
        fps: format === "mp4" ? fps : 0,
        height: format === "mp4" ? height : 0,
        quality,
        outPath: path,
      };
      const res = await api.exportProject(project, options, (p) => {
        const percent = Math.max(0, Math.min(100, p.percent));
        setProgress({ percent, stage: p.stage });
        const elapsed = (Date.now() - startedAt.current) / 1000;
        if (percent >= 2 && percent < 100 && elapsed > 1.2) {
          setEta(fmtWait((elapsed * (100 - percent)) / Math.max(percent, 1)));
        } else if (percent >= 100) {
          setEta("");
        }
      });
      if (res.ok) {
        setStage("done");
        setOutPath(res.path);
        useApp.getState().toast("导出完成", "ok");
      } else {
        setError("导出未完成");
        setStage("error");
      }
    } catch (err) {
      const msg = String(err);
      setCancelling(false);
      if (msg.includes("取消") || msg.toLowerCase().includes("cancel")) {
        setStage("setup");
        setProgress({ percent: 0, stage: "" });
        toast("已取消导出", "info");
      } else {
        setError(msg);
        setStage("error");
      }
    }
  };

  const cancelExport = async () => {
    setCancelling(true);
    try {
      await api.cancelExport();
    } catch {
      setCancelling(false);
    }
  };

  const previewH = format === "mp4" ? height : 0;
  const previewW = format === "mp4" ? Math.round((height * info.value) / 2) * 2 : 0;

  return (
    <Modal open={open} onClose={() => (stage === "exporting" ? undefined : onClose())} width={780} dismissable={stage !== "exporting"}>
      <ModalHeader
        title={stage === "done" ? "成片已就绪" : "导出成片"}
        sub={stage === "setup" ? "选择规格，星幕会在本机逐帧合成画面与字幕" : undefined}
        onClose={stage === "exporting" ? undefined : onClose}
      />

      {stage === "setup" && (
        <div className="export-body">
          <div className="export-left">
            <div className="export-preview-wrap">
              <div
                className="export-preview"
                style={{
                  background: `linear-gradient(${project.scene.bgAngle}deg, ${project.scene.bgFrom}, ${project.scene.bgTo})`,
                  aspectRatio: info.value >= 1 ? `${info.value}` : `${info.value}`,
                }}
              >
                <div
                  className="export-preview-inner"
                  style={{ borderRadius: `${project.scene.radius * 1.6}px`, boxShadow: `0 14px 34px rgba(0,0,0,${project.scene.shadow / 130})` }}
                >
                  <Sparkles size={26} />
                  <span>{project.scene.ratio}</span>
                </div>
              </div>
            </div>
            <div className="export-summary">
              <div className="export-summary-title">{project.name}</div>
              <div className="export-summary-grid">
                <div>
                  <span>时长</span>
                  <strong className="mono">{fmtTimecode(dur, fps || 30)}</strong>
                </div>
                <div>
                  <span>画面</span>
                  <strong className="mono">{project.segments.length} 段</strong>
                </div>
                <div>
                  <span>自动运镜</span>
                  <strong className="mono">{project.clicks.filter((c) => c.enabled).length} 处</strong>
                </div>
                <div>
                  <span>字幕</span>
                  <strong className="mono">{project.captions.length} 条</strong>
                </div>
              </div>
            </div>
          </div>

          <div className="export-right">
            <div className="export-format-row">
              <button
                type="button"
                className={`export-format-card ${format === "mp4" ? "is-active" : ""}`}
                onClick={() => setFormat("mp4")}
              >
                <Film size={18} />
                <div>
                  <strong>视频 · MP4</strong>
                  <span>{codec === "hevc" ? "HEVC (H.265) · AAC · 体积更小" : "H.264 · AAC · 可直接发布"}</span>
                </div>
              </button>
              <button
                type="button"
                className={`export-format-card ${format === "m4a" ? "is-active" : ""}`}
                disabled={!audioReady}
                onClick={() => {
                  if (!audioReady) return;
                  setFormat("m4a");
                }}
                title={!audioReady ? "工程没有可用音轨，无法导出 M4A" : undefined}
              >
                <AudioLines size={18} />
                <div>
                  <strong>仅音频 · M4A</strong>
                  <span>
                    {!audioReady
                      ? "没有可用音轨 · 不可导出"
                      : project.music
                        ? project.audioMute || !assetHasAudio(project)
                          ? "原声静音 · 仅导出配乐"
                          : "原声 + 配乐混音 · AAC 192 kbps"
                        : "AAC 192 kbps · 保留剪辑"}
                  </span>
                </div>
              </button>
            </div>

            {format === "mp4" && (
              <>
                <div className="export-field">
                  <div className="export-label">
                    <span>分辨率</span>
                    <em className="mono">{previewW} × {previewH}</em>
                  </div>
                  <Segmented
                    full
                    value={String(height)}
                    onChange={(v) => setHeight(Number(v))}
                    options={[
                      { value: "720", label: "720p" },
                      { value: "1080", label: "1080p" },
                      { value: "2160", label: "4K" },
                    ]}
                  />
                </div>
                <div className="export-field">
                  <FpsPicker value={fps} onChange={setFps} caption="帧率 · 15–240 帧无级调节" />
                </div>
                <div className="export-field">
                  <div className="export-label">
                    <span>视频编码</span>
                    <em>{codec === "hevc" ? "H.265 · 体积更小" : "H.264 · 兼容性最好"}</em>
                  </div>
                  <Segmented
                    full
                    value={codec}
                    onChange={(v) => setCodec(v as "h264" | "hevc")}
                    options={[
                      { value: "h264", label: "H.264" },
                      { value: "hevc", label: "HEVC / H.265" },
                    ]}
                  />
                </div>
                <div className="export-field">
                  <div className="export-label">
                    <span>画质</span>
                    <em>预计约 {fmtBytes(size)}</em>
                  </div>
                  <Segmented
                    full
                    value={String(quality)}
                    onChange={(v) => setQuality(Number(v))}
                    options={[
                      { value: "14", label: "原画" },
                      { value: "18", label: "精致" },
                      { value: "22", label: "标准" },
                      { value: "26", label: "轻量" },
                    ]}
                  />
                </div>
              </>
            )}

            {format === "m4a" && !audioReady && (
              <div className="export-audio-note">
                <AudioLines size={16} />
                <span>当前工程没有可用音轨：原声已静音或素材本身无声，也没有配乐。请先关闭静音原声或添加音乐再试。</span>
              </div>
            )}

            {format === "m4a" && audioReady && (
              <div className="export-audio-note">
                <AudioLines size={16} />
                <span>
                  {project.music
                    ? "仅导出混音后的成片音轨：原声（静音时不包含）与配乐自动循环、裁到成片时长并混合，导出 48 kHz AAC 192 kbps 的 M4A 文件。"
                    : "仅导出成片音轨：自动应用时间线上的剪切，导出 48 kHz AAC 192 kbps 的 M4A 文件。"}
                </span>
              </div>
            )}

            <div className="export-foot">
              <span className="export-hint">导出在本机逐帧合成，期间请保持星幕运行、别让电脑休眠。</span>
              <button type="button" className="btn btn-primary btn-lg" onClick={() => void start()}>
                开始导出
              </button>
            </div>
          </div>
        </div>
      )}

      {stage === "exporting" && (
        <div className="export-progress">
          <div className="progress-ring">
            <svg viewBox="0 0 120 120">
              <circle cx="60" cy="60" r="52" className="ring-track" />
              <circle cx="60" cy="60" r="52" className="ring-progress" style={{ strokeDashoffset: 326.7 * (1 - progress.percent / 100) }} />
            </svg>
            <div className="progress-num mono">{Math.round(progress.percent)}%</div>
          </div>
          <div className="progress-stage">{progress.stage || "准备导出"}</div>
          <div className="progress-name">
            {project.name} · {format === "mp4" ? `${previewW}×${previewH} · ${fps} fps · ${codec === "hevc" ? "H.265" : "H.264"}` : "M4A · AAC 192k"}
            {eta && progress.percent < 100 ? ` · ${eta}` : ""}
          </div>
          <div className="progress-bar">
            <span style={{ width: `${progress.percent}%` }} />
          </div>
          <button type="button" className="btn btn-ghost" disabled={cancelling} onClick={() => void cancelExport()}>
            {cancelling ? "正在取消…" : "取消导出"}
          </button>
        </div>
      )}

      {stage === "done" && (
        <div className="export-done">
          <div className="done-icon">
            <CheckCircle2 size={38} />
          </div>
          <div className="done-title">成片已经准备好</div>
          <div className="done-path mono">{outPath}</div>
          <div className="done-meta mono">
            {project.name} · {fmtClock(dur)} · {format === "mp4" ? `${previewW}×${previewH} · ${codec === "hevc" ? "H.265" : "H.264"}` : "M4A"}
          </div>
          <div className="done-actions">
            <button type="button" className="btn btn-ghost" onClick={() => void api.revealInFolder(outPath)}>
              <FolderOpen size={15} /> 在文件夹中显示
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => setStage("setup")}>
              再导一版
            </button>
            <button type="button" className="btn btn-primary" onClick={onClose}>
              <X size={14} /> 完成
            </button>
          </div>
        </div>
      )}

      {stage === "error" && (
        <div className="export-error">
          <div className="error-title">导出没有完成</div>
          <div className="error-msg">{error}</div>
          <div className="done-actions">
            <button type="button" className="btn btn-ghost" onClick={() => setStage("setup")}>
              返回设置
            </button>
            <button type="button" className="btn btn-primary" onClick={onClose}>
              关闭
            </button>
          </div>
        </div>
      )}
    </Modal>
  );
}