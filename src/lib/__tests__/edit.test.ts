import { describe, expect, it } from "vitest";
import { createProject } from "../scene";
import { defaultSegment } from "../timeline";
import {
  deleteSegment,
  insertTimelineGap,
  moveCaption,
  normalizeProject,
  removeTimelineRange,
  splitProjectAt,
  trimSegmentAt,
} from "../edit";
import type { Project } from "../types";
import { appendAssetToProject, projectAssets } from "../assets";

function project(overrides: Partial<Project> = {}): Project {
  return createProject({
    asset: { file: "demo.mp4", width: 1920, height: 1080, duration: 12, fps: 30, hasAudio: true },
    segments: [
      defaultSegment("s1", 2, 5),
      defaultSegment("s2", 8, 10),
    ],
    captions: [
      { id: "c1", start: 0.5, end: 1.5, text: "第一句", text2: "" },
      { id: "c2", start: 2.5, end: 3.5, text: "第二句", text2: "" },
      { id: "c3", start: 4.2, end: 4.9, text: "跨段", text2: "" },
    ],
    markers: [
      { id: "m1", t: 0.5, label: "a" },
      { id: "m2", t: 2.0, label: "b" },
      { id: "m3", t: 4.0, label: "c" },
    ],
    ...overrides,
  });
}

const cap = (p: Project, id: string) => p.captions.find((c) => c.id === id);
const mark = (p: Project, id: string) => p.markers.find((m) => m.id === id);

describe("splitProjectAt", () => {
  it("splits the segment at the playhead's source time", () => {
    const p = project();
    // 成片 1.0s → 第一段源时间 3.0s
    const next = splitProjectAt(p, 1)!;
    expect(next.segments).toHaveLength(3);
    expect(next.segments[0]).toMatchObject(defaultSegment("s1", 2, 3));
    expect(next.segments[1]).toMatchObject({ start: 3, end: 5 });
    expect(next.segments[2].id).toBe("s2");
    expect(next.segments.reduce((sum, s) => sum + s.end - s.start, 0)).toBe(5);
  });

  it("refuses to split right at a segment edge", () => {
    expect(splitProjectAt(project(), 0)).toBeNull();
    expect(splitProjectAt(project(), 3.0)).toBeNull();
    expect(splitProjectAt(project(), 5.0)).toBeNull();
  });
});

describe("deleteSegment", () => {
  it("removes the segment and ripples captions and markers", () => {
    const p = project();
    const next = deleteSegment(p, "s1");
    expect(next.segments.map((s) => s.id)).toEqual(["s2"]);
    // 第二段原本在成片 3s 处，删掉 3s 后回到 0s
    expect(cap(next, "c3")!.start).toBeCloseTo(1.2, 6);
    expect(cap(next, "c3")!.end).toBeCloseTo(1.9, 6);
    expect(next.markers.map((m) => m.id)).toEqual(["m3"]);
    expect(mark(next, "m3")!.t).toBeCloseTo(1.0, 6);
    // c1 完全在第一段里 → 随片段删掉；c2 跨过片段尾部与第二段开头，保留后半截 [0,0.5]
    expect(cap(next, "c1")).toBeUndefined();
    expect(cap(next, "c2")!.start).toBeCloseTo(0, 6);
    expect(cap(next, "c2")!.end).toBeCloseTo(0.5, 6);
  });

  it("keeps at least one segment", () => {
    const p = project({ segments: [defaultSegment("only", 0, 2)] });
    expect(deleteSegment(p, "only")).toBe(p);
  });
});

