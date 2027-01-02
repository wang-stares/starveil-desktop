import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  ArrowLeft,
  Captions as CaptionsIcon,
  Check,
  ChevronDown,
  Download,
  Film,
  Keyboard,
  Layers,
  LibraryBig,
  Music,
  MousePointer2,
  Pencil,
  Settings2,
  Sparkles,
  Type,
} from "lucide-react";
import { useApp } from "../store/app";
import { useEditor, type LeftTab } from "../store/editor";
import { api } from "../lib/tauri";
import { allPresets } from "../lib/presets";
import { clamp, timelineDuration } from "../lib/zoom";
import { buildTimelineLayout } from "../lib/timeline";
import { APP_VERSION } from "../lib/version";
import { ratioInfo } from "../lib/scene";
import { BrandMark } from "./Logo";
import { Monitor } from "./Monitor";
import { Timeline } from "./Timeline";
import { LeftPanel } from "./LeftPanel";
import { Inspector } from "./Inspector";
import { ExportDialog } from "./ExportDialog";
import { SettingsDialog, ShortcutsDialog } from "./Dialogs";
import { Popover, Segmented } from "./ui";

const RAIL: { tab: LeftTab; label: string; icon: React.ReactNode }[] = [
  { tab: "media", label: "素材", icon: <Film size={18} /> },
  { tab: "music", label: "音乐", icon: <Music size={18} /> },
  { tab: "captions", label: "字幕", icon: <CaptionsIcon size={18} /> },
  { tab: "titles", label: "标题", icon: <Type size={18} /> },
  { tab: "motion", label: "运镜", icon: <MousePointer2 size={18} /> },
  { tab: "scenes", label: "场景", icon: <Layers size={18} /> },
  { tab: "assistant", label: "助手", icon: <Sparkles size={18} /> },
  { tab: "library", label: "素材库", icon: <LibraryBig size={18} /> },
];

