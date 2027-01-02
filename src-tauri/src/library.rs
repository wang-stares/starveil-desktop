use crate::ffmpeg::{ffmpeg_or_err, probe_audio_duration, probe_video};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const AUDIO_EXT: &[&str] = &["mp3", "wav", "m4a", "aac", "flac", "ogg", "wma", "opus"];
const VIDEO_EXT: &[&str] = &["mp4", "mov", "mkv", "webm", "m4v", "avi"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    pub id: String,
    /// video / audio
    pub kind: String,
    pub name: String,
    pub file: String,
    #[serde(default)]
    pub source_path: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub fps: f64,
    #[serde(default)]
    pub has_audio: bool,
    #[serde(default)]
    pub added_at: i64,
    #[serde(default)]
    pub modified_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderScanResult {
    pub paths: Vec<String>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanCandidate {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub size: u64,
    pub modified_at: i64,
    pub in_library: bool,
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn library_root(app: &AppHandle) -> Result<PathBuf, String> {
    let base = app.path().app_data_dir().map_err(|e| format!("无法定位数据目录: {e}"))?;
    let dir = base.join("library");
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建素材库目录: {e}"))?;
    Ok(dir)
}

fn index_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(library_root(app)?.join("library.json"))
}

pub fn load_items(app: &AppHandle) -> Result<Vec<LibraryItem>, String> {
    let path = index_path(app)?;
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("读取素材库失败: {e}"))?;
    serde_json::from_str::<Vec<LibraryItem>>(&text).map_err(|e| format!("素材库索引损坏: {e}"))
}

fn save_items(app: &AppHandle, items: &[LibraryItem]) -> Result<(), String> {
    let path = index_path(app)?;
    let json = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("保存素材库失败: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("保存素材库失败: {e}"))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn new_id() -> String {
    format!("lib_{}", &uuid::Uuid::new_v4().simple().to_string()[..10])
}

fn allowed_ext(kind: &str, ext: &str) -> bool {
    let ext = ext.to_lowercase();
    match kind {
        "audio" => AUDIO_EXT.contains(&ext.as_str()),
        "video" => VIDEO_EXT.contains(&ext.as_str()),
        _ => false,
    }
}

fn file_ext(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn norm_path(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_string()
}

fn collect_candidates(dir: &Path, kind: &str, depth: usize, out: &mut Vec<(PathBuf, String, u64, i64)>, limit: usize) {
    if depth > 4 || out.len() >= limit {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut dirs: Vec<PathBuf> = Vec::new();
    for ent in entries.flatten() {
        if out.len() >= limit {
            break;
        }
        let path = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = ent.metadata() else { continue };
        if meta.is_dir() {
            dirs.push(path);
        } else if meta.is_file() && meta.len() >= 512 {
            let ext = file_ext(&path);
            if allowed_ext(kind, &ext) {
                out.push((path, ext, meta.len(), mtime_ms(&meta)));
            }
        }
    }
    for d in dirs {
        collect_candidates(&d, kind, depth + 1, out, limit);
    }
}

fn scan_dirs(app: &AppHandle, kind: &str) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let resolver = app.path();
    let mut push = |p: Result<PathBuf, tauri::Error>| {
        if let Ok(p) = p {
            if p.is_dir() && !dirs.iter().any(|d| norm_path(d) == norm_path(&p)) {
                dirs.push(p);
            }
        }
    };
    if kind == "audio" {
        push(resolver.audio_dir());
    } else {
        push(resolver.video_dir());
    }
    push(resolver.download_dir());
    push(resolver.desktop_dir());
    dirs
}

const FOLDER_SCAN_LIMIT: usize = 200;
const FOLDER_SCAN_DEPTH: usize = 8;

/// 文件名 / 相对路径自然排序：第 2 集排在 第 10 集前面，大小写不敏感。
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        let ca = a[i];
        let cb = b[j];
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let si = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let na: String = a[si..i].iter().copied().skip_while(|c| *c == '0').collect();
            let nb: String = b[sj..j].iter().copied().skip_while(|c| *c == '0').collect();
            let ord = na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb));
            if ord != Ordering::Equal {
                return ord;
            }
            let lead_ord = (i - si).cmp(&(j - sj));
            if lead_ord != Ordering::Equal {
                return lead_ord;
            }
        } else {
            if ca != cb {
                return ca.cmp(&cb);
            }
            i += 1;
            j += 1;
        }
    }
    a.len().cmp(&b.len())
}

