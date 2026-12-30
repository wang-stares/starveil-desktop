export type Ratio = "16:9" | "9:16" | "1:1" | "4:3" | "3:4" | "21:9" | "2.39:1" | "1:2.39";

/** 场景样机外框：桌面窗口、浏览器窗口、手机或平板设备框。 */
export type FrameStyle =
  | "none"
  | "window-light"
  | "window-dark"
  | "browser-light"
  | "browser-dark"
  | "phone"
  | "tablet";

export interface ClickEvent {
  id: string;
  t: number;
  x: number;
  y: number;
  button: "left" | "right" | "middle";
  enabled: boolean;
}

export interface Segment {
  id: string;
  start: number;
  end: number;
}

export interface Caption {
  id: string;
  start: number;
  end: number;
  text: string;
  text2?: string;
}

export interface Marker {
  id: string;
  t: number;
  label?: string;
}

export interface Scene {
  ratio: Ratio;
  bgName: string;
  bgFrom: string;
  bgTo: string;
  bgAngle: number;
  /** 自定义背景图片（工程目录内的相对文件名，如 background.png）；空串表示使用渐变背景。 */
  bgImage: string;
  padding: number; // % of min canvas dimension
  radius: number; // % of content short side
  shadow: number; // 0..100
  showClicks: boolean;
  captionSize: number; // % of canvas height
  captionBg: number; // 0..100 opacity
  captionBottom: number; // % from top
  captionColor: string;
  frame: FrameStyle;
  vignette: number; // 0..100 镜头暗角
  grain: number; // 0..100 胶片颗粒
  spotlight: number; // 0..100 点击聚光（点击后压暗周围）
  /** 调色滤镜预设 id（none / clear / warm / cool / film / vivid / mono / dusk） */
  filterId: string;
  brightness: number; // -100..100
  contrast: number; // -100..100
  saturation: number; // -100..100
  hue: number; // -180..180 度
  /** 画面水平镜像 / 垂直翻转（剪映式基础变换） */
  flipH: boolean;
  flipV: boolean;
}

export interface ZoomStyle {
  enabled: boolean;
  mode: "classic" | "flow" | "push";
  scale: number;
  dwell: number;
  easing: "silky" | "snappy" | "gentle";
}

export interface Asset {
  file: string;
  width: number;
  height: number;
  duration: number;
  fps: number;
  hasAudio: boolean;
}

export interface Project {
  id: string;
  name: string;
  createdAt: string;
  updatedAt: string;
  asset: Asset;
  clicks: ClickEvent[];
  segments: Segment[];
  captions: Caption[];
  markers: Marker[];
  scene: Scene;
  zoom: ZoomStyle;
  audioMute: boolean;
  music: MusicTrack | null;
}

export interface MusicTrack {
  /** 工程目录内的配乐文件名（如 music.mp3） */
  file: string;
  name: string;
  duration: number;
  /** 0–100 */
  volume: number;
  libraryId: string;
}

export type LibraryKind = "audio" | "video";

export interface LibraryItem {
  id: string;
  kind: LibraryKind;
  name: string;
  file: string;
  sourcePath: string;
  size: number;
  duration: number;
  width: number;
  height: number;
  fps: number;
  hasAudio: boolean;
  addedAt: number;
  modifiedAt: number;
}

export interface ScanCandidate {
  path: string;
  name: string;
  kind: LibraryKind;
  size: number;
  modifiedAt: number;
  inLibrary: boolean;
}

export interface ScenePreset {
  id: string;
  name: string;
  scene: Scene;
}

export interface ExportOptions {
  format: "mp4" | "m4a";
  codec: "h264" | "hevc";
  fps: number;
  height: number;
  quality: number; // lower crf = better
  outPath: string;
}

export interface MonitorInfo {
  index: number;
  name: string;
  device: string;
  width: number;
  height: number;
  x: number;
  y: number;
  primary: boolean;
}

export interface WindowInfo {
  hwnd: number;
  title: string;
  process: string;
  width: number;
  height: number;
}

export interface SourceList {
  monitors: MonitorInfo[];
  windows: WindowInfo[];
}

export interface RecordRequest {
  kind: "monitor" | "window";
  monitorIndex?: number;
  hwnd?: number;
  fps: number;
  crf: number;
  mic: boolean;
  systemAudio: boolean;
  clicks: boolean;
  title: string;
}

export interface RecordResult {
  project: Project;
}

export interface FfmpegStatus {
  ok: boolean;
  path: string;
  version: string;
}

export interface ExportResult {
  ok: boolean;
  path: string;
}
/* ---------- 版本更新 ---------- */

export interface UpdateSource {
  id: string;
  label: string;
  url: string;
}

export interface UpdateAsset {
  name: string;
  size: number;
  sha256: string | null;
  url: string;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  available: boolean;
  releaseName: string;
  notes: string;
  publishedAt: string;
  releaseUrl: string;
  asset: UpdateAsset | null;
  sources: UpdateSource[];
  downloadedPath: string | null;
}

export interface ProbeResult {
  id: string;
  label: string;
  url: string;
  ok: boolean;
  latencyMs: number;
  speedBps: number;
  error: string | null;
}

export interface UpdateProgress {
  phase: string;
  sourceId: string | null;
  sourceLabel: string;
  downloaded: number;
  total: number;
  speedBps: number;
}

export interface DownloadUpdateRequest {
  version: string;
  assetName: string;
  size: number;
  sha256: string | null;
  sources: UpdateSource[];
}
