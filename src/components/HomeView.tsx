import { useEffect, useState } from "react";
import {
  Clock3,
  FolderOpen,
  Pencil,
  Play,
  Plus,
  Settings2,
  Trash2,
  Upload,
  Video,
} from "lucide-react";
import { useApp } from "../store/app";
import type { Project } from "../lib/types";
import { api } from "../lib/tauri";
import { DEMO_PROJECT } from "../lib/demo";
import { getPoster } from "../lib/thumbs";
import { fmtClock, fmtDate } from "../lib/format";
import { timelineDuration } from "../lib/zoom";
import { BrandMark } from "./Logo";
import { ConfirmDialog, Modal, ModalHeader } from "./ui";
import { SettingsDialog } from "./Dialogs";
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

export function HomeView() {
  const { projects, loading, ffmpeg, openProject, goRecord, refreshProjects } = useApp();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [importing, setImporting] = useState(false);
  const [importProgress, setImportProgress] = useState<{ done: number; total: number } | null>(null);
  const [renaming, setRenaming] = useState<Project | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [deleting, setDeleting] = useState<Project | null>(null);
  const removeProject = useApp((s) => s.removeProject);
  const toast = useApp((s) => s.toast);

  const updatePhase = useUpdate((s) => s.phase);
  const updateAvailable = useUpdate((s) => s.info?.available === true);
  const updateAttention =
    updateAvailable ||
    updatePhase === "ready" ||
    updatePhase === "downloading" ||
    updatePhase === "verifying" ||
    updatePhase === "error";
  const ffmpegWarn = !!ffmpeg && !ffmpeg.ok;

  const onImport = async () => {
    try {
      const paths = await api.pickVideoFiles();
      if (!paths.length) return;
      setImporting(true);
      setImportProgress({ done: 0, total: paths.length });
      const imported: Project[] = [];
      const failed: string[] = [];
      for (let i = 0; i < paths.length; i += 1) {
        setImportProgress({ done: i, total: paths.length });
        try {
          imported.push(await api.importVideo(paths[i]));
        } catch (err) {
          const name = paths[i].split(/[\\/]/).pop() || paths[i];
          failed.push(`${name}：${String(err)}`);
        }
      }
      setImportProgress({ done: paths.length, total: paths.length });
      await refreshProjects();
      if (imported.length === 1 && failed.length === 0) {
        openProject(imported[0]);
        return;
      }
      if (imported.length > 0) {
        toast(
          `已导入 ${imported.length} 个视频，每个视频生成一个独立工程${failed.length ? `；${failed.length} 个失败` : ""}`,
          failed.length ? "warn" : "ok",
        );
      } else if (failed.length > 0) {
        toast(`导入失败：${failed[0]}`, "warn");
      }
    } catch (err) {
      toast(`导入失败：${String(err)}`, "warn");
    } finally {
      setImporting(false);
      setImportProgress(null);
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

  return (
    <div className="home">
      <div className="home-scroll">
        <div className="home-inner">
          <header className="home-head">
            <div className="home-head-copy">
              <div className="home-overline">STARVEIL · 创作台</div>
              <h1>我的项目</h1>
              <p>继续上次的剪辑，或从一段新的屏幕录制开始。</p>
            </div>
            <div className="home-head-actions">
              <button
                type="button"
                className="btn btn-ghost home-action"
                onClick={() => void onImport()}
                disabled={importing}
                title="支持一次选择多个视频，每个视频会生成一个独立工程"
              >
                <Upload size={16} />
                {importing
                  ? importProgress && importProgress.total > 1
                    ? `正在导入 ${Math.min(importProgress.done + 1, importProgress.total)}/${importProgress.total}…`
                    : "正在导入…"
                  : "导入视频 · 可多选"}
              </button>
              <button type="button" className="btn btn-primary home-action" onClick={goRecord}>
                <Video size={16} />
                开始录制
              </button>
              <button
                type="button"
                className="home-settings-btn"
                onClick={() => setSettingsOpen(true)}
                title={updateAttention ? "设置 · 有更新" : "设置"}
                aria-label="打开设置"
              >
                <Settings2 size={17} />
                {(updateAttention || ffmpegWarn) && (
                  <i className={`home-settings-dot ${ffmpegWarn && !updateAttention ? "is-warn" : ""}`} />
                )}
              </button>
            </div>
          </header>

          <section className="home-section">
            <div className="home-list-head">
              <span className="home-list-title">全部项目</span>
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
            ) : projects.length === 0 ? (
              <div className="empty-card">
                <div className="empty-orb">
                  <BrandMark size={46} />
                </div>
                <div>
                  <h3>还没有项目，星幕已经准备好了</h3>
                  <p>按下「开始录制」，或一次选择多个已有视频，批量生成工程后就能直接开剪。</p>
                </div>
                <div className="empty-actions">
                  <button type="button" className="btn btn-primary" onClick={goRecord}>
                    <Video size={15} /> 新建录制
                  </button>
                  <button type="button" className="btn btn-ghost" onClick={() => void onImport()}>
                    <Upload size={15} /> 导入视频 · 可多选
                  </button>
                </div>
              </div>
            ) : (
              <div className="project-grid">
                {projects.map((p) => (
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
                  <span className="project-new-sub">屏幕 / 窗口录制</span>
                </button>
              </div>
            )}
          </section>
        </div>
      </div>

      <SettingsDialog open={settingsOpen} onClose={() => setSettingsOpen(false)} />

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
