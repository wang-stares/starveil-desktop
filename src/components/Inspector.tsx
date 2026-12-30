import { useMemo, useState } from "react";
import {
  Captions as CaptionsIcon,
  Image as ImageIcon,
  Layers,
  MousePointer2,
  Palette,
  Pipette,
  Play,
  RotateCcw,
  SlidersHorizontal,
  Sparkles,
  Trash2,
} from "lucide-react";
import { useEditor } from "../store/editor";
import { BACKGROUNDS, DEFAULT_SCENE, FRAME_STYLES, RATIOS } from "../lib/scene";
import { FILTER_PRESETS, filterCss, gradeFromPreset } from "../lib/colorGrade";
import { buildZoomSessions, sourceToTimeline, timelineDuration } from "../lib/zoom";
import { fmtTimecode } from "../lib/format";
import { api } from "../lib/tauri";
import { useApp } from "../store/app";
import { Segmented, Slider, Toggle } from "./ui";
import { ColorPickerDialog } from "./ColorPickerDialog";
import type { FrameStyle, Ratio } from "../lib/types";

function Section({
  icon,
  title,
  children,
  hint,
}: {
  icon?: React.ReactNode;
  title: string;
  children: React.ReactNode;
  hint?: string;
}) {
  return (
    <section className="insp-section">
      <div className="insp-section-head">
        <span className="insp-section-title">
          {icon}
          {title}
        </span>
        {hint && <span className="insp-section-hint">{hint}</span>}
      </div>
      {children}
    </section>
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
      <Section icon={<Layers size={14} />} title="画布比例">
        <div className="ratio-grid">
          {RATIOS.map((r) => (
            <button
              key={r.id}
              type="button"
              className={`ratio-chip ${scene.ratio === r.id ? "is-active" : ""}`}
              onClick={() => mutateScene((d) => (d.ratio = r.id as Ratio))}
            >
              <span className={`ratio-shape ${r.value >= 1 ? "is-wide" : "is-tall"}`} style={{ aspectRatio: `${r.value}` }} />
              <span className="mono">{r.id}</span>
            </button>
          ))}
        </div>
      </Section>

      <Section icon={<Layers size={14} />} title="样机外框" hint={FRAME_STYLES.find((f) => f.id === scene.frame)?.label ?? "无外框"}>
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

      <Section icon={<Palette size={14} />} title="背景" hint={scene.bgName}>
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
        <div className="bg-image-row">
          <div className="bg-image-copy">
            <div className="switch-title"><ImageIcon size={13} /> 背景图片</div>
            <div className="switch-sub">
              {scene.bgImage ? "已使用自定义图片，自动铺满画布；选择渐变色可切回" : "可选：JPG / PNG，自动铺满画布并居中裁切"}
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

      <Section icon={<SlidersHorizontal size={14} />} title="布局与边框" hint="双击滑杆复位">
        <Slider label="边距" value={scene.padding} min={0} max={10} step={0.1} unit="%" defaultValue={DEFAULT_SCENE.padding}
          onChange={(v) => mutateScene((d) => (d.padding = v), "padding")} />
        <Slider label="圆角" value={scene.radius} min={0} max={6} step={0.1} unit="%" defaultValue={DEFAULT_SCENE.radius}
          onChange={(v) => mutateScene((d) => (d.radius = v), "radius")} />
        <Slider label="阴影" value={scene.shadow} min={0} max={100} step={1} unit="" defaultValue={DEFAULT_SCENE.shadow}
          onChange={(v) => mutateScene((d) => (d.shadow = v), "shadow")} />
        <div className="switch-row">
          <div>
            <div className="switch-title">点击涟漪</div>
            <div className="switch-sub">在每次点击的位置显示一圈柔光反馈</div>
          </div>
          <Toggle checked={scene.showClicks} onChange={(v) => mutateScene((d) => (d.showClicks = v))} label="点击涟漪" />
        </div>
      </Section>

      <Section icon={<Sparkles size={14} />} title="镜头质感" hint="全片统一">
        <Slider label="暗角" value={scene.vignette} min={0} max={100} step={1} unit="%" defaultValue={0}
          onChange={(v) => mutateScene((d) => (d.vignette = v), "vignette")} />
        <Slider label="胶片颗粒" value={scene.grain} min={0} max={100} step={1} unit="%" defaultValue={0}
          onChange={(v) => mutateScene((d) => (d.grain = v), "grain")} />
        <Slider label="点击聚光" value={scene.spotlight} min={0} max={100} step={1} unit="%" defaultValue={0}
          onChange={(v) => mutateScene((d) => (d.spotlight = v), "spotlight")} />
        <p className="insp-desc">暗角与颗粒为整片增加镜头质感；点击聚光会在点击后短暂压暗四周，把视线聚到操作位置。</p>
      </Section>

      <Section icon={<RotateCcw size={14} />} title="画面方向" hint="剪映式镜像翻转">
        <div className="switch-row">
          <div>
            <div className="switch-title">水平镜像</div>
            <div className="switch-sub">左右翻转画面，适合自拍或纠正镜像录屏</div>
          </div>
          <Toggle checked={scene.flipH} onChange={(v) => mutateScene((d) => (d.flipH = v))} label="水平镜像" />
        </div>
        <div className="switch-row">
          <div>
            <div className="switch-title">垂直翻转</div>
            <div className="switch-sub">上下翻转画面，字幕、涟漪与外框不受影响</div>
          </div>
          <Toggle checked={scene.flipV} onChange={(v) => mutateScene((d) => (d.flipV = v))} label="垂直翻转" />
        </div>
      </Section>

      <Section icon={<SlidersHorizontal size={14} />} title="声音" hint={project.audioMute ? "已静音" : "保留原声"}>
        <div className="switch-row">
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

      <Section icon={<Sparkles size={14} />} title="运镜风格">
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
        <Section icon={<SlidersHorizontal size={14} />} title="缓慢推进幅度">
          <Slider label="推进倍率" value={zoom.scale} min={1.02} max={1.8} step={0.01} unit="×"
            format={(v) => `${v.toFixed(2)}×`} defaultValue={1.12}
            onChange={(v) => mutateZoom((d) => (d.scale = v), "zoom-scale")} />
          <p className="insp-desc">从片头 1.00× 平滑推进到片尾倍率，适合讲解、开箱和氛围感成片。</p>
        </Section>
      ) : (
        <Section icon={<SlidersHorizontal size={14} />} title="节奏">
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

      <Section icon={<MousePointer2 size={14} />} title="选中的运镜">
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
                  const tl = sourceToTimeline(project, selectedSession.start);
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
      <Section icon={<Palette size={14} />} title="滤镜" hint="剪映式预设 · 可继续微调">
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

      <Section icon={<SlidersHorizontal size={14} />} title="调节" hint="双击滑杆复位">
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
  const playT = useEditor((s) => s.t);
  const [pickerOpen, setPickerOpen] = useState(false);
  const scene = project.scene;
  const cap = project.captions.find((c) => c.id === selectedCaptionId) ?? null;
  const total = timelineDuration(project);
  const mutateScene = (fn: (d: typeof scene) => void, coalesce?: string) =>
    useEditor.getState().mutate((d) => fn(d.scene), { coalesce });

  return (
    <>
      {cap ? (
        <Section icon={<CaptionsIcon size={14} />} title="选中的字幕" hint={fmtTimecode(cap.start) + " 开始"}>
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
                    if (item) item.start = Math.max(0, Math.min(playT, item.end - 0.2));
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
                    if (item) item.end = Math.max(item.start + 0.2, Math.min(playT, total));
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
        <Section icon={<CaptionsIcon size={14} />} title="选中的字幕">
          <div className="insp-empty">
            <CaptionsIcon size={16} />
            <span>在左侧列表或时间线上选一条字幕，就可以在这里修改文字、第二语言与起止时间。</span>
          </div>
        </Section>
      )}

      <Section icon={<SlidersHorizontal size={14} />} title="全部字幕样式" hint="作用于全片">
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

export function Inspector() {
  const focus = useEditor((s) => s.inspectorFocus);
  const setFocus = useEditor((s) => s.setInspectorFocus);
  return (
    <aside className="inspector glass-panel">
      <div className="inspector-head">
        <div className="inspector-title">
          {focus === "canvas" ? "画布" : focus === "motion" ? "运镜" : focus === "grade" ? "调色" : "字幕"}
        </div>
        <Segmented
          size="sm"
          value={focus}
          onChange={setFocus}
          options={[
            { value: "canvas", label: "画布" },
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
      </div>
    </aside>
  );
}