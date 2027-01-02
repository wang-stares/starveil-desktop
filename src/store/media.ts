import { create } from "zustand";

interface MediaState {
  projectId: string | null;
  /** 各原始视频素材在工程内的可播放 URL，按 assets 下标存放 */
  urls: Record<number, string>;
  /** 各素材缩略图，按 assets 下标存放 */
  thumbsByAsset: Record<number, string[]>;
  /** 各素材单帧封面（素材列表与时间线先垫用），按 assets 下标存放 */
  postersByAsset: Record<number, string>;
  /** 各素材原声波形峰值（0–1），按 assets 下标存放 */
  peaksByAsset: Record<number, number[]>;
  setUrls: (urls: Record<number, string>) => void;
  setThumbs: (assetIndex: number, thumbs: string[]) => void;
  setPoster: (assetIndex: number, poster: string) => void;
  setPeaks: (assetIndex: number, peaks: number[]) => void;
  reset: (projectId: string | null) => void;
}

export const useMedia = create<MediaState>((set) => ({
  projectId: null,
  urls: {},
  thumbsByAsset: {},
  postersByAsset: {},
  peaksByAsset: {},
  setUrls: (urls) => set({ urls }),
  setThumbs: (assetIndex, thumbs) =>
    set((s) => ({ thumbsByAsset: { ...s.thumbsByAsset, [assetIndex]: thumbs } })),
  setPoster: (assetIndex, poster) =>
    set((s) =>
      s.postersByAsset[assetIndex] === poster
        ? s
        : { postersByAsset: { ...s.postersByAsset, [assetIndex]: poster } },
    ),
  setPeaks: (assetIndex, peaks) =>
    set((s) => ({ peaksByAsset: { ...s.peaksByAsset, [assetIndex]: peaks } })),
  reset: (projectId) => set({ projectId, urls: {}, thumbsByAsset: {}, postersByAsset: {}, peaksByAsset: {} }),
}));
