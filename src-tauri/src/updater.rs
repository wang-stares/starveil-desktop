//! 版本更新：识别 GitHub 最新 Release（直连 + 加速线路兜底）、自适应分块断点续传下载并校验安装包。
//! 网络传输走 Windows 自带的 WinHTTP（见 winhttp.rs），版本比较 / 资源选择等纯逻辑可单元测试。

use std::cmp::Ordering;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};

#[cfg(windows)]
use crate::winhttp;

const REPO: &str = "wang-stares/starveil-desktop";
const LATEST_API_URL: &str = "https://api.github.com/repos/wang-stares/starveil-desktop/releases/latest";
const RELEASES_LIST_URL: &str = "https://api.github.com/repos/wang-stares/starveil-desktop/releases?per_page=30";
const RELEASE_TAG_API_PREFIX: &str = "https://api.github.com/repos/wang-stares/starveil-desktop/releases/tags/";
const CHANGELOG_RAW_URL: &str = "https://raw.githubusercontent.com/wang-stares/starveil-desktop/main/CHANGELOG.md";
const RELEASES_ATOM_URL: &str = "https://github.com/wang-stares/starveil-desktop/releases.atom";
const API_FALLBACK_PREFIXES: &[&str] = &[
    "https://gh-proxy.com/",
    "https://gh-proxy.org/",
    "https://cfgh.ikgy.top/",
];
const CDN_MIRROR_PREFIX: &str = "https://aka.doubaocdn.com/s/";
/// 开发阶段版本号硬上限：只允许 0.x，1.0.0 及以上既不会被更新器选择，也不允许发布。
pub const DEV_VERSION_MAJOR_EXCLUSIVE: u64 = 1;
const RELEASE_DOWNLOAD_PREFIX: &str = "https://github.com/wang-stares/starveil-desktop/releases/download/";
/// 每个分块 2 MiB：既能让单连接不必从头传完，也方便失败时按块续传。
const CHUNK_BYTES: u64 = 2 * 1024 * 1024;
const MAX_SOURCES: usize = 20;
const CONNECT_TIMEOUT_MS: u32 = 5_000;
const READ_TIMEOUT_MS: u32 = 8_000;
/// 更新检查有多个候选线路并发探测，单条线路没必要等太久，避免拖慢设置页显示结果。
#[cfg(windows)]
const CHECK_CONNECT_TIMEOUT_MS: u32 = 2_500;
#[cfg(windows)]
const CHECK_READ_TIMEOUT_MS: u32 = 4_000;
const SLOW_WINDOW_MS: u64 = 6_000;
const SLOW_MIN_BYTES: u64 = 128 * 1024;
const MAX_FAILURES_PER_SOURCE: u32 = 2;
/// 并行分段下载：每块 256 KiB，最多 8 条连接一起拉，按块记录完成位图用于断点续传。
/// 块越小，线路抖动时丢掉的未完成数据越少，也能让重试更快接上。
const PARALLEL_BLOCK_BYTES: u64 = 256 * 1024;
const PARALLEL_WORKERS: usize = 8;
/// 连续这么久没有任何新数据读到才判定下载失败并留给自动重试，短暂断网 / 换线期间会自动死磕恢复。
const DOWNLOAD_STALL_TIMEOUT_MS: u64 = 120_000;
const PROBE_BYTES: u64 = 128 * 1024;
const PROBE_MAX_MS: u64 = 4_500;

/// 内置下载源：GitHub 官方直连 + 实测稳定可用的公共加速线路。
/// 按顺序尝试；单条线路连接失败、返回网页、过慢或分段不连续时会自动换到下一条，
/// 已下载的 `.part` 文件保留，重试或换源后从断点继续。
const MIRRORS: &[(&str, &str, &str)] = &[
    ("github-direct", "GitHub 官方直连", ""),
    ("gh-proxy-com", "gh-proxy.com 加速线路", "https://gh-proxy.com/"),
    ("gh-proxy-org", "gh-proxy.org 加速线路", "https://gh-proxy.org/"),
    ("kdns", "kdns.fr 加速线路", "https://xsadwsd.kdns.fr/"),
    ("ednovas", "ednovas.xyz 加速线路", "https://github.ednovas.xyz/"),
    ("geekertao", "geekertao.top 加速线路", "https://gh.geekertao.top/"),
    ("acmsz", "acmsz.top 加速线路", "https://gh.acmsz.top/"),
    ("ghm-078465", "078465.xyz 加速线路", "https://ghm.078465.xyz/"),
    ("cfgh-ikgy", "cfgh.ikgy.top 加速线路", "https://cfgh.ikgy.top/"),
    ("akaere", "akaere.online 加速线路", "https://cdn.akaere.online/"),
];

fn append_cache_buster(url: &str, nonce: u128) -> String {
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}_={nonce}")
}

/// 检查更新接口的候选地址：GitHub 直连失败时改走加速线路读取同一份 Release JSON。
pub fn update_api_urls() -> Vec<String> {
    let mut urls = vec![LATEST_API_URL.to_string()];
    for prefix in API_FALLBACK_PREFIXES {
        urls.push(format!("{prefix}{LATEST_API_URL}"));
    }
    urls
}

/// 带时间戳的 latest 接口地址，避免 CDN / 加速线路 / 系统缓存返回旧版本。
pub fn latest_api_urls(nonce: u128) -> Vec<String> {
    update_api_urls().into_iter().map(|u| append_cache_buster(&u, nonce)).collect()
}

/// Release 列表接口的候选地址。列表比 `releases/latest` 更及时，也能过滤掉误发布的 1.x / 预发布版本。
pub fn release_list_api_urls(nonce: u128) -> Vec<String> {
    let base = append_cache_buster(RELEASES_LIST_URL, nonce);
    let mut urls = vec![base.clone()];
    for prefix in API_FALLBACK_PREFIXES {
        urls.push(format!("{prefix}{base}"));
    }
    urls
}

/// CHANGELOG 的候选地址（raw GitHub 直连 + 加速线路；不用 @main CDN，避免缓存滞后数小时）。
/// 它用来交叉验证接口是否返回了旧缓存：仓库里的 CHANGELOG 在每次发版时同步更新，体积只有几十 KB。
pub fn changelog_urls(nonce: u128) -> Vec<String> {
    let mut urls = vec![append_cache_buster(CHANGELOG_RAW_URL, nonce)];
    for prefix in API_FALLBACK_PREFIXES {
        urls.push(append_cache_buster(&format!("{prefix}{CHANGELOG_RAW_URL}"), nonce));
    }
    urls
}

/// Releases Atom 订阅（不经过 GitHub API，适合在 API 被限流或线路缓存滞后时交叉验证最新 tag）。
pub fn release_atom_urls(nonce: u128) -> Vec<String> {
    let mut urls = vec![append_cache_buster(RELEASES_ATOM_URL, nonce)];
    for prefix in API_FALLBACK_PREFIXES {
        urls.push(append_cache_buster(&format!("{prefix}{RELEASES_ATOM_URL}"), nonce));
    }
    urls
}

/// 指定 tag 的 Release 详情接口：新 tag 的地址从未被请求过，不会命中旧版本缓存。
pub fn release_tag_api_urls(version: &str, nonce: u128) -> Vec<String> {
    let tag = format!("v{}", version.trim().trim_start_matches('v'));
    let base = append_cache_buster(&format!("{RELEASE_TAG_API_PREFIX}{tag}"), nonce);
    let mut urls = vec![base.clone()];
    for prefix in API_FALLBACK_PREFIXES {
        urls.push(format!("{prefix}{base}"));
    }
    urls
}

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
    draft: bool,
    #[serde(default)]
    prerelease: bool,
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

/// 当前开发阶段是否允许该版本号：只允许 0.x（严格低于 1.0.0）。
pub fn is_development_version(raw: &str) -> bool {
    match parse_semver(raw) {
        Some((major, _, _, _)) => major < DEV_VERSION_MAJOR_EXCLUSIVE,
        None => false,
    }
}

/// 判断 latest 是否比 current 更新；任意一侧无法解析、或任一版本号达到 1.0.0 时返回 false。
pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(a), Some(b))
            if a.0 < DEV_VERSION_MAJOR_EXCLUSIVE && b.0 < DEV_VERSION_MAJOR_EXCLUSIVE =>
        {
            compare_semver(&a, &b) == Ordering::Greater
        }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ContentRange {
    start: u64,
    end: u64,
    total: Option<u64>,
}

/// 解析 `Content-Range: bytes 0-2097151/55694430`；`*` 总大小视为未知。
fn parse_content_range(raw: &str) -> Option<ContentRange> {
    let text = raw.trim();
    let (unit, rest) = text.split_once(' ')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (range_part, total_part) = rest.trim().split_once('/')?;
    let (start_part, end_part) = range_part.split_once('-')?;
    let start = start_part.trim().parse::<u64>().ok()?;
    let end = end_part.trim().parse::<u64>().ok()?;
    if end < start {
        return None;
    }
    if total_part.trim() == "*" {
        return Some(ContentRange { start, end, total: None });
    }
    let total = total_part.trim().parse::<u64>().ok()?;
    if total == 0 || end >= total {
        return None;
    }
    Some(ContentRange { start, end, total: Some(total) })
}

