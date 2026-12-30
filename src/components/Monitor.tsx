import { useEffect, useRef, useState } from "react";
import { Crosshair, Maximize2, Pause, Play, Repeat, SkipBack, SkipForward, Volume2, VolumeX } from "lucide-react";
import { useEditor } from "../store/editor";
import { useMedia } from "../store/media";
import { api } from "../lib/tauri";
import { renderStage } from "../lib/compose";
import { computeLayout, newId, ratioInfo } from "../lib/scene";
import { clamp, sourceToTimeline, timelineDuration, timelineHits, timelineToSource, visibleRect, zoomAt } from "../lib/zoom";
import { generateThumbs, getCachedThumbs } from "../lib/thumbs";
import { fmtTimecode } from "../lib/format";
import { useApp } from "../store/app";
import type { Project } from "../lib/types";

const SPEEDS = [0.5, 1, 1.5, 2];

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
  const url = useMedia((s) => s.url);
  const t = useEditor((s) => s.t);
  const playing = useEditor((s) => s.playing);
  const speed = useEditor((s) => s.speed);
  const picking = useEditor((s) => s.pickingFocus);
  const toast = useApp((s) => s.toast);

  const videoRef = useRef<HTMLVideoElement>(null);
  const altVideoRef = useRef<HTMLVideoElement>(null);
  const musicRef = useRef<HTMLAudioElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const internal = useRef(false);
  const syncRef = useRef<(p: Project, tNow: number, isPlaying: boolean, previewSpeed: number, vol: number, mutedNow: boolean) => void>(() => {});
  const [size, setSize] = useState({ w: 640, h: 360 });
  const [muted, setMuted] = useState(false);
  const [volume, setVolume] = useState(0.9);
  const [loop, setLoop] = useState(false);
  const [fullscreen, setFullscreen] = useState(false);
  const [bgImage, setBgImage] = useState<HTMLImageElement | null>(null);
  const [musicUrl, setMusicUrl] = useState<string | null>(null);
  const ratio = ratioInfo(project.scene.ratio);
  const total = timelineDuration(project);

  const syncVideos = (
    p: Project,
    tNow: number,
    isPlaying: boolean,
    previewSpeed: number,
    vol: number,
    mutedNow: boolean
  ) => {
    const main = videoRef.current;
    const alt = altVideoRef.current;
    if (!main) return;
    const { hits, transition } = timelineHits(p.segments, tNow);
    const mainHit = hits.length ? hits[hits.length - 1] : null;
    const prevHit = transition ? transition.prev : null;
    const baseGain = clamp((p.originalVolume ?? 100) / 100, 0, 1);
    const apply = (el: HTMLVideoElement | null, hit: typeof mainHit, gain: number) => {
      if (!el) return;
      if (!hit) {
        el.pause();
        return;
      }
      const wantGain = gain * baseGain;
      el.muted = mutedNow || p.audioMute || wantGain <= 0.001;
      el.volume = clamp(vol * wantGain, 0, 1);
      try {
        el.playbackRate = clamp(previewSpeed * hit.span.speed, 0.0625, 16);
        // 变速预览保持原音高（Chromium / WebView 默认开启，这里显式固定）
        (el as HTMLVideoElement & { preservesPitch?: boolean }).preservesPitch = true;
      } catch {
        /* noop */
      }
      const want = clamp(hit.sourceT, 0, Math.max(0, p.asset.duration));
      if (!isPlaying) {
        try {
          if (Math.abs(el.currentTime - want) > 0.015) el.currentTime = want;
        } catch {
          /* noop */
        }
        el.pause();
        return;
      }
      const drift = Math.abs(el.currentTime - want);
      if (drift > 0.12) {
        try {
          el.currentTime = want;
        } catch {
          /* noop */
        }
      }
      if (el.paused) void el.play().catch(() => {});
    };
    apply(main, mainHit, transition ? transition.progress : 1);
    if (alt) apply(alt, prevHit, transition ? 1 - transition.progress : 0);
  };
  syncRef.current = syncVideos;

  // 载入视频 URL 与缩略图
  useEffect(() => {
    let alive = true;
    useMedia.getState().reset(project.id);
    useEditor.getState().setPlaying(false);
    void (async () => {
      try {
        const u = await api.projectVideoUrl(project);
        if (!alive) return;
        useMedia.getState().setUrl(u);
        const cached = getCachedThumbs(u, project.asset.duration, 12);
        if (cached) {
          useMedia.getState().setThumbs(cached);
        } else {
          const thumbs = await generateThumbs(u, project.asset.duration, 12);
          if (alive) useMedia.getState().setThumbs(thumbs);
        }
      } catch {
        /* 无法加载视频时仍展示背景 */
      }
    })();
    return () => {
      alive = false;
    };
  }, [project.id, project.asset.file, project.asset.duration]);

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

  // 预览音量 / 播放状态变化时立即同步双路视频与配乐
  useEffect(() => {
    const st = useEditor.getState();
    const p = st.project;
    if (!p) return;
    syncRef.current(p, st.t, st.playing, st.speed, volume, muted);
    const m = musicRef.current;
    if (!m) return;
    const dur = timelineDuration(p);
    m.volume = clamp(((p.music?.volume ?? 80) / 100) * volume * musicGain(p.music, st.t, dur), 0, 1);
    m.muted = muted;
    m.playbackRate = st.speed;
  }, [project, volume, muted, url, speed, musicUrl]);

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

  // 播放 / 暂停
  useEffect(() => {
    const st = useEditor.getState();
    const p = st.project;
    if (!p) return;
    if (playing) {
      const dur = timelineDuration(p);
      if (dur > 0 && st.t >= dur - 0.03) st.setT(0);
    }
    const cur = useEditor.getState();
    syncRef.current(p, cur.t, playing, cur.speed, volume, muted);
    const m = musicRef.current;
    if (!m || !musicUrl) return;
    if (!playing) {
      m.pause();
      return;
    }
    try {
      const md = m.duration;
      m.currentTime = md > 0 && Number.isFinite(md) ? cur.t % md : 0;
    } catch {
      /* noop */
    }
    m.playbackRate = cur.speed;
    void m.play().catch(() => {});
  }, [playing, url, musicUrl]);

  // 外部拖动播放头时，双路视频与配乐立即跟随
  useEffect(() => {
    const unsub = useEditor.subscribe((state, prev) => {
      if (internal.current) return;
      const projectChanged = state.project !== prev.project;
      if (state.t === prev.t && !projectChanged && state.playing === prev.playing && state.speed === prev.speed) return;
      const p = state.project;
      if (!p) return;
      syncRef.current(p, state.t, state.playing, state.speed, volume, muted);
      const m = musicRef.current;
      if (m && m.readyState >= 1 && Number.isFinite(m.duration) && m.duration > 0) {
        try {
          m.currentTime = ((state.t % m.duration) + m.duration) % m.duration;
          m.playbackRate = state.speed;
          if (state.playing && m.paused) void m.play().catch(() => {});
        } catch {
          /* noop */
        }
      }
    });
    return unsub;
  }, [volume, muted]);

  // 合成循环：成片时钟按真实时间推进（含预览倍速），双路视频各自同步到当前片段源时间
  useEffect(() => {
    let raf = 0;
    let lastKey = "";
    let lastWall = performance.now();
    const loopFn = (now: number) => {
      raf = requestAnimationFrame(loopFn);
      const st = useEditor.getState();
      let p = st.project;
      const cv = canvasRef.current;
      if (!p || !cv) return;
      const ctx = cv.getContext("2d");
      if (!ctx) return;

      const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
      const cw = Math.max(640, Math.min(1920, Math.round(size.w * dpr)));
      const ch = Math.max(360, Math.round(cw / ratioInfo(p.scene.ratio).value));
      if (cv.width !== cw || cv.height !== ch) {
        cv.width = cw;
        cv.height = ch;
        lastKey = "";
      }

      if (st.playing) {
        const totalDur = timelineDuration(p);
        const dt = Math.min(0.25, Math.max(0, (now - lastWall) / 1000)) * st.speed;
        lastWall = now;
        if (totalDur > 0) {
          let nt = st.t + dt;
          let stop = false;
          if (nt >= totalDur) {
            if (loop) nt = 0;
            else {
              nt = totalDur;
              stop = true;
            }
          }
          internal.current = true;
          useEditor.setState({ t: nt, revision: st.revision + 1 });
          internal.current = false;
          syncRef.current(p, nt, !stop, st.speed, volume, muted);
          if (stop) {
            st.setPlaying(false);
            const v = videoRef.current;
            const av = altVideoRef.current;
            v?.pause();
            av?.pause();
          }
        }
        lastWall = now;
      } else {
        lastWall = now;
      }

      const nowSt = useEditor.getState();
      p = nowSt.project!;
      const nowT = nowSt.t;

      // 配乐：循环对齐 + 淡入淡出 + 音量 + 预览倍速
      const m = musicRef.current;
      const musicDur = m && Number.isFinite(m.duration) ? m.duration : 0;
      if (m && musicUrl) {
        const totalDur = timelineDuration(p);
        m.volume = clamp(((p.music?.volume ?? 80) / 100) * volume * musicGain(p.music, nowT, totalDur), 0, 1);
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

      const v = videoRef.current;
      const av = altVideoRef.current;
      const key = `${nowSt.revision}|${nowT.toFixed(4)}|${v?.currentTime.toFixed(4)}|${v?.readyState}|${av?.currentTime.toFixed(4)}|${av?.readyState}|${cw}`;
      if (key === lastKey) return;
      lastKey = key;
      renderStage(ctx, cw, ch, v && v.readyState >= 2 ? v : null, p, nowT, {
        selectedCaptionId: nowSt.selectedCaptionId,
        bgImage,
        altSource: av && av.readyState >= 2 ? av : null,
      });
    };
    raf = requestAnimationFrame(loopFn);
    return () => cancelAnimationFrame(raf);
  }, [size.w, size.h, loop, bgImage, volume, muted, musicUrl]);

  /** 拾取焦点模式：在画面上点一下，按当前取景换算回源坐标，在当前时刻落一个聚焦点。 */
  const pickFocus = (e: React.MouseEvent<HTMLCanvasElement>) => {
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
    const srcAspect = p.asset.width / Math.max(1, p.asset.height);
    const layout = computeLayout(rect.width, rect.height, p.scene, srcAspect);
    const content = layout.content;
    const nx = (u * rect.width - content.x) / Math.max(1, content.w);
    const ny = (v * rect.height - content.y) / Math.max(1, content.h);
    if (nx < 0 || nx > 1 || ny < 0 || ny > 1) {
      toast("请点在画面内容区域内，圆角外的留白不算", "info");
      return;
    }
    const sample = zoomAt(hit.sourceT, p.clicks, p.zoom, st.t, timelineDuration(p));
    const vis = visibleRect(sample);
    const sx = clamp(vis.x + nx * vis.w, 0, 1);
    const sy = clamp(vis.y + ny * vis.h, 0, 1);
    st.setPlaying(false);
    st.mutate((d) => {
      d.clicks.push({ id: newId("clk"), t: hit.sourceT, x: sx, y: sy, button: "left", enabled: true });
      d.clicks.sort((a, b) => a.t - b.t);
    });
    toast(
      p.zoom.enabled
        ? `已在 ${fmtTimecode(hit.sourceT)} 附近添加聚焦点（${Math.round(sx * 100)}% · ${Math.round(sy * 100)}%）`
        : "已添加聚焦点；自动运镜关闭中，打开后就会推近",
      "ok"
    );
  };

  const togglePlay = () => {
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

  return (
    <div className={`monitor ${fullscreen ? "is-fullscreen" : ""}`}>
      <div className="monitor-area" ref={areaRef}>
        <div
          className="stage-shadow"
          style={{ width: size.w, height: size.h, background: `linear-gradient(${project.scene.bgAngle}deg, ${project.scene.bgFrom}, ${project.scene.bgTo})` }}
        >
          <canvas
            ref={canvasRef}
            className={`stage-canvas ${picking ? "is-picking" : ""}`}
            style={{ width: size.w, height: size.h }}
            onClick={picking ? pickFocus : undefined}
          />
        </div>
        {picking && (
          <div className="stage-pick-hint">
            <Crosshair size={13} /> 拾取焦点：在画面上点一下 · Esc 退出
          </div>
        )}
        <div className="stage-badges">
          <span className="stage-badge mono">{project.scene.ratio}</span>
          <span className="stage-badge">{fmtTimecode(t, project.asset.fps)}</span>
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
          <span>{fmtTimecode(t, project.asset.fps)}</span>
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
        <div className="monitor-scrub-fill" style={{ width: `${total ? (t / total) * 100 : 0}%` }} />
        {project.clicks
          .filter((c) => c.enabled)
          .map((c) => {
            const tl = sourceToTimeline(project, c.t);
            if (tl === null) return null;
            return <span key={c.id} className="scrub-tick" style={{ left: `${(tl / Math.max(total, 0.01)) * 100}%` }} />;
          })}
      </div>

      <audio ref={musicRef} src={musicUrl ?? undefined} className="hidden-media" preload="auto" />
      <video
        ref={videoRef}
        src={url ?? undefined}
        className="hidden-media"
        playsInline
        preload="auto"
        onLoadedMetadata={(e) => {
          const v = e.currentTarget;
          try {
            v.currentTime = 0;
          } catch {
            /* noop */
          }
          useEditor.getState().bumpRevision();
        }}
        onLoadedData={() => useEditor.getState().bumpRevision()}
        onSeeked={() => useEditor.getState().bumpRevision()}
      />
      <video
        ref={altVideoRef}
        src={url ?? undefined}
        className="hidden-media"
        playsInline
        preload="auto"
        onLoadedData={() => useEditor.getState().bumpRevision()}
        onSeeked={() => useEditor.getState().bumpRevision()}
      />
    </div>
  );
}