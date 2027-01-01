//! 应用数据目录、工程目录与内置资源定位（原生版不再依赖 Tauri 路径解析）。

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub resource_dir: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        let data_dir = if let Ok(custom) = std::env::var("STARVEIL_DATA_DIR") {
            let p = PathBuf::from(custom);
            if !p.as_os_str().is_empty() {
                p
            } else {
                default_data_dir()
            }
        } else {
            default_data_dir()
        };
        let resource_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::fs::create_dir_all(data_dir.join("projects"));
        let _ = std::fs::create_dir_all(data_dir.join("library"));
        let _ = std::fs::create_dir_all(data_dir.join("video-previews"));
        let _ = std::fs::create_dir_all(data_dir.join("updates"));
        Self { data_dir, resource_dir }
    }

    pub fn projects_dir(&self) -> PathBuf {
        self.data_dir.join("projects")
    }

    pub fn project_dir(&self, id: &str) -> PathBuf {
        self.projects_dir().join(id)
    }

    pub fn ensure_project_dir(&self, id: &str) -> Result<PathBuf, String> {
        let dir = self.project_dir(id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建工程目录: {e}"))?;
        Ok(dir)
    }

    pub fn previews_dir(&self) -> PathBuf {
        self.data_dir.join("video-previews")
    }

    pub fn library_dir(&self) -> Result<PathBuf, String> {
        let dir = self.data_dir.join("library");
        std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建素材库目录: {e}"))?;
        Ok(dir)
    }

    pub fn updates_dir(&self) -> Result<PathBuf, String> {
        let dir = self.data_dir.join("updates");
        std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建更新目录: {e}"))?;
        Ok(dir)
    }

    /// 查找 ffmpeg：环境变量 → 程序目录 / resources → PATH。
    pub fn find_ffmpeg(&self) -> Option<PathBuf> {
        if let Ok(p) = std::env::var("STARVEIL_FFMPEG") {
            let pb = PathBuf::from(&p);
            if pb.is_file() {
                return Some(pb);
            }
        }
        let exe_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
        let mut roots: Vec<PathBuf> = vec![
            self.resource_dir.clone(),
            self.resource_dir.join("resources"),
            self.resource_dir.join("resources").join("resources"),
        ];
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                roots.push(dir.to_path_buf());
                roots.push(dir.join("resources"));
            }
        }
        for dir in roots {
            let cand = dir.join(exe_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
        if let Ok(path) = std::env::var("PATH") {
            for p in std::env::split_paths(&path) {
                let cand = p.join(exe_name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
        None
    }
}

fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("cn.wangstares.starveil");
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            return PathBuf::from(profile).join("AppData").join("Roaming").join("cn.wangstares.starveil");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("cn.wangstares.starveil");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".local").join("share").join("cn.wangstares.starveil");
        }
    }
    PathBuf::from(".starveil-data")
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn new_id(prefix: &str) -> String {
    format!("{}_{}", prefix, &uuid::Uuid::new_v4().simple().to_string()[..10])
}

pub fn read_project_from_dir(dir: &Path) -> Result<crate::model::Project, String> {
    let text = std::fs::read_to_string(dir.join("project.json"))
        .map_err(|e| format!("无法读取工程文件: {e}"))?;
    let mut project: crate::model::Project =
        serde_json::from_str(&text).map_err(|e| format!("工程文件格式有误: {e}"))?;
    project.normalize_assets();
    Ok(project)
}

pub fn write_project_to_dir(dir: &Path, mut project: crate::model::Project) -> Result<crate::model::Project, String> {
    if !valid_id(&project.id) {
        return Err("工程 ID 不合法".into());
    }
    project.normalize_assets();
    project.updated_at = crate::model::now_iso();
    std::fs::create_dir_all(dir).map_err(|e| format!("无法保存工程: {e}"))?;
    let json = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
    let target = dir.join("project.json");
    let tmp = dir.join("project.json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("无法写入工程: {e}"))?;
    if let Err(e) = std::fs::rename(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("无法写入工程: {e}"));
    }
    Ok(project)
}

/// 以 `STARVEIL_DATA_DIR` 为临时根创建隔离路径（测试用）。
pub fn paths_in(dir: &Path) -> AppPaths {
    let data_dir = dir.to_path_buf();
    let _ = std::fs::create_dir_all(data_dir.join("projects"));
    AppPaths { data_dir, resource_dir: dir.to_path_buf() }
}
