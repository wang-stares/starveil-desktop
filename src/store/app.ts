import { create } from "zustand";
import type { FfmpegStatus, Project } from "../lib/types";
import { api } from "../lib/tauri";
import { normalizeProject } from "../lib/edit";
import { APP_VERSION } from "../lib/version";
import { findRelease } from "../lib/announcements";

export type Screen = "home" | "record" | "editor";
export interface Toast {
  id: number;
  message: string;
  tone: "info" | "ok" | "warn";
}

interface AppState {
  screen: Screen;
  projects: Project[];
  active: Project | null;
  loading: boolean;
  ffmpeg: FfmpegStatus | null;
  toasts: Toast[];
  homeNotice: string | null;
  announcementOpen: boolean;
  init: () => Promise<void>;
  refreshProjects: () => Promise<void>;
  goHome: () => void;
  goRecord: () => void;
  openProject: (p: Project) => void;
  upsertAndOpen: (p: Project) => void;
  removeProject: (id: string) => Promise<void>;
  setFfmpeg: (s: FfmpegStatus) => void;
  toast: (message: string, tone?: Toast["tone"]) => void;
  dismissToast: (id: number) => void;
  setHomeNotice: (s: string | null) => void;
  openAnnouncement: () => void;
  closeAnnouncement: () => void;
}

let toastSeq = 0;

export const useApp = create<AppState>((set, get) => ({
  screen: "home",
  projects: [],
  active: null,
  loading: true,
  ffmpeg: null,
  toasts: [],
  homeNotice: null,
  announcementOpen: false,

  async init() {
    set({ loading: true });
    try {
      const [projects, ffmpeg] = await Promise.all([api.listProjects(), api.getFfmpeg()]);
      let announcementOpen = false;
      try {
        announcementOpen = !!findRelease(APP_VERSION) && localStorage.getItem("starveil.lastSeenVersion") !== APP_VERSION;
      } catch {
        announcementOpen = false;
      }
      set({ projects, ffmpeg, loading: false, announcementOpen });
    } catch (err) {
      set({ loading: false });
      get().toast(`初始化失败：${String(err)}`, "warn");
    }
  },

  async refreshProjects() {
    try {
      const projects = await api.listProjects();
      set({ projects });
    } catch (err) {
      get().toast(`读取项目失败：${String(err)}`, "warn");
    }
  },

  goHome() {
    set({ screen: "home", active: null });
    void get().refreshProjects();
  },

  goRecord() {
    set({ screen: "record" });
  },

  openProject(p) {
    set({ screen: "editor", active: normalizeProject(p) });
  },

  upsertAndOpen(p) {
    const norm = normalizeProject(p);
    const list = get().projects.filter((x) => x.id !== norm.id);
    set({ projects: [norm, ...list], active: norm, screen: "editor" });
  },

  async removeProject(id) {
    try {
      await api.deleteProject(id);
      set({ projects: get().projects.filter((p) => p.id !== id) });
      get().toast("项目已删除", "info");
    } catch (err) {
      get().toast(`删除失败：${String(err)}`, "warn");
    }
  },

  setFfmpeg(s) {
    set({ ffmpeg: s });
  },

  toast(message, tone = "info") {
    const id = ++toastSeq;
    set({ toasts: [...get().toasts.slice(-3), { id, message, tone }] });
    window.setTimeout(() => get().dismissToast(id), 4200);
  },

  dismissToast(id) {
    set({ toasts: get().toasts.filter((t) => t.id !== id) });
  },

  setHomeNotice(s) {
    set({ homeNotice: s });
  },

  openAnnouncement() {
    set({ announcementOpen: true });
  },

  closeAnnouncement() {
    try {
      localStorage.setItem("starveil.lastSeenVersion", APP_VERSION);
    } catch {
      /* localStorage 不可用时忽略 */
    }
    set({ announcementOpen: false });
  },
}));