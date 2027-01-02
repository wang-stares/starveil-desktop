import { describe, expect, it } from "vitest";
import {
  ANIMATION_MAX,
  buildTimelineLayout,
  clipOutDuration,
  clipSpeed,
  cropForAspect,
  defaultSegment,
  effectiveAnimations,
  effectiveSourceRect,
  effectiveTransitionDuration,
  animationAt,
  rotationCoverScale,
  sanitizeSegment,
  sourceToTimeline,
  timelineDuration,
  timelineHits,
  timelineToSource,
} from "../timeline";
import { deleteSegment, splitProjectAt, trimSegmentAt } from "../edit";
import { createProject } from "../scene";

const projectWith = (segments = [defaultSegment("a", 0, 4), defaultSegment("b", 6, 8)]) =>
  createProject({
    asset: { file: "v.mp4", width: 1920, height: 1080, duration: 12, fps: 30, hasAudio: true },
    segments,
    captions: [],
    markers: [],
  });

describe("timeline layout with speed and transitions", () => {
  it("speed scales the output duration independently of source length", () => {
    const a = { ...defaultSegment("a", 0, 4), speed: 2 };
    expect(clipOutDuration(a)).toBeCloseTo(2, 9);
    expect(timelineDuration({ segments: [a] })).toBeCloseTo(2, 9);
    expect(clipSpeed({ ...a, speed: 99 })).toBe(4);
    expect(clipSpeed({ ...a, speed: 0.01 })).toBe(0.25);
  });

  it("transition overlaps the previous tail and shortens the total duration", () => {
    const a = defaultSegment("a", 0, 4); // out 4s
    const b = { ...defaultSegment("b", 6, 8), transition: { type: "dissolve" as const, duration: 0.5 } };
    const layout = buildTimelineLayout([a, b]);
    expect(layout.spans[0]).toMatchObject({ start: 0, end: 4, duration: 4 });
    expect(layout.spans[1].start).toBeCloseTo(3.5, 9);
    expect(layout.spans[1].end).toBeCloseTo(5.5, 9);
    expect(layout.spans[1].transitionDuration).toBeCloseTo(0.5, 9);
    expect(layout.total).toBeCloseTo(5.5, 9);
  });

  it("clamps transition duration to half of the shorter clip and drops too-short seams", () => {
    const a = defaultSegment("a", 0, 2);
    const b = { ...defaultSegment("b", 4, 4.6), transition: { type: "push-left" as const, duration: 1.5 } };
    expect(effectiveTransitionDuration([a, b], 1)).toBeCloseTo(0.3, 9);
    const c = { ...defaultSegment("c", 4, 4.2), transition: { type: "dissolve" as const, duration: 0.5 } };
    expect(effectiveTransitionDuration([a, c], 1)).toBe(0);
  });

  it("timelineHits exposes prev and next clips during the overlap with progress", () => {
    const a = defaultSegment("a", 0, 4);
    const b = {
      ...defaultSegment("b", 6, 8),
      speed: 2,
      transition: { type: "dissolve" as const, duration: 0.5 },
    };
    const segs = [a, b];
    const before = timelineHits(segs, 3.4);
    expect(before.hits).toHaveLength(1);
    expect(before.hits[0].segmentId).toBe("a");
    expect(before.transition).toBeNull();

    const mid = timelineHits(segs, 3.75);
    expect(mid.hits.map((h) => h.segmentId)).toEqual(["a", "b"]);
    expect(mid.transition?.progress).toBeCloseTo(0.5, 9);
    // b 的源时间：6 + 0.25(成片偏移) × 2(速度) = 6.5
    expect(mid.hits[1].sourceT).toBeCloseTo(6.5, 9);
    expect(timelineToSource(segs, 3.75)?.segmentId).toBe("b");
    expect(sourceToTimeline({ segments: segs }, 6.5)).toBeCloseTo(3.75, 9);
  });
});