describe("trimSegmentAt ripples timeline items", () => {
  it("trimming the head of a segment shifts later captions earlier", () => {
    const p = project();
    // 把 s1 的片头从源 2s 修到源 3s（成片 1s 处）
    const next = trimSegmentAt(p, "s1", "left", 1);
    expect(next.segments[0]).toMatchObject({ start: 3, end: 5 });
    // c1 [0.5,1.5] 跨过剪切点 0..1 → 裁成 [0,0.5]
    expect(cap(next, "c1")!.start).toBeCloseTo(0, 6);
    expect(cap(next, "c1")!.end).toBeCloseTo(0.5, 6);
    // c2（2.5..3.5）在切掉的区间 [0,1) 之外 → 前移 1s
    expect(cap(next, "c2")!.start).toBeCloseTo(1.5, 6);
    expect(cap(next, "c2")!.end).toBeCloseTo(2.5, 6);
    // c3 在后面的片段里，整体前移 1s
    expect(cap(next, "c3")!.start).toBeCloseTo(3.2, 6);
    expect(cap(next, "c3")!.end).toBeCloseTo(3.9, 6);
    expect(mark(next, "m1")).toBeUndefined();
    expect(mark(next, "m2")!.t).toBeCloseTo(1.0, 6);
    expect(mark(next, "m3")!.t).toBeCloseTo(3.0, 6);
  });

  it("trimming the tail cuts captions inside and shifts later items", () => {
    const p = project();
    // 把 s1 的片尾修到成片 2s（源 4s）：被切掉的是成片时间 [2,3)
    const next = trimSegmentAt(p, "s1", "right", 2);
    expect(next.segments[0]).toMatchObject({ start: 2, end: 4 });
    expect(cap(next, "c1")).toMatchObject({ start: 0.5, end: 1.5 });
    // c2 [2.5,3.5] 的后半截 3..3.5 保留，前移 1s → [2,2.5]
    expect(cap(next, "c2")!.start).toBeCloseTo(2.0, 6);
    expect(cap(next, "c2")!.end).toBeCloseTo(2.5, 6);
    // c3 在后面的 s2 里，整体前移 1s
    expect(cap(next, "c3")!.start).toBeCloseTo(3.2, 6);
    expect(cap(next, "c3")!.end).toBeCloseTo(3.9, 6);
    // m2 落在被裁掉的 [2,3) 里随之移除；m3 在后面的 s2 里，4 → 3
    expect(mark(next, "m2")).toBeUndefined();
    expect(mark(next, "m3")!.t).toBeCloseTo(3.0, 6);
    expect(mark(next, "m1")!.t).toBeCloseTo(0.5, 6);
  });

  it("truncates a caption that straddles the new tail boundary", () => {
    const p = project({
      segments: [defaultSegment("s1", 0, 5)],
      captions: [{ id: "x", start: 4.0, end: 4.8, text: "跨尾", text2: "" }],
      markers: [],
    });
    // 片尾从 5s 收到 4.5s：字幕 [4.0,4.8] 的 4.5..4.8 被切掉 → 保留 [4.0,4.5]
    const next = trimSegmentAt(p, "s1", "right", 4.5);
    expect(cap(next, "x")!.start).toBeCloseTo(4.0, 6);
    expect(cap(next, "x")!.end).toBeCloseTo(4.5, 6);
  });

  it("drops a caption fully inside the trimmed tail", () => {
    const p = project({
      segments: [defaultSegment("s1", 0, 5)],
      captions: [{ id: "gone", start: 4.2, end: 4.8, text: "被切", text2: "" }],
      markers: [{ id: "mg", t: 4.6, label: "" }],
    });
    const next = trimSegmentAt(p, "s1", "right", 4.0);
    expect(cap(next, "gone")).toBeUndefined();
    expect(mark(next, "mg")).toBeUndefined();
  });

  it("extending a trimmed head inserts a gap and pushes later items right", () => {
    const p = project();
    // 把 s1 的左边手柄拖到成片 -0.5s 处 → 源起点从 2s 扩到 1.5s，插入 0.5s
    const next = trimSegmentAt(p, "s1", "left", -0.5);
    expect(next.segments[0].start).toBeCloseTo(1.5, 6);
    expect(next.segments[0].end).toBe(5);
    // 所有字幕 / 标记都在插入点 0 之后，整体顺延 0.5s
    expect(cap(next, "c1")!.start).toBeCloseTo(1.0, 6);
    expect(cap(next, "c2")!.start).toBeCloseTo(3.0, 6);
    expect(mark(next, "m1")!.t).toBeCloseTo(1.0, 6);
    expect(mark(next, "m2")!.t).toBeCloseTo(2.5, 6);
  });

  it("extending a trimmed tail shifts later items right", () => {
    const p = project();
    // 把 s1 的右边手柄拖到成片 3.5s 处 → 源终点从 5s 扩到 5.5s
    const next = trimSegmentAt(p, "s1", "right", 3.5);
    expect(next.segments[0].end).toBeCloseTo(5.5, 6);
    expect(next.segments[1].start).toBe(8);
    // 原本在后面的 s2 字幕顺延 0.5s
    expect(cap(next, "c3")!.start).toBeCloseTo(4.7, 6);
    expect(mark(next, "m3")!.t).toBeCloseTo(4.5, 6);
  });

  it("never shrinks a segment below 0.35s", () => {
    const p = project();
    const next = trimSegmentAt(p, "s1", "left", 10);
    expect(next.segments[0].end - next.segments[0].start).toBeCloseTo(0.35, 5);
    const next2 = trimSegmentAt(p, "s1", "right", 0);
    expect(next2.segments[0].end - next2.segments[0].start).toBeCloseTo(0.35, 5);
  });

  it("ignores no-op trims", () => {
    const p = project();
    expect(trimSegmentAt(p, "s1", "left", 0)).toBe(p);
    expect(trimSegmentAt(p, "s1", "right", 3)).toBe(p);
    expect(trimSegmentAt(p, "missing", "left", 1)).toBe(p);
  });
});

