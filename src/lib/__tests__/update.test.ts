import { describe, expect, it } from "vitest";
import {
  cleanReleaseNotes,
  formatBytes,
  formatReleaseDate,
  formatSpeed,
  progressPercent,
  updateRetryDelay,
  MAX_UPDATE_AUTO_RETRIES,
  updateBrowserFallbackUrl,
  updateCdnSourceUrl,
  DEFAULT_RELEASES_URL,
} from "../update";

describe("update helpers", () => {
  it("formats bytes and speeds", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(55_353_202)).toBe("52.8 MB");
    expect(formatBytes(1024 ** 3)).toBe("1.0 GB");
    expect(formatSpeed(0)).toBe("—");
    expect(formatSpeed(12.4 * 1024 * 1024)).toBe("12.4 MB/s");
  });

  it("calculates progress percent safely", () => {
    expect(progressPercent(0, 100)).toBe(0);
    expect(progressPercent(50, 100)).toBe(50);
    expect(progressPercent(200, 100)).toBe(100);
    expect(progressPercent(10, 0)).toBe(0);
    expect(progressPercent(Number.NaN, 100)).toBe(0);
  });

  it("cleans release markdown into readable plain text", () => {
    const notes = "## 新功能\n- **自动更新**与分块断点续传\n[详情](https://example.com)\n![截图](a.png)\n\n\n\n> 提示 `Ctrl+U`";
    expect(cleanReleaseNotes(notes)).toBe("新功能\n• 自动更新与分块断点续传\n详情\n\n提示 Ctrl+U");
    expect(cleanReleaseNotes("")).toBe("");
  });

  it("backs off update auto-retries", () => {
    expect(MAX_UPDATE_AUTO_RETRIES).toBeGreaterThanOrEqual(8);
    expect(updateRetryDelay(1)).toBe(3_000);
    expect(updateRetryDelay(2)).toBe(6_000);
    expect(updateRetryDelay(3)).toBe(12_000);
    expect(updateRetryDelay(4)).toBe(24_000);
    expect(updateRetryDelay(5)).toBe(30_000);
    expect(updateRetryDelay(20)).toBe(30_000);
  });


  it("prefers the CDN mirror for the browser fallback", () => {
    const sources = [
      { id: "github-direct", label: "GitHub 官方直连", url: "https://github.com/a/b.exe" },
      { id: "starveil-cdn", label: "星幕 CDN 加速线路", url: "https://aka.doubaocdn.com/s/abc123" },
    ];
    expect(updateCdnSourceUrl({ sources })).toBe("https://aka.doubaocdn.com/s/abc123");
    expect(updateBrowserFallbackUrl({ releaseUrl: "https://github.com/releases", sources })).toBe(
      "https://aka.doubaocdn.com/s/abc123",
    );
    expect(updateBrowserFallbackUrl({ releaseUrl: "https://github.com/releases", sources: [] })).toBe(
      "https://github.com/releases",
    );
    expect(updateBrowserFallbackUrl(null)).toBe(DEFAULT_RELEASES_URL);
    expect(updateCdnSourceUrl({ sources: [{ id: "x", label: "x", url: "https://evil.example.com/x.exe" }] })).toBeNull();
  });

  it("formats release dates", () => {
    expect(formatReleaseDate("2026-12-30T10:00:00Z")).toMatch(/2026年12月3[01]日/);
    expect(formatReleaseDate("")).toBe("");
    expect(formatReleaseDate("bad-date")).toBe("");
  });
});