export function EditorView() {
  const project = useEditor((s) => s.project);
  const saved = useEditor((s) => s.saved);
  const leftTab = useEditor((s) => s.leftTab);
  const goHome = useApp((s) => s.goHome);
  const toast = useApp((s) => s.toast);
  const activeFromApp = useApp((s) => s.active);

  const [exportOpen, setExportOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [draftName, setDraftName] = useState("");
  const nameInputRef = useRef<HTMLInputElement>(null);

  // 进入编辑器时载入工程
  useEffect(() => {
    if (activeFromApp) {
      useEditor.getState().init(activeFromApp);
      useApp.setState({ active: activeFromApp });
    }
  }, [activeFromApp?.id]);

  useEffect(() => {
    if (renaming) {
      nameInputRef.current?.focus();
      nameInputRef.current?.select();
    }
  }, [renaming]);

  // 全局快捷键
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const typing =
        !!target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable);
      const mod = e.ctrlKey || e.metaKey;
      const st = useEditor.getState();
      if (!st.project) return;

      if (mod && (e.key === "e" || e.key === "E")) {
        e.preventDefault();
        setExportOpen(true);
        return;
      }
      if (mod && e.key === "/") {
        e.preventDefault();
        setShortcutsOpen((v) => !v);
        return;
      }
      if (mod && (e.key === "s" || e.key === "S")) {
        e.preventDefault();
        void api.saveProject(st.project).then(() => {
          useEditor.setState({ saved: true });
          toast("工程已保存", "ok");
        });
        return;
      }
      if (mod && (e.key === "z" || e.key === "Z")) {
        if (typing) return;
        e.preventDefault();
        if (e.shiftKey) st.redo();
        else st.undo();
        return;
      }
      if (mod && (e.key === "y" || e.key === "Y")) {
        if (typing) return;
        e.preventDefault();
        st.redo();
        return;
      }
      if (mod && (e.key === "d" || e.key === "D")) {
        if (typing) return;
        e.preventDefault();
        st.duplicateSelection();
        return;
      }
      if (typing || mod) return;

      switch (e.key) {
        case " ":
          e.preventDefault();
          if (!st.playing && st.t >= timelineDuration(st.project) - 0.03) st.setT(0);
          st.setPlaying(!st.playing);
          break;
        case "s":
        case "S":
          e.preventDefault();
          st.splitAtPlayhead();
          break;
        case "d":
        case "D":
        case "Delete":
        case "Backspace":
          e.preventDefault();
          st.deleteSelection();
          break;
        case "q":
        case "Q":
        case "w":
        case "W": {
          e.preventDefault();
          if (!st.selectedSegmentId) {
            toast("先在时间线上选一个画面片段", "info");
            break;
          }
          const p = st.project;
          const segIdx = p.segments.findIndex((s) => s.id === st.selectedSegmentId);
          if (segIdx < 0) break;
          const layout = buildTimelineLayout(p.segments);
          const span = layout.spans[segIdx];
          if (!span) break;
          const local = clamp(st.t - span.start, 0.35, span.duration - 0.05);
          const edge = e.key.toLowerCase() === "q" ? "left" : "right";
          st.trimSegment(p.segments[segIdx].id, edge, span.start + local);
          break;
        }
        case "m":
        case "M":
          e.preventDefault();
          st.addMarker();
          break;
        case "ArrowLeft":
        case "ArrowRight": {
          e.preventDefault();
          st.setPlaying(false);
          const fps = st.project.asset.fps || 30;
          const delta = (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 10 : 1) / fps;
          st.setT(st.t + delta);
          break;
        }
        case "Escape":
          setExportOpen(false);
          setSettingsOpen(false);
          setShortcutsOpen(false);
          st.setPickingFocus(false);
          break;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [toast]);

  if (!project) {
    return (
      <div className="editor-loading">
        <BrandMark size={42} />
        <span>正在打开工程…</span>
      </div>
    );
  }

  const commitRename = () => {
    const n = draftName.trim();
    setRenaming(false);
    if (n && n !== project.name) {
      useEditor.getState().mutate((d) => {
        d.name = n.slice(0, 48);
      });
    }
  };

  const selectTab = (tab: LeftTab) => {
    const st = useEditor.getState();
    st.setLeftTab(tab);
    if (tab === "captions") st.setInspectorFocus("captions");
    else if (tab === "motion") st.setInspectorFocus("motion");
    else if (tab === "scenes" || tab === "media") st.setInspectorFocus("canvas");
  };

  return (
    <div className="editor">
      <header className="editor-top">
        <div className="et-left">
          <button type="button" className="icon-btn" onClick={goHome} title="返回创作台">
            <ArrowLeft size={17} />
          </button>
          <BrandMark size={22} />
          {renaming ? (
            <input
              ref={nameInputRef}
              className="et-name-input"
              value={draftName}
              maxLength={48}
              onChange={(e) => setDraftName(e.target.value)}
              onBlur={commitRename}
              onKeyDown={(e) => {
                if (e.key === "Enter") commitRename();
                if (e.key === "Escape") setRenaming(false);
              }}
            />
          ) : (
            <>
              <button
                type="button"
                className="et-name"
                onDoubleClick={() => {
                  setDraftName(project.name);
                  setRenaming(true);
                }}
                title="双击重命名工程"
              >
                <span>{project.name}</span>
              </button>
              <button
                type="button"
                className="et-name-pencil"
                aria-label="重命名工程"
                title="重命名工程"
                onClick={() => {
                  setDraftName(project.name);
                  setRenaming(true);
                }}
              >
                <Pencil size={12} />
              </button>
            </>
          )}
          <span className={`save-state ${saved ? "" : "is-saving"}`}>
            {saved ? (
              <>
                <Check size={12} /> 已保存
              </>
            ) : (
              "保存中…"
            )}
          </span>
          <span className="et-ratio mono">{ratioInfo(project.scene.ratio).id} · {project.asset.fps} fps</span>
        </div>

        <div className="et-right">
          <Popover
            width={252}
            trigger={(_open, toggle) => (
              <button type="button" className="btn btn-ghost btn-sm" onClick={toggle}>
                <Layers size={14} /> 场景预设 <ChevronDown size={13} />
              </button>
            )}
          >
            {(close) => (
              <div className="preset-menu">
                <div className="preset-menu-head">套用场景预设</div>
                {allPresets().map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    className="preset-menu-item"
                    onClick={() => {
                      useEditor.getState().mutate((d) => {
                        d.scene = { ...p.scene };
                      });
                      toast(`已套用「${p.name}」`, "ok");
                      close();
                    }}
                  >
                    <span
                      className="preset-menu-dot"
                      style={{ background: `linear-gradient(${p.scene.bgAngle}deg, ${p.scene.bgFrom}, ${p.scene.bgTo})` }}
                    />
                    <span className="preset-menu-name">{p.name}</span>
                    <span className="preset-menu-meta mono">{p.scene.ratio}</span>
                  </button>
                ))}
                <button
                  type="button"
                  className="preset-menu-foot"
                  onClick={() => {
                    selectTab("scenes");
                    close();
                  }}
                >
                  保存当前外观为预设…
                </button>
              </div>
            )}
          </Popover>
          <button type="button" className="icon-btn" onClick={() => setShortcutsOpen(true)} title="快捷键（Ctrl + /）">
            <Keyboard size={16} />
          </button>
          <button type="button" className="icon-btn" onClick={() => setSettingsOpen(true)} title="设置">
            <Settings2 size={16} />
          </button>
          <button type="button" className="btn btn-primary btn-export" onClick={() => setExportOpen(true)}>
            <Download size={15} /> 导出 <kbd className="kbd kbd-on-accent">Ctrl E</kbd>
          </button>
        </div>
      </header>

      <div className="editor-body">
        <nav className="rail">
          {RAIL.map((r) => (
            <button
              key={r.tab}
              type="button"
              className={`rail-item ${leftTab === r.tab ? "is-active" : ""}`}
              onClick={() => selectTab(r.tab)}
            >
              <span className="rail-icon">{r.icon}</span>
              <span>{r.label}</span>
            </button>
          ))}
          <div className="rail-foot">
            <span className="rail-star">
              <Sparkles size={12} />
            </span>
            <span className="rail-ver mono">{APP_VERSION}</span>
          </div>
        </nav>

        <LeftPanel />

        <main className="editor-center">
          <Monitor />
          <Timeline />
        </main>

        <Inspector />
      </div>

      <ExportDialog open={exportOpen} onClose={() => setExportOpen(false)} />
      <SettingsDialog open={settingsOpen} onClose={() => setSettingsOpen(false)} />
      <ShortcutsDialog open={shortcutsOpen} onClose={() => setShortcutsOpen(false)} />
    </div>
  );
}