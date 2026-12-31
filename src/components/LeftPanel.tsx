import { useMemo, useState } from "react";
import {
  Bookmark,
  Captions as CaptionsIcon,
  Check,
  Clock3,
  Crosshair,
  Download,
  FileUp,
  Film,
  Flag,
  FolderOpen,
  Layers,
  Music,
  MousePointer2,
  Plus,
  Scissors,
  Sparkles,
  Trash2,
  Upload,
  Wand2,
  X,
} from "lucide-react";
import { useEditor } from "../store/editor";
import { useMedia } from "../store/media";
import { useApp } from "../store/app";
import { api } from "../lib/tauri";
import { buildZoomSessions, clamp, sourceToTimeline, timelineDuration, timelineToSource } from "../lib/zoom";
import { defaultSegment } from "../lib/timeline";
import { fmtClock, fmtDuration, fmtTimecode, safeFileName } from "../lib/format";
import { ratioInfo, BACKGROUNDS, newId } from "../lib/scene";
import { allPresets, isBuiltinPreset, loadUserPresets, makeUserPreset, MAX_USER_PRESETS, saveUserPresets } from "../lib/presets";
import { parseSrt, toSrt } from "../lib/srt";
import { Toggle } from "./ui";
import { LibraryBrowser } from "./LibraryBrowser";
import type { ScenePreset } from "../lib/types";

const ZOOM_QUICK = [
  { name: "讲解型", desc: "1.8× · 停留 3.2s · 柔和", scale: 1.8, dwell: 3.2, easing: "gentle" as const },
  { name: "教程型", desc: "1.9× · 停留 2.4s · 丝滑", scale: 1.9, dwell: 2.4, easing: "silky" as const },
  { name: "快节奏", desc: "2.1× · 停留 1.6s · 迅捷", scale: 2.1, dwell: 1.6, easing: "snappy" as const },
];

