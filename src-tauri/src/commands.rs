use crate::exporter;
use crate::ffmpeg::{command, ffmpeg_or_err, ffmpeg_status, preview_plan, probe_video, PreviewPlan, VideoMeta};
use crate::model::*;
use crate::presenter;
use crate::recorder::{self, RecordingSession};
use crate::sources;
use parking_lot::Mutex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub cancel_export: Arc<AtomicBool>,
    pub recording: Mutex<Option<RecordingSession>>,
    pub exporting: AtomicBool,
    /// 时间线胶片条抽帧的取消代次；播放开始时自增，让正在后台抽帧的 worker 尽快收手。
    pub thumbs_epoch: Arc<AtomicU64>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            cancel_export: Arc::new(AtomicBool::new(false)),
            recording: Mutex::new(None),
            exporting: AtomicBool::new(false),
            thumbs_epoch: Arc::new(AtomicU64::new(1)),
        }
    }
}

fn projects_root(app: &AppHandle) -> Result<PathBuf, String> {
    let base = app.path().app_data_dir().map_err(|e| format!("无法定位数据目录: {e}"))?;
    let dir = base.join("projects");
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建工程目录: {e}"))?;
    Ok(dir)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn new_id(prefix: &str) -> String {
    format!("{}_{}", prefix, &uuid::Uuid::new_v4().simple().to_string()[..10])
}

/* ============================ 基础信息 ============================ */

#[tauri::command]
pub fn list_sources() -> SourceList {
    sources::list_sources()
}

#[tauri::command]
pub fn get_ffmpeg(app: AppHandle) -> FfmpegStatus {
    ffmpeg_status(&app)
}

/* ============================ 工程管理 ============================ */

#[tauri::command]
pub async fn list_projects(app: AppHandle) -> Result<Vec<Project>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = projects_root(&app)?;
        let mut out: Vec<Project> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&root) {
            for ent in entries.flatten() {
                let p = ent.path().join("project.json");
                if let Ok(text) = std::fs::read_to_string(&p) {
                    if let Ok(mut proj) = serde_json::from_str::<Project>(&text) {
                        proj.normalize_assets();
                        out.push(proj);
                    }
                }
            }
        }
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    })
    .await
    .map_err(|e| format!("读取工程失败: {e}"))?
}

