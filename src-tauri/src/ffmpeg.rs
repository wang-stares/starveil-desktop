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
    /// 视频编码名（h264 / hevc / vp9 / av1 …），来自 ffmpeg -i 输出。
    pub video_codec: String,
    /// 音频编码名（aac / mp3 / opus …），无音轨时为空。
    pub audio_codec: String,
    /// 视频像素格式（yuv420p / yuv420p10le …）。
    pub pixel_format: String,
}

/// WebView2 预览兼容方案：原文件可直接播放 / 重新封装 / 需要转码。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewPlan {
    Playable,
    Remux,
    Transcode,
}

fn line_codec_after(line: &str, marker: &str) -> String {
    let Some(idx) = line.find(marker) else { return String::new() };
    let rest = line[idx + marker.len()..].trim_start();
    rest.split(|c: char| c.is_whitespace() || c == '(' || c == ',')
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase()
}

fn line_pixel_format(line: &str) -> String {
    let Some(idx) = line.find("Video:") else { return String::new() };
    let rest = &line[idx..];
    for tok in rest.split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == ',') {
        let t = tok.trim().to_lowercase();
        if t.starts_with("yuv") || t.starts_with("nv") || t.starts_with("p0") || t.starts_with("p1") || t.starts_with("p2") || t.starts_with("gbr") || t.starts_with("rgb") || t.starts_with("bgr") || t == "gray" {
            return t;
        }
    }
    String::new()
}

/// 判断一个视频文件能不能交给 WebView2 的 <video> 顺畅解码和拖动。
/// 只信任 MP4/M4V 容器里的 H.264 8-bit 4:2:0 视频 + AAC/MP3 音频（或无声）。
pub fn preview_plan(ext: &str, meta: &VideoMeta) -> PreviewPlan {
    let ext = ext.trim_start_matches('.').to_lowercase();
    let video_ok = meta.video_codec == "h264";
    let pixel_ok = matches!(meta.pixel_format.as_str(), "yuv420p" | "yuvj420p");
    let audio_ok = !meta.has_audio || matches!(meta.audio_codec.as_str(), "aac" | "mp3");
    if !video_ok || !pixel_ok {
        return PreviewPlan::Transcode;
    }
    if matches!(ext.as_str(), "mp4" | "m4v") && audio_ok {
        return PreviewPlan::Playable;
    }
    if matches!(ext.as_str(), "mp4" | "m4v" | "mov") && audio_ok {
        return PreviewPlan::Remux;
    }
    PreviewPlan::Transcode
}

