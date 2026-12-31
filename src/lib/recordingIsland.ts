/** 录制时是否收起主窗口、悬浮岛出现的位置；设置保存在本机，下次打开继续生效。 */

export type IslandPosition = "top-center" | "top-left" | "left-center" | "top-right";

export interface RecordingPrefs {
  /** 开始录制后隐藏主窗口，只保留录制悬浮岛 */
  autoCollapse: boolean;
  islandPosition: IslandPosition;
}

export const ISLAND_SIZE = {
  width: 420,
  compactHeight: 56,
  expandedHeight: 192,
} as const;

export const DEFAULT_RECORDING_PREFS: RecordingPrefs = {
  autoCollapse: true,
  islandPosition: "top-center",
};

export const ISLAND_POSITION_OPTIONS: { value: IslandPosition; label: string }[] = [
  { value: "top-center", label: "顶部居中" },
  { value: "top-left", label: "左上" },
  { value: "left-center", label: "左侧" },
  { value: "top-right", label: "右上" },
];

const PREF_KEY = "starveil.recording.presentation";
const POSITIONS = new Set<IslandPosition>(ISLAND_POSITION_OPTIONS.map((o) => o.value));

export function loadRecordingPrefs(): RecordingPrefs {
  try {
    const raw = localStorage.getItem(PREF_KEY);
    if (!raw) return { ...DEFAULT_RECORDING_PREFS };
    const parsed = JSON.parse(raw) as Partial<RecordingPrefs> | null;
    if (!parsed || typeof parsed !== "object") return { ...DEFAULT_RECORDING_PREFS };
    return {
      autoCollapse: typeof parsed.autoCollapse === "boolean" ? parsed.autoCollapse : DEFAULT_RECORDING_PREFS.autoCollapse,
      islandPosition: POSITIONS.has(parsed.islandPosition as IslandPosition)
        ? (parsed.islandPosition as IslandPosition)
        : DEFAULT_RECORDING_PREFS.islandPosition,
    };
  } catch {
    return { ...DEFAULT_RECORDING_PREFS };
  }
}

export function saveRecordingPrefs(prefs: RecordingPrefs) {
  try {
    localStorage.setItem(
      PREF_KEY,
      JSON.stringify({
        autoCollapse: !!prefs.autoCollapse,
        islandPosition: POSITIONS.has(prefs.islandPosition) ? prefs.islandPosition : DEFAULT_RECORDING_PREFS.islandPosition,
      })
    );
  } catch {
    /* localStorage 不可用时静默降级 */
  }
}
