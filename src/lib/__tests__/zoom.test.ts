import { describe, expect, it } from "vitest";
import { buildZoomSessions, sourceToTimeline, timelineDuration, timelineToSource, visibleRect, zoomAt } from "../zoom";
import { DEFAULT_ZOOM } from "../scene";
import { defaultSegment } from "../timeline";
import type { ClickEvent, ZoomStyle } from "../types";

const click = (id: string, t: number, x: number, y: number, enabled = true): ClickEvent => ({ id, t, x, y, button: "left", enabled });
const style = (patch: Partial<ZoomStyle> = {}): ZoomStyle => ({ ...DEFAULT_ZOOM, enabled: true, ...patch });
const clickOn = (id: string, assetIndex: number, t: number, x: number, y: number): ClickEvent => ({
  ...click(id, t, x, y),
  assetIndex,
});

describe("buildZoomSessions", () => {
  it("merges nearby clicks and splits far-apart ones", () => {
    const clicks = [click("a", 1, 0.2, 0.2), click("b", 2, 0.8, 0.8), click("c", 9, 0.5, 0.5)];
    const sessions = buildZoomSessions(clicks, style());
    expect(sessions).toHaveLength(2);
    expect(sessions[0].clicks.map((c) => c.id)).toEqual(["a", "b"]);
    expect(sessions[1].id).toBe("c");
  });

  it("ignores disabled clicks and the whole feature when disabled", () => {
    expect(buildZoomSessions([click("a", 1, 0.5, 0.5, false)], style())).toHaveLength(0);
    expect(buildZoomSessions([click("a", 1, 0.5, 0.5)], style({ enabled: false }))).toHaveLength(0);
  });

  it("sorts unsorted clicks by time", () => {
    const clicks = [click("b", 2, 0.8, 0.8), click("a", 1, 0.2, 0.2)];
    const s = buildZoomSessions(clicks, style());
    expect(s[0].clicks.map((c) => c.id)).toEqual(["a", "b"]);
  });
});

describe("zoomAt", () => {
  it("is identity when disabled", () => {
    const s = zoomAt(1, [click("a", 1, 0.2, 0.3)], style({ enabled: false }));
    expect(s).toEqual({ z: 1, fx: 0.5, fy: 0.5 });
  });

  it("zooms to the clicked point and returns to 1", () => {
    const clickAt = [click("a", 1.0, 0.25, 0.75)];
    const st = style({ scale: 1.9, dwell: 2.4 });
    expect(zoomAt(0.4, clickAt, st).z).toBeCloseTo(1, 5);
    const held = zoomAt(2.2, clickAt, st);
    expect(held.z).toBeCloseTo(1.9, 5);
    expect(held.fx).toBeCloseTo(0.25, 5);
    expect(held.fy).toBeCloseTo(0.75, 5);
    expect(zoomAt(6.0, clickAt, st).z).toBeCloseTo(1, 5);
  });

  it("flow mode adds an extra push while panning between clicks, classic does not", () => {
    const clicks = [click("a", 0.5, 0.2, 0.5), click("b", 1.6, 0.8, 0.5)];
    const classic = zoomAt(1.8, clicks, style({ mode: "classic" }));
    const flow = zoomAt(1.8, clicks, style({ mode: "flow" }));
    expect(flow.z).toBeGreaterThan(classic.z + 0.01);
    expect(flow.z).toBeLessThanOrEqual(3.2 + 1e-9);
    // 焦点在中途过渡到第二次点击的位置
    expect(classic.fx).toBeGreaterThan(0.2);
    expect(classic.fx).toBeLessThan(0.8);
  });

  it("single click has identical zoom in both modes", () => {
    const clicks = [click("a", 0.5, 0.2, 0.5)];
    expect(zoomAt(1.2, clicks, style({ mode: "flow" })).z).toBeCloseTo(zoomAt(1.2, clicks, style({ mode: "classic" })).z, 9);
  });

  it("caps flow boost at 3.2 even with max scale", () => {
    const clicks = [click("a", 0.5, 0.2, 0.5), click("b", 1.6, 0.8, 0.5)];
    const flow = zoomAt(1.8, clicks, style({ mode: "flow", scale: 3 }));
    expect(flow.z).toBeLessThanOrEqual(3.2 + 1e-9);
  });
});

