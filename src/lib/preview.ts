import type { Project } from "./types";
import {
  buildTimelineLayout,
  clipSpeed,
  timelineHits,
  type TimelineHit,
  type TimelineSpan,
} from "./timeline";
import { clamp } from "./zoom";

/**
 * 预览播放器只需要这三个属性 / 两个方法，方便在单测里用假视频对象模拟
 * seeking / readyState 的真实时序。
 */
export interface PreviewDeck {
  currentTime: number;
  src?: string;
  getAttribute?: (name: string) => string | null;
  paused: boolean;
  ended: boolean;
  readyState: number;
  seeking: boolean;
  duration: number;
  playbackRate: number;
  muted: boolean;
  volume: number;
  play(): Promise<void> | void;
  pause(): void;
}

export interface PreviewParams {
  project: Project;
  /** 各原始视频素材的可播放 URL，按 assets 下标存放 */
  assetUrls?: Record<number, string>;
  t: number;
  speed: number;
  muted: boolean;
  volume: number;
  loop: boolean;
}

export interface PreviewCallbacks {
  /** 播放中由视频真实时间反推出来的成片时间。 */
  onTime: (t: number) => void;
  /** 正常播放到片尾（非循环）时回调。 */
  onStop: () => void;
  /** play() 被浏览器拒绝或调用失败。 */
  onPlayError: (err: unknown) => void;
  /** 是否处于等待视频数据 / 定位的状态。 */
  onBuffering?: (buffering: boolean) => void;
}

interface DeckMeta {
  index: number;
  segId: string;
}

interface SeekWish {
  index: number;
  segId: string;
  time: number;
  issued: boolean;
  issuedAt: number;
}

const SEEK_EPS = 0.035;
const SEEK_REISSUE_MS = 220;
const PRIME_AHEAD = 8.0;
/** 播放中画面连续多久没有前进就判定为卡死，自动停播并给出可重试的错误，避免永远转圈。 */
const PLAY_STALL_MS = 8000;
/** 播放中主轨真实时间超过这么久没有前进才显示“缓冲中…”，避免 readyState 短暂为 2 时提示频繁闪烁。 */
const STALL_SHOW_MS = 220;
/** 视频元素被浏览器暂停但仍处于“想播放”状态时，隔多久尝试重新 play 一次。 */
const PAUSED_RETRY_MS = 1500;

function pauseDeck(el: PreviewDeck | undefined | null) {
  if (!el) return;
  try {
    if (!el.paused) el.pause();
  } catch {
    /* noop */
  }
}

function clipSourceDuration(el: PreviewDeck): number {
  const d = el.duration;
  return Number.isFinite(d) && d > 0 ? d : Number.POSITIVE_INFINITY;
}

/**
 * 双路视频预览控制器（主轨 + 转场 / 预载备用轨）。
 *
 * 关键约束：
 * 1. 成片时间只由当前主视频的真实 currentTime 反推，不再用墙钟强行推进；
 * 2. 视频缓冲、seek、play() 未就绪时时间线自动停住等待，绝不反复写 currentTime；
 * 3. 每个视频元素同一时间最多只有一个 seek 在途，拖动播放头时只保留最新目标；
 * 4. 下一片段会在进入边界前 4 秒预载到备用轨，给大文件留足加载与定位时间，硬切 / 转场时交换主轨。
 */
export class PreviewEngine {
  private decks: [PreviewDeck, PreviewDeck] | null = null;
  private deckAsset: [number, number] = [-1, -1];
  private meta: [DeckMeta | null, DeckMeta | null] = [null, null];
  private wish: [SeekWish | null, SeekWish | null] = [null, null];
  private leadDeck: 0 | 1 = 0;
  private prevDeck: 0 | 1 | null = null;
  private leadIndex = -1;
  private prevIndex = -1;
  private params: PreviewParams | null = null;
  private wantPlaying = false;
  private playing = false;
  private starting = false;
  private handoffPending = false;
  private playCalled = false;
  private buffering = false;
  private lastEmittedT = 0;
  private runId = 0;
  private progressT = 0;
  private progressAt = 0;
  private lastPausedRetryAt = 0;
  private pausedRetries = 0;

  constructor(private callbacks: PreviewCallbacks) {}

  bind(decks: [PreviewDeck, PreviewDeck]) {
    this.decks = decks;
    this.reset();
  }

