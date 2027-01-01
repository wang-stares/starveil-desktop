//! 原生客户端本地设置（保存在数据目录 settings.json）。

use crate::paths::AppPaths;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_true() -> bool { true }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    /// 开机自启动，默认开启。
    pub autostart: bool,
    /// 默认导出设置（与旧版导出弹窗一致）。
    pub export_codec: String,
    pub export_height: u32,
    pub export_fps: u32,
    pub export_quality: u32,
    /// 默认录制设置。
    pub record_fps: u32,
    pub record_crf: u32,
    pub record_mic: bool,
    pub record_system_audio: bool,
    pub record_clicks: bool,
    /// 录制开始后收起主窗口，只保留悬浮岛。
    pub record_hide_window: bool,
    /// 悬浮岛位置：top-left / top-center / top-right / left-center（兼容旧 bottom-center）。
    pub island_position: String,
    /// 启动时自动检查更新。
    pub auto_check: bool,
    /// 发现新版本后自动后台下载。
    pub auto_download: bool,
    /// 关闭主窗口时留在托盘继续运行。
    pub close_to_tray: bool,
    /// 已经展示过更新公告的版本，用于升级后只弹一次公告。
    pub last_seen_version: String,
    /// 最近一次打开过的工程。
    pub last_project: String,
    /// 时间线在片段上显示原声音频波形。
    pub timeline_waveform: bool,
    /// 时间线拖动时自动吸附到播放头与相邻边界。
    pub timeline_snap: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            autostart: true,
            export_codec: "h264".into(),
            export_height: 1080,
            export_fps: 60,
            export_quality: 18,
            record_fps: 30,
            record_crf: 18,
            record_mic: true,
            record_system_audio: true,
            record_clicks: true,
            record_hide_window: true,
            island_position: "top-center".into(),
            auto_check: true,
            auto_download: true,
            close_to_tray: true,
            last_seen_version: String::new(),
            last_project: String::new(),
            timeline_waveform: true,
            timeline_snap: true,
        }
    }
}

impl AppSettings {
    fn file(paths: &AppPaths) -> PathBuf {
        paths.data_dir.join("settings.json")
    }

    pub fn load(paths: &AppPaths) -> Self {
        let mut s = std::fs::read_to_string(Self::file(paths))
            .ok()
            .and_then(|t| serde_json::from_str::<AppSettings>(&t).ok())
            .unwrap_or_default();
        s.export_height = match s.export_height {
            720 | 1080 | 1440 | 2160 => s.export_height,
            _ => 1080,
        };
        s.export_codec = if s.export_codec == "hevc" { "hevc".into() } else { "h264".into() };
        s.export_quality = match s.export_quality { 14 | 18 | 22 | 26 => s.export_quality, _ => 18 };
        s.export_fps = s.export_fps.clamp(15, 240);
        s.record_fps = s.record_fps.clamp(15, 240);
        s.record_crf = s.record_crf.clamp(10, 32);
        if !matches!(s.island_position.as_str(), "top-left" | "left-center" | "top-center" | "top-right" | "bottom-center") {
            s.island_position = "top-center".into();
        }
        s
    }

    pub fn save(&self, paths: &AppPaths) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::file(paths), text);
        }
    }
}
