import { useCallback, useEffect, useRef, useState } from "react";
import { api, IS_TAURI } from "../lib/tauri";
import type { RecordingSnapshot } from "../lib/types";
import { ISLAND_SIZE } from "../lib/recordingIsland";
import { RecordingIsland } from "./RecordingIsland";

const DEMO_SNAPSHOT: RecordingSnapshot = {
  elapsed: 18,
  paused: false,
  clicks: 7,
  markers: 1,
  title: "录制 · 显示器 1 · 演示",
  targetLabel: "显示器 1",
  resLabel: "2560×1440",
  fps: 30,
  mic: true,
  systemAudio: true,
};

function errorText(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  return String(err);
}

/** 独立的录制悬浮岛窗口（label = island）；录制中轮询后端状态，停止 / 放弃后由后端收起。 */
export function IslandApp() {
  const [snap, setSnap] = useState<RecordingSnapshot | null>(IS_TAURI ? null : { ...DEMO_SNAPSHOT });
  const [expanded, setExpanded] = useState(false);
  const [busy, setBusy] = useState<"pause" | "marker" | "cancel" | null>(null);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [active, setActive] = useState(false);
  const stoppingRef = useRef(false);
  const errorTimer = useRef<number | null>(null);

  const showError = useCallback((message: string) => {
    setError(message);
    if (errorTimer.current) window.clearTimeout(errorTimer.current);
    errorTimer.current = window.setTimeout(() => setError(null), 4500);
  }, []);

  const refresh = useCallback(async () => {
    if (!IS_TAURI) return;
    try {
      const next = await api.recordingStatus();
      if (next) setSnap(next);
    } catch {
      /* 轮询失败不打断录制，下一轮继续 */
    }
  }, []);

  // 新录制展示时重置展开状态（窗口可能被上一次录制留在展开高度）；收起后停止轮询
  useEffect(() => {
    if (!IS_TAURI) return;
    let unShown: (() => void) | undefined;
    let unHidden: (() => void) | undefined;
    let alive = true;
    const reset = () => {
      stoppingRef.current = false;
      setStopping(false);
      setBusy(null);
      setExpanded(false);
      setError(null);
      setActive(true);
    };
    const deactivate = () => setActive(false);
    void import("@tauri-apps/api/event").then(async ({ listen }) => {
      const un1 = await listen("recording:island-shown", reset);
      const un2 = await listen("recording:island-hidden", deactivate);
      if (alive) {
        unShown = un1;
        unHidden = un2;
      } else {
        un1();
        un2();
      }
    });
    return () => {
      alive = false;
      unShown?.();
      unHidden?.();
    };
  }, []);

  // 悬浮岛可见时轮询后端真实录制状态 + 监听点击 / 标记 / 暂停 / 错误事件
  useEffect(() => {
    if (!IS_TAURI || !active) return;
    let alive = true;
    void refresh();
    const poll = window.setInterval(() => void refresh(), 250);
    let unEvent: (() => void) | undefined;
    void api
      .onRecordingEvent((ev) => {
        if (!alive) return;
        if (ev.kind === "error") {
          showError(ev.message || "录制出现异常");
          return;
        }
        if (ev.kind === "paused" && ev.paused !== undefined) {
          setSnap((s) => (s ? { ...s, paused: ev.paused! } : s));
        }
        void refresh();
      })
      .then((fn) => {
        if (alive) unEvent = fn;
        else fn();
      });
    return () => {
      alive = false;
      window.clearInterval(poll);
      unEvent?.();
    };
  }, [active, refresh, showError]);

  // 浏览器演示：自动计时与偶尔冒一次点击，方便预览悬浮岛效果
  useEffect(() => {
    if (IS_TAURI) return;
    const t = window.setInterval(() => {
      setSnap((s) => {
        if (!s || s.paused || stoppingRef.current) return s;
        const elapsed = s.elapsed + 1;
        const nextElapsed = Math.floor(elapsed);
        return { ...s, elapsed, clicks: s.clicks + (nextElapsed > 1 && nextElapsed % 5 === 0 ? 1 : 0) };
      });
    }, 1000);
    return () => window.clearInterval(t);
  }, []);

  useEffect(
    () => () => {
      if (errorTimer.current) window.clearTimeout(errorTimer.current);
    },
    []
  );

  const changeExpanded = async (next: boolean) => {
    setExpanded(next);
    if (!IS_TAURI) return;
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const { LogicalSize } = await import("@tauri-apps/api/dpi");
      await getCurrentWindow().setSize(
        new LogicalSize(ISLAND_SIZE.width, next ? ISLAND_SIZE.expandedHeight : ISLAND_SIZE.compactHeight)
      );
    } catch {
      /* 调整窗口高度失败时仍保持逻辑状态，不影响控制按钮 */
    }
  };

  const togglePause = async () => {
    if (!snap || busy || stoppingRef.current) return;
    const next = !snap.paused;
    setSnap({ ...snap, paused: next });
    if (!IS_TAURI) return;
    setBusy("pause");
    try {
      await api.pauseRecording(next);
    } catch (err) {
      setSnap({ ...snap, paused: !next });
      showError(`切换暂停失败：${errorText(err)}`);
    } finally {
      setBusy(null);
      void refresh();
    }
  };

  const addMarker = async () => {
    if (!snap || busy || stoppingRef.current) return;
    if (!IS_TAURI) {
      setSnap({ ...snap, markers: snap.markers + 1 });
      return;
    }
    setBusy("marker");
    try {
      await api.addRecordingMarker();
      setSnap((s) => (s ? { ...s, markers: s.markers + 1 } : s));
    } catch (err) {
      showError(`添加标记失败：${errorText(err)}`);
    } finally {
      setBusy(null);
      void refresh();
    }
  };

  const stop = async () => {
    if (stoppingRef.current) return;
    stoppingRef.current = true;
    setStopping(true);
    if (!IS_TAURI) {
      stoppingRef.current = false;
      setStopping(false);
      setSnap({ ...DEMO_SNAPSHOT });
      setExpanded(false);
      return;
    }
    try {
      // 后端完成后会隐藏悬浮岛、唤回主窗口，并通过 recording:finished 让主窗口打开新工程
      await api.stopRecording();
    } catch (err) {
      stoppingRef.current = false;
      setStopping(false);
      showError(`结束录制失败：${errorText(err)}`);
      void refresh();
    }
  };

  const cancel = async () => {
    if (busy || stoppingRef.current) return;
    if (!IS_TAURI) {
      setSnap({ ...DEMO_SNAPSHOT });
      setExpanded(false);
      return;
    }
    setBusy("cancel");
    try {
      await api.cancelRecording();
    } catch (err) {
      showError(`放弃录制失败：${errorText(err)}`);
    } finally {
      setBusy(null);
    }
  };

  if (!snap) {
    return (
      <div className="island-scene">
        <div className="island-card island-loading">
          <span className="island-rec-dot" />
          <span className="island-loading-text">正在准备录制…</span>
        </div>
      </div>
    );
  }

  return (
    <div
      className="island-scene"
      style={IS_TAURI ? undefined : { width: ISLAND_SIZE.width, height: expanded ? ISLAND_SIZE.expandedHeight : ISLAND_SIZE.compactHeight }}
    >
      <RecordingIsland
        snap={snap}
        expanded={expanded}
        onExpandedChange={(v) => void changeExpanded(v)}
        onTogglePause={() => void togglePause()}
        onMarker={() => void addMarker()}
        onStop={() => void stop()}
        onCancel={() => void cancel()}
        stopping={stopping}
        busy={busy !== null || stopping}
        error={error}
      />
    </div>
  );
}