  unbind() {
    this.pauseBoth();
    this.decks = null;
    this.meta = [null, null];
    this.wish = [null, null];
  }

  reset() {
    this.runId++;
    this.pauseBoth();
    this.wantPlaying = false;
    this.playing = false;
    this.starting = false;
    this.handoffPending = false;
    this.playCalled = false;
    this.leadDeck = 0;
    this.prevDeck = null;
    this.leadIndex = -1;
    this.prevIndex = -1;
    this.deckAsset = [-1, -1];
    this.meta = [null, null];
    this.wish = [null, null];
    this.progressT = 0;
    this.progressAt = 0;
    this.lastPausedRetryAt = 0;
    this.pausedRetries = 0;
    this.setBuffering(false);
  }

  getRoles(): { leadDeck: 0 | 1; prevDeck: 0 | 1 | null } {
    return { leadDeck: this.leadDeck, prevDeck: this.prevDeck };
  }

  isBuffering() {
    return this.buffering;
  }

  isPlaying() {
    return this.playing;
  }

  /** 是否有视频正在 seek 或等待 seek。 */
  hasPendingSeek() {
    if (!this.decks) return false;
    const active: (0 | 1)[] = [this.leadDeck];
    if (this.prevDeck !== null) active.push(this.prevDeck);
    for (const i of active) {
      if (this.wish[i] || this.decks[i].seeking) return true;
    }
    return false;
  }

  /** 暂停 / 拖动播放头时，把两路视频定位到指定成片时间对应的源画面。 */
  setPausedView(params: PreviewParams, now = Date.now()) {
    this.params = params;
    this.runId++;
    this.wantPlaying = false;
    this.playing = false;
    this.starting = false;
    this.handoffPending = false;
    this.playCalled = false;
    this.pauseBoth();
    this.lastEmittedT = params.t;
    this.progressT = params.t;
    this.progressAt = now;
    this.lastPausedRetryAt = now;
    this.pausedRetries = 0;
    if (!this.decks) return;
    const layout = buildTimelineLayout(params.project.segments);
    if (!layout.spans.length) return;
    const { hits, transition } = timelineHits(params.project.segments, params.t);
    const lead = hits.length ? hits[hits.length - 1] : null;
    if (!lead) return;

    let ld = this.leadDeck;
    const alt = (1 - ld) as 0 | 1;
    if (this.meta[ld]?.segId !== lead.segmentId && this.meta[alt]?.segId === lead.segmentId) ld = alt;
    this.leadDeck = ld;
    const other = (1 - ld) as 0 | 1;
    this.leadIndex = lead.index;
    this.setMeta(ld, lead.index, lead.segmentId);
    this.ensureDeckAsset(ld, params.project.segments[lead.index]?.assetIndex ?? 0, params);
    this.wantSeek(ld, lead.index, lead.segmentId, lead.sourceT);
    this.applyRate(ld, params, lead.span);
    this.setAudio(ld, params, 1, transition ? transition.progress : 1);

    if (transition) {
      const pd = other;
      this.prevDeck = pd;
      this.prevIndex = transition.prev.index;
      this.setMeta(pd, transition.prev.index, transition.prev.segmentId);
      this.ensureDeckAsset(pd, params.project.segments[transition.prev.index]?.assetIndex ?? 0, params);
      this.wantSeek(pd, transition.prev.index, transition.prev.segmentId, transition.prev.sourceT);
      this.applyRate(pd, params, transition.prev.span);
      this.setAudio(pd, params, 1, 1 - transition.progress);
    } else {
      this.prevDeck = null;
      this.prevIndex = -1;
      this.wish[other] = null;
    }
    this.flushSeeks(now);
    this.setBuffering(this.hasPendingSeek());
  }

