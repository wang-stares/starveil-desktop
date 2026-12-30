import { useEffect, useRef, useState } from "react";
import {
  ArrowUpRight,
  Captions,
  CircleHelp,
  Clock3,
  Download,
  Film,
  FolderOpen,
  Info,
  Layers,
  LibraryBig,
  MousePointer2,
  Pencil,
  Play,
  Plus,
  Scissors,
  Sparkles,
  Trash2,
  Upload,
  Video,
} from "lucide-react";
import { useApp } from "../store/app";
import type { Project } from "../lib/types";
import { api } from "../lib/tauri";
import { DEMO_PROJECT } from "../lib/demo";
import { renderStage } from "../lib/compose";
import { getPoster } from "../lib/thumbs";
import { fmtClock, fmtDate } from "../lib/format";
import { ratioInfo, SCENE_PRESETS } from "../lib/scene";
import { timelineDuration } from "../lib/zoom";
import { BrandLockup, BrandMark } from "./Logo";
import { ConfirmDialog, Modal, ModalHeader } from "./ui";
import { LibraryBrowser } from "./LibraryBrowser";
import type { LibraryKind } from "../lib/types";
import { APP_VERSION } from "../lib/version";
import { formatSpeed, progressPercent } from "../lib/update";
import { useUpdate } from "../store/update";

export function usePoster(project: Project) {
  const [poster, setPoster] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    void (async () => {
      try {
        const url = await api.projectVideoUrl(project);
        const p = await getPoster(url, project.asset.duration);
        if (alive) setPoster(p);
      } catch {
        /* noop */
      }
    })();
    return () => {
      alive = false;
    };
  }, [project.id, project.asset.file]);
  return poster;
}

function ProjectCard({
  project,
  onOpen,
  onRename,
  onDelete,
}: {
  project: Project;
  onOpen: () => void;
  onRename: () => void;
  onDelete: () => void;
}) {
  const poster = usePoster(project);
  const dur = timelineDuration(project);
  const stops = Math.max(0, project.segments.length - 1);
  const isDemo = project.id === DEMO_PROJECT.id;
  return (
    <article className="project-card" onClick={onOpen}>
      <div className="project-cover">
        {poster ? (
          <img src={poster} alt="" draggable={false} />
        ) : (
          <div className="project-cover-fallback">
            <BrandMark size={38} />
            <span>{project.name}</span>
          </div>
        )}
        <div className="project-cover-shade" />
        <div className="project-cover-top">
          <span className="pill pill-glass">{project.scene.ratio}</span>
          {stops > 0 && <span className="pill pill-glass">{stops} 处剪辑</span>}
        </div>
        <div className="project-cover-bottom">
          <span className="project-cover-dur mono">{fmtClock(dur)}</span>
          <div className="project-cover-actions">
            {!isDemo && (
              <button
                type="button"
                className="cover-del cover-rename"
                aria-label="重命名项目"
                title="重命名项目"
                onClick={(e) => {
                  e.stopPropagation();
                  onRename();
                }}
              >
                <Pencil size={14} />
              </button>
            )}
            <button
              type="button"
              className="cover-del"
              aria-label="删除项目"
              title="删除项目"
              onClick={(e) => {
                e.stopPropagation();
                onDelete();
              }}
            >
              <Trash2 size={14} />
            </button>
            <span className="cover-open">
              <Play size={15} fill="currentColor" />
            </span>
          </div>
        </div>
      </div>
      <div className="project-meta">
        <div className="project-title">{project.name}</div>
        <div className="project-sub">
          <Clock3 size={12} />
          <span>{fmtDate(project.updatedAt)}</span>
          <span className="dot-sep">·</span>
          <span>{project.clicks.filter((c) => c.enabled).length} 次点击运镜</span>
        </div>
      </div>
    </article>
  );
}

