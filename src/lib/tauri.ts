import { invoke, convertFileSrc, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { appDataDir } from "@tauri-apps/api/path";
import type {
  Asset,
  DownloadUpdateRequest,
  ExportOptions,
  ExportResult,
  FfmpegStatus,
  FolderScanResult,
  ImportVideoCandidate,
  LibraryItem,
  LibraryKind,
  MusicTrack,
  Project,
  RecordRequest,
  RecordingPresentationOptions,
  RecordingSnapshot,
  ScanCandidate,
  SourceList,
  UpdateInfo,
  UpdateProgress,
} from "./types";
import { APP_VERSION } from "./version";
import { DEMO_PROJECT, DEMO_SOURCES } from "./demo";
import { normalizeProject } from "./edit";
import { copyProjectName } from "./projectTools";
import { projectAssets } from "./assets";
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

const BROWSER_LIBRARY_KEY = "starveil.browser.library";
const BROWSER_SCAN: Record<LibraryKind, ScanCandidate[]> = {
  audio: [
    { path: "C:/Users/你/Music/星夜漫步.mp3", name: "星夜漫步.mp3", kind: "audio", size: 5_420_000, modifiedAt: 1767000000000, inLibrary: false },
    { path: "C:/Users/你/Music/晚风钢琴.wav", name: "晚风钢琴.wav", kind: "audio", size: 18_900_000, modifiedAt: 1765600000000, inLibrary: false },
    { path: "C:/Users/你/Music/城市胶片.flac", name: "城市胶片.flac", kind: "audio", size: 31_200_000, modifiedAt: 1764200000000, inLibrary: false },
  ],
  video: [
    { path: "C:/Users/你/Videos/旅行片段.mp4", name: "旅行片段.mp4", kind: "video", size: 88_000_000, modifiedAt: 1767400000000, inLibrary: false },
    { path: "C:/Users/你/Videos/桌面录制.mp4", name: "桌面录制.mp4", kind: "video", size: 42_500_000, modifiedAt: 1766100000000, inLibrary: false },
  ],
};

function browserLibrary(): LibraryItem[] {
  try {
    const raw = localStorage.getItem(BROWSER_LIBRARY_KEY);
    const arr = raw ? (JSON.parse(raw) as LibraryItem[]) : [];
    return Array.isArray(arr) ? arr : [];
  } catch {
    return [];
  }
}

function browserSaveLibrary(items: LibraryItem[]) {
  localStorage.setItem(BROWSER_LIBRARY_KEY, JSON.stringify(items));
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

  /** 复制工程：把工程目录（素材、代理、配乐、背景与剪辑数据）完整复制为新工程。 */
  async duplicateProject(id: string): Promise<Project> {
    if (!IS_TAURI) {
      const source = browserSavedProjects().find((p) => p.id === id) ?? (id === DEMO_PROJECT.id ? structuredClone(DEMO_PROJECT) : null);
      if (!source) throw new Error("工程不存在");
      const now = new Date().toISOString();
      const copy = normalizeProject({
        ...structuredClone(source),
        id: newId("prj"),
        name: copyProjectName(source.name),
        createdAt: now,
        updatedAt: now,
      });
      browserSaveProject(copy);
      return copy;
    }
    const p = await invoke<Project>("duplicate_project", { id });
    return normalizeProject(p);
  },

  /** 提取素材原声波形峰值（0–1），桌面端由 Rust + FFmpeg 提取并缓存。 */
  async assetWaveform(projectId: string, assetIndex: number): Promise<number[]> {
    if (!IS_TAURI) {
      const peaks: number[] = [];
      for (let i = 0; i < 480; i += 1) {
        const base = 0.35 + 0.3 * Math.abs(Math.sin(i * 0.055)) + 0.15 * Math.abs(Math.sin(i * 0.19 + 1.2));
        peaks.push(Math.min(1, Math.max(0.06, base)));
      }
      return peaks;
    }
    return invoke<number[]>("asset_waveform", { projectId, assetIndex });
  },

  async importVideo(srcPath: string): Promise<Project> {
    if (!IS_TAURI) {
      const name = srcPath.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, "") || "导入演示 · 星幕三分钟上手";
      const p = cloneDemo(name);
      browserSaveProject(p);
      return p;
    }
    const p = await invoke<Project>("import_video", { srcPath });
    return normalizeProject(p);
  },

  /** 把新视频转码对齐到当前工程画幅 / 帧率后放进工程目录，返回新素材信息（不改 project.json）。 */
  /** 写入 / 移除 Windows 开机自启动项（HKCU Run）。 */
  async setAutostart(enabled: boolean): Promise<void> {
    if (!IS_TAURI) return;
    await invoke("set_autostart", { enabled });
  },

  /** 读取待导入视频的元数据与 FFmpeg 封面，供导入前预览选择。 */
  async inspectImportVideos(paths: string[]): Promise<ImportVideoCandidate[]> {
    if (!IS_TAURI) {
      return paths.map((path, idx) => ({
        path,
        name: path.split(/[\\/]/).pop() || `导入视频 ${idx + 1}`,
        width: 1920,
        height: 1080,
        duration: idx === 0 ? 12 : 18,
        fps: 30,
        hasAudio: true,
        thumbPath: "/demo/demo-poster.jpg",
        error: null,
      }));
    }
    return invoke<ImportVideoCandidate[]>("inspect_import_videos", { paths });
  },

  importPreviewSrc(candidate: ImportVideoCandidate): string {
    if (!IS_TAURI) return "/demo/demo.webm";
    return convertFileSrc(candidate.path);
  },

  importThumbSrc(candidate: ImportVideoCandidate): string | null {
    if (!candidate.thumbPath) return null;
    if (!IS_TAURI) return candidate.thumbPath;
    return convertFileSrc(candidate.thumbPath);
  },

  /** 工程素材封面：FFmpeg 抽帧生成并缓存，返回可给 <img> 使用的 URL；失败返回 null。 */
  async assetPosterUrl(projectId: string, assetIndex: number): Promise<string | null> {
    if (!IS_TAURI) return "/demo/demo-poster.jpg";
    try {
      const path = await invoke<string>("asset_poster", { projectId, assetIndex });
      return convertFileSrc(path);
    } catch {
      return null;
    }
  },

  /** 时间线胶片条：FFmpeg 均匀抽帧并缓存，返回 12 张可给 <img> 使用的 URL；失败返回空数组。 */
  async assetThumbUrls(projectId: string, assetIndex: number, count = 12): Promise<string[]> {
    if (!IS_TAURI) return [];
    try {
      const paths = await invoke<string[]>("asset_thumbs", { projectId, assetIndex, count });
      return paths.map((p) => convertFileSrc(p));
    } catch {
      return [];
    }
  },

  async addVideoAsset(projectId: string, srcPath: string): Promise<Asset> {
    if (!IS_TAURI) {
      const stem = srcPath.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, "") || "导入视频";
      return {
        file: "demo.webm",
        name: stem,
        width: DEMO_PROJECT.asset.width,
        height: DEMO_PROJECT.asset.height,
        duration: 12,
        fps: DEMO_PROJECT.asset.fps,
        hasAudio: true,
      };
    }
    const a = await invoke<Asset>("add_video_asset", { projectId, srcPath });
    return a;
  },

  async projectVideoUrl(project: Project, assetIndex = 0): Promise<string> {
    if (!IS_TAURI) {
      const asset = projectAssets(project)[assetIndex] ?? project.asset;
      return `/demo/${asset.file}`;
    }
    if (assetIndex > 0) {
      const asset = projectAssets(project)[assetIndex] ?? project.asset;
      // 追加素材不再整段转码：这里只为它准备可直接预览的文件（轻量兼容素材用原文件，过重或不兼容的才生成一次轻量代理）
      try {
        const prep = await invoke<{ file: string; transcoded: boolean }>("ensure_asset_preview", {
          projectId: project.id,
          assetIndex,
        });
        return api.projectPreviewUrl(project.id, prep.file);
      } catch {
        return api.projectPreviewUrl(project.id, asset.file);
      }
    }
    // 优先用已生成的兼容预览文件（preview.mp4），它比原始素材更适合 WebView 解码与拖动。
    let file = project.asset.file;
    try {
      file = await invoke<string>("preview_file", { projectId: project.id });
    } catch {
      /* 工程还没准备好时退回原始文件名 */
    }
    return api.projectPreviewUrl(project.id, file);
  },

  async projectPreviewUrl(projectId: string, file: string): Promise<string> {
    if (!IS_TAURI) return `/demo/${file}`;
    // 视频 / 配乐走本机 HTTP Range 流媒体服务：WebView2 能正常预读、拖动和快速定位，
    // 不再受 asset 协议整文件读入内存 / 单次 1MB Range 的限制。
    try {
      return await invoke<string>("project_media_url", { projectId, file });
    } catch {
      /* 旧版本后端没有 project_media_url 时退回 asset 协议 */
    }
    const dir = await dataDir();
    const path = `${dir}/projects/${projectId}/${file}`.replace(/\\/g, "/");
    return convertFileSrc(path);
  },

  /** 播放开始时取消仍在后台运行的时间线胶片条抽帧，避免和预览解码抢 CPU。 */
  async cancelAssetThumbs(): Promise<void> {
    if (!IS_TAURI) return;
    try {
      await invoke("cancel_asset_thumbs");
    } catch {
      /* 忽略：旧版本后端可能没有这个命令 */
    }
  },

  /** 确保工程有一个 WebView 能顺畅解码 / 拖动的预览文件；原素材保持不动，导出仍用原素材。 */
  async ensureProjectPreview(projectId: string): Promise<{ file: string; transcoded: boolean }> {
    if (!IS_TAURI) {
      return { file: DEMO_PROJECT.asset.file, transcoded: false };
    }
    return invoke<{ file: string; transcoded: boolean }>("ensure_project_preview", { projectId });
  },

  /** 确保工程内指定素材有可直接预览的文件（追加素材各自缓存轻量代理）。 */
  async ensureAssetPreview(projectId: string, assetIndex: number): Promise<{ file: string; transcoded: boolean }> {
    if (!IS_TAURI) {
      const p = DEMO_PROJECT;
      return { file: p.assets?.[assetIndex]?.file ?? p.asset.file, transcoded: false };
    }
    return invoke<{ file: string; transcoded: boolean }>("ensure_asset_preview", { projectId, assetIndex });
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

  async recordingStatus(): Promise<RecordingSnapshot | null> {
    if (!IS_TAURI) return null;
    return invoke<RecordingSnapshot | null>("recording_status");
  },

  async beginRecordingPresentation(opts: RecordingPresentationOptions): Promise<void> {
    if (!IS_TAURI) return;
    await invoke("begin_recording_presentation", { ...opts });
  },

  async exitRecordingPresentation(): Promise<void> {
    if (!IS_TAURI) return;
    await invoke("exit_recording_presentation");
  },

  async onRecordingEvent(cb: (ev: RecordingEvent) => void): Promise<UnlistenFn> {
    if (!IS_TAURI) return () => {};
    return listen<RecordingEvent>("recording:event", (e) => cb(e.payload));
  },

  async onRecordingFinished(cb: (project: Project) => void): Promise<UnlistenFn> {
    if (!IS_TAURI) return () => {};
    return listen<Project>("recording:finished", (e) => cb(normalizeProject(e.payload)));
  },

  async onRecordingCancelled(cb: () => void): Promise<UnlistenFn> {
    if (!IS_TAURI) return () => {};
    return listen("recording:cancelled", () => cb());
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
    const paths = await api.pickVideoFiles();
    return paths[0] ?? null;
  },

  /** 一次可多选视频：每个视频会各自生成一个可剪辑工程。 */
  async pickVideoFiles(): Promise<string[]> {
    if (!IS_TAURI) return ["C:/Users/你/Videos/导入视频A.mp4", "C:/Users/你/Videos/导入视频B.mp4"];
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({
      multiple: true,
      filters: [{ name: "视频文件", extensions: ["mp4", "mov", "mkv", "webm", "m4v", "avi"] }],
    });
    if (Array.isArray(res)) return res;
    return typeof res === "string" ? [res] : [];
  },

  async pickMediaFiles(kind: LibraryKind): Promise<string[]> {
    if (!IS_TAURI) {
      return kind === "audio" ? ["C:/Users/你/Music/新导入配乐.mp3"] : ["C:/Users/你/Videos/新导入视频.mp4"];
    }
    const { open } = await import("@tauri-apps/plugin-dialog");
    const extensions = kind === "audio"
      ? ["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "wma"]
      : ["mp4", "mov", "mkv", "webm", "m4v", "avi"];
    const res = await open({
      multiple: true,
      filters: [{ name: kind === "audio" ? "音频文件" : "视频文件", extensions }],
    });
    if (Array.isArray(res)) return res;
    return typeof res === "string" ? [res] : [];
  },

  async pickMediaFolder(title = "选择文件夹"): Promise<string | null> {
    if (!IS_TAURI) return "C:/Users/你/Videos/示例文件夹";
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({ directory: true, multiple: false, title });
    return typeof res === "string" ? res : null;
  },

  async scanMediaFolder(folder: string, kind: LibraryKind): Promise<FolderScanResult> {
    if (!IS_TAURI) {
      return { paths: BROWSER_SCAN[kind].map((c) => c.path), truncated: false };
    }
    return invoke<FolderScanResult>("scan_media_folder", { folder, kind });
  },

  async listLibrary(kind?: LibraryKind): Promise<LibraryItem[]> {
    if (!IS_TAURI) {
      const all = browserLibrary();
      return kind ? all.filter((i) => i.kind === kind) : all;
    }
    return invoke<LibraryItem[]>("list_library", { kind: kind ?? null });
  },

  async scanLocalMedia(kind: LibraryKind): Promise<ScanCandidate[]> {
    if (!IS_TAURI) {
      const existing = new Set(browserLibrary().map((i) => i.sourcePath));
      return BROWSER_SCAN[kind].map((c) => ({ ...c, inLibrary: existing.has(c.path) }));
    }
    return invoke<ScanCandidate[]>("scan_local_media", { kind });
  },

  async addLibraryItem(kind: LibraryKind, srcPath: string): Promise<LibraryItem> {
    if (!IS_TAURI) {
      const all = browserLibrary();
      const exists = all.find((i) => i.kind === kind && i.sourcePath === srcPath);
      if (exists) return exists;
      const name = srcPath.split(/[\\/]/).pop() || "未命名素材";
      const id = newId("lib");
      const now = Date.now();
      const item: LibraryItem = {
        id,
        kind,
        name,
        file: `lib_${id}.${kind === "audio" ? "mp3" : "mp4"}`,
        sourcePath: srcPath,
        size: kind === "audio" ? 6_800_000 : 54_000_000,
        duration: kind === "audio" ? 214 : 36,
        width: kind === "audio" ? 0 : 1920,
        height: kind === "audio" ? 0 : 1080,
        fps: kind === "audio" ? 0 : 30,
        hasAudio: kind === "audio" ? true : true,
        addedAt: now,
        modifiedAt: now - 86_400_000 * 3,
      };
      browserSaveLibrary([item, ...all]);
      return item;
    }
    return invoke<LibraryItem>("add_library_item", { kind, srcPath });
  },

  async removeLibraryItem(id: string): Promise<void> {
    if (!IS_TAURI) {
      browserSaveLibrary(browserLibrary().filter((i) => i.id !== id));
      return;
    }
    await invoke("remove_library_item", { id });
  },

  async createProjectFromLibrary(itemId: string): Promise<Project> {
    if (!IS_TAURI) {
      const item = browserLibrary().find((i) => i.id === itemId);
      return cloneDemo(`素材库 · ${item?.name ?? "视频"}`);
    }
    const p = await invoke<Project>("create_project_from_library", { itemId });
    return normalizeProject(p);
  },

  async attachLibraryMusic(projectId: string, itemId: string): Promise<MusicTrack> {
    if (!IS_TAURI) {
      const item = browserLibrary().find((i) => i.id === itemId);
      return {
        file: item?.file ?? "demo-music.mp3",
        name: item?.name ?? "演示配乐",
        duration: item?.duration ?? 180,
        volume: 80,
        fadeIn: 0,
        fadeOut: 0,
        libraryId: itemId,
      };
    }
    return invoke<MusicTrack>("attach_library_music", { projectId, itemId });
  },

  async projectMusicUrl(project: Project): Promise<string | null> {
    if (!project.music?.file || !IS_TAURI) return null;
    try {
      return await invoke<string>("project_media_url", { projectId: project.id, file: project.music.file });
    } catch {
      /* 退回 asset 协议 */
    }
    const dir = await dataDir();
    const path = `${dir}/projects/${project.id}/${project.music.file}`.replace(/\\/g, "/");
    return convertFileSrc(path);
  },

  async libraryFileUrl(item: LibraryItem): Promise<string | null> {
    if (!IS_TAURI) return null;
    const dir = await dataDir();
    const path = `${dir}/library/${item.file}`.replace(/\\/g, "/");
    return convertFileSrc(path);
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

};
