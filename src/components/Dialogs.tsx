import { ArrowUpRight, FolderOpen, Keyboard, RefreshCw, Sparkles } from "lucide-react";
import { api } from "../lib/tauri";
import { useApp } from "../store/app";
import { BrandMark } from "./Logo";
import { Kbd, Modal, ModalHeader } from "./ui";
import { APP_VERSION } from "../lib/version";
import { useUpdate } from "../store/update";

export const SHORTCUTS: [string, string][] = [
  ["Space", "播放 / 暂停"],
  ["← / →", "上一帧 / 下一帧（按住 Shift 每次 10 帧）"],
  ["S", "在播放头切开画面"],
  ["D / Delete", "删除选中的字幕、运镜、标记或片段"],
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

export function SettingsDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const ffmpeg = useApp((s) => s.ffmpeg);
  return (
    <Modal open={open} onClose={onClose} width={600}>
      <ModalHeader title="设置" sub="星幕的全部能力都在本机完成" onClose={onClose} />
      <div className="settings-body">
        <section className="settings-section">
          <div className="settings-title">录制与导出</div>
          <div className="settings-row">
            <div>
              <strong>FFmpeg 编码器</strong>
              <span>负责把录制的画面与声音压制成 MP4，并在导出时生成成片。</span>
            </div>
            <span className={`pill ${ffmpeg?.ok ? "pill-ok" : "pill-warn"}`}>{ffmpeg?.ok ? "就绪" : "未找到"}</span>
          </div>
          <div className="settings-code mono">{ffmpeg?.version || "未检测到 FFmpeg。"}</div>
          <div className="settings-row">
            <div>
              <strong>工程与素材保存位置</strong>
              <span>每个工程单独存放于应用数据目录，视频与 project.json 一一对应。</span>
            </div>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => api.openExternal("https://github.com/wang-stares/starveil-desktop#readme")}
            >
              <FolderOpen size={13} /> 查看说明
            </button>
          </div>
        </section>

        <section className="settings-section">
          <div className="settings-title">
            <Keyboard size={14} /> 常用快捷键
          </div>
          <div className="settings-shortcuts">
            {SHORTCUTS.slice(0, 6).map(([k, d]) => (
              <div key={k} className="settings-shortcut">
                <Kbd>{k}</Kbd>
                <span>{d}</span>
              </div>
            ))}
          </div>
        </section>

        <section className="settings-section about-mini">
          <div className="about-brand">
            <BrandMark size={46} />
            <div>
              <div className="about-name">
                StarVeil <span className="about-cn">星幕</span>
              </div>
              <div className="about-ver mono">Desktop v{APP_VERSION} · 启明星 · MIT-0</div>
            </div>
          </div>
          <p className="about-p">
            灵感与功能对标来自开源项目 DogSC（神烦老狗，MIT）。星幕是独立实现的 Windows 版本，界面、品牌与代码均为原创。
          </p>
          <div className="about-links">
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => {
                onClose();
                useUpdate.getState().openDialog();
              }}
            >
              <RefreshCw size={13} /> 检查更新
            </button>
            <button type="button" className="btn btn-ghost btn-sm" onClick={() => void api.openExternal("https://github.com/laogou717/dogsc")}>
              <ArrowUpRight size={13} /> DogSC 原项目
            </button>
            <button type="button" className="btn btn-ghost btn-sm" onClick={() => void api.openExternal("https://github.com/wang-stares/starveil-desktop")}>
              <ArrowUpRight size={13} /> 星幕仓库
            </button>
            <span className="settings-spark">
              <Sparkles size={13} /> 把屏幕，录成一块星幕
            </span>
          </div>
        </section>
      </div>
    </Modal>
  );
}