describe("ripple helpers", () => {
  it("removeTimelineRange truncates crossing captions and shifts/drops markers", () => {
    const p = project();
    const r = removeTimelineRange(p, 1.0, 2.0);
    expect(r.captions.find((c) => c.id === "c1")).toMatchObject({ start: 0.5, end: 1.0 });
    expect(r.captions.find((c) => c.id === "c2")).toMatchObject({ start: 1.5, end: 2.5 });
    expect(r.markers.find((m) => m.id === "m1")!.t).toBeCloseTo(0.5, 6);
    expect(r.markers.find((m) => m.id === "m2")!.t).toBeCloseTo(1.0, 6);
    expect(r.markers.find((m) => m.id === "m3")!.t).toBeCloseTo(3.0, 6);
  });

  it("insertTimelineGap stretches a caption that spans the insert point", () => {
    const p = project();
    const r = insertTimelineGap(p, 3.0, 1.0);
    expect(r.captions.find((c) => c.id === "c2")).toMatchObject({ start: 2.5, end: 4.5 });
    expect(r.captions.find((c) => c.id === "c3")!.start).toBeCloseTo(5.2, 6);
    expect(r.markers.find((m) => m.id === "m2")).toMatchObject({ t: 2.0 });
    expect(r.markers.find((m) => m.id === "m3")).toMatchObject({ t: 5.0 });
  });
});

describe("moveCaption", () => {
  it("moves a caption while preserving duration and clamping to bounds", () => {
    const p = project();
    const moved = moveCaption(p, "c1", "move", 0.5, 1.5, 10, 5);
    expect(cap(moved, "c1")).toMatchObject({ start: 4, end: 5 });
    const back = moveCaption(p, "c1", "move", 0.5, 1.5, -10, 5);
    expect(cap(back, "c1")).toMatchObject({ start: 0, end: 1 });
  });

  it("resizes both edges with a 0.2s minimum", () => {
    const p = project();
    const left = moveCaption(p, "c2", "left", 2.5, 3.5, 5, 5);
    expect(cap(left, "c2")!.start).toBeCloseTo(3.3, 6);
    expect(cap(left, "c2")!.end).toBeCloseTo(3.5, 6);
    const right = moveCaption(p, "c2", "right", 2.5, 3.5, -5, 5);
    expect(cap(right, "c2")!.start).toBeCloseTo(2.5, 6);
    expect(cap(right, "c2")!.end).toBeCloseTo(2.7, 6);
  });

  it("does not touch other captions", () => {
    const p = project();
    const next = moveCaption(p, "c2", "move", 2.5, 3.5, 0.4, 5);
    expect(cap(next, "c1")).toEqual(cap(p, "c1"));
    expect(cap(next, "c3")).toEqual(cap(p, "c3"));
  });
});

describe("normalizeProject", () => {
  it("fills missing scene & zoom fields with defaults and clamps times", () => {
    const p = project({
      scene: { ratio: "16:9" } as Project["scene"],
      zoom: { scale: 2 } as Project["zoom"],
      captions: [{ id: "bad", start: 6, end: 4, text: "x", text2: "" }],
    });
    const n = normalizeProject(p);
    expect(n.scene.bgFrom).toBe("#22397D");
    expect(n.scene.captionBottom).toBe(88.5);
    expect(n.zoom.enabled).toBe(true);
    expect(n.zoom.easing).toBe("silky");
    expect(n.scene.frame).toBe("none");
    expect(n.scene.bgImage).toBe("");
    expect(n.scene.vignette).toBe(0);
    expect(n.audioMute).toBe(false);
    // 反转 / 零长度的字幕会被丢弃
    expect(n.captions).toHaveLength(0);
  });

  it("多素材工程按各自素材时长裁剪，追加素材自动接在时间线末尾", () => {
    const first = { file: "a.mp4", width: 1920, height: 1080, duration: 2, fps: 30, hasAudio: true };
    const second = { file: "b.mp4", width: 1920, height: 1080, duration: 5, fps: 30, hasAudio: false };
    const p = createProject({
      asset: first,
      assets: [first, second],
      segments: [defaultSegment("s1", 0, 2, 0), defaultSegment("s2", 0, 5, 1)],
    });
    const n = normalizeProject({
      ...p,
      segments: [defaultSegment("s1", 0, 9, 0), defaultSegment("s2", -1, 20, 1)], // 超出各自时长的旧数据
    });
    expect(n.assets).toEqual([first, second]);
    expect(n.segments[0].end).toBeCloseTo(2, 6);
    expect(n.segments[1].end).toBeCloseTo(5, 6);
    // 第二段尾超过素材 B 的 5s 时，只夹到 5s，不会用主素材时长
    const trimmed = trimSegmentAt(
      normalizeProject({ ...n, segments: [defaultSegment("s1", 0, 2, 0), defaultSegment("s2", 2, 4, 1)] }),
      "s2",
      "right",
      99
    );
    expect(trimmed.segments[1].end).toBeCloseTo(5, 6);

    const third = { file: "c.mp4", width: 1920, height: 1080, duration: 3, fps: 30, hasAudio: true };
    const appended = appendAssetToProject(n, third);
    expect(projectAssets(appended.project).map((a) => a.file)).toEqual(["a.mp4", "b.mp4", "c.mp4"]);
    expect(appended.project.segments).toHaveLength(3);
    expect(appended.segment.assetIndex).toBe(2);
    expect(appended.project.asset.file).toBe("a.mp4");
  });

});
