import { beforeEach, describe, expect, it } from "vitest";
import { DEFAULT_RECORDING_PREFS, loadRecordingPrefs, saveRecordingPrefs } from "../recordingIsland";

class MemoryStorage {
  private map = new Map<string, string>();
  getItem(k: string) {
    return this.map.has(k) ? this.map.get(k)! : null;
  }
  setItem(k: string, v: string) {
    this.map.set(k, String(v));
  }
  removeItem(k: string) {
    this.map.delete(k);
  }
}

beforeEach(() => {
  (globalThis as unknown as { localStorage: MemoryStorage }).localStorage = new MemoryStorage();
});

describe("recording presentation prefs", () => {
  it("defaults to collapsing the main window with a top-center island", () => {
    expect(loadRecordingPrefs()).toEqual(DEFAULT_RECORDING_PREFS);
    expect(DEFAULT_RECORDING_PREFS.autoCollapse).toBe(true);
  });

  it("saves and reloads the toggle and island position", () => {
    saveRecordingPrefs({ autoCollapse: false, islandPosition: "left-center" });
    expect(loadRecordingPrefs()).toEqual({ autoCollapse: false, islandPosition: "left-center" });
  });

  it("falls back safely on corrupt or partial values", () => {
    localStorage.setItem("starveil.recording.presentation", "{not json");
    expect(loadRecordingPrefs()).toEqual(DEFAULT_RECORDING_PREFS);
    localStorage.setItem("starveil.recording.presentation", JSON.stringify({ autoCollapse: "yes", islandPosition: "moon" }));
    expect(loadRecordingPrefs()).toEqual(DEFAULT_RECORDING_PREFS);
  });
});