fn collect_folder_media(
    root: &Path,
    dir: &Path,
    kind: &str,
    depth: usize,
    out: &mut Vec<(String, PathBuf)>,
    cap: usize,
    visited: &mut HashSet<PathBuf>,
) {
    if depth > FOLDER_SCAN_DEPTH || out.len() >= cap {
        return;
    }
    let canonical_dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if !visited.insert(canonical_dir) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = Vec::new();
    for ent in entries.flatten() {
        if out.len() >= cap {
            break;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(ft) = ent.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let path = ent.path();
        let Ok(meta) = ent.metadata() else {
            continue;
        };
        if meta.is_dir() {
            dirs.push(path);
        } else if meta.is_file() && meta.len() >= 512 {
            let ext = file_ext(&path);
            if allowed_ext(kind, &ext) {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, path));
            }
        }
    }
    dirs.sort_by(|a, b| {
        let an = a.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let bn = b.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        natural_cmp(&an, &bn)
    });
    for d in dirs {
        if out.len() >= cap {
            break;
        }
        collect_folder_media(root, &d, kind, depth + 1, out, cap, visited);
    }
}

fn scan_media_folder_paths(folder: &Path, kind: &str, limit: usize) -> Result<FolderScanResult, String> {
    if kind != "audio" && kind != "video" {
        return Err("不支持的素材类型".into());
    }
    if !folder.is_dir() {
        return Err("找不到这个文件夹".into());
    }
    let root = folder.to_path_buf();
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let mut visited: HashSet<PathBuf> = HashSet::new();
    collect_folder_media(&root, &root, kind, 0, &mut found, limit + 1, &mut visited);
    found.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    let truncated = found.len() > limit;
    if truncated {
        found.truncate(limit);
    }
    Ok(FolderScanResult {
        paths: found
            .into_iter()
            .map(|(_, path)| path.to_string_lossy().to_string())
            .collect(),
        truncated,
    })
}

/// 递归扫描用户选择的文件夹，返回支持导入的媒体文件（按相对路径自然排序）。
#[tauri::command]
pub async fn scan_media_folder(folder: String, kind: String) -> Result<FolderScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        scan_media_folder_paths(Path::new(&folder), &kind, FOLDER_SCAN_LIMIT)
    })
    .await
    .map_err(|e| format!("读取文件夹失败: {e}"))?
}

#[tauri::command]
pub fn list_library(app: AppHandle) -> Result<Vec<LibraryItem>, String> {
    load_items(&app)
}

/// 一键扫描系统音乐 / 视频目录（音乐、下载、桌面，最多向下 4 层）。
#[tauri::command]
pub fn scan_local_media(app: AppHandle, kind: String) -> Result<Vec<ScanCandidate>, String> {
    if kind != "audio" && kind != "video" {
        return Err("不支持的素材类型".into());
    }
    let existing: HashSet<String> = load_items(&app)?
        .into_iter()
        .filter(|i| i.kind == kind)
        .map(|i| i.source_path)
        .collect();
    let mut found: Vec<(PathBuf, String, u64, i64)> = Vec::new();
    for dir in scan_dirs(&app, &kind) {
        collect_candidates(&dir, &kind, 0, &mut found, 600);
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (path, _ext, size, modified_at) in found {
        let canonical = norm_path(&path);
        if !seen.insert(canonical.clone()) {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("未命名")
            .to_string();
        out.push(ScanCandidate {
            in_library: existing.contains(&canonical),
            path: canonical,
            name,
            kind: kind.clone(),
            size,
            modified_at,
        });
    }
    out.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    out.truncate(400);
    Ok(out)
}

/// 把本地音乐 / 视频复制进素材库（跨工程复用，避免重复导入）。
#[tauri::command]
pub async fn add_library_item(app: AppHandle, kind: String, src_path: String) -> Result<LibraryItem, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if kind != "audio" && kind != "video" {
            return Err("不支持的素材类型".into());
        }
        let src = PathBuf::from(&src_path);
        if !src.is_file() {
            return Err("找不到要加入素材库的文件".into());
        }
        let ext = file_ext(&src);
        if !allowed_ext(&kind, &ext) {
            return Err(if kind == "audio" {
                "仅支持导入 MP3 / WAV / M4A / AAC / FLAC / OGG 等音频".into()
            } else {
                "仅支持导入 MP4 / MOV / MKV / WebM / M4V 等视频".into()
            });
        }
        let canonical = norm_path(&src);
        let meta = std::fs::metadata(&src).map_err(|e| format!("读取文件信息失败: {e}"))?;
        let size = meta.len();
        let modified_at = mtime_ms(&meta);
        let mut items = load_items(&app)?;
        // 同一个本地文件已加入过素材库时直接返回，避免重复复制
        if let Some(found) = items
            .iter()
            .find(|i| i.kind == kind && i.source_path == canonical && i.size == size)
        {
            return Ok(found.clone());
        }

        let ffmpeg = ffmpeg_or_err(&app)?;
        let id = new_id();
        let file_name = format!("{id}.{ext}");
        let root = library_root(&app)?;
        let dst = root.join(&file_name);
        let (duration, width, height, fps, has_audio) = if kind == "video" {
            std::fs::copy(&src, &dst).map_err(|e| format!("复制视频到素材库失败: {e}"))?;
            let m = match probe_video(&ffmpeg, &dst) {
                Ok(m) => m,
                Err(e) => {
                    let _ = std::fs::remove_file(&dst);
                    return Err(e);
                }
            };
            let d = (m.duration * 1000.0).round() / 1000.0;
            if m.width == 0 || m.height == 0 || d <= 0.01 {
                let _ = std::fs::remove_file(&dst);
                return Err("无法识别该文件的视频画面".into());
            }
            (d, m.width, m.height, if m.fps > 0.5 { m.fps } else { 30.0 }, m.has_audio)
        } else {
            std::fs::copy(&src, &dst).map_err(|e| format!("复制音乐到素材库失败: {e}"))?;
            let d = probe_audio_duration(&ffmpeg, &dst).unwrap_or(0.0);
            ((d * 1000.0).round() / 1000.0, 0, 0, 30.0, true)
        };
        let name = src
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| if kind == "audio" { "本地音乐".into() } else { "本地视频".into() });
        let item = LibraryItem {
            id,
            kind,
            name,
            file: file_name,
            source_path: canonical,
            size,
            duration,
            width,
            height,
            fps,
            has_audio,
            added_at: now_ms(),
            modified_at,
        };
        items.push(item.clone());
        save_items(&app, &items)?;
        Ok(item)
    })
    .await
    .map_err(|e| format!("加入素材库失败: {e}"))?
}

