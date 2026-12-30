//! 版本更新：识别 GitHub 最新 Release、多下载源测速、从最快源下载并校验安装包。
//! 网络传输走 Windows 自带的 WinHTTP（见 winhttp.rs），版本比较 / 资源选择等纯逻辑可单元测试。

use std::cmp::Ordering;
use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};

#[cfg(windows)]
use crate::winhttp;

const REPO: &str = "wang-stares/starveil-desktop";
const LATEST_API_URL: &str = "https://api.github.com/repos/wang-stares/starveil-desktop/releases/latest";
const RELEASE_DOWNLOAD_PREFIX: &str = "https://github.com/wang-stares/starveil-desktop/releases/download/";
const PROBE_BYTES: u64 = 256 * 1024;
const MAX_SOURCES: usize = 8;

/// 内置下载源：GitHub 官方直连 + 可用性较高的公开加速镜像。
/// 实际下载前会并发测速，只从测速成功的源里按速度从高到低尝试。
const MIRRORS: &[(&str, &str, &str)] = &[
    ("github-direct", "GitHub 官方直连", ""),
    ("ghproxy-net", "ghproxy.net 镜像", "https://ghproxy.net/"),
    ("gh-proxy-com", "gh-proxy.com 镜像", "https://gh-proxy.com/"),
    ("gh-proxy-org", "gh-proxy.org 镜像", "https://gh-proxy.org/"),
    ("ghproxy-cfd", "ghproxy.cfd 镜像", "https://ghproxy.cfd/"),
];

/* ============================ 前端通信结构 ============================ */

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSource {
    pub id: String,
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAsset {
    pub name: String,
    pub size: u64,
    pub sha256: Option<String>,
    pub url: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub available: bool,
    pub release_name: String,
    pub notes: String,
    pub published_at: String,
    pub release_url: String,
    pub asset: Option<UpdateAsset>,
    pub sources: Vec<UpdateSource>,
    pub downloaded_path: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub id: String,
    pub label: String,
    pub url: String,
    pub ok: bool,
    pub latency_ms: u64,
    pub speed_bps: u64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress {
    phase: String,
    source_id: Option<String>,
    source_label: String,
    downloaded: u64,
    total: u64,
    speed_bps: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub version: String,
    pub asset_name: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub sha256: Option<String>,
    pub sources: Vec<UpdateSource>,
}

/// 下载取消标记与互斥锁，由 Tauri 托管。
#[derive(Clone)]
pub struct UpdateState {
    pub cancel: Arc<AtomicBool>,
    pub busy: Arc<AtomicBool>,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self { cancel: Arc::new(AtomicBool::new(false)), busy: Arc::new(AtomicBool::new(false)) }
    }
}

struct BusyGuard(Arc<AtomicBool>);

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.store(false, AtomicOrdering::SeqCst);
    }
}

/* ============================ 纯逻辑：版本与资源 ============================ */

#[derive(Debug, Clone, Deserialize)]
struct GhAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

/// 解析 `v1.2.3` / `1.2.3` / `1.2.3-beta.1` 这类版本号。
fn parse_semver(raw: &str) -> Option<(u64, u64, u64, Option<String>)> {
    let t = raw.trim();
    let t = t.strip_prefix('v').or_else(|| t.strip_prefix('V')).unwrap_or(t);
    let (core_part, pre_part) = match t.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (t, None),
    };
    let core = core_part.split('+').next().unwrap_or(core_part);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let pre = pre_part
        .map(|p| p.split('+').next().unwrap_or(p).to_ascii_lowercase())
        .filter(|p| !p.is_empty());
    Some((major, minor, patch, pre))
}

/// 规范化版本号（去掉前缀 v，仅保留三段核心版本号，用于展示与目录名）。
pub fn normalize_version(raw: &str) -> Option<String> {
    let (major, minor, patch, _) = parse_semver(raw)?;
    Some(format!("{major}.{minor}.{patch}"))
}

