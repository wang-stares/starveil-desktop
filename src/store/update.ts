import { create } from "zustand";
import { api } from "../lib/tauri";
import { upsertProbe } from "../lib/update";
import type { ProbeResult, UpdateInfo, UpdateProgress, UpdateSource } from "../lib/types";
import { useApp } from "./app";

export type UpdatePhase =
  | "idle"
  | "checking"
  | "upToDate"
  | "available"
  | "probing"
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
  probes: ProbeResult[];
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

export const useUpdate = create<UpdateStore>((set, get) => ({
  dialogOpen: false,
  phase: "idle",
  info: null,
  probes: [],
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
      if (!["probing", "downloading", "verifying"].includes(st.phase)) return;
      const nextPhase: UpdatePhase = p.phase === "verifying" ? "verifying" : p.phase === "done" ? st.phase : "downloading";
      set({ progress: p, phase: nextPhase });
    });
    void api.onUpdateProbe((p) => {
      if (get().phase !== "probing") return;
      set((st) => ({ probes: upsertProbe(st.probes, p) }));
    });

    if (api.mode === "tauri" && get().autoCheck) {
      window.setTimeout(() => {
        if (!get().dialogOpen) void get().checkForUpdates({ manual: false });
      }, 2600);
    }
  },

  openDialog() {
    set({ dialogOpen: true });
    if (get().phase === "idle") void get().checkForUpdates({ manual: true });
  },

  closeDialog() {
    set({ dialogOpen: false });
  },

  setAutoCheck(v) {
    writePref(PREF_AUTO_CHECK, v);
    set({ autoCheck: v });
    const phase = get().phase;
    if (v && api.mode === "tauri" && !["checking", "probing", "downloading", "verifying", "ready"].includes(phase)) {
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
    if (["checking", "probing", "downloading", "verifying", "ready"].includes(st.phase)) return;

    downloadToken += 1;
    cancelRequested = false;
    set({ phase: "checking", error: null, probes: [], progress: null, cancelling: false });
    try {
      const info = await api.checkUpdate();
      if (!info.available) {
        set({ phase: "upToDate", info, probes: [], progress: null, error: null });
        return;
      }
      if (info.downloadedPath) {
        const size = info.asset?.size ?? 0;
        set({
          phase: "ready",
          info,
          probes: [],
          error: null,
          progress: { phase: "done", sourceId: null, sourceLabel: "已下载到本机", downloaded: size, total: size, speedBps: 0 },
        });
        if (!manual) useApp.getState().toast(`新版本 v${info.latestVersion} 已就绪，可在左下角安装`, "ok");
        return;
      }
      set({ phase: "available", info, probes: [], progress: null, error: null });
      if (get().autoDownload) {
        if (!manual) useApp.getState().toast(`发现新版本 v${info.latestVersion}，正在后台测速下载`, "info");
        void get().startDownload(!manual);
      }
    } catch (err) {
      const msg = errorMessage(err);
      if (manual || get().dialogOpen) {
        set({ phase: "error", error: msg });
      } else {
        set({ phase: "idle", error: null, probes: [], progress: null });
      }
    }
  },

  async startDownload(auto = false) {
    const st = get();
    const info = st.info;
    if (!info?.available || !info.asset) return;
    if (["probing", "downloading", "verifying", "ready"].includes(st.phase)) return;

    const token = ++downloadToken;
    cancelRequested = false;
    set({ phase: "probing", probes: [], progress: null, error: null, cancelling: false });

    try {
      const results = await api.probeUpdateSources(info.sources);
      if (token !== downloadToken) return;
      const sorted = [...results].sort((a, b) => Number(b.ok) - Number(a.ok) || b.speedBps - a.speedBps);
      set({ probes: sorted });
      if (cancelRequested) {
        set({ phase: "available", probes: [], progress: null, cancelling: false, error: null });
        return;
      }
      const okProbes = sorted.filter((p) => p.ok);
      if (okProbes.length === 0) {
        set({ phase: "error", error: "所有下载源都不可用，请检查网络后重试" });
        return;
      }

      const byId = new Map<string, UpdateSource>(info.sources.map((s) => [s.id, s]));
      const ordered = okProbes.map((p) => byId.get(p.id)).filter((s): s is UpdateSource => Boolean(s));
      const fastest = ordered[0];
      set({
        phase: "downloading",
        progress: { phase: "downloading", sourceId: fastest.id, sourceLabel: fastest.label, downloaded: 0, total: info.asset.size, speedBps: 0 },
      });

      const path = await api.downloadUpdate({
        version: info.latestVersion,
        assetName: info.asset.name,
        size: info.asset.size,
        sha256: info.asset.sha256,
        sources: ordered,
      });
      if (token !== downloadToken) return;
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
        set({ phase: "available", progress: null, error: null, cancelling: false });
        return;
      }
      set({ phase: "error", error: msg, cancelling: false });
    }
  },

  cancelDownload() {
    const st = get();
    if (!["probing", "downloading", "verifying"].includes(st.phase)) return;
    cancelRequested = true;
    if (st.phase === "probing") {
      downloadToken += 1;
      set({ phase: "available", probes: [], progress: null, error: null, cancelling: false });
      return;
    }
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