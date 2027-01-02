import type { LibraryItem } from "./types";

export type LibrarySortKey = "added" | "modified" | "size";
export type LibrarySortDir = "asc" | "desc";

export interface LibrarySortOption {
  id: string;
  key: LibrarySortKey;
  dir: LibrarySortDir;
  label: string;
}

/** 素材库排序选项：导入时间 / 文件时间 / 文件大小，各自支持正序与倒序。 */
export const LIBRARY_SORTS: LibrarySortOption[] = [
  { id: "added-desc", key: "added", dir: "desc", label: "导入时间 · 新 → 旧" },
  { id: "added-asc", key: "added", dir: "asc", label: "导入时间 · 旧 → 新" },
  { id: "modified-desc", key: "modified", dir: "desc", label: "文件时间 · 新 → 旧" },
  { id: "modified-asc", key: "modified", dir: "asc", label: "文件时间 · 旧 → 新" },
  { id: "size-desc", key: "size", dir: "desc", label: "文件大小 · 大 → 小" },
  { id: "size-asc", key: "size", dir: "asc", label: "文件大小 · 小 → 大" },
];

export const DEFAULT_LIBRARY_SORT = LIBRARY_SORTS[0].id;

export function findSortOption(id: string): LibrarySortOption {
  return LIBRARY_SORTS.find((o) => o.id === id) ?? LIBRARY_SORTS[0];
}

function sortValue(item: LibraryItem, key: LibrarySortKey): number {
  if (key === "modified") return item.modifiedAt || 0;
  if (key === "size") return item.size || 0;
  return item.addedAt || 0;
}

/** 返回排好序的新数组，不改动入参；数值相同按名称、id 稳定兜底。 */
export function sortLibraryItems(items: LibraryItem[], optionId: string): LibraryItem[] {
  const opt = findSortOption(optionId);
  const sign = opt.dir === "asc" ? 1 : -1;
  return [...items].sort((a, b) => {
    const diff = sortValue(a, opt.key) - sortValue(b, opt.key);
    if (diff !== 0) return diff * sign;
    const byName = a.name.localeCompare(b.name, "zh-CN");
    if (byName !== 0) return byName;
    return a.id.localeCompare(b.id);
  });
}