function MediaPanel() {
  const project = useEditor((s) => s.project)!;
  const thumbs = useMedia((s) => s.thumbs);
  const toast = useApp((s) => s.toast);

  return (
    <div className="panel-scroll">
      <div className="panel-head">
        <h3>素材</h3>
        <span className="panel-tag">本段创作</span>
      </div>

      <div className="asset-card">
        <div className="asset-thumb">
          {thumbs[0] ? <img src={thumbs[0]} alt="" draggable={false} /> : <Sparkles size={22} />}
          <span className="asset-dur mono">{fmtClock(project.asset.duration)}</span>
        </div>
        <div className="asset-info">
          <div className="asset-name">{project.name}</div>
          <div className="asset-meta mono">
            {project.asset.width}×{project.asset.height} · {project.asset.fps} fps
          </div>
          <div className="asset-tags">
            <span className="mini-tag">{project.scene.ratio}</span>
            <span className="mini-tag">{project.asset.hasAudio ? "含原声" : "无原声"}</span>
            <span className="mini-tag">{project.segments.length} 段画面</span>
          </div>
        </div>
      </div>

      {project.asset.hasAudio && (
        <div className="music-card">
          <div className="music-card-head">
            <div className="music-card-title">
              <Music size={14} />
              原声音量
              {project.audioMute && <span className="mini-tag">已静音</span>}
            </div>
            <span className="mono music-volume-val">{project.audioMute ? "静音" : `${Math.round(project.originalVolume ?? 100)}%`}</span>
          </div>
          <div className="music-volume">
            <span>原声</span>
            <input
              type="range"
              min={0}
              max={200}
              step={1}
              value={Math.round(project.originalVolume ?? 100)}
              disabled={project.audioMute}
              aria-label="原声音量"
              onChange={(e) =>
                useEditor.getState().mutate(
                  (d) => {
                    d.originalVolume = Number(e.target.value);
                  },
                  { coalesce: "original-volume" },
                )
              }
            />
            <span className="mono music-volume-val">{Math.round(project.originalVolume ?? 100)}%</span>
          </div>
          <p className="music-hint">100% 为原始响度，最高可放大到 200%；转场处两段原声会随画面交叉淡化。</p>
        </div>
      )}

      <div className="panel-section-head">
        <div className="panel-section-title">
          <MousePointer2 size={14} />
          点击记录
          <em className="mono">{project.clicks.length}</em>
        </div>
        <span className="panel-section-sub">开关决定是否生成运镜</span>
      </div>

      {project.clicks.length === 0 ? (
        <div className="panel-empty">
          <p>这段素材还没有点击记录。</p>
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            onClick={() => {
              const hit = project.segments.length ? sourceToTimeline(project, project.segments[0].start + 0.5) : null;
              useEditor.getState().mutate((d) => {
                d.clicks.push({
                  id: newId("clk"),
                  t: project.segments[0].start + Math.min(0.5, project.asset.duration / 2),
                  x: 0.5,
                  y: 0.5,
                  button: "left",
                  enabled: true,
                });
              });
              if (hit !== null) useEditor.getState().setT(hit);
            }}
          >
            <Plus size={13} /> 添加一次手动缩放
          </button>
        </div>
      ) : (
        <div className="click-list">
          {project.clicks
            .slice()
            .sort((a, b) => a.t - b.t)
            .map((c, idx) => {
              const tl = sourceToTimeline(project, c.t);
              return (
                <div
                  key={c.id}
                  className={`click-row ${c.enabled ? "" : "is-off"} ${tl === null ? "is-cut" : ""}`}
                  onClick={() => useEditor.getState().jumpToSource(c.t)}
                  title={tl === null ? "所在片段已被剪掉" : "点击跳转到这次运镜"}
                >
                  <span className="click-idx mono">{String(idx + 1).padStart(2, "0")}</span>
                  <div className="click-main">
                    <span className="click-time mono">{fmtTimecode(tl ?? c.t)}</span>
                    <span className="click-pos mono">
                      位置 {Math.round(c.x * 100)}% · {Math.round(c.y * 100)}%
                    </span>
                  </div>
                  <div onClick={(e) => e.stopPropagation()}>
                    <Toggle
                      checked={c.enabled}
                      label="启用运镜"
                      onChange={(v) =>
                        useEditor.getState().mutate((d) => {
                          const item = d.clicks.find((x) => x.id === c.id);
                          if (item) item.enabled = v;
                        })
                      }
                    />
                  </div>
                </div>
              );
            })}
        </div>
      )}

      <div className="panel-section-head">
        <div className="panel-section-title">
          <Flag size={14} />
          标记
          <em className="mono">{project.markers.length}</em>
        </div>
        <button type="button" className="mini-btn" onClick={() => useEditor.getState().addMarker()}>
          <Plus size={12} /> 添加
        </button>
      </div>
      {project.markers.length === 0 ? (
        <div className="panel-empty is-plain">按 M 或点「添加」，把重要的位置记在时间尺上。</div>
      ) : (
        <div className="marker-list">
          {project.markers
            .slice()
            .sort((a, b) => a.t - b.t)
            .map((m) => (
              <div
                key={m.id}
                className={`marker-row ${useEditor.getState().selectedMarkerId === m.id ? "is-selected" : ""}`}
                onClick={() => {
                  useEditor.getState().selectMarker(m.id);
                  useEditor.getState().setT(m.t, false);
                }}
              >
                <Bookmark size={13} />
                <input
                  className="marker-input"
                  value={m.label ?? ""}
                  placeholder="给它起个名字"
                  onClick={(e) => e.stopPropagation()}
                  onChange={(e) =>
                    useEditor.getState().mutate(
                      (d) => {
                        const item = d.markers.find((x) => x.id === m.id);
                        if (item) item.label = e.target.value;
                      },
                      { coalesce: `marker-label-${m.id}` }
                    )
                  }
                />
                <span className="marker-time mono">{fmtClock(m.t)}</span>
                <button
                  type="button"
                  className="icon-btn icon-btn-sm"
                  onClick={(e) => {
                    e.stopPropagation();
                    useEditor.getState().mutate((d) => {
                      d.markers = d.markers.filter((x) => x.id !== m.id);
                    });
                  }}
                  aria-label="删除标记"
                >
                  <X size={12} />
                </button>
              </div>
            ))}
        </div>
      )}

      <div className="panel-tip">
        <Scissors size={13} />
        <span>
          在时间线上按 <kbd className="kbd">S</kbd> 切开、<kbd className="kbd">D</kbd> 删除选中片段，字幕与标记会自动对齐。
        </span>
      </div>
      <button
        type="button"
        className="btn btn-ghost btn-block"
        onClick={() => {
          void (async () => {
            const file = await api.projectFilePath(project);
            if (!file) {
              toast("浏览器演示模式没有本地工程文件夹，桌面端可以直接打开", "info");
              return;
            }
            try {
              await api.revealInFolder(file);
            } catch (err) {
              toast(`无法打开工程文件夹：${String(err)}`, "warn");
            }
          })();
        }}
      >
        <FolderOpen size={14} /> 在文件夹中显示工程
      </button>
    </div>
  );
}