  /** 开始播放（或播放中跳到了新的时间点）。 */
  start(params: PreviewParams, now = Date.now()) {
    this.params = params;
    this.runId++;
    this.wantPlaying = true;
    this.playing = false;
    this.starting = true;
    this.handoffPending = false;
    this.playCalled = false;
    this.lastEmittedT = params.t;
    this.progressT = params.t;
    this.progressAt = now;
    this.lastPausedRetryAt = now;
    this.pausedRetries = 0;
    if (!this.decks) return;
    const layout = buildTimelineLayout(params.project.segments);
    if (!layout.spans.length) {
      this.finishWithoutPlayback();
      return;
    }
    const { hits, transition } = timelineHits(params.project.segments, params.t);
    const lead = hits.length ? hits[hits.length - 1] : null;
    if (!lead) {
      this.finishWithoutPlayback();
      return;
    }
    let ld = this.leadDeck;
    const alt = (1 - ld) as 0 | 1;
    if (this.meta[ld]?.segId !== lead.segmentId && this.meta[alt]?.segId === lead.segmentId) ld = alt;
    this.leadDeck = ld;
    const other = (1 - ld) as 0 | 1;
    this.leadIndex = lead.index;
    this.setMeta(ld, lead.index, lead.segmentId);
    this.ensureDeckAsset(ld, params.project.segments[lead.index]?.assetIndex ?? 0, params);
    this.wantSeek(ld, lead.index, lead.segmentId, lead.sourceT);
    this.applyRate(ld, params, lead.span);
    this.setAudio(ld, params, 1, transition ? transition.progress : 1);
    this.pauseDeck(ld);

    if (transition) {
      this.prevDeck = other;
      this.prevIndex = transition.prev.index;
      this.setMeta(other, transition.prev.index, transition.prev.segmentId);
      this.ensureDeckAsset(other, params.project.segments[transition.prev.index]?.assetIndex ?? 0, params);
      this.wantSeek(other, transition.prev.index, transition.prev.segmentId, transition.prev.sourceT);
      this.applyRate(other, params, transition.prev.span);
      this.setAudio(other, params, 1, 1 - transition.progress);
      this.pauseDeck(other);
    } else {
      this.prevDeck = null;
      this.prevIndex = -1;
      this.wish[other] = null;
      this.pauseDeck(other);
    }
    this.flushSeeks(now);
    this.tryBeginPlay(now);
    if (!this.playing) this.setBuffering(true);
  }

  /** 只改倍速 / 音量 / 静音 / 循环时调用，不重新定位视频。 */
  refreshSettings(params: PreviewParams) {
    this.params = params;
    if (!this.decks) return;
    const layout = buildTimelineLayout(params.project.segments);
    const leadSpan = layout.spans[this.leadIndex];
    if (leadSpan) this.applyRate(this.leadDeck, params, leadSpan);
    if (this.prevDeck !== null) {
      const prevSpan = layout.spans[this.prevIndex];
      if (prevSpan) this.applyRate(this.prevDeck, params, prevSpan);
      const { transition } = timelineHits(params.project.segments, params.t);
      const p = transition ? transition.progress : 0;
      this.setAudio(this.leadDeck, params, 1, p);
      this.setAudio(this.prevDeck, params, 1, 1 - p);
    } else if (leadSpan) {
      this.setAudio(this.leadDeck, params, 1, 1);
    }
  }