/** 首页主视觉：用真实合成器循环播放演示片段的自动运镜，而不是静态海报。 */
function HeroPreview() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  const [ready, setReady] = useState(false);

  useEffect(() => {
    const canvas = canvasRef.current;
    const video = videoRef.current;
    if (!canvas || !video) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    let raf = 0;
    let start = performance.now();
    let lastElapsed = -1;
    let lastSeek = 0;
    const W = 1280;
    const H = 720;
    canvas.width = W;
    canvas.height = H;
    const loop = () => {
      raf = requestAnimationFrame(loop);
      const elapsed = ((performance.now() - start) / 1000) % 4.6;
      const t = 3.9 + elapsed; // 3.9s → 8.5s，覆盖两次点击
      if (video.readyState >= 2) {
        try {
          const drift = Math.abs(video.currentTime - t);
          const wrapped = elapsed < lastElapsed;
          if (wrapped) {
            // 循环回绕时回到片段起点
            video.currentTime = t;
            lastSeek = performance.now();
          } else if (drift > 0.45) {
            if (video.paused) {
              // 自动播放被拦截时改为低频逐帧 seek，避免每帧重置 currentTime 导致画面一直黑屏
              if (performance.now() - lastSeek > 180) {
                video.currentTime = t;
                lastSeek = performance.now();
              }
            } else if (drift > 1.0) {
              video.currentTime = t;
              lastSeek = performance.now();
            }
          }
        } catch {
          /* noop */
        }
      }
      lastElapsed = elapsed;
      renderStage(ctx, W, H, video.readyState >= 2 ? video : null, DEMO_PROJECT, t, { emptyLabel: "" });
    };
    const onReady = () => {
      setReady(true);
      start = performance.now();
      lastElapsed = -1;
      try {
        video.currentTime = 3.9;
      } catch {
        /* noop */
      }
      void video.play().catch(() => {
        /* 自动播放被拦截时退回逐帧 seek */
      });
    };
    video.addEventListener("loadeddata", onReady);
    if (video.readyState >= 2) onReady();
    loop();
    return () => {
      cancelAnimationFrame(raf);
      video.removeEventListener("loadeddata", onReady);
    };
  }, []);

  return (
    <div className="hero-preview">
      <div className="hero-preview-frame">
        <div className="hero-preview-bar">
          <span />
          <span />
          <span />
          <div className="hero-preview-title">星幕 · 三分钟上手</div>
          <div className="hero-preview-badge">
            <MousePointer2 size={12} />
            自动运镜
          </div>
        </div>
        <div className="hero-preview-stage">
          <img className="hero-preview-poster" src="/demo/demo-poster.jpg" alt="" draggable={false} />
          <canvas ref={canvasRef} className={`hero-preview-canvas${ready ? " is-ready" : ""}`} />
        </div>
      </div>
      <video ref={videoRef} src="/demo/demo.webm" muted playsInline preload="auto" className="hidden-media" />
      <div className="hero-float-card">
        <div className="hero-float-icon">
          <Sparkles size={14} />
        </div>
        <div>
          <div className="hero-float-title">点击 → 推近 1.9×</div>
          <div className="hero-float-sub">慢快慢缓动，焦点跟随你的光标</div>
        </div>
      </div>
    </div>
  );
}

