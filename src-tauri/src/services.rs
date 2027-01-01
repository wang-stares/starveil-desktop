//! 原生界面直接调用的业务服务：工程读写、视频导入、预览代理、缩略图与背景图。

use crate::ffmpeg::{command, ffmpeg_or_err, preview_plan, probe_video, PreviewPlan, VideoMeta};
use crate::model::*;
use crate::paths::{new_id, read_project_from_dir, valid_id, AppPaths};
use parking_lot::Mutex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

static THUMBS_EPOCH: AtomicU64 = AtomicU64::new(1);

pub fn cancel_asset_thumbs() {
    THUMBS_EPOCH.fetch_add(1, Ordering::SeqCst);
}

pub fn list_projects(paths: &AppPaths) -> Result<Vec<Project>, String> {
    let root = paths.projects_dir();
    let mut out: Vec<Project> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&root) {
        for ent in entries.flatten() {
            let p = ent.path().join("project.json");
            if let Ok(mut proj) = read_project_from_dir(&ent.path()) {
                proj.normalize_assets();
                out.push(proj);
            }
            let _ = p;
        }
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(out)
}

pub fn save_project(paths: &AppPaths, project: Project) -> Result<Project, String> {
    let dir = paths.project_dir(&project.id);
    crate::paths::write_project_to_dir(&dir, project)
}

/// 读取跨工程共享的自定义场景预设（对应旧版 localStorage 的 starveil.scenePresets）。
pub fn load_scene_presets(paths: &AppPaths) -> Vec<(String, Scene)> {
    let file = paths.data_dir.join("scene-presets.json");
    let Ok(text) = std::fs::read_to_string(file) else { return Vec::new(); };
    let mut list: Vec<(String, Scene)> = serde_json::from_str(&text).unwrap_or_default();
    list.truncate(12);
    list
}

pub fn save_scene_presets(paths: &AppPaths, list: &[(String, Scene)]) {
    let file = paths.data_dir.join("scene-presets.json");
    if let Ok(text) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(file, text);
    }
}

pub fn delete_project(paths: &AppPaths, id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("工程 ID 不合法".into());
    }
    let dir = paths.project_dir(id);
    if dir.is_dir() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("无法删除工程: {e}"))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewPrep {
    pub file: String,
    pub transcoded: bool,
}

const PREVIEW_CACHE_VERSION: u64 = 2;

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
    let Ok(text) = std::fs::read_to_string(preview_marker_path(dir, preview_name)) else { return false };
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

pub fn preview_scale_filter(width: u32, height: u32, fps: f64) -> String {
    let scale = if width > 0 && height > 0 {
        let long = width.max(height) as f64;
        let k = (1280.0 / long).min(1.0);
        let tw = (((width as f64 * k).round() as u32).max(2)) & !1;
        let th = (((height as f64 * k).round() as u32).max(2)) & !1;
        format!("scale={tw}:{th}:flags=fast_bilinear")
    } else {
        "scale='min(1280,iw)':-2:flags=fast_bilinear".to_string()
    };
    if fps > 31.0 {
        format!("fps=30,{scale}")
    } else {
        scale
    }
}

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
        if &typ == b"moov" && pos > 0 {
            return Some(false);
        }
        if &typ == b"mdat" && pos == 0 {
            return Some(false);
        }
        if &typ == b"moov" {
            return Some(true);
        }
        pos = pos.saturating_add(size);
    }
    Some(true)
}

pub fn preview_source_is_light(meta: &VideoMeta, file_bytes: u64) -> bool {
    if meta.width == 0 || meta.height == 0 {
        return false;
    }
    if meta.width.max(meta.height) > 1920 || meta.fps > 31.0 {
        return false;
    }
    if meta.duration.is_finite() && meta.duration > 0.1 {
        let mbps = (file_bytes as f64 * 8.0) / meta.duration / 1_000_000.0;
        if mbps > 16.0 {
            return false;
        }
    }
    true
}

