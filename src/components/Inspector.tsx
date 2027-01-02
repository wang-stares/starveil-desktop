import { useMemo, useState } from "react";
import {
  ArrowLeftRight,
  Captions as CaptionsIcon,
  ChevronDown,
  Crop,
  Film,
  Gauge,
  Image as ImageIcon,
  Layers,
  MousePointer2,
  Palette,
  Pipette,
  Play,
  Plus,
  RotateCcw,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Volume2,
} from "lucide-react";
import { useEditor } from "../store/editor";
import { BACKGROUNDS, DEFAULT_SCENE, FRAME_STYLES, RATIOS, newId } from "../lib/scene";
import { FILTER_PRESETS, filterCss, gradeFromPreset } from "../lib/colorGrade";
import { buildZoomSessions, sourceToTimeline, timelineDuration, timelineToSource } from "../lib/zoom";
import { fmtTimecode } from "../lib/format";
import { api } from "../lib/tauri";
import { useApp } from "../store/app";
import { assetHasAudio, clampAssetIndex, clickAssetIndex, projectAssets, segmentAsset } from "../lib/assets";
import { Segmented, Slider, Toggle } from "./ui";
import { ColorPickerDialog } from "./ColorPickerDialog";
import type { ClipAnimationType, FrameStyle, Ratio, Segment, TransitionType } from "../lib/types";
import {
  ANIMATION_MAX,
  ANIMATION_MIN,
  CROP_PRESETS,
  DEFAULT_ANIM_DURATION,
  DEFAULT_TRANSITION_DURATION,
  ENTER_ANIMATIONS,
  EXIT_ANIMATIONS,
  FULL_CROP,
  ROTATION_LIMIT,
  SPEED_MAX,
  SPEED_MIN,
  TRANSITION_MAX,
  TRANSITION_MIN,
  TRANSITIONS,
  clipSpeed,
  cropForAspect,
  defaultAnimation,
  defaultTransition,
  sanitizeCrop,
} from "../lib/timeline";

const SECTION_PREFS_KEY = "starveil.inspector.sections.v1";

function readSectionPrefs(): Record<string, boolean> {
  try {
    const raw = localStorage.getItem(SECTION_PREFS_KEY);
    const parsed = raw ? JSON.parse(raw) : null;
    return parsed && typeof parsed === "object" ? (parsed as Record<string, boolean>) : {};
  } catch {
    return {};
  }
}

function useSectionOpen(id: string, defaultOpen: boolean) {
  const [open, setOpen] = useState(() => {
    const pref = readSectionPrefs()[id];
    return typeof pref === "boolean" ? pref : defaultOpen;
  });
  const update = (next: boolean) => {
    setOpen(next);
    try {
      const prefs = readSectionPrefs();
      prefs[id] = next;
      localStorage.setItem(SECTION_PREFS_KEY, JSON.stringify(prefs));
    } catch {
      /* localStorage 不可用时只保留当前会话状态 */
    }
  };
  return [open, update] as const;
}

function Section({
  id,
  icon,
  title,
  children,
  hint,
  defaultOpen = true,
}: {
  id?: string;
  icon?: React.ReactNode;
  title: string;
  children: React.ReactNode;
  hint?: string;
  defaultOpen?: boolean;
}) {
  const [open, setOpen] = useSectionOpen(id ?? title, defaultOpen);
  return (
    <section className={`insp-section ${open ? "is-open" : "is-collapsed"}`}>
      <div className="insp-section-head">
        <button
          type="button"
          className="insp-section-toggle"
          aria-expanded={open}
          title={open ? "收起" : "展开"}
          onClick={() => setOpen(!open)}
        >
          <span className="insp-section-title">
            {icon}
            {title}
          </span>
          <span className="insp-section-meta">
            {hint && <span className="insp-section-hint">{hint}</span>}
            <ChevronDown size={14} className="insp-section-chevron" />
          </span>
        </button>
      </div>
      {open && <div className="insp-section-body">{children}</div>}
    </section>
  );
}

function InlineDisclosure({
  id,
  label,
  summary,
  defaultOpen = false,
  children,
}: {
  id: string;
  label: string;
  summary?: React.ReactNode;
  defaultOpen?: boolean;
  children: React.ReactNode;
}) {
  const [open, setOpen] = useSectionOpen(`inline-${id}`, defaultOpen);
  return (
    <div className={`insp-inline ${open ? "is-open" : "is-collapsed"}`}>
      <button
        type="button"
        className="insp-inline-toggle"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <span>{label}</span>
        <span className="insp-inline-meta">
          {summary}
          <ChevronDown size={13} className="insp-section-chevron" />
        </span>
      </button>
      {open && <div className="insp-inline-body">{children}</div>}
    </div>
  );
}

