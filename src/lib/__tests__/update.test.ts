import { describe, expect, it } from "vitest";
import {
  cleanReleaseNotes,
  formatBytes,
  formatReleaseDate,
  formatSpeed,
  orderSourceRows,
  pickRankedSources,
  progressPercent,
  sortProbes,
  upsertProbe,
} from "../update";
import type { ProbeResult, UpdateSource } from "../types";

const sources: UpdateSource[] = [
  { id: "github-direct", label: "GitHub 官方直连", url: "https://github.com/a.exe" },
  { id: "ghproxy-net", label: "ghproxy.net 镜像", url: "https://ghproxy.net/https://github.com/a.exe" },
  { id: "gh-proxy-com", label: "gh-proxy.com 镜像", url: "https://gh-proxy.com/https://github.com/a.exe" },
];

function probe(id: string, ok: boolean, speedBps: number, latencyMs = 100): ProbeResult {
  return { id, label: id, url: `https://example.com/${id}`, ok, speedBps, latencyMs, error: ok ? null : "失败" };
}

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
    const notes = "## 新功能\n- **自动更新**与多源测速\n[详情](https://example.com)\n![截图](a.png)\n\n\n\n> 提示 `Ctrl+U`";
    expect(cleanReleaseNotes(notes)).toBe("新功能\n• 自动更新与多源测速\n详情\n\n提示 Ctrl+U");
    expect(cleanReleaseNotes("")).toBe("");
  });

  it("formats release dates", () => {
    expect(formatReleaseDate("2026-12-30T10:00:00Z")).toMatch(/2026年12月3[01]日/);
    expect(formatReleaseDate("")).toBe("");
    expect(formatReleaseDate("bad-date")).toBe("");
  });

  it("sorts probes by availability then speed and upserts by id", () => {
    const list = [probe("slow", true, 100), probe("failed", false, 9999), probe("fast", true, 900)];
    expect(sortProbes(list).map((p) => p.id)).toEqual(["fast", "slow", "failed"]);
    const merged = upsertProbe(list, probe("slow", true, 5000));
    expect(merged.map((p) => p.id)).toEqual(["slow", "fast", "failed"]);
    expect(merged[0].speedBps).toBe(5000);
  });

  it("picks only successful sources ranked by speed", () => {
    const probes = [probe("gh-proxy-com", true, 300), probe("github-direct", false, 0), probe("ghproxy-net", true, 900)];
    expect(pickRankedSources(sources, probes).map((s) => s.id)).toEqual(["ghproxy-net", "gh-proxy-com"]);
    expect(pickRankedSources(sources, [])).toEqual([]);
  });

  it("orders source rows as ok → pending → failed", () => {
    const probes = [probe("ghproxy-net", false, 0), probe("github-direct", true, 200)];
    expect(orderSourceRows(sources, probes).map((r) => r.source.id)).toEqual(["github-direct", "gh-proxy-com", "ghproxy-net"]);
  });
});