#[tauri::command]
pub async fn save_project(app: AppHandle, mut project: Project) -> Result<(), String> {
    if !valid_id(&project.id) {
        return Err("工程 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        project.normalize_assets();
        project.updated_at = now_iso();
        let dir = projects_root(&app)?.join(&project.id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("无法保存工程: {e}"))?;
        let json = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
        // 先写临时文件再改名，避免保存过程中断电 / 崩溃把工程写坏
        let target = dir.join("project.json");
        let tmp = dir.join("project.json.tmp");
        std::fs::write(&tmp, json).map_err(|e| format!("无法写入工程: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("无法写入工程: {e}"));
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("保存工程失败: {e}"))?
}

#[tauri::command]
pub async fn delete_project(app: AppHandle, id: String) -> Result<(), String> {
    if !valid_id(&id) {
        return Err("工程 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dir = projects_root(&app)?.join(&id);
        if dir.is_dir() {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("无法删除工程: {e}"))?;
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("删除工程失败: {e}"))?
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn write_project_file(dir: &Path, project: &Project) -> Result<(), String> {
    let json = serde_json::to_string_pretty(project).map_err(|e| e.to_string())?;
    let target = dir.join("project.json");
    let tmp = dir.join("project.json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("无法写入工程: {e}"))?;
    if let Err(e) = std::fs::rename(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("无法写入工程: {e}"));
    }
    Ok(())
}

/// 复制工程：连同素材、代理、配乐、背景与全部剪辑数据生成名称带「副本」的新工程。
#[tauri::command]
pub async fn duplicate_project(app: AppHandle, id: String) -> Result<Project, String> {
    if !valid_id(&id) {
        return Err("工程 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let root = projects_root(&app)?;
        let src_dir = root.join(&id);
        if !src_dir.is_dir() {
            return Err("工程不存在".into());
        }
        let mut project = read_project(&src_dir)?;
        let new_id = new_id("proj");
        let dst_dir = root.join(&new_id);
        if let Err(e) = copy_dir_recursive(&src_dir, &dst_dir) {
            let _ = std::fs::remove_dir_all(&dst_dir);
            return Err(format!("复制工程文件失败: {e}"));
        }
        let base: String = project.name.trim().chars().take(28).collect();
        project.id = new_id;
        project.name = if base.is_empty() { "未命名工程 副本".into() } else { format!("{base} 副本") };
        let now = now_iso();
        project.created_at = now.clone();
        project.updated_at = now;
        project.normalize_assets();
        if let Err(e) = write_project_file(&dst_dir, &project) {
            let _ = std::fs::remove_dir_all(&dst_dir);
            return Err(e);
        }
        Ok(project)
    })
    .await
    .map_err(|e| format!("复制工程失败: {e}"))?
}

/// 把 8k 单声道 s16le PCM 按时间均匀压成 120–2400 个 0–1 波形峰值（按最大值归一后开平方）。
fn waveform_peaks_from_raw(raw: &[u8], duration: f64) -> Vec<f32> {
    let samples: Vec<i16> = raw.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    let dur = if duration.is_finite() && duration > 0.05 {
        duration
    } else {
        samples.len() as f64 / 8000.0
    };
    let buckets = ((dur * 22.0).round() as usize).clamp(120, 2400);
    let mut peaks: Vec<f32> = vec![0.0; buckets];
    if !samples.is_empty() {
        for (i, v) in samples.iter().enumerate() {
            let b = (i * buckets / samples.len()).min(buckets - 1);
            let a = (*v as f32 / 32768.0).abs();
            if a > peaks[b] {
                peaks[b] = a;
            }
        }
    }
    let maxp = peaks.iter().cloned().fold(0.0_f32, f32::max);
    if maxp > 0.0005 {
        for p in peaks.iter_mut() {
            *p = (*p / maxp).min(1.0).sqrt();
        }
    } else {
        for p in peaks.iter_mut() {
            *p = 0.0;
        }
    }
    peaks
}

/// 提取素材原声波形峰值（0–1），缓存到工程目录 waveforms/ 下。
#[tauri::command]
pub async fn asset_waveform(app: AppHandle, project_id: String, asset_index: usize) -> Result<Vec<f32>, String> {
    if !valid_id(&project_id) {
        return Err("工程 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dir = projects_root(&app)?.join(&project_id);
        if !dir.is_dir() {
            return Err("工程不存在".into());
        }
        let project = read_project(&dir)?;
        let asset = project.asset_at(asset_index);
        if !asset.has_audio {
            return Ok(Vec::new());
        }
        let cache_dir = dir.join("waveforms");
        let cache_file = cache_dir.join(format!("asset-{asset_index}.json"));
        if let Ok(text) = std::fs::read_to_string(&cache_file) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(arr) = v.get("peaks").and_then(|p| p.as_array()) {
                    return Ok(arr.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect());
                }
            }
        }
        let src = dir.join(&asset.file);
        if !src.is_file() {
            return Err("素材文件不存在".into());
        }
        let ffmpeg = ffmpeg_or_err(&app)?;
        let output = command(&ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(&src)
            .args(["-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "pipe:1"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("无法提取音频波形: {e}"))?;
        if !output.status.success() && output.stdout.is_empty() {
            return Err("素材没有可读取的音轨".into());
        }
        let peaks = waveform_peaks_from_raw(&output.stdout, asset.duration);
        let _ = std::fs::create_dir_all(&cache_dir);
        let payload = serde_json::json!({ "version": 1, "peaks": peaks });
        let _ = std::fs::write(&cache_file, payload.to_string());
        Ok(peaks)
    })
    .await
    .map_err(|e| format!("提取音频波形失败: {e}"))?
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewPrep {
    pub file: String,
    pub transcoded: bool,
}

fn read_project(dir: &std::path::Path) -> Result<Project, String> {
    let text = std::fs::read_to_string(dir.join("project.json")).map_err(|e| format!("无法读取工程文件: {e}"))?;
    let mut project = serde_json::from_str::<Project>(&text).map_err(|e| format!("工程文件格式有误: {e}"))?;
    project.normalize_assets();
    Ok(project)
}

fn has_compat_preview(dir: &std::path::Path) -> bool {
    let p = dir.join("preview.mp4");
    std::fs::metadata(&p).map(|m| m.is_file() && m.len() > 1024).unwrap_or(false)
}

/// 兼容预览缓存版本。旧版本生成的高分辨率 / 高帧率预览没有缓存标记，
/// 首次打开时会按新参数重新生成更轻的流媒体代理，避免一直复用又大又卡的旧文件。
const PREVIEW_CACHE_VERSION: u64 = 3;

/// 预览代理的上限：长边 1280、帧率 31、平均码率 10Mbps。
/// 1080p 原片在 WebView2 里逐帧上传给 WebGL 合成时仍然偏重，编辑器预览统一用更轻的代理保证流畅；
/// 导出仍使用原素材，不受影响。
const PREVIEW_MAX_LONG: u32 = 1280;
const PREVIEW_MAX_FPS: f64 = 31.0;
const PREVIEW_MAX_MBPS: f64 = 10.0;

fn file_signature(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    Some((meta.len(), mtime))
}

fn preview_marker_path(dir: &Path, preview_name: &str) -> PathBuf {
    dir.join(format!("{preview_name}.v{PREVIEW_CACHE_VERSION}.json"))
}

fn preview_cache_valid(dir: &Path, src: &Path, preview_name: &str) -> bool {
    let out = dir.join(preview_name);
    if !std::fs::metadata(&out).map(|m| m.is_file() && m.len() > 1024).unwrap_or(false) {
        return false;
    }
    let Some((size, mtime)) = file_signature(src) else { return false };
    let Some(file_name) = src.file_name().and_then(|s| s.to_str()) else { return false };
    let Ok(text) = std::fs::read_to_string(preview_marker_path(dir, preview_name)) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return false };
    v.get("version").and_then(|x| x.as_u64()) == Some(PREVIEW_CACHE_VERSION)
        && v.get("source").and_then(|x| x.as_str()) == Some(file_name)
        && v.get("size").and_then(|x| x.as_u64()) == Some(size)
        && v.get("mtimeMs").and_then(|x| x.as_u64()) == Some(mtime)
}

fn write_preview_marker(dir: &Path, src: &Path, preview_name: &str) {
    let Some((size, mtime)) = file_signature(src) else { return };
    let Some(file_name) = src.file_name().and_then(|s| s.to_str()) else { return };
    let marker = serde_json::json!({
        "version": PREVIEW_CACHE_VERSION,
        "source": file_name,
        "size": size,
        "mtimeMs": mtime,
    });
    let _ = std::fs::write(preview_marker_path(dir, preview_name), marker.to_string());
}

/// 预览代理的缩放滤镜：长边限制在 1280 内，宽高都取偶数，避免 yuv420p 编码失败。
fn preview_scale_filter(width: u32, height: u32, fps: f64) -> String {
    let scale = if width > 0 && height > 0 {
        let long = width.max(height) as f64;
        let k = (1280.0 / long).min(1.0);
        let tw = (((width as f64 * k).round() as u32).max(2)) & !1;
        let th = (((height as f64 * k).round() as u32).max(2)) & !1;
        format!("scale={tw}:{th}:flags=fast_bilinear")
    } else {
        "scale='min(1280,iw)':-2:flags=fast_bilinear".to_string()
    };
    if fps > PREVIEW_MAX_FPS {
        format!("fps=30,{scale}")
    } else {
        scale
    }
}

/// 粗略扫描 MP4 顶层 box：moov 在 mdat 之前就说明可以直接边下边播 / 快速起播。
/// 返回 None 表示文件结构无法识别（按正常兼容文件处理）。
fn mp4_is_faststart(path: &Path) -> Option<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut pos = 0u64;
    for _ in 0..128 {
        if pos + 8 > len {
            break;
        }
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut head = [0u8; 8];
        f.read_exact(&mut head).ok()?;
        let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let typ = [head[4], head[5], head[6], head[7]];
        let mut size = size32 as u64;
        if size == 1 {
            let mut ext = [0u8; 8];
            f.read_exact(&mut ext).ok()?;
            size = u64::from_be_bytes(ext);
        } else if size == 0 {
            size = len.saturating_sub(pos);
        }
        if size < 8 {
            return Some(true);
        }
        if &typ == b"moov" {
            return Some(true);
        }
        if &typ == b"mdat" {
            return Some(false);
        }
        pos = pos.checked_add(size)?;
    }
    Some(true)
}

/// 读取工程当前应该用于预览的文件名：存在兼容预览文件就用它，否则返回原始素材。
/// 只做文件系统检查，不启动 FFmpeg；首页封面、缩略图等热路径都用它。
#[tauri::command]
pub async fn preview_file(app: AppHandle, project_id: String) -> Result<String, String> {
    if !valid_id(&project_id) {
        return Err("工程 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dir = projects_root(&app)?.join(&project_id);
        if has_compat_preview(&dir) {
            return Ok("preview.mp4".to_string());
        }
        let project = read_project(&dir)?;
        Ok(project.asset.file)
    })
    .await
    .map_err(|e| format!("读取预览文件失败: {e}"))?
}

/// 原始素材是否足够“轻”，可以直接交给 WebView2 预览：
/// 长边不超过 1280、帧率不超过 31fps、平均码率不超过 10Mbps；否则先生成 720p / 30 的代理。
fn preview_source_is_light(meta: &VideoMeta, file_bytes: u64) -> bool {
    if meta.width == 0 || meta.height == 0 {
        return false;
    }
    if meta.width.max(meta.height) > PREVIEW_MAX_LONG || meta.fps > PREVIEW_MAX_FPS {
        return false;
    }
    if meta.duration.is_finite() && meta.duration > 0.1 {
        let mbps = (file_bytes as f64 * 8.0) / meta.duration / 1_000_000.0;
        if mbps > PREVIEW_MAX_MBPS {
            return false;
        }
    }
    true
}

/// 为单个素材准备可直接交给 WebView 的预览文件：
/// 编码兼容且轻量的 MP4 直接播原文件；moov 在末尾的无损重封装；不兼容或过重的生成轻量代理。
/// 原素材保持不变，导出仍然使用原素材；preview_name 为每条素材各自的缓存文件。
fn ensure_preview_file(
    dir: &Path,
    src: &Path,
    preview_name: &str,
    raw_file_name: &str,
    ffmpeg: &Path,
) -> Result<PreviewPrep, String> {
    let out = dir.join(preview_name);
    if preview_cache_valid(dir, src, preview_name) {
            return Ok(PreviewPrep { file: preview_name.into(), transcoded: false });
        }
        let meta = probe_video(ffmpeg, src)?;
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let plan = preview_plan(&ext, &meta);
        let file_bytes = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
        let light = preview_source_is_light(&meta, file_bytes);
        // 可直接播放的轻量 MP4 如果 moov 在文件末尾，首次起播和拖动都要等文件读尾再回头；
        // 无损重封装一次到 faststart 的 preview.mp4（不重编码，很快），之后直接复用缓存。
        let fix_faststart = plan == PreviewPlan::Playable
            && light
            && matches!(ext.as_str(), "mp4" | "m4v")
            && mp4_is_faststart(src) == Some(false);
        if plan == PreviewPlan::Playable && light && !fix_faststart {
            // 原始素材本身兼容且轻量：不生成代理；清掉旧版本遗留的预览，避免继续读旧代理
            let _ = std::fs::remove_file(&out);
            let _ = std::fs::remove_file(preview_marker_path(dir, preview_name));
            return Ok(PreviewPrep { file: raw_file_name.to_string(), transcoded: false });
        }
        // 4K / 高帧率 / 超高码率的 MP4 即使编码兼容，WebView2 长时间预览也容易解码跟不上而卡住；
        // 这类“兼容但太重”的素材不直接播原文件，直接生成 720p / 30 的轻量代理。
        let mut effective_plan = if plan == PreviewPlan::Playable {
            if fix_faststart {
                PreviewPlan::Remux
            } else {
                PreviewPlan::Transcode
            }
        } else {
            plan
        };

        // 已有旧版本预览时：如果它已经是 1080p 以内、30fps 的 H.264，直接沿用并补缓存标记；
        // 否则优先拿旧预览当转码输入，避免重新解码原始高码率 / 特殊编码素材。
        let mut input = src.to_path_buf();
        if std::fs::metadata(&out).map(|m| m.is_file() && m.len() > 1024).unwrap_or(false) {
            if let Ok(pm) = probe_video(ffmpeg, &out) {
                let covers = pm.duration <= 0.0 || pm.duration >= meta.duration * 0.92;
                if pm.video_codec == "h264"
                    && matches!(pm.pixel_format.as_str(), "yuv420p" | "yuvj420p")
                    && pm.width.max(pm.height) <= PREVIEW_MAX_LONG
                    && pm.fps <= PREVIEW_MAX_FPS
                    && covers
                {
                    write_preview_marker(dir, src, preview_name);
                    return Ok(PreviewPrep { file: preview_name.into(), transcoded: false });
                }
                if covers && pm.width > 0 && pm.height > 0 {
                    // 旧预览不够轻但够完整：拿它当转码输入，再压成轻量代理（不能直接重封装旧代理）
                    input = out.clone();
                    effective_plan = PreviewPlan::Transcode;
                }
            }
        }

        let tmp = dir.join(format!("{preview_name}.tmp.mp4"));
        let _ = std::fs::remove_file(&tmp);
        let mut cmd = command(ffmpeg);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-i"]).arg(&input);
        match effective_plan {
            PreviewPlan::Remux => {
                cmd.args(["-map", "0:v:0", "-map", "0:a:0?", "-c", "copy", "-movflags", "+faststart"]);
            }
            PreviewPlan::Transcode | PreviewPlan::Playable => {
                // 预览代理只用于画面预览：长边限制在 1280 内、高帧率压到 30fps，双线性快速缩放 + ultrafast；
                // 导出仍使用原素材，画质不受影响。
                let vf = preview_scale_filter(meta.width, meta.height, meta.fps);
                cmd.args([
                    "-map", "0:v:0", "-map", "0:a:0?",
                    "-vf", &vf,
                    "-c:v", "libx264", "-preset", "ultrafast", "-crf", "24", "-pix_fmt", "yuv420p",
                    // 关键帧密一点，WebView 拖动播放头时不用从很久以前的关键帧重新解码。
                    "-g", "30", "-keyint_min", "30",
                    "-c:a", "aac", "-b:a", "128k",
                    "-movflags", "+faststart",
                ]);
            }
        }
        cmd.arg(&tmp);
        let output = cmd.output().map_err(|e| format!("无法启动 FFmpeg 生成兼容预览: {e}"))?;
        let ok = output.status.success()
            && std::fs::metadata(&tmp).map(|m| m.is_file() && m.len() > 1024).unwrap_or(false);
        if !ok {
            let _ = std::fs::remove_file(&tmp);
            let err = String::from_utf8_lossy(&output.stderr);
            let tail: String = err.trim().lines().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ");
            return Err(if tail.is_empty() {
                "无法为这个视频生成兼容预览".into()
            } else {
                format!("无法为这个视频生成兼容预览：{tail}")
            });
        }
        if out.is_file() {
            let _ = std::fs::remove_file(&out);
        }
        std::fs::rename(&tmp, &out).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("保存兼容预览失败: {e}")
        })?;
        write_preview_marker(dir, src, preview_name);
        Ok(PreviewPrep { file: preview_name.into(), transcoded: true })
}



/// 确保工程主素材有一个 WebView 能顺畅解码、拖动时间线的预览文件。
#[tauri::command]
pub async fn ensure_project_preview(app: AppHandle, project_id: String) -> Result<PreviewPrep, String> {
    if !valid_id(&project_id) {
        return Err("工程 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dir = projects_root(&app)?.join(&project_id);
        if !dir.is_dir() {
            return Err("工程不存在".into());
        }
        let project = read_project(&dir)?;
        if project.asset.file == "preview.mp4" {
            return Ok(PreviewPrep { file: "preview.mp4".into(), transcoded: false });
        }
        let src = dir.join(&project.asset.file);
        if !src.is_file() {
            return Err("工程视频文件丢失，无法载入预览".into());
        }
        let ffmpeg = ffmpeg_or_err(&app)?;
        ensure_preview_file(&dir, &src, "preview.mp4", &project.asset.file, &ffmpeg)
    })
    .await
    .map_err(|e| format!("准备预览失败: {e}"))?
}

/// 主素材沿用 preview.mp4；追加素材按顺序用 preview_2.mp4、preview_3.mp4… 各自缓存。
fn asset_preview_name(asset_index: usize) -> String {
    if asset_index == 0 {
        "preview.mp4".to_string()
    } else {
        format!("preview_{}.mp4", asset_index + 1)
    }
}

/// 确保工程内指定素材（含后续追加的素材）有可直接预览的文件。
/// 主素材仍使用 preview.mp4；追加素材使用 preview_2.mp4、preview_3.mp4… 各自缓存。
#[tauri::command]
pub async fn ensure_asset_preview(
    app: AppHandle,
    project_id: String,
    asset_index: usize,
) -> Result<PreviewPrep, String> {
    if !valid_id(&project_id) {
        return Err("工程 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dir = projects_root(&app)?.join(&project_id);
        if !dir.is_dir() {
            return Err("工程不存在".into());
        }
        let project = read_project(&dir)?;
        let assets = project.asset_list();
        let Some(asset) = assets.get(asset_index).cloned() else {
            return Err("素材不存在".into());
        };
        let preview_name = asset_preview_name(asset_index);
        if asset.file == preview_name {
            return Ok(PreviewPrep { file: preview_name, transcoded: false });
        }
        let src = dir.join(&asset.file);
        if !src.is_file() {
            return Err(format!("第 {} 条素材文件丢失，无法载入预览", asset_index + 1));
        }
        let ffmpeg = ffmpeg_or_err(&app)?;
        ensure_preview_file(&dir, &src, &preview_name, &asset.file, &ffmpeg)
    })
    .await
    .map_err(|e| format!("准备素材预览失败: {e}"))?
}

/// 为工程目录内已经准备好的预览视频 / 配乐登记一个本机流媒体地址。
/// 视频走本地 HTTP Range 流，比 asset 协议整文件读入内存更适合大文件预读与拖动。
#[tauri::command]
pub async fn project_media_url(app: AppHandle, project_id: String, file: String) -> Result<String, String> {
    if !valid_id(&project_id) {
        return Err("工程 ID 不合法".into());
    }
    let name = file.trim();
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("媒体文件名不合法".into());
    }
    let dir = projects_root(&app)?.join(&project_id);
    let path = dir.join(name);
    if !path.is_file() {
        return Err("媒体文件不存在".into());
    }
    crate::media_server::url_for(&path)
}

/* ============================ 视频预览封面 ============================ */

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportVideoCandidate {
    pub path: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    pub fps: f64,
    pub has_audio: bool,
    pub thumb_path: Option<String>,
    pub error: Option<String>,
}

fn previews_root(app: &AppHandle) -> Result<PathBuf, String> {
    let base = app.path().app_data_dir().map_err(|e| format!("无法定位数据目录: {e}"))?;
    let dir = base.join("video-previews");
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建预览缓存目录: {e}"))?;
    Ok(dir)
}

/// 路径 + 文件大小 + 修改时间生成缓存键，文件更新后封面自动重取。
fn preview_key(src: &Path) -> String {
    let mut hasher = Sha256::new();
    hasher.update(src.to_string_lossy().as_bytes());
    if let Ok(meta) = std::fs::metadata(src) {
        hasher.update(meta.len().to_le_bytes());
        if let Ok(modified) = meta.modified() {
            if let Ok(d) = modified.duration_since(std::time::UNIX_EPOCH) {
                hasher.update(d.as_secs().to_le_bytes());
                hasher.update(d.subsec_nanos().to_le_bytes());
            }
        }
    }
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex[..20].to_string()
}

fn has_thumb(path: &Path) -> bool {
    std::fs::metadata(path).map(|m| m.is_file() && m.len() > 200).unwrap_or(false)
}

/// 用 FFmpeg 在指定时间点抽一帧生成 JPG；临时文件名每次唯一，再原子改名，避免并发读到半张图。
fn extract_video_frame(
    ffmpeg: &Path,
    src: &Path,
    out: &Path,
    offset: f64,
    max_side: u32,
    quality: u32,
) -> Result<(), String> {
    if has_thumb(out) {
        return Ok(());
    }
    let stamp = uuid::Uuid::new_v4().simple().to_string();
    let tmp = out.with_file_name(format!(
        ".{}.{}.tmp.jpg",
        out.file_name().and_then(|s| s.to_str()).unwrap_or("frame"),
        &stamp[..8]
    ));
    let _ = std::fs::remove_file(&tmp);
    let mut cmd = command(ffmpeg);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
    if offset.is_finite() && offset > 0.0 {
        cmd.arg("-ss").arg(format!("{offset:.3}"));
        // 预览图不需要帧级精准：落在最近的关键帧即可，长视频/高码率素材能省去大量回解帧时间
        cmd.arg("-noaccurate_seek");
    }
    cmd.arg("-i").arg(src);
    let side = max_side.max(64);
    let vf = format!("scale={side}:{side}:force_original_aspect_ratio=decrease");
    let q = quality.to_string();
    cmd.args(["-an", "-frames:v", "1", "-vf", &vf, "-q:v", &q]).arg(&tmp);
    let output = cmd.output().map_err(|e| format!("无法启动 FFmpeg 生成视频画面: {e}"))?;
    if !output.status.success() || !has_thumb(&tmp) {
        let _ = std::fs::remove_file(&tmp);
        let err = String::from_utf8_lossy(&output.stderr);
        let tail = err.trim().lines().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ");
        return Err(if tail.is_empty() { "无法生成视频画面".into() } else { format!("无法生成视频画面：{tail}") });
    }
    if out.is_file() {
        let _ = std::fs::remove_file(out);
    }
    match std::fs::rename(&tmp, out) {
        Ok(()) => Ok(()),
        // 并发请求可能刚好先一步写出了同一张图，此时直接复用即可
        Err(_) if has_thumb(out) => {
            let _ = std::fs::remove_file(&tmp);
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(format!("保存视频画面失败: {e}"))
        }
    }
}

/// 用 FFmpeg 抽一帧生成 JPG 封面。
fn extract_video_thumb(ffmpeg: &Path, src: &Path, out: &Path, duration: f64) -> Result<(), String> {
    let dur = if duration.is_finite() && duration > 0.0 { duration } else { 1.0 };
    let offset = (dur * 0.1).clamp(0.05, 1.2).min((dur - 0.05).max(0.0));
    extract_video_frame(ffmpeg, src, out, offset, 480, 3)
}

/// 时间线胶片条取样点：在素材时长内均匀取 count 个等宽区块的中点。
fn strip_offsets(duration: f64, count: usize) -> Vec<f64> {
    let n = count.clamp(2, 16);
    let dur = if duration.is_finite() && duration > 0.02 { duration } else { 1.0 };
    let last = (dur - 0.04).max(0.0);
    (0..n)
        .map(|i| (((i as f64 + 0.5) / n as f64) * dur).min(last).max(0.0))
        .collect()
}

/// 读取待导入视频的时长、分辨率与封面，供选择弹窗预览；同时临时放行这些文件的本地播放。
/// 多个文件并发探测与抽封面（最多 4 路），多选导入时预览弹窗更快出结果。
#[tauri::command]
pub async fn inspect_import_videos(app: AppHandle, paths: Vec<String>) -> Result<Vec<ImportVideoCandidate>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let ffmpeg = ffmpeg_or_err(&app)?;
        let cache = previews_root(&app)?;
        for raw in &paths {
            let src = PathBuf::from(raw);
            if src.is_file() {
                let _ = app.asset_protocol_scope().allow_file(&src);
            }
        }
        let slots: Vec<std::sync::Mutex<Option<ImportVideoCandidate>>> =
            (0..paths.len()).map(|_| std::sync::Mutex::new(None)).collect();
        let queue = std::sync::Mutex::new(paths.into_iter().enumerate().collect::<std::collections::VecDeque<_>>());
        let workers = 4usize.min(slots.len()).max(1);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let job = { queue.lock().ok().and_then(|mut q| q.pop_front()) };
                    let Some((idx, raw)) = job else { break };
                    let cand = inspect_one_import_video(&ffmpeg, &cache, &raw);
                    if let Ok(mut slot) = slots[idx].lock() {
                        *slot = Some(cand);
                    }
                });
            }
        });
        Ok(slots
            .into_iter()
            .enumerate()
            .map(|(i, slot)| {
                slot.into_inner().ok().flatten().unwrap_or_else(|| ImportVideoCandidate {
                    path: String::new(),
                    name: format!("视频 {}", i + 1),
                    width: 0,
                    height: 0,
                    duration: 0.0,
                    fps: 0.0,
                    has_audio: false,
                    thumb_path: None,
                    error: Some("读取视频预览失败".into()),
                })
            })
            .collect())
    })
    .await
    .map_err(|e| format!("读取导入视频预览失败: {e}"))?
}

