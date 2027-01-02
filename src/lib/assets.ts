import type { Asset, ClickEvent, Project, Segment } from "./types";

/** 兼容旧工程：没有 assets 列表时退回单素材 asset。 */
export function projectAssets(project: Pick<Project, "asset" | "assets">): Asset[] {
  if (Array.isArray(project.assets) && project.assets.length) return project.assets;
  return project.asset ? [project.asset] : [];
}

export function clampAssetIndex(raw: unknown, assets: Asset[]): number {
  const n = Number.isFinite(raw as number) ? Math.floor(raw as number) : 0;
  return Math.min(Math.max(0, n), Math.max(0, assets.length - 1));
}

export function segmentAssetIndex(seg: Pick<Segment, "assetIndex"> | undefined, assets: Asset[]): number {
  return clampAssetIndex(seg?.assetIndex ?? 0, assets);
}

export function segmentAsset(project: Pick<Project, "asset" | "assets">, seg: Pick<Segment, "assetIndex"> | undefined): Asset {
  const assets = projectAssets(project);
  return assets[segmentAssetIndex(seg, assets)] ?? project.asset;
}

export function assetHasAudio(project: Pick<Project, "asset" | "assets">, assetIndex = -1): boolean {
  const assets = projectAssets(project);
  if (assetIndex >= 0) return !!assets[assetIndex]?.hasAudio;
  return assets.some((a) => a.hasAudio);
}

export function clickAssetIndex(click: Pick<ClickEvent, "assetIndex">, assets: Asset[]): number {
  return clampAssetIndex(click.assetIndex ?? 0, assets);
}

/** 追加一条素材并生成对应的完整片段；返回新的工程副本，不修改原对象。 */
export function appendAssetToProject(project: Project, asset: Asset): { project: Project; segment: Segment } {
  const assets = [...projectAssets(project), asset];
  const assetIndex = assets.length - 1;
  const now = new Date().toISOString();
  const segment: Segment = {
    id: `seg_${Math.random().toString(36).slice(2, 9)}${Date.now().toString(36).slice(-3)}`,
    assetIndex,
    start: 0,
    end: Math.max(0.05, asset.duration),
    speed: 1,
    crop: { x: 0, y: 0, w: 1, h: 1 },
    rotation: 0,
    enter: { type: "none", duration: 0.5 },
    exit: { type: "none", duration: 0.5 },
    transition: { type: "none", duration: 0.5 },
  };
  return {
    project: {
      ...project,
      assets,
      asset: assets[0],
      segments: [...project.segments, segment],
      updatedAt: now,
    },
    segment,
  };
}