fn compare_semver(a: &(u64, u64, u64, Option<String>), b: &(u64, u64, u64, Option<String>)) -> Ordering {
    let core = (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2));
    if core != Ordering::Equal {
        return core;
    }
    match (&a.3, &b.3) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => x.cmp(y),
    }
}

/// 判断 latest 是否比 current 更新；任意一侧无法解析时返回 false。
pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(a), Some(b)) => compare_semver(&a, &b) == Ordering::Greater,
        _ => false,
    }
}

fn pick_exe_asset(assets: &[GhAsset]) -> Option<&GhAsset> {
    assets
        .iter()
        .find(|a| a.name.starts_with("StarVeil_") && a.name.ends_with("_x64-setup.exe"))
        .or_else(|| {
            assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.ends_with(".exe") && !a.browser_download_url.is_empty()
            })
        })
}

fn parse_digest(digest: Option<&str>) -> Option<String> {
    let raw = digest?.trim();
    let hex = raw
        .strip_prefix("sha256:")
        .or_else(|| raw.strip_prefix("SHA256:"))
        .unwrap_or(raw)
        .trim()
        .to_ascii_lowercase();
    if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(hex)
    } else {
        None
    }
}

/// 根据 GitHub Release 资产直链构造内置下载源列表。
pub fn build_sources(asset_url: &str) -> Result<Vec<UpdateSource>, String> {
    let url = asset_url.trim();
    if !url.starts_with("https://") {
        return Err("更新包下载地址不是 HTTPS，已拒绝".into());
    }
    let mut list = Vec::with_capacity(MIRRORS.len());
    for (id, label, prefix) in MIRRORS {
        let full = if prefix.is_empty() {
            url.to_string()
        } else {
            format!("{prefix}{url}")
        };
        list.push(UpdateSource { id: (*id).to_string(), label: (*label).to_string(), url: full });
    }
    Ok(list)
}

fn is_allowed_source_url(url: &str) -> bool {
    if !url.starts_with("https://") {
        return false;
    }
    if let Some(rest) = url.strip_prefix(RELEASE_DOWNLOAD_PREFIX) {
        return !rest.is_empty() && !rest.contains("..");
    }
    for (_, _, prefix) in MIRRORS {
        if !prefix.is_empty() {
            if let Some(rest) = url.strip_prefix(prefix) {
                if let Some(tail) = rest.strip_prefix(RELEASE_DOWNLOAD_PREFIX) {
                    return !tail.is_empty() && !tail.contains("..");
                }
            }
        }
    }
    false
}

fn is_safe_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
}

fn is_safe_asset_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 96
        && name.to_ascii_lowercase().ends_with(".exe")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
}

fn api_error_message(body: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let msg = value.get("message")?.as_str()?;
    Some(if msg.to_ascii_lowercase().contains("rate limit") {
        "GitHub 接口请求过于频繁，请稍后再试".to_string()
    } else {
        format!("GitHub 返回错误：{msg}")
    })
}

/// 解析 GitHub Release JSON，返回包含可用下载源与资源信息的 UpdateInfo。
pub fn parse_release_json(body: &[u8], current: &str) -> Result<UpdateInfo, String> {
    if let Some(err) = api_error_message(body) {
        return Err(err);
    }
    let release: GhRelease = serde_json::from_slice(body).map_err(|e| format!("解析更新信息失败：{e}"))?;
    if release.tag_name.trim().is_empty() {
        return Err("最新版本信息缺少版本号".into());
    }
    let latest_core = normalize_version(&release.tag_name).ok_or_else(|| "无法解析最新版本号".to_string())?;
    let available = is_newer_version(&release.tag_name, current);
    let asset_raw = pick_exe_asset(&release.assets);
    if available && asset_raw.is_none() {
        return Err("最新版本没有找到 Windows 安装程序".into());
    }
    let asset = asset_raw.and_then(|a| {
        if !a.browser_download_url.starts_with("https://") {
            return None;
        }
        Some(UpdateAsset {
            name: a.name.clone(),
            size: a.size,
            sha256: parse_digest(a.digest.as_deref()),
            url: a.browser_download_url.clone(),
        })
    });
    if available && asset.is_none() {
        return Err("最新版本的安装包下载地址无效".into());
    }
    let sources = match &asset {
        Some(a) => build_sources(&a.url)?,
        None => Vec::new(),
    };
    Ok(UpdateInfo {
        current_version: normalize_version(current).unwrap_or_else(|| current.to_string()),
        latest_version: latest_core,
        available,
        release_name: release.name.unwrap_or_default(),
        notes: release.body.unwrap_or_default(),
        published_at: release.published_at.unwrap_or_default(),
        release_url: release
            .html_url
            .filter(|u| u.starts_with("https://"))
            .unwrap_or_else(|| format!("https://github.com/{REPO}/releases")),
        asset,
        sources,
        downloaded_path: None,
    })
}