fn inspect_one_import_video(ffmpeg: &Path, cache: &Path, raw: &str) -> ImportVideoCandidate {
    let src = PathBuf::from(raw);
    let name = src
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "未知视频".into());
    let fail = |message: String| ImportVideoCandidate {
        path: raw.to_string(),
        name: name.clone(),
        width: 0,
        height: 0,
        duration: 0.0,
        fps: 0.0,
        has_audio: false,
        thumb_path: None,
        error: Some(message),
    };
    if !src.is_file() {
        return fail("找不到这个视频文件".into());
    }
    let meta = match probe_video(ffmpeg, &src) {
        Ok(m) if m.width > 0 && m.height > 0 && m.duration > 0.01 => m,
        Ok(_) => return fail("无法识别该文件的视频画面".into()),
        Err(e) => return fail(format!("无法读取视频信息：{e}")),
    };
    let out_path = cache.join(format!("import-{}.jpg", preview_key(&src)));
    let thumb_path = match extract_video_thumb(ffmpeg, &src, &out_path, meta.duration) {
        Ok(()) => Some(out_path.to_string_lossy().to_string()),
        Err(_) => None,
    };
    ImportVideoCandidate {
        path: raw.to_string(),
        name,
        width: meta.width,
        height: meta.height,
        duration: (meta.duration * 1000.0).round() / 1000.0,
        fps: if meta.fps > 0.5 { (meta.fps * 100.0).round() / 100.0 } else { 30.0 },
        has_audio: meta.has_audio,
        thumb_path,
        error: None,
    }
}

