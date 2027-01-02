import { describe, expect, it } from "vitest";
import { PreviewEngine, timelineSignature, type PreviewDeck, type PreviewParams } from "../preview";
import { defaultSegment, defaultTransition } from "../timeline";
import type { Project } from "../types";

class FakeDeck implements PreviewDeck {
  private _ct = 0;
  private _src = "";
  private _srcAttr = "";

  get src() {
    return this._src;
  }
  set src(v: string) {
    this._src = v;
    this._srcAttr = v;
    // 模拟真实视频元素换源：元数据需要重新加载
    this.readyState = 0;
    this.seeking = false;
    this.ended = false;
  }
  getAttribute(name: string) {
    return name === "src" ? this._srcAttr : null;
  }
  paused = true;
  ended = false;
  readyState = 4;
  seeking = false;
  duration = 30;
  playbackRate = 1;
  muted = false;
  volume = 1;
  seekWrites = 0;
  seekFrames = 2;
  seekTicksLeft = 0;
  pendingTarget = 0;
  rejectPlay: unknown = null;
  /** 模拟浏览器一直拒绝真正起播（缓冲卡死时 play() 不改变 paused）。 */
  stuckPlay = false;
  plays = 0;

  get currentTime() {
    return this._ct;
  }
  set currentTime(v: number) {
    this.seekWrites++;
    if (this.readyState < 1) return;
    if (Math.abs(v - this._ct) < 1e-9) return;
    this.pendingTarget = Math.max(0, Math.min(v, this.duration - 0.001));
    this.seeking = true;
    this.seekTicksLeft = this.seekFrames;
    this.readyState = 1;
  }

  play(): Promise<void> {
    this.plays++;
    if (this.rejectPlay) return Promise.reject(this.rejectPlay);
    if (this.stuckPlay) return Promise.resolve();
    this.paused = false;
    this.ended = false;
    return Promise.resolve();
  }
  pause() {
    this.paused = true;
  }
  /** 推进一个渲染帧：先结算 seek，再让已播放的视频前进 dt 秒。 */
  frame(dt: number) {
    if (this.seeking) {
      this.seekTicksLeft--;
      if (this.seekTicksLeft <= 0) {
        this.seeking = false;
        this._ct = this.pendingTarget;
        this.readyState = 4;
      }
    }
    if (!this.paused && !this.seeking && this.readyState >= 2) {
      this._ct = Math.min(this.duration, this._ct + dt * this.playbackRate);
      if (this._ct >= this.duration - 1e-9) {
        this._ct = this.duration;
        this.ended = true;
        this.paused = true;
      }
    }
  }
  jumpTo(t: number) {
    this._ct = t;
    this.seeking = false;
    this.readyState = 4;
    this.ended = false;
  }
}

function makeProject(segments = [defaultSegment("s1", 0, 6)]): Project {
  return {
    id: "prj_test",
    name: "测试工程",
    createdAt: "2026-12-31T00:00:00.000Z",
    updatedAt: "2026-12-31T00:00:00.000Z",
    asset: { file: "video.mp4", width: 1920, height: 1080, duration: 6, fps: 30, hasAudio: true },
    clicks: [],
    segments,
    captions: [],
    markers: [],
    scene: { bgImage: "" } as never,
    zoom: {} as never,
    audioMute: false,
    originalVolume: 100,
    music: null,
  } as Project;
}

function harness(project: Project, t = 0, urls?: Record<number, string>) {
  const a = new FakeDeck();
  const b = new FakeDeck();
  const times: number[] = [];
  let stops = 0;
  let errors: unknown[] = [];
  const engine = new PreviewEngine({
    onTime: (v) => times.push(v),
    onStop: () => stops++,
    onPlayError: (e) => errors.push(e),
  });
  engine.bind([a, b]);
  const params = (over: Partial<PreviewParams> = {}): PreviewParams => ({
    project,
    assetUrls: urls,
    t,
    speed: 1,
    muted: false,
    volume: 0.9,
    loop: false,
    ...over,
  });
  const run = (frames: number, dt = 1 / 30, p = params()) => {
    let now = 1000;
    for (let i = 0; i < frames; i++) {
      a.frame(dt);
      b.frame(dt);
      now += dt * 1000;
      engine.tick(p, now);
    }
  };
  return { a, b, engine, times, params, run, stops: () => stops, errors };
}

