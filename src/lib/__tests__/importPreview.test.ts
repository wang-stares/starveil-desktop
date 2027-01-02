import { describe, expect, it } from "vitest";
import { defaultImportSelection, importableCandidates, selectedImportPaths, toggleImportPath } from "../importPreview";
import type { ImportVideoCandidate } from "../types";

function cand(path: string, error: string | null = null): ImportVideoCandidate {
  return {
    path,
    name: path.split("/").pop() || path,
    width: 1920,
    height: 1080,
    duration: 12,
    fps: 30,
    hasAudio: true,
    thumbPath: null,
    error,
  };
}

describe("导入预览选择", () => {
  it("默认只勾选可读取的视频", () => {
    const list = [cand("a.mp4"), cand("bad.mp4", "无法读取视频信息"), cand("b.mp4")];
    expect(importableCandidates(list).map((c) => c.path)).toEqual(["a.mp4", "b.mp4"]);
    expect([...defaultImportSelection(list)]).toEqual(["a.mp4", "b.mp4"]);
  });

  it("确认导入时保持文件列表顺序并排除失败项", () => {
    const list = [cand("a.mp4"), cand("bad.mp4", "坏了"), cand("b.mp4"), cand("a.mp4")];
    const selected = new Set(["b.mp4", "bad.mp4", "a.mp4"]);
    expect(selectedImportPaths(list, selected)).toEqual(["a.mp4", "b.mp4"]);
  });

  it("取消勾选后不再输出该路径", () => {
    const selected = toggleImportPath(new Set(["a.mp4", "b.mp4"]), "a.mp4");
    expect([...selected]).toEqual(["b.mp4"]);
    expect([...toggleImportPath(selected, "a.mp4")]).toEqual(["b.mp4", "a.mp4"]);
  });
});