/// 为工程内已有素材生成 / 读取 FFmpeg 封面，供素材列表在 WebView 无法解码该编码时兜底显示。
#[tauri::command]
pub async fn asset_poster(app: AppHandle, project_id: String, asset_index: usize) -> Result<String, String> {
    if !valid_id(&project_id) {
        return Err("工程 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dir = projects_root(&app)?.join(&project_id);
        if !dir.is_dir() {
            return Err("工程不存在".into());
        }
        let project = read_project(&dir)?;
        let asset = project.asset_at(asset_index);
        let src = dir.join(&asset.file);
        if !src.is_file() {
            return Err("素材文件不存在".into());
        }
        let ffmpeg = ffmpeg_or_err(&app)?;
        let cache = previews_root(&app)?;
        let out = cache.join(format!("asset-{}.jpg", preview_key(&src)));
        extract_video_thumb(&ffmpeg, &src, &out, asset.duration)?;
        Ok(out.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| format!("读取素材封面失败: {e}"))?
}

/// 播放开始时调用：让仍在后台运行的时间线抽帧 worker 在完成当前帧后停止，把 CPU 让给大屏预览。
#[tauri::command]
pub fn cancel_asset_thumbs(state: State<'_, AppState>) {
    state.thumbs_epoch.fetch_add(1, Ordering::SeqCst);
}

/// 为工程内已有素材生成时间线胶片条缩略图：FFmpeg 在素材时长内均匀抽帧并缓存，返回可给 <img> 使用的文件路径。
/// 仍保留原素材不转码，WebView 无法解码或 canvas 受跨源头限制时也能显示真实预览。
#[tauri::command]
pub async fn asset_thumbs(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    asset_index: usize,
    count: Option<u32>,
) -> Result<Vec<String>, String> {
    if !valid_id(&project_id) {
        return Err("工程 ID 不合法".into());
    }
    let n = count.unwrap_or(12).clamp(2, 16) as usize;
    let epoch_counter = state.thumbs_epoch.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let start_epoch = epoch_counter.load(Ordering::SeqCst);
        let dir = projects_root(&app)?.join(&project_id);
        if !dir.is_dir() {
            return Err("工程不存在".into());
        }
        let project = read_project(&dir)?;
        let asset = project.asset_at(asset_index);
        let src = dir.join(&asset.file);
        if !src.is_file() {
            return Err("素材文件不存在".into());
        }
        let ffmpeg = ffmpeg_or_err(&app)?;
        let cache = previews_root(&app)?;
        let key = preview_key(&src);
        let offsets = strip_offsets(asset.duration, n);
        // 限制并发 4 路：多帧同时抽，长视频也能在较短时间内出完整胶片条，同时不过度抢占 CPU
        let workers = offsets.len().min(4).max(1);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let slots: Vec<Mutex<Option<String>>> = (0..offsets.len()).map(|_| Mutex::new(None)).collect();
        let first_err: Mutex<Option<String>> = Mutex::new(None);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    if epoch_counter.load(Ordering::SeqCst) != start_epoch {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= offsets.len() {
                        break;
                    }
                    let path = cache.join(format!("asset-{key}-n{n}-s{:02}.jpg", i + 1));
                    match extract_video_frame(&ffmpeg, &src, &path, offsets[i], 240, 5) {
                        Ok(()) => *slots[i].lock() = Some(path.to_string_lossy().to_string()),
                        Err(err) => {
                            let mut slot = first_err.lock();
                            if slot.is_none() {
                                *slot = Some(err);
                            }
                        }
                    }
                });
            }
        });
        let out: Vec<String> = slots.into_iter().filter_map(|slot| slot.lock().take()).collect();
        let cancelled = epoch_counter.load(Ordering::SeqCst) != start_epoch;
        if out.is_empty() {
            if cancelled {
                return Ok(Vec::new());
            }
            let err = first_err.lock().take();
            return Err(err.unwrap_or_else(|| "无法生成时间线预览图".into()));
        }
        Ok(out)
    })
    .await
    .map_err(|e| format!("读取时间线预览图失败: {e}"))?
}

