use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}
fn default_button() -> String {
    "left".into()
}
fn default_ratio() -> String {
    "16:9".into()
}
fn default_bg_name() -> String {
    "午夜星河".into()
}
fn default_bg_from() -> String {
    "#221742".into()
}
fn default_bg_to() -> String {
    "#07060F".into()
}
fn default_bg_angle() -> f64 {
    160.0
}
fn default_padding() -> f64 {
    3.2
}
fn default_radius() -> f64 {
    2.2
}
fn default_shadow() -> f64 {
    45.0
}
fn default_caption_size() -> f64 {
    4.4
}
fn default_caption_bg() -> f64 {
    73.0
}
fn default_caption_bottom() -> f64 {
    88.5
}
fn default_caption_color() -> String {
    "#FFFFFF".into()
}
fn default_zoom_mode() -> String {
    "classic".into()
}
fn default_zoom_scale() -> f64 {
    1.9
}
fn default_zoom_dwell() -> f64 {
    2.4
}
fn default_easing() -> String {
    "silky".into()
}
fn default_frame() -> String {
    "none".into()
}
fn default_codec() -> String {
    "h264".into()
}
fn default_title_x() -> f64 {
    50.0
}
fn default_title_y() -> f64 {
    40.0
}
fn default_title_size() -> f64 {
    6.0
}
fn default_title_color() -> String {
    "#FFFFFF".into()
}
fn default_title_bg_color() -> String {
    "#0B1220".into()
}
fn default_title_align() -> String {
    "center".into()
}
fn default_title_enter() -> String {
    "rise".into()
}
fn default_title_exit() -> String {
    "fade".into()
}
fn default_title_anim_duration() -> f64 {
    0.45
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickEvent {
    pub id: String,
    pub t: f64,
    pub x: f64,
    pub y: f64,
    #[serde(default = "default_button")]
    pub button: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 所属原始视频素材下标；旧工程缺省为 0。
    #[serde(default)]
    pub asset_index: usize,
}

fn default_speed() -> f64 {
    1.0
}
fn default_anim_duration() -> f64 {
    0.5
}
fn default_transition_type() -> String {
    "none".into()
}
fn default_original_volume() -> f64 {
    100.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CropRect {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default = "default_speed")]
    pub w: f64,
    #[serde(default = "default_speed")]
    pub h: f64,
}