export function HomeView() {
  const { projects, loading, ffmpeg, openProject, goRecord, goHome, refreshProjects } = useApp();
  const [modal, setModal] = useState<"guide" | "about" | "templates" | "library" | null>(null);
  const [libraryKind, setLibraryKind] = useState<LibraryKind>("video");
  const updatePhase = useUpdate((s) => s.phase);
  const updateInfo = useUpdate((s) => s.info);
  const updateProgress = useUpdate((s) => s.progress);
  const openUpdate = useUpdate((s) => s.openDialog);
  const installUpdate = useUpdate((s) => s.install);
  const updateAvailable = updateInfo?.available === true;
  const updatePercent = progressPercent(updateProgress?.downloaded ?? 0, updateProgress?.total ?? updateInfo?.asset?.size ?? 0);
  const updateBusy = updatePhase === "downloading" || updatePhase === "verifying";
  let updateTitle = "版本更新";
  let updateSub = `当前 v${APP_VERSION} · 检查更新`;
  let updateTone = "";
  if (updateAvailable) {
    const nextVersion = updateInfo?.latestVersion ?? "";
    if (updatePhase === "ready") {
      updateTitle = `新版本 v${nextVersion} 已就绪`;
      updateSub = "点击立即安装";
      updateTone = "is-ready";
    } else if (updateBusy) {
      updateTitle = `正在更新到 v${nextVersion}`;
      updateSub =
        updatePhase === "verifying"
          ? "正在校验安装包…"
          : `${updateProgress?.sourceLabel || "正在连接下载线路"} · ${formatSpeed(updateProgress?.speedBps ?? 0)}`;
      updateTone = "is-busy";
    } else if (updatePhase === "error") {
      updateTitle = `新版本 v${nextVersion} 未完成`;
      updateSub = "点击查看并重试";
      updateTone = "is-error";
    } else {
      updateTitle = `发现新版本 v${nextVersion}`;
      updateSub = "点击查看更新内容并下载";
      updateTone = "is-new";
    }
  }
  const [importing, setImporting] = useState(false);
  const [renaming, setRenaming] = useState<Project | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [deleting, setDeleting] = useState<Project | null>(null);
  const removeProject = useApp((s) => s.removeProject);
  const toast = useApp((s) => s.toast);

  const onImport = async () => {
    try {
      const path = await api.pickVideoFile();
      if (!path) return;
      setImporting(true);
      const p = await api.importVideo(path);
      openProject(p);
    } catch (err) {
      toast(`导入失败：${String(err)}`, "warn");
    } finally {
      setImporting(false);
    }
  };

  const onDelete = (p: Project) => {
    if (p.id === DEMO_PROJECT.id) {
      toast("演示项目会一直留在这里陪你", "info");
      return;
    }
    setDeleting(p);
  };

  const confirmDelete = async () => {
    if (!deleting) return;
    const target = deleting;
    setDeleting(null);
    await removeProject(target.id);
  };

  const openRename = (p: Project) => {
    setRenaming(p);
    setRenameDraft(p.name);
  };

  const commitRename = async () => {
    if (!renaming) return;
    const name = renameDraft.trim().slice(0, 48);
    const target = renaming;
    setRenaming(null);
    if (!name || name === target.name) return;
    try {
      await api.saveProject({ ...target, name });
      await refreshProjects();
      toast(`已改名为「${name}」`, "ok");
    } catch (err) {
      toast(`重命名失败：${String(err)}`, "warn");
    }
  };

  const recent = projects.slice(0, 6);

  return (
    <div className="home">
      <aside className="home-side">
        <div className="home-brand" onClick={goHome} role="button" tabIndex={0}>
          <BrandLockup />
        </div>
        <p className="home-tagline">把屏幕，录成一块星幕。</p>
        <nav className="home-nav">
          <button type="button" className="nav-item is-active">
            <Film size={16} />
            <span>创作台</span>
          </button>
          <button type="button" className="nav-item" onClick={() => setModal("library")}>
            <LibraryBig size={16} />
            <span>素材库</span>
          </button>
          <button type="button" className="nav-item" onClick={() => setModal("templates")}>
            <Layers size={16} />
            <span>场景模板</span>
          </button>
          <button type="button" className="nav-item" onClick={() => setModal("guide")}>
            <CircleHelp size={16} />
            <span>使用指南</span>
          </button>
          <button type="button" className="nav-item" onClick={() => setModal("about")}>
            <Info size={16} />
            <span>关于星幕</span>
          </button>
        </nav>
        <div className="home-side-foot">
          <div className={`status-card ${ffmpeg?.ok ? "" : "is-warn"}`}>
            <div className="status-dot" />
            <div>
              <div className="status-title">{ffmpeg?.ok ? "FFmpeg 已就绪" : "FFmpeg 未找到"}</div>
              <div className="status-sub">{ffmpeg?.version ? ffmpeg.version.slice(0, 38) : "录制与导出需要它"}</div>
            </div>
          </div>
          <button
            type="button"
            className={`update-side-btn ${updateTone}`}
            onClick={() => {
              if (updatePhase === "ready") void installUpdate();
              else openUpdate();
            }}
            title="版本更新"
          >
            <span className="update-side-icon">
              <Download size={15} />
            </span>
            <span className="update-side-text">
              <strong>{updateTitle}</strong>
              <em>{updateSub}</em>
            </span>
            {updateBusy && <span className="update-side-pct">{updatePercent}%</span>}
            {updateBusy && (
              <span className="update-side-bar">
                <i style={{ width: `${Math.max(4, updatePercent)}%` }} />
              </span>
            )}
          </button>
          <div className="home-version">
            <span>StarVeil Desktop</span>
            <span className="mono">v{APP_VERSION}</span>
          </div>
        </div>
      </aside>

      <main className="home-main">
        <section className="hero">
          <div className="hero-copy">
            <div className="eyebrow">
              <span className="eyebrow-line" />
              WINDOWS RECORDING &amp; MOTION STUDIO
            </div>
            <h1>
              把屏幕，
              <br />
              录成一块<span className="grad-text">星幕</span>。
            </h1>
            <p className="hero-sub">
              每次点击都会变成一次从容的运镜。录完即可在时间线上剪掉口误、微调镜头、配上双语字幕，再用你的专属场景导出成片。
            </p>
            <div className="hero-actions">
              <button type="button" className="btn btn-primary btn-lg" onClick={goRecord}>
                <Video size={17} />
                开始录制
              </button>
              <button type="button" className="btn btn-ghost btn-lg" onClick={() => void onImport()} disabled={importing}>
                <Upload size={16} />
                {importing ? "正在导入…" : "导入视频"}
              </button>
            </div>
            <div className="hero-pills">
              <span className="feature-pill">
                <MousePointer2 size={13} /> 点击自动运镜
              </span>
              <span className="feature-pill">
                <Scissors size={13} /> 时间线精剪
              </span>
              <span className="feature-pill">
                <Captions size={13} /> 双语字幕
              </span>
              <span className="feature-pill">
                <Layers size={13} /> 场景预设
              </span>
            </div>
          </div>
          <HeroPreview />
        </section>

        <section className="home-section">
          <div className="section-head">
            <div>
              <h2>继续创作</h2>
              <p>最近的录制和导入都收在这里，选中即可回到上次的播放头。</p>
            </div>
            {projects.length > 0 && (
              <span className="section-count">
                <FolderOpen size={14} />
                共 {projects.length} 个项目
              </span>
            )}
          </div>

          {loading ? (
            <div className="project-grid">
              {[0, 1, 2].map((i) => (
                <div className="project-card skeleton" key={i}>
                  <div className="project-cover" />
                </div>
              ))}
            </div>
          ) : recent.length === 0 ? (
            <div className="empty-card">
              <div className="empty-orb">
                <BrandMark size={46} />
              </div>
              <div>
                <h3>还没有录制，星幕已经准备好了</h3>
                <p>按下「开始录制」，或导入一段已有的屏幕视频，第一次点击就会生成你的第一段运镜。</p>
              </div>
              <div className="empty-actions">
                <button type="button" className="btn btn-primary" onClick={goRecord}>
                  <Video size={15} /> 新建录制
                </button>
                <button type="button" className="btn btn-ghost" onClick={() => void onImport()}>
                  <Upload size={15} /> 导入视频
                </button>
              </div>
            </div>
          ) : (
            <div className="project-grid">
              {recent.map((p) => (
                <ProjectCard
                  key={p.id}
                  project={p}
                  onOpen={() => openProject(p)}
                  onRename={() => openRename(p)}
                  onDelete={() => onDelete(p)}
                />
              ))}
              <button type="button" className="project-new" onClick={goRecord}>
                <span className="project-new-icon">
                  <Plus size={20} />
                </span>
                <span className="project-new-title">新建录制</span>
                <span className="project-new-sub">屏幕 · 窗口 · 自动运镜</span>
              </button>
            </div>
          )}
        </section>

      </main>

      <Modal open={modal === "guide"} onClose={() => setModal(null)} width={560}>
        <ModalHeader title="使用指南" sub="从第一次点击到第一支成片" onClose={() => setModal(null)} />
        <div className="guide-list">
          {[
            ["01", "录一段操作", "在「新建录制」里选显示器或窗口，设置帧率与麦克风。开始后每次点击都会记录为运镜依据。"],
            ["02", "让镜头自己动", "点击会生成推近与回落，连续的点击合并为一次运镜，焦点平滑移动。右栏可调倍率、停留与缓动。"],
            ["03", "剪掉口误", "把播放头移到口误开头按 S 切开，移到结尾再按 S，选中中间片段按 D 删除，后面的画面自动接上。"],
            ["04", "字幕与场景", "在字幕页添加并校对台词，在画布页调比例、背景与圆角；常用的组合存成场景预设。"],
            ["05", "导出成片", "按 Ctrl + E 打开导出，选择 1080p / 720p、帧率与画质，导出为 MP4 或仅音频 M4A。"],
          ].map(([n, t, d]) => (
            <div className="guide-item" key={n}>
              <span className="guide-num mono">{n}</span>
              <div>
                <div className="guide-title">{t}</div>
                <div className="guide-desc">{d}</div>
              </div>
            </div>
          ))}
        </div>
        <div className="modal-foot">
          <span className="modal-hint">快捷键：空格 播放 · S 切开 · D 删除 · Q/W 修剪 · ←/→ 逐帧 · M 标记</span>
          <button type="button" className="btn btn-primary" onClick={() => setModal(null)}>
            知道了
          </button>
        </div>
      </Modal>

      <Modal open={modal === "library"} onClose={() => setModal(null)} width={680}>
        <ModalHeader title="素材库" sub="音乐和视频一次导入，之后每个工程都能直接复用" onClose={() => setModal(null)} />
        <div className="home-library-body">
          <LibraryBrowser kind={libraryKind} onKindChange={setLibraryKind} canUseMusic={false} hideHead />
        </div>
      </Modal>

      <Modal open={modal === "templates"} onClose={() => setModal(null)} width={640}>
        <ModalHeader title="场景模板" sub="编辑时可以随时套用，也可另存为你的专属预设" onClose={() => setModal(null)} />
        <div className="template-grid">
          {SCENE_PRESETS.map((preset) => {
            const ratio = ratioInfo(preset.scene.ratio);
            return (
              <div className="template-card" key={preset.id}>
                <div
                  className="template-swatch"
                  style={{ background: `linear-gradient(${preset.scene.bgAngle}deg, ${preset.scene.bgFrom}, ${preset.scene.bgTo})` }}
                >
                  <div
                    className="template-inner"
                    style={{ borderRadius: `${preset.scene.radius * 1.3}px`, boxShadow: `0 8px 20px rgba(0,0,0,${preset.scene.shadow / 140})` }}
                  >
                    <BrandMark size={22} />
                  </div>
                </div>
                <div className="template-meta">
                  <div className="template-name">{preset.name}</div>
                  <div className="template-sub">
                    {preset.scene.ratio} · 圆角 {preset.scene.radius} · 边距 {preset.scene.padding}
                  </div>
                </div>
              </div>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint">套用入口在剪辑台右上角的「场景预设」。</span>
          <button type="button" className="btn btn-primary" onClick={() => setModal(null)}>
            好的
          </button>
        </div>
      </Modal>

      <Modal open={modal === "about"} onClose={() => setModal(null)} width={520}>
        <ModalHeader title="关于星幕 StarVeil" sub="Windows 端的自动运镜录屏与剪辑工作室" onClose={() => setModal(null)} />
        <div className="about-body">
          <div className="about-brand">
            <BrandMark size={58} />
            <div>
              <div className="about-name">StarVeil <span className="about-cn">星幕</span></div>
              <div className="about-ver mono">Desktop v{APP_VERSION} · 启明星</div>
            </div>
          </div>
          <p className="about-p">
            星幕的灵感来自开源项目 <strong>DogSC</strong>（神烦老狗，MIT License）：跟随点击自动运镜、录完还能微调取景。我们按 MIT 许可学习它的想法与特色，重写了 Windows 端的技术栈、界面与品牌，并补上适合 Windows 录制习惯的工作流。
          </p>
          <p className="about-p">
            星幕不是 DogSC 的官方 Windows 版本，也与原作者没有隶属关系。界面、文案与图标均为原创设计。
          </p>
          <div className="about-section-title">星幕的拿手好戏</div>
          <div className="about-feature-grid">
            {[
              { icon: <MousePointer2 size={15} />, title: "点击成轨", desc: "全局记录鼠标点击，自动生成推近、停留、平移与回落，按住缓动慢慢看。" },
              { icon: <Scissors size={15} />, title: "口误即剪", desc: "S 切开、D 删除、Q/W 修剪到播放头，多段剪辑自动接上并同步字幕。" },
              { icon: <Captions size={15} />, title: "双语字幕", desc: "在画布上看最终样式，支持第二语言、SRT 导入导出与烧录导出。" },
              { icon: <Layers size={15} />, title: "一块星幕，多种比例", desc: "背景、边距、圆角、阴影与 8 种画幅都能存成场景预设，一键切换。" },
            ].map((f) => (
              <div className="about-feature-card" key={f.title}>
                <div className="about-feature-head">{f.icon}<span>{f.title}</span></div>
                <div className="about-feature-desc">{f.desc}</div>
              </div>
            ))}
          </div>
          <div className="about-links">
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => {
                setModal(null);
                openUpdate();
              }}
            >
              <Sparkles size={14} /> 版本更新
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => void api.openExternal("https://github.com/laogou717/dogsc")}>
              <ArrowUpRight size={14} /> 原项目 DogSC
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => void api.openExternal("https://github.com/wang-stares")}>
              <ArrowUpRight size={14} /> wang-stares
            </button>
          </div>
        </div>
      </Modal>

      <Modal open={!!renaming} onClose={() => setRenaming(null)} width={430}>
        <ModalHeader title="重命名项目" sub="只改显示名称，不影响画面、字幕与素材文件" onClose={() => setRenaming(null)} />
        <div className="rename-body">
          <input
            className="field rename-input"
            autoFocus
            value={renameDraft}
            maxLength={48}
            placeholder="给这个项目起个名字"
            onChange={(e) => setRenameDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void commitRename();
              if (e.key === "Escape") setRenaming(null);
            }}
          />
          <div className="rename-actions">
            <button type="button" className="btn btn-ghost" onClick={() => setRenaming(null)}>
              取消
            </button>
            <button type="button" className="btn btn-primary" disabled={!renameDraft.trim()} onClick={() => void commitRename()}>
              保存名称
            </button>
          </div>
        </div>
      </Modal>

      <ConfirmDialog
        open={!!deleting}
        title={`删除项目「${deleting?.name ?? ""}」？`}
        sub="这个项目的工程数据、字幕与录制的原片会一起从本机移除，删除后无法恢复。"
        confirmLabel="删除项目"
        danger
        onCancel={() => setDeleting(null)}
        onConfirm={() => void confirmDelete()}
      />
    </div>
  );
}