/// 把源视频放进工程目录：同一磁盘优先硬链接（几乎瞬间完成、不额外占空间，删除工程也只删链接），
/// 跨磁盘时再退回普通复制。源文件永远不会被修改或删除。
fn copy_into_project(src: &Path, dst: &Path) -> Result<(), String> {
    if dst.exists() {
        return Err("目标素材文件名已存在".into());
    }
    match std::fs::hard_link(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => match std::fs::copy(src, dst) {
            Ok(_) => Ok(()),
            Err(e) => {
                let _ = std::fs::remove_file(dst);
                Err(format!("复制视频失败: {e}"))
            }
        },
    }
}

/// 并行执行「把源文件放进工程目录」与「探测源视频信息」，导入不再等转码。
fn place_and_probe(ffmpeg: &Path, src: &Path, dst: &Path) -> Result<VideoMeta, String> {
    let src_copy = src.to_path_buf();
    let dst_copy = dst.to_path_buf();
    let copy_handle = std::thread::spawn(move || copy_into_project(&src_copy, &dst_copy));
    let probe_res = probe_video(ffmpeg, src);
    let copy_res = copy_handle
        .join()
        .map_err(|_| "复制视频线程异常".to_string())?;
    match (copy_res, probe_res) {
        (Ok(()), Ok(meta)) => Ok(meta),
        (Err(e), _) => Err(e),
        (Ok(()), Err(e)) => {
            let _ = std::fs::remove_file(dst);
            Err(e)
        }
    }
}