impl Default for CropRect {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipAnimation {
    #[serde(default = "default_transition_type")]
    pub r#type: String,
    #[serde(default = "default_anim_duration")]
    pub duration: f64,
}

impl Default for ClipAnimation {
    fn default() -> Self {
        Self { r#type: "none".into(), duration: default_anim_duration() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipTransition {
    #[serde(default = "default_transition_type")]
    pub r#type: String,
    #[serde(default = "default_anim_duration")]
    pub duration: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub id: String,
    /// 所属原始视频素材下标；旧工程缺省为 0。
    #[serde(default)]
    pub asset_index: usize,
    pub start: f64,
    pub end: f64,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default)]
    pub crop: CropRect,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub enter: ClipAnimation,
    #[serde(default)]
    pub exit: ClipAnimation,
    #[serde(default)]
    pub transition: ClipTransition,
}

impl Default for Segment {
    fn default() -> Self {
        Self {
            id: String::new(),
            asset_index: 0,
            start: 0.0,
            end: 0.0,
            speed: 1.0,
            crop: CropRect::default(),
            rotation: 0.0,
            enter: ClipAnimation::default(),
            exit: ClipAnimation::default(),
            transition: ClipTransition::default(),
        }
    }
}

impl Default for ClipTransition {
    fn default() -> Self {
        Self { r#type: "none".into(), duration: default_anim_duration() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Caption {
    pub id: String,
    pub start: f64,
    pub end: f64,
    pub text: String,
    #[serde(default)]
    pub text2: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TitleLayer {
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub subtext: String,
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub end: f64,
    #[serde(default = "default_title_x")]
    pub x: f64,
    #[serde(default = "default_title_y")]
    pub y: f64,
    #[serde(default = "default_title_size")]
    pub size: f64,
    #[serde(default = "default_title_color")]
    pub color: String,
    #[serde(default = "default_title_bg_color")]
    pub bg_color: String,
    #[serde(default)]
    pub bg_opacity: f64,
    #[serde(default = "default_true")]
    pub bold: bool,
    #[serde(default = "default_title_align")]
    pub align: String,
    #[serde(default = "default_title_enter")]
    pub enter: String,
    #[serde(default = "default_title_exit")]
    pub exit: String,
    #[serde(default = "default_title_anim_duration")]
    pub anim_duration: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub id: String,
    pub t: f64,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    #[serde(default = "default_ratio")]
    pub ratio: String,
    #[serde(default = "default_bg_name")]
    pub bg_name: String,
    #[serde(default = "default_bg_from")]
    pub bg_from: String,
    #[serde(default = "default_bg_to")]
    pub bg_to: String,
    #[serde(default = "default_bg_angle")]
    pub bg_angle: f64,
    /// 工程目录内的自定义背景图片文件名；空串时使用渐变背景。
    #[serde(default)]
    pub bg_image: String,
    #[serde(default = "default_padding")]
    pub padding: f64,
    #[serde(default = "default_radius")]
    pub radius: f64,
    #[serde(default = "default_shadow")]
    pub shadow: f64,
    #[serde(default = "default_true")]
    pub show_clicks: bool,
    #[serde(default = "default_caption_size")]
    pub caption_size: f64,
    #[serde(default = "default_caption_bg")]
    pub caption_bg: f64,
    #[serde(default = "default_caption_bottom")]
    pub caption_bottom: f64,
    #[serde(default = "default_caption_color")]
    pub caption_color: String,
    #[serde(default = "default_frame")]
    pub frame: String,
    #[serde(default)]
    pub vignette: f64,
    #[serde(default)]
    pub grain: f64,
    #[serde(default)]
    pub spotlight: f64,
    /// 调色滤镜预设 id；实际渲染使用下方四项调色参数。
    #[serde(default)]
    pub filter_id: String,
    #[serde(default)]
    pub brightness: f64,
    #[serde(default)]
    pub contrast: f64,
    #[serde(default)]
    pub saturation: f64,
    #[serde(default)]
    pub hue: f64,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            ratio: default_ratio(),
            bg_name: default_bg_name(),
            bg_from: default_bg_from(),
            bg_to: default_bg_to(),
            bg_angle: default_bg_angle(),
            bg_image: String::new(),
            padding: default_padding(),
            radius: default_radius(),
            shadow: default_shadow(),
            show_clicks: true,
            caption_size: default_caption_size(),
            caption_bg: default_caption_bg(),
            caption_bottom: default_caption_bottom(),
            caption_color: default_caption_color(),
            frame: default_frame(),
            vignette: 0.0,
            grain: 0.0,
            spotlight: 0.0,
            filter_id: "none".into(),
            brightness: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            hue: 0.0,
            flip_h: false,
            flip_v: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoomStyle {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_zoom_mode")]
    pub mode: String,
    #[serde(default = "default_zoom_scale")]
    pub scale: f64,
    #[serde(default = "default_zoom_dwell")]
    pub dwell: f64,
    #[serde(default = "default_easing")]
    pub easing: String,
}

impl Default for ZoomStyle {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: default_zoom_mode(),
            scale: default_zoom_scale(),
            dwell: default_zoom_dwell(),
            easing: default_easing(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub file: String,
    /// 素材显示名（导入文件名，旧工程可缺省）
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub fps: f64,
    #[serde(default)]
    pub has_audio: bool,
}

fn default_music_volume() -> f64 {
    80.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicTrack {
    /// 工程目录内的配乐文件名（如 music.mp3）
    pub file: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub duration: f64,
    #[serde(default = "default_music_volume")]
    pub volume: f64,
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default)]
    pub library_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub updated_at: String,
    /// 主素材（兼容旧工程与单素材字段；多素材时与 assets[0] 一致）。
    pub asset: Asset,
    /// 同一工程内可串联的多段原始视频；旧工程缺省时视为 [asset]。
    #[serde(default)]
    pub assets: Vec<Asset>,
    #[serde(default)]
    pub clicks: Vec<ClickEvent>,
    #[serde(default)]
    pub segments: Vec<Segment>,
    #[serde(default)]
    pub captions: Vec<Caption>,
    /// 独立文字标题图层；旧工程缺省为空
    #[serde(default)]
    pub titles: Vec<TitleLayer>,
    #[serde(default)]
    pub markers: Vec<Marker>,
    #[serde(default)]
    pub scene: Scene,
    #[serde(default)]
    pub zoom: ZoomStyle,
    #[serde(default)]
    pub audio_mute: bool,
    /// 原声音量百分比（0–200）；默认 100
    #[serde(default = "default_original_volume")]
    pub original_volume: f64,
    /// 背景音乐轨；不设置时只使用原声
    #[serde(default)]
    pub music: Option<MusicTrack>,
}

impl Project {
    /// 兼容旧工程：assets 为空时退回单素材 asset。
    pub fn asset_list(&self) -> Vec<Asset> {
        if self.assets.is_empty() {
            vec![self.asset.clone()]
        } else {
            self.assets.clone()
        }
    }

    pub fn asset_at(&self, index: usize) -> Asset {
        let list = self.asset_list();
        list.get(index).cloned().unwrap_or_else(|| self.asset.clone())
    }

    /// 确保 assets 列表与主素材同步（旧工程读取 / 保存前调用）。
    pub fn normalize_assets(&mut self) {
        if self.assets.is_empty() {
            self.assets = vec![self.asset.clone()];
        } else {
            self.asset = self.assets[0].clone();
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    pub format: String,
    #[serde(default = "default_codec")]
    pub codec: String,
    pub fps: u32,
    pub height: u32,
    pub quality: u32,
    pub out_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordRequest {
    pub kind: String,
    #[serde(default)]
    pub monitor_index: Option<u32>,
    #[serde(default)]
    pub hwnd: Option<i64>,
    pub fps: u32,
    pub crf: u32,
    pub mic: bool,
    pub system_audio: bool,
    pub clicks: bool,
    #[serde(default)]
    pub title: String,
    /// 录制目标显示名（如「显示器 1」或窗口标题），供录制悬浮岛展示。
    #[serde(default)]
    pub target_label: String,
    /// 录制分辨率显示文本（如「1920×1080」）。
    #[serde(default)]
    pub res_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub index: u32,
    pub name: String,
    pub device: String,
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub hwnd: i64,
    pub title: String,
    pub process: String,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceList {
    pub monitors: Vec<MonitorInfo>,
    pub windows: Vec<WindowInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FfmpegStatus {
    pub ok: bool,
    pub path: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub ok: bool,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingEvent {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub t: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused: Option<bool>,
}

/// 录制悬浮岛轮询的当前录制状态快照。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingSnapshot {
    pub elapsed: f64,
    pub paused: bool,
    pub clicks: usize,
    pub markers: usize,
    pub title: String,
    pub target_label: String,
    pub res_label: String,
    pub fps: u32,
    pub mic: bool,
    pub system_audio: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportProgress {
    pub percent: u32,
    pub stage: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

pub fn now_iso() -> String {
    // 不引入额外日期库：用 UTC 秒数拼出 ISO 字符串
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86400;
    let rem = secs % 86400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil_from_days (Howard Hinnant)
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", year, month, d, h, m, s)
}