function CanvasSection() {
  const project = useEditor((s) => s.project)!;
  const scene = project.scene;
  const [picker, setPicker] = useState<null | "from" | "to">(null);
  const [bgBusy, setBgBusy] = useState(false);
  const toast = useApp((s) => s.toast);
  const mutateScene = (fn: (d: typeof project.scene) => void, coalesce?: string) =>
    useEditor.getState().mutate((d) => fn(d.scene), { coalesce });
  const frameLabel = FRAME_STYLES.find((f) => f.id === scene.frame)?.label ?? "无外框";
  const hasAudio = assetHasAudio(project);
  const volume = Math.round(project.originalVolume ?? 100);

  const chooseBackgroundImage = async () => {
    if (bgBusy) return;
    try {
      const src = await api.pickImageFile();
      if (!src) return;
      setBgBusy(true);
      const file = await api.importBackgroundImage(project.id, src);
      if (!file) return;
      mutateScene((d) => (d.bgImage = file));
      toast("已更换背景图片，自动铺满画布", "ok");
    } catch (e) {
      toast(String(e), "warn");
    } finally {
      setBgBusy(false);
    }
  };

  return (
    <>
      <Section
        id="canvas-frame"
        icon={<Layers size={14} />}
        title="画幅与外框"
        hint={`${scene.ratio} · ${frameLabel}`}
      >
        <div className="insp-subhead">画幅比例</div>
        <div className="ratio-grid">
          {RATIOS.map((r) => (
            <button
              key={r.id}
              type="button"
              title={r.label}
              className={`ratio-chip ${scene.ratio === r.id ? "is-active" : ""}`}
              onClick={() => mutateScene((d) => (d.ratio = r.id as Ratio))}
            >
              <span className={`ratio-shape ${r.value >= 1 ? "is-wide" : "is-tall"}`} style={{ aspectRatio: `${r.value}` }} />
              <span className="mono">{r.id}</span>
            </button>
          ))}
        </div>
        <div className="insp-subhead">样机外框</div>
        <div className="frame-grid">
          {FRAME_STYLES.map((f) => (
            <button
              key={f.id}
              type="button"
              title={f.label}
              className={`frame-chip ${scene.frame === f.id ? "is-active" : ""}`}
              onClick={() => mutateScene((d) => (d.frame = f.id as FrameStyle))}
            >
              <span className={`frame-mini frame-mini-${f.id}`} />
              <span>{f.label.replace("样机", "").replace("色", "")}</span>
            </button>
          ))}
        </div>
      </Section>

      <Section
        id="canvas-bg"
        icon={<Palette size={14} />}
        title="背景"
        hint={scene.bgImage ? "自定义图片" : scene.bgName}
      >
        <div className="insp-swatches">
          {BACKGROUNDS.map((bg) => {
            const active = scene.bgFrom === bg.from && scene.bgTo === bg.to;
            return (
              <button
                key={bg.name}
                type="button"
                title={bg.name}
                className={`insp-swatch ${active ? "is-active" : ""}`}
                style={{ background: `linear-gradient(${bg.angle}deg, ${bg.from}, ${bg.to})` }}
                onClick={() =>
                  mutateScene((d) => {
                    d.bgName = bg.name;
                    d.bgFrom = bg.from;
                    d.bgTo = bg.to;
                    d.bgAngle = bg.angle;
                    d.bgImage = "";
                  })
                }
              />
            );
          })}
        </div>
        <InlineDisclosure
          id="canvas-bg-gradient"
          label="自定义渐变色"
          summary={<span className="mono">{scene.bgFrom.toUpperCase()} → {scene.bgTo.toUpperCase()}</span>}
        >
          <div className="color-row">
            <button type="button" className="color-field color-field-btn" onClick={() => setPicker("from")} title="打开取色器调整渐变起始色">
              <span className="color-swatch" style={{ background: scene.bgFrom }} />
              <span className="mono">{scene.bgFrom.toUpperCase()}</span>
              <Pipette size={12} />
            </button>
            <button type="button" className="color-field color-field-btn" onClick={() => setPicker("to")} title="打开取色器调整渐变结束色">
              <span className="color-swatch" style={{ background: scene.bgTo }} />
              <span className="mono">{scene.bgTo.toUpperCase()}</span>
              <Pipette size={12} />
            </button>
          </div>
          <Slider label="渐变角度" value={scene.bgAngle} min={0} max={360} step={1} unit="°" defaultValue={160}
            onChange={(v) => mutateScene((d) => (d.bgAngle = v), "bg-angle")} />
        </InlineDisclosure>
        <div className="bg-image-row">
          <div className="bg-image-copy">
            <div className="switch-title"><ImageIcon size={13} /> 背景图片</div>
            <div className="switch-sub" title="可选 JPG / PNG，自动铺满画布并居中裁切；选择渐变色可切回">
              {scene.bgImage ? "已应用 · 自动铺满居中裁切" : "JPG / PNG · 自动铺满居中裁切"}
            </div>
          </div>
          <div className="bg-image-actions">
            {scene.bgImage && (
              <button type="button" className="btn btn-ghost btn-sm" onClick={() => mutateScene((d) => (d.bgImage = ""))}>
                清除
              </button>
            )}
            <button type="button" className="btn btn-ghost btn-sm" disabled={bgBusy} onClick={() => void chooseBackgroundImage()}>
              {bgBusy ? "导入中…" : scene.bgImage ? "更换图片" : "选择图片"}
            </button>
          </div>
        </div>
      </Section>

      <Section
        id="canvas-look"
        icon={<SlidersHorizontal size={14} />}
        title="版式与质感"
        defaultOpen={false}
        hint={`边距 ${scene.padding}% · 圆角 ${scene.radius}%`}
      >
        <div className="insp-subhead">布局与边框</div>
        <Slider label="边距" value={scene.padding} min={0} max={10} step={0.1} unit="%" defaultValue={DEFAULT_SCENE.padding}
          onChange={(v) => mutateScene((d) => (d.padding = v), "padding")} />
        <Slider label="圆角" value={scene.radius} min={0} max={6} step={0.1} unit="%" defaultValue={DEFAULT_SCENE.radius}
          onChange={(v) => mutateScene((d) => (d.radius = v), "radius")} />
        <Slider label="阴影" value={scene.shadow} min={0} max={100} step={1} unit="" defaultValue={DEFAULT_SCENE.shadow}
          onChange={(v) => mutateScene((d) => (d.shadow = v), "shadow")} />

        <div className="insp-subhead">镜头质感</div>
        <Slider label="暗角" value={scene.vignette} min={0} max={100} step={1} unit="%" defaultValue={0}
          onChange={(v) => mutateScene((d) => (d.vignette = v), "vignette")} />
        <Slider label="胶片颗粒" value={scene.grain} min={0} max={100} step={1} unit="%" defaultValue={0}
          onChange={(v) => mutateScene((d) => (d.grain = v), "grain")} />
        <Slider label="点击聚光" value={scene.spotlight} min={0} max={100} step={1} unit="%" defaultValue={0}
          onChange={(v) => mutateScene((d) => (d.spotlight = v), "spotlight")} />

        <div className="insp-subhead">效果与方向</div>
        <div className="switch-row insp-switch-row-compact">
          <div>
            <div className="switch-title">点击涟漪</div>
            <div className="switch-sub">每次点击处显示一圈柔光反馈</div>
          </div>
          <Toggle checked={scene.showClicks} onChange={(v) => mutateScene((d) => (d.showClicks = v))} label="点击涟漪" />
        </div>
        <div className="insp-toggle-grid">
          <div className="insp-toggle-chip">
            <span className="switch-title">水平镜像</span>
            <Toggle checked={scene.flipH} onChange={(v) => mutateScene((d) => (d.flipH = v))} label="水平镜像" />
          </div>
          <div className="insp-toggle-chip">
            <span className="switch-title">垂直翻转</span>
            <Toggle checked={scene.flipV} onChange={(v) => mutateScene((d) => (d.flipV = v))} label="垂直翻转" />
          </div>
        </div>
      </Section>

      <Section
        id="canvas-audio"
        icon={<Volume2 size={14} />}
        title="声音"
        defaultOpen={false}
        hint={project.audioMute ? "已静音" : hasAudio ? `原声 ${volume}%` : "无原声"}
      >
        <div className="switch-row insp-switch-row-compact">
          <div>
            <div className="switch-title">静音原声</div>
            <div className="switch-sub">预览与导出都不使用原视频音轨</div>
          </div>
          <Toggle
            checked={project.audioMute}
            onChange={(v) => useEditor.getState().mutate((d) => (d.audioMute = v))}
            label="静音原声"
          />
        </div>
        {hasAudio && !project.audioMute && (
          <Slider
            label="原声音量"
            value={volume}
            min={0}
            max={200}
            step={1}
            unit="%"
            defaultValue={100}
            onChange={(v) => useEditor.getState().mutate((d) => (d.originalVolume = v), { coalesce: "original-volume" })}
          />
        )}
      </Section>

      {picker && (
        <ColorPickerDialog
          title={picker === "from" ? "渐变起始色" : "渐变结束色"}
          initial={picker === "from" ? scene.bgFrom : scene.bgTo}
          onClose={() => setPicker(null)}
          onApply={(hex) => {
            mutateScene((d) => {
              if (picker === "from") d.bgFrom = hex;
              else d.bgTo = hex;
              d.bgName = "自定义渐变";
            });
            setPicker(null);
          }}
        />
      )}
    </>
  );
}

