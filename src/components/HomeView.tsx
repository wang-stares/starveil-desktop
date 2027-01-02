import { useEffect, useState } from "react";
import {
  ArrowRight,
  Clock3,
  Copy,
  FolderOpen,
  Pencil,
  Play,
  Search,
  Settings2,
  Trash2,
  Upload,
  Video,
  X,
} from "lucide-react";
import { useApp } from "../store/app";
import type { ImportVideoCandidate, Project } from "../lib/types";
import { appendAssetToProject } from "../lib/assets";
import { api } from "../lib/tauri";
import { DEMO_PROJECT } from "../lib/demo";
import { getPoster } from "../lib/thumbs";
import { fmtClock, fmtDate } from "../lib/format";
import { timelineDuration } from "../lib/zoom";
import {
  filterAndSortProjects,
  isProjectSort,
  PROJECT_SORT_OPTIONS,
  type ProjectSort,
} from "../lib/projectTools";
import { BrandMark } from "./Logo";
import { ConfirmDialog, Modal, ModalHeader } from "./ui";
import { SettingsDialog } from "./Dialogs";
import { ImportPreviewDialog } from "./ImportPreviewDialog";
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
  onDuplicate,
  duplicating,
}: {
  project: Project;
  onOpen: () => void;
  onRename: () => void;
  onDelete: () => void;
  onDuplicate: () => void;
  duplicating: boolean;
}) {
  const poster = usePoster(project);
  const dur = timelineDuration(project);
  const stops = Math.max(0, project.segments.length - 1);
  const isDemo = project.id === DEMO_PROJECT.id;
  return (
    <article
      className="project-card"
      role="button"
      tabIndex={0}
      onClick={onOpen}
      onKeyDown={(e) => {
        if (e.target !== e.currentTarget) return;
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onOpen();
        }
      }}
    >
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
          <span className="cover-open">
            <Play size={15} fill="currentColor" />
          </span>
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
        <div className="project-card-foot">
          <span className="project-open-label">
            继续剪辑 <ArrowRight size={12} />
          </span>
          <div className="project-card-tools">
            {!isDemo && (
              <>
                <button
                  type="button"
                  className="project-tool"
                  aria-label="重命名项目"
                  onClick={(e) => {
                    e.stopPropagation();
                    onRename();
                  }}
                  onKeyDown={(e) => e.stopPropagation()}
                >
                  <Pencil size={11} /> 重命名
                </button>
                <button
                  type="button"
                  className="project-tool"
                  aria-label="复制项目"
                  disabled={duplicating}
                  title="复制项目（连同素材和剪辑数据）"
                  onClick={(e) => {
                    e.stopPropagation();
                    onDuplicate();
                  }}
                  onKeyDown={(e) => e.stopPropagation()}
                >
                  <Copy size={11} /> {duplicating ? "复制中" : "复制"}
                </button>
              </>
            )}
            <button
              type="button"
              className="project-tool is-danger"
              aria-label="删除项目"
              onClick={(e) => {
                e.stopPropagation();
                onDelete();
              }}
              onKeyDown={(e) => e.stopPropagation()}
            >
              <Trash2 size={11} /> 删除
            </button>
          </div>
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
  const [previewOpen, setPreviewOpen] = useState(false);
  const [inspecting, setInspecting] = useState(false);
  const [scanningFolder, setScanningFolder] = useState(false);
  const [importCandidates, setImportCandidates] = useState<ImportVideoCandidate[]>([]);
  const [renaming, setRenaming] = useState<Project | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [deleting, setDeleting] = useState<Project | null>(null);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<ProjectSort>(() => {
    try {
      const saved = localStorage.getItem("starveil.homeSort");
      return isProjectSort(saved) ? saved : "recent";
    } catch {
      return "recent";
    }
  });
  const [duplicatingId, setDuplicatingId] = useState<string | null>(null);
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

  const closeImportPreview = () => {
    if (inspecting) return;
    setPreviewOpen(false);
    setImportCandidates([]);
  };

  const previewImportPaths = async (paths: string[]) => {
    if (!paths.length) return;
    setImportCandidates([]);
    setPreviewOpen(true);
    setInspecting(true);
    try {
      const candidates = await api.inspectImportVideos(paths);
      setImportCandidates(candidates);
    } catch (err) {
      setPreviewOpen(false);
      toast(`读取视频预览失败：${String(err)}`, "warn");
    } finally {
      setInspecting(false);
    }
  };

  const onImport = async () => {
    if (importing || inspecting || scanningFolder) return;
    let paths: string[] = [];
    try {
      paths = await api.pickVideoFiles();
    } catch (err) {
      toast(`打开文件选择失败：${String(err)}`, "warn");
      return;
    }
    await previewImportPaths(paths);
  };

  const onImportFolder = async () => {
    if (importing || inspecting || scanningFolder) return;
    let folder: string | null = null;
    try {
      folder = await api.pickMediaFolder("选择要导入的视频文件夹");
    } catch (err) {
      toast(`打开文件夹选择失败：${String(err)}`, "warn");
      return;
    }
    if (!folder) return;
    setScanningFolder(true);
    try {
      const found = await api.scanMediaFolder(folder, "video");
      if (!found.paths.length) {
        toast("这个文件夹里没有找到可导入的视频（支持 MP4 / MOV / MKV / WebM / M4V / AVI）", "info");
        return;
      }
      if (found.truncated) {
        toast(`文件夹里视频较多，本次先加载前 ${found.paths.length} 个`, "info");
      }
      await previewImportPaths(found.paths);
    } catch (err) {
      toast(`读取文件夹失败：${String(err)}`, "warn");
    } finally {
      setScanningFolder(false);
    }
  };

  const importBusy = importing || inspecting || scanningFolder;

  const confirmImport = async (paths: string[]) => {
    if (!paths.length) return;
    setPreviewOpen(false);
    setImportCandidates([]);
    setImporting(true);
    setImportProgress({ done: 0, total: paths.length });
    let project: Project | null = null;
    let importedCount = 0;
    const failed: string[] = [];
    try {
      for (let i = 0; i < paths.length; i += 1) {
        setImportProgress({ done: i, total: paths.length });
        try {
          if (!project) {
            project = await api.importVideo(paths[i]);
            importedCount = 1;
          } else {
            const asset = await api.addVideoAsset(project.id, paths[i]);
            project = appendAssetToProject(project, asset).project;
            await api.saveProject(project);
            importedCount += 1;
          }
        } catch (err) {
          const name = paths[i].split(/[\\/]/).pop() || paths[i];
          failed.push(`${name}：${String(err)}`);
        }
      }
      setImportProgress({ done: paths.length, total: paths.length });
      await refreshProjects();
      if (project) {
        if (failed.length > 0) {
          toast(
            `已导入 ${importedCount} 个视频到同一工程，${failed.length} 个失败：${failed[0]}`,
            "warn",
          );
        } else if (importedCount > 1) {
          toast(`已导入 ${importedCount} 个视频，已按选择顺序接在同一时间线上`, "ok");
        }
        openProject(project);
        return;
      }
      if (failed.length > 0) {
        toast(`导入失败：${failed[0]}`, "warn");
      }
    } catch (err) {
      toast(`导入失败：${String(err)}`, "warn");
    } finally {
      setImporting(false);
      setImportProgress(null);
    }
  };

  const changeSort = (next: ProjectSort) => {
    setSort(next);
    try {
      localStorage.setItem("starveil.homeSort", next);
    } catch {
      /* ignore */
    }
  };

  const onDuplicate = async (p: Project) => {
    if (duplicatingId) return;
    setDuplicatingId(p.id);
    try {
      const copy = await api.duplicateProject(p.id);
      await refreshProjects();
      toast(`已复制为「${copy.name}」`, "ok");
    } catch (err) {
      toast(`复制项目失败：${String(err)}`, "warn");
    } finally {
      setDuplicatingId(null);
    }
  };

  const visibleProjects = filterAndSortProjects(projects, query, sort);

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
              <p>继续上次的剪辑，或导入一段视频开始。</p>
            </div>
            <div className="home-head-actions">
              <button
                type="button"
                className="btn btn-primary home-action"
                onClick={() => void onImport()}
                disabled={importBusy}
                title="支持一次选择多个视频，按选择顺序接入同一时间线"
              >
                <Upload size={16} />
                {importing
                  ? importProgress && importProgress.total > 1
                    ? `正在导入 ${Math.min(importProgress.done + 1, importProgress.total)}/${importProgress.total}…`
                    : "正在导入…"
                  : "导入视频 · 可多选"}
              </button>
              <button
                type="button"
                className="btn btn-ghost home-action"
                onClick={() => void onImportFolder()}
                disabled={importBusy}
                title="选择整个文件夹，自动递归查找子文件夹里的视频，并按文件名自然顺序（第 2 集排在第 10 集前）接入同一条时间线"
              >
                <FolderOpen size={16} />
                {scanningFolder ? "正在读取文件夹…" : "导入文件夹"}
              </button>
              <button type="button" className="btn btn-ghost home-action" onClick={goRecord}>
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
            {loading || projects.length > 0 ? (
              <div className="home-list-head">
                <span className="home-list-title">全部项目</span>
                {projects.length > 0 && (
                  <span className="section-count">
                    <FolderOpen size={14} />
                    {query.trim() ? `找到 ${visibleProjects.length} / ${projects.length} 个项目` : `共 ${projects.length} 个项目`}
                  </span>
                )}
              </div>
            ) : null}

            {!loading && projects.length > 0 && (
              <div className="home-controls">
                <label className="home-search">
                  <Search size={14} />
                  <input
                    type="search"
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder="搜索项目名称…"
                    aria-label="搜索项目名称"
                  />
                  {query && (
                    <button type="button" className="home-search-clear" onClick={() => setQuery("")} aria-label="清除搜索">
                      <X size={13} />
                    </button>
                  )}
                </label>
                <label className="home-sort">
                  <span>排序</span>
                  <select
                    value={sort}
                    aria-label="项目排序"
                    onChange={(e) => {
                      if (isProjectSort(e.target.value)) changeSort(e.target.value);
                    }}
                  >
                    {PROJECT_SORT_OPTIONS.map((opt) => (
                      <option key={opt.id} value={opt.id}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
            )}

            {loading ? (
              <div className="project-grid">
                {[0, 1, 2].map((i) => (
                  <div className="project-card skeleton" key={i}>
                    <div className="project-cover" />
                  </div>
                ))}
              </div>
            ) : projects.length === 0 ? (
              <div className="home-empty">
                <div className="home-empty-lead">
                  <span className="home-empty-orb">
                    <BrandMark size={44} />
                  </span>
                  <div>
                    <h3>还没有项目</h3>
                    <p>导入已有视频或整个文件夹，或者录一段屏幕开始剪辑。</p>
                  </div>
                </div>
                <div className="home-start-grid">
                  <button
                    type="button"
                    className="home-start-card is-primary"
                    onClick={() => void onImport()}
                    disabled={importBusy}
                  >
                    <span className="home-start-icon">
                      <Upload size={20} />
                    </span>
                    <div className="home-start-copy">
                      <strong>{importing ? "正在导入…" : "导入已有视频"}</strong>
                      <span>支持一次多选 MP4 / MOV / MKV / WebM 等格式，也可以直接导入整个文件夹，按顺序接在同一条时间线上。</span>
                    </div>
                    <span className="home-start-go">
                      选择视频 <ArrowRight size={14} />
                    </span>
                  </button>
                  <button type="button" className="home-start-card" onClick={goRecord}>
                    <span className="home-start-icon">
                      <Video size={20} />
                    </span>
                    <div className="home-start-copy">
                      <strong>录制屏幕或窗口</strong>
                      <span>点击自动生成推近运镜，支持麦克风、系统声音与最高 240 fps。</span>
                    </div>
                    <span className="home-start-go">
                      开始录制 <ArrowRight size={14} />
                    </span>
                  </button>
                </div>
                <div className="home-start-folder">
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={() => void onImportFolder()}
                    disabled={importBusy}
                  >
                    <FolderOpen size={14} />
                    {scanningFolder ? "正在读取文件夹…" : "直接导入文件夹"}
                  </button>
                </div>
                <div className="home-steps">
                  <span>
                    <b>01</b> 导入或录制视频
                  </span>
                  <i />
                  <span>
                    <b>02</b> 自动运镜、精剪与字幕
                  </span>
                  <i />
                  <span>
                    <b>03</b> 导出 MP4 成片
                  </span>
                </div>
              </div>
            ) : visibleProjects.length === 0 ? (
              <div className="home-no-results">
                <span className="home-no-results-icon">
                  <Search size={22} />
                </span>
                <strong>没有找到匹配「{query.trim()}」的项目</strong>
                <p>换个关键词试试，或者清除搜索查看全部 {projects.length} 个项目。</p>
                <button type="button" className="btn btn-ghost btn-sm" onClick={() => setQuery("")}>
                  <X size={13} /> 清除搜索
                </button>
              </div>
            ) : (
              <div className="project-grid">
                {visibleProjects.map((p) => (
                  <ProjectCard
                    key={p.id}
                    project={p}
                    onOpen={() => openProject(p)}
                    onRename={() => openRename(p)}
                    onDelete={() => onDelete(p)}
                    onDuplicate={() => void onDuplicate(p)}
                    duplicating={duplicatingId === p.id}
                  />
                ))}
                <button
                  type="button"
                  className="project-new"
                  onClick={() => void onImport()}
                  disabled={importBusy}
                  title="支持一次选择多个视频，按选择顺序接入同一时间线"
                >
                  <span className="project-new-icon">
                    <Upload size={20} />
                  </span>
                  <span className="project-new-title">{importing ? "正在导入…" : "导入视频"}</span>
                  <span className="project-new-sub">多选视频 · 接到时间线</span>
                </button>
              </div>
            )}
          </section>
        </div>
      </div>

      <SettingsDialog open={settingsOpen} onClose={() => setSettingsOpen(false)} />

      <ImportPreviewDialog
        open={previewOpen}
        loading={inspecting}
        candidates={importCandidates}
        onClose={closeImportPreview}
        onConfirm={(paths) => void confirmImport(paths)}
      />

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
