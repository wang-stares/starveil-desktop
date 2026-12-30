import { invoke, convertFileSrc, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { appDataDir } from "@tauri-apps/api/path";
import type {
  DownloadUpdateRequest,
  ExportOptions,
  ExportResult,
  FfmpegStatus,
  ProbeResult,
  Project,
  RecordRequest,
  SourceList,
  UpdateInfo,
  UpdateProgress,
  UpdateSource,
} from "./types";
import { APP_VERSION } from "./version";
import { DEMO_PROJECT, DEMO_SOURCES } from "./demo";
import { normalizeProject } from "./edit";
import { newId } from "./scene";

export const IS_TAURI = isTauri();

export interface ExportProgress {
  percent: number;
  stage: string;
  message?: string;
}

export interface RecordingEvent {
  kind: "click" | "marker" | "error" | "state" | "paused";
  count?: number;
  t?: number;
  message?: string;
  paused?: boolean;
}

let cachedDataDir: string | null = null;
async function dataDir() {
  if (!cachedDataDir) cachedDataDir = await appDataDir();
  return cachedDataDir;
}

function browserSavedProjects(): Project[] {
  try {
    const raw = localStorage.getItem("starveil.browser.projects");
    if (!raw) return [];
    const arr = JSON.parse(raw) as Project[];
    return Array.isArray(arr) ? arr.map(normalizeProject) : [];
  } catch {
    return [];
  }
}

function browserSaveProject(project: Project) {
  const list = browserSavedProjects().filter((p) => p.id !== project.id);
  list.unshift(project);
  localStorage.setItem("starveil.browser.projects", JSON.stringify(list.slice(0, 20)));
}

function cloneDemo(name: string): Project {
  return normalizeProject({
    ...structuredClone(DEMO_PROJECT),
    id: newId("prj"),
    name,
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
  });
}

export const api = {
  mode: IS_TAURI ? ("tauri" as const) : ("browser" as const),

  async listSources(): Promise<SourceList> {
    if (!IS_TAURI) return DEMO_SOURCES;
    return invoke<SourceList>("list_sources");
  },

  async getFfmpeg(): Promise<FfmpegStatus> {
    if (!IS_TAURI) return { ok: true, path: "demo", version: "演示模式 · 浏览器内置" };
    return invoke<FfmpegStatus>("get_ffmpeg");
  },

  async listProjects(): Promise<Project[]> {
    if (!IS_TAURI) {
      return [normalizeProject(structuredClone(DEMO_PROJECT)), ...browserSavedProjects()];
    }
    const list = await invoke<Project[]>("list_projects");
    return list.map(normalizeProject);
  },

  async saveProject(project: Project): Promise<void> {
    if (!IS_TAURI) {
      browserSaveProject(project);
      return;
    }
    await invoke("save_project", { project });
  },

  async deleteProject(id: string): Promise<void> {
    if (!IS_TAURI) {
      const list = browserSavedProjects().filter((p) => p.id !== id);
      localStorage.setItem("starveil.browser.projects", JSON.stringify(list));
      return;
    }
    await invoke("delete_project", { id });
  },

  async importVideo(srcPath: string): Promise<Project> {
    if (!IS_TAURI) return cloneDemo("导入演示 · 星幕三分钟上手");
    const p = await invoke<Project>("import_video", { srcPath });
    return normalizeProject(p);
  },

  async projectVideoUrl(project: Project): Promise<string> {
    if (!IS_TAURI) return `/demo/${project.asset.file}`;
    const dir = await dataDir();
    const path = `${dir}/projects/${project.id}/${project.asset.file}`.replace(/\\/g, "/");
    return convertFileSrc(path);
  },

  /** 工程文件夹里 project.json 的绝对路径；浏览器演示模式返回 null。 */
  async projectFilePath(project: Project): Promise<string | null> {
    if (!IS_TAURI) return null;
    const dir = await dataDir();
    return `${dir}/projects/${project.id}/project.json`.replace(/\\/g, "/");
  },

  async startRecording(req: RecordRequest): Promise<{ projectId: string }> {
    if (!IS_TAURI) {
      await new Promise((r) => setTimeout(r, 350));
      return { projectId: "demo-recording" };
    }
    return invoke("start_recording", { req });
  },

  async pauseRecording(paused: boolean): Promise<void> {
    if (!IS_TAURI) return;
    await invoke("pause_recording", { paused });
  },

  async addRecordingMarker(): Promise<void> {
    if (!IS_TAURI) return;
    await invoke("add_recording_marker");
  },

  async stopRecording(): Promise<Project> {
    if (!IS_TAURI) {
      await new Promise((r) => setTimeout(r, 500));
      return cloneDemo("演示录制 · 自动运镜");
    }
    const p = await invoke<Project>("stop_recording");
    return normalizeProject(p);
  },

  async cancelRecording(): Promise<void> {
    if (!IS_TAURI) return;
    await invoke("cancel_recording");
  },

  async onRecordingEvent(cb: (ev: RecordingEvent) => void): Promise<UnlistenFn> {
    if (!IS_TAURI) return () => {};
    return listen<RecordingEvent>("recording:event", (e) => cb(e.payload));
  },

  async exportProject(project: Project, options: ExportOptions, onProgress: (p: ExportProgress) => void): Promise<ExportResult> {
    if (!IS_TAURI) {
      for (let i = 0; i <= 100; i += 4) {
        await new Promise((r) => setTimeout(r, 40));
        onProgress({ percent: i, stage: i < 100 ? "合成画面" : "封装完成" });
      }
      return { ok: true, path: options.outPath };
    }
    let unlisten: UnlistenFn | null = null;
    try {
      unlisten = await listen<ExportProgress>("export:progress", (e) => onProgress(e.payload));
      return await invoke<ExportResult>("export_project", { project, options });
    } finally {
      if (unlisten) unlisten();
    }
  },

  async cancelExport(): Promise<void> {
    if (!IS_TAURI) return;
    await invoke("cancel_export");
  },

  async pickVideoFile(): Promise<string | null> {
    if (!IS_TAURI) return "demo";
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({
      multiple: false,
      filters: [{ name: "视频文件", extensions: ["mp4", "mov", "mkv", "webm", "m4v"] }],
    });
    return typeof res === "string" ? res : null;
  },

  async pickImageFile(): Promise<string | null> {
    if (!IS_TAURI) return "demo-bg";
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({
      multiple: false,
      filters: [{ name: "图片文件", extensions: ["png", "jpg", "jpeg"] }],
    });
    return typeof res === "string" ? res : null;
  },

  async importBackgroundImage(projectId: string, srcPath: string): Promise<string> {
    if (!IS_TAURI) return "demo-bg";
    return invoke<string>("import_background_image", { projectId, srcPath });
  },

  async projectBackgroundUrl(project: Project, file: string): Promise<string | null> {
    if (!file) return null;
    if (!IS_TAURI) {
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" viewBox="0 0 1600 900"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#14244d"/><stop offset="0.55" stop-color="#2f3f86"/><stop offset="1" stop-color="#0b1024"/></linearGradient><radialGradient id="s" cx="50%" cy="50%" r="50%"><stop offset="0" stop-color="#dbe7ff" stop-opacity="0.9"/><stop offset="1" stop-color="#dbe7ff" stop-opacity="0"/></radialGradient></defs><rect width="1600" height="900" fill="url(#g)"/><circle cx="1250" cy="180" r="280" fill="url(#s)" opacity="0.5"/><circle cx="230" cy="720" r="220" fill="url(#s)" opacity="0.35"/><g fill="#ffffff" opacity="0.7"><circle cx="180" cy="140" r="2"/><circle cx="420" cy="90" r="1.5"/><circle cx="700" cy="200" r="2.4"/><circle cx="930" cy="120" r="1.4"/><circle cx="1120" cy="300" r="2"/><circle cx="1410" cy="110" r="1.6"/><circle cx="1500" cy="420" r="2.2"/><circle cx="310" cy="420" r="1.6"/><circle cx="620" cy="520" r="1.2"/><circle cx="990" cy="620" r="2"/><circle cx="1330" cy="700" r="1.5"/></g></svg>`;
      return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
    }
    const dir = await dataDir();
    const path = `${dir}/projects/${project.id}/${file}`.replace(/\\/g, "/");
    return convertFileSrc(path);
  },

  async pickTextFile(ext: string[]): Promise<string | null> {
    if (!IS_TAURI) return null;
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({ multiple: false, filters: [{ name: ext.join(" / "), extensions: ext }] });
    return typeof res === "string" ? res : null;
  },

  async pickSavePath(defaultName: string, ext: string): Promise<string | null> {
    if (!IS_TAURI) return `/demo/${defaultName}.${ext}`;
    const { save } = await import("@tauri-apps/plugin-dialog");
    const res = await save({ defaultPath: defaultName + "." + ext, filters: [{ name: ext.toUpperCase(), extensions: [ext] }] });
    return typeof res === "string" ? res : null;
  },

  async readTextFile(path: string): Promise<string> {
    return invoke<string>("read_text_file", { path });
  },

  async writeTextFile(path: string, content: string): Promise<void> {
    await invoke("write_text_file", { path, content });
  },

  async revealInFolder(path: string): Promise<void> {
    if (!IS_TAURI) return;
    const { revealItemInDir } = await import("@tauri-apps/plugin-opener");
    await revealItemInDir(path);
  },

  async openExternal(url: string): Promise<void> {
    if (!IS_TAURI) {
      window.open(url, "_blank");
      return;
    }
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  },

  async checkUpdate(): Promise<UpdateInfo> {
    if (!IS_TAURI) {
      return {
        currentVersion: APP_VERSION,
        latestVersion: APP_VERSION,
        available: false,
        releaseName: "",
        notes: "",
        publishedAt: "",
        releaseUrl: "https://github.com/wang-stares/starveil-desktop/releases",
        asset: null,
        sources: [],
        downloadedPath: null,
      };
    }
    return invoke<UpdateInfo>("check_update");
  },

  async probeUpdateSources(sources: UpdateSource[]): Promise<ProbeResult[]> {
    if (!IS_TAURI) return [];
    return invoke<ProbeResult[]>("probe_update_sources", { sources });
  },

  async downloadUpdate(req: DownloadUpdateRequest): Promise<string> {
    if (!IS_TAURI) throw new Error("更新下载仅在桌面客户端中可用");
    return invoke<string>("download_update", { req });
  },

  async cancelUpdateDownload(): Promise<void> {
    if (!IS_TAURI) return;
    await invoke("cancel_update_download");
  },

  async installUpdate(path: string): Promise<void> {
    if (!IS_TAURI) throw new Error("安装更新仅在桌面客户端中可用");
    await invoke("install_update", { path });
  },

  async onUpdateProgress(cb: (p: UpdateProgress) => void): Promise<UnlistenFn> {
    if (!IS_TAURI) return () => {};
    return listen<UpdateProgress>("update:progress", (e) => cb(e.payload));
  },

  async onUpdateProbe(cb: (p: ProbeResult) => void): Promise<UnlistenFn> {
    if (!IS_TAURI) return () => {};
    return listen<ProbeResult>("update:probe", (e) => cb(e.payload));
  },
};
