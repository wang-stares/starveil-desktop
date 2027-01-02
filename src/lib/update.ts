import type { UpdateInfo } from "./types";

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

/** 下载因网络波动失败后的自动重试上限与退避间隔：3s、6s、12s、24s，之后每 30s 一次。 */
export const MAX_UPDATE_AUTO_RETRIES = 10;

export function updateRetryDelay(attempt: number): number {
  const exp = Math.max(0, attempt - 1);
  return Math.min(30_000, 3_000 * 2 ** Math.min(exp, 4));
}

/** 默认的 GitHub Releases 页面：所有兜底都不可用时仍可让用户用浏览器打开发布页。 */
export const DEFAULT_RELEASES_URL = "https://github.com/wang-stares/starveil-desktop/releases";

const CDN_FALLBACK_PREFIX = "https://aka.doubaocdn.com/s/";

/** 找到发布时声明的星幕 CDN 镜像地址（若存在）。 */
export function updateCdnSourceUrl(info: Pick<UpdateInfo, "sources"> | null | undefined): string | null {
  const source = info?.sources?.find(
    (s) => s.id.startsWith("starveil-cdn") || s.url.startsWith(CDN_FALLBACK_PREFIX),
  );
  return source?.url ?? null;
}

/** 浏览器下载兜底：优先直接打开 CDN 镜像里的安装包；没有 CDN 时打开发布页。 */
export function updateBrowserFallbackUrl(
  info: Pick<UpdateInfo, "releaseUrl" | "sources"> | null | undefined,
): string {
  if (updateCdnSourceUrl(info)) return updateCdnSourceUrl(info)!;
  if (info?.releaseUrl?.startsWith("https://")) return info.releaseUrl;
  return DEFAULT_RELEASES_URL;
}