  /** 每帧调用：推进定点 seek、等待起播、从主轨返回时间并处理切镜 / 转场 / 结尾。 */
  tick(params: PreviewParams, now = Date.now()) {
    if (!this.decks) return;
    this.params = params;
    this.flushSeeks(now);

    if (!this.wantPlaying) {
      this.setBuffering(this.hasPendingSeek());
      return;
    }
    // 已经进入起播 / 播放 / 切镜交接却超过 PLAY_STALL_MS 画面时间没前进：判定卡死，主动停播让界面提示重试。
    const stalled = this.wantPlaying && now - this.progressAt > PLAY_STALL_MS;
    const failIfStalled = () => {
      if (!stalled) return false;
      this.failStalled();
      return true;
    };

    if (this.starting) {
      this.tryBeginPlay(now);
      if (!this.playing) {
        if (failIfStalled()) return;
        this.setBuffering(true);
        return;
      }
    }
    if (!this.playing) return;

    const p = params.project;
    const layout = buildTimelineLayout(p.segments);
    if (this.handoffPending) {
      if (!this.tryHandoff(now)) {
        if (failIfStalled()) return;
        this.setBuffering(true);
        return;
      }
    }
    const span = layout.spans[this.leadIndex];
    if (!span) {
      this.finishWithoutPlayback();
      return;
    }
    const deck = this.decks[this.leadDeck];

    // 主轨暂停 / 缓冲 / 尚未真正起播：时间线原地等待，不写 currentTime。
    // 正常播放中视频元素不应保持 paused；若浏览器因缓冲或系统挂起把它停了，隔一会儿重新唤起一次，
    // 超过 PLAY_STALL_MS 仍不前进则自动停播报错，避免界面永远停在“缓冲中…”。
    if (deck.paused && !deck.ended) {
      if (failIfStalled()) return;
      if (
        this.pausedRetries < 5 &&
        now - this.progressAt >= PAUSED_RETRY_MS &&
        now - this.lastPausedRetryAt >= PAUSED_RETRY_MS
      ) {
        this.lastPausedRetryAt = now;
        this.pausedRetries += 1;
        this.safePlay(this.leadDeck, this.runId);
      }
      this.setBuffering(true);
      return;
    }

    const seg = p.segments[span.index];
    if (!seg) return;
    const atEnd = deck.ended || (!deck.paused && deck.currentTime >= seg.end - 0.0015);
    const ct = clamp(deck.currentTime, seg.start, seg.end);
    let t = span.start + (ct - seg.start) / Math.max(0.0001, span.speed);
    // 预览代理文件的实际时长可能比工程时长略短：播到文件末尾就视为本片段结束，避免卡死。
    if (deck.ended) t = Math.max(t, span.end);

    // 上一片段在转场期间继续播放它的尾部；转场结束后暂停备用轨。
    if (this.prevDeck !== null) {
      const prevSpan = layout.spans[this.prevIndex];
      const prevDeck = this.decks[this.prevDeck];
      if (!prevSpan || t >= span.transitionEnd - 0.0005) {
        pauseDeck(prevDeck);
        this.wish[this.prevDeck] = null;
        this.prevDeck = null;
        this.prevIndex = -1;
        this.setAudio(this.leadDeck, params, 1, 1);
      } else {
        const progress = clamp((t - span.transitionStart) / Math.max(0.0001, span.transitionDuration), 0, 1);
        this.setAudio(this.leadDeck, params, 1, progress);
        this.setAudio(this.prevDeck, params, 1, 1 - progress);
        if (!prevDeck.paused) {
          // 两路在同一源文件上各自按片段速度播放，只做宽松漂移修正，避免频繁 seek。
          const wantPrev = clamp(
            prevSpan.sourceStart + (t - prevSpan.start) * prevSpan.speed,
            prevSpan.sourceStart,
            prevSpan.sourceEnd
          );
          if (!prevDeck.seeking && Math.abs(prevDeck.currentTime - wantPrev) > 0.28) {
            this.wantSeek(this.prevDeck, prevSpan.index, p.segments[prevSpan.index].id, wantPrev);
          }
        }
      }
    }

    const nextSpan = layout.spans[span.index + 1];
    if (nextSpan) {
      const nextStart = nextSpan.start;
      if (t >= nextStart - 0.001 || (atEnd && t >= nextStart - 0.05)) {
        if (this.tryHandoff(now)) return;
        if (failIfStalled()) return;
        this.setBuffering(true);
        return;
      }
      // 临近下一片段边界：把下一片段预载到备用轨。
      if (nextStart - t <= PRIME_AHEAD && nextStart - t > 0) {
        this.primeDeck(this.leadDeck === 0 ? 1 : 0, nextSpan, p, params, now);
      }
      const advanced = this.emitTime(t, now);
      if (!advanced && failIfStalled()) return;
      // 只有画面时间真的停住才提示缓冲；readyState 短暂降到 2 但时间还在推进时不打扰用户。
      this.setBuffering(now - this.progressAt > STALL_SHOW_MS);
      return;
    }

    // 最后一段：到结尾则循环或停止。
    if (t >= span.end - 0.001 || atEnd) {
      if (params.loop) {
        this.start({ ...params, t: 0 }, now);
        this.lastEmittedT = -1;
        this.emitTime(0, now);
      } else {
        this.finishAt(layout.total);
      }
      return;
    }

    const advanced = this.emitTime(t, now);
    if (!advanced && failIfStalled()) return;
    this.setBuffering(now - this.progressAt > STALL_SHOW_MS);
  }

  /** 返回本次是否真的推进了时间（用于判断画面是否卡住不前进）。 */
  private emitTime(t: number, now: number): boolean {
    if (Math.abs(t - this.progressT) > 0.0004) {
      this.progressT = t;
      this.progressAt = now;
      this.pausedRetries = 0;
    }
    if (Math.abs(t - this.lastEmittedT) < 0.0002) return false;
    this.lastEmittedT = t;
    this.callbacks.onTime(t);
    return true;
  }