function CaptionsPanel() {
  const project = useEditor((s) => s.project)!;
  const t = useEditor((s) => s.t);
  const selectedCaptionId = useEditor((s) => s.selectedCaptionId);
  const toast = useApp((s) => s.toast);

  const onImport = async () => {
    try {
      const path = await api.pickTextFile(["srt"]);
      if (!path) {
        if (api.mode === "browser") toast("浏览器演示模式无法读取本地 SRT，请在桌面端使用", "info");
        return;
      }
      const content = await api.readTextFile(path);
      const caps = parseSrt(content);
      if (!caps.length) {
        toast("没有在文件里找到字幕", "warn");
        return;
      }
      useEditor.getState().mutate((d) => {
        d.captions = [...d.captions, ...caps].sort((a, b) => a.start - b.start);
      });
      toast(`已导入 ${caps.length} 条字幕`, "ok");
    } catch (err) {
      toast(`导入字幕失败：${String(err)}`, "warn");
    }
  };

  const onExport = async () => {
    if (!project.captions.length) {
      toast("还没有可导出的字幕", "info");
      return;
    }
    try {
      const path = await api.pickSavePath(`${safeFileName(project.name)} 字幕`, "srt");
      if (!path) return;
      await api.writeTextFile(path, toSrt(project.captions));
      toast("SRT 已导出", "ok");
    } catch (err) {
      toast(`导出字幕失败：${String(err)}`, "warn");
    }
  };

  return (
    <div className="panel-scroll">
      <div className="panel-head">
        <h3>字幕</h3>
        <span className="panel-tag">{project.captions.length} 条</span>
      </div>

      <button type="button" className="btn btn-primary btn-block" onClick={() => useEditor.getState().addCaption()}>
        <Plus size={15} /> 在播放头添加字幕
      </button>
      <div className="btn-row">
        <button type="button" className="btn btn-ghost btn-sm btn-grow" onClick={() => void onImport()}>
          <FileUp size={14} /> 导入 SRT
        </button>
        <button type="button" className="btn btn-ghost btn-sm btn-grow" onClick={() => void onExport()}>
          <Download size={14} /> 导出 SRT
        </button>
      </div>

      <div className="panel-section-head">
        <div className="panel-section-title">
          <CaptionsIcon size={14} />
          全部字幕
        </div>
        <span className="panel-section-sub">点选后在右侧编辑</span>
      </div>

      {project.captions.length === 0 ? (
        <div className="panel-empty captions-empty">
          <div className="empty-ring">
            <CaptionsIcon size={20} />
          </div>
          <p>还没有字幕。</p>
          <span>把播放头移到要开口的位置，点击上面的按钮；也可以导入已有的 SRT 文件。</span>
        </div>
      ) : (
        <div className="caption-list">
          {project.captions
            .slice()
            .sort((a, b) => a.start - b.start)
            .map((c) => {
              const active = t >= c.start && t <= c.end;
              return (
                <button
                  key={c.id}
                  type="button"
                  className={`caption-row ${selectedCaptionId === c.id ? "is-selected" : ""} ${active ? "is-live" : ""}`}
                  onClick={() => useEditor.getState().selectCaption(c.id)}
                >
                  <span className="caption-row-time mono">{fmtTimecode(c.start)}</span>
                  <span className="caption-row-text">{c.text || "（空字幕）"}</span>
                  {c.text2 ? <span className="caption-row-dot" title="含第二语言" /> : null}
                </button>
              );
            })}
        </div>
      )}

      <div className="panel-tip">
        <Wand2 size={13} />
        <span>本地语音识别（Whisper）自动打轴已列入路线图；当前可用 SRT 导入或在右侧手工校对。</span>
      </div>
    </div>
  );
}