describe("visibleRect", () => {
  it("centers and clamps to the source bounds", () => {
    expect(visibleRect({ z: 2, fx: 0.5, fy: 0.5 })).toEqual({ x: 0.25, y: 0.25, w: 0.5, h: 0.5 });
    const edge = visibleRect({ z: 2, fx: 0, fy: 1 });
    expect(edge.x).toBe(0);
    expect(edge.y).toBeCloseTo(0.5, 9);
  });
});

describe("timeline <-> source mapping", () => {
  const segments = [defaultSegment("s1", 2, 5), defaultSegment("s2", 10, 12)];

  it("maps output time to source time across trimmed segments", () => {
    const dur = timelineDuration({ segments });
    expect(dur).toBe(5);
    expect(timelineToSource(segments, 0)).toMatchObject({ index: 0, sourceT: 2, localT: 0 });
    expect(timelineToSource(segments, 3.5)).toMatchObject({ index: 1, sourceT: 10.5 });
    expect(timelineToSource(segments, 99)).toMatchObject({ index: 1, sourceT: 12 });
  });

  it("maps source time back to output time and returns null for removed ranges", () => {
    expect(sourceToTimeline({ segments }, 3)).toBeCloseTo(1, 9);
    expect(sourceToTimeline({ segments }, 11)).toBeCloseTo(4, 9);
    expect(sourceToTimeline({ segments }, 7)).toBeNull();
    expect(sourceToTimeline({ segments }, 0)).toBeNull();
  });
});


describe("push zoom mode", () => {
  it("advances from 1.0× to the chosen scale along the timeline without clicks", () => {
    const st = style({ mode: "push", scale: 1.12 });
    const clicks = [click("a", 1, 0.2, 0.2)];
    expect(zoomAt(0, clicks, st, 0, 8).z).toBeCloseTo(1, 9);
    // 中点 smoothstep(0.5) = 0.5 → 1.06×
    expect(zoomAt(2, clicks, st, 4, 8).z).toBeCloseTo(1.06, 6);
    const end = zoomAt(5, clicks, st, 8, 8);
    expect(end.z).toBeCloseTo(1.12, 9);
    expect(end.fx).toBe(0.5);
    expect(end.fy).toBe(0.5);
    // push 模式不生成点击运镜会话
    expect(buildZoomSessions(clicks, st)).toHaveLength(0);
  });

  it("falls back to 1.0× when duration is unknown", () => {
    const st = style({ mode: "push", scale: 1.12 });
    expect(zoomAt(4, [], st).z).toBe(1);
  });

  it("同名秒数在不同原始素材里互不串扰", () => {
    const clicks = [clickOn("a", 0, 1, 0.2, 0.2), clickOn("b", 1, 1, 0.8, 0.8)];
    const sessions = buildZoomSessions(clicks, style());
    expect(sessions).toHaveLength(2);
    expect(sessions.map((s) => s.assetIndex)).toEqual([0, 1]);
    // 源时间都在 1s，但只吃各自素材的点击
    expect(zoomAt(1, clicks, style(), 1, 10, 0).fx).toBeCloseTo(0.2, 6);
    expect(zoomAt(1, clicks, style(), 1, 10, 1).fx).toBeCloseTo(0.8, 6);
    // 素材 2 里没有点击时（例如把素材 1 的点击时间拿来查），不应误用素材 1 的焦点
    expect(zoomAt(1, clicks.filter((c) => c.assetIndex === 0), style(), 1, 10, 1).z).toBe(1);
  });

});
