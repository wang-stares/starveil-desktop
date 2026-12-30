use crate::exporter;
use crate::ffmpeg::{ffmpeg_or_err, ffmpeg_status, probe_video};
use crate::model::*;
use crate::recorder::{self, RecordingSession};
use crate::sources;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

pub struct AppState {
    pub cancel_export: Arc<AtomicBool>,
    pub recording: Mutex<Option<RecordingSession>>,
    pub exporting: AtomicBool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            cancel_export: Arc::new(AtomicBool::new(false)),
            recording: Mutex::new(None),
            exporting: AtomicBool::new(false),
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
                    if let Ok(proj) = serde_json::from_str::<Project>(&text) {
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
        std::fs::copy(&src, &dst).map_err(|e| format!("复制视频失败: {e}"))?;

        let meta = match probe_video(&ffmpeg, &dst) {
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
        let project = Project {
            id: id.clone(),
            name,
            created_at: now.clone(),
            updated_at: now,
            asset: Asset {
                file: file_name,
                width: meta.width,
                height: meta.height,
                duration,
                fps: if meta.fps > 0.5 { meta.fps } else { 30.0 },
                has_audio: meta.has_audio,
            },
            clicks: vec![],
            segments: vec![Segment { id: new_id("seg"), start: 0.0, end: duration, ..Default::default() }],
            captions: vec![],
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
pub async fn stop_recording(app: AppHandle) -> Result<Project, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let session = state.recording.lock().take();
        let session = session.ok_or_else(|| "当前没有进行中的录制".to_string())?;
        recorder::stop_recording(&app, session)
    })
    .await
    .map_err(|e| format!("录制收尾失败: {e}"))?
}

#[tauri::command]
pub async fn cancel_recording(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let session = state.recording.lock().take();
        if let Some(s) = session {
            recorder::cancel_recording(s);
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("取消录制失败: {e}"))?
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