  private failStalled() {
    this.handlePlayError(new Error(`播放卡住超过 ${Math.round(PLAY_STALL_MS / 1000)} 秒，已自动停下，请再点一次播放`));
  }

  private finishAt(total: number) {
    this.runId++;
    this.wantPlaying = false;
    this.playing = false;
    this.starting = false;
    this.handoffPending = false;
    this.playCalled = false;
    this.pauseBoth();
    this.prevDeck = null;
    this.lastEmittedT = total;
    this.setBuffering(false);
    this.callbacks.onTime(total);
    this.callbacks.onStop();
  }

  private finishWithoutPlayback() {
    this.wantPlaying = false;
    this.playing = false;
    this.starting = false;
    this.pauseBoth();
    this.setBuffering(false);
    this.callbacks.onStop();
  }

  private tryBeginPlay(now: number) {
    if (!this.decks || !this.starting || !this.wantPlaying) return;
    if (!this.deckReady(this.leadDeck)) return;
    if (this.prevDeck !== null && !this.deckReady(this.prevDeck)) return;
    this.starting = false;
    this.playing = true;
    this.playCalled = true;
    this.progressAt = now;
    this.setBuffering(false);
    const run = this.runId;
    this.safePlay(this.leadDeck, run);
    if (this.prevDeck !== null) this.safePlay(this.prevDeck, run);
    // 起播后若离下一片段已经不远，马上预载，避免刚开始播就卡在切镜处。
    const params = this.params;
    if (params) {
      const layout = buildTimelineLayout(params.project.segments);
      const lead = layout.spans[this.leadIndex];
      const next = layout.spans[this.leadIndex + 1];
      const deck = this.decks[this.leadDeck];
      if (lead && next && deck.currentTime - lead.sourceStart >= 0) {
        const t = lead.start + (clamp(deck.currentTime, lead.sourceStart, lead.sourceEnd) - lead.sourceStart) / lead.speed;
        if (next.start - t <= PRIME_AHEAD && next.start - t > 0) {
          this.primeDeck(this.leadDeck === 0 ? 1 : 0, next, params.project, params, now);
        }
      }
    }
  }

  private deckReady(idx: 0 | 1): boolean {
    if (!this.decks) return false;
    const el = this.decks[idx];
    return !this.wish[idx] && !el.seeking && el.readyState >= 2;
  }

  private tryHandoff(now: number): boolean {
    if (!this.decks || !this.params) return false;
    const params = this.params;
    const p = params.project;
    const layout = buildTimelineLayout(p.segments);
    const prevSpan = layout.spans[this.leadIndex];
    const nextSpan = layout.spans[this.leadIndex + 1];
    if (!prevSpan || !nextSpan) return false;
    const oldDeck = this.leadDeck;
    const auxDeck = (1 - oldDeck) as 0 | 1;
    const oldEl = this.decks[oldDeck];
    const auxEl = this.decks[auxDeck];
    const nextSeg = p.segments[nextSpan.index];
    if (!nextSeg) return false;

    // 备用轨还没预载到下一片段起点，或还在定位：先让旧主轨停在边界等待。
    if (this.meta[auxDeck]?.segId !== nextSeg.id) {
      this.primeDeck(auxDeck, nextSpan, p, params, now);
    }
    if (this.meta[auxDeck]?.segId !== nextSeg.id) return false;
    const nearStart = Math.abs(auxEl.currentTime - nextSeg.start) <= 0.06 || auxEl.readyState < 1;
    if (auxEl.seeking || this.wish[auxDeck] || auxEl.readyState < 2 || !nearStart) {
      if (!auxEl.seeking && !this.wish[auxDeck] && !nearStart) {
        this.ensureDeckAsset(auxDeck, nextSeg.assetIndex ?? 0, params);
        this.wantSeek(auxDeck, nextSpan.index, nextSeg.id, nextSeg.start);
        this.flushSeeks(now);
      }
      this.handoffPending = true;
      pauseDeck(oldEl);
      return false;
    }

    const hasTransition =
      nextSpan.transitionDuration > 0.0001 && nextSpan.transitionType !== "none";
    if (hasTransition) {
      this.prevDeck = oldDeck;
      this.prevIndex = prevSpan.index;
      this.applyRate(oldDeck, params, prevSpan);
      this.setAudio(oldDeck, params, 1, 1);
    } else {
      pauseDeck(oldEl);
      this.prevDeck = null;
      this.prevIndex = -1;
      this.wish[oldDeck] = null;
    }
    this.leadDeck = auxDeck;
    this.leadIndex = nextSpan.index;
    this.handoffPending = false;
    this.starting = false;
    this.playing = true;
    this.playCalled = true;
    this.progressAt = now;
    this.applyRate(auxDeck, params, nextSpan);
    this.setAudio(auxDeck, params, 1, hasTransition ? 0 : 1);
    const run = this.runId;
    // 转场时旧主轨继续播放尾部（如果刚才等待时暂停了，这里恢复）。
    if (this.prevDeck !== null) this.safePlay(oldDeck, run);
    this.safePlay(auxDeck, run);
    this.setBuffering(false);
    return true;
  }

