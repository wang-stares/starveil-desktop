import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AppWindow,
  ArrowLeft,
  Check,
  Circle,
  Flag,
  Gauge,
  HardDrive,
  Mic,
  Monitor,
  MousePointer2,
  Move,
  PanelTop,
  Pause,
  Play,
  ShieldCheck,
  Sparkles,
  Square,
  Volume2,
} from "lucide-react";
import { api, IS_TAURI } from "../lib/tauri";
import type { Project, SourceList } from "../lib/types";
import { useApp } from "../store/app";
import { fmtClock } from "../lib/format";
import {
  ISLAND_POSITION_OPTIONS,
  loadRecordingPrefs,
  saveRecordingPrefs,
  type IslandPosition,
  type RecordingPrefs,
} from "../lib/recordingIsland";
import { FpsPicker, Segmented, Toggle } from "./ui";
import { RecordingIsland } from "./RecordingIsland";

type Phase = "setup" | "countdown" | "recording";

const QUALITY_CRF: Record<string, number> = { standard: 22, fine: 18, lossless: 14 };

export function RecordView() {
  const goHome = useApp((s) => s.goHome);
  const upsertAndOpen = useApp((s) => s.upsertAndOpen);
  const toast = useApp((s) => s.toast);
  const ffmpeg = useApp((s) => s.ffmpeg);

  const [sources, setSources] = useState<SourceList | null>(null);
  const [kind, setKind] = useState<"monitor" | "window">("monitor");
  const [monitorIndex, setMonitorIndex] = useState(1);
  const [hwnd, setHwnd] = useState<number | null>(null);
  const [fps, setFps] = useState(30);
  const [quality, setQuality] = useState<"standard" | "fine" | "lossless">("fine");
  const [mic, setMic] = useState(true);
  const [systemAudio, setSystemAudio] = useState(true);
  const [countdown, setCountdown] = useState<0 | 3 | 5>(3);

  const [phase, setPhase] = useState<Phase>("setup");
  const [countdownNum, setCountdownNum] = useState(3);
  const [paused, setPaused] = useState(false);
  const [elapsed, setElapsed] = useState(0);
  const [clicksCount, setClicksCount] = useState(0);
  const [markerCount, setMarkerCount] = useState(0);
  const [stopping, setStopping] = useState(false);
  const [starting, setStarting] = useState(false);
  const startedAt = useRef(0);
  const finishHandledRef = useRef(false);

  // 录制呈现方式：开始后是否收起主窗口、悬浮岛放在屏幕哪里（本机记忆）
  const [prefs, setPrefs] = useState<RecordingPrefs>(() => loadRecordingPrefs());
  const updatePrefs = (patch: Partial<RecordingPrefs>) => {
    setPrefs((prev) => {
      const next = { ...prev, ...patch };
      saveRecordingPrefs(next);
      return next;
    });
  };
  const [demoExpanded, setDemoExpanded] = useState(false);

  const finishRecording = useCallback((project: Project) => {
    if (finishHandledRef.current) return;
    finishHandledRef.current = true;
    upsertAndOpen(project);
    useApp.getState().toast("录制完成，已生成工程", "ok");
  }, [upsertAndOpen]);

  useEffect(() => {
    let alive = true;
    void (async () => {
      try {
        const s = await api.listSources();
        if (!alive) return;
        setSources(s);
        const primary = s.monitors.find((m) => m.primary) ?? s.monitors[0];
        if (primary) setMonitorIndex(primary.index);
        if (s.windows[0]) setHwnd(s.windows[0].hwnd);
      } catch (err) {
        toast(`读取录制源失败：${String(err)}`, "warn");
      }
    })();
    return () => {
      alive = false;
    };
  }, [toast]);

  useEffect(() => {
    let un: (() => void) | undefined;
    void api.onRecordingEvent((ev) => {
      if (ev.kind === "click") setClicksCount(ev.count ?? 0);
      if (ev.kind === "marker") setMarkerCount((n) => n + 1);
      if (ev.kind === "paused" && ev.paused !== undefined) setPaused(ev.paused);
      if (ev.kind === "error") {
        toast(ev.message ?? "录制中断", "warn");
        setPhase("setup");
        setStopping(false);
      }
    }).then((fn) => {
      un = fn;
    });
    return () => un?.();
  }, [toast]);

  // 由悬浮岛或主窗口结束时，后端广播工程 / 取消事件，主窗口统一接收
  useEffect(() => {
    let alive = true;
    let unFinished: (() => void) | undefined;
    let unCancelled: (() => void) | undefined;
    void api.onRecordingFinished((project) => {
      if (alive) finishRecording(project);
    }).then((fn) => {
      if (alive) unFinished = fn;
      else fn();
    });
    void api.onRecordingCancelled(() => {
      if (!alive) return;
      finishHandledRef.current = false;
      setPhase("setup");
      setPaused(false);
      setElapsed(0);
      setStopping(false);
      setDemoExpanded(false);
    }).then((fn) => {
      if (alive) unCancelled = fn;
      else fn();
    });
    return () => {
      alive = false;
      unFinished?.();
      unCancelled?.();
    };
  }, [finishRecording]);

  // 倒计时
  useEffect(() => {
    if (phase !== "countdown") return;
    if (countdownNum <= 0) {
      void beginRecording();
      return;
    }
    const t = window.setTimeout(() => setCountdownNum((n) => n - 1), 920);
    return () => window.clearTimeout(t);
  }, [phase, countdownNum]);

  // 录制计时
  useEffect(() => {
    if (phase !== "recording" || paused) return;
    const t = window.setInterval(() => setElapsed((e) => e + 0.1), 100);
    return () => window.clearInterval(t);
  }, [phase, paused]);

  // 浏览器演示模式：模拟点击事件
  useEffect(() => {
    if (phase !== "recording" || IS_TAURI || paused) return;
    const t = window.setInterval(() => {
      const sec = Math.floor((performance.now() - startedAt.current) / 1000);
      if (sec > 1 && sec % 3 === 0) setClicksCount((c) => c + 1);
    }, 1000);
    return () => window.clearInterval(t);
  }, [phase, paused]);

  // 录制中 M 添加标记
  useEffect(() => {
    if (phase !== "recording") return;
    const onKey = async (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === "m" && !e.metaKey && !e.ctrlKey) {
        e.preventDefault();
        await addMarker();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const selectedMonitor = useMemo(
    () => sources?.monitors.find((m) => m.index === monitorIndex) ?? sources?.monitors[0],
    [sources, monitorIndex]
  );
  const selectedWindow = useMemo(() => sources?.windows.find((w) => w.hwnd === hwnd), [sources, hwnd]);

  const startNow = () => {
    if (phase === "countdown") return;
    if (kind === "window" && !selectedWindow) {
      toast("先选择一个要录制的窗口", "warn");
      return;
    }
    if (ffmpeg && !ffmpeg.ok && IS_TAURI) {
      toast("未找到 FFmpeg，请重新安装星幕或设置 STARVEIL_FFMPEG", "warn");
      return;
    }
    if (countdown > 0) {
      setCountdownNum(countdown);
      setPhase("countdown");
    } else {
      void beginRecording();
    }
  };

  const beginRecording = async () => {
    if (starting) return;
    setStarting(true);
    try {
      const stamp = new Date();
      const dateLabel = `${String(stamp.getMonth() + 1).padStart(2, "0")}-${String(stamp.getDate()).padStart(2, "0")} ${String(
        stamp.getHours()
      ).padStart(2, "0")}:${String(stamp.getMinutes()).padStart(2, "0")}`;
      const target = kind === "monitor" ? selectedMonitor?.name ?? "屏幕" : selectedWindow?.title ?? "窗口";
      const resLabel =
        kind === "monitor"
          ? `${selectedMonitor?.width ?? "?"}×${selectedMonitor?.height ?? "?"}`
          : `${selectedWindow?.width ?? "?"}×${selectedWindow?.height ?? "?"}`;
      const req = {
        kind,
        monitorIndex: kind === "monitor" ? selectedMonitor?.index ?? 1 : selectedMonitor?.index ?? 1,
        hwnd: kind === "window" ? selectedWindow?.hwnd : undefined,
        fps,
        crf: QUALITY_CRF[quality],
        mic,
        systemAudio,
        clicks: true,
        title: `录制 · ${target} · ${dateLabel}`.slice(0, 60),
        targetLabel: target,
        resLabel,
      };
      await api.startRecording(req);
      finishHandledRef.current = false;
      setElapsed(0);
      setClicksCount(0);
      setMarkerCount(0);
      setPaused(false);
      setDemoExpanded(false);
      startedAt.current = performance.now();
      setPhase("recording");
      if (prefs.autoCollapse && IS_TAURI) {
        const mon = selectedMonitor;
        try {
          await api.beginRecordingPresentation({
            monitorX: mon?.x ?? 0,
            monitorY: mon?.y ?? 0,
            monitorWidth: mon?.width ?? 1920,
            monitorHeight: mon?.height ?? 1080,
            position: prefs.islandPosition,
          });
        } catch (err) {
          toast(`悬浮岛不可用，已保留当前录制面板：${String(err)}`, "warn");
        }
      }
    } catch (err) {
      toast(`无法开始录制：${String(err)}`, "warn");
      setPhase("setup");
    } finally {
      setStarting(false);
    }
  };

  const togglePause = async () => {
    const next = !paused;
    setPaused(next);
    try {
      await api.pauseRecording(next);
    } catch (err) {
      toast(`切换暂停失败：${String(err)}`, "warn");
    }
  };

  const addMarker = async () => {
    try {
      await api.addRecordingMarker();
      if (!IS_TAURI) setMarkerCount((n) => n + 1);
      toast("已添加标记", "ok");
    } catch (err) {
      toast(`添加标记失败：${String(err)}`, "warn");
    }
  };

  const stop = async () => {
    if (stopping) return;
    setStopping(true);
    try {
      const project = await api.stopRecording();
      finishRecording(project);
    } catch (err) {
      toast(`结束录制失败：${String(err)}`, "warn");
      setStopping(false);
    }
  };

  const cancelRecording = async () => {
    try {
      await api.cancelRecording();
    } catch {
      /* noop */
    }
    finishHandledRef.current = false;
    setPhase("setup");
    setPaused(false);
    setElapsed(0);
    setStopping(false);
    setDemoExpanded(false);
  };

  const cancelCountdown = () => {
    setPhase("setup");
    setCountdownNum(countdown);
  };

  if (phase === "recording") {
    const targetLabel = kind === "monitor" ? selectedMonitor?.name ?? "屏幕" : selectedWindow?.title ?? "窗口";
    const resLabel =
      kind === "monitor"
        ? `${selectedMonitor?.width ?? "?"}×${selectedMonitor?.height ?? "?"}`
        : `${selectedWindow?.width ?? "?"}×${selectedWindow?.height ?? "?"}`;
    const title = `录制 · ${targetLabel}`;
    // 浏览器演示模式没有第二个原生窗口：用页面内悬浮岛模拟真实录制时的收起效果
    if (!IS_TAURI && prefs.autoCollapse) {
      return (
        <div className={`island-demo-layer pos-${prefs.islandPosition}`}>
          <div className={`island-demo-frame ${demoExpanded ? "is-expanded" : ""}`}>
            <RecordingIsland
              snap={{
                elapsed,
                paused,
                clicks: clicksCount,
                markers: markerCount,
                title,
                targetLabel,
                resLabel,
                fps,
                mic,
                systemAudio,
              }}
              expanded={demoExpanded}
              onExpandedChange={setDemoExpanded}
              onTogglePause={() => void togglePause()}
              onMarker={() => void addMarker()}
              onStop={() => void stop()}
              onCancel={() => void cancelRecording()}
              stopping={stopping}
              busy={stopping}
            />
          </div>
          <div className="island-demo-note">浏览器演示模式 · 真实客户端此时主窗口已收起，屏幕上只保留这条录制悬浮岛</div>
        </div>
      );
    }
    return (
      <div className="record-view record-live-view">
        <div className="record-live-card">
          <div className="live-glow" />
          <div className="live-status">
            <span className={`live-dot ${paused ? "is-paused" : ""}`} />
            <span>{paused ? "已暂停" : "正在录制"}</span>
            <span className="live-sep" />
            <span className="live-target">{targetLabel}</span>
            <span className="live-sep" />
            <span className="live-target">{resLabel} · {fps} fps</span>
          </div>
          <div className="live-timer mono">{fmtClock(elapsed)}</div>
          <div className="live-meta">
            <span className="live-chip">
              <MousePointer2 size={13} /> 已记录 {clicksCount} 次点击运镜
            </span>
            <span className="live-chip">
              <Flag size={13} /> {markerCount} 个标记
            </span>
            <span className="live-chip">
              <Mic size={13} /> {mic ? "麦克风开" : "麦克风关"}
            </span>
            <span className="live-chip">
              <Volume2 size={13} /> {systemAudio ? "系统声音开" : "系统声音关"}
            </span>
          </div>
          <div className="live-actions">
            <button type="button" className="btn btn-ghost btn-lg" onClick={() => void addMarker()} title="快捷键 M">
              <Flag size={16} /> 标记
            </button>
            <button type="button" className="btn btn-ghost btn-lg" onClick={() => void togglePause()}>
              {paused ? <Play size={16} /> : <Pause size={16} />}
              {paused ? "继续" : "暂停"}
            </button>
            <button type="button" className="btn btn-danger btn-lg" onClick={() => void stop()} disabled={stopping}>
              {stopping ? <span className="spinner" /> : <Square size={15} fill="currentColor" />}
              {stopping ? "正在整理成片…" : "结束录制"}
            </button>
          </div>
          <div className="live-hint">
            <Sparkles size={13} />
            录制期间每次点击都会自动生成推近与回落，按 <kbd className="kbd">M</kbd> 可留下标记；开启「录制时收起星幕」后，主窗口会变成顶部小悬浮岛。
          </div>
          <button type="button" className="live-cancel" onClick={() => void cancelRecording()}>
            放弃本次录制
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="record-view">
      <div className="page-head">
        <button type="button" className="icon-btn" onClick={goHome} aria-label="返回">
          <ArrowLeft size={17} />
        </button>
        <div>
          <h1>新建录制</h1>
          <p>选好要记录的画面，星幕会在录屏时同步记录点击与光标位置。</p>
        </div>
        <div className={`ffmpeg-pill ${ffmpeg?.ok ? "is-ok" : "is-warn"}`}>
          <span className="status-dot" />
          {ffmpeg?.ok ? "FFmpeg 就绪" : "FFmpeg 未找到"}
        </div>
      </div>

      <div className="record-grid">
        <section className="glass-card source-card">
          <div className="card-head">
            <div>
              <h3>录制来源</h3>
              <p>选择整块屏幕或某个应用窗口</p>
            </div>
            <Segmented
              value={kind}
              onChange={(v) => setKind(v)}
              options={[
                { value: "monitor", label: <span className="seg-with-icon"><Monitor size={14} /> 屏幕</span> },
                { value: "window", label: <span className="seg-with-icon"><AppWindow size={14} /> 窗口</span> },
              ]}
            />
          </div>

          {kind === "monitor" ? (
            <div className="source-monitors">
              {(sources?.monitors ?? []).map((m) => {
                const active = m.index === monitorIndex;
                return (
                  <button
                    key={m.index}
                    type="button"
                    className={`monitor-card ${active ? "is-active" : ""}`}
                    onClick={() => setMonitorIndex(m.index)}
                  >
                    <div className="monitor-screen" style={{ aspectRatio: `${m.width} / ${m.height}` }}>
                      <div className="monitor-screen-inner">
                        <div className="monitor-wallpaper">
                          <Sparkles size={18} />
                        </div>
                      </div>
                    </div>
                    <div className="monitor-info">
                      <div className="monitor-name">
                        {m.name}
                        {m.primary && <span className="pill pill-accent">主显示器</span>}
                      </div>
                      <div className="monitor-meta mono">
                        {m.width} × {m.height} · {m.device}
                      </div>
                    </div>
                    <span className="source-check">{active && <Check size={13} strokeWidth={3} />}</span>
                  </button>
                );
              })}
              {!sources && <div className="source-loading">正在读取显示器…</div>}
            </div>
          ) : (
            <div className="source-windows">
              {(sources?.windows ?? []).map((w) => {
                const active = w.hwnd === hwnd;
                return (
                  <button
                    key={w.hwnd}
                    type="button"
                    className={`window-row ${active ? "is-active" : ""}`}
                    onClick={() => setHwnd(w.hwnd)}
                  >
                    <div className="window-icon">
                      <AppWindow size={18} />
                    </div>
                    <div className="window-text">
                      <div className="window-title">{w.title || "未命名窗口"}</div>
                      <div className="window-meta mono">
                        {w.process} · {w.width} × {w.height}
                      </div>
                    </div>
                    <span className="source-check">{active && <Check size={13} strokeWidth={3} />}</span>
                  </button>
                );
              })}
              {sources && sources.windows.length === 0 && (
                <div className="source-loading">当前没有可录制的可见窗口，请先把目标窗口打开。</div>
              )}
              {!sources && <div className="source-loading">正在读取窗口列表…</div>}
            </div>
          )}

          <div className="source-tip">
            <MousePointer2 size={14} />
            <span>
              {kind === "monitor"
                ? "整屏录制会把屏幕内容（包括那条小小的录制悬浮岛）一起录进去；开始后星幕主窗口会自动收起，不再挡住要录的画面。"
                : "窗口录制只采集该窗口的内容，被其他窗口遮挡的部分不会出现在成片里。"}
            </span>
          </div>

          <div className="record-present">
            <div className="record-present-head">
              <div className="option-label">
                <PanelTop size={15} />
                <div>
                  <span>录制时收起星幕</span>
                  <small>开始后主窗口自动隐藏，只在屏幕上留一条小巧的录制悬浮岛，不再占屏幕</small>
                </div>
              </div>
              <Toggle
                checked={prefs.autoCollapse}
                onChange={(v) => updatePrefs({ autoCollapse: v })}
                label="录制时收起星幕"
              />
            </div>
            {prefs.autoCollapse && (
              <div className="record-present-pos">
                <div className="option-label">
                  <Move size={15} />
                  <div>
                    <span>悬浮岛位置</span>
                    <small>放在录制屏幕的哪里；录制中也可以按住悬浮岛左侧直接拖动</small>
                  </div>
                </div>
                <Segmented
                  full
                  size="sm"
                  value={prefs.islandPosition}
                  onChange={(v) => updatePrefs({ islandPosition: v as IslandPosition })}
                  options={ISLAND_POSITION_OPTIONS}
                />
              </div>
            )}
          </div>
        </section>

        <aside className="glass-card options-card">
          <div className="card-head">
            <div>
              <h3>录制设置</h3>
              <p>所有处理都在本机完成</p>
            </div>
          </div>

          <div className="option-row option-row-stack">
            <div className="option-label">
              <Gauge size={15} />
              <div>
                <span>帧率</span>
                <small>越高越顺滑，文件也会更大</small>
              </div>
            </div>
            <FpsPicker value={fps} onChange={setFps} />
          </div>

          <div className="option-row">
            <div className="option-label">
              <Sparkles size={15} />
              <div>
                <span>画质</span>
                <small>影响文字清晰度与最终文件大小</small>
              </div>
            </div>
            <Segmented
              size="sm"
              value={quality}
              onChange={(v) => setQuality(v)}
              options={[
                { value: "standard", label: "标准" },
                { value: "fine", label: "精致" },
                { value: "lossless", label: "原画" },
              ]}
            />
          </div>

          <div className="option-row">
            <div className="option-label">
              <Mic size={15} />
              <div>
                <span>麦克风讲解</span>
                <small>收录你的口播声音，与画面同步</small>
              </div>
            </div>
            <Toggle checked={mic} onChange={setMic} label="麦克风" />
          </div>

          <div className="option-row">
            <div className="option-label">
              <Volume2 size={15} />
              <div>
                <span>系统声音</span>
                <small>收录电脑正在播放的音乐与提示音</small>
              </div>
            </div>
            <Toggle checked={systemAudio} onChange={setSystemAudio} label="系统声音" />
          </div>

          <div className="option-row">
            <div className="option-label">
              <MousePointer2 size={15} />
              <div>
                <span>点击自动运镜</span>
                <small>记录点击位置，剪辑时自动生成镜头</small>
              </div>
            </div>
            <span className="pill pill-accent">
              <Sparkles size={11} /> 始终开启
            </span>
          </div>

          <div className="option-row">
            <div className="option-label">
              <Circle size={15} />
              <div>
                <span>开始前倒计时</span>
                <small>给自己一点时间摆好窗口</small>
              </div>
            </div>
          </div>
          <div className="countdown-seg">
            <Segmented
              full
              size="sm"
              value={String(countdown)}
              onChange={(v) => setCountdown(Number(v) as 0 | 3 | 5)}
              options={[
                { value: "0", label: "关闭" },
                { value: "3", label: "3 秒" },
                { value: "5", label: "5 秒" },
              ]}
            />
          </div>

          <div className="options-foot">
            <button type="button" className="btn btn-primary btn-xl" onClick={startNow} disabled={starting || !sources}>
              <span className="rec-dot" />
              开始录制
            </button>
            <div className="options-meta mono">
              {kind === "monitor"
                ? `${selectedMonitor?.width ?? "--"}×${selectedMonitor?.height ?? "--"} · ${fps} fps`
                : `${selectedWindow?.width ?? "--"}×${selectedWindow?.height ?? "--"} · ${fps} fps`}
              <span>·</span>
              本地录制
            </div>
          </div>
        </aside>
      </div>

      <div className="record-tips">
        <div className="record-tip">
          <MousePointer2 size={15} />
          <div>
            <strong>点击成轨</strong>
            <span>录制时自动记录点击时刻与坐标，剪辑台里立刻得到推近镜头。</span>
          </div>
        </div>
        <div className="record-tip">
          <ShieldCheck size={15} />
          <div>
            <strong>本地优先</strong>
            <span>画面、声音与工程都只保存在这台电脑，不经过云端。</span>
          </div>
        </div>
        <div className="record-tip">
          <HardDrive size={15} />
          <div>
            <strong>无损再剪</strong>
            <span>先录高清原片，剪辑与运镜只在导出时重新合成，不反复压缩。</span>
          </div>
        </div>
      </div>

      {phase === "countdown" && (
        <div className="countdown-overlay">
          <div className="countdown-ring">
            <svg viewBox="0 0 120 120">
              <circle cx="60" cy="60" r="54" className="ring-track" />
              <circle
                cx="60"
                cy="60"
                r="54"
                className="ring-progress"
                style={{ strokeDashoffset: 339.29 * (1 - countdownNum / Math.max(1, countdown)) }}
              />
            </svg>
            <div className="countdown-num">{countdownNum > 0 ? countdownNum : "GO"}</div>
          </div>
          <div className="countdown-label">星幕即将开始录制</div>
          <div className="countdown-sub">
            {kind === "monitor" ? selectedMonitor?.name : selectedWindow?.title} · {fps} fps
          </div>
          <button type="button" className="btn btn-ghost" onClick={cancelCountdown}>
            取消
          </button>
        </div>
      )}
    </div>
  );
}