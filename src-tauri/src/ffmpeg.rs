use crate::model::FfmpegStatus;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Manager};

/// 在 Windows 上启动子进程时不弹出黑色控制台窗口。
pub fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn find_ffmpeg(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(p) = std::env::var("STARVEIL_FFMPEG") {
        let pb = PathBuf::from(&p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    if let Ok(dir) = app.path().resource_dir() {
        for cand in [
            dir.join("ffmpeg.exe"),
            dir.join("resources").join("ffmpeg.exe"),
            dir.join("resources").join("resources").join("ffmpeg.exe"),
        ] {
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for cand in [dir.join("ffmpeg.exe"), dir.join("resources").join("ffmpeg.exe")] {
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    // PATH 中查找
    if let Ok(path) = std::env::var("PATH") {
        for p in std::env::split_paths(&path) {
            let cand = p.join("ffmpeg.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn ffmpeg_or_err(app: &AppHandle) -> Result<PathBuf, String> {
    find_ffmpeg(app).ok_or_else(|| {
        "没有找到 FFmpeg。请将 ffmpeg.exe 放到安装目录的 resources 文件夹，或设置环境变量 STARVEIL_FFMPEG。".to_string()
    })
}

pub fn ffmpeg_status(app: &AppHandle) -> FfmpegStatus {
    match find_ffmpeg(app) {
        None => FfmpegStatus { ok: false, path: String::new(), version: "未找到 FFmpeg".into() },
        Some(path) => {
            let out = command(&path).arg("-version").output();
            match out {
                Ok(o) => {
                    let text = String::from_utf8_lossy(&o.stdout);
                    let first = text.lines().next().unwrap_or("").trim().to_string();
                    FfmpegStatus { ok: true, path: path.to_string_lossy().to_string(), version: first }
                }
                Err(e) => FfmpegStatus {
                    ok: false,
                    path: path.to_string_lossy().to_string(),
                    version: format!("无法运行: {e}"),
                },
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct VideoMeta {
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    pub fps: f64,
    pub has_audio: bool,
}

fn parse_hms(s: &str) -> Option<f64> {
    let mut parts = s.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let sec: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// 通过 `ffmpeg -i` 的 stderr 元数据解析视频信息，避免额外依赖 ffprobe。
pub fn probe_video(ffmpeg: &Path, path: &Path) -> Result<VideoMeta, String> {
    let out = command(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(path)
        .output()
        .map_err(|e| format!("无法运行 FFmpeg: {e}"))?;
    let text = String::from_utf8_lossy(&out.stderr);
    let mut meta = VideoMeta { fps: 30.0, ..Default::default() };
    for line in text.lines() {
        let l = line.trim();
        if let Some(idx) = l.find("Duration:") {
            let rest = &l[idx + 9..];
            if let Some(tok) = rest.split(',').next() {
                if let Some(d) = parse_hms(tok.trim()) {
                    meta.duration = d;
                }
            }
        }
        if l.contains("Video:") && meta.width == 0 {
            // 分辨率
            let tokens: Vec<&str> = l.split(|c: char| c == ',' || c == ' ').collect();
            for tok in &tokens {
                if let Some((w, h)) = tok.split_once('x') {
                    if let (Ok(wi), Ok(hi)) = (w.parse::<u32>(), h.parse::<u32>()) {
                        if wi >= 16 && hi >= 16 && wi < 20000 && hi < 20000 {
                            meta.width = wi;
                            meta.height = hi;
                            break;
                        }
                    }
                }
            }
            if let Some(fps_pos) = l.find(" fps") {
                let before = &l[..fps_pos];
                let num: String = before
                    .chars()
                    .rev()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                if let Ok(v) = num.parse::<f64>() {
                    if v > 1.0 && v < 241.0 {
                        meta.fps = v;
                    }
                }
            }
        }
        if l.contains("Audio:") {
            meta.has_audio = true;
        }
    }
    if meta.width == 0 || meta.height == 0 {
        return Err("无法识别视频信息，请确认文件是可读取的视频。".into());
    }
    if meta.duration <= 0.0 {
        return Err("视频时长无效。".into());
    }
    Ok(meta)
}