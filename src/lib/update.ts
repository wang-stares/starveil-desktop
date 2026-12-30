import type { ProbeResult, UpdateSource } from "./types";

/** 把字节数格式化为易读文本（1024 进制）。 */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value >= 100 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
}

/** 下载速度文本，bps 为字节/秒。 */
export function formatSpeed(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return "—";
  return `${formatBytes(bps)}/s`;
}

export function progressPercent(downloaded: number, total: number): number {
  if (!Number.isFinite(downloaded) || !Number.isFinite(total) || total <= 0) return 0;
  return Math.max(0, Math.min(100, Math.round((downloaded / total) * 100)));
}

/** 把 GitHub Release 的 Markdown 正文整理成适合弹窗显示的纯文本。 */
export function cleanReleaseNotes(markdown: string): string {
  if (!markdown) return "";
  let text = markdown.replace(/\r\n/g, "\n");
  text = text.replace(/<!--[\s\S]*?-->/g, "");
  text = text.replace(/<br\s*\/?>/gi, "\n");
  text = text.replace(/!\[[^\]]*]\([^)]*\)/g, "");
  text = text.replace(/\[([^\]]+)]\([^)]*\)/g, "$1");
  text = text.replace(/^#{1,6}[ \t]*/gm, "");
  text = text.replace(/^[ \t]*[-*][ \t]+/gm, "• ");
  text = text.replace(/^[ \t]*>[ \t]?/gm, "");
  text = text.replace(/`([^`]*)`/g, "$1");
  text = text.replace(/\*\*([^*]+)\*\*/g, "$1");
  text = text.replace(/__([^_]+)__/g, "$1");
  text = text.replace(/\n{3,}/g, "\n\n");
  return text.trim().slice(0, 5000);
}

/** 把 ISO 发布时间格式化为中文日期。 */
export function formatReleaseDate(iso: string): string {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return `${date.getFullYear()}年${date.getMonth() + 1}月${date.getDate()}日`;
}

export function sortProbes(probes: ProbeResult[]): ProbeResult[] {
  return [...probes].sort((a, b) => {
    if (a.ok !== b.ok) return a.ok ? -1 : 1;
    return b.speedBps - a.speedBps;
  });
}

export function upsertProbe(list: ProbeResult[], next: ProbeResult): ProbeResult[] {
  const without = list.filter((p) => p.id !== next.id);
  return sortProbes([...without, next]);
}

/** 测速完成后按速度排序，只保留可用的下载源。 */
export function pickRankedSources(sources: UpdateSource[], probes: ProbeResult[]): UpdateSource[] {
  const byId = new Map(probes.filter((p) => p.ok).map((p) => [p.id, p]));
  return sources
    .filter((s) => byId.has(s.id))
    .sort((a, b) => (byId.get(b.id)?.speedBps ?? 0) - (byId.get(a.id)?.speedBps ?? 0));
}

/** 列表中按“可用且更快优先、失败在后、待测速居中”的顺序展示。 */
export function orderSourceRows(
  sources: UpdateSource[],
  probes: ProbeResult[],
): { source: UpdateSource; probe: ProbeResult | null }[] {
  const map = new Map(probes.map((p) => [p.id, p]));
  const weight = (p: ProbeResult | null) => (p == null ? 1 : p.ok ? 0 : 2);
  return sources
    .map((source) => ({ source, probe: map.get(source.id) ?? null }))
    .sort((a, b) => {
      const wa = weight(a.probe);
      const wb = weight(b.probe);
      if (wa !== wb) return wa - wb;
      return (b.probe?.speedBps ?? 0) - (a.probe?.speedBps ?? 0);
    });
}