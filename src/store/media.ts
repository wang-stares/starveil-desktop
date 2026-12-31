import { create } from "zustand";

interface MediaState {
  projectId: string | null;
  /** 各原始视频素材在工程内的可播放 URL，按 assets 下标存放 */
  urls: Record<number, string>;
  /** 各素材缩略图，按 assets 下标存放 */
  thumbsByAsset: Record<number, string[]>;
  setUrls: (urls: Record<number, string>) => void;
  setThumbs: (assetIndex: number, thumbs: string[]) => void;
  reset: (projectId: string | null) => void;
}

export const useMedia = create<MediaState>((set) => ({
  projectId: null,
  urls: {},
  thumbsByAsset: {},
  setUrls: (urls) => set({ urls }),
  setThumbs: (assetIndex, thumbs) =>
    set((s) => ({ thumbsByAsset: { ...s.thumbsByAsset, [assetIndex]: thumbs } })),
  reset: (projectId) => set({ projectId, urls: {}, thumbsByAsset: {} }),
}));