/// 把新视频直接收进工程目录，保留原始画质、画幅与帧率（不再整段转码），
/// 返回素材信息；不同画幅 / 帧率由预览与导出的逐素材布局自行处理。
/// 不直接修改 project.json：由前端在现有工程状态（含未保存改动与撤销栈）上追加并保存。
#[tauri::command]
pub async fn add_video_asset(
    app: AppHandle,
    project_id: String,
    src_path: String,
) -> Result<Asset, String> {
    if !valid_id(&project_id) {
        return Err("工程 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dir = projects_root(&app)?.join(&project_id);
        if !dir.is_dir() {
            return Err("工程不存在".into());
        }
        let src = PathBuf::from(&src_path);
        if !src.is_file() {
            return Err("找不到要导入的视频文件".into());
        }
        let ffmpeg = ffmpeg_or_err(&app)?;
        let project = read_project(&dir)?;

        // 保留原扩展名；文件名按 source_2、source_3… 递增，避开工程里已占用的名字。
        let ext_raw = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4").to_lowercase();
        let ext: String = ext_raw.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let ext = if ext.is_empty() { "mp4".to_string() } else { ext };
        let existing: Vec<String> = project.asset_list().into_iter().map(|a| a.file).collect();
        let mut n = 2usize;
        let file_name = loop {
            let candidate = format!("source_{n}.{ext}");
            if !dir.join(&candidate).exists() && !existing.iter().any(|f| f == &candidate) {
                break candidate;
            }
            n += 1;
        };
        let out = dir.join(&file_name);

        let meta = place_and_probe(&ffmpeg, &src, &out).map_err(|e| format!("无法读取这个视频的信息：{e}"))?;
        if meta.width == 0 || meta.height == 0 || meta.duration <= 0.01 {
            let _ = std::fs::remove_file(&out);
            return Err("无法识别该文件的视频画面，请换一个 MP4 / MOV / WebM 文件再试。".into());
        }
        let duration = (meta.duration * 1000.0).round() / 1000.0;
        let display_name = src
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "导入的视频".into());
        Ok(Asset {
            file: file_name,
            name: display_name,
            width: meta.width,
            height: meta.height,
            duration,
            fps: if meta.fps > 0.5 { (meta.fps * 100.0).round() / 100.0 } else { 30.0 },
            has_audio: meta.has_audio,
        })
    })
    .await
    .map_err(|e| format!("导入新视频失败: {e}"))?
}

/// 把用户选择的背景图片（JPG / PNG）复制到工程目录，返回 project.json 里保存的相对文件名。
#[tauri::command]
pub async fn import_background_image(
    app: AppHandle,
    project_id: String,
    src_path: String,
) -> Result<String, String> {
    if !valid_id(&project_id) {
        return Err("工程 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let src = PathBuf::from(&src_path);
        if !src.is_file() {
            return Err("找不到要使用的背景图片".into());
        }
        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let ext = match ext.as_str() {
            "png" => "png",
            "jpg" | "jpeg" => "jpg",
            _ => return Err("背景图片仅支持 JPG / PNG".into()),
        };
        let dir = projects_root(&app)?.join(&project_id);
        if !dir.is_dir() {
            return Err("工程不存在".into());
        }
        // 清掉之前用过的背景图（可能是另一种扩展名）
        for old in ["background.png", "background.jpg"] {
            let p = dir.join(old);
            if p.exists() {
                let _ = std::fs::remove_file(p);
            }
        }
        let file_name = format!("background.{ext}");
        std::fs::copy(&src, dir.join(&file_name)).map_err(|e| format!("复制背景图片失败: {e}"))?;
        Ok(file_name)
    })
    .await
    .map_err(|e| format!("导入背景图片失败: {e}"))?
}

