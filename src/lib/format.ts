import { buildTimelineLayout, defaultSegment } from "./timeline";
import type { Segment } from "./types";

export function fmtClock(sec: number) {
  const s = Math.max(0, Math.floor(sec));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
}

export function fmtTimecode(sec: number, fps = 30) {
  // 用整数厘秒取整，避免 65.24 % 1 = 0.2399999 被截成 .23 这类浮点误差
  const totalCs = Math.round(Math.max(0, sec) * 100);
  const cs = totalCs % 100;
  const totalS = Math.floor(totalCs / 100);
  const m = Math.floor(totalS / 60);
  const s = totalS % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}.${String(cs).padStart(2, "0")}`;
}

export function fmtBytes(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

export function fmtDate(iso: string) {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const now = new Date();
  const sameDay = d.toDateString() === now.toDateString();
  const pad = (x: number) => String(x).padStart(2, "0");
  if (sameDay) return `今天 ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  return `${d.getMonth() + 1} 月 ${d.getDate()} 日 ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function fmtDuration(sec: number) {
  const s = Math.max(0, Math.round(sec));
  if (s < 60) return `${s} 秒`;
  return `${Math.floor(s / 60)} 分 ${s % 60} 秒`;
}

const WIN_RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i;

/**
 * 把工程名规范成 Windows 上合法的文件名（不含扩展名）。
 * 去掉非法字符、控制字符、末尾的点和空格，避开 CON / NUL 等保留名；空名回退到 fallback。
 */
export function safeFileName(name: string, fallback = "星幕成片", maxLen = 60) {
  let s = (name ?? "").replace(/[\\/:*?"<>|\u0000-\u001f]/g, "_").trim();
  s = s.replace(/[. ]+$/g, "").trim();
  if (s.length > maxLen) s = s.slice(0, maxLen).replace(/[. ]+$/g, "");
  if (!s) s = fallback;
  if (WIN_RESERVED.test(s)) s = `_${s}`;
  return s;
}

export function estimateSize(
  project: { asset: { duration: number }; segments: { start: number; end: number }[] },
  opts: { fps: number; height: number; quality: number; format: "mp4" | "m4a"; codec?: "h264" | "hevc" }
) {
  const segments: Segment[] = project.segments.map((s, i) =>
    "id" in s ? (s as Segment) : defaultSegment(`legacy-${i}`, s.start, s.end)
  );
  const dur = buildTimelineLayout(segments).total;
  if (opts.format === "m4a") return Math.round((dur * 192000) / 8);
  const baseBitrate = opts.height >= 2160 ? 26000000 : opts.height >= 1080 ? 8200000 : 3800000;
  const q = opts.quality <= 14 ? 1.5 : opts.quality <= 18 ? 1.15 : opts.quality <= 21 ? 0.9 : 0.62;
  const fpsScale = Math.max(0.65, opts.fps / 30);
  const codecScale = opts.codec === "hevc" ? 0.62 : 1;
  return Math.round(((baseBitrate * q * fpsScale * codecScale) / 8) * dur);
}