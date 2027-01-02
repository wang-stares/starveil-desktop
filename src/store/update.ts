import { create } from "zustand";
import { api } from "../lib/tauri";
import type { UpdateInfo, UpdateProgress } from "../lib/types";
import { MAX_UPDATE_AUTO_RETRIES, updateRetryDelay } from "../lib/update";
import { useApp } from "./app";

export type UpdatePhase =
  | "idle"
  | "checking"
  | "upToDate"
  | "available"
  | "downloading"
  | "verifying"
  | "ready"
  | "error";

const PREF_AUTO_CHECK = "starveil.update.autoCheck";
const PREF_AUTO_DOWNLOAD = "starveil.update.autoDownload";

function readPref(key: string, fallback: boolean): boolean {
  try {
    const raw = localStorage.getItem(key);
    return raw == null ? fallback : raw === "1";
  } catch {
    return fallback;
  }
}

function writePref(key: string, value: boolean) {
  try {
    localStorage.setItem(key, value ? "1" : "0");
  } catch {
    /* 忽略本地存储不可用 */
  }
}

function errorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  try {
    return JSON.stringify(err);
  } catch {
    return String(err);
  }
}

interface UpdateStore {
  dialogOpen: boolean;
  phase: UpdatePhase;
  info: UpdateInfo | null;
  progress: UpdateProgress | null;
  error: string | null;
  autoCheck: boolean;
  autoDownload: boolean;
  cancelling: boolean;
  init: () => void;
  openDialog: () => void;
  closeDialog: () => void;
  setAutoCheck: (v: boolean) => void;
  setAutoDownload: (v: boolean) => void;
  checkForUpdates: (opts?: { manual?: boolean }) => Promise<void>;
  startDownload: (auto?: boolean) => Promise<void>;
  cancelDownload: () => void;
  install: () => Promise<void>;
}

let initialized = false;
let downloadToken = 0;
let cancelRequested = false;
let retryTimer: number | null = null;
let downloadRetries = 0;

const MAX_AUTO_RETRIES = MAX_UPDATE_AUTO_RETRIES;

function clearRetryTimer() {
  if (retryTimer != null) {
    window.clearTimeout(retryTimer);
    retryTimer = null;
  }
}

function trimTailPunct(text: string): string {
  return text.replace(/[。.；;，,\s]+$/u, "");
}