function MotionPanel() {
  const project = useEditor((s) => s.project)!;
  const selectedZoomId = useEditor((s) => s.selectedZoomId);
  const sessions = useMemo(() => buildZoomSessions(project.clicks, project.zoom), [project.clicks, project.zoom]);
  const toast = useApp((s) => s.toast);

  const addManual = () => {
    const p = useEditor.getState().project;
    if (!p) return;
    let sourceT = p.segments[0]?.start ?? 0;
    const st = useEditor.getState();
    // 把当前成片时间映射回源时间（含变速与转场重叠）
    sourceT = timelineToSource(p.segments, st.t)?.sourceT ?? p.segments[0]?.start ?? 0;
    st.mutate((d) => {
      d.clicks.push({
        id: newId("clk"),
        t: clamp(sourceT, 0, d.asset.duration),
        x: 0.5,
        y: 0.5,
        button: "left",
        enabled: true,
      });
      d.clicks.sort((a, b) => a.t - b.t);
    });
    toast("已在播放头添加一次居中聚焦点，可在「素材」里调整开关", "ok");
  };

  const pickOnPreview = () => {
    useEditor.getState().setPickingFocus(true);
    toast("现在在预览画面上点一下，就会落在准确的位置", "info");
  };

  return (
    <div className="panel-scroll">
      <div className="panel-head">
        <h3>运镜</h3>
        <span className="panel-tag">自动跟随点击</span>
      </div>

      <div className="switch-card">
        <div>
          <div className="switch-title">自动运镜</div>
          <div className="switch-sub">点击时推近到焦点，停留后缓缓回落</div>
        </div>
        <Toggle
          checked={project.zoom.enabled}
          onChange={(v) =>
            useEditor.getState().mutate((d) => {
              d.zoom.enabled = v;
            })
          }
          label="自动运镜"
        />
      </div>

      <div className="panel-section-head">
        <div className="panel-section-title">
          <Sparkles size={14} />
          运镜节奏
        </div>
      </div>
      <div className="quick-list">
        {ZOOM_QUICK.map((q) => {
          const active =
            Math.abs(project.zoom.scale - q.scale) < 0.01 &&
            Math.abs(project.zoom.dwell - q.dwell) < 0.01 &&
            project.zoom.easing === q.easing;
          return (
            <button
              key={q.name}
              type="button"
              className={`quick-row ${active ? "is-active" : ""}`}
              onClick={() =>
                useEditor.getState().mutate((d) => {
                  d.zoom.scale = q.scale;
                  d.zoom.dwell = q.dwell;
                  d.zoom.easing = q.easing;
                })
              }
            >
              <div>
                <div className="quick-name">{q.name}</div>
                <div className="quick-desc">{q.desc}</div>
              </div>
              {active && <Check size={14} />}
            </button>
          );
        })}
      </div>

      <div className="panel-section-head">
        <div className="panel-section-title">
          <MousePointer2 size={14} />
          本片运镜
          <em className="mono">{sessions.length}</em>
        </div>
        <button type="button" className="mini-btn" onClick={addManual}>
          <Plus size={12} /> 居中聚焦点
        </button>
      </div>
      <button type="button" className="btn btn-ghost btn-block motion-pick-btn" onClick={pickOnPreview}>
        <Crosshair size={14} /> 在预览画面上拾取焦点
      </button>

      {sessions.length === 0 ? (
        <div className="panel-empty">
          <p>{project.zoom.enabled ? "当前没有可用的点击来生成运镜。" : "自动运镜已关闭。"}</p>
          <span>开启后，每次点击都会推近 1.9×，相邻的点击合并成一次连续运镜。</span>
        </div>
      ) : (
        <div className="zoom-list">
          {sessions.map((s, i) => {
            const startTl = sourceToTimeline(project, s.start);
            return (
              <button
                key={s.id}
                type="button"
                className={`zoom-row ${selectedZoomId === s.id ? "is-selected" : ""}`}
                onClick={() => {
                  useEditor.getState().selectZoom(s.id);
                  if (startTl !== null) {
                    useEditor.getState().setT(startTl + 0.05, false);
                    useEditor.getState().setPlaying(false);
                  }
                }}
              >
                <span className="zoom-idx mono">{String(i + 1).padStart(2, "0")}</span>
                <div className="zoom-main">
                  <div className="zoom-title">
                    {s.clicks.length > 1 ? `${s.clicks.length} 次点击连续运镜` : "单次点击推近"}
                  </div>
                  <div className="zoom-sub mono">
                    {startTl !== null ? fmtTimecode(startTl) : "--:--"} · 停留 {project.zoom.dwell.toFixed(1)}s
                  </div>
                </div>
                <span className="zoom-scale mono">{project.zoom.scale.toFixed(1)}×</span>
              </button>
            );
          })}
        </div>
      )}

      <div className="panel-tip">
        <MousePointer2 size={13} />
        <span>选中一次运镜后，右侧可调整倍率、停留、缓动，或删除这一次运镜；拖时间线里的字幕条与画面片段手柄，也能直接改时长。</span>
      </div>
    </div>
  );
}

