import type { Project } from "./types";
import { timelineDuration } from "./zoom";

export type ProjectSort = "recent" | "created" | "name" | "longest";

export const PROJECT_SORT_OPTIONS: { id: ProjectSort; label: string }[] = [
  { id: "recent", label: "最近编辑" },
  { id: "created", label: "最近创建" },
  { id: "name", label: "名称 A→Z" },
  { id: "longest", label: "时长最长" },
];

export function isProjectSort(value: unknown): value is ProjectSort {
  return value === "recent" || value === "created" || value === "name" || value === "longest";
}

/** 首页项目列表：按名称即时过滤，再按用户选择的排序规则排序（不改动原数组）。 */
export function filterAndSortProjects(projects: Project[], rawQuery: string, sort: ProjectSort): Project[] {
  const query = rawQuery.trim().toLowerCase();
  const list = query
    ? projects.filter((p) => p.name.toLowerCase().includes(query))
    : projects.slice();
  list.sort((a, b) => {
    switch (sort) {
      case "created":
        return b.createdAt.localeCompare(a.createdAt);
      case "name":
        return a.name.localeCompare(b.name, "zh-CN", { numeric: true, sensitivity: "base" });
      case "longest":
        return timelineDuration(b) - timelineDuration(a);
      case "recent":
      default:
        return b.updatedAt.localeCompare(a.updatedAt);
    }
  });
  return list;
}

/** 复制工程时的默认名称：去掉首尾空白并保留前 28 个字，空名称回退为未命名工程。 */
export function copyProjectName(name: string | null | undefined): string {
  const base = Array.from((name ?? "").trim()).slice(0, 28).join("");
  return base ? `${base} 副本` : "未命名工程 副本";
}