#[tauri::command]
pub async fn remove_library_item(app: AppHandle, id: String) -> Result<(), String> {
    if !valid_id(&id) {
        return Err("素材 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut items = load_items(&app)?;
        let Some(pos) = items.iter().position(|i| i.id == id) else {
            return Ok(());
        };
        let removed = items.remove(pos);
        let file = library_root(&app)?.join(&removed.file);
        if file.is_file() {
            let _ = std::fs::remove_file(file);
        }
        save_items(&app, &items)
    })
    .await
    .map_err(|e| format!("删除素材失败: {e}"))?
}

/// 用素材库中的视频直接新建工程，不重复导入原文件。
#[tauri::command]
pub async fn create_project_from_library(app: AppHandle, item_id: String) -> Result<Project, String> {
    if !valid_id(&item_id) {
        return Err("素材 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let items = load_items(&app)?;
        let item = items
            .iter()
            .find(|i| i.id == item_id)
            .ok_or_else(|| "素材库里找不到这个视频".to_string())?;
        if item.kind != "video" {
            return Err("只有视频素材可以用来新建工程".into());
        }
        let src = library_root(&app)?.join(&item.file);
        if !src.is_file() {
            return Err("素材库中的视频文件已丢失，请重新加入素材库".into());
        }
        let base = app.path().app_data_dir().map_err(|e| format!("无法定位数据目录: {e}"))?;
        let id = format!("prj_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
        let dir = base.join("projects").join(&id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建工程目录: {e}"))?;
        let ext = file_ext(&src);
        let ext = if ext.is_empty() { "mp4".to_string() } else { ext };
        let file_name = format!("source.{ext}");
        let dst = dir.join(&file_name);
        if let Err(e) = std::fs::copy(&src, &dst) {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(format!("复制视频失败: {e}"));
        }
        let ffmpeg = ffmpeg_or_err(&app)?;
        let meta = match probe_video(&ffmpeg, &dst) {
            Ok(m) => m,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(e);
            }
        };
        let duration = (meta.duration * 1000.0).round() / 1000.0;
        if meta.width == 0 || meta.height == 0 || duration <= 0.01 {
            let _ = std::fs::remove_dir_all(&dir);
            return Err("无法识别该视频的画面信息".into());
        }
        let now = now_iso();
        let asset = Asset {
            file: file_name,
            name: item.name.clone(),
            width: meta.width,
            height: meta.height,
            duration,
            fps: if meta.fps > 0.5 { meta.fps } else { 30.0 },
            has_audio: meta.has_audio,
        };
        let project = Project {
            id: id.clone(),
            name: item.name.clone(),
            created_at: now.clone(),
            updated_at: now,
            asset: asset.clone(),
            assets: vec![asset],
            clicks: vec![],
            segments: vec![Segment { id: format!("seg_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]), start: 0.0, end: duration, ..Default::default() }],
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
            let _ = std::fs::remove_dir_all(&dir);
            return Err(format!("无法保存工程: {e}"));
        }
        Ok(project)
    })
    .await
    .map_err(|e| format!("从素材库新建工程失败: {e}"))?
}

/// 把素材库里的音乐复制到当前工程并返回配乐轨道信息。
#[tauri::command]
pub async fn attach_library_music(app: AppHandle, project_id: String, item_id: String) -> Result<MusicTrack, String> {
    if !valid_id(&project_id) || !valid_id(&item_id) {
        return Err("工程或素材 ID 不合法".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let items = load_items(&app)?;
        let item = items
            .iter()
            .find(|i| i.id == item_id)
            .ok_or_else(|| "素材库里找不到这首音乐".to_string())?;
        if item.kind != "audio" {
            return Err("请选择音频素材作为配乐".into());
        }
        let src = library_root(&app)?.join(&item.file);
        if !src.is_file() {
            return Err("素材库中的音乐文件已丢失，请重新加入素材库".into());
        }
        let base = app.path().app_data_dir().map_err(|e| format!("无法定位数据目录: {e}"))?;
        let dir = base.join("projects").join(&project_id);
        if !dir.is_dir() {
            return Err("工程不存在".into());
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for ent in entries.flatten() {
                let n = ent.file_name().to_string_lossy().to_string();
                if n.starts_with("music.") {
                    let _ = std::fs::remove_file(ent.path());
                }
            }
        }
        let ext = file_ext(&src);
        let ext = if ext.is_empty() { "mp3".to_string() } else { ext };
        let file_name = format!("music.{ext}");
        std::fs::copy(&src, dir.join(&file_name)).map_err(|e| format!("复制配乐到工程失败: {e}"))?;
        Ok(MusicTrack {
            file: file_name,
            name: item.name.clone(),
            duration: item.duration,
            volume: 80.0,
            fade_in: 0.0,
            fade_out: 0.0,
            library_id: item.id.clone(),
        })
    })
    .await
    .map_err(|e| format!("添加配乐失败: {e}"))?
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("starveil_{tag}_{}_{}", std::process::id(), nonce));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn natural_cmp_orders_numbered_episodes() {
        let mut names = vec!["第10集.mp4", "第2集.mp4", "第1集.mp4", "第02集.mp4"];
        names.sort_by(|a, b| natural_cmp(*a, *b));
        assert_eq!(names, vec!["第1集.mp4", "第2集.mp4", "第02集.mp4", "第10集.mp4"]);
    }

    #[test]
    fn scan_media_folder_recurses_filters_and_sorts() {
        let root = temp_dir("folder_scan");
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::write(root.join("clip 10.mp4"), vec![0u8; 1024]).unwrap();
        std::fs::write(root.join("clip 2.mp4"), vec![0u8; 1024]).unwrap();
        std::fs::write(root.join("clip 1.mp4"), vec![0u8; 1024]).unwrap();
        std::fs::write(sub.join("clip 3.MP4"), vec![0u8; 1024]).unwrap();
        std::fs::write(root.join("note.txt"), vec![b'x'; 1024]).unwrap();
        std::fs::write(root.join("music.mp3"), vec![0u8; 1024]).unwrap();
        std::fs::write(root.join(".hidden/secret.mp4"), vec![0u8; 1024]).unwrap();

        let video = scan_media_folder_paths(&root, "video", 300).unwrap();
        assert!(!video.truncated);
        let names: Vec<String> = video
            .paths
            .iter()
            .map(|p| Path::new(p.as_str()).file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["clip 1.mp4", "clip 2.mp4", "clip 10.mp4", "clip 3.MP4"]);

        let audio = scan_media_folder_paths(&root, "audio", 300).unwrap();
        assert_eq!(audio.paths.len(), 1);
        assert!(audio.paths[0].ends_with("music.mp3"));

        let limited = scan_media_folder_paths(&root, "video", 2).unwrap();
        assert_eq!(limited.paths.len(), 2);
        assert!(limited.truncated);

        let _ = std::fs::remove_dir_all(&root);
    }
}
