import { useEffect, useRef, useState } from "react";
import { Crosshair, Maximize2, Pause, Play, Repeat, SkipBack, SkipForward, Volume2, VolumeX } from "lucide-react";
import { useEditor } from "../store/editor";
import { useMedia } from "../store/media";
import { api } from "../lib/tauri";
import { renderStage } from "../lib/compose";
import { computeLayout, newId, ratioInfo } from "../lib/scene";
import { clamp, sourceToTimeline, timelineDuration, timelineToSource, visibleRect, zoomAt } from "../lib/zoom";
import { generateThumbs, getCachedThumbs } from "../lib/thumbs";
import { fmtTimecode } from "../lib/format";
import { useApp } from "../store/app";

const SPEEDS = [0.5, 1, 1.5, 2];

export function Monitor() {
  const project = useEditor((s) => s.project)!;
  const url = useMedia((s) => s.url);
  const t = useEditor((s) => s.t);
  const playing = useEditor((s) => s.playing);
  const speed = useEditor((s) => s.speed);
  const picking = useEditor((s) => s.pickingFocus);
  const toast = useApp((s) => s.toast);

  const videoRef = useRef<HTMLVideoElement>(null);
  const musicRef = useRef<HTMLAudioElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const internal = useRef(false);
  const playSeg = useRef(0);
  const [size, setSize] = useState({ w: 640, h: 360 });
  const [muted, setMuted] = useState(false);
  const [volume, setVolume] = useState(0.9);
  const [loop, setLoop] = useState(false);
  const [fullscreen, setFullscreen] = useState(false);
  const [bgImage, setBgImage] = useState<HTMLImageElement | null>(null);
  const [musicUrl, setMusicUrl] = useState<string | null>(null);
  const ratio = ratioInfo(project.scene.ratio);
  const total = timelineDuration(project);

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

  // 配乐跟随播放 / 暂停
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
  }, [playing, musicUrl]);

  // 配乐音量 / 静音 / 倍速跟随预览控件
  useEffect(() => {
    const m = musicRef.current;
    if (!m) return;
    m.volume = clamp(((project.music?.volume ?? 80) / 100) * volume, 0, 1);
    m.muted = muted;
    m.playbackRate = speed;
  }, [project.music?.volume, volume, muted, speed, musicUrl]);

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

  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    v.volume = volume;
    v.muted = muted || project.audioMute;
  }, [volume, muted, url, project.audioMute]);

  useEffect(() => {
    const v = videoRef.current;
    if (v) v.playbackRate = speed;
  }, [speed, playing, url]);

  // 播放 / 暂停
  useEffect(() => {
    const v = videoRef.current;
    if (!v || !url) return;
    if (!playing) {
      v.pause();
      return;
    }
    const st = useEditor.getState();
    const p = st.project;
    if (!p) return;
    const dur = timelineDuration(p);
    let startT = st.t;
    if (startT >= dur - 0.03) {
      startT = 0;
      internal.current = true;
      useEditor.setState({ t: 0, revision: st.revision + 1 });
      internal.current = false;
    }
    const hit = timelineToSource(p.segments, startT);
    if (!hit) {
      st.setPlaying(false);
      return;
    }
    playSeg.current = hit.index;
    try {
      if (Math.abs(v.currentTime - hit.sourceT) > 0.025) v.currentTime = hit.sourceT;
    } catch {
      /* noop */
    }
    v.playbackRate = st.speed;
    void v.play().catch(() => useEditor.getState().setPlaying(false));
  }, [playing, url]);

  // 外部拖动播放头时，让视频跟随
  useEffect(() => {
    const unsub = useEditor.subscribe((state, prev) => {
      if (state.t === prev.t || internal.current) return;
      const p = state.project;
      const v = videoRef.current;
      if (!p || !v) return;
      const hit = timelineToSource(p.segments, state.t);
      if (!hit) return;
      playSeg.current = hit.index;
      if (Math.abs(v.currentTime - hit.sourceT) > 0.018) {
        try {
          v.currentTime = hit.sourceT;
        } catch {
          /* noop */
        }
      }
      if (state.playing) {
        v.playbackRate = state.speed;
        void v.play().catch(() => {});
      }
      const m = musicRef.current;
      if (m && m.readyState >= 1 && Number.isFinite(m.duration) && m.duration > 0) {
        try {
          m.currentTime = ((state.t % m.duration) + m.duration) % m.duration;
          m.playbackRate = state.speed;
        } catch {
          /* noop */
        }
      }
    });
    return unsub;
  }, []);

  // 合成循环
  useEffect(() => {
    let raf = 0;
    let lastKey = "";
    const loopFn = () => {
      raf = requestAnimationFrame(loopFn);
      const st = useEditor.getState();
      const p = st.project;
      const v = videoRef.current;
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

      // 视频播放 → 成片时间
      if (st.playing && v && v.readyState >= 2) {
        let segs = p.segments;
        let idx = playSeg.current;
        if (!segs[idx]) {
          st.setPlaying(false);
        } else {
          const seg = segs[idx];
          if (v.currentTime >= seg.end - 0.018) {
            if (idx + 1 < segs.length) {
              playSeg.current = idx + 1;
              try {
                v.currentTime = segs[idx + 1].start;
              } catch {
                /* noop */
              }
            } else if (loop) {
              playSeg.current = 0;
              try {
                v.currentTime = segs[0].start;
              } catch {
                /* noop */
              }
              void v.play().catch(() => {});
            } else {
              internal.current = true;
              const dur = timelineDuration(p);
              useEditor.setState({ t: dur, revision: st.revision + 1 });
              internal.current = false;
              st.setPlaying(false);
              v.pause();
            }
          } else {
            let acc = 0;
            for (let i = 0; i < idx; i++) acc += segs[i].end - segs[i].start;
            const tt = clamp(acc + (v.currentTime - seg.start), 0, timelineDuration(p));
            if (Math.abs(tt - st.t) > 0.002) {
              internal.current = true;
              useEditor.setState({ t: tt, revision: st.revision + 1 });
              internal.current = false;
            }
          }
        }
      }

      const now = useEditor.getState();

      // 配乐与成片时间对齐：循环播放，漂移超过 0.28s 时拉回
      const m = musicRef.current;
      const musicDur = m && Number.isFinite(m.duration) ? m.duration : 0;
      if (m && now.playing && musicDur > 0.1) {
        const want = ((now.t % musicDur) + musicDur) % musicDur;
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
      }

      const key = `${now.revision}|${now.t.toFixed(4)}|${v?.currentTime.toFixed(4)}|${v?.readyState}|${v?.videoWidth}|${cw}`;
      if (key === lastKey) return;
      lastKey = key;
      renderStage(ctx, cw, ch, v && v.readyState >= 2 ? v : null, p, now.t, {
        selectedCaptionId: now.selectedCaptionId,
        bgImage,
      });
    };
    loopFn();
    return () => cancelAnimationFrame(raf);
  }, [size.w, size.h, loop, bgImage]);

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
        muted={muted || project.audioMute}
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
    </div>
  );
}