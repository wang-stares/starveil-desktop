import { describe, expect, it } from "vitest";
import { createProject } from "../scene";
import { defaultSegment } from "../timeline";
import { buildTitleFromPreset } from "../titles";
import { filterAndSortProjects, copyProjectName } from "../projectTools";
import { replaceCaptionText, shiftCaptions, duplicateStartAfter } from "../captionTools";
import { snapCandidates, snapMoveStart, snapTime } from "../snap";
import { findRelease, parseChangelog, splitReleaseItem, RELEASES } from "../announcements";
import { APP_VERSION } from "../version";
import type { Project } from "../types";

function makeProject(overrides: Partial<Project> = {}): Project {
  return createProject({
    asset: { file: "a.mp4", width: 1920, height: 1080, duration: 20, fps: 30, hasAudio: true },
    segments: [defaultSegment("s1", 0, 10), defaultSegment("s2", 10, 20)],
    captions: [
      { id: "c1", start: 1, end: 3, text: "Hello 世界", text2: "Hello world" },
      { id: "c2", start: 4, end: 6, text: "只有中文", text2: "" },
    ],
    markers: [{ id: "m1", t: 8, label: "标记" }],
    titles: [buildTitleFromPreset("hero", "t1", 2, 20)],
    ...overrides,
  });
}

describe("projectTools", () => {
  it("按名称过滤并支持四种排序", () => {
    const base = makeProject({ id: "p1", name: "旅行 记录" });
    const p2 = { ...base, id: "p2", name: "课程", updatedAt: "2026-01-03T00:00:00.000Z", createdAt: "2026-01-01T00:00:00.000Z" };
    const p3 = { ...base, id: "p3", name: "Alpha", updatedAt: "2026-01-02T00:00:00.000Z", createdAt: "2026-01-03T00:00:00.000Z" };
    const p1 = { ...base, updatedAt: "2026-01-01T00:00:00.000Z", createdAt: "2026-01-02T00:00:00.000Z" };
    const list = [p1, p2, p3];
    expect(filterAndSortProjects(list, "旅行", "recent").map((p) => p.id)).toEqual(["p1"]);
    expect(filterAndSortProjects(list, "  旅行 ", "recent")).toHaveLength(1);
    expect(filterAndSortProjects(list, "", "recent").map((p) => p.id)).toEqual(["p2", "p3", "p1"]);
    expect(filterAndSortProjects(list, "", "created").map((p) => p.id)).toEqual(["p3", "p1", "p2"]);
    expect(filterAndSortProjects(list, "", "name").map((p) => p.id)).toEqual(["p2", "p1", "p3"]);
    expect(filterAndSortProjects(list, "不存在", "recent")).toEqual([]);
  });

  it("按时间线时长排序并把原数组保留不变", () => {
    const short = makeProject({ id: "short" });
    const long = makeProject({ id: "long" });
    long.segments.push(defaultSegment("s3", 0, 5));
    const list = [short, long];
    expect(filterAndSortProjects(list, "", "longest").map((p) => p.id)).toEqual(["long", "short"]);
    expect(list.map((p) => p.id)).toEqual(["short", "long"]);
  });

  it("复制工程名截断到 28 个字并追加副本", () => {
    expect(copyProjectName("测试工程")).toBe("测试工程 副本");
    expect(copyProjectName("   ")).toBe("未命名工程 副本");
    expect(Array.from(copyProjectName("一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十")).length).toBe(28 + 3);
  });
});