function ClickRecordsSection() {
  const project = useEditor((s) => s.project)!;
  const assets = projectAssets(project);

  const addManualClick = () => {
    const st = useEditor.getState();
    const hit = timelineToSource(project.segments, st.t);
    const first = project.segments[0];
    const ai = hit
      ? clampAssetIndex(hit.assetIndex, assets)
      : first
        ? clampAssetIndex(first.assetIndex ?? 0, assets)
        : 0;
    const asset = assets[ai] ?? project.asset;
    const rawT = hit ? hit.sourceT : first ? first.start + Math.min(0.5, asset.duration / 2) : 0;
    const srcT = Math.max(0, Math.min(rawT, Math.max(0, asset.duration - 0.05)));
    st.mutate((d) => {
      d.clicks.push({
        id: newId("clk"),
        assetIndex: ai,
        t: srcT,
        x: 0.5,
        y: 0.5,
        button: "left",
        enabled: true,
      });
    });
    useApp.getState().toast("已在播放头添加一次缩放", "ok");
  };

  const sortedClicks = project.clicks
    .map((c) => {
      const ai = clickAssetIndex(c, assets);
      return { click: c, ai, tl: sourceToTimeline(project, c.t, ai) };
    })
    .sort((a, b) => (a.tl ?? a.click.t) - (b.tl ?? b.click.t));

  return (
    <Section id="motion-clicks" icon={<MousePointer2 size={14} />} title="点击记录" defaultOpen={false} hint={`${project.clicks.length} 次`}>
      {project.clicks.length === 0 ? (
        <div className="insp-empty insp-click-empty">
          <MousePointer2 size={16} />
          <div>
            <span>还没有点击记录。打开自动运镜后，每次点击都会在对应位置推近；也可以先手动加一次。</span>
            <button type="button" className="btn btn-ghost btn-sm insp-add-click" onClick={addManualClick}>
              <Plus size={13} /> 在播放头添加一次缩放
            </button>
          </div>
        </div>
      ) : (
        <>
          <div className="click-list insp-click-list">
            {sortedClicks.map(({ click: c, ai, tl }, idx) => (
              <div
                key={c.id}
                className={`click-row ${c.enabled ? "" : "is-off"} ${tl === null ? "is-cut" : ""}`}
                onClick={() => useEditor.getState().jumpToSource(c.t, ai)}
                title={tl === null ? "所在片段已被剪掉" : "点击跳转到这次运镜"}
              >
                <span className="click-idx mono">{String(idx + 1).padStart(2, "0")}</span>
                <div className="click-main">
                  <span className="click-time mono">{fmtTimecode(tl ?? c.t)}</span>
                  <span className="click-pos mono">
                    {assets.length > 1 ? `素材 ${ai + 1} · ` : ""}位置 {Math.round(c.x * 100)}% · {Math.round(c.y * 100)}%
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
                <button
                  type="button"
                  className="icon-btn click-del"
                  title="删除这次运镜"
                  onClick={(e) => {
                    e.stopPropagation();
                    useEditor.getState().mutate((d) => {
                      d.clicks = d.clicks.filter((x) => x.id !== c.id);
                    });
                    if (useEditor.getState().selectedZoomId === c.id) useEditor.getState().selectZoom(null, false);
                  }}
                >
                  <Trash2 size={13} />
                </button>
              </div>
            ))}
          </div>
          <button type="button" className="btn btn-ghost btn-sm insp-add-click" onClick={addManualClick}>
            <Plus size={13} /> 在播放头添加一次缩放
          </button>
        </>
      )}
      <p className="insp-desc">
        也可以直接点预览上方的「拾取焦点」在画面上点一下，或在时间线上拖动片段两端微调。
      </p>
    </Section>
  );
}