/* ============================ 文件路径与校验 ============================ */

fn updates_root(app: &AppHandle) -> Result<PathBuf, String> {
    let base = app.path().app_data_dir().map_err(|e| format!("无法定位数据目录：{e}"))?;
    let dir = base.join("updates");
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建更新目录：{e}"))?;
    Ok(dir)
}

fn version_dir(app: &AppHandle, version: &str) -> Result<PathBuf, String> {
    if !is_safe_token(version) {
        return Err("版本号包含非法字符".into());
    }
    let dir = updates_root(app)?.join(format!("v{version}"));
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建更新目录：{e}"))?;
    Ok(dir)
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("无法读取安装包：{e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf).map_err(|e| format!("校验安装包失败：{e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

/* ============================ Tauri 命令 ============================ */

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(move || check_update_blocking(&app))
        .await
        .map_err(|e| format!("检查更新失败：{e}"))?
}

#[tauri::command]
pub async fn probe_update_sources(app: AppHandle, sources: Vec<UpdateSource>) -> Result<Vec<ProbeResult>, String> {
    if sources.is_empty() {
        return Err("没有可测速的下载源".into());
    }
    if sources.len() > MAX_SOURCES {
        return Err("下载源数量过多".into());
    }
    for s in &sources {
        if !is_allowed_source_url(&s.url) {
            return Err("下载源地址不在允许列表内".into());
        }
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut handles = Vec::new();
        for source in sources {
            let app = app.clone();
            handles.push(std::thread::spawn(move || {
                let result = probe_source(&source);
                let _ = app.emit("update:probe", &result);
                result
            }));
        }
        let mut results: Vec<ProbeResult> = handles.into_iter().filter_map(|h| h.join().ok()).collect();
        results.sort_by(|a, b| b.ok.cmp(&a.ok).then_with(|| b.speed_bps.cmp(&a.speed_bps)));
        Ok(results)
    })
    .await
    .map_err(|e| format!("下载源测速失败：{e}"))?
}

#[tauri::command]
pub async fn download_update(
    app: AppHandle,
    state: State<'_, UpdateState>,
    req: DownloadRequest,
) -> Result<String, String> {
    validate_download_request(&req)?;
    if state.busy.swap(true, AtomicOrdering::SeqCst) {
        return Err("已有更新正在下载".into());
    }
    state.cancel.store(false, AtomicOrdering::SeqCst);
    let cancel = state.cancel.clone();
    let busy = state.busy.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = BusyGuard(busy);
        download_blocking(&app, &req, &cancel)
    })
    .await
    .map_err(|e| format!("下载任务异常：{e}"))?;
    result
}

#[tauri::command]
pub fn cancel_update_download(state: State<'_, UpdateState>) {
    state.cancel.store(true, AtomicOrdering::SeqCst);
}