  private primeDeck(
    deckIdx: 0 | 1,
    nextSpan: TimelineSpan,
    project: Project,
    params: PreviewParams,
    now: number
  ) {
    if (!this.decks) return;
    const nextSeg = project.segments[nextSpan.index];
    if (!nextSeg) return;
    // 备用轨正在承担转场尾部时不能借用。
    if (this.prevDeck === deckIdx) return;
    const el = this.decks[deckIdx];
    if (
      this.meta[deckIdx]?.segId === nextSeg.id &&
      !this.wish[deckIdx] &&
      !el.seeking &&
      Math.abs(el.currentTime - nextSeg.start) <= 0.06
    ) {
      return;
    }
    pauseDeck(el);
    this.setMeta(deckIdx, nextSpan.index, nextSeg.id);
    this.ensureDeckAsset(deckIdx, nextSeg.assetIndex ?? 0, params);
    this.wantSeek(deckIdx, nextSpan.index, nextSeg.id, nextSeg.start);
    this.applyRate(deckIdx, params, nextSpan);
    this.setAudio(deckIdx, params, 1, 0);
    this.flushSeeks(now);
  }

  private safePlay(deckIdx: 0 | 1, run: number) {
    const el = this.decks?.[deckIdx];
    if (!el) return;
    try {
      if (!el.paused) return;
      const res = el.play();
      if (res && typeof (res as Promise<void>).then === "function") {
        void (res as Promise<void>).catch((err) => {
          if (run === this.runId) this.handlePlayError(err);
        });
      }
    } catch (err) {
      if (run === this.runId) this.handlePlayError(err);
    }
  }

  private handlePlayError(err: unknown) {
    this.wantPlaying = false;
    this.playing = false;
    this.starting = false;
    this.handoffPending = false;
    this.playCalled = false;
    this.pauseBoth();
    this.setBuffering(false);
    this.callbacks.onPlayError(err);
  }

  private wantSeek(deckIdx: 0 | 1, index: number, segId: string, time: number) {
    this.wish[deckIdx] = { index, segId, time, issued: false, issuedAt: 0 };
  }

  private setMeta(deckIdx: 0 | 1, index: number, segId: string) {
    this.meta[deckIdx] = { index, segId };
  }

  /** 同一路视频元素切到另一条原始素材时换源；同素材则保留已加载的数据直接 seek。 */
  private ensureDeckAsset(deckIdx: 0 | 1, rawAssetIndex: number, params: PreviewParams) {
    const el = this.decks?.[deckIdx];
    if (!el) return;
    const ai = Math.max(0, Math.floor(rawAssetIndex || 0));
    if (this.deckAsset[deckIdx] === ai) return;
    const url = params.assetUrls?.[ai] ?? params.assetUrls?.[0];
    if (!url) return;
    this.deckAsset[deckIdx] = ai;
    try {
      pauseDeck(el);
    } catch {
      /* noop */
    }
    if ("src" in el) {
      try {
        const current = el.getAttribute?.("src") ?? "";
        if (current !== url) el.src = url;
      } catch {
        /* noop */
      }
    }
  }