function MotionSection() {
  const project = useEditor((s) => s.project)!;
  const selectedZoomId = useEditor((s) => s.selectedZoomId);
  const zoom = project.zoom;
  const mutateZoom = (fn: (d: typeof zoom) => void, coalesce?: string) =>
    useEditor.getState().mutate((d) => fn(d.zoom), { coalesce });

  const sessions = useMemo(() => buildZoomSessions(project.clicks, zoom), [project.clicks, zoom]);
  const selectedSession = sessions.find((s) => s.id === selectedZoomId);
  const selectedIndex = selectedSession ? sessions.indexOf(selectedSession) : -1;

  return (
    <>
      <div className="switch-card insp-switch-card">
        <div>
          <div className="switch-title">自动运镜</div>
          <div className="switch-sub">每次点击自动推近，停留后回落</div>
        </div>
        <Toggle checked={zoom.enabled} onChange={(v) => mutateZoom((d) => (d.enabled = v))} label="自动运镜" />
      </div>

      <Section id="motion-style" icon={<Sparkles size={14} />} title="运镜风格">
        <Segmented
          full
          value={zoom.mode}
          onChange={(v) =>
            mutateZoom((d) => {
              const next = v as typeof d.mode;
              d.mode = next;
              if (next === "push") {
                if (d.scale < 1.02 || d.scale > 1.8) d.scale = 1.12;
              } else if (d.scale < 1.2) {
                d.scale = 1.9;
              }
            })
          }
          options={[
            { value: "classic", label: "经典" },
            { value: "flow", label: "连续" },
            { value: "push", label: "缓慢推进" },
          ]}
        />
        <p className="insp-desc">
          {zoom.mode === "classic"
            ? "忠于点击的克制推近，焦点落在点击位置，适合大多数教程与演示。"
            : zoom.mode === "flow"
              ? "平移时保留一点额外推进，连续操作时镜头更贴近内容。"
              : "不依赖点击：整片按成片时间从 1.0× 缓慢推进到设定倍率，焦点始终在画面中心。"}
        </p>
      </Section>

      {zoom.mode === "push" ? (
        <Section id="motion-rhythm" icon={<SlidersHorizontal size={14} />} title="缓慢推进幅度">
          <Slider label="推进倍率" value={zoom.scale} min={1.02} max={1.8} step={0.01} unit="×"
            format={(v) => `${v.toFixed(2)}×`} defaultValue={1.12}
            onChange={(v) => mutateZoom((d) => (d.scale = v), "zoom-scale")} />
          <p className="insp-desc">从片头 1.00× 平滑推进到片尾倍率，适合讲解、开箱和氛围感成片。</p>
        </Section>
      ) : (
        <Section id="motion-rhythm" icon={<SlidersHorizontal size={14} />} title="节奏">
          <Slider label="推近倍率" value={zoom.scale} min={1.2} max={3} step={0.05} unit="×"
            format={(v) => `${v.toFixed(2)}×`} defaultValue={1.9}
            onChange={(v) => mutateZoom((d) => (d.scale = v), "zoom-scale")} />
          <Slider label="停留时长" value={zoom.dwell} min={1} max={5} step={0.1} unit="s"
            format={(v) => `${v.toFixed(1)} s`} defaultValue={2.4}
            onChange={(v) => mutateZoom((d) => (d.dwell = v), "zoom-dwell")} />
          <div className="insp-field">
            <span className="slider-label">缓动</span>
            <Segmented
              full
              size="sm"
              value={zoom.easing}
              onChange={(v) => mutateZoom((d) => (d.easing = v))}
              options={[
                { value: "silky", label: "丝滑" },
                { value: "snappy", label: "迅捷" },
                { value: "gentle", label: "柔和" },
              ]}
            />
          </div>
        </Section>
      )}

      <ClickRecordsSection />

      <Section id="motion-selected" icon={<MousePointer2 size={14} />} title="选中的运镜" defaultOpen={Boolean(selectedSession)} hint={selectedSession ? `第 ${selectedIndex + 1} 次` : "未选中"}>
        {selectedSession ? (
          <div className="selected-zoom-card">
            <div className="selected-zoom-head">
              <span>第 {selectedIndex + 1} 次运镜</span>
              <span className="mono">{zoom.scale.toFixed(2)}×</span>
            </div>
            <div className="selected-zoom-meta">
              {selectedSession.clicks.length} 次点击 · {fmtTimecode(selectedSession.start)} → {fmtTimecode(selectedSession.end)}
            </div>
            <div className="selected-zoom-actions">
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() => {
                  const tl = sourceToTimeline(project, selectedSession.start, selectedSession.assetIndex ?? 0);
                  if (tl !== null) {
                    useEditor.getState().setPlaying(false);
                    useEditor.getState().setT(tl + 0.06, false);
                  }
                }}
              >
                <Play size={13} /> 跳到开始
              </button>
              <button type="button" className="btn btn-ghost btn-sm btn-danger-text" onClick={() => useEditor.getState().deleteSelection()}>
                <Trash2 size={13} /> 移除这次运镜
              </button>
            </div>
          </div>
        ) : (
          <div className="insp-empty">
            <MousePointer2 size={16} />
            <span>
              {zoom.mode === "push"
                ? "缓慢推进模式不使用聚焦点，整片按时间平滑推近，无需逐个点击。"
                : "在时间线或左侧「运镜」里选中一次运镜，可以单独查看或移除它。"}
            </span>
          </div>
        )}
      </Section>

      <div className="insp-note">
        <RotateCcw size={13} />
        <span>运镜是非破坏性的：原片保持完整，只在预览和导出时按当前参数实时合成。</span>
      </div>
    </>
  );
}