/// 把外部视频复制进工程目录，生成可直接剪辑的工程。
#[tauri::command]
pub async fn import_video(app: AppHandle, src_path: String) -> Result<Project, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let src = PathBuf::from(&src_path);
        if !src.is_file() {
            return Err("找不到要导入的视频文件".into());
        }
        let ffmpeg = ffmpeg_or_err(&app)?;
        let id = new_id("prj");
        let dir = projects_root(&app)?.join(&id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建工程目录: {e}"))?;

        let ext_raw = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4").to_lowercase();
        let ext: String = ext_raw.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let ext = if ext.is_empty() { "mp4".to_string() } else { ext };
        let file_name = format!("source.{ext}");
        let dst = dir.join(&file_name);
        let meta = match place_and_probe(&ffmpeg, &src, &dst) {
            Ok(m) => m,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(e);
            }
        };
        if meta.width == 0 || meta.height == 0 || meta.duration <= 0.01 {
            let _ = std::fs::remove_dir_all(&dir);
            return Err("无法识别该文件的视频画面，请换一个 MP4 / MOV / WebM 文件再试。".into());
        }
        let duration = (meta.duration * 1000.0).round() / 1000.0;
        let name = src
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "导入的视频".into());
        let now = now_iso();
        let asset = Asset {
            file: file_name,
            name: name.clone(),
            width: meta.width,
            height: meta.height,
            duration,
            fps: if meta.fps > 0.5 { meta.fps } else { 30.0 },
            has_audio: meta.has_audio,
        };
        let project = Project {
            id: id.clone(),
            name,
            created_at: now.clone(),
            updated_at: now,
            asset: asset.clone(),
            assets: vec![asset],
            clicks: vec![],
            segments: vec![Segment { id: new_id("seg"), start: 0.0, end: duration, ..Default::default() }],
            captions: vec![],
            titles: vec![],
            markers: vec![],
            scene: Scene::default(),
            zoom: ZoomStyle::default(),
            audio_mute: false,
            original_volume: 100.0,
            music: None,
        };
        let json = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
        let target = dir.join("project.json");
        let tmp = dir.join("project.json.tmp");
        std::fs::write(&tmp, &json).map_err(|e| format!("无法保存工程: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("无法保存工程: {e}"));
        }
        Ok(project)
    })
    .await
    .map_err(|e| format!("导入视频失败: {e}"))?
}

/* ============================ 录制 ============================ */

#[tauri::command]
pub async fn start_recording(app: AppHandle, req: RecordRequest) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut guard = state.recording.lock();
        if guard.is_some() {
            return Err("当前已有录制正在进行".into());
        }
        let session = recorder::start_recording(&app, &req)?;
        let project_id = session.project_id.clone();
        *guard = Some(session);
        Ok(serde_json::json!({ "projectId": project_id }))
    })
    .await
    .map_err(|e| format!("启动录制失败: {e}"))?
}

#[tauri::command]
pub fn pause_recording(app: AppHandle, state: State<'_, AppState>, paused: bool) -> Result<(), String> {
    let guard = state.recording.lock();
    let session = guard.as_ref().ok_or_else(|| "当前没有进行中的录制".to_string())?;
    recorder::pause_recording(&app, session, paused);
    Ok(())
}

#[tauri::command]
pub fn add_recording_marker(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let guard = state.recording.lock();
    let session = guard.as_ref().ok_or_else(|| "当前没有进行中的录制".to_string())?;
    recorder::add_marker(&app, session);
    Ok(())
}

#[tauri::command]
pub fn recording_status(state: State<'_, AppState>) -> Option<RecordingSnapshot> {
    let guard = state.recording.lock();
    guard.as_ref().map(recorder::snapshot)
}

#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Result<Project, String> {
    let app_task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app_task.state::<AppState>();
        let session = state.recording.lock().take();
        let session = match session {
            Some(s) => s,
            None => return Err("当前没有进行中的录制".to_string()),
        };
        recorder::stop_recording(&app_task, session)
    })
    .await
    .map_err(|e| format!("录制收尾失败: {e}"))?;
    // 无论成功还是失败，都把主窗口唤回来并收起悬浮岛；成功时再把工程广播给主窗口打开。
    presenter::restore_main_window(&app);
    match result {
        Ok(project) => {
            let _ = app.emit("recording:finished", &project);
            Ok(project)
        }
        Err(err) => {
            let _ = app.emit(
                "recording:event",
                RecordingEvent {
                    kind: "error".into(),
                    count: None,
                    t: None,
                    message: Some(err.clone()),
                    paused: None,
                },
            );
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn cancel_recording(app: AppHandle) -> Result<(), String> {
    let app_task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app_task.state::<AppState>();
        let session = state.recording.lock().take();
        if let Some(s) = session {
            recorder::cancel_recording(s);
        }
    })
    .await
    .map_err(|e| format!("取消录制失败: {e}"))?;
    presenter::restore_main_window(&app);
    let _ = app.emit("recording:cancelled", ());
    Ok(result)
}

/* ============================ 导出 ============================ */

#[tauri::command]
pub async fn export_project(
    app: AppHandle,
    project: Project,
    options: ExportOptions,
) -> Result<ExportResult, String> {
    let state = app.state::<AppState>();
    if state.exporting.swap(true, Ordering::SeqCst) {
        return Err("已有导出任务正在进行，请稍候。".into());
    }
    state.cancel_export.store(false, Ordering::SeqCst);
    let cancel = state.cancel_export.clone();
    let app2 = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        exporter::export_project(&app2, &project, &options, cancel)
    })
    .await
    .map_err(|e| format!("导出任务异常: {e}"));
    app.state::<AppState>().exporting.store(false, Ordering::SeqCst);
    match result {
        Ok(Ok(path)) => Ok(ExportResult { ok: true, path }),
        Ok(Err(e)) => Err(e),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub fn cancel_export(state: State<'_, AppState>) -> Result<(), String> {
    state.cancel_export.store(true, Ordering::SeqCst);
    Ok(())
}

/* ============================ 字幕文件读写 ============================ */

#[tauri::command]
pub async fn read_text_file(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::read_to_string(&path).map_err(|e| format!("读取文件失败: {e}"))
    })
    .await
    .map_err(|e| format!("读取文件失败: {e}"))?
}

