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
  /** 所属原始视频素材下标；旧工程缺省为 0 */
  assetIndex?: number;
}

export interface CropRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export type ClipAnimationType =
  | "none"
  | "fade"
  | "zoom"
  | "slide-up"
  | "slide-left"
  | "slide-down"
  | "slide-right";

export interface ClipAnimation {
  type: ClipAnimationType;
  duration: number;
}

export type TransitionType = "none" | "dissolve" | "black" | "white" | "push-left" | "push-right";

export interface ClipTransition {
  /** 作用于本片段片头，与上一段相接；首段无效。 */
  type: TransitionType;
  duration: number;
}

export interface Segment {
  id: string;
  /** 所属原始视频素材下标（对应 Project.assets）；旧工程缺省为 0 */
  assetIndex?: number;
  start: number;
  end: number;
  /** 片段播放速度倍率：0.25–4；默认 1 */
  speed: number;
  /** 源画面归一化裁剪框；默认整幅 [0,0,1,1] */
  crop: CropRect;
  /** 画面旋转角度：-45～45 度，自动放大铺满避免空边 */
  rotation: number;
  enter: ClipAnimation;
  exit: ClipAnimation;
  /** 片头转场（与上一片段之间） */
  transition: ClipTransition;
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

/** 文字标题的入场 / 出场动画：无、淡入淡出、上浮、缩放。 */
export type TitleAnim = "none" | "fade" | "rise" | "scale";
export type TitleAlign = "left" | "center" | "right";

/** 独立文字标题图层：叠在画面与字幕之上，时间、位置、样式与动画均可调。 */
export interface TitleLayer {
  id: string;
  text: string;
  subtext: string;
  start: number;
  end: number;
  /** 标题中心在画布中的位置（0–100，占画布宽 / 高百分比） */
  x: number;
  y: number;
  /** 主标题字号（占画布高度百分比） */
  size: number;
  color: string;
  bgColor: string;
  /** 标题底框浓度 0–100 */
  bgOpacity: number;
  bold: boolean;
  align: TitleAlign;
  enter: TitleAnim;
  exit: TitleAnim;
  /** 入场 / 出场动画时长（秒） */
  animDuration: number;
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
  /** 素材显示名（导入时的文件名，旧工程可缺省） */
  name?: string;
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
  /** 主素材（assets[0] 的兼容字段） */
  asset: Asset;
  /** 同一工程内可串联的多段原始视频；旧工程缺省时视为 [asset] */
  assets?: Asset[];
  clicks: ClickEvent[];
  segments: Segment[];
  captions: Caption[];
  /** 独立文字标题图层；旧工程缺省为空 */
  titles?: TitleLayer[];
  markers: Marker[];
  scene: Scene;
  zoom: ZoomStyle;
  audioMute: boolean;
  /** 原声音量 0–100（与静音开关独立） */
  originalVolume: number;
  music: MusicTrack | null;
}

export interface MusicTrack {
  /** 工程目录内的配乐文件名（如 music.mp3） */
  file: string;
  name: string;
  duration: number;
  /** 0–100 */
  volume: number;
  /** 淡入 / 淡出时长（秒，0–5） */
  fadeIn: number;
  fadeOut: number;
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

export interface FolderScanResult {
  paths: string[];
  truncated: boolean;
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
  /** 录制目标显示名，供录制悬浮岛展示 */
  targetLabel?: string;
  /** 录制分辨率显示文本，如 1920×1080 */
  resLabel?: string;
}

export interface RecordingSnapshot {
  elapsed: number;
  paused: boolean;
  clicks: number;
  markers: number;
  title: string;
  targetLabel: string;
  resLabel: string;
  fps: number;
  mic: boolean;
  systemAudio: boolean;
}

export interface RecordingPresentationOptions {
  monitorX: number;
  monitorY: number;
  monitorWidth: number;
  monitorHeight: number;
  position: string;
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

/* ---------- 导入预览 ---------- */

export interface ImportVideoCandidate {
  path: string;
  name: string;
  width: number;
  height: number;
  duration: number;
  fps: number;
  hasAudio: boolean;
  thumbPath: string | null;
  error: string | null;
}