  private flushSeeks(now: number) {
    if (!this.decks) return;
    for (const i of [0, 1] as const) {
      const w = this.wish[i];
      const el = this.decks[i];
      if (!w) continue;
      const m = this.meta[i];
      if (!m || m.segId !== w.segId) {
        this.wish[i] = null;
        continue;
      }
      // 上一次 seek 还没完成：等它结束，绝不叠加新的 currentTime 写入。
      if (el.seeking) continue;
      // 连 metadata 都没有时写 currentTime 会被忽略，等 loadedmetadata 后的下一帧。
      if (el.readyState < 1) continue;
      const maxTime = Math.max(0, clipSourceDuration(el) - 0.001);
      const target = clamp(w.time, 0, maxTime);
      if (Math.abs(el.currentTime - target) <= SEEK_EPS) {
        this.wish[i] = null;
        continue;
      }
      // 注意：暂停定位时可能用 performance.now()，而早期调用可能误传 Date.now()。
      // 只有时间差为正且未到重发间隔才跳过；时钟回退 / 混用时必须允许重新写 currentTime，否则 wish 永远清不掉。
      const sinceIssue = now - w.issuedAt;
      if (w.issued && sinceIssue >= 0 && sinceIssue < SEEK_REISSUE_MS) continue;
      try {
        el.currentTime = target;
        w.issued = true;
        w.issuedAt = now;
      } catch {
        /* 等待下一帧重试 */
      }
    }
  }

  private applyRate(deckIdx: 0 | 1, params: PreviewParams, span: TimelineSpan) {
    const el = this.decks?.[deckIdx];
    if (!el) return;
    const rate = clamp(params.speed * span.speed, 0.0625, 16);
    if (Math.abs(el.playbackRate - rate) > 0.001) {
      try {
        el.playbackRate = rate;
      } catch {
        /* noop */
      }
    }
  }

  private setAudio(deckIdx: 0 | 1, params: PreviewParams, baseGain: number, gain: number) {
    const el = this.decks?.[deckIdx];
    if (!el) return;
    const p = params.project;
    const base = clamp((p.originalVolume ?? 100) / 100, 0, 1) * baseGain;
    const g = clamp(gain, 0, 1);
    el.muted = params.muted || p.audioMute || base * g <= 0.001;
    el.volume = clamp(params.volume * base * g, 0, 1);
  }

  private pauseDeck(deckIdx: 0 | 1) {
    pauseDeck(this.decks?.[deckIdx]);
  }

  private pauseBoth() {
    pauseDeck(this.decks?.[0]);
    pauseDeck(this.decks?.[1]);
  }

  private setBuffering(v: boolean) {
    if (this.buffering === v) return;
    this.buffering = v;
    this.callbacks.onBuffering?.(v);
  }
}

/** 时间线结构（影响源时间映射的字段）签名，用来区分“改了构图”和“动了剪辑”。 */
export function timelineSignature(project: Project): string {
  const assets = Array.isArray(project.assets) && project.assets.length ? project.assets : [project.asset];
  const assetSig = assets.map((a) => `${a.file}:${a.duration.toFixed(3)}`).join(",");
  const segs = project.segments
    .map((s) => `${s.id}:${Math.max(0, Math.floor(s.assetIndex ?? 0))}:${s.start.toFixed(4)}-${s.end.toFixed(4)}@${clipSpeed(s)}:${s.transition?.type ?? "none"}:${s.transition?.duration ?? 0}`)
    .join("|");
  return `${assetSig}|${segs}`;
}

export function playbackErrorMessage(err: unknown): string {
  if (err && typeof err === "object") {
    const e = err as { name?: string; message?: string };
    if (e.name === "NotAllowedError") return "系统阻止了自动播放，请再点一次播放";
    if (e.name === "AbortError") return "播放被新的操作打断，请重试";
    if (e.message) return e.message;
  }
  return String(err ?? "未知错误");
}

/** 把 HTMLMediaElement.error 的 code 翻译成人话，供预览错误面板展示。 */
export function mediaErrorMessage(code: number | undefined, detail?: string): string {
  let msg = "视频加载失败";
  switch (code) {
    case 1:
      msg = "视频加载被中断";
      break;
    case 2:
      msg = "读取视频文件失败";
      break;
    case 3:
      msg = "当前视频编码无法在预览中解码";
      break;
    case 4:
      msg = "视频文件缺失，或格式不受支持";
      break;
  }
  return detail ? `${msg}（${detail}）` : msg;
}

export type { TimelineHit };
