import { useCallback, useEffect, useRef, useState } from "react";
import { Check, Film, FolderOpen, Music, Play, Plus, RefreshCw, Square, Trash2, Upload } from "lucide-react";
import type { LibraryItem, LibraryKind, ScanCandidate } from "../lib/types";
import { api } from "../lib/tauri";
import { LIBRARY_SORTS, sortLibraryItems } from "../lib/librarySort";
import { useApp } from "../store/app";
import { useEditor } from "../store/editor";
import { fmtClock } from "../lib/format";

function fmtBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

function fmtFileDate(ms: number): string {
  if (!ms) return "未知时间";
  const d = new Date(ms);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

interface Props {
  kind: LibraryKind;
  onKindChange: (kind: LibraryKind) => void;
  /** 在剪辑台里可以「设为配乐」；首页弹窗只管理素材。 */
  canUseMusic: boolean;
  /** 首页弹窗已有标题时隐藏组件内标题，避免重复。 */
  hideHead?: boolean;
  /** 音乐面板只展示音频：隐藏视频 / 音乐切换条。 */
  audioOnly?: boolean;
  /** 外部导入音乐后递增，触发列表重新读取。 */
  refreshToken?: number;
}

export function LibraryBrowser({
  kind,
  onKindChange,
  canUseMusic,
  hideHead = false,
  audioOnly = false,
  refreshToken = 0,
}: Props) {
  const toast = useApp((s) => s.toast);
  const [items, setItems] = useState<LibraryItem[]>([]);
  const [scan, setScan] = useState<ScanCandidate[] | null>(null);
  const [sortId, setSortId] = useState(LIBRARY_SORTS[0].id);
  const [loading, setLoading] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [importing, setImporting] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [previewId, setPreviewId] = useState<string | null>(null);
  const audioRef = useRef<HTMLAudioElement | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      setItems(await api.listLibrary(kind));
    } catch (err) {
      toast(`读取素材库失败：${String(err)}`, "warn");
    } finally {
      setLoading(false);
    }
  }, [kind, toast, refreshToken]);

  useEffect(() => {
    void refresh();
    setScan(null);
    setPreviewId(null);
    audioRef.current?.pause();
  }, [refresh]);

  useEffect(() => {
    return () => {
      audioRef.current?.pause();
    };
  }, []);

  const stopPreview = () => {
    audioRef.current?.pause();
    audioRef.current = null;
    setPreviewId(null);
  };

  const togglePreview = async (item: LibraryItem) => {
    if (previewId === item.id) {
      stopPreview();
      return;
    }
    stopPreview();
    const url = await api.libraryFileUrl(item);
    if (!url) {
      toast("浏览器演示模式没有本地音频可试听，桌面客户端可用", "info");
      return;
    }
    const audio = new Audio(url);
    audioRef.current = audio;
    audio.onended = () => setPreviewId((cur) => (cur === item.id ? null : cur));
    setPreviewId(item.id);
    try {
      await audio.play();
    } catch {
      stopPreview();
      toast("这段音乐无法试听，文件可能已损坏", "warn");
    }
  };

  const onScan = async () => {
    setScanning(true);
    try {
      const found = await api.scanLocalMedia(kind);
      setScan(found);
      const fresh = found.filter((f) => !f.inLibrary).length;
      toast(
        found.length === 0
          ? kind === "audio"
            ? "常用目录里没找到音频文件，可以用「导入本地音乐」手动选择"
            : "常用目录里没找到视频文件，可以用「导入本地视频」手动选择"
          : `扫描到 ${found.length} 个文件，其中 ${fresh} 个还没入库`,
        found.length ? "ok" : "info",
      );
    } catch (err) {
      toast(`扫描失败：${String(err)}`, "warn");
    } finally {
      setScanning(false);
    }
  };

  const addOne = async (srcPath: string, quiet = false): Promise<LibraryItem | null> => {
    try {
      return await api.addLibraryItem(kind, srcPath);
    } catch (err) {
      if (!quiet) toast(`加入素材库失败：${String(err)}`, "warn");
      return null;
    }
  };

  const addPathsToLibrary = async (paths: string[], quietFailures = false) => {
    let added = 0;
    for (const p of paths) {
      if (await addOne(p, quietFailures)) added += 1;
    }
    if (added > 0) {
      await refresh();
      if (scan) {
        const libPaths = new Set((await api.listLibrary(kind)).map((i) => i.sourcePath));
        setScan((prev) => prev?.map((c) => ({ ...c, inLibrary: libPaths.has(c.path) })) ?? prev);
      }
    }
    return added;
  };

  const onImport = async () => {
    setImporting(true);
    try {
      const paths = await api.pickMediaFiles(kind);
      if (!paths.length) return;
      const added = await addPathsToLibrary(paths);
      if (added) toast(`已加入素材库 ${added} 个${kind === "audio" ? "音乐" : "视频"}`, "ok");
    } catch (err) {
      toast(`导入失败：${String(err)}`, "warn");
    } finally {
      setImporting(false);
    }
  };

  const onImportFolder = async () => {
    if (importing) return;
    setImporting(true);
    try {
      const folder = await api.pickMediaFolder(kind === "audio" ? "选择要导入的音乐文件夹" : "选择要导入的视频文件夹");
      if (!folder) return;
      const found = await api.scanMediaFolder(folder, kind);
      if (!found.paths.length) {
        toast(
          kind === "audio"
            ? "这个文件夹里没有找到可导入的音乐（支持 MP3 / WAV / M4A / AAC / FLAC / OGG 等）"
            : "这个文件夹里没有找到可导入的视频（支持 MP4 / MOV / MKV / WebM / M4V / AVI）",
          "info",
        );
        return;
      }
      const added = await addPathsToLibrary(found.paths, true);
      const label = kind === "audio" ? "音乐" : "视频";
      const failed = found.paths.length - added;
      const prefix = found.truncated ? `文件夹里文件较多，已读取前 ${found.paths.length} 个；` : "";
      if (added > 0) {
        toast(`${prefix}已加入素材库 ${added} 个${label}${failed > 0 ? `，${failed} 个失败` : ""}`, failed > 0 ? "warn" : "ok");
      } else {
        toast(`${prefix}这 ${found.paths.length} 个${label}都没能加入素材库，可能文件已损坏或无法读取`, "warn");
      }
    } catch (err) {
      toast(`导入文件夹失败：${String(err)}`, "warn");
    } finally {
      setImporting(false);
    }
  };

  const onAddCandidate = async (c: ScanCandidate) => {
    setBusyId(c.path);
    try {
      const item = await addOne(c.path);
      if (item) {
        await refresh();
        setScan((prev) => prev?.map((x) => (x.path === c.path ? { ...x, inLibrary: true } : x)) ?? prev);
      }
    } finally {
      setBusyId(null);
    }
  };

  const onAddAll = async () => {
    if (!scan) return;
    const pending = scan.filter((c) => !c.inLibrary);
    if (!pending.length) return;
    setScanning(true);
    try {
      let added = 0;
      for (const c of pending) {
        setBusyId(c.path);
        if (await addOne(c.path)) added += 1;
      }
      await refresh();
      setScan((prev) => prev?.map((x) => ({ ...x, inLibrary: true })) ?? prev);
      if (added) toast(`已加入素材库 ${added} 个${kind === "audio" ? "音乐" : "视频"}`, "ok");
    } finally {
      setBusyId(null);
      setScanning(false);
    }
  };

  const onRemove = async (item: LibraryItem) => {
    setBusyId(item.id);
    try {
      await api.removeLibraryItem(item.id);
      if (previewId === item.id) stopPreview();
      await refresh();
      setScan((prev) => prev?.map((c) => (c.path === item.sourcePath ? { ...c, inLibrary: false } : c)) ?? prev);
      toast(`已把「${item.name}」移出素材库（原文件未删除）`, "info");
    } catch (err) {
      toast(`移除失败：${String(err)}`, "warn");
    } finally {
      setBusyId(null);
    }
  };

  const onOpenProject = async (item: LibraryItem) => {
    setBusyId(item.id);
    try {
      const cur = useEditor.getState().project;
      if (cur) {
        try {
          await api.saveProject(cur);
        } catch {
          /* 当前工程即使保存失败也不影响从素材库新建工程 */
        }
      }
      const p = await api.createProjectFromLibrary(item.id);
      useApp.getState().upsertAndOpen(p);
      toast(`已用「${item.name}」创建工程`, "ok");
    } catch (err) {
      toast(`创建工程失败：${String(err)}`, "warn");
    } finally {
      setBusyId(null);
    }
  };

  const onUseMusic = async (item: LibraryItem) => {
    const st = useEditor.getState();
    if (!st.project) {
      toast("请先打开一个工程，再把音乐设为配乐", "info");
      return;
    }
    setBusyId(item.id);
    try {
      const track = await api.attachLibraryMusic(st.project.id, item.id);
      st.mutate((d) => {
        d.music = track;
      });
      toast(`已把「${item.name}」设为配乐`, "ok");
    } catch (err) {
      toast(`设置配乐失败：${String(err)}`, "warn");
    } finally {
      setBusyId(null);
    }
  };

  const sorted = sortLibraryItems(items, sortId);
  const pendingCount = scan?.filter((c) => !c.inLibrary).length ?? 0;

  return (
    <div className="library-browser">
      {!hideHead && (
        <div className="lib-head">
          <div>
            <h3>素材库</h3>
            <p>一次导入，之后每个工程都能直接复用，不用反复添加。</p>
          </div>
        </div>
      )}

      {!audioOnly && (
        <div className="lib-kind" role="tablist" aria-label="素材类型">
          <button
            type="button"
            role="tab"
            aria-selected={kind === "video"}
            className={kind === "video" ? "is-active" : ""}
            onClick={() => onKindChange("video")}
          >
            <Film size={14} /> 视频素材
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={kind === "audio"}
            className={kind === "audio" ? "is-active" : ""}
            onClick={() => onKindChange("audio")}
          >
            <Music size={14} /> 音乐素材
          </button>
        </div>
      )}

      <div className="lib-actions">
        <button type="button" className="btn btn-primary btn-sm" onClick={() => void onScan()} disabled={scanning}>
          <RefreshCw size={14} className={scanning ? "spin" : ""} />
          {scanning ? "扫描中…" : kind === "audio" ? "一键扫描本地音乐" : "一键扫描本地视频"}
        </button>
        <button type="button" className="btn btn-ghost btn-sm" onClick={() => void onImport()} disabled={importing}>
          <Upload size={14} />
          {importing ? "导入中…" : kind === "audio" ? "导入本地音乐" : "导入本地视频"}
        </button>
        <button type="button" className="btn btn-ghost btn-sm" onClick={() => void onImportFolder()} disabled={importing}>
          <FolderOpen size={14} />
          {importing ? "处理中…" : "导入文件夹"}
        </button>
      </div>
      <p className="lib-hint">
        {kind === "audio"
          ? "扫描会检查系统音乐、下载、桌面等常用目录；也可以手动选择本地音频或直接导入整个文件夹（mp3 / wav / flac / m4a / aac / ogg）。"
          : "扫描会检查系统视频、下载、桌面等常用目录；也可以手动选择本地视频或直接导入整个文件夹（mp4 / mov / mkv / webm）。"}
      </p>

      {scan && (
        <div className="lib-scan">
          <div className="lib-scan-head">
            <div>
              <strong>扫描结果</strong>
              <span>
                找到 {scan.length} 个，{pendingCount} 个未入库
              </span>
            </div>
            <div className="lib-scan-ops">
              <button type="button" className="mini-btn" onClick={() => void onAddAll()} disabled={!pendingCount || scanning}>
                <Plus size={12} /> 全部加入
              </button>
              <button type="button" className="mini-btn" onClick={() => setScan(null)}>
                收起
              </button>
            </div>
          </div>
          {scan.length === 0 ? (
            <div className="lib-empty is-small">常用目录里没找到{kind === "audio" ? "音频" : "视频"}文件，试试「导入本地{kind === "audio" ? "音乐" : "视频"}」手动选择。</div>
          ) : (
            <div className="lib-scan-list">
              {scan.map((c) => (
                <div key={c.path} className="lib-scan-row" title={c.path}>
                  <div className="lib-scan-name">
                    <span>{c.name}</span>
                    <em>
                      {fmtBytes(c.size)} · {fmtFileDate(c.modifiedAt)}
                    </em>
                  </div>
                  <button
                    type="button"
                    className={`mini-btn ${c.inLibrary ? "is-done" : ""}`}
                    disabled={c.inLibrary || busyId === c.path}
                    onClick={() => void onAddCandidate(c)}
                  >
                    {c.inLibrary ? (
                      <>
                        <Check size={12} /> 已在库
                      </>
                    ) : (
                      <>
                        <Plus size={12} /> 加入
                      </>
                    )}
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      <div className="lib-list-head">
        <div className="lib-section-title">
          <FolderOpen size={14} /> 素材库
          <em className="mono">{items.length}</em>
        </div>
        <select className="lib-sort" aria-label="素材排序" value={sortId} onChange={(e) => setSortId(e.target.value)}>
          {LIBRARY_SORTS.map((o) => (
            <option key={o.id} value={o.id}>
              {o.label}
            </option>
          ))}
        </select>
      </div>

      {loading ? (
        <div className="lib-empty">正在读取素材库…</div>
      ) : sorted.length === 0 ? (
        <div className="lib-empty">
          <p>素材库还是空的。</p>
          <span>点上面的「一键扫描本地{kind === "audio" ? "音乐" : "视频"}」或「导入本地{kind === "audio" ? "音乐" : "视频"}」，加入后所有工程都能直接用。</span>
        </div>
      ) : (
        <div className="lib-list">
          {sorted.map((item) => (
            <div key={item.id} className="lib-row">
              <div className="lib-icon">{item.kind === "audio" ? <Music size={16} /> : <Film size={16} />}</div>
              <div className="lib-row-main">
                <div className="lib-name" title={item.name}>
                  {item.name}
                </div>
                <div className="lib-meta mono">
                  {item.kind === "audio"
                    ? item.duration > 0
                      ? fmtClock(item.duration)
                      : "时长未知"
                    : `${item.width}×${item.height} · ${item.fps ? `${Math.round(item.fps)} fps` : "帧率未知"}${item.duration > 0 ? ` · ${fmtClock(item.duration)}` : ""}`}
                  {" · "}
                  {fmtBytes(item.size)}
                  {" · "}
                  文件 {fmtFileDate(item.modifiedAt)} · 入库 {fmtFileDate(item.addedAt)}
                </div>
                <div className="lib-row-actions">
                  {item.kind === "audio" && (
                    <button type="button" className="mini-btn" onClick={() => void togglePreview(item)}>
                      {previewId === item.id ? <Square size={12} /> : <Play size={12} />}
                      {previewId === item.id ? "停止" : "试听"}
                    </button>
                  )}
                  {item.kind === "video" && (
                    <button
                      type="button"
                      className="mini-btn lib-primary"
                      disabled={busyId === item.id}
                      onClick={() => void onOpenProject(item)}
                    >
                      <Play size={12} /> 用视频新建工程
                    </button>
                  )}
                  {item.kind === "audio" &&
                    (canUseMusic ? (
                      <button
                        type="button"
                        className="mini-btn lib-primary"
                        disabled={busyId === item.id}
                        onClick={() => void onUseMusic(item)}
                      >
                        <Music size={12} /> 设为配乐
                      </button>
                    ) : (
                      <span className="lib-note">到达剪辑台后可设为配乐</span>
                    ))}
                  <button
                    type="button"
                    className="mini-btn lib-remove"
                    disabled={busyId === item.id}
                    onClick={() => void onRemove(item)}
                    title="从素材库移除（不删除原文件）"
                  >
                    <Trash2 size={12} /> 移除
                  </button>
                </div>
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
