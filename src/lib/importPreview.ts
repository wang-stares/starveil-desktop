import type { ImportVideoCandidate } from "./types";

/** 可以导入的候选（读取失败的文件不参与勾选）。 */
export function importableCandidates(candidates: ImportVideoCandidate[]): ImportVideoCandidate[] {
  return candidates.filter((c) => !c.error);
}

/** 默认勾选所有可读取的视频。 */
export function defaultImportSelection(candidates: ImportVideoCandidate[]): Set<string> {
  return new Set(importableCandidates(candidates).map((c) => c.path));
}

/** 按文件列表原有顺序输出勾选结果，自动跳过失败项与重复路径。 */
export function selectedImportPaths(candidates: ImportVideoCandidate[], selected: Set<string>): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const c of candidates) {
    if (c.error || !selected.has(c.path) || seen.has(c.path)) continue;
    seen.add(c.path);
    out.push(c.path);
  }
  return out;
}

/** 切换单个路径的勾选状态，返回新集合。 */
export function toggleImportPath(selected: Set<string>, path: string): Set<string> {
  const next = new Set(selected);
  if (next.has(path)) next.delete(path);
  else next.add(path);
  return next;
}
