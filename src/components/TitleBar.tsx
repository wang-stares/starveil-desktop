import { useEffect, useState } from "react";
import { Minus, Square, X, Copy } from "lucide-react";
import { IS_TAURI } from "../lib/tauri";
import { useApp } from "../store/app";
import { useEditor } from "../store/editor";
import { BrandMark } from "./Logo";

export function TitleBar() {
  const screen = useApp((s) => s.screen);
  const projectName = useApp((s) => s.active?.name);
  const editorName = useEditor((s) => s.project?.name);
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!IS_TAURI) return;
    let unlisten: (() => void) | undefined;
    void (async () => {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const win = getCurrentWindow();
      setMaximized(await win.isMaximized());
      unlisten = await win.onResized(async () => {
        try {
          setMaximized(await win.isMaximized());
        } catch {
          /* noop */
        }
      });
    })();
    return () => unlisten?.();
  }, []);

  const winAction = async (action: "min" | "max" | "close") => {
    if (!IS_TAURI) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    const win = getCurrentWindow();
    if (action === "min") await win.minimize();
    else if (action === "max") await win.toggleMaximize();
    else await win.close();
  };

  const label = screen === "home" ? "创作台" : screen === "record" ? "新建录制" : editorName ?? projectName ?? "剪辑台";

  return (
    <header className="titlebar" data-tauri-drag-region onDoubleClick={() => void winAction("max")}>
      <div className="titlebar-left" data-tauri-drag-region>
        <BrandMark size={19} />
        <span className="titlebar-brand" data-tauri-drag-region>
          StarVeil
        </span>
        <span className="titlebar-sep" data-tauri-drag-region />
        <span className="titlebar-context" data-tauri-drag-region>
          {label}
        </span>
      </div>
      {IS_TAURI && (
        <div className="win-controls">
          <button type="button" className="win-btn" onClick={() => void winAction("min")} aria-label="最小化">
            <Minus size={15} />
          </button>
          <button type="button" className="win-btn" onClick={() => void winAction("max")} aria-label="最大化">
            {maximized ? <Copy size={13} /> : <Square size={12} />}
          </button>
          <button type="button" className="win-btn win-close" onClick={() => void winAction("close")} aria-label="关闭到托盘" title="关闭到托盘（托盘右键菜单可退出星幕）">
            <X size={15} />
          </button>
        </div>
      )}
    </header>
  );
}