function ScenesPanel() {
  const project = useEditor((s) => s.project)!;
  const [presets, setPresets] = useState<ScenePreset[]>(() => allPresets());
  const [name, setName] = useState("");
  const toast = useApp((s) => s.toast);

  const applyPreset = (preset: ScenePreset) => {
    useEditor.getState().mutate((d) => {
      // 预设只切换画布风格，不覆盖当前工程的背景图片与调色参数
      const { bgImage, filterId, brightness, contrast, saturation, hue, flipH, flipV } = d.scene;
      d.scene = { ...preset.scene, bgImage, filterId, brightness, contrast, saturation, hue, flipH, flipV };
    });
    toast(`已套用「${preset.name}」`, "ok");
  };

  const saveCurrent = () => {
    const existing = loadUserPresets();
    if (existing.length >= MAX_USER_PRESETS) {
      toast(`最多保存 ${MAX_USER_PRESETS} 套自己的预设，先删掉一套再存`, "warn");
      return;
    }
    const preset = makeUserPreset(name || "我的预设", project.scene, [...presets, ...existing]);
    saveUserPresets([...existing, preset]);
    setPresets(allPresets());
    setName("");
    toast(`已存为预设「${preset.name}」`, "ok");
  };

  const removePreset = (preset: ScenePreset) => {
    const list = loadUserPresets().filter((p) => p.id !== preset.id);
    saveUserPresets(list);
    setPresets(allPresets());
    toast(`已删除预设「${preset.name}」`, "info");
  };

  const isActive = (preset: ScenePreset) => {
    const a = preset.scene;
    const b = project.scene;
    return (
      a.ratio === b.ratio &&
      a.bgFrom === b.bgFrom &&
      a.bgTo === b.bgTo &&
      Math.abs(a.bgAngle - b.bgAngle) < 0.5 &&
      Math.abs(a.padding - b.padding) < 0.01 &&
      Math.abs(a.radius - b.radius) < 0.01 &&
      Math.abs(a.shadow - b.shadow) < 0.01
    );
  };
  const userCount = presets.filter((p) => !isBuiltinPreset(p.id)).length;

  return (
    <div className="panel-scroll">
      <div className="panel-head">
        <h3>场景</h3>
        <span className="panel-tag">{ratioInfo(project.scene.ratio).label}</span>
      </div>

      <div className="panel-section-head">
        <div className="panel-section-title">
          <Layers size={14} />
          场景预设
          <em className="mono">{presets.length}</em>
        </div>
        <span className="panel-section-sub">我的预设 {userCount} / {MAX_USER_PRESETS}</span>
      </div>
      <div className="preset-grid">
        {presets.map((p) => {
          const user = !isBuiltinPreset(p.id);
          return (
            <div key={p.id} className={`preset-card ${isActive(p) ? "is-active" : ""}`}>
              <button type="button" className="preset-swatch" onClick={() => applyPreset(p)} title={`套用「${p.name}」`}>
                <div
                  className="preset-bg"
                  style={{ background: `linear-gradient(${p.scene.bgAngle}deg, ${p.scene.bgFrom}, ${p.scene.bgTo})` }}
                >
                  <div
                    className="preset-inner"
                    style={{
                      aspectRatio: ratioInfo(p.scene.ratio).value >= 1 ? `${ratioInfo(p.scene.ratio).value}` : `1 / ${1 / ratioInfo(p.scene.ratio).value}`,
                      borderRadius: `${Math.max(2, p.scene.radius * 1.1)}px`,
                    }}
                  >
                    <Sparkles size={12} />
                  </div>
                </div>
                {isActive(p) && (
                  <span className="preset-check">
                    <Check size={11} strokeWidth={3} />
                  </span>
                )}
              </button>
              <div className="preset-meta">
                <span className="preset-name">{p.name}</span>
                {user && (
                  <button type="button" className="preset-del" onClick={() => removePreset(p)} aria-label="删除预设" title={`删除预设「${p.name}」`}>
                    <Trash2 size={11} />
                  </button>
                )}
              </div>
              <div className="preset-sub mono">
                {p.scene.ratio} · {p.scene.padding}% 边距
              </div>
            </div>
          );
        })}
      </div>

      <div className="save-preset">
        <input
          className="field"
          placeholder="把当前外观存为预设，例如「我的深蓝教程」…"
          value={name}
          maxLength={14}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && saveCurrent()}
        />
        <button type="button" className="btn btn-ghost btn-sm" onClick={saveCurrent}>
          保存
        </button>
      </div>

      <div className="panel-section-head">
        <div className="panel-section-title">背景色</div>
      </div>
      <div className="bg-swatches">
        {BACKGROUNDS.map((bg) => {
          const active = project.scene.bgFrom === bg.from && project.scene.bgTo === bg.to;
          return (
            <button
              key={bg.name}
              type="button"
              className={`bg-swatch ${active ? "is-active" : ""}`}
              title={bg.name}
              onClick={() =>
                useEditor.getState().mutate((d) => {
                  d.scene.bgName = bg.name;
                  d.scene.bgFrom = bg.from;
                  d.scene.bgTo = bg.to;
                  d.scene.bgAngle = bg.angle;
                })
              }
              style={{ background: `linear-gradient(${bg.angle}deg, ${bg.from}, ${bg.to})` }}
            >
              {active && <Check size={12} />}
            </button>
          );
        })}
      </div>

      <div className="panel-tip">
        <Layers size={13} />
        <span>更细的边距、圆角、阴影与画布比例，在右侧「画布」里调整，改完可以随时存成新预设。</span>
      </div>
    </div>
  );
}