function GradeSection() {
  const project = useEditor((s) => s.project)!;
  const scene = project.scene;
  const mutateScene = (fn: (d: typeof project.scene) => void, coalesce?: string) =>
    useEditor.getState().mutate((d) => fn(d.scene), { coalesce });

  return (
    <>
      <Section id="grade-filters" icon={<Palette size={14} />} title="滤镜" hint="剪映式预设">
        <div className="grade-grid">
          {FILTER_PRESETS.map((preset) => {
            const active = scene.filterId === preset.id;
            return (
              <button
                key={preset.id}
                type="button"
                className={`grade-card ${active ? "is-active" : ""}`}
                title={`${preset.name} · ${preset.blurb}`}
                onClick={() => {
                  mutateScene((d) => Object.assign(d, gradeFromPreset(preset)));
                }}
              >
                <span
                  className="grade-swatch"
                  style={{ background: `linear-gradient(135deg, ${preset.swatch[0]}, ${preset.swatch[1]})`, filter: filterCss({ ...preset, brightness: 0 }) }}
                />
                <span className="grade-name">{preset.name}</span>
                {active && (
                  <span className="grade-check">
                    <span />
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </Section>

      <Section id="grade-adjust" icon={<SlidersHorizontal size={14} />} title="调节" defaultOpen={false} hint="双击滑杆复位">
        <Slider
          label="亮度"
          value={scene.brightness}
          min={-100}
          max={100}
          step={1}
          defaultValue={0}
          onChange={(v) => mutateScene((d) => { d.brightness = v; }, "grade-b")}
        />
        <Slider
          label="对比度"
          value={scene.contrast}
          min={-100}
          max={100}
          step={1}
          defaultValue={0}
          onChange={(v) => mutateScene((d) => { d.contrast = v; }, "grade-c")}
        />
        <Slider
          label="饱和度"
          value={scene.saturation}
          min={-100}
          max={100}
          step={1}
          defaultValue={0}
          onChange={(v) => mutateScene((d) => { d.saturation = v; }, "grade-s")}
        />
        <Slider
          label="色相"
          value={scene.hue}
          min={-180}
          max={180}
          step={1}
          unit="°"
          defaultValue={0}
          onChange={(v) => mutateScene((d) => { d.hue = v; }, "grade-h")}
        />
        <div className="grade-actions">
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            onClick={() => mutateScene((d) => Object.assign(d, gradeFromPreset(FILTER_PRESETS[0])))}
          >
            <RotateCcw size={13} /> 还原原图
          </button>
        </div>
      </Section>

      <div className="insp-note">
        <Palette size={13} />
        <span>调色只作用于视频画面，不改变背景与外框；预览与导出共用同一组参数，随时可还原。</span>
      </div>
    </>
  );
}

function CaptionSection() {
  const project = useEditor((s) => s.project)!;
  const selectedCaptionId = useEditor((s) => s.selectedCaptionId);
  const [pickerOpen, setPickerOpen] = useState(false);
  const scene = project.scene;
  const cap = project.captions.find((c) => c.id === selectedCaptionId) ?? null;
  const total = timelineDuration(project);
  const mutateScene = (fn: (d: typeof scene) => void, coalesce?: string) =>
    useEditor.getState().mutate((d) => fn(d.scene), { coalesce });

  return (
    <>
      {cap ? (
        <Section id="caption-selected" icon={<CaptionsIcon size={14} />} title="选中的字幕" hint={fmtTimecode(cap.start) + " 开始"}>
          <textarea
            className="field field-area"
            rows={2}
            value={cap.text}
            placeholder="主字幕文字"
            onChange={(e) =>
              useEditor.getState().mutate(
                (d) => {
                  const item = d.captions.find((c) => c.id === cap.id);
                  if (item) item.text = e.target.value;
                },
                { coalesce: `cap-text-${cap.id}` }
              )
            }
          />
          <textarea
            className="field field-area"
            rows={2}
            value={cap.text2 ?? ""}
            placeholder="第二语言（可选，例如 English）"
            onChange={(e) =>
              useEditor.getState().mutate(
                (d) => {
                  const item = d.captions.find((c) => c.id === cap.id);
                  if (item) item.text2 = e.target.value;
                },
                { coalesce: `cap-text2-${cap.id}` }
              )
            }
          />
          <div className="cap-time-grid">
            <label className="cap-time-field">
              <span>开始</span>
              <input
                type="number"
                step={0.05}
                min={0}
                max={cap.end - 0.1}
                value={Number(cap.start.toFixed(2))}
                onChange={(e) =>
                  useEditor.getState().mutate(
                    (d) => {
                      const item = d.captions.find((c) => c.id === cap.id);
                      if (item) item.start = Math.max(0, Math.min(Number(e.target.value) || 0, item.end - 0.1));
                    },
                    { coalesce: `cap-start-${cap.id}` }
                  )
                }
              />
            </label>
            <label className="cap-time-field">
              <span>结束</span>
              <input
                type="number"
                step={0.05}
                min={cap.start + 0.1}
                max={total}
                value={Number(cap.end.toFixed(2))}
                onChange={(e) =>
                  useEditor.getState().mutate(
                    (d) => {
                      const item = d.captions.find((c) => c.id === cap.id);
                      if (item) item.end = Math.max(item.start + 0.1, Math.min(Number(e.target.value) || 0, total));
                    },
                    { coalesce: `cap-end-${cap.id}` }
                  )
                }
              />
            </label>
          </div>
          <div className="cap-quick-row">
            <button
              type="button"
              className="mini-btn"
              onClick={() =>
                useEditor.getState().mutate(
                  (d) => {
                    const item = d.captions.find((c) => c.id === cap.id);
                    if (item) item.start = Math.max(0, Math.min(useEditor.getState().t, item.end - 0.2));
                  },
                  { coalesce: `cap-start-${cap.id}` }
                )
              }
            >
              起点 = 播放头
            </button>
            <button
              type="button"
              className="mini-btn"
              onClick={() =>
                useEditor.getState().mutate(
                  (d) => {
                    const item = d.captions.find((c) => c.id === cap.id);
                    if (item) item.end = Math.max(item.start + 0.2, Math.min(useEditor.getState().t, total));
                  },
                  { coalesce: `cap-end-${cap.id}` }
                )
              }
            >
              终点 = 播放头
            </button>
            <span className="cap-dur mono">{(cap.end - cap.start).toFixed(1)} 秒</span>
          </div>
          <div className="btn-row">
            <button
              type="button"
              className="btn btn-ghost btn-sm btn-grow"
              onClick={() => {
                useEditor.getState().setT(cap.start + 0.01, false);
                useEditor.getState().setPlaying(true);
              }}
            >
              <Play size={13} /> 从这里播放
            </button>
            <button type="button" className="btn btn-ghost btn-sm btn-grow btn-danger-text" onClick={() => useEditor.getState().deleteSelection()}>
              <Trash2 size={13} /> 删除字幕
            </button>
          </div>
        </Section>
      ) : (
        <Section id="caption-selected" icon={<CaptionsIcon size={14} />} title="选中的字幕">
          <div className="insp-empty">
            <CaptionsIcon size={16} />
            <span>在左侧列表或时间线上选一条字幕，就可以在这里修改文字、第二语言与起止时间。</span>
          </div>
        </Section>
      )}

      <Section id="caption-style" icon={<SlidersHorizontal size={14} />} title="全部字幕样式" defaultOpen={false} hint="作用于全片">
        <div className="color-row">
          <button type="button" className="color-field color-field-btn color-field-grow" onClick={() => setPickerOpen(true)} title="打开取色器调整字幕颜色">
            <span className="color-swatch" style={{ background: scene.captionColor }} />
            <span className="mono">{scene.captionColor.toUpperCase()}</span>
            <span className="color-field-label">文字颜色</span>
            <Pipette size={12} />
          </button>
        </div>
        <Slider label="字号" value={scene.captionSize} min={3.2} max={6} step={0.1} unit="%"
          format={(v) => `${v.toFixed(1)}%`} defaultValue={DEFAULT_SCENE.captionSize}
          onChange={(v) => mutateScene((d) => (d.captionSize = v), "cap-size")} />
        <Slider label="底框不透明度" value={scene.captionBg} min={0} max={100} step={1} unit="%"
          format={(v) => `${Math.round(v)}%`} defaultValue={DEFAULT_SCENE.captionBg}
          onChange={(v) => mutateScene((d) => (d.captionBg = v), "cap-bg")} />
        <Slider label="离底部" value={scene.captionBottom} min={78} max={94} step={0.5} unit="%"
          format={(v) => `${v.toFixed(1)}%`} defaultValue={DEFAULT_SCENE.captionBottom}
          onChange={(v) => mutateScene((d) => (d.captionBottom = v), "cap-bottom")} />
        <p className="insp-desc">字幕在画布上实时预览；导出时会用同一组参数烧录进 MP4。</p>
      </Section>

      {pickerOpen && (
        <ColorPickerDialog
          title="字幕文字颜色"
          initial={scene.captionColor}
          onClose={() => setPickerOpen(false)}
          onApply={(hex) => {
            mutateScene((d) => (d.captionColor = hex));
            setPickerOpen(false);
          }}
        />
      )}
    </>
  );
}


const SPEED_PRESETS = [0.5, 0.75, 1, 1.25, 1.5, 2, 4];
const ROTATION_PRESETS = [-30, -15, 0, 15, 30];

function ClipSection() {
  const project = useEditor((s) => s.project)!;
  const selectedId = useEditor((s) => s.selectedSegmentId);
  const idx = project.segments.findIndex((s) => s.id === selectedId);
  const seg: Segment | undefined = idx >= 0 ? project.segments[idx] : undefined;

  if (!seg) {
    return (
      <div className="clip-empty">
        <Film size={22} />
        <p>先在时间线上点选一个画面片段</p>
        <span>选中后可以调整变速、裁剪、旋转、入场 / 出场动画，以及与上一段之间的转场。</span>
      </div>
    );
  }

  const mutateSeg = (fn: (s: Segment) => void, coalesce?: string) => {
    useEditor.getState().mutate(
      (d) => {
        const target = d.segments.find((x) => x.id === seg.id);
        if (target) fn(target);
      },
      coalesce ? { coalesce } : undefined,
    );
  };

  const segAsset = segmentAsset(project, seg);
  const sourceAspect = segAsset.width / Math.max(1, segAsset.height);
  const crop = sanitizeCrop(seg.crop);
  const hasSlackX = 1 - crop.w > 0.01;
  const hasSlackY = 1 - crop.h > 0.01;
  const offsetX = hasSlackX ? Math.round(((crop.x - (1 - crop.w) / 2) / ((1 - crop.w) / 2)) * 100) : 0;
  const offsetY = hasSlackY ? Math.round(((crop.y - (1 - crop.h) / 2) / ((1 - crop.h) / 2)) * 100) : 0;
  const activeCropPreset = CROP_PRESETS.find((preset) => {
    if (preset.id === "original") return crop.w > 0.995 && crop.h > 0.995;
    const target = preset.w / preset.h;
    const current = (crop.w / crop.h) * sourceAspect;
    return Math.abs(current - target) / target < 0.025 && (crop.w < 0.995 || crop.h < 0.995 || Math.abs(target - sourceAspect) / sourceAspect < 0.025);
  });
  const speed = clipSpeed(seg);
  const sourceDur = Math.max(0, seg.end - seg.start);
  const outDur = sourceDur / speed;
  const isFirst = idx === 0;
  const tr = seg.transition ?? defaultTransition("none");
  const trActive = tr.type !== "none";
  const rotation = seg.rotation ?? 0;
  const enterLabel = ENTER_ANIMATIONS.find((a) => a.id === (seg.enter?.type ?? "none"))?.label ?? "无";
  const exitLabel = EXIT_ANIMATIONS.find((a) => a.id === (seg.exit?.type ?? "none"))?.label ?? "无";

  const applyCropPreset = (presetId: string) => {
    mutateSeg((s) => {
      s.crop = cropForAspect(presetId, sourceAspect, offsetX / 100, offsetY / 100);
    });
  };

  return (
    <>
      <Section
        id="clip-summary"
        icon={<Film size={14} />}
        title={`片段 ${idx + 1} / ${project.segments.length}`}
        hint={`${fmtTimecode(seg.start)} → ${fmtTimecode(seg.end)} 源`}
      >
        <div className="clip-summary">
          <div>
            <b className="mono">{fmtTimecode(sourceDur)}</b>
            <span>源素材时长</span>
          </div>
          <div>
            <b className="mono">{outDur.toFixed(2)}s</b>
            <span>变速后成片时长</span>
          </div>
          <div>
            <b className="mono">{speed.toFixed(2)}×</b>
            <span>当前速度</span>
          </div>
        </div>
        <button
          type="button"
          className="btn btn-ghost btn-sm clip-reset-line"
          onClick={() =>
            mutateSeg((s) => {
              s.speed = 1;
              s.crop = { ...FULL_CROP };
              s.rotation = 0;
              s.enter = defaultAnimation("none");
              s.exit = defaultAnimation("none");
            })
          }
        >
          <RotateCcw size={12} /> 还原片段效果
        </button>
      </Section>

      <Section id="clip-speed" icon={<Gauge size={14} />} title="变速" hint="0.25× – 4× · 保持音高">
        <Slider
          label="播放速度"
          value={speed}
          min={SPEED_MIN}
          max={SPEED_MAX}
          step={0.05}
          defaultValue={1}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => mutateSeg((s) => (s.speed = Math.round(v * 100) / 100), "clip-speed")}
        />
        <div className="clip-presets">
          {SPEED_PRESETS.map((v) => (
            <button
              key={v}
              type="button"
              className={`clip-chip ${Math.abs(speed - v) < 0.011 ? "is-active" : ""}`}
              onClick={() => mutateSeg((s) => (s.speed = v))}
            >
              {v}×
            </button>
          ))}
        </div>
        <p className="insp-desc">慢动作最低 0.25×，快进最高 4×；时间线、字幕位置与导出会一起重算，原声变速时保持音高。</p>
      </Section>

      <Section
        id="clip-geometry"
        icon={<Crop size={14} />}
        title="裁剪与旋转"
        defaultOpen={false}
        hint={`${activeCropPreset?.label ?? "自定义"} · ${rotation === 0 ? "未旋转" : `${rotation}°`}`}
      >
        <div className="insp-subhead">画面裁剪</div>
        <div className="clip-presets">
          {CROP_PRESETS.map((preset) => (
            <button
              key={preset.id}
              type="button"
              className={`clip-chip ${activeCropPreset?.id === preset.id ? "is-active" : ""}`}
              onClick={() => applyCropPreset(preset.id)}
            >
              {preset.label}
            </button>
          ))}
        </div>
        {hasSlackX ? (
          <Slider
            label="水平取景"
            value={offsetX}
            min={-100}
            max={100}
            step={1}
            unit="%"
            defaultValue={0}
            onChange={(v) =>
              mutateSeg((s) => {
                const c = sanitizeCrop(s.crop);
                c.x = ((1 - c.w) / 2) * (1 + v / 100);
                s.crop = sanitizeCrop(c);
              }, "crop-x")
            }
          />
        ) : null}
        {hasSlackY ? (
          <Slider
            label="垂直取景"
            value={offsetY}
            min={-100}
            max={100}
            step={1}
            unit="%"
            defaultValue={0}
            onChange={(v) =>
              mutateSeg((s) => {
                const c = sanitizeCrop(s.crop);
                c.y = ((1 - c.h) / 2) * (1 + v / 100);
                s.crop = sanitizeCrop(c);
              }, "crop-y")
            }
          />
        ) : null}
        {!hasSlackX && !hasSlackY && <p className="insp-desc">当前是完整原画面；选择 16:9、9:16、1:1 等比例后即可微调取景位置。</p>}
        <button type="button" className="btn btn-ghost btn-sm clip-reset-line" onClick={() => mutateSeg((s) => (s.crop = { ...FULL_CROP }))}>
          <RotateCcw size={12} /> 还原完整画面
        </button>

        <div className="insp-subhead">旋转</div>
        <Slider
          label="旋转角度"
          value={rotation}
          min={-ROTATION_LIMIT}
          max={ROTATION_LIMIT}
          step={1}
          unit="°"
          defaultValue={0}
          onChange={(v) => mutateSeg((s) => (s.rotation = v), "clip-rotation")}
        />
        <div className="clip-presets">
          {ROTATION_PRESETS.map((v) => (
            <button
              key={v}
              type="button"
              className={`clip-chip ${Math.abs(rotation - v) < 0.5 ? "is-active" : ""}`}
              onClick={() => mutateSeg((s) => (s.rotation = v))}
            >
              {v === 0 ? "回正" : `${v > 0 ? "+" : ""}${v}°`}
            </button>
          ))}
        </div>
        <p className="insp-desc">旋转会自动放大铺满，不露黑边。</p>
      </Section>

      <Section
        id="clip-animation"
        icon={<Sparkles size={14} />}
        title="入场 / 出场动画"
        defaultOpen={false}
        hint={`入场 ${enterLabel} · 出场 ${exitLabel}`}
      >
        <div className="clip-anim-block">
          <div className="clip-anim-title">入场</div>
          <div className="clip-presets">
            {(ENTER_ANIMATIONS as { id: ClipAnimationType; label: string }[]).map((a) => (
              <button
                key={a.id}
                type="button"
                className={`clip-chip ${(seg.enter?.type ?? "none") === a.id ? "is-active" : ""}`}
                onClick={() =>
                  mutateSeg((s) => {
                    const prev = s.enter ?? defaultAnimation("none");
                    s.enter = a.id === "none" ? defaultAnimation("none") : { type: a.id, duration: prev.duration || DEFAULT_ANIM_DURATION };
                  })
                }
              >
                {a.label}
              </button>
            ))}
          </div>
          {seg.enter?.type !== "none" && (
            <Slider
              label="入场时长"
              value={seg.enter.duration}
              min={ANIMATION_MIN}
              max={ANIMATION_MAX}
              step={0.1}
              unit="s"
              defaultValue={DEFAULT_ANIM_DURATION}
              onChange={(v) => mutateSeg((s) => (s.enter.duration = v), "enter-dur")}
            />
          )}
        </div>
        <div className="clip-anim-block">
          <div className="clip-anim-title">出场</div>
          <div className="clip-presets">
            {(EXIT_ANIMATIONS as { id: ClipAnimationType; label: string }[]).map((a) => (
              <button
                key={a.id}
                type="button"
                className={`clip-chip ${(seg.exit?.type ?? "none") === a.id ? "is-active" : ""}`}
                onClick={() =>
                  mutateSeg((s) => {
                    const prev = s.exit ?? defaultAnimation("none");
                    s.exit = a.id === "none" ? defaultAnimation("none") : { type: a.id, duration: prev.duration || DEFAULT_ANIM_DURATION };
                  })
                }
              >
                {a.label}
              </button>
            ))}
          </div>
          {seg.exit?.type !== "none" && (
            <Slider
              label="出场时长"
              value={seg.exit.duration}
              min={ANIMATION_MIN}
              max={ANIMATION_MAX}
              step={0.1}
              unit="s"
              defaultValue={DEFAULT_ANIM_DURATION}
              onChange={(v) => mutateSeg((s) => (s.exit.duration = v), "exit-dur")}
            />
          )}
        </div>
        <p className="insp-desc">动画只作用于画面内容，画布背景、样机外框、字幕与点击涟漪保持稳定；入场和出场合计不超过片段时长的 80%。</p>
      </Section>

      <Section
        id="clip-transition"
        icon={<ArrowLeftRight size={14} />}
        title="片头转场"
        defaultOpen={false}
        hint={isFirst ? "首段无片头" : trActive ? `${TRANSITIONS.find((t) => t.id === tr.type)?.label ?? "转场"} · ${tr.duration.toFixed(1)}s` : "直接硬切"}
      >
        {isFirst ? (
          <p className="insp-desc">这是第一段画面，没有上一段可以衔接；转场添加在两个片段之间的接缝上。</p>
        ) : (
          <>
            <div className="clip-transition-grid">
              {(TRANSITIONS as { id: TransitionType; label: string }[]).map((t) => (
                <button
                  key={t.id}
                  type="button"
                  className={`clip-transition-chip ${(tr.type ?? "none") === t.id ? "is-active" : ""}`}
                  onClick={() =>
                    mutateSeg((s) => {
                      const prev = s.transition ?? defaultTransition("none");
                      s.transition =
                        t.id === "none"
                          ? defaultTransition("none")
                          : { type: t.id, duration: prev.duration || DEFAULT_TRANSITION_DURATION };
                    })
                  }
                >
                  {t.label}
                </button>
              ))}
            </div>
            {trActive && (
              <Slider
                label="转场时长"
                value={tr.duration}
                min={TRANSITION_MIN}
                max={TRANSITION_MAX}
                step={0.1}
                unit="s"
                defaultValue={DEFAULT_TRANSITION_DURATION}
                onChange={(v) => mutateSeg((s) => (s.transition.duration = v), "transition-dur")}
              />
            )}
            <p className="insp-desc">叠化 / 闪黑 / 闪白 / 左推 / 右推会占用两段画面的重叠时间，总片长相应缩短；最长不超过较短一段的一半。</p>
          </>
        )}
      </Section>

    </>
  );
}

export function Inspector() {
  const focus = useEditor((s) => s.inspectorFocus);
  const setFocus = useEditor((s) => s.setInspectorFocus);
  return (
    <aside className="inspector glass-panel">
      <div className="inspector-head">
        <div className="inspector-title">
          {focus === "canvas" ? "画布" : focus === "motion" ? "运镜" : focus === "grade" ? "调色" : focus === "clip" ? "片段" : "字幕"}
        </div>
        <Segmented
          size="sm"
          value={focus}
          onChange={setFocus}
          options={[
            { value: "canvas", label: "画布" },
            { value: "clip", label: "片段" },
            { value: "motion", label: "运镜" },
            { value: "grade", label: "调色" },
            { value: "captions", label: "字幕" },
          ]}
        />
      </div>
      <div className="inspector-scroll">
        {focus === "canvas" && <CanvasSection />}
        {focus === "motion" && <MotionSection />}
        {focus === "grade" && <GradeSection />}
        {focus === "captions" && <CaptionSection />}
        {focus === "clip" && <ClipSection />}
      </div>
    </aside>
  );
}