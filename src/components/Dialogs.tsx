import { useEffect, useState } from "react";
import {
  ArrowUpRight,
  Info,
  Keyboard,
  Layers,
  LibraryBig,
  RefreshCw,
  ScrollText,
  ShieldCheck,
  SlidersHorizontal,
  X,
} from "lucide-react";
import { api } from "../lib/tauri";
import { useApp } from "../store/app";
import { BrandMark } from "./Logo";
import { Kbd, Modal, ModalHeader, Toggle } from "./ui";
import { APP_VERSION, IS_DEV_VERSION } from "../lib/version";
import { useUpdate } from "../store/update";
import { formatSpeed, progressPercent } from "../lib/update";
import { ratioInfo, SCENE_PRESETS } from "../lib/scene";
import { LibraryBrowser } from "./LibraryBrowser";
import type { LibraryKind } from "../lib/types";
import { applyAutostartPreference, loadAutostartPreference } from "../lib/autostart";
import { ReleaseHistoryDialog } from "./AnnouncementDialog";

export const SHORTCUTS: [string, string][] = [
  ["Space", "播放 / 暂停"],
  ["← / →", "上一帧 / 下一帧（按住 Shift 每次 10 帧）"],
  ["S", "在播放头切开画面"],
  ["D / Delete", "删除选中的字幕、运镜、标记或片段"],
  ["Ctrl + D", "复制选中的字幕、标题或画面片段"],
  ["Q / W", "把选中片段片头 / 片尾修剪到播放头"],
  ["M", "在播放头添加标记"],
  ["拖字幕条", "拖动条身改出现时间，拖两端手柄改起止点"],
  ["Ctrl + Z / Ctrl + Y", "撤销 / 重做"],
  ["Ctrl + E", "打开导出"],
  ["Ctrl + S", "立即保存工程"],
  ["Ctrl + /", "打开快捷键列表"],
  ["Esc", "关闭弹窗或退出专注看片"],
];

export function ShortcutsDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  return (
    <Modal open={open} onClose={onClose} width={520}>
      <ModalHeader title="快捷键" sub="剪辑台上的一切都可以用键盘完成" onClose={onClose} />
      <div className="shortcut-list">
        {SHORTCUTS.map(([key, desc]) => (
          <div className="shortcut-row" key={key}>
            <span className="shortcut-desc">{desc}</span>
            <span className="shortcut-keys">
              {key.split(" / ").map((k, i) => (
                <span key={k}>
                  {i > 0 && <em>/</em>}
                  <Kbd>{k}</Kbd>
                </span>
              ))}
            </span>
          </div>
        ))}
      </div>
      <div className="modal-foot">
        <span className="modal-hint">时间线里的字幕条与画面片段手柄都能直接拖；双击滑杆恢复默认值。</span>
        <button type="button" className="btn btn-primary" onClick={onClose}>
          好的
        </button>
      </div>
    </Modal>
  );
}

type SettingsTab = "general" | "library" | "templates" | "shortcuts" | "about";

const SETTINGS_TABS: { id: SettingsTab; label: string; icon: React.ReactNode }[] = [
  { id: "general", label: "通用", icon: <SlidersHorizontal size={14} /> },
  { id: "library", label: "素材库", icon: <LibraryBig size={14} /> },
  { id: "templates", label: "场景模板", icon: <Layers size={14} /> },
  { id: "shortcuts", label: "快捷键", icon: <Keyboard size={14} /> },
  { id: "about", label: "关于与更新", icon: <Info size={14} /> },
];

const GUIDE_STEPS: [string, string, string][] = [
  ["01", "录一段操作", "在「新建录制」里选显示器或窗口，设置帧率与麦克风。开始后每次点击都会记录为运镜依据。"],
  ["02", "让镜头自己动", "点击会生成推近与回落，连续的点击合并为一次运镜，焦点平滑移动。右栏可调倍率、停留与缓动。"],
  ["03", "剪掉口误", "把播放头移到口误开头按 S 切开，移到结尾再按 S，选中中间片段按 D 删除，后面的画面自动接上。"],
  ["04", "字幕与场景", "在字幕页添加并校对台词，在画布页调比例、背景与圆角；需要配乐时点左侧「音乐」直接添加本地音乐或从素材库选曲。"],
  ["05", "导出成片", "按 Ctrl + E 打开导出，选择 1080p / 720p、帧率与画质，导出为 MP4 或仅音频 M4A。"],
];