describe("PreviewEngine 播放与定位", () => {
  it("起播时只发一次 seek，seek 未完成不会反复写 currentTime，也不会丢帧卡住", () => {
    const project = makeProject();
    const h = harness(project, 5);
    h.a.seekFrames = 8;
    h.b.seekFrames = 8;
    h.engine.start(h.params({ t: 5 }), 1000);
    // 起播目标 5s，首次 flush 应只写一次 currentTime
    expect(h.a.seekWrites).toBe(1);
    expect(h.a.seeking).toBe(true);

    // seek 期间连续渲染 4 帧：不得叠加 seek，时间线保持在原地
    h.run(4);
    expect(h.a.seekWrites).toBe(1);
    expect(h.a.plays).toBe(0);
    expect(h.times.every((v) => v <= 5.0001)).toBe(true);

    // seek 完成后自动起播，时间线从视频真实进度反推
    h.run(20);
    expect(h.a.paused).toBe(false);
    expect(h.a.plays).toBe(1);
    const last = h.times[h.times.length - 1] ?? 0;
    expect(last).toBeGreaterThan(5.1);
    expect(last).toBeLessThan(5.6);
    // 正常播放期间没有任何多余的 seek
    expect(h.a.seekWrites).toBe(1);
  });

  it("视频缓冲 / 被暂停时时间线等待，不追墙钟、不触发 seek 风暴；恢复后接着播", () => {
    const project = makeProject();
    const h = harness(project, 0);
    h.engine.start(h.params({ t: 0 }), 0);
    h.run(10);
    const before = h.a.currentTime;
    expect(before).toBeGreaterThan(0.2);

    h.a.paused = true; // 模拟解码缓冲或系统挂起
    h.run(40);
    expect(h.a.seekWrites).toBe(0);
    expect(h.a.currentTime).toBeCloseTo(before, 5);
    const frozen = h.times[h.times.length - 1];

    h.a.paused = false;
    h.run(10);
    expect(h.a.seekWrites).toBe(0);
    expect(h.times[h.times.length - 1]).toBeGreaterThan(frozen + 0.2);
    expect(h.engine.isBuffering()).toBe(false);
  });

  it("拖动播放头时合并 seek：seek 在途不叠加，完成后只追最新目标", () => {
    const project = makeProject();
    const h = harness(project, 0);
    h.a.seekFrames = 20;
    h.engine.setPausedView(h.params({ t: 1 }), 1000);
    expect(h.a.seeking).toBe(true);
    const firstWrites = h.a.seekWrites;
    for (const t of [1.5, 2, 2.5, 3, 3.5, 4.2]) {
      h.engine.setPausedView(h.params({ t }), 1000);
      h.run(1);
    }
    // 第一次 seek 还在进行中，中间多次拖动不应持续写 currentTime
    expect(h.a.seekWrites).toBe(firstWrites);
    // 第一次 seek 完成后只补一次最新目标
    h.run(40);
    expect(h.a.seekWrites).toBe(firstWrites + 1);
    expect(Math.abs(h.a.currentTime - 4.2)).toBeLessThan(0.001);
    expect(h.engine.hasPendingSeek()).toBe(false);
    expect(h.a.paused).toBe(true);
  });

  it("自动预载下一段并硬切主轨：切镜时不停顿、不回跳、不 seek 风暴", () => {
    const project = makeProject([defaultSegment("s1", 0, 3), defaultSegment("s2", 3, 6)]);
    const h = harness(project, 0);
    h.engine.start(h.params({ t: 0 }), 0);
    const rolesBefore = h.engine.getRoles().leadDeck;
    const seen: number[] = [];
    for (let i = 0; i < 150; i++) {
      h.a.frame(1 / 30);
      h.b.frame(1 / 30);
      h.engine.tick(h.params(), 1000 + i * 33.3);
      const t = h.times[h.times.length - 1];
      if (t !== undefined) seen.push(t);
    }
    // 从 0 播到 3s 切到第二段后继续前进，没有倒退
    for (let i = 1; i < seen.length; i++) expect(seen[i]).toBeGreaterThanOrEqual(seen[i - 1] - 1e-4);
    expect(Math.max(...seen)).toBeGreaterThan(3.2);
    expect(h.engine.getRoles().leadDeck).not.toBe(rolesBefore);
    // 两路一共只发生：预载第二段（1 次 seek）以及起播初始定位（如果有）
    expect(h.a.seekWrites + h.b.seekWrites).toBeLessThanOrEqual(2);
    expect(h.b.paused).toBe(false);
    expect(h.a.paused).toBe(true);
  });

  it("转场期间双轨播放，转场结束收掉前一段轨道", () => {
    const seg2 = defaultSegment("s2", 3, 7);
    seg2.transition = { ...defaultTransition("dissolve"), duration: 0.5 };
    const project = makeProject([defaultSegment("s1", 0, 4), seg2]);
    const h = harness(project, 0);
    h.engine.start(h.params({ t: 0 }), 0);
    let sawTransition = false;
    for (let i = 0; i < 320; i++) {
      h.a.frame(1 / 30);
      h.b.frame(1 / 30);
      h.engine.tick(h.params(), 1000 + i * 33.3);
      const t = h.times[h.times.length - 1] ?? 0;
      const roles = h.engine.getRoles();
      if (t > 3.6 && t < 3.9) {
        sawTransition = true;
        expect(roles.prevDeck).not.toBeNull();
        expect(h.a.paused || h.b.paused).toBe(false);
      }
    }
    expect(sawTransition).toBe(true);
    const last = h.times[h.times.length - 1];
    expect(last).toBeGreaterThan(4.5);
    expect(h.engine.getRoles().prevDeck).toBeNull();
  });

  it("片段变速后按播放倍率映射回成片时间，预览倍速只改 playbackRate 不重新 seek", () => {
    const seg = defaultSegment("s1", 0, 8);
    seg.speed = 2;
    const project = makeProject([seg]);
    const h = harness(project, 0);
    h.engine.start(h.params({ t: 0 }), 0);
    h.run(1);
    expect(h.a.playbackRate).toBe(2);
    h.run(30); // 1 秒真实时间 → 视频前进 2s（源时间），成片时间前进 1s
    const t1 = h.times[h.times.length - 1];
    expect(t1).toBeGreaterThan(0.8);
    expect(t1).toBeLessThan(1.2);
    const writes = h.a.seekWrites;
    h.engine.refreshSettings(h.params({ speed: 1.5 }));
    h.run(1);
    expect(h.a.playbackRate).toBe(3);
    expect(h.a.seekWrites).toBe(writes);
  });

  it("播放被拒绝时立即停住并回调错误，时间线不再推进", () => {
    const project = makeProject();
    const h = harness(project, 0);
    h.a.rejectPlay = { name: "NotAllowedError", message: "play blocked" };
    h.engine.start(h.params({ t: 0 }), 0);
    return Promise.resolve()
      .then(() => undefined)
      .then(async () => {
        await Promise.resolve();
        h.run(10);
        expect(h.errors.length).toBe(1);
        expect(h.times.length).toBe(0);
      });
  });

  it("正常播到片尾停在总时长并停止播放", () => {
    const project = makeProject([defaultSegment("s1", 0, 2)]);
    const h = harness(project, 0);
    h.engine.start(h.params({ t: 0 }), 0);
    for (let i = 0; i < 120; i++) {
      h.a.frame(1 / 30);
      h.b.frame(1 / 30);
      h.engine.tick(h.params(), 1000 + i * 33.3);
    }
    expect(h.stops()).toBe(1);
    expect(h.times[h.times.length - 1]).toBeCloseTo(2, 2);
    expect(h.a.paused).toBe(true);
  });

  it("暂停定位用另一种时钟、seek 又没落到目标时，后续 tick 会重新发起 seek 而不是永远卡住", () => {
    const project = makeProject();
    const h = harness(project, 0);
    // 模拟 setPausedView 误传 Date.now() 的旧时钟（epoch 毫秒），后续 tick 用 rAF 时间戳（1000 起）。
    h.engine.setPausedView(h.params({ t: 1 }), 1_700_000_000_000);
    expect(h.a.seeking).toBe(true);
    // 模拟这次 seek 被中断 / 落在错误位置：currentTime 离目标 0.1s
    h.a.jumpTo(0.9);
    h.engine.tick(h.params({ t: 1 }), 1000);
    // 即使时钟差为负，也不能被 220ms 节流永久挡住，要重新写目标位置
    expect(h.a.seeking).toBe(true);
    for (let i = 0; i < 12; i++) {
      h.a.frame(1 / 30);
      h.b.frame(1 / 30);
      h.engine.tick(h.params({ t: 1 }), 1000 + i * 33.3);
    }
    expect(Math.abs(h.a.currentTime - 1)).toBeLessThan(0.001);
    expect(h.engine.hasPendingSeek()).toBe(false);
  });

  it("播放中画面超过 8 秒不前进会自动停播并回调错误，不会永远转圈卡住", () => {
    const project = makeProject();
    const h = harness(project, 0);
    h.a.stuckPlay = true;
    h.engine.start(h.params({ t: 0 }), 0);
    // 一直无法真正起播 / 画面时间不前进，推进 10 秒
    for (let i = 0; i < 300; i++) {
      h.a.frame(1 / 30);
      h.b.frame(1 / 30);
      h.engine.tick(h.params({ t: 0 }), 1000 + i * 33.3);
    }
    expect(h.errors.length).toBe(1);
    expect(String(h.errors[0])).toContain("播放卡住");
    expect(h.engine.isPlaying()).toBe(false);
  });

  it("画面在正常推进时，即使 readyState 短暂为 2 也不会误报缓冲", () => {
    const project = makeProject();
    const h = harness(project, 0);
    h.engine.start(h.params({ t: 0 }), 0);
    h.run(2);
    h.a.readyState = 2;
    h.run(20);
    expect(h.a.currentTime).toBeGreaterThan(0.4);
    expect(h.engine.isBuffering()).toBe(false);
  });

  it("画面停住超过 220ms 才显示缓冲，恢复推进后立即消失", () => {
    const project = makeProject();
    const h = harness(project, 0);
    const p = h.params();
    h.engine.start(p, 0);
    let now = 1000;
    const dt = 1 / 30;
    const step = (n: number) => {
      for (let i = 0; i < n; i += 1) {
        h.a.frame(dt);
        h.b.frame(dt);
        now += dt * 1000;
        h.engine.tick(p, now);
      }
    };
    step(5);
    expect(h.engine.isBuffering()).toBe(false);
    h.a.playbackRate = 0; // 画面时间停住，但视频元素没有 paused
    step(3);
    expect(h.engine.isBuffering()).toBe(false);
    step(8);
    expect(h.engine.isBuffering()).toBe(true);
    h.a.playbackRate = 1;
    step(2);
    expect(h.a.currentTime).toBeGreaterThan(0.1);
    expect(h.engine.isBuffering()).toBe(false);
  });

  it("起播后视频被浏览器暂停，隔 1.5 秒会重新 play 恢复播放", () => {
    const project = makeProject();
    const h = harness(project, 0);
    h.engine.start(h.params({ t: 0 }), 0);
    h.run(3);
    expect(h.a.plays).toBe(1);
    h.a.paused = true; // 模拟系统挂起 / 解码管线停住
    const before = h.a.plays;
    for (let i = 0; i < 70; i++) {
      h.a.frame(1 / 30);
      h.b.frame(1 / 30);
      h.engine.tick(h.params({ t: 0 }), 1000 + i * 33.3);
    }
    expect(h.a.plays).toBeGreaterThan(before);
    expect(h.a.paused).toBe(false);
  });
});