describe("captionTools", () => {
  it("替换文字会同时处理主字幕与双语副行并计数", () => {
    const project = makeProject();
    const res = replaceCaptionText(project.captions, "Hello", "Hi");
    expect(res.count).toBe(2);
    expect(res.captions[0].text).toBe("Hi 世界");
    expect(res.captions[0].text2).toBe("Hi world");
    expect(res.captions[1]).toBe(project.captions[1]);
    expect(replaceCaptionText(project.captions, "", "x").count).toBe(0);
    expect(replaceCaptionText(project.captions, "不存在", "x").count).toBe(0);
  });

  it("整体时间平移保持时长并限制在时间线范围", () => {
    const caps = [
      { id: "a", start: 0.5, end: 2.5, text: "一" },
      { id: "b", start: 8, end: 9.5, text: "二" },
    ];
    const right = shiftCaptions(caps, 1, 10);
    expect(right.changed).toBe(true);
    expect(right.captions[0].start).toBeCloseTo(1.5);
    expect(right.captions[0].end).toBeCloseTo(3.5);
    expect(right.captions[1].start).toBeCloseTo(8.5);
    expect(right.captions[1].end).toBeCloseTo(10);

    const left = shiftCaptions(right.captions, -2, 10);
    expect(left.captions[0].start).toBe(0);
    expect(left.captions[0].end).toBeCloseTo(2);
    expect(left.captions[1].start).toBeCloseTo(6.5);
    expect(left.captions[1].end).toBeCloseTo(8);

    const pinned = shiftCaptions([{ id: "z", start: 0, end: 1, text: "" }], -1, 10);
    expect(pinned.changed).toBe(false);
  });

  it("复制条目顺延到原条目之后，末尾放不下则收回时间线内", () => {
    expect(duplicateStartAfter(1, 3, 10, 0.1)).toBe(3);
    expect(duplicateStartAfter(7, 10, 10, 0.1)).toBe(7);
    expect(duplicateStartAfter(0, 10, 10, 0.1)).toBe(0);
  });
});

describe("snap", () => {
  it("吸附最近候选点，超出容差保持不变", () => {
    expect(snapTime(4.96, [0, 5, 8], 0.1)).toBe(5);
    expect(snapTime(4.5, [0, 5, 8], 0.1)).toBe(4.5);
    expect(snapTime(7.93, [5, 8], 0.1)).toBe(8);
  });

  it("收集时间线边界并排除正在拖动的条目", () => {
    const project = makeProject();
    const all = snapCandidates(project, 3.5);
    expect(all).toEqual(expect.arrayContaining([0, 20, 3.5, 8, 1, 3, 4, 6, 2, 5.2]));
    const noCap = snapCandidates(project, 0, { kind: "caption", id: "c1" });
    expect(noCap).not.toContain(1);
    expect(noCap).not.toContain(3);
    expect(noCap).toContain(4);
    const noTitle = snapCandidates(project, 0, { kind: "title", id: "t1" });
    expect(noTitle).not.toContain(5.2);
    expect(noTitle).toContain(1);
  });

  it("整体拖动同时考虑起点与终点吸附", () => {
    // 长 2s 的条目放在 6.95 时终点 8.95 靠近 9，优先吸附终点
    expect(snapMoveStart(6.95, 2, [0, 9, 20], 0.1)).toBeCloseTo(7);
    expect(snapMoveStart(1.02, 2, [0, 1, 20], 0.1)).toBe(1);
    expect(snapMoveStart(10, 2, [0, 1, 20], 0.1)).toBe(10);
  });
});

describe("announcements", () => {
  it("解析版本、分节与条目，并忽略无关内容", () => {
    const md = `# 更新公告

## v0.21.0 · 回归旧界面

### 新增

- **搜索排序：** 按名称过滤项目。
- **复制工程：** 完整复制素材。

### 修复

- **弹窗：** 修正遮挡。

## v0.20.0 · 创作效率

### 优化

- 一些优化
`;
    const list = parseChangelog(md);
    expect(list).toHaveLength(2);
    expect(list[0]).toMatchObject({ version: "0.21.0", title: "回归旧界面" });
    expect(list[0].sections).toHaveLength(2);
    expect(list[0].sections[0].items[0]).toContain("搜索排序");
    expect(list[1].version).toBe("0.20.0");
    expect(splitReleaseItem("**标题：** 正文内容")).toEqual({ lead: "标题：", body: "正文内容" });
    expect(splitReleaseItem("普通条目")).toEqual({ lead: "", body: "普通条目" });
  });

  it("仓库 CHANGELOG 中能查到当前版本号", () => {
    expect(RELEASES.length).toBeGreaterThan(0);
    expect(findRelease(APP_VERSION)).not.toBeNull();
  });
});
