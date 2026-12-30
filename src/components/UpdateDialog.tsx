import { useState } from "react";
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  Download,
  ExternalLink,
  Gauge,
  RefreshCw,
  Server,
  Sparkles,
} from "lucide-react";
import { api } from "../lib/tauri";
import { APP_VERSION } from "../lib/version";
import {
  cleanReleaseNotes,
  formatBytes,
  formatReleaseDate,
  formatSpeed,
  orderSourceRows,
  progressPercent,
} from "../lib/update";
import { useUpdate } from "../store/update";
import { BrandMark } from "./Logo";
import { Modal, ModalHeader, Toggle } from "./ui";

export function UpdateDialog() {
  const dialogOpen = useUpdate((s) => s.dialogOpen);
  const phase = useUpdate((s) => s.phase);
  const info = useUpdate((s) => s.info);
  const probes = useUpdate((s) => s.probes);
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
  const rows = info ? orderSourceRows(info.sources, probes) : [];
  const firstOkId = rows.find((r) => r.probe?.ok)?.source.id ?? null;
  const percent = progressPercent(progress?.downloaded ?? 0, progress?.total ?? asset?.size ?? 0);
  const showSourceRows = available && info != null && ["probing", "downloading", "verifying", "ready", "error"].includes(phase);
  const isBusy = phase === "probing" || phase === "downloading" || phase === "verifying";

  const stateChip =
    phase === "checking"
      ? "检查中"
      : phase === "upToDate"
        ? "已是最新"
        : phase === "ready"
          ? "待安装"
          : phase === "error"
            ? "更新失败"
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

  return (
    <Modal open={dialogOpen} onClose={closeDialog} width={620} className="update-dialog">
      <ModalHeader title="版本更新" sub="自动识别新版本 · 多下载源测速 · 从最快线路下载" onClose={closeDialog} />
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
            {phase === "checking" && "正在连接 GitHub 检查最新版本…"}
            {phase === "upToDate" && `已是最新版本，星幕会在启动时按设置自动检查更新。`}
            {phase === "idle" && "点击「检查更新」识别 GitHub 上的最新版本，也可以开启自动更新。"}
            {available && latest && phase !== "checking" && phase !== "upToDate" && (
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
              <span>发现新版本后自动测速，并从最快下载源下载安装包。</span>
            </div>
            <Toggle checked={autoDownload} onChange={setAutoDownload} label="自动下载更新" />
          </div>
        </div>

        {available && notes && (
          <div className="update-notes-block">
            <div className="update-section-head">
              <span>更新内容{info?.releaseName ? ` · ${info.releaseName}` : ""}</span>
              <button
                type="button"
                className="update-link"
                onClick={() => void api.openExternal(info?.releaseUrl || "https://github.com/wang-stares/starveil-desktop/releases")}
              >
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
                <Gauge size={14} />
                {phase === "probing" && "正在测试下载源速度…"}
                {phase === "downloading" && `正在从 ${progress?.sourceLabel || "最快线路"} 下载`}
                {phase === "verifying" && "正在校验安装包完整性…"}
              </span>
              <span className="update-progress-pct">{phase === "probing" ? "测速中" : `${percent}%`}</span>
            </div>
            <div className="update-bar">
              <span
                className={phase === "probing" ? "is-indeterminate" : ""}
                style={{ width: phase === "probing" ? "38%" : phase === "verifying" ? "100%" : `${Math.max(2, percent)}%` }}
              />
            </div>
            <div className="update-progress-sub">
              {phase === "probing" && "同时测试各下载源，选择速度最快的一条线路"}
              {phase === "downloading" &&
                `${formatBytes(progress?.downloaded ?? 0)} / ${formatBytes(progress?.total ?? asset?.size ?? 0)} · ${formatSpeed(progress?.speedBps ?? 0)}`}
              {phase === "verifying" && "正在核对文件大小与 SHA-256，请稍候"}
            </div>
          </div>
        )}

        {available && showSourceRows ? (
          <div className="update-sources">
            <div className="update-section-head">
              <span>下载源测速</span>
              <em>
                {phase === "probing"
                  ? "正在同时测试各线路速度…"
                  : phase === "downloading"
                    ? "已选择最快可用线路"
                    : phase === "ready"
                      ? "已完成下载与校验"
                      : phase === "verifying"
                        ? "下载完成，正在校验"
                        : "自动选择最快线路"}
              </em>
            </div>
            <div className="update-source-list">
              {rows.map(({ source, probe }) => {
                const active = phase === "downloading" && progress?.sourceId === source.id;
                const state = probe == null ? (phase === "probing" ? "pending" : "waiting") : probe.ok ? "ok" : "fail";
                const fastest = probe?.ok === true && source.id === firstOkId;
                return (
                  <div key={source.id} className={`update-source is-${state} ${active ? "is-active" : ""}`}>
                    <span className="update-source-dot" />
                    <div className="update-source-meta">
                      <strong>{source.label}</strong>
                      <span>
                        {state === "pending" && "正在测速…"}
                        {state === "waiting" && "等待测速"}
                        {state === "fail" && `不可用${probe?.error ? ` · ${probe.error}` : ""}`}
                        {state === "ok" &&
                          (active
                            ? `正在下载 · ${formatSpeed(progress?.speedBps ?? 0)} · 延迟 ${probe?.latencyMs ?? 0} ms`
                            : `${source.url.startsWith("https://github.com/") ? "官方直连" : "镜像加速"} · 延迟 ${probe?.latencyMs ?? 0} ms`)}
                      </span>
                    </div>
                    <div className="update-source-side">
                      {state === "ok" && <span className="update-speed">{formatSpeed(probe?.speedBps ?? 0)}</span>}
                      {state === "pending" && <span className="update-spinner" />}
                      {fastest && active && <span className="update-best is-active-tag">使用中</span>}
                      {fastest && !active && phase !== "downloading" && <span className="update-best">最快</span>}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        ) : available ? (
          <div className="update-source-hint">
            <Server size={15} />
            <span>下载前会同时测试 GitHub 官方与 4 个镜像源的速度，自动从最快线路下载，并在完成后校验 SHA-256。</span>
          </div>
        ) : null}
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
            <div className="update-action-row">
              <button type="button" className="btn btn-primary btn-lg" onClick={() => void startDownload(false)}>
                <Download size={16} /> {phase === "error" ? "重新下载" : "立即下载"}
              </button>
              <button type="button" className="btn btn-ghost btn-lg" onClick={() => void checkForUpdates({ manual: true })}>
                <RefreshCw size={15} /> 重新检查
              </button>
            </div>
          )}
          {phase === "upToDate" && (
            <div className="update-action-row">
              <button type="button" className="btn btn-primary btn-lg" onClick={() => void checkForUpdates({ manual: true })}>
                <RefreshCw size={15} /> 重新检查更新
              </button>
              <button
                type="button"
                className="btn btn-ghost btn-lg"
                onClick={() => void api.openExternal(info?.releaseUrl || "https://github.com/wang-stares/starveil-desktop/releases")}
              >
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