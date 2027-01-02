import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  Crosshair,
  Maximize2,
  Pause,
  Play,
  RefreshCw,
  Repeat,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useEditor } from "../store/editor";
import { useMedia } from "../store/media";
import { projectAssets } from "../lib/assets";
import { api } from "../lib/tauri";
import { hasStageOverlay, renderStage, renderStageOverlay } from "../lib/compose";
import { StageGlRenderer } from "../lib/composeGl";
import { computeLayout, newId, ratioInfo } from "../lib/scene";
import { clamp, sourceToTimeline, timelineDuration, timelineHits, timelineToSource, visibleRect, zoomAt } from "../lib/zoom";
import { generateThumbs, getCachedThumbs } from "../lib/thumbs";
import { fmtTimecode } from "../lib/format";
import { useApp } from "../store/app";
import {
  PreviewEngine,
  mediaErrorMessage,
  playbackErrorMessage,
  timelineSignature,
  type PreviewParams,
} from "../lib/preview";
import type { Project } from "../lib/types";

const SPEEDS = [0.5, 1, 1.5, 2];
/** 大屏预览内部画布的最长边：比 CSS 显示大一点保证清晰，又避免 2K/4K 面板把合成像素数翻倍。 */
const MAX_PREVIEW_LONG = 1280;
const RVFC_SUPPORTED =
  typeof HTMLVideoElement !== "undefined" &&
  typeof (HTMLVideoElement.prototype as HTMLVideoElement & { requestVideoFrameCallback?: unknown }).requestVideoFrameCallback === "function";

type MediaPhase = "preparing" | "loading" | "ready" | "error";

function musicGain(music: Project["music"], t: number, total: number): number {
  if (!music) return 1;
  let g = 1;
  const fi = Math.max(0, music.fadeIn ?? 0);
  const fo = Math.max(0, music.fadeOut ?? 0);
  if (fi > 0.001 && t < fi) g *= clamp(t / fi, 0, 1);
  if (fo > 0.001 && total > 0 && t > total - fo) g *= clamp((total - t) / fo, 0, 1);
  return clamp(g, 0, 1);
}