describe("clip animation", () => {
  it("caps enter and exit durations to 40% and their sum to 80%", () => {
    const seg = {
      ...defaultSegment("a", 0, 2),
      enter: { type: "fade" as const, duration: 5 },
      exit: { type: "zoom" as const, duration: 5 },
    };
    const { enter, exit } = effectiveAnimations(seg);
    expect(enter.duration).toBeCloseTo(0.8, 9);
    expect(exit.duration).toBeCloseTo(0.8, 9);
    expect(enter.duration + exit.duration).toBeLessThanOrEqual(2 * 0.8 + 1e-9);
  });

  it("fades in, zooms, and slides at the start / end", () => {
    const seg = {
      ...defaultSegment("a", 0, 2),
      enter: { type: "fade" as const, duration: 0.5 },
      exit: { type: "slide-right" as const, duration: 0.5 },
    };
    expect(animationAt(seg, 0, 1000, 500).alpha).toBeCloseTo(0, 9);
    const mid = animationAt(seg, 1, 1000, 500);
    expect(mid.alpha).toBeCloseTo(1, 9);
    const end = animationAt(seg, 1.85, 1000, 500);
    expect(end.dx).toBeGreaterThan(40);
    expect(end.dx).toBeLessThan(80);
    expect(ANIMATION_MAX).toBe(2);
  });
});

describe("crop and rotation helpers", () => {
  it("combines click zoom with crop in full-source coordinates", () => {
    const crop = { x: 0.25, y: 0, w: 0.5, h: 1 };
    const eff = effectiveSourceRect(crop, { x: 0.4, y: 0, w: 0.2, h: 0.2 });
    expect(eff.x).toBeGreaterThanOrEqual(0.25 - 1e-9);
    expect(eff.x + eff.w).toBeLessThanOrEqual(0.75 + 1e-9);
    expect(eff.w).toBeCloseTo(0.1, 9);
  });

  it("fits preset crop ratios around the source aspect", () => {
    const c = cropForAspect("16:9", 1);
    expect(c.w).toBeCloseTo(1, 9);
    expect(c.h).toBeCloseTo(9 / 16, 9);
    expect(c.x).toBeCloseTo(0, 9);
    expect(c.y).toBeCloseTo((1 - 9 / 16) / 2, 9);
    expect(cropForAspect("original", 1)).toEqual({ x: 0, y: 0, w: 1, h: 1 });
  });

  it("rotation cover scale grows with angle and guarantees no empty corners", () => {
    expect(rotationCoverScale(0, 1.5)).toBe(1);
    expect(rotationCoverScale(30, 16 / 9)).toBeGreaterThan(1);
  });

  it("sanitizeSegment fills defaults for projects saved before this upgrade", () => {
    const old = { id: "old", start: 1, end: 3 } as never;
    const seg = sanitizeSegment(old);
    expect(seg).toMatchObject({ id: "old", start: 1, end: 3, speed: 1, rotation: 0 });
    expect(seg.crop).toEqual({ x: 0, y: 0, w: 1, h: 1 });
    expect(seg.enter.type).toBe("none");
    expect(seg.transition.type).toBe("none");
  });
});

describe("editing clips after speed and transition changes", () => {
  it("trims at a timeline time using the clip speed", () => {
    const seg = { ...defaultSegment("a", 0, 4), speed: 2 };
    const p = projectWith([seg]);
    const next = trimSegmentAt(p, "a", "right", 1);
    expect(next.segments[0].end).toBeCloseTo(2, 9);
    expect(clipOutDuration(next.segments[0])).toBeCloseTo(1, 9);
  });

  it("refuses to split inside a transition and clears stale transition on delete", () => {
    const a = defaultSegment("a", 0, 2);
    const b = { ...defaultSegment("b", 4, 6), transition: { type: "dissolve" as const, duration: 0.5 } };
    const c = { ...defaultSegment("c", 8, 10), transition: { type: "push-left" as const, duration: 0.5 } };
    const p = projectWith([a, b, c]);
    // 1.75s 位于 a→b 的 0.5s 重叠区（1.5–2.0s）
    expect(splitProjectAt(p, 1.75)).toBeNull();
    const afterDelete = deleteSegment(p, "b");
    expect(afterDelete.segments.map((s) => s.id)).toEqual(["a", "c"]);
    expect(afterDelete.segments[1].transition.type).toBe("none");
  });

  it("sourceToTimeline 按素材下标筛选，不会把第二条素材的秒数映射到第一条", () => {
    const segs = [defaultSegment("a", 0, 5, 0), defaultSegment("b", 0, 8, 1)];
    expect(sourceToTimeline({ segments: segs }, 3, 0)).toBeCloseTo(3, 9);
    expect(sourceToTimeline({ segments: segs }, 3, 1)).toBeCloseTo(8, 9);
    expect(sourceToTimeline({ segments: segs }, 6, 0)).toBeNull();
    expect(timelineToSource(segs, 6)).toMatchObject({ assetIndex: 1, sourceT: 1 });
  });

});