/// 准备原生预览文件：轻量 H.264 直接播放原文件，其余生成 1280 长边 / 30fps 的轻量 H.264 代理。
pub fn ensure_preview_file(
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
    let fix_faststart = plan == PreviewPlan::Playable
        && light
        && matches!(ext.as_str(), "mp4" | "m4v")
        && mp4_is_faststart(src) == Some(false);
    if plan == PreviewPlan::Playable && light && !fix_faststart {
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_file(preview_marker_path(dir, preview_name));
        return Ok(PreviewPrep { file: raw_file_name.to_string(), transcoded: false });
    }
    let mut effective_plan = if plan == PreviewPlan::Playable {
        if fix_faststart { PreviewPlan::Remux } else { PreviewPlan::Transcode }
    } else {
        plan
    };
    let mut input = src.to_path_buf();
    if std::fs::metadata(&out).map(|m| m.is_file() && m.len() > 1024).unwrap_or(false) {
        if let Ok(pm) = probe_video(ffmpeg, &out) {
            let covers = pm.duration <= 0.0 || pm.duration >= meta.duration * 0.92;
            if pm.video_codec == "h264" && pm.width.max(pm.height) <= 1920 && pm.fps <= 31.0 && covers {
                write_preview_marker(dir, src, preview_name);
                return Ok(PreviewPrep { file: preview_name.into(), transcoded: false });
            }
            if covers && pm.width > 0 && pm.height > 0 {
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
            let vf = preview_scale_filter(meta.width, meta.height, meta.fps);
            cmd.args([
                "-map", "0:v:0", "-map", "0:a:0?", "-vf", &vf,
                "-c:v", "libx264", "-preset", "ultrafast", "-crf", "24", "-pix_fmt", "yuv420p",
                "-g", "30", "-keyint_min", "30", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart",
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
        return Err(if tail.is_empty() { "无法为这个视频生成兼容预览".into() } else { format!("无法为这个视频生成兼容预览：{tail}") });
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

pub fn asset_preview_name(asset_index: usize) -> String {
    if asset_index == 0 { "preview.mp4".to_string() } else { format!("preview_{}.mp4", asset_index + 1) }
}

/// 确保指定素材有可直接预览的本地文件，返回绝对路径。
pub fn ensure_asset_preview(paths: &AppPaths, project_id: &str, asset_index: usize) -> Result<String, String> {
    if !valid_id(project_id) {
        return Err("工程 ID 不合法".into());
    }
    let dir = paths.project_dir(project_id);
    if !dir.is_dir() {
        return Err("工程不存在".into());
    }
    let project = read_project_from_dir(&dir)?;
    let assets = project.asset_list();
    let Some(asset) = assets.get(asset_index).cloned() else {
        return Err("素材不存在".into());
    };
    let preview_name = asset_preview_name(asset_index);
    if asset.file == preview_name {
        return Ok(dir.join(&preview_name).to_string_lossy().to_string());
    }
    let src = dir.join(&asset.file);
    if !src.is_file() {
        return Err(format!("第 {} 条素材文件丢失，无法载入预览", asset_index + 1));
    }
    let ffmpeg = ffmpeg_or_err(paths)?;
    let prep = ensure_preview_file(&dir, &src, &preview_name, &asset.file, &ffmpeg)?;
    Ok(dir.join(prep.file).to_string_lossy().to_string())
}

/* ============================ 封面前提与抽帧 ============================ */

#[derive(Debug, Clone, Serialize)]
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

fn previews_root(paths: &AppPaths) -> Result<PathBuf, String> {
    let dir = paths.previews_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建预览缓存目录: {e}"))?;
    Ok(dir)
}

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

pub fn extract_video_frame(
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
        cmd.arg("-noaccurate_seek");
    }
    cmd.arg("-i").arg(src);
    let side = max_side.max(64);
    let vf = format!("scale={side}:{side}:force_original_aspect_ratio=decrease");
    let q = quality.to_string();
    let tmp_arg = tmp.clone();
    cmd.args(["-an", "-frames:v", "1", "-vf", &vf, "-q:v", &q]).arg(&tmp_arg);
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

pub fn extract_video_thumb(ffmpeg: &Path, src: &Path, out: &Path, duration: f64) -> Result<(), String> {
    let dur = if duration.is_finite() && duration > 0.0 { duration } else { 1.0 };
    let offset = (dur * 0.1).clamp(0.05, 1.2).min((dur - 0.05).max(0.0));
    extract_video_frame(ffmpeg, src, out, offset, 480, 3)
}

fn strip_offsets(duration: f64, count: usize) -> Vec<f64> {
    let n = count.clamp(2, 16);
    let dur = if duration.is_finite() && duration > 0.02 { duration } else { 1.0 };
    let last = (dur - 0.04).max(0.0);
    (0..n).map(|i| (((i as f64 + 0.5) / n as f64) * dur).min(last).max(0.0)).collect()
}

pub fn inspect_import_videos(paths: &AppPaths, raw_paths: Vec<String>) -> Result<Vec<ImportVideoCandidate>, String> {
    let ffmpeg = ffmpeg_or_err(paths)?;
    let cache = previews_root(paths)?;
    let slots: Vec<Mutex<Option<ImportVideoCandidate>>> =
        (0..raw_paths.len()).map(|_| Mutex::new(None)).collect();
    let queue = Mutex::new(raw_paths.into_iter().enumerate().collect::<std::collections::VecDeque<_>>());
    let workers = 4usize.min(slots.len()).max(1);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let job = { queue.lock().pop_front() };
                let Some((idx, raw)) = job else { break };
                let cand = inspect_one_import_video(&ffmpeg, &cache, &raw);
                if let Some(mut slot) = slots[idx].try_lock() {
                    *slot = Some(cand);
                } else {
                    let mut guard = slots[idx].lock();
                    *guard = Some(cand);
                }
            });
        }
    });
    Ok(slots
        .into_iter()
        .enumerate()
        .map(|(i, slot)| {
            slot.lock().take().unwrap_or_else(|| ImportVideoCandidate {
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
}

fn inspect_one_import_video(ffmpeg: &Path, cache: &Path, raw: &str) -> ImportVideoCandidate {
    let src = PathBuf::from(raw);
    let name = src.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()).unwrap_or_else(|| "未知视频".into());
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
    let thumb_path = extract_video_thumb(ffmpeg, &src, &out_path, meta.duration)
        .ok()
        .map(|_| out_path.to_string_lossy().to_string());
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

pub fn asset_poster(paths: &AppPaths, project_id: &str, asset_index: usize) -> Result<String, String> {
    if !valid_id(project_id) {
        return Err("工程 ID 不合法".into());
    }
    let dir = paths.project_dir(project_id);
    if !dir.is_dir() {
        return Err("工程不存在".into());
    }
    let project = read_project_from_dir(&dir)?;
    let asset = project.asset_at(asset_index);
    let src = dir.join(&asset.file);
    if !src.is_file() {
        return Err("素材文件不存在".into());
    }
    let ffmpeg = ffmpeg_or_err(paths)?;
    let cache = previews_root(paths)?;
    let out = cache.join(format!("asset-{}.jpg", preview_key(&src)));
    extract_video_thumb(&ffmpeg, &src, &out, asset.duration)?;
    Ok(out.to_string_lossy().to_string())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("无法创建副本目录: {e}"))?;
    let entries = std::fs::read_dir(src).map_err(|e| format!("无法读取工程目录: {e}"))?;
    for ent in entries.flatten() {
        let from = ent.path();
        let to = dst.join(ent.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if from.is_file() {
            std::fs::copy(&from, &to).map_err(|e| format!("复制 {} 失败: {e}", from.display()))?;
        }
    }
    Ok(())
}

/// 复制整个工程（素材、配乐、背景与剪辑数据都带走），生成一个名称带「副本」的新工程。
pub fn duplicate_project(paths: &AppPaths, id: &str) -> Result<Project, String> {
    if !valid_id(id) {
        return Err("工程 ID 不合法".into());
    }
    let src_dir = paths.project_dir(id);
    if !src_dir.is_dir() {
        return Err("工程不存在".into());
    }
    let mut proj = read_project_from_dir(&src_dir)?;
    proj.normalize_assets();
    let new_id = new_id("proj");
    let dst_dir = paths.project_dir(&new_id);
    copy_dir_recursive(&src_dir, &dst_dir)?;
    let base: String = proj.name.trim().chars().take(28).collect();
    proj.id = new_id;
    proj.name = if base.is_empty() { "未命名工程 副本".into() } else { format!("{base} 副本") };
    let now = now_iso();
    proj.created_at = now.clone();
    proj.updated_at = now;
    match crate::paths::write_project_to_dir(&dst_dir, proj) {
        Ok(saved) => Ok(saved),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dst_dir);
            Err(e)
        }
    }
}

/// 提取素材原声波形峰值（0–1，按时间均匀采样），并缓存在工程目录 waveforms/ 下。
pub fn asset_waveform(paths: &AppPaths, project_id: &str, asset_index: usize) -> Result<Vec<f32>, String> {
    if !valid_id(project_id) {
        return Err("工程 ID 不合法".into());
    }
    let dir = paths.project_dir(project_id);
    if !dir.is_dir() {
        return Err("工程不存在".into());
    }
    let project = read_project_from_dir(&dir)?;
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
    let ffmpeg = ffmpeg_or_err(paths)?;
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
    let raw = output.stdout;
    let samples: Vec<i16> = raw.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    let dur = if asset.duration.is_finite() && asset.duration > 0.05 {
        asset.duration
    } else {
        samples.len() as f64 / 8000.0
    };
    let buckets = ((dur * 22.0).round() as usize).clamp(120, 2400);
    let mut peaks: Vec<f32> = vec![0.0; buckets];
    if !samples.is_empty() {
        for (i, v) in samples.iter().enumerate() {
            let b = (i * buckets / samples.len()).min(buckets - 1);
            let a = (*v as f32 / 32768.0).abs();
            if a > peaks[b] { peaks[b] = a; }
        }
    }
    let maxp = peaks.iter().cloned().fold(0.0_f32, f32::max);
    if maxp > 0.0005 {
        for p in peaks.iter_mut() {
            *p = (*p / maxp).min(1.0).sqrt();
        }
    } else {
        for p in peaks.iter_mut() { *p = 0.0; }
    }
    let _ = std::fs::create_dir_all(&cache_dir);
    let payload = serde_json::json!({ "version": 1, "peaks": peaks });
    let _ = std::fs::write(&cache_file, payload.to_string());
    Ok(peaks)
}

pub fn asset_thumbs(paths: &AppPaths, project_id: &str, asset_index: usize, count: Option<u32>) -> Result<Vec<String>, String> {
    if !valid_id(project_id) {
        return Err("工程 ID 不合法".into());
    }
    let n = count.unwrap_or(12).clamp(2, 16) as usize;
    let start_epoch = THUMBS_EPOCH.load(Ordering::SeqCst);
    let dir = paths.project_dir(project_id);
    if !dir.is_dir() {
        return Err("工程不存在".into());
    }
    let project = read_project_from_dir(&dir)?;
    let asset = project.asset_at(asset_index);
    let src = dir.join(&asset.file);
    if !src.is_file() {
        return Err("素材文件不存在".into());
    }
    let ffmpeg = ffmpeg_or_err(paths)?;
    let cache = previews_root(paths)?;
    let key = preview_key(&src);
    let offsets = strip_offsets(asset.duration, n);
    let workers = offsets.len().min(4).max(1);
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<String>>> = (0..offsets.len()).map(|_| Mutex::new(None)).collect();
    let first_err: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                if THUMBS_EPOCH.load(Ordering::SeqCst) != start_epoch {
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
    let cancelled = THUMBS_EPOCH.load(Ordering::SeqCst) != start_epoch;
    if out.is_empty() {
        if cancelled {
            return Ok(Vec::new());
        }
        return Err(first_err.lock().take().unwrap_or_else(|| "无法生成时间线预览图".into()));
    }
    Ok(out)
}

pub fn copy_into_project(src: &Path, dst: &Path) -> Result<(), String> {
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

pub fn place_and_probe(ffmpeg: &Path, src: &Path, dst: &Path) -> Result<VideoMeta, String> {
    let src_copy = src.to_path_buf();
    let dst_copy = dst.to_path_buf();
    let copy_handle = std::thread::spawn(move || copy_into_project(&src_copy, &dst_copy));
    let probe_res = probe_video(ffmpeg, src);
    let copy_res = copy_handle.join().map_err(|_| "复制视频线程异常".to_string())?;
    match (copy_res, probe_res) {
        (Ok(()), Ok(meta)) => Ok(meta),
        (Err(e), _) => Err(e),
        (Ok(()), Err(e)) => {
            let _ = std::fs::remove_file(dst);
            Err(e)
        }
    }
}

/// 把新视频收进已有工程目录并返回素材信息（由调用方追加到工程并保存）。
pub fn add_video_asset(paths: &AppPaths, project_id: &str, src_path: &str) -> Result<Asset, String> {
    if !valid_id(project_id) {
        return Err("工程 ID 不合法".into());
    }
    let dir = paths.project_dir(project_id);
    if !dir.is_dir() {
        return Err("工程不存在".into());
    }
    let src = PathBuf::from(src_path);
    if !src.is_file() {
        return Err("找不到要导入的视频文件".into());
    }
    let ffmpeg = ffmpeg_or_err(paths)?;
    let project = read_project_from_dir(&dir)?;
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
}

pub fn import_background_image(paths: &AppPaths, project_id: &str, src_path: &str) -> Result<String, String> {
    if !valid_id(project_id) {
        return Err("工程 ID 不合法".into());
    }
    let src = PathBuf::from(src_path);
    if !src.is_file() {
        return Err("找不到要使用的背景图片".into());
    }
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let ext = match ext.as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpg",
        _ => return Err("背景图片仅支持 JPG / PNG".into()),
    };
    let dir = paths.project_dir(project_id);
    if !dir.is_dir() {
        return Err("工程不存在".into());
    }
    for old in ["background.png", "background.jpg"] {
        let p = dir.join(old);
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
    }
    let file_name = format!("background.{ext}");
    std::fs::copy(&src, dir.join(&file_name)).map_err(|e| format!("复制背景图片失败: {e}"))?;
    Ok(file_name)
}

pub fn import_video(paths: &AppPaths, src_path: &str) -> Result<Project, String> {
    let src = PathBuf::from(src_path);
    if !src.is_file() {
        return Err("找不到要导入的视频文件".into());
    }
    let ffmpeg = ffmpeg_or_err(paths)?;
    let id = new_id("prj");
    let dir = paths.project_dir(&id);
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
        fps: if meta.fps > 0.5 { (meta.fps * 100.0).round() / 100.0 } else { 30.0 },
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
    crate::paths::write_project_to_dir(&dir, project)
}


/// 音频/视频通用时长探测（音频文件没有视频流时也能读到 Duration）。
pub fn probe_duration(ffmpeg: &Path, path: &Path) -> Result<f64, String> {
    let out = command(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(path)
        .output()
        .map_err(|e| format!("无法运行 FFmpeg: {e}"))?;
    let text = String::from_utf8_lossy(&out.stderr);
    crate::ffmpeg::parse_duration_text(&text).ok_or_else(|| "无法读取音频时长".to_string())
}

/// 为导入弹窗生成单条视频的原生预览文件（轻量 H.264 直接返回原文件，否则生成 720p/30 代理缓存）。
pub fn ensure_import_preview(paths: &AppPaths, src_path: &str) -> Result<PathBuf, String> {
    let src = PathBuf::from(src_path);
    if !src.is_file() {
        return Err("找不到视频文件".into());
    }
    let cache = previews_root(paths)?;
    let ffmpeg = ffmpeg_or_err(paths)?;
    let key = preview_key(&src);
    let preview_name = format!("import-{key}.mp4");
    let raw_name = src.file_name().and_then(|s| s.to_str()).unwrap_or("source.mp4").to_string();
    let prep = ensure_preview_file(&cache, &src, &preview_name, &raw_name, &ffmpeg)?;
    if prep.transcoded {
        Ok(cache.join(prep.file))
    } else {
        Ok(src)
    }
}

/// 把配乐文件复制进工程目录，返回 MusicTrack。
pub fn import_music(paths: &AppPaths, project_id: &str, src_path: &str) -> Result<MusicTrack, String> {
    if !valid_id(project_id) {
        return Err("工程 ID 不合法".into());
    }
    let src = PathBuf::from(src_path);
    if !src.is_file() {
        return Err("找不到要使用的音频文件".into());
    }
    let dir = paths.project_dir(project_id);
    if !dir.is_dir() {
        return Err("工程不存在".into());
    }
    let ext_raw = src.extension().and_then(|e| e.to_str()).unwrap_or("mp3").to_lowercase();
    let ext: String = ext_raw.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let ext = if ext.is_empty() { "mp3".to_string() } else { ext };
    let ffmpeg = ffmpeg_or_err(paths)?;
    let duration = probe_duration(&ffmpeg, &src).unwrap_or(0.0);
    let name = src
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "配乐".into());
    for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let p = old.path();
        if let Some(f) = p.file_name().and_then(|s| s.to_str()) {
            if f.starts_with("music.") {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    let file = format!("music.{ext}");
    std::fs::copy(&src, dir.join(&file)).map_err(|e| format!("复制配乐失败: {e}"))?;
    Ok(MusicTrack {
        file,
        name,
        duration: (duration * 1000.0).round() / 1000.0,
        volume: 80.0,
        fade_in: 0.0,
        fade_out: 1.5,
        library_id: String::new(),
    })
}

/// 后台导出任务句柄。
pub struct ExportJob {
    pub cancel: Arc<AtomicBool>,
}

pub fn start_export(
    paths: AppPaths,
    project: Project,
    options: ExportOptions,
    on_progress: impl Fn(ExportProgress) + Send + 'static,
    on_done: impl FnOnce(Result<String, String>) + Send + 'static,
) -> ExportJob {
    let cancel = Arc::new(AtomicBool::new(false));
    let c = cancel.clone();
    std::thread::Builder::new()
        .name("starveil-export".into())
        .spawn(move || {
            let result = crate::exporter::export_project(&project, &options, &paths, c, &on_progress);
            on_done(result);
        })
        .expect("spawn export thread");
    ExportJob { cancel }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_presets_roundtrip_persists() {
        let dir = std::env::temp_dir().join(format!("starveil-preset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let paths = AppPaths { data_dir: dir.clone(), resource_dir: dir.clone() };
        assert!(load_scene_presets(&paths).is_empty());
        let list = vec![("我的场景".to_string(), Scene::default())];
        save_scene_presets(&paths, &list);
        let got = load_scene_presets(&paths);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "我的场景");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_scale_filter_caps_long_edge_and_fps() {
        assert_eq!(preview_scale_filter(3840, 2160, 60.0), "fps=30,scale=1280:720:flags=fast_bilinear");
        assert_eq!(preview_scale_filter(1920, 1080, 30.0), "scale=1280:720:flags=fast_bilinear");
        assert_eq!(preview_scale_filter(720, 1280, 24.0), "scale=720:1280:flags=fast_bilinear");
    }
}