export function Monitor() {
  const project = useEditor((s) => s.project)!;
  const urls = useMedia((s) => s.urls);
  const assetList = projectAssets(project);
  const assetsSig = assetList.map((a) => `${a.file}:${a.duration.toFixed(3)}`).join("|");
  const hasUrls = assetList.length > 0 && assetList.every((_, i) => !!urls[i]);
  const playing = useEditor((s) => s.playing);
  const speed = useEditor((s) => s.speed);
  const picking = useEditor((s) => s.pickingFocus);
  const toast = useApp((s) => s.toast);

  const videoRef = useRef<HTMLVideoElement>(null);
  const altVideoRef = useRef<HTMLVideoElement>(null);
  const musicRef = useRef<HTMLAudioElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const overlayRef = useRef<HTMLCanvasElement>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const internal = useRef(false);
  const hasFrame = useRef(false);
  const glRef = useRef<StageGlRenderer | null>(null);
  const frameSeqRef = useRef<[number, number]>([0, 0]);
  const overlayDirtyRef = useRef(false);
  const [rendererKind, setRendererKind] = useState<"webgl" | "canvas2d">("webgl");
  const [size, setSize] = useState({ w: 640, h: 360 });
  const [muted, setMuted] = useState(false);
  const [volume, setVolume] = useState(0.9);
  const [loop, setLoop] = useState(false);
  const [fullscreen, setFullscreen] = useState(false);
  const [bgImage, setBgImage] = useState<HTMLImageElement | null>(null);
  const [musicUrl, setMusicUrl] = useState<string | null>(null);
  const [phase, setPhase] = useState<MediaPhase>("preparing");
  const [phaseError, setPhaseError] = useState<string>("");
  const [retryTick, setRetryTick] = useState(0);
  const [waiting, setWaiting] = useState(false);
  const waitingRef = useRef(false);
  const volumeRef = useRef(volume);
  const mutedRef = useRef(muted);
  const loopRef = useRef(loop);
  const prepErrorRef = useRef<string | null>(null);
  volumeRef.current = volume;
  mutedRef.current = muted;
  loopRef.current = loop;

  const ratio = ratioInfo(project.scene.ratio);
  const total = timelineDuration(project);

  const engineRef = useRef<PreviewEngine | null>(null);
  if (!engineRef.current) {
    engineRef.current = new PreviewEngine({
      onTime: (nt) => {
        internal.current = true;
        // 只推进时间：revision 留给工程修改 / 视频事件 / 手动定位，避免播放时每帧都把 revision 顶高，
        // 这样合成循环才能用 requestVideoFrameCallback 帧序号精确控制“一帧只合成一次”。
        useEditor.setState({ t: nt });
        internal.current = false;
      },
      onStop: () => useEditor.getState().setPlaying(false),
      onPlayError: (err) => {
        useEditor.getState().setPlaying(false);
        useApp.getState().toast(`预览播放失败：${playbackErrorMessage(err)}`, "warn");
      },
      onBuffering: (b) => {
        if (waitingRef.current === b) return;
        waitingRef.current = b;
        setWaiting(b);
      },
    });
  }

  const currentParams = (): PreviewParams | null => {
    const st = useEditor.getState();
    if (!st.project) return null;
    return {
      project: st.project,
      assetUrls: useMedia.getState().urls,
      t: st.t,
      speed: st.speed,
      muted: mutedRef.current,
      volume: volumeRef.current,
      loop: loopRef.current,
    };
  };
  const currentParamsRef = useRef(currentParams);
  currentParamsRef.current = currentParams;

  // 绑定两路视频元素
  useEffect(() => {
    const engine = engineRef.current!;
    if (videoRef.current && altVideoRef.current) engine.bind([videoRef.current, altVideoRef.current]);
    return () => engine.unbind();
  }, []);

  // 跟随视频真实呈现的新帧计数：播放时只在解码器交付新画面后重绘大屏，避免 60Hz 重复合成同一帧。
  useEffect(() => {
    if (!RVFC_SUPPORTED) return;
    const cleanups: (() => void)[] = [];
    const attach = (el: HTMLVideoElement | null, idx: 0 | 1) => {
      if (!el) return;
      type Vfc = HTMLVideoElement & {
        requestVideoFrameCallback: (cb: () => void) => number;
        cancelVideoFrameCallback?: (handle: number) => void;
      };
      const vfc = el as Vfc;
      let stopped = false;
      let handle = 0;
      const onFrame = () => {
        if (stopped) return;
        frameSeqRef.current[idx] += 1;
        handle = vfc.requestVideoFrameCallback(onFrame);
      };
      handle = vfc.requestVideoFrameCallback(onFrame);
      cleanups.push(() => {
        stopped = true;
        if (handle) vfc.cancelVideoFrameCallback?.(handle);
      });
    };
    attach(videoRef.current, 0);
    attach(altVideoRef.current, 1);
    return () => cleanups.forEach((fn) => fn());
  }, []);

  // 载入各原始素材的兼容预览 URL 与缩略图
  useEffect(() => {
    let alive = true;
    const engine = engineRef.current!;
    engine.reset();
    hasFrame.current = false;
    // 切工程 / 新增素材时先把画布清掉，避免短暂残留上一帧。
    if (rendererKind === "webgl") {
      glRef.current?.clear();
      const ov = overlayRef.current;
      if (ov) ov.getContext("2d")?.clearRect(0, 0, ov.width, ov.height);
      overlayDirtyRef.current = false;
    } else {
      const cv = canvasRef.current;
      if (cv) {
        const ctx = cv.getContext("2d");
        ctx?.clearRect(0, 0, cv.width, cv.height);
      }
    }
    prepErrorRef.current = null;
    useMedia.getState().reset(project.id);
    useEditor.getState().setPlaying(false);
    setPhase("preparing");
    setPhaseError("");
    setWaiting(false);
    waitingRef.current = false;
    void (async () => {
      let prepError: string | null = null;
      try {
        await api.ensureProjectPreview(project.id);
      } catch (err) {
        // 主素材预览预处理失败时仍尝试直接加载原视频；若播放也失败，错误面板会带上原因
        prepError = String(err);
      }
      if (!alive) return;
      prepErrorRef.current = prepError;
      setPhase("loading");
      try {
        const assetsNow = projectAssets(project);
        const nextUrls: Record<number, string> = {};
        const list = await Promise.all(assetsNow.map((_, i) => api.projectVideoUrl(project, i)));
        list.forEach((u, i) => {
          nextUrls[i] = u;
        });
        if (!alive) return;
        useMedia.getState().setUrls(nextUrls);
      } catch (err) {
        if (!alive) return;
        setPhase("error");
        setPhaseError(prepErrorRef.current || String(err));
      }
    })();
    return () => {
      alive = false;
    };
  }, [project.id, assetsSig, retryTick]);

  // 载入阶段兜底：视频元素既不触发首帧也不报错时（文件被占用、解码管线卡住），
  // 不要把“正在载入视频…”无限转下去；超时后切到可重试的错误面板。
  useEffect(() => {
    if (phase !== "loading") return;
    const timer = window.setTimeout(() => {
      if (useEditor.getState().project?.id !== project.id) return;
      setPhase("error");
      setPhaseError("视频载入超时，可能是文件被其他程序占用或编码不受支持，请点“重新加载”再试");
      useEditor.getState().setPlaying(false);
      engineRef.current?.reset();
    }, 20000);
    return () => window.clearTimeout(timer);
  }, [phase, project.id, retryTick]);

  // 大屏首帧就绪后再依次补封面、逐条生成时间线胶片条：
  // 打开工程时先把 CPU 全部留给预览首帧，避免封面/胶片条的 FFmpeg 抽帧把大屏拖慢。
  useEffect(() => {
    if (phase !== "ready") return;
    let alive = true;
    const pid = project.id;
    const assetsNow = projectAssets(project);
    const timer = window.setTimeout(() => {
      void (async () => {
        const sleep = (ms: number) => new Promise<void>((resolve) => window.setTimeout(resolve, ms));
        // 播放中不启动新的 FFmpeg 抽帧，等暂停/停播后再补，避免抢 CPU 让大屏卡顿
        const waitIdle = async () => {
          while (alive && useMedia.getState().projectId === pid && useEditor.getState().playing) {
            await sleep(180);
          }
          return alive && useMedia.getState().projectId === pid;
        };
        // 先补单张封面（素材列表与时间线先垫上），由 Monitor 统一加载到 store，避免重复请求
        for (let i = 0; i < assetsNow.length; i += 1) {
          if (!(await waitIdle())) return;
          if (useMedia.getState().postersByAsset[i]) continue;
          try {
            const poster = await api.assetPosterUrl(pid, i);
            if (poster && alive && useMedia.getState().projectId === pid) {
              useMedia.getState().setPoster(i, poster);
            }
          } catch {
            /* 单张封面失败不影响预览 */
          }
        }
        // 再提取原声波形：FFmpeg 只解码 8k 单声道并缓存峰值，不阻塞预览首帧
        for (let i = 0; i < assetsNow.length; i += 1) {
          if (!(await waitIdle())) return;
          if ((useMedia.getState().peaksByAsset[i]?.length ?? 0) > 0) continue;
          try {
            const peaks = await api.assetWaveform(pid, i);
            if (peaks.length && alive && useMedia.getState().projectId === pid) {
              useMedia.getState().setPeaks(i, peaks);
            }
          } catch {
            /* 没有音轨或波形失败不影响预览 */
          }
        }
        for (let i = 0; i < assetsNow.length; i += 1) {
          if (!(await waitIdle())) return;
          if ((useMedia.getState().thumbsByAsset[i]?.length ?? 0) > 0) continue;
          // 胶片条逐个素材生成，不和后续素材同时抢 CPU
          try {
            if (api.mode === "tauri") {
              // 桌面端由 FFmpeg 抽帧：不受 WebView 编码支持与 canvas 跨源头限制影响；
              // 如果中途因为开始播放被取消，等暂停后再补一次
              let strip: string[] = [];
              for (let attempt = 0; attempt < 2 && alive; attempt += 1) {
                if (!(await waitIdle())) return;
                strip = await api.assetThumbUrls(pid, i, 12).catch(() => []);
                if (strip.length) break;
                if (!useEditor.getState().playing) break;
              }
              if (strip.length && alive && useMedia.getState().projectId === pid) {
                useMedia.getState().setThumbs(i, strip);
              }
            } else {
              const u = useMedia.getState().urls[i];
              if (!u) continue;
              const dur = Math.max(0.1, assetsNow[i].duration);
              const cached = getCachedThumbs(u, dur, 12);
              let thumbs = cached && cached.length ? cached : await generateThumbs(u, dur, 12);
              if (!thumbs.length) thumbs = ["/demo/demo-poster.jpg"];
              if (alive && useMedia.getState().projectId === pid) useMedia.getState().setThumbs(i, thumbs);
            }
          } catch {
            /* 缩略图失败不影响预览，时间线继续用封面 */
          }
        }
      })();
    }, 450);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [phase, project.id, assetsSig]);

  // 自定义背景图片：从工程目录加载，加载完成后重绘预览
  useEffect(() => {
    let alive = true;
    setBgImage(null);
    const file = project.scene.bgImage;
    if (!file) return;
    void (async () => {
      try {
        const u = await api.projectBackgroundUrl(project, file);
        if (!alive || !u) return;
        const img = new Image();
        // 资产协议允许跨源读取；显式走 CORS 才能把背景图安全上传成 WebGL 纹理而不污染画布。
        img.crossOrigin = "anonymous";
        img.onload = () => {
          if (alive) setBgImage(img);
        };
        img.onerror = () => {
          if (alive) setBgImage(null);
        };
        img.src = u;
      } catch {
        if (alive) setBgImage(null);
      }
    })();
    return () => {
      alive = false;
    };
  }, [project.id, project.scene.bgImage]);

  // 工程配乐：从工程目录加载音频 URL（仅当音乐文件变化时重新加载）
  useEffect(() => {
    let alive = true;
    if (!project.music?.file) {
      setMusicUrl(null);
      return;
    }
    void (async () => {
      try {
        const u = await api.projectMusicUrl(project);
        if (alive) setMusicUrl(u);
      } catch {
        if (alive) setMusicUrl(null);
      }
    })();
    return () => {
      alive = false;
    };
  }, [project.id, project.music?.file]);

  // 播放 / 暂停切换：视频控制交给 PreviewEngine，配乐跟着起停
  const isError = phase === "error";
  useEffect(() => {
    const engine = engineRef.current!;
    if (!hasUrls || isError) return;
    const params = currentParamsRef.current();
    if (!params) return;
    if (playing) {
      // 播放优先：让后台还在跑的胶片条抽帧尽快停下，等暂停后再补
      void api.cancelAssetThumbs();
      engine.start(params, performance.now());
    } else engine.setPausedView(params, performance.now());
  }, [playing, hasUrls, urls, isError]);

  useEffect(() => {
    const m = musicRef.current;
    if (!m || !musicUrl) return;
    if (!playing) {
      m.pause();
      return;
    }
    const st = useEditor.getState();
    try {
      const md = m.duration;
      m.currentTime = md > 0 && Number.isFinite(md) ? st.t % md : 0;
    } catch {
      /* noop */
    }
    m.playbackRate = st.speed;
    void m.play().catch(() => {});
  }, [playing, musicUrl, hasUrls, urls]);

  // 预览音量 / 配乐音量 / 预览倍速变化时即时生效
  useEffect(() => {
    const st = useEditor.getState();
    const p = st.project;
    const m = musicRef.current;
    if (!p || !m) return;
    const dur = timelineDuration(p);
    m.volume = clamp(((p.music?.volume ?? 80) / 100) * volume * musicGain(p.music, st.t, dur), 0, 1);
    m.muted = muted;
    m.playbackRate = st.speed;
  }, [volume, muted, speed, project.music?.volume, project.id]);

  // 适配舞台尺寸
  useEffect(() => {
    const el = areaRef.current;
    if (!el) return;
    const measure = () => {
      const rect = el.getBoundingClientRect();
      const a = ratio.value;
      const maxW = Math.max(120, rect.width);
      const maxH = Math.max(120, rect.height);
      let w = Math.min(maxW, maxH * a);
      let h = w / a;
      if (h > maxH) {
        h = maxH;
        w = h * a;
      }
      setSize({ w: Math.round(w), h: Math.round(h) });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [ratio.value, fullscreen]);

  // 外部拖动播放头 / 改剪辑结构 / 改预览倍速时，同步给 PreviewEngine
  useEffect(() => {
    const engine = engineRef.current!;
    let lastSig = timelineSignature(useEditor.getState().project ?? project);
    const unsub = useEditor.subscribe((state, prev) => {
      if (internal.current) return;
      const p = state.project;
      if (!p) return;
      const sig = timelineSignature(p);
      const projectChanged = state.project !== prev.project;
      const timelineChanged = projectChanged && sig !== lastSig;
      if (timelineChanged) lastSig = sig;
      const tChanged = state.t !== prev.t;
      const speedChanged = state.speed !== prev.speed;
      const params = currentParamsRef.current();
      if (!params) return;
      const frameNow = performance.now();
      if (!state.playing) {
        if (tChanged || timelineChanged) engine.setPausedView(params, frameNow);
        else if (speedChanged) engine.refreshSettings(params);
      } else {
        if (tChanged || timelineChanged) engine.start(params, frameNow);
        else if (speedChanged || projectChanged) engine.refreshSettings(params);
      }
      if (tChanged && state.playing) {
        const m = musicRef.current;
        if (m && m.readyState >= 1 && Number.isFinite(m.duration) && m.duration > 0) {
          try {
            m.currentTime = ((state.t % m.duration) + m.duration) % m.duration;
            m.playbackRate = state.speed;
          } catch {
            /* noop */
          }
        }
      }
    });
    return unsub;
  }, []);

  // 创建 / 销毁 WebGL2 合成器；创建失败或上下文丢失时自动切回 Canvas 2D。
  useEffect(() => {
    if (rendererKind !== "webgl") return;
    const cv = canvasRef.current;
    if (!cv) return;
    let alive = true;
    try {
      const renderer = new StageGlRenderer(cv, {
        onContextLost: () => {
          if (alive) setRendererKind("canvas2d");
        },
      });
      glRef.current = renderer;
    } catch (err) {
      console.warn("WebGL2 预览合成不可用，回退 Canvas 2D", err);
      glRef.current = null;
      setRendererKind("canvas2d");
    }
    return () => {
      alive = false;
      glRef.current?.dispose();
      glRef.current = null;
    };
  }, [rendererKind]);

  // 合成循环：PreviewEngine 从主轨真实时间推进并处理切镜 / 转场；这里只负责 GPU/Canvas 绘制与配乐
  useEffect(() => {
    let raf = 0;
    let lastKey = "";
    const loopFn = (now: number) => {
      raf = requestAnimationFrame(loopFn);
      const st = useEditor.getState();
      const p = st.project;
      const cv = canvasRef.current;
      if (!p || !cv) return;

      const glr = rendererKind === "webgl" ? glRef.current : null;
      if (rendererKind === "webgl" && !glr) return; // 等待合成器初始化，或已决定回退

      const dpr = Math.min(window.devicePixelRatio || 1, 1.25);
      let cw = Math.max(2, Math.round(size.w * dpr));
      let ch = Math.max(2, Math.round(size.h * dpr));
      const longSide = Math.max(cw, ch);
      if (longSide > MAX_PREVIEW_LONG) {
        const k = MAX_PREVIEW_LONG / longSide;
        cw = Math.max(2, Math.round(cw * k));
        ch = Math.max(2, Math.round(ch * k));
      }
      if (glr) {
        glr.resize(cw, ch);
      } else if (cv.width !== cw || cv.height !== ch) {
        cv.width = cw;
        cv.height = ch;
        lastKey = "";
      }

      const engine = engineRef.current!;
      engine.tick(
        { project: p, assetUrls: useMedia.getState().urls, t: st.t, speed: st.speed, muted, volume, loop },
        now
      );

      const nowSt = useEditor.getState();
      const p2 = nowSt.project!;
      const nowT = nowSt.t;

      // 配乐：循环对齐 + 淡入淡出 + 音量 + 预览倍速
      const m = musicRef.current;
      const musicDur = m && Number.isFinite(m.duration) ? m.duration : 0;
      if (m && musicUrl) {
        const totalDur = timelineDuration(p2);
        m.volume = clamp(((p2.music?.volume ?? 80) / 100) * volume * musicGain(p2.music, nowT, totalDur), 0, 1);
        m.muted = muted;
        m.playbackRate = nowSt.speed;
        if (nowSt.playing && musicDur > 0.1) {
          const want = ((nowT % musicDur) + musicDur) % musicDur;
          let diff = Math.abs(m.currentTime - want);
          diff = Math.min(diff, Math.abs(musicDur - diff));
          if ((diff > 0.28 || m.ended) && m.readyState >= 1) {
            try {
              m.currentTime = want;
            } catch {
              /* noop */
            }
          }
          if (m.paused) void m.play().catch(() => {});
        } else if (m.paused === false && !nowSt.playing) {
          m.pause();
        }
      }

      const waitingNow = hasUrls && !isError && (engine.isBuffering() || engine.hasPendingSeek()) && (nowSt.playing || engine.hasPendingSeek());
      if (waitingRef.current !== waitingNow) {
        waitingRef.current = waitingNow;
        setWaiting(waitingNow);
      }

      if (!hasUrls || isError) return;
      const roles = engine.getRoles();
      const els: [HTMLVideoElement | null, HTMLVideoElement | null] = [videoRef.current, altVideoRef.current];
      const leadEl = els[roles.leadDeck];
      const prevEl = roles.prevDeck !== null ? els[roles.prevDeck] : null;

      const info = timelineHits(p2.segments, nowT);
      const hit = info.hits.length ? info.hits[info.hits.length - 1] : null;
      if (!hit) return;
      const hasTransition = !!info.transition;

      const leadReady = !!leadEl && leadEl.readyState >= 2 && leadEl.videoWidth > 0;
      const prevReady = !hasTransition || (roles.prevDeck !== null && !!prevEl && prevEl.readyState >= 2 && prevEl.videoWidth > 0);
      // 视频还在定位 / 缓冲时保留上一帧画面，绝不把预览刷成黑底“等待画面”。
      if (!leadReady || !prevReady) return;

      if (phase === "loading") setPhase("ready");

      const uiSel = `${nowSt.selectedCaptionId ?? ""}|${nowSt.selectedTitleId ?? ""}`;
      let key: string;
      if (nowSt.playing && RVFC_SUPPORTED) {
        // 播放中：画面只在解码器交付新视频帧时合成（24/30fps 素材就只合成 24/30 次/秒）；
        // 时间线、时间码等 DOM 仍然走 rAF 60fps，不受影响。
        const seqLead = frameSeqRef.current[roles.leadDeck];
        const seqPrev = hasTransition && roles.prevDeck !== null ? frameSeqRef.current[roles.prevDeck] : 0;
        key = `p|${nowSt.revision}|${roles.leadDeck}|${roles.prevDeck}|${hasTransition ? 1 : 0}|${seqLead}|${seqPrev}|${uiSel}|${cw}|${ch}`;
      } else {
        key = `s|${nowSt.revision}|${nowT.toFixed(4)}|${roles.leadDeck}|${roles.prevDeck}|${leadEl!.currentTime.toFixed(4)}|${leadEl!.readyState}|${prevEl?.currentTime.toFixed(4) ?? ""}|${prevEl?.readyState ?? ""}|${uiSel}|${cw}|${ch}`;
      }
      if (key === lastKey) return;
      lastKey = key;

      if (glr) {
        try {
          glr.render(leadEl!, p2, nowT, {
            selectedCaptionId: nowSt.selectedCaptionId,
            selectedTitleId: nowSt.selectedTitleId,
            bgImage,
            altSource: hasTransition && prevEl ? prevEl : undefined,
          });
        } catch (err) {
          console.warn("WebGL 预览合成出错，回退 Canvas 2D", err);
          setRendererKind("canvas2d");
          return;
        }
        const ov = overlayRef.current;
        if (ov) {
          if (ov.width !== cw || ov.height !== ch) {
            ov.width = cw;
            ov.height = ch;
            overlayDirtyRef.current = false;
          }
          const octx = ov.getContext("2d");
          if (octx) {
            if (hasStageOverlay(p2, nowT, nowSt.selectedTitleId)) {
              renderStageOverlay(octx, cw, ch, leadEl!, p2, nowT, {
                selectedCaptionId: nowSt.selectedCaptionId,
                selectedTitleId: nowSt.selectedTitleId,
                altSource: hasTransition && prevEl ? prevEl : undefined,
              });
              overlayDirtyRef.current = true;
            } else if (overlayDirtyRef.current) {
              octx.clearRect(0, 0, cw, ch);
              overlayDirtyRef.current = false;
            }
          }
        }
        hasFrame.current = true;
      } else {
        const ctx = cv.getContext("2d");
        if (!ctx) return;
        renderStage(ctx, cw, ch, leadEl!, p2, nowT, {
          selectedCaptionId: nowSt.selectedCaptionId,
          selectedTitleId: nowSt.selectedTitleId,
          bgImage,
          altSource: hasTransition && prevEl ? prevEl : undefined,
        });
        hasFrame.current = true;
      }
    };
    raf = requestAnimationFrame(loopFn);
    return () => cancelAnimationFrame(raf);
  }, [size.w, size.h, loop, bgImage, volume, muted, musicUrl, hasUrls, urls, isError, phase, rendererKind]);

  /** 拾取焦点模式：在画面上点一下，按当前取景换算回源坐标，在当前时刻落一个聚焦点。 */
  const pickFocus = (e: React.MouseEvent<HTMLElement>) => {
    const st = useEditor.getState();
    const p = st.project;
    if (!p) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const u = clamp((e.clientX - rect.left) / Math.max(1, rect.width), 0, 1);
    const v = clamp((e.clientY - rect.top) / Math.max(1, rect.height), 0, 1);
    const hit = timelineToSource(p.segments, st.t);
    if (!hit) {
      toast("当前播放头不在任何画面片段上", "warn");
      return;
    }
    const hitAsset = hit.assetIndex ?? p.segments[hit.index]?.assetIndex ?? 0;
    // 多素材可能画幅不同：拾取焦点要按当前命中素材的画幅算布局，而不是主素材
    const hitMeta = projectAssets(p)[hitAsset] ?? p.asset;
    const srcAspect = hitMeta.width / Math.max(1, hitMeta.height);
    const layout = computeLayout(rect.width, rect.height, p.scene, srcAspect);
    const content = layout.content;
    const nx = (u * rect.width - content.x) / Math.max(1, content.w);
    const ny = (v * rect.height - content.y) / Math.max(1, content.h);
    if (nx < 0 || nx > 1 || ny < 0 || ny > 1) {
      toast("请点在画面内容区域内，圆角外的留白不算", "info");
      return;
    }
    const sample = zoomAt(hit.sourceT, p.clicks, p.zoom, st.t, timelineDuration(p), hitAsset);
    const vis = visibleRect(sample);
    const sx = clamp(vis.x + nx * vis.w, 0, 1);
    const sy = clamp(vis.y + ny * vis.h, 0, 1);
    st.setPlaying(false);
    st.mutate((d) => {
      d.clicks.push({ id: newId("clk"), assetIndex: hitAsset, t: hit.sourceT, x: sx, y: sy, button: "left", enabled: true });
    });
    toast(
      p.zoom.enabled
        ? `已在 ${fmtTimecode(hit.sourceT)} 附近添加聚焦点（${Math.round(sx * 100)}% · ${Math.round(sy * 100)}%）`
        : "已添加聚焦点；自动运镜关闭中，打开后就会推近",
      "ok"
    );
  };

  const togglePlay = () => {
    if (phase !== "ready") {
      toast(phase === "error" ? "预览还没加载成功，先点画面里的重试" : "预览还在准备中，稍等一下", "info");
      return;
    }
    const st = useEditor.getState();
    if (!st.playing && st.t >= total - 0.03) st.setT(0);
    st.setPlaying(!st.playing);
  };

  const step = (dir: 1 | -1) => {
    const st = useEditor.getState();
    st.setPlaying(false);
    st.stepFrame(dir);
  };

  const seekTo = (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const p = clamp((e.clientX - rect.left) / rect.width, 0, 1);
    useEditor.getState().setT(p * total);
  };

  const cycleSpeed = () => {
    const cur = useEditor.getState().speed;
    const next = SPEEDS[(SPEEDS.indexOf(cur) + 1) % SPEEDS.length];
    useEditor.getState().setSpeed(next);
  };

  const retryMedia = () => setRetryTick((n) => n + 1);

  const onVideoReady = () => {
    // 只催促画布重绘；phase 由合成循环在真正拿到主轨首帧（videoWidth > 0）后才切到 ready，
    // 避免备用轨提前 loadeddata 就把加载遮罩撤掉并启动后台抽帧。
    useEditor.getState().bumpRevision();
  };

  const onVideoError = (e: React.SyntheticEvent<HTMLVideoElement>) => {
    const el = e.currentTarget;
    const mediaErr = el.error;
    const msg = mediaErrorMessage(mediaErr?.code, mediaErr?.message);
    setPhase("error");
    setPhaseError(prepErrorRef.current ? `${msg}；兼容预览生成失败：${prepErrorRef.current}` : msg);
    useEditor.getState().setPlaying(false);
    engineRef.current?.reset();
  };

  const loadingText =
    phase === "preparing"
      ? "正在准备流畅预览（高清或特殊编码素材仅首次自动优化，之后秒开）…"
      : "正在载入视频…";

  return (
    <div className={`monitor ${fullscreen ? "is-fullscreen" : ""}`}>
      <div className="monitor-area" ref={areaRef}>
        <div
          className={`stage-shadow ${picking ? "is-picking" : ""}`}
          style={{ width: size.w, height: size.h, background: `linear-gradient(${project.scene.bgAngle}deg, ${project.scene.bgFrom}, ${project.scene.bgTo})` }}
          onClick={picking ? pickFocus : undefined}
        >
          <canvas
            key={rendererKind === "webgl" ? "stage-gl" : "stage-2d"}
            ref={canvasRef}
            data-renderer={rendererKind === "webgl" ? "webgl2" : "canvas2d"}
            className={`stage-canvas ${picking ? "is-picking" : ""}`}
            style={{ width: size.w, height: size.h }}
          />
          {rendererKind === "webgl" && (
            <canvas
              key="stage-overlay"
              ref={overlayRef}
              className="stage-overlay"
              style={{ width: size.w, height: size.h }}
            />
          )}
        </div>
        {phase !== "ready" && (
          <div className="stage-status">
            <div className={`stage-status-card ${phase === "error" ? "is-error" : ""}`}>
              {phase === "error" ? (
                <>
                  <div className="stage-error-title">
                    <AlertTriangle size={16} />
                    预览加载失败
                  </div>
                  <p className="stage-error-detail">{phaseError || "视频无法在预览中播放"}</p>
                  <button type="button" className="mini-btn stage-retry" onClick={retryMedia}>
                    <RefreshCw size={12} /> 重新加载
                  </button>
                </>
              ) : (
                <>
                  <span className="stage-spinner" />
                  <span>{loadingText}</span>
                </>
              )}
            </div>
          </div>
        )}
        {phase === "ready" && waiting && (
          <div className="stage-waiting">
            <span className="stage-spinner" />
            {playing ? "缓冲中…" : "正在定位…"}
          </div>
        )}
        {picking && (
          <div className="stage-pick-hint">
            <Crosshair size={13} /> 拾取焦点：在画面上点一下 · Esc 退出
          </div>
        )}
        <div className="stage-badges">
          <span className="stage-badge mono">{project.scene.ratio}</span>
          <span className="stage-badge">
            <LiveTimecode fps={project.asset.fps} />
          </span>
        </div>
        <button
          type="button"
          className="stage-full-btn"
          onClick={() => setFullscreen((v) => !v)}
          title={fullscreen ? "退出专注看片" : "专注看片"}
        >
          <Maximize2 size={14} />
        </button>
      </div>

      <div className="transport">
        <div className="transport-left mono">
          <span>
            <LiveTimecode fps={project.asset.fps} />
          </span>
          <span className="dim">/ {fmtTimecode(total, project.asset.fps)}</span>
        </div>
        <div className="transport-center">
          <button type="button" className="icon-btn" onClick={() => step(-1)} title="上一帧 ←">
            <SkipBack size={16} />
          </button>
          <button type="button" className="play-btn" onClick={togglePlay} title="播放 / 暂停（空格）">
            {playing ? <Pause size={18} fill="currentColor" /> : <Play size={18} fill="currentColor" />}
          </button>
          <button type="button" className="icon-btn" onClick={() => step(1)} title="下一帧 →">
            <SkipForward size={16} />
          </button>
        </div>
        <div className="transport-right">
          <button
            type="button"
            className={`pick-btn ${picking ? "is-active" : ""}`}
            onClick={() => {
              if (!picking && project.zoom.mode === "push") {
                toast("当前是「缓慢推进」模式，不按点击聚焦；切成经典或连续再拾取焦点", "info");
                return;
              }
              const next = !useEditor.getState().pickingFocus;
              useEditor.getState().setPickingFocus(next);
              toast(next ? "在预览画面上点一下，就在当前时刻落一个聚焦点" : "已退出拾取焦点", "info");
            }}
            title="在预览画面上点选聚焦点"
          >
            <Crosshair size={14} />
            <span>{picking ? "正在拾取" : "拾取焦点"}</span>
          </button>
          <button type="button" className={`speed-btn mono ${speed !== 1 ? "is-active" : ""}`} onClick={cycleSpeed} title="预览倍速">
            {speed}×
          </button>
          <button type="button" className={`icon-btn ${loop ? "is-on" : ""}`} onClick={() => setLoop((v) => !v)} title="循环回看">
            <Repeat size={15} />
          </button>
          <button type="button" className="icon-btn" onClick={() => setMuted((v) => !v)} title="静音">
            {muted || volume === 0 ? <VolumeX size={15} /> : <Volume2 size={15} />}
          </button>
          <input
            type="range"
            className="slider slider-volume"
            min={0}
            max={1}
            step={0.01}
            value={muted ? 0 : volume}
            onChange={(e) => {
              setVolume(Number(e.target.value));
              setMuted(false);
            }}
            aria-label="监听音量"
          />
        </div>
      </div>

      <div className="monitor-scrub" onClick={seekTo}>
        <LiveScrubFill total={total} />
        {project.clicks
          .filter((c) => c.enabled)
          .map((c) => {
            const tl = sourceToTimeline(project, c.t, c.assetIndex ?? 0);
            if (tl === null) return null;
            return <span key={c.id} className="scrub-tick" style={{ left: `${(tl / Math.max(total, 0.01)) * 100}%` }} />;
          })}
      </div>

      <audio ref={musicRef} src={musicUrl ?? undefined} className="hidden-media" preload="auto" />
      <video
        ref={videoRef}
        className="hidden-media"
        playsInline
        preload="auto"
        crossOrigin="anonymous"
        onLoadedMetadata={() => useEditor.getState().bumpRevision()}
        onLoadedData={onVideoReady}
        onSeeked={() => useEditor.getState().bumpRevision()}
        onError={onVideoError}
      />
      <video
        ref={altVideoRef}
        className="hidden-media"
        playsInline
        preload="auto"
        crossOrigin="anonymous"
        onLoadedMetadata={() => useEditor.getState().bumpRevision()}
        onLoadedData={onVideoReady}
        onSeeked={() => useEditor.getState().bumpRevision()}
        onError={onVideoError}
      />
    </div>
  );
}

/** 只让时间文本跟着播放头刷新，避免整个 Monitor 在播放时每帧重渲染。 */
function LiveTimecode({ fps }: { fps: number }) {
  const t = useEditor((s) => s.t);
  return <>{fmtTimecode(t, fps)}</>;
}

function LiveScrubFill({ total }: { total: number }) {
  const t = useEditor((s) => s.t);
  return <div className="monitor-scrub-fill" style={{ width: `${total ? (t / total) * 100 : 0}%` }} />;
}