function AssistantPanel() {
  const project = useEditor((s) => s.project)!;
  const toast = useApp((s) => s.toast);

  const trimStart = () => {
    useEditor.getState().mutate((d) => {
      const first = d.segments[0];
      if (!first) return;
      const cut = Math.min(1.5, (first.end - first.start) / (first.speed || 1) - 0.5);
      if (cut > 0) first.start += cut;
    });
    useEditor.getState().setT(0);
    toast("已剪掉开头 1.5 秒的准备时间", "ok");
  };

  const chapterMarkers = () => {
    const st = useEditor.getState();
    const p = st.project;
    if (!p) return;
    const clicks = p.clicks.filter((c) => c.enabled).sort((a, b) => a.t - b.t);
    if (!clicks.length) {
      toast("还没有点击记录，暂时无法生成章节", "info");
      return;
    }
    const clusters: number[] = [clicks[0].t];
    for (let i = 1; i < clicks.length; i++) {
      if (clicks[i].t - clicks[i - 1].t > 8) clusters.push(clicks[i].t);
    }
    let added = 0;
    st.mutate((d) => {
      clusters.forEach((srcT, i) => {
        const tl = sourceToTimeline(p, srcT);
        if (tl === null) return;
        const exists = d.markers.some((m) => Math.abs(m.t - tl) < 0.6);
        if (exists) return;
        d.markers.push({ id: newId("mk"), t: tl, label: `章节 ${d.markers.length + 1}` });
        added++;
      });
      d.markers.sort((a, b) => a.t - b.t);
    });
    toast(added ? `已生成 ${added} 个章节标记` : "章节标记已经齐全", "ok");
  };

  const extendCaptions = () => {
    const p = useEditor.getState().project;
    if (!p || !p.captions.length) {
      toast("还没有字幕可以延长", "info");
      return;
    }
    useEditor.getState().mutate((d) => {
      const dur = timelineDuration(d);
      const sorted = d.captions.slice().sort((a, b) => a.start - b.start);
      sorted.forEach((c, i) => {
        const next = sorted[i + 1];
        c.end = Math.min(next ? next.start - 0.05 : dur, c.end + 0.4);
      });
    });
    toast("每条字幕已延长 0.4 秒", "ok");
  };

  const resetCuts = () => {
    useEditor.getState().mutate((d) => {
      d.segments = [defaultSegment(newId("seg"), 0, d.asset.duration)];
    });
    useEditor.getState().setT(0);
    toast("已恢复为一整段画面", "ok");
  };

  const setRatio169 = () => {
    useEditor.getState().mutate((d) => {
      d.scene.ratio = "16:9";
    });
    toast("画布已切换为 16:9 横屏", "ok");
  };

  const actions = [
    { icon: <Scissors size={15} />, title: "剪掉开头 1.5 秒", desc: "去掉按下录制后的准备动作，至少保留 0.5 秒。", run: trimStart },
    { icon: <Flag size={15} />, title: "按点击生成章节标记", desc: "点击间隔超过 8 秒就切一个新章节，落到时间尺上。", run: chapterMarkers },
    {
      icon: <CaptionsIcon size={15} />,
      title: "字幕停留 +0.4 秒",
      desc: "每条字幕多留一点阅读时间，遇到下一条自动让位。",
      run: extendCaptions,
    },
    { icon: <Layers size={15} />, title: "画布统一为 16:9", desc: "把当前工程切回横屏教程尺寸。", run: setRatio169 },
    { icon: <Trash2 size={15} />, title: "恢复完整画面", desc: "把分割过的片段重新接成一整段，保留字幕与运镜。", run: resetCuts },
  ];

  return (
    <div className="panel-scroll">
      <div className="panel-head">
        <h3>星幕助手</h3>
        <span className="panel-tag">
          <Sparkles size={11} /> 本地技能
        </span>
      </div>
      <div className="assistant-hero">
        <div className="assistant-orb">
          <Sparkles size={20} />
        </div>
        <p>
          先用本地技能把重复的粗活做掉。每一步都能 <kbd className="kbd">Ctrl+Z</kbd> 撤回，也有清晰的变化说明。
        </p>
      </div>

      <div className="assistant-list">
        {actions.map((a) => (
          <button key={a.title} type="button" className="assistant-action" onClick={a.run}>
            <span className="assistant-action-icon">{a.icon}</span>
            <span className="assistant-action-main">
              <strong>{a.title}</strong>
              <small>{a.desc}</small>
            </span>
          </button>
        ))}
      </div>

      <div className="panel-section-head">
        <div className="panel-section-title">
          <Clock3 size={14} />
          下一步：AI 剪辑
        </div>
      </div>
      <div className="assistant-roadmap">
        <div>
          <strong>自然语言改片</strong>
          <span>连接外部 CLI / MCP 助手，用一句话剪掉口误、加字幕、调运镜。</span>
        </div>
        <div>
          <strong>本地语音识别</strong>
          <span>Whisper 本机转写与双语翻译，离线也能自动打轴。</span>
        </div>
        <div className="assistant-roadmap-note">完整计划见仓库 README 的 Roadmap，先把这件小事做到不半途而废。</div>
      </div>

      <div className="panel-tip">
        <Sparkles size={13} />
        <span>当前工程：{project.captions.length} 条字幕 · {project.clicks.length} 次点击 · {fmtDuration(timelineDuration(project))}</span>
      </div>
    </div>
  );
}