#[tauri::command]
pub fn install_update(app: AppHandle, path: String) -> Result<(), String> {
    let root = updates_root(&app).map_err(|e| e.to_string())?;
    let root = fs::canonicalize(&root).map_err(|e| format!("无法定位更新目录：{e}"))?;
    let candidate = fs::canonicalize(PathBuf::from(&path)).map_err(|e| format!("安装包不存在：{e}"))?;
    if !candidate.starts_with(&root) {
        return Err("安装包路径不在更新目录内，已拒绝执行".into());
    }
    if !candidate.is_file() {
        return Err("安装包不是有效文件".into());
    }
    if !candidate
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.to_ascii_lowercase().ends_with(".exe"))
        .unwrap_or(false)
    {
        return Err("只允许运行 Windows 安装程序".into());
    }

    #[cfg(windows)]
    {
        std::process::Command::new(&candidate)
            .spawn()
            .map_err(|e| format!("启动安装程序失败：{e}"))?;
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(450));
            handle.exit(0);
        });
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, candidate);
        Err("在线更新安装仅支持 Windows 桌面端".into())
    }
}

/* ============================ 命令实现 ============================ */

fn validate_download_request(req: &DownloadRequest) -> Result<(), String> {
    if !is_safe_token(&req.version) {
        return Err("版本号格式不正确".into());
    }
    if !is_safe_asset_name(&req.asset_name) {
        return Err("安装包名称不合法".into());
    }
    if let Some(sha) = &req.sha256 {
        if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("SHA-256 校验值格式不正确".into());
        }
    }
    if req.sources.is_empty() {
        return Err("没有可用的下载源".into());
    }
    if req.sources.len() > MAX_SOURCES {
        return Err("下载源数量过多".into());
    }
    for s in &req.sources {
        if !is_allowed_source_url(&s.url) {
            return Err("下载源地址不在允许列表内".into());
        }
    }
    Ok(())
}

fn check_update_blocking(app: &AppHandle) -> Result<UpdateInfo, String> {
    #[cfg(windows)]
    {
        let headers = [
            ("Accept", "application/vnd.github+json"),
            ("X-GitHub-Api-Version", "2022-11-28"),
        ];
        let resp = winhttp::get(LATEST_API_URL, &headers, 8_000, 12_000)
            .map_err(|e| format!("无法连接 GitHub 检查更新：{e}"))?;
        let status = resp.status();
        let body = resp
            .read_all_limited(2 * 1024 * 1024)
            .map_err(|e| format!("读取更新信息失败：{e}"))?;
        if status != 200 {
            if let Some(msg) = api_error_message(&body) {
                return Err(msg);
            }
            return Err(format!("检查更新失败（HTTP {status}）"));
        }
        let mut info = parse_release_json(&body, env!("CARGO_PKG_VERSION"))?;
        if info.available {
            if let Some(asset) = &info.asset {
                if let Ok(dir) = version_dir(app, &info.latest_version) {
                    let file = dir.join(&asset.name);
                    if let Ok(meta) = fs::metadata(&file) {
                        if meta.is_file() && (asset.size == 0 || meta.len() == asset.size) {
                            info.downloaded_path = Some(file.to_string_lossy().to_string());
                        }
                    }
                }
            }
        }
        Ok(info)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("在线更新仅支持 Windows 桌面端".into())
    }
}

fn emit_progress(
    app: &AppHandle,
    phase: &str,
    source_id: Option<&str>,
    source_label: &str,
    downloaded: u64,
    total: u64,
    speed_bps: u64,
) {
    let payload = UpdateProgress {
        phase: phase.to_string(),
        source_id: source_id.map(|s| s.to_string()),
        source_label: source_label.to_string(),
        downloaded,
        total,
        speed_bps,
    };
    let _ = app.emit("update:progress", payload);
}