export function SettingsDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const ffmpeg = useApp((s) => s.ffmpeg);
  const toast = useApp((s) => s.toast);
  const [tab, setTab] = useState<SettingsTab>("general");
  const [launchOnStartup, setLaunchOnStartup] = useState(loadAutostartPreference);
  const [libraryKind, setLibraryKind] = useState<LibraryKind>("video");
  const [historyOpen, setHistoryOpen] = useState(false);

  const phase = useUpdate((s) => s.phase);
  const info = useUpdate((s) => s.info);
  const progress = useUpdate((s) => s.progress);
  const autoCheck = useUpdate((s) => s.autoCheck);
  const autoDownload = useUpdate((s) => s.autoDownload);
  const setAutoCheck = useUpdate((s) => s.setAutoCheck);
  const setAutoDownload = useUpdate((s) => s.setAutoDownload);
  const openUpdate = useUpdate((s) => s.openDialog);
  const checkForUpdates = useUpdate((s) => s.checkForUpdates);
  const installUpdate = useUpdate((s) => s.install);

  // 打开「关于与更新」时重新检查一次：启动时的结果可能已经过时（例如期间刚发了新版本）。
  useEffect(() => {
    if (!open || tab !== "about") return;
    void checkForUpdates({ manual: false });
  }, [open, tab, checkForUpdates]);

  const updateAvailable = info?.available === true;
  const latest = info?.latestVersion ?? "";
  const percent = progressPercent(progress?.downloaded ?? 0, progress?.total ?? info?.asset?.size ?? 0);
  const busy = phase === "downloading" || phase === "verifying";
  const ready = phase === "ready";

  let updateTitle = `当前版本 v${APP_VERSION}`;
  let updateSub = IS_DEV_VERSION
    ? "开发阶段 0.x，只接收低于 1.0.0 的版本。"
    : autoCheck
      ? "星幕会在启动时按设置自动检查更新。"
      : "启动时自动检查已关闭，可随时点击检查更新。";
  let updateAction = "检查更新";
  if (phase === "checking") {
    updateTitle = "正在检查更新…";
    updateSub = "正在从 GitHub Releases 获取最新 0.x 正式版。";
    updateAction = "检查中…";
  } else if (ready) {
    updateTitle = `新版本 v${latest} 已就绪`;
    updateSub = "安装包已下载并校验完成，点击即可安装。";
    updateAction = "立即安装";
  } else if (busy) {
    updateTitle = `正在更新到 v${latest}`;
    updateSub =
      phase === "verifying"
        ? "正在校验安装包…"
        : `${progress?.sourceLabel || "正在连接下载线路"} · ${formatSpeed(progress?.speedBps ?? 0)} · ${percent}%`;
    updateAction = "查看进度";
  } else if (phase === "error") {
    updateTitle = updateAvailable ? `新版本 v${latest} 下载未完成` : "检查更新失败";
    updateSub = "点击查看详情并重试，或稍后再检查。";
    updateAction = "查看详情";
  } else if (updateAvailable) {
    updateTitle = `发现新版本 v${latest}`;
    updateSub = "点击查看更新内容和安装包。";
    updateAction = "查看更新";
  } else if (phase === "upToDate") {
    updateSub = autoCheck
      ? "当前已是最新版本，星幕会在启动时按设置自动检查更新。"
      : "当前已是最新版本。启动时自动检查已关闭，可随时点击检查更新。";
  }

  const toggleAutostart = async (next: boolean) => {
    const prev = launchOnStartup;
    setLaunchOnStartup(next);
    try {
      await applyAutostartPreference(next);
    } catch (err) {
      setLaunchOnStartup(prev);
      toast(`设置开机自启动失败：${String(err)}`, "warn");
    }
  };

  const onUpdateAction = () => {
    if (phase === "checking") return;
    if (ready) {
      void installUpdate();
      return;
    }
    onClose();
    openUpdate();
  };

  return (
    <>
    <Modal open={open} onClose={onClose} width={860} className="settings-modal">
      <div className="settings-modal-inner">
        <header className="settings-modal-head">
          <div>
            <h2>设置</h2>
            <p>录制与导出、素材库、场景模板、快捷键与关于 · 改动即时保存在本机</p>
          </div>
          <button type="button" className="settings-close" onClick={onClose} aria-label="关闭设置">
            <X size={15} />
          </button>
        </header>

        <div className="settings-tabs" role="tablist" aria-label="设置分类">
          {SETTINGS_TABS.map((item) => (
            <button
              key={item.id}
              type="button"
              role="tab"
              aria-selected={tab === item.id}
              className={`settings-tab ${tab === item.id ? "is-active" : ""}`}
              onClick={() => setTab(item.id)}
            >
              {item.icon}
              <span>{item.label}</span>
              {item.id === "about" && (updateAvailable || ready) && <i className="settings-tab-dot" />}
            </button>
          ))}
        </div>

        <div className="settings-modal-body">
          {tab === "general" && (
            <>
              <section className="settings-group">
                <h3 className="settings-group-title">录制与导出</h3>
                <div className="settings-card">
                  <div className="settings-row">
                    <div className="settings-row-copy">
                      <strong>FFmpeg 编码器</strong>
                      <span>负责把录制的画面与声音压制成 MP4，并在导出时生成成片。</span>
                    </div>
                    <span className={`pill ${ffmpeg?.ok ? "pill-ok" : "pill-warn"}`}>{ffmpeg?.ok ? "就绪" : "未找到"}</span>
                  </div>
                  <div className="settings-code mono">{ffmpeg?.version || "未检测到 FFmpeg。请重新安装星幕，或设置 STARVEIL_FFMPEG 指向 ffmpeg.exe。"}</div>
                  <div className="settings-row">
                    <div className="settings-row-copy">
                      <strong>工程与素材保存位置</strong>
                      <span>每个工程单独存放在应用数据目录的 projects 下，包含原片、project.json 与预览缓存；素材库独立保存在同一数据目录中。</span>
                    </div>
                  </div>
                </div>
              </section>

              <section className="settings-group">
                <h3 className="settings-group-title">启动</h3>
                <div className="settings-card">
                  <div className="settings-row">
                    <div className="settings-row-copy">
                      <strong>开机自启动</strong>
                      <span>登录 Windows 后自动在系统托盘启动星幕，不弹出主窗口。默认开启，可随时在这里关闭。</span>
                    </div>
                    <Toggle
                      checked={launchOnStartup}
                      onChange={(v) => void toggleAutostart(v)}
                      label="开机自启动"
                    />
                  </div>
                </div>
              </section>

              <section className="settings-group">
                <h3 className="settings-group-title">更新</h3>
                <div className="settings-card">
                  <div className="settings-row">
                    <div className="settings-row-copy">
                      <strong>启动时自动检查更新</strong>
                      <span>启动星幕时自动识别新版本，不打断当前工作。</span>
                    </div>
                    <Toggle checked={autoCheck} onChange={setAutoCheck} label="启动时自动检查更新" />
                  </div>
                  <div className="settings-row">
                    <div className="settings-row-copy">
                      <strong>发现新版本后自动下载</strong>
                      <span>后台分块下载安装包，支持断点续传与线路切换。</span>
                    </div>
                    <Toggle checked={autoDownload} onChange={setAutoDownload} label="发现新版本后自动下载" />
                  </div>
                </div>
              </section>
            </>
          )}

          {tab === "library" && (
            <section className="settings-group">
              <h3 className="settings-group-title">素材库</h3>
              <p className="settings-group-desc">音乐和视频一次导入，之后每个工程都能直接复用；剪辑时也可以在「素材库」标签里直接选用。</p>
              <div className="settings-card settings-library-card">
                <LibraryBrowser kind={libraryKind} onKindChange={setLibraryKind} canUseMusic={false} hideHead />
              </div>
            </section>
          )}

          {tab === "templates" && (
            <section className="settings-group">
              <h3 className="settings-group-title">内置场景模板</h3>
              <p className="settings-group-desc">剪辑时可在右上角「场景预设」一键套用，也可以把当前外观另存为你的专属预设。</p>
              <div className="template-grid settings-template-grid">
                {SCENE_PRESETS.map((preset) => {
                  const ratio = ratioInfo(preset.scene.ratio);
                  return (
                    <div className="template-card" key={preset.id} title={ratio.label}>
                      <div
                        className="template-swatch"
                        style={{ background: `linear-gradient(${preset.scene.bgAngle}deg, ${preset.scene.bgFrom}, ${preset.scene.bgTo})` }}
                      >
                        <div
                          className="template-inner"
                          style={{
                            borderRadius: `${preset.scene.radius * 1.3}px`,
                            boxShadow: `0 8px 20px rgba(0,0,0,${preset.scene.shadow / 140})`,
                          }}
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
            </section>
          )}

          {tab === "shortcuts" && (
            <section className="settings-group">
              <h3 className="settings-group-title">剪辑快捷键</h3>
              <div className="settings-card settings-shortcut-card">
                {SHORTCUTS.map(([key, desc]) => (
                  <div className="settings-shortcut-row" key={key}>
                    <span>{desc}</span>
                    <span className="settings-shortcut-keys">
                      {key.split(" / ").map((k, i) => (
                        <span key={k}>
                          {i > 0 && <em>/</em>}
                          <Kbd>{k}</Kbd>
                        </span>
                      ))}
                    </span>
                  </div>
                ))}
              </div>
            </section>
          )}

          {tab === "about" && (
            <>
              <section className="settings-group">
                <h3 className="settings-group-title">关于星幕</h3>
                <div className="settings-card settings-about-card">
                  <div className="about-brand">
                    <BrandMark size={50} />
                    <div>
                      <div className="about-name">
                        StarVeil <span className="about-cn">星幕</span>
                      </div>
                      <div className="about-ver mono">Desktop v{APP_VERSION} · 启明星 · MIT-0</div>
                    </div>
                  </div>
                  <p className="about-p">
                    星幕是一款 Windows 端的自动运镜录屏与剪辑工作室：录下屏幕操作，点击自动生成推近与运镜，在时间线上精剪、加字幕与场景，再导出成片。
                  </p>
                </div>
              </section>

              <section className="settings-group">
                <h3 className="settings-group-title">版本更新</h3>
                <div className="settings-card">
                  <div className="settings-row">
                    <div className="settings-row-copy">
                      <strong>{updateTitle}</strong>
                      <span>{updateSub}</span>
                    </div>
                    <button type="button" className="btn btn-primary btn-sm" disabled={phase === "checking"} onClick={onUpdateAction}>
                      <RefreshCw size={13} /> {updateAction}
                    </button>
                  </div>
                  <div className="settings-release-row">
                    <button type="button" className="btn btn-ghost btn-sm" onClick={() => setHistoryOpen(true)}>
                      <ScrollText size={13} /> 查看更新公告
                    </button>
                    <span className="settings-release-hint">查看本版及历史版本的改动内容</span>
                  </div>
                </div>
              </section>

              <section className="settings-group">
                <h3 className="settings-group-title">使用指南</h3>
                <div className="settings-card settings-guide-card">
                  {GUIDE_STEPS.map(([n, t, d]) => (
                    <div className="guide-item settings-guide-item" key={n}>
                      <span className="guide-num mono">{n}</span>
                      <div>
                        <div className="guide-title">{t}</div>
                        <div className="guide-desc">{d}</div>
                      </div>
                    </div>
                  ))}
                </div>
              </section>

              <section className="settings-group">
                <h3 className="settings-group-title">链接与致谢</h3>
                <div className="settings-card settings-links-card">
                  <button type="button" className="settings-link-row" onClick={() => void api.openExternal("https://github.com/wang-stares/starveil-desktop")}>
                    <span>星幕 GitHub 仓库</span>
                    <ArrowUpRight size={14} />
                  </button>
                  <button type="button" className="settings-link-row" onClick={() => void api.openExternal("https://github.com/wang-stares")}>
                    <span>作者 wang-stares</span>
                    <ArrowUpRight size={14} />
                  </button>
                </div>
              </section>
            </>
          )}
        </div>

        <footer className="settings-modal-foot">
          <span className="settings-foot-left">
            <ShieldCheck size={13} /> 数据仅保存在本机 · 无联网遥测
          </span>
          <span className="mono">StarVeil Desktop v{APP_VERSION}</span>
        </footer>
      </div>
    </Modal>
    <ReleaseHistoryDialog open={historyOpen} onClose={() => setHistoryOpen(false)} />
    </>
  );
}