describe("timelineSignature", () => {
  it("剪辑结构变化会改变签名，场景配色变化不会", () => {
    const p1 = makeProject([defaultSegment("s1", 0, 6)]);
    const p2 = makeProject([defaultSegment("s1", 0, 5)]);
    const p3 = makeProject([defaultSegment("s1", 0, 6)]);
    p3.scene.bgFrom = "#000000";
    expect(timelineSignature(p1)).not.toBe(timelineSignature(p2));
    expect(timelineSignature(p1)).toBe(timelineSignature(p3));
  });

  it("多素材工程：切到第二条素材时给播放器换源并按各自素材时间定位", () => {
    const first = defaultSegment("s1", 0, 4, 0);
    const second = defaultSegment("s2", 0, 3, 1);
    const project = makeProject([first, second]);
    project.assets = [
      project.asset,
      { file: "b.mp4", width: 1920, height: 1080, duration: 3, fps: 30, hasAudio: true },
    ];
    const urls = { 0: "http://local/a.mp4", 1: "http://local/b.mp4" };
    const h = harness(project, 0, urls);
    h.engine.start(h.params({ t: 5 }), 1000);
    // 播放头在第二段（成片 5s → 成片 4s 处切段，源 1s）
    expect(h.a.getAttribute("src")).toBe("http://local/b.mp4");
    expect(h.a.readyState).toBe(0);
    // 元数据载入后自动 seek 到源 1s 并起播
    h.a.readyState = 4;
    h.run(12);
    expect(h.a.paused).toBe(false);
    expect(h.a.currentTime).toBeGreaterThan(1.0);
    expect(h.a.currentTime).toBeLessThan(1.8);
    expect(h.b.getAttribute("src")).toBe("");

    // 回到第一段应换回 a.mp4，而不是复用 b.mp4 的源时间
    h.engine.setPausedView(h.params({ t: 1 }), 2000);
    expect(h.a.getAttribute("src")).toBe("http://local/a.mp4");
    expect(h.a.readyState).toBe(0);
  });

  it("多素材相邻片段硬切：备用轨提前换到下一素材并在切点交接", () => {
    const project = makeProject([
      defaultSegment("s1", 0, 2, 0),
      defaultSegment("s2", 0, 2, 1),
    ]);
    project.assets = [
      project.asset,
      { file: "b.mp4", width: 1920, height: 1080, duration: 2, fps: 30, hasAudio: true },
    ];
    const urls = { 0: "http://local/a.mp4", 1: "http://local/b.mp4" };
    const h = harness(project, 0, urls);
    h.engine.start(h.params({ t: 1.2 }), 1000);
    h.a.readyState = 4;
    const p = h.params();
    // 先让主轨起播并靠近切点，备用轨开始预载并换到素材 B
    h.run(8, 1 / 30, p);
    expect(h.a.paused).toBe(false);
    expect(h.b.getAttribute("src")).toBe("http://local/b.mp4");
    // 模拟 B 的元数据到达，继续跨过 2s 切点
    h.b.readyState = 4;
    h.run(35, 1 / 30, p);
    expect(h.b.currentTime).toBeGreaterThan(0.2);
    expect(h.a.paused).toBe(true);
  });

});
