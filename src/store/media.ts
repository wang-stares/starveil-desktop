import { create } from "zustand";

interface MediaState {
  projectId: string | null;
  url: string | null;
  thumbs: string[];
  setUrl: (url: string | null) => void;
  setThumbs: (thumbs: string[]) => void;
  reset: (projectId: string | null) => void;
}

export const useMedia = create<MediaState>((set) => ({
  projectId: null,
  url: null,
  thumbs: [],
  setUrl: (url) => set({ url }),
  setThumbs: (thumbs) => set({ thumbs }),
  reset: (projectId) => set({ projectId, url: null, thumbs: [] }),
}));