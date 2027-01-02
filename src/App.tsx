import { useEffect } from "react";
import { useApp } from "./store/app";
import { TitleBar } from "./components/TitleBar";
import { HomeView } from "./components/HomeView";
import { RecordView } from "./components/RecordView";
import { EditorView } from "./components/EditorView";
import { Toasts } from "./components/Toasts";
import { UpdateDialog } from "./components/UpdateDialog";
import { AnnouncementDialog } from "./components/AnnouncementDialog";
import { useUpdate } from "./store/update";
import { syncAutostartPreference } from "./lib/autostart";

export default function App() {
  const screen = useApp((s) => s.screen);
  const announcementOpen = useApp((s) => s.announcementOpen);
  const closeAnnouncement = useApp((s) => s.closeAnnouncement);

  useEffect(() => {
    void useApp.getState().init();
    useUpdate.getState().init();
    void syncAutostartPreference().catch((err) => {
      useApp.getState().toast(`同步开机自启动设置失败：${String(err)}`, "warn");
    });
  }, []);

  return (
    <div className="app">
      <TitleBar />
      <div className="app-body">
        {screen === "home" && <HomeView />}
        {screen === "record" && <RecordView />}
        {screen === "editor" && <EditorView />}
      </div>
      <UpdateDialog />
      <AnnouncementDialog open={announcementOpen} onClose={closeAnnouncement} />
      <Toasts />
    </div>
  );
}