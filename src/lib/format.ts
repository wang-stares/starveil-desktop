export function fmtClock(sec: number) {
  const s = Math.max(0, Math.floor(sec));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
}

export function fmtTimecode(sec: number, fps = 30) {
  const t = Math.max(0, sec);
  const m = Math.floor(t / 60);
  const s = Math.floor(t % 60);
  const cs = Math.floor((t % 1) * 100);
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

export function estimateSize(project: { asset: { duration: number }; segments: { start: number; end: number }[] }, opts: { fps: number; height: number; quality: number; format: "mp4" | "m4a" }) {
  const dur = project.segments.reduce((s, x) => s + (x.end - x.start), 0);
  if (opts.format === "m4a") return Math.round((dur * 192000) / 8);
  const baseBitrate = opts.height >= 2160 ? 26000000 : opts.height >= 1080 ? 8200000 : 3800000;
  const q = opts.quality <= 14 ? 1.5 : opts.quality <= 18 ? 1.15 : opts.quality <= 21 ? 0.9 : 0.62;
  const fpsScale = opts.fps > 30 ? 1.35 : 1;
  return Math.round(((baseBitrate * q * fpsScale) / 8) * dur);
}