fn probe_source(source: &UpdateSource) -> ProbeResult {
    let base = |ok: bool, latency_ms: u64, speed_bps: u64, error: Option<String>| ProbeResult {
        id: source.id.clone(),
        label: source.label.clone(),
        url: source.url.clone(),
        ok,
        latency_ms,
        speed_bps,
        error,
    };
    #[cfg(windows)]
    {
        let start = Instant::now();
        let range = format!("bytes=0-{}", PROBE_BYTES - 1);
        let headers = [("Accept", "*/*"), ("Range", range.as_str())];
        let resp = match winhttp::get(&source.url, &headers, 4_000, 5_000) {
            Ok(r) => r,
            Err(e) => return base(false, 0, 0, Some(e)),
        };
        let status = resp.status();
        if status != 200 && status != 206 {
            return base(false, 0, 0, Some(format!("HTTP {status}")));
        }
        let latency_ms = start.elapsed().as_millis() as u64;
        let mut buf = vec![0u8; 32 * 1024];
        let mut total_read: u64 = 0;
        while total_read < PROBE_BYTES {
            let want = ((PROBE_BYTES - total_read) as usize).min(buf.len());
            match resp.read_chunk(&mut buf[..want]) {
                Ok(0) => break,
                Ok(n) => total_read += n as u64,
                Err(e) => {
                    if total_read == 0 {
                        return base(false, latency_ms, 0, Some(e));
                    }
                    break;
                }
            }
        }
        if total_read == 0 {
            return base(false, latency_ms, 0, Some("下载源未返回数据".into()));
        }
        let elapsed = start.elapsed().as_secs_f64().max(0.001);
        let speed_bps = (total_read as f64 / elapsed) as u64;
        base(true, latency_ms, speed_bps, None)
    }
    #[cfg(not(windows))]
    {
        base(false, 0, 0, Some("测速仅支持 Windows 桌面端".into()))
    }
}

fn validate_install_path_cached(req: &DownloadRequest) -> Result<String, String> {
    validate_download_request(req)?;
    Ok(normalize_version(&req.version).ok_or_else(|| "版本号格式不正确".to_string())?)
}

#[cfg(windows)]
fn download_blocking(app: &AppHandle, req: &DownloadRequest, cancel: &AtomicBool) -> Result<String, String> {
    let version = normalize_version(&req.version).ok_or_else(|| "版本号格式不正确".to_string())?;
    let _ = validate_install_path_cached(req)?;
    let dir = version_dir(app, &version)?;
    let final_path = dir.join(&req.asset_name);
    let total = req.size;

    // 之前已经完整下载过：校验后直接复用，避免重复下载。
    if let Ok(meta) = fs::metadata(&final_path) {
        if meta.is_file() && (total == 0 || meta.len() == total) {
            let digest_ok = match &req.sha256 {
                Some(expected) => sha256_file(&final_path)
                    .map(|actual| actual.eq_ignore_ascii_case(expected))
                    .unwrap_or(false),
                None => true,
            };
            if digest_ok {
                emit_progress(app, "done", None, "安装包已就绪", meta.len(), meta.len(), 0);
                return Ok(final_path.to_string_lossy().to_string());
            }
            let _ = fs::remove_file(&final_path);
        }
    }

    let part_path = dir.join(format!("{}.part", req.asset_name));
    let mut offset = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
    if total > 0 && offset > total {
        let _ = fs::remove_file(&part_path);
        offset = 0;
    }

    emit_progress(app, "downloading", None, "准备下载", offset, total, 0);

    let mut last_error = String::from("未知错误");
    let mut success = false;
    for source in &req.sources {
        if cancel.load(AtomicOrdering::SeqCst) {
            let _ = fs::remove_file(&part_path);
            return Err("已取消下载".into());
        }
        if total > 0 && offset == total {
            success = true;
            break;
        }
        emit_progress(app, "connecting", Some(&source.id), &source.label, offset, total, 0);
        match download_from_source(app, source, &part_path, offset, total, cancel) {
            Ok(done) => {
                if total > 0 && done != total {
                    if done > total {
                        let _ = fs::remove_file(&part_path);
                        offset = 0;
                    } else {
                        offset = done;
                    }
                    last_error = format!("{} 返回的文件不完整", source.label);
                    continue;
                }
                offset = done;
                success = true;
                break;
            }
            Err(err) => {
                if cancel.load(AtomicOrdering::SeqCst) || err == "已取消下载" {
                    let _ = fs::remove_file(&part_path);
                    return Err("已取消下载".into());
                }
                last_error = format!("{}：{}", source.label, err);
                offset = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
                if total > 0 && offset > total {
                    let _ = fs::remove_file(&part_path);
                    offset = 0;
                }
            }
        }
    }

    if !success {
        return Err(format!("所有下载源均下载失败（{last_error}）"));
    }

    emit_progress(app, "verifying", None, "正在校验安装包", offset, total.max(offset), 0);
    let actual_size = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
    if total > 0 && actual_size != total {
        let _ = fs::remove_file(&part_path);
        return Err(format!("安装包大小校验失败（应为 {total} 字节，实际 {actual_size} 字节）"));
    }
    if let Some(expected) = &req.sha256 {
        let actual = sha256_file(&part_path)?;
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&part_path);
            return Err("安装包 SHA-256 校验失败，已删除损坏文件".into());
        }
    }

    if final_path.exists() {
        fs::remove_file(&final_path).map_err(|e| format!("无法替换旧安装包：{e}"))?;
    }
    fs::rename(&part_path, &final_path).map_err(|e| format!("无法保存安装包：{e}"))?;
    emit_progress(app, "done", None, "安装包已就绪", actual_size, actual_size, 0);
    Ok(final_path.to_string_lossy().to_string())
}