fn parse_hms(s: &str) -> Option<f64> {
    let mut parts = s.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let sec: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

fn parse_fps_token(tok: &str) -> Option<f64> {
    let v = if let Some((a, b)) = tok.split_once('/') {
        let a: f64 = a.trim().parse().ok()?;
        let b: f64 = b.trim().parse().ok()?;
        if b <= 0.0 {
            return None;
        }
        a / b
    } else {
        tok.trim().parse::<f64>().ok()?
    };
    if v > 1.0 && v < 241.0 {
        Some(v)
    } else {
        None
    }
}

/// 解析 `ffmpeg -i` 的 stderr 元数据（单独拆出来便于单元测试）。
fn parse_probe_text(text: &str) -> Result<VideoMeta, String> {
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
            meta.video_codec = line_codec_after(l, "Video:");
            meta.pixel_format = line_pixel_format(l);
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
            // 帧率：支持 "30 fps"、"29.97 fps"、以及 "30000/1001 fps" 这种分数写法
            if let Some(fps_pos) = l.find(" fps") {
                let before = &l[..fps_pos];
                if let Some(tok) = before.split_whitespace().last() {
                    if let Some(v) = parse_fps_token(tok) {
                        meta.fps = v;
                    }
                }
            }
        }
        if l.contains("Audio:") {
            meta.has_audio = true;
            if meta.audio_codec.is_empty() {
                meta.audio_codec = line_codec_after(l, "Audio:");
            }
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

/// 解析 `ffmpeg -i` 输出中的时长（音频文件没有视频流时使用）。
pub fn parse_duration_text(text: &str) -> Option<f64> {
    for line in text.lines() {
        let l = line.trim();
        if let Some(idx) = l.find("Duration:") {
            let rest = &l[idx + 9..];
            if let Some(tok) = rest.split(',').next() {
                if let Some(d) = parse_hms(tok.trim()) {
                    if d > 0.0 {
                        return Some(d);
                    }
                }
            }
        }
    }
    None
}

/// 读取音频文件时长（秒）；用于本地音乐扫描入库。
pub fn probe_audio_duration(ffmpeg: &Path, path: &Path) -> Result<f64, String> {
    let out = command(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(path)
        .output()
        .map_err(|e| format!("无法运行 FFmpeg: {e}"))?;
    let text = String::from_utf8_lossy(&out.stderr);
    parse_duration_text(&text).ok_or_else(|| "无法识别该音频文件的时长".to_string())
}

/// 通过 `ffmpeg -i` 的 stderr 元数据解析视频信息，避免额外依赖 ffprobe。
pub fn probe_video(ffmpeg: &Path, path: &Path) -> Result<VideoMeta, String> {
    let out = command(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(path)
        .output()
        .map_err(|e| format!("无法运行 FFmpeg: {e}"))?;
    let text = String::from_utf8_lossy(&out.stderr);
    parse_probe_text(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'demo.mp4':\n  Duration: 00:00:12.34, start: 0.000000, bitrate: 5321 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1920x1080 [SAR 1:1 DAR 16:9], 30 fps, 30 tbr, 15360 tbn (default)\n  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 192 kb/s (default)";

    #[test]
    fn parses_codec_and_pixel_format() {
        let m = parse_probe_text(SAMPLE).unwrap();
        assert_eq!(m.video_codec, "h264");
        assert_eq!(m.pixel_format, "yuv420p");
        assert_eq!(m.audio_codec, "aac");
        assert_eq!(preview_plan("mp4", &m), PreviewPlan::Playable);
        assert_eq!(preview_plan("mov", &m), PreviewPlan::Remux);
        assert_eq!(preview_plan("mkv", &m), PreviewPlan::Transcode);
    }

    #[test]
    fn hevc_or_10bit_needs_transcode() {
        let hevc = SAMPLE.replace("Video: h264 (High)", "Video: hevc (Main)");
        let m = parse_probe_text(&hevc).unwrap();
        assert_eq!(m.video_codec, "hevc");
        assert_eq!(preview_plan("mp4", &m), PreviewPlan::Transcode);

        let ten_bit = SAMPLE.replace("yuv420p(tv, bt709", "yuv420p10le(tv, bt709");
        let m2 = parse_probe_text(&ten_bit).unwrap();
        assert_eq!(m2.pixel_format, "yuv420p10le");
        assert_eq!(preview_plan("mp4", &m2), PreviewPlan::Transcode);

        let silent = SAMPLE.replace("\n  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 192 kb/s (default)", "");
        let m3 = parse_probe_text(&silent).unwrap();
        assert!(!m3.has_audio);
        assert_eq!(preview_plan("mp4", &m3), PreviewPlan::Playable);
    }

    #[test]
    fn parses_regular_probe_output() {
        let m = parse_probe_text(SAMPLE).unwrap();
        assert_eq!(m.width, 1920);
        assert_eq!(m.height, 1080);
        assert!((m.duration - 12.34).abs() < 1e-6);
        assert!((m.fps - 30.0).abs() < 1e-6);
        assert!(m.has_audio);
    }

    #[test]
    fn parses_fractional_ntsc_frame_rate() {
        let text = SAMPLE.replace("30 fps, 30 tbr", "30000/1001 fps, 29.97 tbr");
        let m = parse_probe_text(&text).unwrap();
        assert!((m.fps - 29.97002997).abs() < 1e-4, "fps = {}", m.fps);
    }

    #[test]
    fn video_without_audio_is_detected() {
        let text = SAMPLE.replace("Audio: aac", "Subtitle: foo");
        let m = parse_probe_text(&text).unwrap();
        assert!(!m.has_audio);
    }

    #[test]
    fn rejects_unreadable_input_and_bad_duration() {
        assert!(parse_probe_text("Invalid data found when processing input").is_err());
        let no_dur = SAMPLE.replace("Duration: 00:00:12.34", "Duration: N/A");
        assert!(parse_probe_text(&no_dur).is_err());
    }

    #[test]
    fn parses_duration_from_audio_only_probe() {
        let text = "Input #0, mp3, from 'song.mp3':\n  Duration: 00:03:20.50, start: 0.000000, bitrate: 192 kb/s\n  Stream #0:0: Audio: mp3, 44100 Hz, stereo";
        assert!((parse_duration_text(text).unwrap() - 200.5).abs() < 1e-6);
        assert!(parse_duration_text("no duration here").is_none());
    }

    #[test]
    fn fps_token_guards_range() {
        assert_eq!(parse_fps_token("30"), Some(30.0));
        assert_eq!(parse_fps_token("29.97"), Some(29.97));
        assert_eq!(parse_fps_token("0/0"), None);
        assert_eq!(parse_fps_token("999"), None);
        assert_eq!(parse_fps_token("abc"), None);
    }
}