/// 加速线路被劫持或失效时可能返回 200 的 HTML 页面，绝不能当作安装包。
fn is_html_content_type(raw: Option<&str>) -> bool {
    let Some(raw) = raw else { return false };
    let lower = raw.to_ascii_lowercase();
    lower.contains("text/html") || lower.contains("application/xhtml")
}

fn has_pe_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == b'M' && bytes[1] == b'Z'
}

fn is_allowed_cdn_mirror(url: &str) -> bool {
    let Some(token) = url.strip_prefix(CDN_MIRROR_PREFIX) else { return false };
    !token.is_empty()
        && token.len() <= 64
        && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// 从 Release 正文的隐藏注释里读出发布时声明的备用镜像：
/// `<!-- starveil-mirror: https://aka.doubaocdn.com/s/xxxx -->`。
fn extract_declared_mirrors(notes: &str) -> Vec<UpdateSource> {
    const MARKER: &str = "<!-- starveil-mirror:";
    let mut out: Vec<UpdateSource> = Vec::new();
    let mut rest = notes;
    while let Some(pos) = rest.find(MARKER) {
        let after = &rest[pos + MARKER.len()..];
        let Some(end) = after.find("-->") else { break };
        let url = after[..end].trim();
        if is_allowed_cdn_mirror(url) && !out.iter().any(|s| s.url == url) {
            let (id, label) = if out.is_empty() {
                ("starveil-cdn".to_string(), "星幕 CDN 加速线路".to_string())
            } else {
                let seq = out.len() + 1;
                (format!("starveil-cdn-{seq}"), format!("星幕 CDN 加速线路 {seq}"))
            };
            out.push(UpdateSource { id, label, url: url.to_string() });
        }
        rest = &after[end + 3..];
    }
    out
}

fn is_allowed_source_url(url: &str) -> bool {
    if !url.starts_with("https://") {
        return false;
    }
    if is_allowed_cdn_mirror(url) {
        return true;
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

fn update_info_from_release(release: GhRelease, current: &str) -> Result<UpdateInfo, String> {
    if release.tag_name.trim().is_empty() {
        return Err("最新版本信息缺少版本号".into());
    }
    let parsed = parse_semver(&release.tag_name).ok_or_else(|| "无法解析最新版本号".to_string())?;
    if parsed.0 >= DEV_VERSION_MAJOR_EXCLUSIVE {
        return Err(format!(
            "版本号 {} 超过开发阶段上限，只允许低于 1.0.0 的版本",
            release.tag_name
        ));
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
    let notes = release.body.unwrap_or_default();
    let mut sources = match &asset {
        Some(a) => build_sources(&a.url)?,
        None => Vec::new(),
    };
    // 发布时在正文里声明的直达镜像（如豆包 CDN）排在内置线路之后作为兜底；
    // 所有下载仍强制校验 GitHub Release 给出的文件大小与 SHA-256。
    for mirror in extract_declared_mirrors(&notes) {
        if sources.len() >= MAX_SOURCES {
            break;
        }
        if !sources.iter().any(|s| s.url == mirror.url) {
            sources.push(mirror);
        }
    }
    Ok(UpdateInfo {
        current_version: normalize_version(current).unwrap_or_else(|| current.to_string()),
        latest_version: latest_core,
        available,
        release_name: release.name.unwrap_or_default(),
        notes,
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

/// 解析单个 GitHub Release JSON（`releases/latest`），返回包含可用下载源与资源信息的 UpdateInfo。
pub fn parse_release_json(body: &[u8], current: &str) -> Result<UpdateInfo, String> {
    if let Some(err) = api_error_message(body) {
        return Err(err);
    }
    let release: GhRelease = serde_json::from_slice(body).map_err(|e| format!("解析更新信息失败：{e}"))?;
    if release.draft || release.prerelease {
        return Err("最新版本不是正式版".into());
    }
    update_info_from_release(release, current)
}

/// 解析 GitHub Releases 列表 JSON，挑出当前最高的 0.x 正式版本。
/// 忽略 draft / 预发布 / 1.0.0 及以上的版本；比单查 `releases/latest` 更不容易受缓存延迟影响。
pub fn parse_releases_json(body: &[u8], current: &str) -> Result<UpdateInfo, String> {
    if let Some(err) = api_error_message(body) {
        return Err(err);
    }
    let releases: Vec<GhRelease> =
        serde_json::from_slice(body).map_err(|e| format!("解析版本列表失败：{e}"))?;
    let mut best: Option<((u64, u64, u64, Option<String>), GhRelease)> = None;
    for release in releases {
        if release.draft || release.prerelease {
            continue;
        }
        let Some(version) = parse_semver(&release.tag_name) else { continue };
        if version.0 >= DEV_VERSION_MAJOR_EXCLUSIVE || version.3.is_some() {
            continue;
        }
        let better = match &best {
            None => true,
            Some((best_version, _)) => compare_semver(&version, best_version) == Ordering::Greater,
        };
        if better {
            best = Some((version, release));
        }
    }
    let (_, release) = best.ok_or_else(|| "没有找到低于 1.0.0 的正式版本".to_string())?;
    update_info_from_release(release, current)
}

/// 从仓库 CHANGELOG 中读出最高的 0.x 正式版本号，用于交叉验证更新接口是否还在返回旧缓存。
pub fn parse_changelog_latest_version(text: &str) -> Option<String> {
    let mut best: Option<(u64, u64, u64, Option<String>)> = None;
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("## ") else { continue };
        let rest = rest.trim_start_matches(|c| c == 'v' || c == 'V').trim();
        let token = rest.split(|c: char| c.is_whitespace() || c == '·').next().unwrap_or("");
        let Some(version) = parse_semver(token) else { continue };
        if version.0 >= DEV_VERSION_MAJOR_EXCLUSIVE || version.3.is_some() {
            continue;
        }
        if best.as_ref().map(|b| compare_semver(&version, b) == Ordering::Greater).unwrap_or(true) {
            best = Some(version);
        }
    }
    best.map(|(major, minor, patch, _)| format!("{major}.{minor}.{patch}"))
}

/// 从 GitHub Releases Atom 订阅中读出最高的 0.x 正式 tag；不依赖 GitHub API。
pub fn parse_atom_latest_version(xml: &str) -> Option<String> {
    let marker = "/releases/tag/";
    let mut best: Option<(u64, u64, u64, Option<String>)> = None;
    for entry in xml.split("<entry").skip(1) {
        let Some(pos) = entry.find(marker) else { continue };
        let tail = &entry[pos + marker.len()..];
        let end = tail
            .find(|c: char| c == '"' || c == '\'' || c == '<' || c == '&' || c.is_whitespace())
            .unwrap_or(tail.len());
        let Some(version) = parse_semver(&tail[..end]) else { continue };
        if version.0 >= DEV_VERSION_MAJOR_EXCLUSIVE || version.3.is_some() {
            continue;
        }
        if best.as_ref().map(|b| compare_semver(&version, b) == Ordering::Greater).unwrap_or(true) {
            best = Some(version);
        }
    }
    best.map(|(major, minor, patch, _)| format!("{major}.{minor}.{patch}"))
}

/// 所有 Release JSON 接口都被限流或缓存滞后、但 CHANGELOG / Atom 已经看到新版本时，
/// 按固定发布命名规则补齐安装包地址，让界面仍能提示更新并尝试下载。
fn synthesize_update_from_version(version: &str, current: &str) -> Option<UpdateInfo> {
    let latest = normalize_version(version)?;
    if !is_newer_version(&latest, current) {
        return None;
    }
    let asset_name = format!("StarVeil_{latest}_x64-setup.exe");
    let url = format!("{RELEASE_DOWNLOAD_PREFIX}v{latest}/{asset_name}");
    let sources = build_sources(&url).ok()?;
    Some(UpdateInfo {
        current_version: normalize_version(current).unwrap_or_else(|| current.to_string()),
        latest_version: latest.clone(),
        available: true,
        release_name: format!("星幕 v{latest}"),
        notes: String::new(),
        published_at: String::new(),
        release_url: format!("https://github.com/{REPO}/releases/tag/v{latest}"),
        asset: Some(UpdateAsset {
            name: asset_name,
            size: 0,
            sha256: None,
            url,
        }),
        sources,
        downloaded_path: None,
    })
}

/// 合并多个接口的结果，保留版本号更高的那一份；同版本优先保留带可用安装包/可用更新的结果。
fn prefer_newer_info(current: Option<UpdateInfo>, candidate: UpdateInfo) -> UpdateInfo {
    let Some(cur) = current else { return candidate };
    let cur_ver = parse_semver(&cur.latest_version);
    let cand_ver = parse_semver(&candidate.latest_version);
    match (cur_ver, cand_ver) {
        (Some(a), Some(b)) => match compare_semver(&b, &a) {
            Ordering::Greater => candidate,
            Ordering::Equal => {
                if (candidate.available && !cur.available)
                    || (candidate.asset.is_some() && cur.asset.is_none())
                {
                    candidate
                } else {
                    cur
                }
            }
            Ordering::Less => cur,
        },
        _ => cur,
    }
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

#[cfg(windows)]
fn fetch_update_info(api_url: &str, current: &str, list: bool) -> Result<UpdateInfo, String> {
    let headers = [
        ("Accept", "application/vnd.github+json"),
        ("X-GitHub-Api-Version", "2022-11-28"),
        ("Cache-Control", "no-cache"),
        ("Pragma", "no-cache"),
    ];
    let resp = winhttp::get(api_url, &headers, CHECK_CONNECT_TIMEOUT_MS, CHECK_READ_TIMEOUT_MS)
        .map_err(|e| e.to_string())?;
    if is_html_content_type(resp.content_type().as_deref()) {
        return Err("线路返回了网页而不是版本信息".into());
    }
    let status = resp.status();
    let body = resp
        .read_all_limited(2 * 1024 * 1024)
        .map_err(|e| format!("读取更新信息失败：{e}"))?;
    if status != 200 {
        if let Some(msg) = api_error_message(&body) {
            return Err(msg);
        }
        return Err(format!("HTTP {status}"));
    }
    if list {
        parse_releases_json(&body, current)
    } else {
        parse_release_json(&body, current)
    }
}

/// 读取 CHANGELOG / Atom 这类小体积文本信号，不计入更新接口错误。
#[cfg(windows)]
fn fetch_signal_text(url: &str) -> Result<String, String> {
    let headers = [("Cache-Control", "no-cache"), ("Pragma", "no-cache")];
    let resp = winhttp::get(url, &headers, CHECK_CONNECT_TIMEOUT_MS, CHECK_READ_TIMEOUT_MS)
        .map_err(|e| e.to_string())?;
    if is_html_content_type(resp.content_type().as_deref()) {
        return Err("线路返回了网页而不是版本文本".into());
    }
    let status = resp.status();
    let body = resp
        .read_all_limited(2 * 1024 * 1024)
        .map_err(|e| format!("读取版本文本失败：{e}"))?;
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }
    String::from_utf8(body).map_err(|_| "版本文本不是有效的 UTF-8".to_string())
}

fn pick_latest_signal(current: Option<String>, candidate: String) -> Option<String> {
    match current {
        None => Some(candidate),
        Some(existing) => {
            if is_newer_version(&candidate, &existing) {
                Some(candidate)
            } else {
                Some(existing)
            }
        }
    }
}

/// 并发探测多条更新接口线路，在总时限内汇总结果并保留最高版本。
/// 单条线路挂起不会阻塞其它线路，也不会让设置页一直停在“正在检查更新”。
#[cfg(windows)]
fn fetch_update_candidates_parallel(
    requests: Vec<(String, bool)>,
    current: &str,
    overall_ms: u64,
) -> (Option<UpdateInfo>, String) {
    let total = requests.len();
    if total == 0 {
        return (None, "没有可用的更新接口".into());
    }
    let (tx, rx) = mpsc::channel::<Result<UpdateInfo, String>>();
    for (url, list) in requests {
        let tx = tx.clone();
        let current = current.to_string();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_update_info(&url, &current, list));
        });
    }
    drop(tx);

    let started = Instant::now();
    let overall_deadline = started + Duration::from_millis(overall_ms);
    let mut grace_deadline: Option<Instant> = None;
    let mut best: Option<UpdateInfo> = None;
    let mut last_error = String::from("检查更新超时，请检查网络后重试");
    let mut received = 0usize;
    while received < total {
        // 拿到第一条成功响应后再给其它线路 1.2 秒的汇合时间，慢线路不再拖住整轮检查。
        let deadline = match grace_deadline {
            Some(grace) if grace < overall_deadline => grace,
            _ => overall_deadline,
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match rx.recv_timeout(remaining) {
            Ok(Ok(info)) => {
                best = Some(prefer_newer_info(best, info));
                received += 1;
                if grace_deadline.is_none() {
                    grace_deadline = Some(Instant::now() + Duration::from_millis(1_200));
                }
            }
            Ok(Err(err)) => {
                last_error = err;
                received += 1;
            }
            Err(_) => break,
        }
    }
    (best, last_error)
}

/// 并发获取 CHANGELOG / Releases Atom 文本信号，在总时限内返回所有成功响应。
#[cfg(windows)]
fn fetch_signal_texts_parallel(urls: Vec<String>, overall_ms: u64) -> Vec<String> {
    let (tx, rx) = mpsc::channel::<String>();
    for url in urls {
        let tx = tx.clone();
        std::thread::spawn(move || {
            if let Ok(text) = fetch_signal_text(&url) {
                let _ = tx.send(text);
            }
        });
    }
    drop(tx);

    let started = Instant::now();
    let overall_deadline = started + Duration::from_millis(overall_ms);
    let mut grace_deadline: Option<Instant> = None;
    let mut texts = Vec::new();
    loop {
        // 收到第一份信号后再等 0.9 秒，让其它快速线路一起返回，但不被挂起的直连拖到总时限。
        let deadline = match grace_deadline {
            Some(grace) if grace < overall_deadline => grace,
            _ => overall_deadline,
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match rx.recv_timeout(remaining) {
            Ok(text) => {
                texts.push(text);
                if grace_deadline.is_none() {
                    grace_deadline = Some(Instant::now() + Duration::from_millis(900));
                }
            }
            Err(_) => break,
        }
    }
    texts
}

fn check_update_blocking(app: &AppHandle) -> Result<UpdateInfo, String> {
    #[cfg(windows)]
    {
        let current = env!("CARGO_PKG_VERSION");
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);

        // 把 Releases 列表与 latest 两条接口的所有线路一起并发探测，汇总后取最高版本：
        // 既不会只信第一条成功响应（某条加速线路可能还缓存着旧版本），也不会被慢线路拖住。
        let mut requests: Vec<(String, bool)> = release_list_api_urls(nonce)
            .into_iter()
            .map(|url| (url, true))
            .collect();
        requests.extend(latest_api_urls(nonce).into_iter().map(|url| (url, false)));
        let (mut best, mut last_error) = fetch_update_candidates_parallel(requests, current, 5_000);

        // 接口结果仍显示“已是最新”时，用两个独立于 GitHub API 的信号再核对一次：
        // 仓库 CHANGELOG（raw GitHub / jsDelivr）与 Releases Atom 订阅。
        // 任一信号看到更高版本，就按该 tag 去查详情接口（新地址不会命中旧缓存），仍失败则按发布命名补齐安装包地址。
        let reported_available = best.as_ref().map(|i| i.available).unwrap_or(false);
        if !reported_available {
            let mut signal_urls = changelog_urls(nonce);
            signal_urls.extend(release_atom_urls(nonce));
            let mut signal: Option<String> = None;
            for text in fetch_signal_texts_parallel(signal_urls, 3_000) {
                let version = if text.contains("<feed") {
                    parse_atom_latest_version(&text)
                } else {
                    parse_changelog_latest_version(&text)
                };
                if let Some(version) = version {
                    signal = pick_latest_signal(signal, version);
                }
            }
            let signal_is_newer = signal
                .as_ref()
                .map(|version| match &best {
                    Some(info) => is_newer_version(version, &info.latest_version),
                    None => is_newer_version(version, current),
                })
                .unwrap_or(false);
            if signal_is_newer {
                if let Some(version) = signal {
                    let tag_requests: Vec<(String, bool)> = release_tag_api_urls(&version, nonce)
                        .into_iter()
                        .map(|url| (url, false))
                        .collect();
                    let (candidate, _err) = fetch_update_candidates_parallel(tag_requests, current, 4_000);
                    let resolved = candidate
                        .as_ref()
                        .map(|info| info.latest_version == version)
                        .unwrap_or(false);
                    if let Some(info) = candidate {
                        best = Some(prefer_newer_info(best, info));
                    }
                    if !resolved {
                        if let Some(fallback) = synthesize_update_from_version(&version, current) {
                            best = Some(prefer_newer_info(best, fallback));
                        }
                    }
                }
            }
        }
        if best.is_none() && last_error.contains("超时") {
            last_error = "检查更新超时，请检查网络后重试".into();
        }

        let mut info = best.ok_or_else(|| format!("检查更新失败，请检查网络后重试（{last_error}）"))?;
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
    if offset == 0 || total == 0 || offset < total {
        emit_progress(app, "connecting", None, "正在连接下载线路", offset, total, 0);
    }

    let done_total = if total > 0 {
        download_parallel(app, req, &part_path, total, cancel)?
    } else {
        download_adaptive(app, req, &part_path, offset, total, cancel)?
    };
    let actual_size = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
    let expected_total = if done_total > 0 { done_total } else { total };
    if expected_total > 0 && actual_size != expected_total {
        let _ = fs::remove_file(&part_path);
        return Err(format!(
            "安装包大小校验失败（应为 {expected_total} 字节，实际 {actual_size} 字节），请重试下载"
        ));
    }

    emit_progress(app, "verifying", None, "正在校验安装包", actual_size, actual_size.max(expected_total), 0);
    if let Some(expected) = &req.sha256 {
        let actual = sha256_file(&part_path)?;
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&part_path);
            return Err("安装包 SHA-256 校验失败，已删除损坏文件，请重新下载".into());
        }
    }

    // 简单确认是 Windows 可执行文件（PE 头 MZ），拒绝把网页或其它文件当安装包运行。
    let mut magic = [0u8; 2];
    let pe_ok = File::open(&part_path)
        .and_then(|mut f| f.read(&mut magic))
        .map(|n| n == 2 && has_pe_magic(&magic))
        .unwrap_or(false);
    if !pe_ok {
        let _ = fs::remove_file(&part_path);
        return Err("安装包格式校验失败（不是有效的 Windows 安装程序），已删除损坏文件".into());
    }

    if final_path.exists() {
        fs::remove_file(&final_path).map_err(|e| format!("无法替换旧安装包：{e}"))?;
    }
    fs::rename(&part_path, &final_path).map_err(|e| format!("无法保存安装包：{e}"))?;
    let _ = fs::remove_file(mask_path_for(&part_path));
    emit_progress(app, "done", None, "安装包已就绪", actual_size, actual_size, 0);
    Ok(final_path.to_string_lossy().to_string())
}

#[cfg(not(windows))]
fn download_blocking(_app: &AppHandle, _req: &DownloadRequest, _cancel: &AtomicBool) -> Result<String, String> {
    Err("在线更新下载仅支持 Windows 桌面端".into())
}

/// 按 2 MiB 分块请求并断点续传：单条线路失败/过慢/返回网页/分段不一致时自动换源重试。
/// 每条线路最多连续失败 2 次；失败时保留 `.part`，重试时从已写入的字节数继续。
#[cfg(windows)]
fn download_adaptive(
    app: &AppHandle,
    req: &DownloadRequest,
    part_path: &Path,
    initial_offset: u64,
    initial_total: u64,
    cancel: &AtomicBool,
) -> Result<u64, String> {
    let mut total = initial_total;
    let mut offset = initial_offset;
    let mut failures = vec![0u32; req.sources.len()];
    let mut active: Option<usize> = None;
    let mut last_error = String::from("未知错误");

    if total > 0 && offset >= total {
        return Ok(offset);
    }

    loop {
        if cancel.load(AtomicOrdering::SeqCst) {
            return Err("已取消下载".into());
        }
        offset = fs::metadata(part_path).map(|m| m.len()).unwrap_or(0);
        if total > 0 && offset > total {
            let _ = fs::remove_file(part_path);
            offset = 0;
            active = None;
        }
        if total > 0 && offset >= total {
            return Ok(offset);
        }

        if active.is_none() {
            active = (0..req.sources.len()).find(|&i| failures[i] < MAX_FAILURES_PER_SOURCE);
            match active {
                Some(i) => {
                    let source = &req.sources[i];
                    emit_progress(app, "connecting", Some(&source.id), &source.label, offset, total, 0);
                }
                None => {
                    return Err(format!(
                        "所有下载线路都未能完成下载（{last_error}）。已下载的部分会保留，重试可继续。"
                    ));
                }
            }
        }
        let idx = active.unwrap_or(0);
        let source = &req.sources[idx];
        let chunk_end = if total > 0 {
            (offset + CHUNK_BYTES - 1).min(total - 1)
        } else {
            offset + CHUNK_BYTES - 1
        };

        match download_chunk(app, source, part_path, offset, chunk_end, total, cancel) {
            Ok(server_total) => {
                let new_offset = fs::metadata(part_path).map(|m| m.len()).unwrap_or(0);
                if new_offset <= offset {
                    failures[idx] += 1;
                    last_error = format!("{}：未收到新数据", source.label);
                    if failures[idx] >= MAX_FAILURES_PER_SOURCE {
                        active = None;
                    }
                    continue;
                }
                if server_total > 0 {
                    if total > 0 && server_total != total {
                        failures[idx] += 1;
                        last_error = format!("{}：返回的文件大小与发布信息不一致", source.label);
                        if failures[idx] >= MAX_FAILURES_PER_SOURCE {
                            active = None;
                        }
                        continue;
                    }
                    total = server_total;
                }
                failures[idx] = 0;
                offset = new_offset;
                if total > 0 && offset >= total {
                    return Ok(offset);
                }
            }
            Err(err) => {
                if cancel.load(AtomicOrdering::SeqCst) || err == "已取消下载" {
                    return Err("已取消下载".into());
                }
                failures[idx] += 1;
                last_error = format!("{}：{}", source.label, err);
                if failures[idx] >= MAX_FAILURES_PER_SOURCE {
                    active = None;
                }
            }
        }
    }
}

/* ============================ 并行分段下载 ============================ */

fn parallel_block_count(total: u64, block: u64) -> usize {
    if total == 0 || block == 0 {
        0
    } else {
        ((total + block - 1) / block) as usize
    }
}

/// 第 index 块在文件中的闭区间 `[start, end]`。
fn parallel_block_span(index: usize, total: u64, block: u64) -> (u64, u64) {
    let start = index as u64 * block;
    let end = ((index as u64 + 1) * block).min(total) - 1;
    (start, end)
}

/// 分块失败后的退避时间：0.25s 起步逐轮翻倍，最多 2s，给瞬时断网一点恢复时间。
fn parallel_retry_backoff_ms(round: u32) -> u64 {
    (250u64.saturating_mul(1u64 << round.min(4))).min(2_000)
}

/// 旧版 `.part` 是连续追加写的，没有位图：把已完整写好的整块标成完成，零头重新下载。
fn legacy_completed_blocks(part_len: u64, total: u64, block: u64) -> Vec<bool> {
    let count = parallel_block_count(total, block);
    let mut done = vec![false; count];
    if total > 0 && part_len >= total {
        done.fill(true);
        return done;
    }
    let full = (part_len.min(total) / block) as usize;
    for item in done.iter_mut().take(full.min(count)) {
        *item = true;
    }
    done
}

#[cfg(windows)]
fn mask_path_for(part_path: &Path) -> PathBuf {
    let mut os = part_path.as_os_str().to_os_string();
    os.push(".mask");
    PathBuf::from(os)
}

#[cfg(windows)]
struct BlockLedger {
    completed: Vec<bool>,
    mask: File,
}

/// 单条线路连错后的冷却时间：0.5s 起步逐次翻倍，最多 8s，避免一条死线路被 8 条连接反复撞，同时过几秒又会重新试用。
fn source_cooldown_ms(failures: u32) -> u64 {
    let shift = failures.saturating_sub(1).min(4);
    (500u64.saturating_mul(1u64 << shift)).min(8_000)
}

#[cfg(windows)]
struct SourceHealth {
    failures: AtomicU32,
    cooldown_until_ms: AtomicU64,
}

#[cfg(windows)]
impl SourceHealth {
    fn new() -> Self {
        Self { failures: AtomicU32::new(0), cooldown_until_ms: AtomicU64::new(0) }
    }

    fn is_ready(&self, now_ms: u64) -> bool {
        now_ms >= self.cooldown_until_ms.load(AtomicOrdering::SeqCst)
    }

    fn remaining_cooldown(&self, now_ms: u64) -> u64 {
        self.cooldown_until_ms.load(AtomicOrdering::SeqCst).saturating_sub(now_ms)
    }

    fn note_failure(&self, now_ms: u64) {
        let count = self.failures.fetch_add(1, AtomicOrdering::SeqCst).saturating_add(1);
        let until = now_ms.saturating_add(source_cooldown_ms(count));
        self.cooldown_until_ms.store(until, AtomicOrdering::SeqCst);
    }

    fn note_success(&self) {
        self.failures.store(0, AtomicOrdering::SeqCst);
        self.cooldown_until_ms.store(0, AtomicOrdering::SeqCst);
    }
}

/// 并发探测各下载源的首段速度，按从快到慢返回 source 下标；失败的源排在最后兜底。
#[cfg(windows)]
fn rank_sources_by_probe(sources: &[UpdateSource], cancel: &AtomicBool) -> Vec<usize> {
    let scored: Vec<(usize, u64)> = std::thread::scope(|scope| {
        let handles: Vec<_> = sources
            .iter()
            .enumerate()
            .map(|(i, source)| scope.spawn(move || (i, probe_source_speed(source, cancel))))
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .filter_map(|(i, speed)| speed.map(|s| (i, s)))
            .collect()
    });
    let mut scored = scored;
    scored.sort_by(|a, b| b.1.cmp(&a.1));
    let mut order: Vec<usize> = scored.into_iter().map(|(i, _)| i).collect();
    for i in 0..sources.len() {
        if !order.contains(&i) {
            order.push(i);
        }
    }
    order
}

#[cfg(windows)]
fn probe_source_speed(source: &UpdateSource, cancel: &AtomicBool) -> Option<u64> {
    let range = format!("bytes=0-{}", PROBE_BYTES - 1);
    let headers = [("Accept", "*/*"), ("Range", range.as_str())];
    let resp = winhttp::get(&source.url, &headers, 4_000, 4_000).ok()?;
    if is_html_content_type(resp.content_type().as_deref()) {
        return None;
    }
    let status = resp.status();
    // 并行下载依赖 Range 分块；不接受 206 的线路仍会排在最后，必要时由单连接兜底路径尝试。
    if status != 206 {
        return None;
    }
    let started = Instant::now();
    let mut got: u64 = 0;
    let mut buf = [0u8; 32 * 1024];
    while got < PROBE_BYTES {
        if cancel.load(AtomicOrdering::SeqCst) || started.elapsed() > Duration::from_millis(PROBE_MAX_MS) {
            break;
        }
        let want = ((PROBE_BYTES - got) as usize).min(buf.len());
        match resp.read_chunk(&mut buf[..want]) {
            Ok(0) => break,
            Ok(n) => got += n as u64,
            Err(_) => break,
        }
    }
    if got < 16 * 1024 {
        return None;
    }
    let secs = started.elapsed().as_secs_f64().max(0.001);
    Some((got as f64 / secs) as u64)
}

/// 下载一块 `[start, end]` 并直接写进 `.part` 文件的对应偏移。
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn fetch_block_range(
    source: &UpdateSource,
    start: u64,
    end: u64,
    expected_total: u64,
    file: &mut File,
    cancel: &AtomicBool,
    stop: &AtomicBool,
    clock_start: &Instant,
    activity_ms: &AtomicU64,
) -> Result<(), String> {
    let range = format!("bytes={start}-{end}");
    let headers = [("Accept", "*/*"), ("Range", range.as_str())];
    let resp = winhttp::get(&source.url, &headers, CONNECT_TIMEOUT_MS, READ_TIMEOUT_MS)
        .map_err(|e| e.to_string())?;
    if is_html_content_type(resp.content_type().as_deref()) {
        return Err("线路返回了网页而不是安装包".into());
    }
    match resp.status() {
        206 => {
            let raw = resp.content_range().ok_or_else(|| "线路未返回分段范围".to_string())?;
            let parsed = parse_content_range(&raw).ok_or_else(|| "线路返回的分段范围无效".to_string())?;
            if parsed.start != start || parsed.end != end {
                return Err("线路返回的分段范围不一致".into());
            }
            if matches!(parsed.total, Some(t) if t != expected_total) {
                return Err("线路返回的文件大小不一致".into());
            }
        }
        200 => return Err("线路不支持分段下载".into()),
        status => return Err(format!("HTTP {status}")),
    }
    let want_len = end - start + 1;
    file.seek(SeekFrom::Start(start)).map_err(|e| format!("无法写入安装包：{e}"))?;
    let mut written: u64 = 0;
    let mut buf = vec![0u8; 64 * 1024];
    while written < want_len {
        if cancel.load(AtomicOrdering::SeqCst) {
            return Err("已取消下载".into());
        }
        if stop.load(AtomicOrdering::SeqCst) {
            return Err("已停止".into());
        }
        let want = ((want_len - written) as usize).min(buf.len());
        let n = resp.read_chunk(&mut buf[..want]).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("连接提前断开".into());
        }
        file.write_all(&buf[..n]).map_err(|e| format!("写入安装包失败：{e}"))?;
        written += n as u64;
        activity_ms.store(clock_start.elapsed().as_millis() as u64, AtomicOrdering::SeqCst);
    }
    Ok(())
}

/// 并行分段下载：先并发测速选出最快的线路，再用 8 条连接同时拉不同分块。
/// 每块完成即写入 `.mask` 位图，取消、断网或进程退出后都能按块续传；
/// 单条线路失败进入短冷却后自动换线，单块暂时卡住时会在后台持续换线重试，
/// 直到恢复或连续两分钟没有任何新数据才返回错误，交给界面自动重试继续续传。
#[cfg(windows)]
fn download_parallel(
    app: &AppHandle,
    req: &DownloadRequest,
    part_path: &Path,
    total: u64,
    cancel: &AtomicBool,
) -> Result<u64, String> {
    emit_progress(app, "connecting", None, "正在测试下载线路速度", 0, total, 0);
    let mut order = rank_sources_by_probe(&req.sources, cancel);
    if cancel.load(AtomicOrdering::SeqCst) {
        return Err("已取消下载".into());
    }
    if order.is_empty() {
        order = (0..req.sources.len()).collect();
    }

    let mask_path = mask_path_for(part_path);
    let block_count = parallel_block_count(total, PARALLEL_BLOCK_BYTES);
    let part_len = fs::metadata(part_path).map(|m| m.len()).unwrap_or(0);
    let mask_len = fs::metadata(&mask_path).map(|m| m.len()).unwrap_or(0) as usize;
    let mask_exists = mask_path.exists();

    let completed = if mask_exists && mask_len == block_count && part_len == total {
        let mut raw = vec![0u8; block_count];
        let mut f = File::open(&mask_path).map_err(|e| format!("无法读取下载进度：{e}"))?;
        f.read_exact(&mut raw).map_err(|e| format!("无法读取下载进度：{e}"))?;
        raw.into_iter().map(|b| b != 0).collect::<Vec<bool>>()
    } else if !mask_exists && part_len < total {
        legacy_completed_blocks(part_len, total, PARALLEL_BLOCK_BYTES)
    } else {
        // 没有可信位图（或旧 `.part` 已被预分配成完整大小）时保守地全部重新下载，
        // 避免把占位空块误判成已完成，最后校验失败整包重来。
        vec![false; block_count]
    };

    let part_file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(part_path)
        .map_err(|e| format!("无法写入安装包：{e}"))?;
    if part_len != total {
        part_file.set_len(total).map_err(|e| format!("无法写入安装包：{e}"))?;
    }
    let mut mask_file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&mask_path)
        .map_err(|e| format!("无法保存下载进度：{e}"))?;
    let mask_bytes: Vec<u8> = completed.iter().map(|b| if *b { 1 } else { 0 }).collect();
    mask_file.set_len(0).map_err(|e| format!("无法保存下载进度：{e}"))?;
    mask_file.seek(SeekFrom::Start(0)).map_err(|e| format!("无法保存下载进度：{e}"))?;
    mask_file.write_all(&mask_bytes).map_err(|e| format!("无法保存下载进度：{e}"))?;
    let _ = mask_file.flush();

    let missing: Vec<usize> =
        completed.iter().enumerate().filter_map(|(i, b)| if *b { None } else { Some(i) }).collect();
    let initial_done: u64 = completed
        .iter()
        .enumerate()
        .filter(|(_, b)| **b)
        .map(|(i, _)| {
            let (start, end) = parallel_block_span(i, total, PARALLEL_BLOCK_BYTES);
            end - start + 1
        })
        .sum();
    if missing.is_empty() {
        emit_progress(app, "downloading", None, "安装包下载完成", total, total, 0);
        return Ok(total);
    }

    let ledger = Mutex::new(BlockLedger { completed, mask: mask_file });
    let missing_len = missing.len();
    let next = AtomicUsize::new(0);
    let done_bytes = AtomicU64::new(initial_done);
    let preferred = AtomicUsize::new(order.first().copied().unwrap_or(0));
    let failed: Mutex<Option<String>> = Mutex::new(None);
    let stop = AtomicBool::new(false);
    let health: Vec<SourceHealth> = (0..req.sources.len()).map(|_| SourceHealth::new()).collect();
    let clock_start = Instant::now();
    let activity_ms = AtomicU64::new(0);
    let workers = PARALLEL_WORKERS.min(missing_len);

    std::thread::scope(|scope| {
        let app_ref = app;
        let sources = &req.sources;
        let order_ref = &order;
        let part_path_ref = part_path;
        let ledger_ref = &ledger;
        let next_ref = &next;
        let done_ref = &done_bytes;
        let preferred_ref = &preferred;
        let failed_ref = &failed;
        let stop_ref = &stop;
        let missing_ref = &missing;
        let health_ref = &health;
        let clock_ref = &clock_start;
        let activity_ref = &activity_ms;

        scope.spawn(move || {
            let mut last_bytes = done_ref.load(AtomicOrdering::SeqCst);
            let mut last_tick = Instant::now();
            let mut smoothed: f64 = 0.0;
            loop {
                std::thread::sleep(Duration::from_millis(200));
                let now_bytes = done_ref.load(AtomicOrdering::SeqCst).min(total);
                let now = Instant::now();
                let dt = now.duration_since(last_tick).as_secs_f64().max(0.001);
                let delta = now_bytes.saturating_sub(last_bytes);
                let raw = delta as f64 / dt;
                smoothed = if smoothed <= 0.0 { raw } else { smoothed * 0.55 + raw * 0.45 };
                let now_ms = clock_ref.elapsed().as_millis() as u64;
                let stalled = now_ms
                    .saturating_sub(activity_ref.load(AtomicOrdering::SeqCst))
                    > 5_000;
                let (label, speed) = if stalled {
                    ("网络波动，正在自动换线重试（进度已保留）".to_string(), 0)
                } else {
                    (
                        format!("{} · 并行加速", sources[preferred_ref.load(AtomicOrdering::SeqCst)].label),
                        smoothed.max(0.0) as u64,
                    )
                };
                emit_progress(app_ref, "downloading", None, &label, now_bytes, total, speed);
                last_bytes = now_bytes;
                last_tick = now;
                if stop_ref.load(AtomicOrdering::SeqCst)
                    || cancel.load(AtomicOrdering::SeqCst)
                    || now_bytes >= total
                {
                    break;
                }
            }
        });

        for worker_id in 0..workers {
            scope.spawn(move || {
                let mut file = match OpenOptions::new().read(true).write(true).open(part_path_ref) {
                    Ok(f) => f,
                    Err(e) => {
                        let mut slot = failed_ref.lock().unwrap();
                        if slot.is_none() {
                            *slot = Some(format!("无法打开安装包：{e}"));
                        }
                        stop_ref.store(true, AtomicOrdering::SeqCst);
                        return;
                    }
                };
                loop {
                    if cancel.load(AtomicOrdering::SeqCst) || stop_ref.load(AtomicOrdering::SeqCst) {
                        break;
                    }
                    let pos = next_ref.fetch_add(1, AtomicOrdering::SeqCst);
                    if pos >= missing_ref.len() {
                        break;
                    }
                    let block_index = missing_ref[pos];
                    let (start, end) = parallel_block_span(block_index, total, PARALLEL_BLOCK_BYTES);
                    let mut block_ok = false;
                    let mut last_error = String::new();
                    let mut attempts: u32 = 0;
                    loop {
                        if cancel.load(AtomicOrdering::SeqCst) || stop_ref.load(AtomicOrdering::SeqCst) {
                            break;
                        }
                        let now_ms = clock_ref.elapsed().as_millis() as u64;
                        let idle_ms = now_ms.saturating_sub(activity_ref.load(AtomicOrdering::SeqCst));
                        if idle_ms > DOWNLOAD_STALL_TIMEOUT_MS {
                            let mut slot = failed_ref.lock().unwrap();
                            if slot.is_none() {
                                let detail = if last_error.is_empty() {
                                    "网络连接中断".to_string()
                                } else {
                                    last_error.clone()
                                };
                                *slot = Some(format!(
                                    "网络暂时不可用（{detail}）。已保留下载进度，稍后会自动继续重试。"
                                ));
                            }
                            stop_ref.store(true, AtomicOrdering::SeqCst);
                            break;
                        }
                        // 本轮只尝试不在冷却期的线路；全部都在冷却时等最快恢复的那条，避免空转撞死线路。
                        let mut local_order: Vec<usize> = order_ref
                            .iter()
                            .copied()
                            .filter(|si| health_ref[*si].is_ready(now_ms))
                            .collect();
                        if local_order.is_empty() {
                            let wait_ms = health_ref
                                .iter()
                                .map(|h| h.remaining_cooldown(now_ms))
                                .min()
                                .unwrap_or(100)
                                .clamp(50, 400);
                            let deadline = Instant::now() + Duration::from_millis(wait_ms);
                            while Instant::now() < deadline
                                && !cancel.load(AtomicOrdering::SeqCst)
                                && !stop_ref.load(AtomicOrdering::SeqCst)
                            {
                                std::thread::sleep(Duration::from_millis(25));
                            }
                            continue;
                        }
                        let best = preferred_ref.load(AtomicOrdering::SeqCst);
                        let candidates = local_order.len();
                        if let Some(idx) = local_order.iter().position(|s| *s == best) {
                            local_order.rotate_left(idx);
                        } else if attempts == 0 && candidates > 1 {
                            // 首选线路正被其它连接使用时，从下一条可用线路开始分担。
                            local_order.rotate_left(worker_id % candidates);
                        }
                        for si_pos in 0..local_order.len() {
                            if cancel.load(AtomicOrdering::SeqCst) || stop_ref.load(AtomicOrdering::SeqCst) {
                                break;
                            }
                            let si = local_order[si_pos];
                            let source = &sources[si];
                            match fetch_block_range(
                                source,
                                start,
                                end,
                                total,
                                &mut file,
                                cancel,
                                stop_ref,
                                clock_ref,
                                activity_ref,
                            ) {
                                Ok(()) => {
                                    health_ref[si].note_success();
                                    {
                                        let mut led = ledger_ref.lock().unwrap();
                                        if !led.completed[block_index] {
                                            led.completed[block_index] = true;
                                            if led.mask.seek(SeekFrom::Start(block_index as u64)).is_ok()
                                                && led.mask.write_all(&[1]).is_ok()
                                            {
                                                let _ = led.mask.flush();
                                            }
                                            done_ref.fetch_add(end - start + 1, AtomicOrdering::SeqCst);
                                        }
                                    }
                                    preferred_ref.store(si, AtomicOrdering::SeqCst);
                                    activity_ref
                                        .store(clock_ref.elapsed().as_millis() as u64, AtomicOrdering::SeqCst);
                                    block_ok = true;
                                    break;
                                }
                                Err(err) => {
                                    if cancel.load(AtomicOrdering::SeqCst) || stop_ref.load(AtomicOrdering::SeqCst) {
                                        break;
                                    }
                                    let failed_at = clock_ref.elapsed().as_millis() as u64;
                                    health_ref[si].note_failure(failed_at);
                                    last_error = format!("{}：{}", source.label, err);
                                    if preferred_ref.load(AtomicOrdering::SeqCst) == si {
                                        let next_pref = order_ref
                                            .iter()
                                            .copied()
                                            .find(|other| {
                                                *other != si && health_ref[*other].is_ready(failed_at)
                                            })
                                            .unwrap_or(si);
                                        preferred_ref.store(next_pref, AtomicOrdering::SeqCst);
                                    }
                                }
                            }
                        }
                        if block_ok
                            || cancel.load(AtomicOrdering::SeqCst)
                            || stop_ref.load(AtomicOrdering::SeqCst)
                        {
                            break;
                        }
                        attempts = attempts.saturating_add(1);
                        let backoff = parallel_retry_backoff_ms(attempts.saturating_sub(1)).min(1_500);
                        let deadline = Instant::now() + Duration::from_millis(backoff);
                        while Instant::now() < deadline
                            && !cancel.load(AtomicOrdering::SeqCst)
                            && !stop_ref.load(AtomicOrdering::SeqCst)
                        {
                            std::thread::sleep(Duration::from_millis(25));
                        }
                    }
                    if !block_ok {
                        break;
                    }
                }
            });
        }
    });

    if cancel.load(AtomicOrdering::SeqCst) {
        return Err("已取消下载".into());
    }
    if let Some(err) = failed.into_inner().unwrap_or(None) {
        return Err(err);
    }
    let done = done_bytes.load(AtomicOrdering::SeqCst);
    if done < total {
        return Err(format!(
            "下载暂停（{done}/{total} 字节）。已下载的部分会保留，稍后会自动继续。"
        ));
    }
    emit_progress(app, "downloading", None, "安装包下载完成", total, total, 0);
    Ok(total)
}

/// 请求一个 Range 分块并写入 `.part` 文件。
/// 返回服务器给出的文件总大小（未知时返回 0）；失败时已写入的字节保留供续传。
#[cfg(windows)]
fn download_chunk(
    app: &AppHandle,
    source: &UpdateSource,
    part_path: &Path,
    start: u64,
    chunk_end: u64,
    expected_total: u64,
    cancel: &AtomicBool,
) -> Result<u64, String> {
    let range = format!("bytes={start}-{chunk_end}");
    let headers = [("Accept", "*/*"), ("Range", range.as_str())];
    let resp = winhttp::get(&source.url, &headers, CONNECT_TIMEOUT_MS, READ_TIMEOUT_MS)
        .map_err(|e| e.to_string())?;

    if is_html_content_type(resp.content_type().as_deref()) {
        return Err("线路返回了网页而不是安装包".into());
    }

    let status = resp.status();
    let mut full_stream = false;
    let (mut file, total_hint) = if status == 200 {
        if start > 0 {
            return Err("线路不支持断点续传".into());
        }
        // 有些线路不支持 Range，但对第一个请求会直接返回完整文件；单连接兜底路径可以一次读完。
        full_stream = true;
        let hint = if expected_total > 0 {
            expected_total
        } else {
            resp.content_length().unwrap_or(0)
        };
        let file = File::create(part_path).map_err(|e| format!("无法写入安装包：{e}"))?;
        (file, hint)
    } else if status == 206 {
        let range_raw = resp.content_range().ok_or_else(|| "线路未返回分段范围".to_string())?;
        let parsed = parse_content_range(&range_raw).ok_or_else(|| "线路返回的分段范围无效".to_string())?;
        if parsed.start != start {
            return Err("线路返回的分段起点不一致".into());
        }
        if parsed.end < parsed.start || parsed.end > chunk_end {
            return Err("线路返回的分段范围超出请求".into());
        }
        if expected_total > 0 && matches!(parsed.total, Some(t) if t != expected_total) {
            return Err("线路返回的文件大小不一致".into());
        }
        let hint = if expected_total > 0 {
            expected_total
        } else {
            parsed.total.unwrap_or(0)
        };
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .open(part_path)
            .map_err(|e| format!("无法写入安装包：{e}"))?;
        file.set_len(start).map_err(|e| format!("无法写入安装包：{e}"))?;
        file.seek(SeekFrom::Start(start)).map_err(|e| format!("无法写入安装包：{e}"))?;
        (file, hint)
    } else if status == 416 && expected_total > 0 && start == expected_total {
        return Ok(expected_total);
    } else {
        return Err(format!("HTTP {status}"));
    };

    let limit = if full_stream {
        if total_hint > 0 { total_hint } else { u64::MAX / 4 }
    } else {
        (chunk_end - start + 1).min(CHUNK_BYTES)
    };
    let display_total = expected_total.max(total_hint);
    let start_time = Instant::now();
    let mut last_emit = Instant::now();
    let mut written: u64 = 0;
    let mut buf = vec![0u8; 64 * 1024];

    while written < limit {
        if cancel.load(AtomicOrdering::SeqCst) {
            return Err("已取消下载".into());
        }
        let want = ((limit - written) as usize).min(buf.len());
        let n = match resp.read_chunk(&mut buf[..want]) {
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
        written += n as u64;

        let elapsed = start_time.elapsed();
        if limit > SLOW_MIN_BYTES
            && elapsed >= Duration::from_millis(SLOW_WINDOW_MS)
            && written < SLOW_MIN_BYTES
        {
            return Err("下载速度过慢".into());
        }
        if last_emit.elapsed() >= Duration::from_millis(120) {
            let speed = (written as f64 / elapsed.as_secs_f64().max(0.001)) as u64;
            emit_progress(
                app,
                "downloading",
                Some(&source.id),
                &source.label,
                start + written,
                display_total,
                speed,
            );
            last_emit = Instant::now();
        }
    }
    let _ = file.flush();
    let elapsed = start_time.elapsed().as_secs_f64().max(0.001);
    let speed = (written as f64 / elapsed) as u64;
    emit_progress(
        app,
        "downloading",
        Some(&source.id),
        &source.label,
        start + written,
        display_total,
        speed,
    );

    let known_total = if expected_total > 0 { expected_total.max(total_hint) } else { total_hint };
    if full_stream {
        let completed = start + written;
        if known_total > 0 && completed < known_total {
            return Err("连接提前断开".into());
        }
        let final_total = if known_total > 0 { known_total } else { completed };
        emit_progress(app, "downloading", Some(&source.id), &source.label, final_total, final_total, speed);
        return Ok(final_total);
    }
    if written < limit && (known_total == 0 || start + written < known_total) {
        return Err("连接提前断开".into());
    }
    Ok(total_hint.max(expected_total))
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
        assert!(is_newer_version("v0.10.4", "0.10.3"));
        assert!(is_newer_version("v0.10.3", "0.10.2"));
        // 开发阶段：1.0.0 及以上不允许参与更新比较
        assert!(!is_newer_version("v1.0.0", "0.10.3"));
        assert!(!is_newer_version("v1.2.0", "0.10.3"));
        assert!(is_development_version("v0.99.99"));
        assert!(!is_development_version("v1.0.0"));
        assert!(is_development_version(env!("CARGO_PKG_VERSION")));
    }

    fn list_item(tag: &str, draft: bool, prerelease: bool, with_asset: bool) -> String {
        let asset = if with_asset {
            format!(r#", "assets": [{{ "name": "StarVeil_{}_x64-setup.exe", "browser_download_url": "https://github.com/wang-stares/starveil-desktop/releases/download/{tag}/StarVeil_{}_x64-setup.exe", "size": 56000000, "digest": "sha256:{}" }}]"#, tag.trim_start_matches('v'), tag.trim_start_matches('v'), "a".repeat(64))
        } else {
            String::new()
        };
        format!(r#"{{ "tag_name": "{tag}", "name": "星幕 {tag}", "body": "notes", "published_at": "2026-12-31T00:00:00Z", "html_url": "https://github.com/wang-stares/starveil-desktop/releases/tag/{tag}", "draft": {draft}, "prerelease": {prerelease}{asset} }}"#)
    }

    #[test]
    fn parses_release_list_and_skips_unsupported_versions() {
        let body = format!(
            "[{}, {}, {}, {}, {}, {}]",
            list_item("v1.2.0", false, false, true),
            list_item("v1.0.0", false, false, true),
            list_item("v0.12.0-beta.1", false, true, true),
            list_item("v0.11.0", true, false, true),
            list_item("v0.10.5-beta.1", false, false, true),
            list_item("v0.10.4", false, false, true),
        );
        let info = parse_releases_json(body.as_bytes(), "0.10.3").unwrap();
        assert!(info.available);
        assert_eq!(info.latest_version, "0.10.4");
        assert_eq!(info.asset.expect("asset").name, "StarVeil_0.10.4_x64-setup.exe");

        let same = parse_releases_json(body.as_bytes(), "0.10.4").unwrap();
        assert!(!same.available);
        assert_eq!(same.latest_version, "0.10.4");

        let big = SAMPLE.replace("v0.4.0", "v1.0.0");
        let err = parse_release_json(big.as_bytes(), "0.10.3").unwrap_err();
        assert!(err.contains("1.0.0"), "unexpected error: {err}");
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
        assert!(info.sources[1].url.starts_with("https://gh-proxy.com/https://github.com/"));
        assert!(info.sources.iter().all(|s| is_allowed_source_url(&s.url)));
        assert!(info.sources.iter().all(|s| !s.url.contains("ghproxy.cfd")));
        assert!(info.sources.iter().all(|s| s.label != "ghproxy.cfd 镜像"));
        assert!(info.sources.iter().all(|s| !s.url.contains("ghproxy.net")));
        assert!(info.sources.iter().all(|s| !s.url.contains("fastgit.cc")));
        assert!(info.sources.iter().any(|s| s.url.starts_with("https://gh.geekertao.top/")));

        let same = parse_release_json(SAMPLE.as_bytes(), "0.4.0").unwrap();
        assert!(!same.available);
    }

    #[test]
    fn extracts_declared_cdn_mirror_from_release_body() {
        let body = SAMPLE.replace(
            r"## 新功能\n- 自动更新与多源测速下载",
            r"更新说明\n\n<!-- starveil-mirror: https://aka.doubaocdn.com/s/AbCd_123-x -->",
        );
        let info = parse_release_json(body.as_bytes(), "0.3.2").unwrap();
        let cdn: Vec<_> = info.sources.iter().filter(|s| s.id == "starveil-cdn").collect();
        assert_eq!(cdn.len(), 1);
        assert_eq!(cdn[0].url, "https://aka.doubaocdn.com/s/AbCd_123-x");
        assert!(cdn[0].label.contains("CDN"));
        assert!(is_allowed_source_url(&cdn[0].url));
        assert!(info.sources.iter().all(|s| is_allowed_source_url(&s.url)));

        let bad = SAMPLE.replace(
            r"## 新功能\n- 自动更新与多源测速下载",
            r"更新说明\n\n<!-- starveil-mirror: https://evil.example.com/s/token -->",
        );
        let info = parse_release_json(bad.as_bytes(), "0.3.2").unwrap();
        assert!(info.sources.iter().all(|s| s.id != "starveil-cdn"));
    }

    #[test]
    fn extracts_multiple_declared_cdn_mirrors() {
        let body = SAMPLE.replace(
            r"## 新功能\n- 自动更新与多源测速下载",
            r"更新说明\n\n<!-- starveil-mirror: https://aka.doubaocdn.com/s/first-link -->\n<!-- starveil-mirror: https://aka.doubaocdn.com/s/second-link -->\n<!-- starveil-mirror: https://aka.doubaocdn.com/s/first-link -->",
        );
        let info = parse_release_json(body.as_bytes(), "0.3.2").unwrap();
        let cdn: Vec<_> = info.sources.iter().filter(|s| s.id.starts_with("starveil-cdn")).collect();
        assert_eq!(cdn.len(), 2);
        assert_eq!(cdn[0].id, "starveil-cdn");
        assert_eq!(cdn[1].id, "starveil-cdn-2");
        assert_eq!(cdn[0].url, "https://aka.doubaocdn.com/s/first-link");
        assert_eq!(cdn[1].url, "https://aka.doubaocdn.com/s/second-link");
        assert!(cdn[1].label.contains("2"));
        assert!(info.sources.iter().all(|s| is_allowed_source_url(&s.url)));
        assert!(info.sources.len() <= MAX_SOURCES);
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
            "https://gh-proxy.com/https://github.com/wang-stares/starveil-desktop/releases/download/v0.4.0/StarVeil_0.4.0_x64-setup.exe"
        ));
        assert!(!is_allowed_source_url(
            "https://fastgit.cc/https://github.com/wang-stares/starveil-desktop/releases/download/v0.4.0/StarVeil_0.4.0_x64-setup.exe"
        ));
        for prefix in [
            "https://gh.geekertao.top/",
            "https://gh.acmsz.top/",
            "https://ghm.078465.xyz/",
            "https://cfgh.ikgy.top/",
            "https://cdn.akaere.online/",
        ] {
            let url = format!(
                "{prefix}https://github.com/wang-stares/starveil-desktop/releases/download/v0.4.0/StarVeil_0.4.0_x64-setup.exe"
            );
            assert!(is_allowed_source_url(&url), "should allow {url}");
        }
        assert!(is_allowed_source_url("https://aka.doubaocdn.com/s/AbCd_123-x"));
        assert!(!is_allowed_source_url("https://aka.doubaocdn.com/s/../evil"));
        assert!(!is_allowed_source_url("https://aka.doubaocdn.com/other/abc"));
        assert!(!is_allowed_source_url("http://aka.doubaocdn.com/s/abc"));
        assert!(!is_allowed_source_url(
            "https://ghproxy.cfd/https://github.com/wang-stares/starveil-desktop/releases/download/v0.4.0/StarVeil_0.4.0_x64-setup.exe"
        ));
        assert!(!is_allowed_source_url("https://evil.example.com/file.exe"));
        assert!(!is_allowed_source_url("http://github.com/wang-stares/starveil-desktop/releases/download/x.exe"));
        assert!(!is_allowed_source_url(
            "https://gh.geekertao.top/https://github.com/other/repo/releases/download/v1/a.exe"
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
    #[test]
    fn builds_fallback_api_urls() {
        let urls = update_api_urls();
        assert_eq!(urls.len(), API_FALLBACK_PREFIXES.len() + 1);
        assert!(urls[0].starts_with("https://api.github.com/"));
        assert!(urls[1].starts_with("https://gh-proxy.com/https://api.github.com/"));
        assert!(urls[2].starts_with("https://gh-proxy.org/https://api.github.com/"));
        assert!(urls[3].starts_with("https://cfgh.ikgy.top/https://api.github.com/"));

        let list = release_list_api_urls(12345);
        assert_eq!(list.len(), API_FALLBACK_PREFIXES.len() + 1);
        assert!(list[0].contains("/releases?per_page=30&_=12345"));
        assert!(list[1].starts_with("https://gh-proxy.com/https://api.github.com/"));
        assert!(list[2].starts_with("https://gh-proxy.org/https://api.github.com/"));

        let latest = latest_api_urls(12345);
        assert_eq!(latest.len(), API_FALLBACK_PREFIXES.len() + 1);
        assert!(latest.iter().all(|u| u.ends_with("/releases/latest?_=12345")));
    }

    #[test]
    fn parses_changelog_and_atom_signal_versions() {
        let changelog = "# 更新公告\n\n## v0.21.4 · 修复更新检查\n\n### 修复\n\n- **说明：** 内容\n\n## v0.21.3 · 旧版本\n\n## v1.0.0 · 不允许\n\n## v0.22.0-beta.1 · 预发布\n";
        assert_eq!(parse_changelog_latest_version(changelog).as_deref(), Some("0.21.4"));
        assert_eq!(parse_changelog_latest_version("# 没有版本标题\n"), None);

        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom">
          <entry><id>tag:github.com,2008:Repository/1/v0.21.5-beta.1</id><link rel="alternate" href="https://github.com/wang-stares/starveil-desktop/releases/tag/v0.21.5-beta.1"/></entry>
          <entry><id>tag:github.com,2008:Repository/1/v0.21.4</id><link rel="alternate" href="https://github.com/wang-stares/starveil-desktop/releases/tag/v0.21.4"/></entry>
          <entry><id>tag:github.com,2008:Repository/1/v0.21.3</id><link rel="alternate" href="https://github.com/wang-stares/starveil-desktop/releases/tag/v0.21.3"/></entry>
        </feed>"#;
        assert_eq!(parse_atom_latest_version(atom).as_deref(), Some("0.21.4"));
        assert_eq!(parse_atom_latest_version("<feed></feed>"), None);

        assert_eq!(pick_latest_signal(Some("0.21.3".into()), "0.21.4".into()), Some("0.21.4".into()));
        assert_eq!(pick_latest_signal(Some("0.21.4".into()), "0.21.3".into()), Some("0.21.4".into()));
    }

    #[test]
    fn synthesizes_update_when_api_cache_is_lagging() {
        let info = synthesize_update_from_version("0.21.4", "0.21.3").expect("fallback info");
        assert!(info.available);
        assert_eq!(info.latest_version, "0.21.4");
        let asset = info.asset.expect("asset");
        assert_eq!(asset.name, "StarVeil_0.21.4_x64-setup.exe");
        assert_eq!(asset.size, 0);
        assert_eq!(asset.sha256, None);
        assert!(asset.url.ends_with("/v0.21.4/StarVeil_0.21.4_x64-setup.exe"));
        assert_eq!(info.sources.len(), MIRRORS.len());
        assert!(info.sources.iter().all(|s| is_allowed_source_url(&s.url)));
        assert!(synthesize_update_from_version("0.21.3", "0.21.3").is_none());
        assert!(synthesize_update_from_version("0.21.2", "0.21.3").is_none());
    }

    #[test]
    fn builds_tag_and_signal_urls() {
        let tags = release_tag_api_urls("0.21.4", 999);
        assert_eq!(tags.len(), API_FALLBACK_PREFIXES.len() + 1);
        assert!(tags[0].starts_with("https://api.github.com/repos/wang-stares/starveil-desktop/releases/tags/v0.21.4?_=999"));
        assert!(tags[1].starts_with("https://gh-proxy.com/https://api.github.com/"));
        let changelog = changelog_urls(999);
        assert_eq!(changelog.len(), API_FALLBACK_PREFIXES.len() + 1);
        assert!(changelog[0].starts_with("https://raw.githubusercontent.com/wang-stares/starveil-desktop/main/CHANGELOG.md?_=999"));
        assert!(changelog[1].starts_with("https://gh-proxy.com/https://raw.githubusercontent.com/"));
        assert!(changelog.iter().all(|u| !u.contains("jsdelivr")));
        let atom = release_atom_urls(999);
        assert!(atom[0].starts_with("https://github.com/wang-stares/starveil-desktop/releases.atom?_=999"));
    }

    #[test]
    fn parses_content_range_and_rejects_html() {
        let range = parse_content_range("bytes 2097152-4194303/55694430").expect("range");
        assert_eq!(range.start, 2_097_152);
        assert_eq!(range.end, 4_194_303);
        assert_eq!(range.total, Some(55_694_430));
        assert_eq!(parse_content_range("bytes 0-100/*").and_then(|r| r.total), None);
        assert!(parse_content_range("bytes 100-50/1000").is_none());
        assert!(parse_content_range("bytes 0-1000/1000").is_none());
        assert!(parse_content_range("garbage").is_none());
        assert!(is_html_content_type(Some("text/html; charset=utf-8")));
        assert!(is_html_content_type(Some("application/xhtml+xml")));
        assert!(!is_html_content_type(Some("application/octet-stream")));
        assert!(!is_html_content_type(None));
        assert!(has_pe_magic(b"MZ\x90\x00"));
        assert!(!has_pe_magic(b"<html>"));
        assert!(!has_pe_magic(b"M"));
    }

    #[test]
    fn computes_parallel_block_layout() {
        assert_eq!(parallel_block_count(0, 512), 0);
        assert_eq!(parallel_block_count(512, 512), 1);
        assert_eq!(parallel_block_count(513, 512), 2);
        assert_eq!(parallel_block_span(0, 1000, 512), (0, 511));
        assert_eq!(parallel_block_span(1, 1000, 512), (512, 999));
        assert_eq!(parallel_retry_backoff_ms(0), 250);
        assert_eq!(parallel_retry_backoff_ms(1), 500);
        assert_eq!(parallel_retry_backoff_ms(2), 1_000);
        assert_eq!(parallel_retry_backoff_ms(3), 2_000);
        assert_eq!(parallel_retry_backoff_ms(9), 2_000);
        assert_eq!(source_cooldown_ms(1), 500);
        assert_eq!(source_cooldown_ms(2), 1_000);
        assert_eq!(source_cooldown_ms(3), 2_000);
        assert_eq!(source_cooldown_ms(4), 4_000);
        assert_eq!(source_cooldown_ms(5), 8_000);
        assert_eq!(source_cooldown_ms(20), 8_000);
    }

    #[test]
    fn migrates_legacy_part_to_block_mask() {
        let done = legacy_completed_blocks(1024 * 1024 + 300, 3 * 1024 * 1024, 512 * 1024);
        assert_eq!(done, vec![true, true, false, false, false, false]);
        let full = legacy_completed_blocks(3 * 1024 * 1024, 3 * 1024 * 1024, 512 * 1024);
        assert!(full.iter().all(|b| *b));
    }
}