#[cfg(not(windows))]
fn download_blocking(_app: &AppHandle, _req: &DownloadRequest, _cancel: &AtomicBool) -> Result<String, String> {
    Err("在线更新下载仅支持 Windows 桌面端".into())
}

#[cfg(windows)]
fn download_from_source(
    app: &AppHandle,
    source: &UpdateSource,
    part_path: &Path,
    start_offset: u64,
    expected_size: u64,
    cancel: &AtomicBool,
) -> Result<u64, String> {
    let mut offset = start_offset;
    let range = format!("bytes={offset}-");
    let headers = [("Accept", "*/*"), ("Range", range.as_str())];
    let resp = winhttp::get(&source.url, &headers, 10_000, 10_000).map_err(|e| e.to_string())?;
    let status = resp.status();

    let mut file = if status == 200 {
        if offset > 0 {
            offset = 0;
        }
        File::create(part_path).map_err(|e| format!("无法写入安装包：{e}"))?
    } else if status == 206 {
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .open(part_path)
            .map_err(|e| format!("无法写入安装包：{e}"))?;
        f.set_len(offset).map_err(|e| format!("无法写入安装包：{e}"))?;
        f.seek(SeekFrom::Start(offset)).map_err(|e| format!("无法写入安装包：{e}"))?;
        f
    } else if status == 416 && expected_size > 0 && offset == expected_size {
        return Ok(offset);
    } else {
        return Err(format!("HTTP {status}"));
    };

    let total = if expected_size > 0 {
        expected_size
    } else {
        resp.content_length()
            .map(|len| if status == 206 { offset + len } else { len })
            .unwrap_or(0)
    };

    let start_time = Instant::now();
    let start_bytes = offset;
    let mut last_emit = Instant::now();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        if cancel.load(AtomicOrdering::SeqCst) {
            return Err("已取消下载".into());
        }
        let n = match resp.read_chunk(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                if cancel.load(AtomicOrdering::SeqCst) {
                    return Err("已取消下载".into());
                }
                return Err(e);
            }
        };
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("写入安装包失败：{e}"))?;
        offset += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(120) {
            let elapsed = start_time.elapsed().as_secs_f64().max(0.001);
            let speed = ((offset.saturating_sub(start_bytes)) as f64 / elapsed) as u64;
            emit_progress(app, "downloading", Some(&source.id), &source.label, offset, total, speed);
            last_emit = Instant::now();
        }
    }
    let _ = file.flush();
    let elapsed = start_time.elapsed().as_secs_f64().max(0.001);
    let speed = ((offset.saturating_sub(start_bytes)) as f64 / elapsed) as u64;
    emit_progress(app, "downloading", Some(&source.id), &source.label, offset, total, speed);
    Ok(offset)
}