export const useUpdate = create<UpdateStore>((set, get) => ({
  dialogOpen: false,
  phase: "idle",
  info: null,
  progress: null,
  error: null,
  autoCheck: readPref(PREF_AUTO_CHECK, true),
  autoDownload: readPref(PREF_AUTO_DOWNLOAD, true),
  cancelling: false,

  init() {
    if (initialized) return;
    initialized = true;

    void api.onUpdateProgress((p) => {
      const st = get();
      if (!["downloading", "verifying"].includes(st.phase)) return;
      const nextPhase: UpdatePhase = p.phase === "verifying" ? "verifying" : "downloading";
      if (p.phase === "done") return;
      set({ progress: p, phase: nextPhase });
    });

    // 断网导致下载中断时，系统网络一恢复就立即续传，不再等完剩余的退避计时。
    window.addEventListener("online", () => {
      const st = get();
      if (st.phase !== "error" || !st.info?.available || !st.info.asset || cancelRequested) return;
      clearRetryTimer();
      downloadRetries = 0;
      void st.startDownload(true);
    });

    if (api.mode === "tauri" && get().autoCheck) {
      window.setTimeout(() => {
        if (!get().dialogOpen) void get().checkForUpdates({ manual: false });
      }, 2600);
    }
  },

  openDialog() {
    set({ dialogOpen: true });
    const st = get();
    if (api.mode !== "tauri") {
      if (st.phase === "idle") void st.checkForUpdates({ manual: true });
      return;
    }
    // 每次打开弹窗都重新检查：上次“已是最新”或普通检查失败的结果可能已经过时，
    // 不能只靠在启动时自动检查那一次。正在下载/校验或已有待安装包时保持现状。
    if (st.phase === "idle" || st.phase === "upToDate" || (st.phase === "error" && !st.info?.available)) {
      void st.checkForUpdates({ manual: true });
    }
  },

  closeDialog() {
    set({ dialogOpen: false });
  },

  setAutoCheck(v) {
    writePref(PREF_AUTO_CHECK, v);
    set({ autoCheck: v });
    const phase = get().phase;
    if (v && api.mode === "tauri" && !["checking", "downloading", "verifying", "ready"].includes(phase)) {
      void get().checkForUpdates({ manual: false });
    }
  },

  setAutoDownload(v) {
    writePref(PREF_AUTO_DOWNLOAD, v);
    set({ autoDownload: v });
    const st = get();
    if (v && st.phase === "available" && st.info?.available) {
      void get().startDownload(false);
    }
  },

  async checkForUpdates(opts = {}) {
    const manual = opts.manual === true;
    const st = get();
    if (manual) set({ dialogOpen: true });
    if (["checking", "downloading", "verifying", "ready"].includes(st.phase)) return;

    downloadToken += 1;
    cancelRequested = false;
    clearRetryTimer();
    downloadRetries = 0;
    set({ phase: "checking", error: null, progress: null, cancelling: false });
    try {
      const info = await api.checkUpdate();
      if (!info.available) {
        set({ phase: "upToDate", info, progress: null, error: null });
        return;
      }
      if (info.downloadedPath) {
        const size = info.asset?.size ?? 0;
        set({
          phase: "ready",
          info,
          error: null,
          progress: { phase: "done", sourceId: null, sourceLabel: "已下载到本机", downloaded: size, total: size, speedBps: 0 },
        });
        if (!manual) useApp.getState().toast(`新版本 v${info.latestVersion} 已就绪，可在左下角安装`, "ok");
        return;
      }
      set({ phase: "available", info, progress: null, error: null });
      if (get().autoDownload) {
        if (!manual) useApp.getState().toast(`发现新版本 v${info.latestVersion}，正在后台下载`, "info");
        void get().startDownload(!manual);
      }
    } catch (err) {
      const msg = errorMessage(err);
      if (manual || get().dialogOpen) {
        set({ phase: "error", error: msg, info: null, progress: null });
      } else {
        set({ phase: "idle", error: null, progress: null });
      }
    }
  },

  async startDownload(auto = false) {
    const st = get();
    const info = st.info;
    if (!info?.available || !info.asset) return;
    if (["downloading", "verifying", "ready"].includes(st.phase)) return;

    if (!auto) {
      clearRetryTimer();
      downloadRetries = 0;
    }
    const token = ++downloadToken;
    cancelRequested = false;
    const prev = st.progress;
    set({
      phase: "downloading",
      error: null,
      cancelling: false,
      progress: {
        phase: "connecting",
        sourceId: null,
        sourceLabel: "",
        downloaded: prev?.downloaded ?? 0,
        total: info.asset.size,
        speedBps: 0,
      },
    });

    try {
      const path = await api.downloadUpdate({
        version: info.latestVersion,
        assetName: info.asset.name,
        size: info.asset.size,
        sha256: info.asset.sha256,
        sources: info.sources,
      });
      if (token !== downloadToken) return;
      clearRetryTimer();
      downloadRetries = 0;
      const size = info.asset.size;
      set({
        phase: "ready",
        info: { ...info, downloadedPath: path },
        error: null,
        cancelling: false,
        progress: { phase: "done", sourceId: null, sourceLabel: "安装包已就绪", downloaded: size, total: size, speedBps: 0 },
      });
      if (auto || !get().dialogOpen) {
        useApp.getState().toast(`新版本 v${info.latestVersion} 已下载，点击左下角即可安装`, "ok");
      }
    } catch (err) {
      if (token !== downloadToken) return;
      const msg = errorMessage(err);
      if (cancelRequested || msg.includes("取消")) {
        clearRetryTimer();
        set({ phase: "available", error: null, cancelling: false });
        return;
      }
      const base = trimTailPunct(msg);
      if (downloadRetries < MAX_AUTO_RETRIES) {
        downloadRetries += 1;
        const delay = updateRetryDelay(downloadRetries);
        const seconds = Math.max(1, Math.round(delay / 1000));
        clearRetryTimer();
        retryTimer = window.setTimeout(() => {
          retryTimer = null;
          const cur = get();
          if (cancelRequested || cur.phase !== "error" || !cur.info?.available) return;
          void cur.startDownload(true);
        }, delay);
        set({
          phase: "error",
          error: `${base}；已保留下载进度，${seconds} 秒后自动继续重试（第 ${downloadRetries}/${MAX_AUTO_RETRIES} 次）`,
          cancelling: false,
        });
      } else {
        set({
          phase: "error",
          error: `${base}；自动重试已达上限，请点击「继续下载」手动重试，已下载部分不会丢失。`,
          cancelling: false,
        });
      }
    }
  },

  cancelDownload() {
    const st = get();
    if (!["downloading", "verifying"].includes(st.phase)) return;
    cancelRequested = true;
    clearRetryTimer();
    downloadRetries = 0;
    set({ cancelling: true });
    void api.cancelUpdateDownload();
  },

  async install() {
    const st = get();
    const path = st.info?.downloadedPath;
    if (!path) {
      set({ error: "安装包尚未下载完成" });
      return;
    }
    set({ error: null });
    try {
      await api.installUpdate(path);
      useApp.getState().toast("正在启动安装程序…", "ok");
    } catch (err) {
      set({ error: errorMessage(err) });
    }
  },
}));
