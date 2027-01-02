import type { Project } from "./types";
import { createProject, newId } from "./scene";
import { buildTitleFromPreset } from "./titles";

const clickDefs: [number, number, number, "left" | "right"][] = [
  [2.2, 0.078, 0.28, "left"],
  [5.0, 0.878, 0.104, "left"],
  [8.2, 0.37, 0.41, "left"],
  [11.0, 0.288, 0.236, "left"],
  [14.6, 0.073, 0.565, "left"],
  [18.2, 0.56, 0.53, "left"],
  [22.6, 0.962, 0.078, "left"],
  [26.4, 0.654, 0.49, "left"],
  [30.4, 0.468, 0.66, "left"],
  [34.6, 0.972, 0.088, "left"],
];

const captionDefs: [number, number, string, string][] = [
  [0.5, 3.4, "这是星幕，一块属于你的屏幕星幕", "This is StarVeil — your screen, veiled in starlight."],
  [3.4, 6.6, "每次点击，镜头都会自动推近到你在看的地方", "Every click gently zooms into what matters."],
  [6.6, 9.8, "连续的点击会合并成一次运镜，焦点平滑移动", "Nearby clicks merge into one smooth camera move."],
  [9.8, 13.2, "背景、边距、圆角与阴影，都能存成场景预设", "Backgrounds, padding, corners and shadows become presets."],
  [13.2, 16.8, "在时间线上按 S 切开，按 D 删除口误", "Split with S, cut mistakes with D."],
  [16.8, 20.4, "字幕支持中英双语，也能导入和导出 SRT", "Bilingual captions, with SRT import and export."],
  [20.4, 24.2, "竖屏、方形、超宽画布，一键切换发布尺寸", "Switch to vertical, square or ultrawide in one click."],
  [24.2, 28.0, "最后按 Ctrl + E 导出 MP4 或 M4A", "Export MP4 or M4A when you're ready."],
  [28.0, 32.5, "星幕不会替你做决定，它只让每个镜头更从容", "StarVeil never decides for you — it just makes every shot calmer."],
  [32.5, 38.0, "现在，按下录制，记录你的下一段作品", "Now hit record and capture your next story."],
];

export const DEMO_PROJECT: Project = createProject({
  id: "demo-starveil-guide",
  name: "星幕 · 三分钟上手",
  asset: {
    file: "demo.webm",
    width: 1920,
    height: 1080,
    duration: 42,
    fps: 30,
    hasAudio: true,
  },
  clicks: clickDefs.map(([t, x, y, button]) => ({
    id: newId("clk"),
    t,
    x,
    y,
    button,
    enabled: true,
  })),
  captions: captionDefs.map(([start, end, text, text2]) => ({
    id: newId("cap"),
    start,
    end,
    text,
    text2,
  })),
  titles: [
    buildTitleFromPreset("tag", "ttl_demo_tag", 0.6, 42, "星幕小课堂"),
    buildTitleFromPreset("quote", "ttl_demo_quote", 38.4, 42, "把下一段故事，录成星幕"),
  ],
  markers: [
    { id: newId("mk"), t: 6.6, label: "自动运镜" },
    { id: newId("mk"), t: 13.2, label: "剪辑口误" },
    { id: newId("mk"), t: 16.8, label: "双语字幕" },
    { id: newId("mk"), t: 24.2, label: "导出" },
  ],
  createdAt: new Date(Date.now() - 1000 * 60 * 60 * 3).toISOString(),
  updatedAt: new Date(Date.now() - 1000 * 60 * 30).toISOString(),
});

export const DEMO_SOURCES = {
  monitors: [
    { index: 1, name: "显示器 1", device: "\\\\.\\DISPLAY1", width: 2560, height: 1440, x: 0, y: 0, primary: true },
    { index: 2, name: "显示器 2", device: "\\\\.\\DISPLAY2", width: 1920, height: 1080, x: 2560, y: 0, primary: false },
  ],
  windows: [
    { hwnd: 1001, title: "Aurora 笔记 — 工作台", process: "Aurora.exe", width: 1440, height: 900 },
    { hwnd: 1002, title: "星幕 · 三分钟上手 — 浏览器", process: "msedge.exe", width: 1600, height: 1000 },
    { hwnd: 1003, title: "终端 — powershell", process: "WindowsTerminal.exe", width: 1100, height: 700 },
    { hwnd: 1004, title: "设计稿 · 星幕 0.1", process: "Figma.exe", width: 1512, height: 982 },
  ],
};