/* ============================ 单元测试 ============================ */

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r####"{
      "tag_name": "v0.4.0",
      "name": "星幕 v0.4.0",
      "body": "## 新功能\n- 自动更新与多源测速下载",
      "published_at": "2026-12-30T10:00:00Z",
      "html_url": "https://github.com/wang-stares/starveil-desktop/releases/tag/v0.4.0",
      "assets": [
        { "name": "StarVeil_0.4.0_x64-setup.exe", "browser_download_url": "https://github.com/wang-stares/starveil-desktop/releases/download/v0.4.0/StarVeil_0.4.0_x64-setup.exe", "size": 56000000, "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef" }
      ]
    }"####;

    #[test]
    fn parses_versions_and_compares_semver() {
        assert_eq!(normalize_version("v0.4.0"), Some("0.4.0".into()));
        assert_eq!(normalize_version(" 1.10.3-beta.2 "), Some("1.10.3".into()));
        assert_eq!(normalize_version("v1.2"), None);
        assert!(is_newer_version("v0.4.0", "0.3.2"));
        assert!(!is_newer_version("v0.3.2", "0.3.2"));
        assert!(is_newer_version("0.10.0", "0.9.9"));
        assert!(!is_newer_version("0.4.0-beta.1", "0.4.0"));
        assert!(is_newer_version("0.4.0", "0.4.0-beta.1"));
        assert!(!is_newer_version("bad", "0.3.2"));
    }

    #[test]
    fn parses_release_json_and_builds_sources() {
        let info = parse_release_json(SAMPLE.as_bytes(), "0.3.2").unwrap();
        assert!(info.available);
        assert_eq!(info.latest_version, "0.4.0");
        assert_eq!(info.release_name, "星幕 v0.4.0");
        let asset = info.asset.expect("asset");
        assert_eq!(asset.name, "StarVeil_0.4.0_x64-setup.exe");
        assert_eq!(asset.size, 56_000_000);
        assert_eq!(asset.sha256.as_deref(), Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"));
        assert_eq!(info.sources.len(), MIRRORS.len());
        assert_eq!(info.sources[0].label, "GitHub 官方直连");
        assert_eq!(info.sources[0].url, asset.url);
        assert!(info.sources[1].url.starts_with("https://ghproxy.net/https://github.com/"));
        assert!(info.sources.iter().all(|s| is_allowed_source_url(&s.url)));

        let same = parse_release_json(SAMPLE.as_bytes(), "0.4.0").unwrap();
        assert!(!same.available);
    }

    #[test]
    fn rejects_api_error_payload() {
        let body = br#"{"message":"API rate limit exceeded for 1.2.3.4"}"#;
        let err = parse_release_json(body, "0.3.2").unwrap_err();
        assert!(err.contains("频繁"));
    }

    #[test]
    fn validates_source_urls_and_names() {
        assert!(is_allowed_source_url(
            "https://github.com/wang-stares/starveil-desktop/releases/download/v0.4.0/StarVeil_0.4.0_x64-setup.exe"
        ));
        assert!(is_allowed_source_url(
            "https://ghproxy.net/https://github.com/wang-stares/starveil-desktop/releases/download/v0.4.0/StarVeil_0.4.0_x64-setup.exe"
        ));
        assert!(!is_allowed_source_url("https://evil.example.com/file.exe"));
        assert!(!is_allowed_source_url("http://github.com/wang-stares/starveil-desktop/releases/download/x.exe"));
        assert!(!is_allowed_source_url(
            "https://ghproxy.net/https://github.com/other/repo/releases/download/v1/a.exe"
        ));
        assert!(is_safe_asset_name("StarVeil_0.4.0_x64-setup.exe"));
        assert!(!is_safe_asset_name("../evil.exe"));
        assert!(!is_safe_asset_name("notes.txt"));
        assert!(is_safe_token("0.4.0"));
        assert!(!is_safe_token("../../x"));
    }

    #[test]
    fn parses_sha256_digest_variants() {
        let hex = "a".repeat(64);
        assert_eq!(parse_digest(Some(&format!("sha256:{hex}"))).as_deref(), Some(hex.as_str()));
        assert_eq!(parse_digest(Some(&hex)).as_deref(), Some(hex.as_str()));
        assert_eq!(parse_digest(Some("sha256:1234")), None);
        assert_eq!(parse_digest(None), None);
    }
}