function MusicPanel() {
  const project = useEditor((s) => s.project)!;
  const toast = useApp((s) => s.toast);
  const [importing, setImporting] = useState(false);
  const [refreshToken, setRefreshToken] = useState(0);

  const onImportMusic = async () => {
    if (importing) return;
    setImporting(true);
    try {
      const paths = await api.pickMediaFiles("audio");
      if (!paths.length) return;
      let firstTrack: Awaited<ReturnType<typeof api.attachLibraryMusic>> | null = null;
      let added = 0;
      let lastError = "";
      for (const path of paths) {
        try {
          const item = await api.addLibraryItem("audio", path);
          added += 1;
          if (!firstTrack) {
            firstTrack = await api.attachLibraryMusic(project.id, item.id);
          }
        } catch (err) {
          lastError = String(err);
        }
      }
      if (firstTrack) {
        const track = firstTrack;
        useEditor.getState().mutate((d) => {
          d.music = track;
        });
        toast(`已添加配乐「${track.name}」`, "ok");
      } else if (lastError) {
        toast(`添加音乐失败：${lastError}`, "warn");
      } else if (added === 0) {
        toast("没有可用的音频文件", "info");
      }
      setRefreshToken((n) => n + 1);
    } catch (err) {
      toast(`添加音乐失败：${String(err)}`, "warn");
    } finally {
      setImporting(false);
    }
  };

  return (
    <div className="panel-scroll">
      <div className="panel-head">
        <h3>音乐</h3>
        <button
          type="button"
          className="btn btn-primary btn-sm music-add-btn"
          onClick={() => void onImportMusic()}
          disabled={importing}
        >
          <Plus size={12} /> {importing ? "导入中…" : project.music ? "更换音乐" : "添加本地音乐"}
        </button>
      </div>

      <div className={`music-card ${project.music ? "has-music" : ""}`}>
        <div className="music-card-head">
          <div className="music-card-title">
            <Music size={14} />
            配乐
            {project.music && <span className="mini-tag">已添加</span>}
          </div>
        </div>
        {project.music ? (
          <>
            <div className="music-current">
              <span className="music-disc">
                <Music size={15} />
              </span>
              <div className="music-current-main">
                <div className="music-current-name" title={project.music.name}>
                  {project.music.name}
                </div>
                <div className="music-current-sub mono">
                  {project.music.duration > 0 ? `时长 ${fmtClock(project.music.duration)} · ` : ""}
                  自动循环{project.audioMute ? " · 原声静音" : ""}
                </div>
              </div>
              <button
                type="button"
                className="music-remove"
                aria-label="移除配乐"
                title="移除配乐"
                onClick={() =>
                  useEditor.getState().mutate((d) => {
                    d.music = null;
                  })
                }
              >
                <Trash2 size={13} />
              </button>
            </div>
            <div className="music-volume">
              <span>配乐音量</span>
              <input
                type="range"
                min={0}
                max={100}
                step={1}
                value={Math.round(project.music.volume)}
                aria-label="配乐音量"
                onChange={(e) =>
                  useEditor.getState().mutate(
                    (d) => {
                      if (d.music) d.music.volume = Number(e.target.value);
                    },
                    { coalesce: "music-volume" },
                  )
                }
              />
              <span className="mono music-volume-val">{Math.round(project.music.volume)}%</span>
            </div>
            <div className="music-volume">
              <span>淡入</span>
              <input
                type="range"
                min={0}
                max={5}
                step={0.1}
                value={project.music.fadeIn ?? 0}
                aria-label="配乐淡入"
                onChange={(e) =>
                  useEditor.getState().mutate(
                    (d) => {
                      if (d.music) d.music.fadeIn = Number(e.target.value);
                    },
                    { coalesce: "music-fade-in" },
                  )
                }
              />
              <span className="mono music-volume-val">{(project.music.fadeIn ?? 0).toFixed(1)}s</span>
            </div>
            <div className="music-volume">
              <span>淡出</span>
              <input
                type="range"
                min={0}
                max={5}
                step={0.1}
                value={project.music.fadeOut ?? 0}
                aria-label="配乐淡出"
                onChange={(e) =>
                  useEditor.getState().mutate(
                    (d) => {
                      if (d.music) d.music.fadeOut = Number(e.target.value);
                    },
                    { coalesce: "music-fade-out" },
                  )
                }
              />
              <span className="mono music-volume-val">{(project.music.fadeOut ?? 0).toFixed(1)}s</span>
            </div>
          </>
        ) : (
          <div className="music-empty">
            还没有配乐。点右上角「添加本地音乐」直接选文件，或从下方音乐素材库挑一首；也可以用「一键扫描本地音乐」批量入库。添加后自动循环并混入导出。
          </div>
        )}
      </div>

      <div className="music-lib-block">
        <LibraryBrowser kind="audio" onKindChange={() => {}} canUseMusic audioOnly refreshToken={refreshToken} />
      </div>
    </div>
  );
}

function LibraryPanel() {
  const kind = useEditor((s) => s.libraryKind);
  const setKind = useEditor((s) => s.setLibraryKind);
  return (
    <div className="panel-scroll">
      <LibraryBrowser kind={kind} onKindChange={setKind} canUseMusic />
    </div>
  );
}

export function LeftPanel() {
  const tab = useEditor((s) => s.leftTab);
  return (
    <aside className="left-panel glass-panel">
      {tab === "media" && <MediaPanel />}
      {tab === "captions" && <CaptionsPanel />}
      {tab === "motion" && <MotionPanel />}
      {tab === "scenes" && <ScenesPanel />}
      {tab === "music" && <MusicPanel />}
      {tab === "assistant" && <AssistantPanel />}
      {tab === "library" && <LibraryPanel />}
    </aside>
  );
}