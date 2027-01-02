import { describe, expect, it } from "vitest";
import { estimateSize, fmtBytes, fmtClock, fmtDuration, fmtTimecode, safeFileName } from "../format";

describe("time & size formatting", () => {
  it("formats clock / timecode with clamping at zero", () => {
    expect(fmtClock(0)).toBe("00:00");
    expect(fmtClock(61.4)).toBe("01:01");
    expect(fmtClock(125)).toBe("02:05");
    expect(fmtTimecode(0)).toBe("00:00.00");
    expect(fmtTimecode(65.24)).toBe("01:05.24");
    expect(fmtTimecode(-3)).toBe("00:00.00");
  });

  it("formats bytes and duration", () => {
    expect(fmtBytes(512)).toBe("512 B");
    expect(fmtBytes(1024 * 1024 * 2.5)).toBe("2.5 MB");
    expect(fmtDuration(12.3)).toBe("12 秒");
    expect(fmtDuration(125)).toBe("2 分 5 秒");
  });

  it("estimates MP4 vs M4A size", () => {
    const p = { asset: { duration: 10 }, segments: [{ start: 0, end: 4 }, { start: 5, end: 8 }] };
    const mp4 = estimateSize(p, { fps: 30, height: 1080, quality: 18, format: "mp4" });
    const m4a = estimateSize(p, { fps: 30, height: 1080, quality: 18, format: "m4a" });
    expect(mp4).toBeGreaterThan(0);
    expect(m4a).toBeGreaterThan(0);
    expect(m4a).toBeLessThan(mp4);
    const hevc = estimateSize(p, { fps: 30, height: 1080, quality: 18, format: "mp4", codec: "hevc" });
    expect(hevc).toBeLessThan(mp4);
    expect(hevc).toBeGreaterThan(0);
  });
});

describe("safeFileName", () => {
  it("replaces illegal Windows characters", () => {
    expect(safeFileName('我的/工程:1*?"<>|')).toBe("我的_工程_1______");
  });

  it("trims trailing dots and spaces", () => {
    expect(safeFileName("教程录屏...  ")).toBe("教程录屏");
  });

  it("avoids reserved Windows device names", () => {
    expect(safeFileName("CON")).toBe("_CON");
    expect(safeFileName("nul")).toBe("_nul");
    expect(safeFileName("COM1")).toBe("_COM1");
    expect(safeFileName("console")).toBe("console");
  });

  it("falls back for empty names and respects maxLen", () => {
    expect(safeFileName("   ", "星幕成片")).toBe("星幕成片");
    expect(safeFileName("a".repeat(100), "星幕成片", 20)).toHaveLength(20);
    expect(safeFileName("abc. ", "星幕成片", 4)).toBe("abc");
  });
});
