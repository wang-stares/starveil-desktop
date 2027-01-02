import { describe, expect, it } from "vitest";
import type { LibraryItem } from "./types";
import { LIBRARY_SORTS, sortLibraryItems } from "./librarySort";

function item(id: string, addedAt: number, modifiedAt: number, size: number): LibraryItem {
  return {
    id,
    kind: "video",
    name: `素材 ${id}`,
    file: `lib_${id}.mp4`,
    sourcePath: `C:/v/${id}.mp4`,
    size,
    duration: 10,
    width: 1920,
    height: 1080,
    fps: 30,
    hasAudio: true,
    addedAt,
    modifiedAt,
  };
}

const ITEMS = [
  item("a", 300, 100, 50),
  item("b", 100, 400, 20),
  item("c", 200, 200, 90),
];

describe("素材库排序", () => {
  it("默认按导入时间从新到旧", () => {
    expect(sortLibraryItems(ITEMS, "added-desc").map((i) => i.id)).toEqual(["a", "c", "b"]);
    expect(sortLibraryItems(ITEMS, "added-asc").map((i) => i.id)).toEqual(["b", "c", "a"]);
  });

  it("按文件时间正序和倒序", () => {
    expect(sortLibraryItems(ITEMS, "modified-desc").map((i) => i.id)).toEqual(["b", "c", "a"]);
    expect(sortLibraryItems(ITEMS, "modified-asc").map((i) => i.id)).toEqual(["a", "c", "b"]);
  });

  it("按文件大小正序和倒序", () => {
    expect(sortLibraryItems(ITEMS, "size-desc").map((i) => i.id)).toEqual(["c", "a", "b"]);
    expect(sortLibraryItems(ITEMS, "size-asc").map((i) => i.id)).toEqual(["b", "a", "c"]);
  });

  it("提供六种排序选择且不修改原数组", () => {
    expect(LIBRARY_SORTS).toHaveLength(6);
    const before = ITEMS.map((i) => i.id);
    sortLibraryItems(ITEMS, "size-desc");
    expect(ITEMS.map((i) => i.id)).toEqual(before);
  });

  it("未知排序 id 回退到默认", () => {
    expect(sortLibraryItems(ITEMS, "nope").map((i) => i.id)).toEqual(["a", "c", "b"]);
  });
});
