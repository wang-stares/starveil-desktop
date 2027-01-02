import { describe, expect, it } from "vitest";
import { createProject } from "../scene";
import { defaultSegment } from "../timeline";
import { deleteSegment, normalizeProject, trimSegmentAt } from "../edit";
import {
  TITLE_PRESETS,
  applyTitlePresetStyle,
  buildTitleFromPreset,
  sanitizeTitle,
  titleAnimState,
} from "../titles";
import type { TitleLayer } from "../types";

function makeTitle(overrides: Partial<TitleLayer> = {}): TitleLayer {
  return {
    ...buildTitleFromPreset("hero", "t1", 1, 10),
    ...overrides,
  };
}

describe("title presets", () => {
  it("creates a title at the playhead with a safe duration", () => {
    const t = buildTitleFromPreset("lower", "t1", 2, 10, "自定义文字");
    expect(t.id).toBe("t1");
    expect(t.text).toBe("自定义文字");
    expect(t.subtext).toBe("补充说明文字");
    expect(t.start).toBe(2);
    expect(t.end).toBeCloseTo(5.2, 6);
    expect(t.align).toBe("left");
    expect(t.enter).toBe("rise");
  });

  it("clamps near the timeline end and never exceeds total duration", () => {
    const t = buildTitleFromPreset("hero", "t1", 9.7, 10);
    expect(t.start).toBeCloseTo(9.6, 6);
    expect(t.end).toBe(10);
    expect(t.end - t.start).toBeGreaterThanOrEqual(0.4 - 1e-9);
  });

  it("applies another preset's look while keeping text and timing", () => {
    const t = makeTitle({ text: "保留我", subtext: "副标题", start: 1.2, end: 4.8 });
    const next = applyTitlePresetStyle(t, "tag");
    expect(next.text).toBe("保留我");
    expect(next.subtext).toBe("副标题");
    expect(next.start).toBe(1.2);
    expect(next.end).toBe(4.8);
    expect(next.size).toBe(TITLE_PRESETS.find((p) => p.id === "tag")!.size);
    expect(next.enter).toBe("scale");
    expect(next.bgOpacity).toBe(82);
  });
});

describe("sanitizeTitle", () => {
  it("clamps timing and style ranges, and fills invalid colors", () => {
    const raw = makeTitle({
      start: -2,
      end: 50,
      x: 180,
      y: -20,
      size: 99,
      color: "red",
      bgColor: "blue",
      bgOpacity: 140,
      animDuration: 9,
      align: "justify" as never,
      enter: "bounce" as never,
      exit: "spin" as never,
    });
    const t = sanitizeTitle(raw, 8)!;
    expect(t.start).toBe(0);
    expect(t.end).toBe(8);
    expect(t.x).toBe(100);
    expect(t.y).toBe(0);
    expect(t.size).toBe(18);
    expect(t.color).toBe("#FFFFFF");
    expect(t.bgColor).toBe("#0B1220");
    expect(t.bgOpacity).toBe(100);
    expect(t.animDuration).toBe(1.2);
    expect(t.align).toBe("center");
    expect(t.enter).toBe("rise");
    expect(t.exit).toBe("fade");
  });

  it("drops titles with no usable duration", () => {
    expect(sanitizeTitle(makeTitle({ start: 2, end: 2.02 }), 10)).toBeNull();
  });

  it("normalizeProject keeps old projects compatible and fills titles as []", () => {
    const p = createProject({ asset: { file: "a.mp4", width: 1920, height: 1080, duration: 6, fps: 30, hasAudio: false } });
    const raw = { ...p, titles: undefined } as unknown as typeof p;
    expect(normalizeProject(raw).titles).toEqual([]);
  });
});

describe("titleAnimState", () => {
  it("returns null outside the title range and while fully transparent", () => {
    const t = makeTitle({ start: 1, end: 3, enter: "fade", exit: "fade", animDuration: 0.4 });
    expect(titleAnimState(t, 0.5)).toBeNull();
    expect(titleAnimState(t, 3.2)).toBeNull();
    expect(titleAnimState(t, 1.0)).toBeNull();
  });

  it("fades in quickly and exits with an accelerating fade", () => {
    const t = makeTitle({ start: 1, end: 3, enter: "fade", exit: "fade", animDuration: 0.4 });
    expect(titleAnimState(t, 1.2)!.alpha).toBeCloseTo(0.5, 6);
    const hold = titleAnimState(t, 2)!;
    expect(hold.alpha).toBe(1);
    expect(hold.dyEm).toBe(0);
    expect(hold.scale).toBe(1);
    // 出场：剩余比例 r=0.5 → q=0.5，easeInCubic(q)=0.125，还剩 0.875
    expect(titleAnimState(t, 2.8)!.alpha).toBeCloseTo(0.875, 6);
  });

  it("rise starts lower, scales in smaller, and exits smaller", () => {
    const rise = makeTitle({ start: 1, end: 3, enter: "rise", exit: "none", animDuration: 0.4 });
    const earlyRise = titleAnimState(rise, 1.1)!;
    expect(earlyRise.dyEm).toBeGreaterThan(0);
    expect(earlyRise.alpha).toBeGreaterThan(0);
    expect(earlyRise.alpha).toBeLessThan(1);
    expect(titleAnimState(rise, 2)!.dyEm).toBe(0);

    const scale = makeTitle({ start: 1, end: 3, enter: "scale", exit: "scale", animDuration: 0.4 });
    const earlyScale = titleAnimState(scale, 1.1)!;
    expect(earlyScale.scale).toBeGreaterThan(0.86);
    expect(earlyScale.scale).toBeLessThan(1);
    expect(titleAnimState(scale, 2)!.scale).toBe(1);
    const lateScale = titleAnimState(scale, 2.9)!;
    expect(lateScale.scale).toBeLessThan(1);
    expect(lateScale.scale).toBeGreaterThanOrEqual(0.86);
  });
});

describe("timeline edits ripple titles", () => {
  it("deleteSegment drops titles in the removed segment and shifts later ones", () => {
    const p = createProject({
      asset: { file: "demo.mp4", width: 1920, height: 1080, duration: 10, fps: 30, hasAudio: false },
      segments: [defaultSegment("s1", 0, 3), defaultSegment("s2", 0, 2)],
      titles: [
        makeTitle({ id: "a", start: 0.5, end: 1.5 }),
        makeTitle({ id: "b", start: 3.5, end: 4.5 }),
      ],
    });
    const next = deleteSegment(p, "s1");
    expect(next.titles!.map((t) => t.id)).toEqual(["b"]);
    expect(next.titles![0].start).toBeCloseTo(0.5, 6);
    expect(next.titles![0].end).toBeCloseTo(1.5, 6);
  });

  it("trimming the head clamps titles that cross the cut point", () => {
    const p = createProject({
      asset: { file: "demo.mp4", width: 1920, height: 1080, duration: 10, fps: 30, hasAudio: false },
      segments: [defaultSegment("s1", 0, 6)],
      titles: [makeTitle({ id: "a", start: 0.5, end: 2.5 })],
    });
    const next = trimSegmentAt(p, "s1", "left", 1);
    expect(next.segments[0].start).toBeCloseTo(1, 6);
    expect(next.titles![0].start).toBeCloseTo(0, 6);
    expect(next.titles![0].end).toBeCloseTo(1.5, 6);
  });
});
