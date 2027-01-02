import { useState } from "react";
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  Download,
  ExternalLink,
  RefreshCw,
  Sparkles,
} from "lucide-react";
import { api } from "../lib/tauri";
import { APP_VERSION, IS_DEV_VERSION } from "../lib/version";
import {
  cleanReleaseNotes,
  formatBytes,
  formatReleaseDate,
  formatSpeed,
  progressPercent,
  updateBrowserFallbackUrl,
  updateCdnSourceUrl,
  DEFAULT_RELEASES_URL,
} from "../lib/update";
import { useUpdate } from "../store/update";
import { BrandMark } from "./Logo";
import { Modal, ModalHeader, Toggle } from "./ui";

export function UpdateDialog() {
  const dialogOpen = useUpdate((s) => s.dialogOpen);
  const phase = useUpdate((s) => s.phase);
  const info = useUpdate((s) => s.info);
  const progress = useUpdate((s) => s.progress);
  const error = useUpdate((s) => s.error);
  const autoCheck = useUpdate((s) => s.autoCheck);
  const autoDownload = useUpdate((s) => s.autoDownload);
  const cancelling = useUpdate((s) => s.cancelling);
  const closeDialog = useUpdate((s) => s.closeDialog);
  const setAutoCheck = useUpdate((s) => s.setAutoCheck);
  const setAutoDownload = useUpdate((s) => s.setAutoDownload);
  const checkForUpdates = useUpdate((s) => s.checkForUpdates);
  const startDownload = useUpdate((s) => s.startDownload);
  const cancelDownload = useUpdate((s) => s.cancelDownload);
  const install = useUpdate((s) => s.install);
  const [installing, setInstalling] = useState(false);

  const available = info?.available === true;
  const latest = info?.latestVersion ?? (available ? "" : APP_VERSION);
  const asset = info?.asset ?? null;
  const notes = cleanReleaseNotes(info?.notes ?? "");
  const released = formatReleaseDate(info?.publishedAt ?? "");
  const total = progress?.total ?? asset?.size ?? 0;
  const downloaded = progress?.downloaded ?? 0;
  const percent = progressPercent(downloaded, total);
  const isBusy = phase === "downloading" || phase === "verifying";
  const hasPartial = available && !isBusy && phase !== "ready" && downloaded > 0;

  const stateChip =
    phase === "checking"
      ? "检查中"
      : phase === "upToDate"
        ? "已是最新"
        : phase === "ready"
          ? "待安装"
          : phase === "error"
            ? available
              ? "更新未完成"
              : "检查失败"
            : available
              ? "发现新版本"
              : "版本更新";

  const doInstall = async () => {
    if (installing) return;
    setInstalling(true);
    try {
      await install();
    } finally {
      setInstalling(false);
    }
  };

  const cdnUrl = updateCdnSourceUrl(info);
  const openReleasePage = () => {
    void api.openExternal(info?.releaseUrl || DEFAULT_RELEASES_URL);
  };
  const openBrowserDownload = () => {
    void api.openExternal(updateBrowserFallbackUrl(info));
  };

  return (
    <Modal open={dialogOpen} onClose={closeDialog} width={620} className="update-dialog">
      <ModalHeader
        title="版本更新"
        sub={`${IS_DEV_VERSION ? "开发阶段 0.x · " : ""}自动识别新版本 · 断点续传 · 线路自动切换 · 失败自动重试`}
        onClose={closeDialog}
      />
      <div className="update-body">
        <div className={`update-hero ${available ? "is-new" : ""} ${phase === "ready" ? "is-ready" : ""}`}>
          <div className="update-hero-main">
            <BrandMark size={46} />
            <div className="update-hero-text">
              <strong>StarVeil 星幕</strong>
              <span>当前版本 Desktop v{APP_VERSION} · Windows 桌面端</span>
            </div>
            <div className="update-hero-versions">
              {available && latest ? (
                <>
                  <span className="update-ver-current">v{APP_VERSION}</span>
                  <ArrowRight size={14} />
                  <span className="update-ver-next">v{latest}</span>
                </>
              ) : (
                <span className={`update-state-chip tone-${phase}`}>
                  {phase === "checking" && <RefreshCw size={12} className="spin" />}
                  {phase === "upToDate" && <CheckCircle2 size={12} />}
                  {phase === "ready" && <Download size={12} />}
                  {stateChip}
                </span>
              )}
            </div>
          </div>
          <div className="update-hero-sub">
            {phase === "checking" && "正在检查最新版本…"}
            {phase === "upToDate" && "当前已是最新版本（开发阶段只接收低于 1.0.0 的版本），星幕会在启动时按设置自动检查更新。"}
            {phase === "idle" && "点击「检查更新」识别最新版本，也可以开启自动更新。"}
            {phase === "ready" && latest && (
              <>
                新版本 <strong>v{latest}</strong> 已下载并校验完成，点击下方按钮即可安装。
              </>
            )}
            {phase === "error" && !available && "检查更新没有完成，请检查网络后重试。"}
            {phase === "error" &&
              available &&
              `更新暂时中断：已保留进度并会自动重试，网络恢复后会立即续传；也可以点击下方按钮立即重试，或用浏览器${cdnUrl ? "从 CDN 镜像直接下载" : "打开发布页"}。`}
            {phase === "available" && latest && (
              <>
                发现新版本 <strong>v{latest}</strong>
                {released && <> · 发布于 {released}</>}
                {asset && asset.size > 0 && <> · 安装包 {formatBytes(asset.size)}</>}
              </>
            )}
          </div>
        </div>

        <div className="update-auto-card">
          <div className="update-auto-row">
            <div>
              <strong>自动检查更新</strong>
              <span>启动星幕时自动识别新版本，不打断当前工作。</span>
            </div>
            <Toggle checked={autoCheck} onChange={setAutoCheck} label="自动检查更新" />
          </div>
          <div className="update-auto-divider" />
          <div className="update-auto-row">
            <div>
              <strong>自动下载更新</strong>
              <span>发现新版本后自动分块下载，支持断点续传、自动换线与断网续传。</span>
            </div>
            <Toggle checked={autoDownload} onChange={setAutoDownload} label="自动下载更新" />
          </div>
        </div>

        {available && notes && (
          <div className="update-notes-block">
            <div className="update-section-head">
              <span>更新内容{info?.releaseName ? ` · ${info.releaseName}` : ""}</span>
              <button type="button" className="update-link" onClick={openReleasePage}>
                完整发布说明 <ExternalLink size={11} />
              </button>
            </div>
            <div className="update-notes">{notes}</div>
          </div>
        )}

        {isBusy && (
          <div className="update-progress-block">
            <div className="update-progress-head">
              <span className="update-progress-title">
                <Download size={14} />
                {phase === "downloading"
                  ? progress?.sourceLabel
                    ? `正在从 ${progress.sourceLabel} 下载`
                    : "正在连接下载线路…"
                  : "正在校验安装包完整性…"}
              </span>
              <span className="update-progress-pct">{phase === "verifying" ? "校验中" : `${percent}%`}</span>
            </div>
            <div className="update-bar">
              <span style={{ width: phase === "verifying" ? "100%" : `${Math.max(2, percent)}%` }} />
            </div>
            <div className="update-progress-sub">
              {phase === "downloading" &&
                (progress?.sourceId
                  ? `${formatBytes(downloaded)} / ${formatBytes(total)} · ${formatSpeed(progress?.speedBps ?? 0)} · 已开启断点续传`
                  : "线路失败自动换线重试，已下载的部分不会丢")}
              {phase === "verifying" && "正在核对文件大小、SHA-256 与安装包格式，请稍候"}
            </div>
          </div>
        )}

        {hasPartial && (
          <div className="update-source-hint">
            <Download size={15} />
            <span>
              已下载 {formatBytes(downloaded)} / {formatBytes(total)}，继续下载会从断点接着传，不会从头开始。
            </span>
          </div>
        )}

        {available && phase === "available" && !hasPartial && (
          <div className="update-source-hint">
            <Download size={15} />
            <span>内置 10 条线路（官方直连 + 9 条加速线路）与星幕 CDN 镜像会自动切换；断网后保留进度，网络恢复立即续传，完成后校验 SHA-256 与安装包格式。</span>
          </div>
        )}
      </div>

      <div className="update-footer">
        {error && (
          <div className="update-error">
            <AlertTriangle size={15} />
            <span>{error}</span>
          </div>
        )}

        <div className="update-actions">
          {phase === "checking" && (
            <button type="button" className="btn btn-primary btn-lg update-main-btn" disabled>
              <RefreshCw size={16} className="spin" /> 正在检查更新…
            </button>
          )}
          {isBusy && (
            <button type="button" className="btn btn-ghost update-main-btn" onClick={cancelDownload} disabled={cancelling}>
              {cancelling ? "正在取消下载…" : "取消下载"}
            </button>
          )}
          {phase === "ready" && (
            <>
              <button type="button" className="btn btn-primary btn-lg update-main-btn" onClick={() => void doInstall()} disabled={installing}>
                <Download size={16} /> {installing ? "正在启动安装程序…" : "立即安装并退出星幕"}
              </button>
              <div className="update-action-hint">
                <Sparkles size={12} /> 将启动 Windows 安装程序，按提示完成安装即可；现有工程与素材不会被删除。
              </div>
            </>
          )}
          {(phase === "available" || (phase === "error" && available)) && (
            <>
              <div className="update-action-row">
                <button type="button" className="btn btn-primary btn-lg" onClick={() => void startDownload(false)}>
                  <Download size={16} /> {hasPartial || error ? (downloaded > 0 ? "继续下载" : "重试下载") : "立即下载"}
                </button>
                <button
                  type="button"
                  className="btn btn-ghost btn-lg"
                  onClick={openBrowserDownload}
                  title={cdnUrl ? "用系统浏览器直接打开 CDN 镜像下载安装包" : "用系统浏览器打开发布页"}
                >
                  <ExternalLink size={15} /> {cdnUrl ? "浏览器从 CDN 下载" : "用浏览器打开发布页"}
                </button>
              </div>
              <button type="button" className="btn btn-ghost update-main-btn" onClick={() => void checkForUpdates({ manual: true })}>
                <RefreshCw size={14} /> 重新检查
              </button>
            </>
          )}
          {phase === "upToDate" && (
            <div className="update-action-row">
              <button type="button" className="btn btn-primary btn-lg" onClick={() => void checkForUpdates({ manual: true })}>
                <RefreshCw size={15} /> 重新检查更新
              </button>
              <button type="button" className="btn btn-ghost btn-lg" onClick={openReleasePage}>
                <ExternalLink size={14} /> 历史版本
              </button>
            </div>
          )}
          {(phase === "idle" || (phase === "error" && !available)) && (
            <button type="button" className="btn btn-primary btn-lg update-main-btn" onClick={() => void checkForUpdates({ manual: true })}>
              <RefreshCw size={15} /> {phase === "error" ? "重新检查更新" : "检查更新"}
            </button>
          )}
        </div>
      </div>
    </Modal>
  );
}