#[tauri::command]
pub async fn write_text_file(path: String, content: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(parent) = std::path::Path::new(&path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&path, content).map_err(|e| format!("写入文件失败: {e}"))
    })
    .await
    .map_err(|e| format!("写入文件失败: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::{asset_preview_name, copy_into_project, mp4_is_faststart, preview_scale_filter, preview_source_is_light, strip_offsets, waveform_peaks_from_raw};
    use crate::ffmpeg::VideoMeta;

    #[test]
    fn asset_preview_names_are_distinct_per_asset() {
        assert_eq!(asset_preview_name(0), "preview.mp4");
        assert_eq!(asset_preview_name(1), "preview_2.mp4");
        assert_eq!(asset_preview_name(2), "preview_3.mp4");
    }

    #[test]
    fn copy_into_project_links_or_copies_without_touching_source() {
        let base = std::env::temp_dir().join(format!("starveil-copy-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&base).unwrap();
        let src = base.join("原始视频.mp4");
        let dst = base.join("source_2.mp4");
        std::fs::write(&src, b"demo video bytes").unwrap();
        copy_into_project(&src, &dst).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"demo video bytes");
        // 目标已存在时拒绝覆盖
        assert!(copy_into_project(&src, &dst).is_err());
        // 删除工程里的副本不影响用户原文件
        std::fs::remove_file(&dst).unwrap();
        assert!(src.is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn preview_light_check_flags_4k_high_fps_and_high_bitrate() {
        // 1080×1920 24fps 6.3Mbps：长边超过 1280，也要转轻量代理，避免预览逐帧上传 1080p 纹理卡顿
        let hd = VideoMeta { width: 1080, height: 1920, fps: 24.0, duration: 197.83, ..Default::default() };
        assert!(!preview_source_is_light(&hd, 161_357_408));
        // 4K 即使 30fps 也要转代理
        let uhd = VideoMeta { width: 3840, height: 2160, fps: 30.0, duration: 10.0, ..Default::default() };
        assert!(!preview_source_is_light(&uhd, 10_000_000));
        // 1080p 60fps 也要转代理
        let hfr = VideoMeta { width: 1920, height: 1080, fps: 60.0, duration: 10.0, ..Default::default() };
        assert!(!preview_source_is_light(&hfr, 10_000_000));
        // 720p 30fps 但码率超过 10Mbps 也要转代理
        let fat = VideoMeta { width: 1280, height: 720, fps: 30.0, duration: 10.0, ..Default::default() };
        assert!(!preview_source_is_light(&fat, 25_000_000));
        // 小分辨率低码率直接播
        let lite = VideoMeta { width: 1280, height: 720, fps: 30.0, duration: 20.0, ..Default::default() };
        assert!(preview_source_is_light(&lite, 6_000_000));
    }

    #[test]
    fn detects_moov_position_in_mp4() {
        let dir = std::env::temp_dir();
        let a = dir.join(format!("starveil-faststart-{}.mp4", uuid::Uuid::new_v4().simple()));
        let b = dir.join(format!("starveil-tailmoov-{}.mp4", uuid::Uuid::new_v4().simple()));
        let mut good = Vec::new();
        good.extend_from_slice(&[0, 0, 0, 16]);
        good.extend_from_slice(b"ftyp");
        good.extend_from_slice(b"isom0000");
        good.extend_from_slice(&[0, 0, 0, 12]);
        good.extend_from_slice(b"moov");
        good.extend_from_slice(&[0, 0, 0, 8]);
        good.extend_from_slice(b"mdat");
        let mut bad = Vec::new();
        bad.extend_from_slice(&[0, 0, 0, 12]);
        bad.extend_from_slice(b"ftyp");
        bad.extend_from_slice(b"isom");
        bad.extend_from_slice(&[0, 0, 0, 12]);
        bad.extend_from_slice(b"mdat");
        bad.extend_from_slice(&[0, 0, 0, 12]);
        bad.extend_from_slice(b"moov");
        std::fs::write(&a, good).unwrap();
        std::fs::write(&b, bad).unwrap();
        assert_eq!(mp4_is_faststart(&a), Some(true));
        assert_eq!(mp4_is_faststart(&b), Some(false));
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
    }

    #[test]
    fn preview_scale_caps_long_side_to_1280_and_even() {
        assert_eq!(preview_scale_filter(3840, 2160, 60.0), "fps=30,scale=1280:720:flags=fast_bilinear");
        assert_eq!(preview_scale_filter(2160, 2880, 60.0), "fps=30,scale=960:1280:flags=fast_bilinear");
        assert_eq!(preview_scale_filter(1080, 1920, 30.0), "scale=720:1280:flags=fast_bilinear");
        assert_eq!(preview_scale_filter(720, 1280, 30.0), "scale=720:1280:flags=fast_bilinear");
        assert_eq!(preview_scale_filter(640, 360, 30.0), "scale=640:360:flags=fast_bilinear");
    }

    #[test]
    fn strip_offsets_samples_midpoints_evenly() {
        let offsets = strip_offsets(120.0, 12);
        assert_eq!(offsets.len(), 12);
        assert!((offsets[0] - 5.0).abs() < 1e-6);
        assert!((offsets[11] - 115.0).abs() < 1e-6);
        for pair in offsets.windows(2) {
            assert!(pair[1] > pair[0]);
        }
    }

    #[test]
    fn strip_offsets_clamps_count_and_short_video() {
        assert_eq!(strip_offsets(10.0, 0).len(), 2);
        assert_eq!(strip_offsets(10.0, 99).len(), 16);
        let offsets = strip_offsets(0.06, 12);
        assert_eq!(offsets.len(), 12);
        assert!(offsets.iter().all(|t| *t >= 0.0 && *t <= 0.02 + 1e-9));
    }

    #[test]
    fn waveform_peaks_bucket_and_normalize() {
        let mut raw = Vec::new();
        for i in 0..8000_i32 {
            let amp = if i < 4000 { 16384i16 } else { 4096i16 };
            raw.extend_from_slice(&amp.to_le_bytes());
        }
        let peaks = waveform_peaks_from_raw(&raw, 20.0);
        assert_eq!(peaks.len(), 440);
        assert!(peaks.iter().all(|p| *p >= 0.0 && *p <= 1.0));
        assert!(peaks[10] > peaks[430]);
        assert!((peaks[10] - 1.0).abs() < 1e-5);
        assert!((peaks[430] - 0.5).abs() < 1e-3);
    }

    #[test]
    fn waveform_peaks_silence_and_bucket_clamp() {
        let raw = vec![0u8; 16000];
        let peaks = waveform_peaks_from_raw(&raw, 1.0);
        assert_eq!(peaks.len(), 120);
        assert!(peaks.iter().all(|p| *p == 0.0));
        let long = vec![0u8; 3200];
        assert_eq!(waveform_peaks_from_raw(&long, 300.0).len(), 2400);
    }
}
