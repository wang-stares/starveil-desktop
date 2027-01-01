//! 原生剪辑台：素材 / 配乐 / 字幕 / 标题、原生预览、时间线、右侧检查器与原工程导出。

use crate::app::StarVeilApp;
use crate::bus::{AppEvent, Bus};
use crate::icons;
use crate::library::{self, LibraryItem};
use crate::model::*;
use crate::paths::{self, AppPaths};
use crate::preview::PreviewController;
use crate::services::{self, ExportJob};
use crate::settings::AppSettings;
use crate::theme::{self, *};
use crate::timeline::{self, build_timeline_layout, timeline_duration, TimelineSpan, ENTER_ANIMATIONS, EXIT_ANIMATIONS, TRANSITIONS};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Panel, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const SCENE_PRESET_LIST: &[(&str, &str)] = &[
    ("default", "星幕默认"),
    ("midnight", "极夜影院"),
    ("moon", "月白卡片"),
    ("vertical", "竖屏星语"),
    ("square", "方寸星河"),
    ("clean", "素净教程"),
    ("story-phone", "掌中故事"),
    ("cinema-wide", "宽银幕"),
    ("browser-clear", "澄明窗口"),
];

const BG_THEMES: &[(&str, &str, &str, f64)] = &[
    ("星夜蓝", "#22397D", "#080D1F", 160.0),
    ("极光青", "#0C3A56", "#101A3B", 140.0),
    ("月白", "#F1F5FF", "#D6E2FA", 160.0),
    ("靛紫雾", "#35275F", "#0C0F24", 155.0),
    ("墨黑", "#12141C", "#05060B", 180.0),
    ("暮光暖栗", "#3D2C2F", "#130E12", 160.0),
];

pub(crate) fn apply_scene_preset(s: &mut Scene, id: &str) {
    let keep_image = s.bg_image.clone();
    let mut n = Scene::default();
    n.bg_image = keep_image;
    match id {
        "midnight" => { n.bg_name = "墨黑".into(); n.bg_from = "#12141C".into(); n.bg_to = "#05060B".into(); n.bg_angle = 180.0; n.padding = 0.0; n.radius = 0.0; n.shadow = 0.0; }
        "moon" => { n.bg_name = "月白".into(); n.bg_from = "#EDF3FF".into(); n.bg_to = "#CFDEF9".into(); n.padding = 5.0; n.radius = 3.2; n.shadow = 52.0; }
        "vertical" => { n.ratio = "9:16".into(); n.bg_name = "极光青".into(); n.bg_from = "#0C3A56".into(); n.bg_to = "#101A3B".into(); n.bg_angle = 140.0; n.padding = 5.5; n.radius = 3.0; n.shadow = 50.0; }
        "square" => { n.ratio = "1:1".into(); n.bg_name = "靛紫雾".into(); n.bg_from = "#35275F".into(); n.bg_to = "#0C0F24".into(); n.bg_angle = 155.0; n.padding = 5.0; n.radius = 3.5; n.shadow = 52.0; }
        "clean" => { n.bg_name = "月白".into(); n.bg_from = "#F4F7FF".into(); n.bg_to = "#DCE7FB".into(); n.padding = 4.0; n.radius = 2.0; n.shadow = 26.0; }
        "story-phone" => { n.ratio = "3:4".into(); n.frame = "phone".into(); n.bg_name = "极光青".into(); n.bg_from = "#0C3A56".into(); n.bg_to = "#101A3B".into(); n.bg_angle = 150.0; n.padding = 4.5; n.radius = 3.0; n.shadow = 54.0; n.grain = 10.0; }
        "cinema-wide" => { n.ratio = "2.39:1".into(); n.bg_name = "墨黑".into(); n.bg_from = "#12141C".into(); n.bg_to = "#05060B".into(); n.bg_angle = 180.0; n.padding = 4.0; n.radius = 1.5; n.shadow = 0.0; n.vignette = 45.0; n.grain = 18.0; }
        "browser-clear" => { n.frame = "browser-light".into(); n.bg_name = "月白".into(); n.bg_from = "#EDF3FF".into(); n.bg_to = "#CFDEF9".into(); n.padding = 5.0; n.radius = 2.4; n.shadow = 40.0; n.spotlight = 25.0; }
        _ => {}
    }
    *s = n;
}

pub struct EditorState {
    pub project: Project,
    pub paths: AppPaths,
    pub settings: AppSettings,
    pub bus: Bus,
    pub preview: PreviewController,
    pub preview_paths: Vec<PathBuf>,
    pub preview_loading: bool,
    pub preview_error: Option<String>,
    pub playhead: f64,
    pub playing: bool,
    pub last_tick: Instant,
    pub dirty: bool,
    pub last_edit: Instant,
    pub selected_segment: Option<String>,
    pub selected_caption: Option<String>,
    pub selected_title: Option<String>,
    pub left_tab: usize, // 0 素材 1 配乐 2 字幕 3 标题
    pub right_tab: usize, // 0 画布 1 片段 2 运镜 3 调色 4 字幕
    pub timeline_zoom: f32,
    pub timeline_scroll: f32,
    pub timeline_fitted: bool,
    pub thumb_paths: HashMap<usize, Vec<(f64, PathBuf)>>,
    pub thumb_textures: HashMap<String, egui::TextureHandle>,
    pub thumbs_loading: HashSet<usize>,
    pub waveforms: HashMap<usize, Vec<f32>>,
    pub waveform_loading: HashSet<usize>,
    pub waveforms_started: bool,
    pub cap_find: String,
    pub cap_replace: String,
    pub cap_tools_open: bool,
    pub bg_tex: Option<egui::TextureHandle>,
    pub bg_tex_key: String,
    pub library_music: Vec<LibraryItem>,
    pub music_path_input: String,
    pub new_caption_text: String,
    pub new_caption_text2: String,
    pub srt_path: String,
    pub snapshot_base: Project,
    pub undo_stack: Vec<Project>,
    pub redo_stack: Vec<Project>,
    pub new_title_text: String,
    pub new_title_sub: String,
    pub new_title_dur: f64,
    pub export: Option<ExportModal>,
    pub close_requested: bool,
    pub request_import: bool,
    pub settings_requested: bool,
    pub request_bg_pick: bool,
    pub toast: Option<(String, bool, Instant)>,
    pub focus_pick: bool,
    pub theater: bool,
    pub modal_open: bool,
    pub trim_drag: Option<TrimDrag>,
    pub layer_drag: Option<LayerDrag>,
    pub seg_move: Option<usize>,
    pub scrubbing: bool,
    pub preview_rect: Option<Rect>,
    pub request_music_pick: bool,
    pub local_toast: Option<(String, Instant)>,
    pub selected_click: Option<usize>,
    pub music_sort: String,
    pub library_kind: String,
    pub library_items: Vec<LibraryItem>,
    pub helper_polish: bool,
    pub helper_quotes: bool,
    pub helper_pace: bool,
    pub helper_timeline: bool,
    pub helper_subtitle_auto: bool,
    pub user_scenes: Vec<(String, Scene)>,
    pub srt_input_open: bool,
    pub new_scene_name: String,
}

#[derive(Clone, Copy)]
pub struct TrimDrag {
    pub index: usize,
    pub left: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum LayerDragKind { TrimLeft, TrimRight, Move }

#[derive(Clone)]
struct LayerDrag {
    caption: bool,
    index: usize,
    kind: LayerDragKind,
    press_sec: f64,
    orig_start: f64,
    orig_end: f64,
}

pub struct ExportModal {
    pub token: u64,
    pub format: String,
    pub height: u32,
    pub fps: u32,
    pub codec: String,
    pub quality: u32,
    pub out_path: String,
    pub running: bool,
    pub job: Option<ExportJob>,
    pub progress: Option<ExportProgress>,
    pub result: Option<Result<String, String>>,
    pub cancelling: bool,
}

impl EditorState {
    pub fn new(project: Project, paths: AppPaths, bus: Bus, settings: AppSettings) -> Self {
        let snapshot_base = project.clone();
        let dur = timeline_duration(&project);
        let library_music = library::list_library(&paths)
            .unwrap_or_default()
            .into_iter()
            .filter(|i| i.kind == "audio")
            .collect();
        let saved_scene_presets = services::load_scene_presets(&paths);
        let mut ed = Self {
            project,
            paths,
            settings,
            bus,
            preview: PreviewController::new(),
            preview_paths: Vec::new(),
            preview_loading: true,
            preview_error: None,
            playhead: 0.0,
            playing: false,
            last_tick: Instant::now(),
            dirty: false,
            last_edit: Instant::now(),
            selected_segment: None,
            selected_caption: None,
            selected_title: None,
            left_tab: 0,
            right_tab: 0,
            timeline_zoom: 42.0,
            timeline_scroll: 0.0,
            timeline_fitted: false,
            thumb_paths: HashMap::new(),
            thumb_textures: HashMap::new(),
            thumbs_loading: HashSet::new(),
            waveforms: HashMap::new(),
            waveform_loading: HashSet::new(),
            waveforms_started: false,
            cap_find: String::new(),
            cap_replace: String::new(),
            cap_tools_open: false,
            bg_tex: None,
            bg_tex_key: String::new(),
            library_music,
            music_path_input: String::new(),
            new_caption_text: String::new(),
            new_caption_text2: String::new(),
            srt_path: String::new(),
            snapshot_base,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            new_title_text: String::new(),
            new_title_sub: String::new(),
            new_title_dur: 3.0,
            export: None,
            close_requested: false,
            request_import: false,
            settings_requested: false,
            request_bg_pick: false,
            toast: None,
            focus_pick: false,
            theater: false,
            modal_open: false,
            trim_drag: None,
            layer_drag: None,
            seg_move: None,
            scrubbing: false,
            preview_rect: None,
            request_music_pick: false,
            local_toast: None,
            selected_click: None,
            music_sort: "added".into(),
            library_kind: "video".into(),
            library_items: Vec::new(),
            helper_polish: false,
            helper_quotes: true,
            helper_pace: false,
            helper_timeline: true,
            helper_subtitle_auto: true,
            user_scenes: saved_scene_presets,
            srt_input_open: false,
            new_scene_name: String::new(),
        };
        ed.selected_segment = ed.project.segments.first().map(|s| s.id.clone());
        ed.library_items = library::list_library(&ed.paths).unwrap_or_default();
        let _ = dur;
        ed
    }

    pub fn toast(&mut self, text: impl Into<String>, ok: bool) {
        self.toast = Some((text.into(), ok, Instant::now()));
    }

    fn mark_dirty(&mut self) {
        if !self.dirty {
            self.undo_stack.push(self.snapshot_base.clone());
            if self.undo_stack.len() > 80 {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
        }
        self.dirty = true;
        self.last_edit = Instant::now();
    }

    pub fn start_preview_prep(&mut self) {
        let paths = self.paths.clone();
        let bus = self.bus.clone();
        let pid = self.project.id.clone();
        let n = self.project.asset_list().len();
        let paths2 = paths.clone();
        std::thread::spawn(move || {
            let mut out: Vec<Option<PathBuf>> = Vec::new();
            let mut err: Option<String> = None;
            for i in 0..n {
                match services::ensure_asset_preview(&paths2, &pid, i) {
                    Ok(name) => out.push(Some(paths2.project_dir(&pid).join(name))),
                    Err(e) => {
                        if err.is_none() {
                            err = Some(e);
                        }
                        out.push(None);
                    }
                }
            }
            bus.push(AppEvent::ProjectPreviews { project_id: pid, paths: out, error: err });
        });
    }

    pub fn start_thumbs(&mut self) {
        let assets = self.project.asset_list();
        let paths = self.paths.clone();
        let bus = self.bus.clone();
        let pid = self.project.id.clone();
        for (ai, asset) in assets.iter().enumerate() {
            if self.thumb_paths.contains_key(&ai) || self.thumbs_loading.contains(&ai) {
                continue;
            }
            self.thumbs_loading.insert(ai);
            let paths = paths.clone();
            let bus = bus.clone();
            let pid = pid.clone();
            let duration = asset.duration;
            std::thread::spawn(move || {
                match services::asset_thumbs(&paths, &pid, ai, Some(10)) {
                    Ok(files) => {
                        let n = files.len().max(1);
                        let items: Vec<(f64, PathBuf)> = files
                            .into_iter()
                            .enumerate()
                            .map(|(i, f)| ((i as f64 + 0.5) / n as f64 * duration, PathBuf::from(f)))
                            .collect();
                        bus.push(AppEvent::ThumbsReady { project_id: pid, asset_index: ai, items, error: None });
                    }
                    Err(e) => {
                        bus.push(AppEvent::ThumbsReady { project_id: pid, asset_index: ai, items: Vec::new(), error: Some(e) });
                    }
                }
            });
        }
    }

    pub fn start_waveforms(&mut self) {
        if self.waveforms_started {
            return;
        }
        self.waveforms_started = true;
        let assets = self.project.asset_list();
        for (ai, asset) in assets.iter().enumerate() {
            if !asset.has_audio || self.waveforms.contains_key(&ai) || self.waveform_loading.contains(&ai) {
                continue;
            }
            self.waveform_loading.insert(ai);
            let paths = self.paths.clone();
            let bus = self.bus.clone();
            let pid = self.project.id.clone();
            std::thread::spawn(move || {
                let peaks = services::asset_waveform(&paths, &pid, ai).unwrap_or_default();
                bus.push(AppEvent::WaveformReady { project_id: pid, asset_index: ai, peaks });
            });
        }
    }

    /// 复制当前选中的片段 / 字幕 / 标题（Ctrl+D）。
    pub fn duplicate_selection(&mut self) {
        let total = timeline_duration(&self.project);
        if let Some(cid) = self.selected_caption.clone() {
            if let Some(idx) = self.project.captions.iter().position(|c| c.id == cid) {
                let mut copy = self.project.captions[idx].clone();
                copy.id = paths::new_id("cap");
                let dur = (copy.end - copy.start).max(0.1);
                let mut ns = copy.end;
                if ns + dur > total { ns = (total - dur).max(0.0); }
                if (ns - copy.start).abs() < 1e-4 { ns = (copy.start + 0.2).min((total - dur).max(0.0)); }
                copy.start = ns.clamp(0.0, (total - 0.1).max(0.0));
                copy.end = (copy.start + dur).min(total.max(copy.start + 0.1));
                self.project.captions.insert(idx + 1, copy.clone());
                self.selected_caption = Some(copy.id);
                self.selected_segment = None;
                self.selected_title = None;
                self.right_tab = 4;
                self.mark_dirty();
                self.toast("已复制字幕", true);
                return;
            }
        }
        if let Some(tid) = self.selected_title.clone() {
            if let Some(idx) = self.project.titles.iter().position(|t| t.id == tid) {
                let mut copy = self.project.titles[idx].clone();
                copy.id = paths::new_id("ttl");
                let dur = (copy.end - copy.start).max(0.2);
                let mut ns = copy.end;
                if ns + dur > total { ns = (total - dur).max(0.0); }
                if (ns - copy.start).abs() < 1e-4 { ns = (copy.start + 0.2).min((total - dur).max(0.0)); }
                copy.start = ns.clamp(0.0, (total - 0.2).max(0.0));
                copy.end = (copy.start + dur).min(total.max(copy.start + 0.2));
                self.project.titles.insert(idx + 1, copy.clone());
                self.selected_title = Some(copy.id);
                self.selected_segment = None;
                self.selected_caption = None;
                self.left_tab = 3;
                self.mark_dirty();
                self.toast("已复制标题", true);
                return;
            }
        }
        if let Some(sid) = self.selected_segment.clone() {
            if let Some(idx) = self.project.segments.iter().position(|x| x.id == sid) {
                let mut copy = self.project.segments[idx].clone();
                copy.id = paths::new_id("seg");
                self.project.segments.insert(idx + 1, copy.clone());
                self.selected_segment = Some(copy.id);
                self.mark_dirty();
                self.toast("已复制片段", true);
                return;
            }
        }
        self.toast("先选中一个片段、字幕或标题再复制", false);
    }

    pub fn handle_event(&mut self, ev: &AppEvent) -> bool {
        match ev {
            AppEvent::ProjectPreviews { project_id, paths: list, error } => {
                if *project_id != self.project.id {
                    return false;
                }
                self.preview_loading = false;
                if let Some(e) = error {
                    self.preview_error = Some(e.clone());
                }
                let dir = self.paths.project_dir(&self.project.id);
                let assets = self.project.asset_list();
                let mut out = Vec::new();
                for (i, a) in assets.iter().enumerate() {
                    if let Some(Some(p)) = list.get(i) {
                        out.push(p.clone());
                    } else {
                        out.push(dir.join(&a.file));
                    }
                }
                self.preview_paths = out;
                true
            }
            AppEvent::ThumbsReady { project_id, asset_index, items, error } => {
                if *project_id != self.project.id {
                    return false;
                }
                self.thumbs_loading.remove(asset_index);
                if error.is_none() && !items.is_empty() {
                    self.thumb_paths.insert(*asset_index, items.clone());
                }
                true
            }
            AppEvent::WaveformReady { project_id, asset_index, peaks } => {
                if *project_id != self.project.id {
                    return false;
                }
                self.waveform_loading.remove(asset_index);
                if !peaks.is_empty() {
                    self.waveforms.insert(*asset_index, peaks.clone());
                }
                true
            }
            AppEvent::BgImageSelected { project_id, result } => {
                if *project_id != self.project.id {
                    return false;
                }
                match result {
                    Ok(name) => {
                        self.project.scene.bg_image = name.clone();
                        self.mark_dirty();
                        self.toast("已设置背景图", true);
                    }
                    Err(e) => self.toast(format!("背景图导入失败：{e}"), false),
                }
                true
            }
            AppEvent::MusicSelected { project_id, source: _, result } => {
                if *project_id != self.project.id {
                    return false;
                }
                match result {
                    Ok(track) => {
                        self.project.music = Some(track.clone());
                        self.mark_dirty();
                        self.toast("已设置配乐", true);
                    }
                    Err(e) => self.toast(format!("配乐导入失败：{e}"), false),
                }
                true
            }
            AppEvent::ExportProgress { token, progress } => {
                if let Some(m) = self.export.as_mut() {
                    if m.token == *token {
                        m.progress = Some(progress.clone());
                        return true;
                    }
                }
                false
            }
            AppEvent::ExportDone { token, result } => {
                if let Some(m) = self.export.as_mut() {
                    if m.token == *token {
                        m.running = false;
                        m.result = Some(result.clone());
                        return true;
                    }
                }
                false
            }
            _ => false,
        }
    }

    pub fn append_assets(&mut self, new_assets: Vec<Asset>) {
        self.project.normalize_assets();
        for asset in new_assets {
            let ai = self.project.assets.len();
            let dur = asset.duration;
            self.project.assets.push(asset);
            self.project.segments.push(Segment {
                id: paths::new_id("seg"),
                asset_index: ai,
                start: 0.0,
                end: dur,
                ..Default::default()
            });
        }
        self.project.asset = self.project.assets[0].clone();
        self.mark_dirty();
        self.save_now(false);
        self.start_preview_prep();
        self.start_thumbs();
        self.thumb_paths.clear();
        self.thumb_textures.clear();
    }

    pub fn apply_music(&mut self, track: MusicTrack) {
        self.project.music = Some(track);
        self.mark_dirty();
    }

    pub fn save_now(&mut self, notify: bool) {
        self.project.normalize_assets();
        self.project.updated_at = now_iso();
        match services::save_project(&self.paths, self.project.clone()) {
            Ok(saved) => {
                self.project = saved;
                self.snapshot_base = self.project.clone();
                self.dirty = false;
                if notify {
                    self.toast("工程已保存", true);
                }
            }
            Err(e) => self.toast(format!("保存失败：{e}"), false),
        }
    }

    pub fn close_now(&mut self, _paths: &AppPaths) {
        if self.dirty {
            self.save_now(false);
        }
    }

    pub fn suspend_preview(&mut self, frame: &eframe::Frame) {
        self.preview.hide(frame);
    }

    pub fn show(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        // 自动保存：编辑后主动预约一次重绘，避免窗口空闲时错过防抖保存
        if self.dirty {
            let since = self.last_edit.elapsed();
            if since > Duration::from_millis(1400) {
                self.save_now(false);
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(1400) - since + Duration::from_millis(30));
            }
        }
        if self.preview_paths.is_empty() && !self.preview_loading && self.preview_error.is_none() {
            // 兜底
            self.start_preview_prep();
        }
        if self.thumb_paths.is_empty() && self.thumbs_loading.is_empty() {
            self.start_thumbs();
        }
        if !self.waveforms_started && self.waveform_loading.is_empty() {
            self.start_waveforms();
        }
        // 播放推进
        let total = timeline_duration(&self.project).max(0.01);
        if self.playing {
            let now = Instant::now();
            let dt = now.duration_since(self.last_tick).as_secs_f64();
            self.last_tick = now;
            self.playhead += dt;
            if self.playhead >= total {
                self.playhead = total;
                self.playing = false;
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
        }
        let shortcut_ok = ui.ctx().memory(|m| m.focused().is_none());
        if shortcut_ok && ui.input(|i| i.key_pressed(egui::Key::Space)) {
            self.playing = !self.playing;
            self.last_tick = Instant::now();
        }
        if shortcut_ok && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            self.save_now(true);
        }
        let (dup_key, del_key_evt) = ui.input(|i| {
            let mut dup = false;
            let mut del = false;
            for ev in &i.events {
                if let egui::Event::Key { key, pressed: true, modifiers, .. } = ev {
                    let ctrl = modifiers.command || modifiers.ctrl;
                    if *key == egui::Key::D && ctrl {
                        dup = true;
                    } else if (*key == egui::Key::D || *key == egui::Key::Delete) && !ctrl && !modifiers.alt {
                        del = true;
                    }
                }
            }
            (dup, del)
        });
        if shortcut_ok && dup_key {
            self.duplicate_selection();
        }
        if shortcut_ok {
            let undo = ui.input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Z) && !i.modifiers.shift);
            let redo = ui.input(|i| {
                ((i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Z) && i.modifiers.shift)
                    || ((i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Y))
            });
            if undo {
                self.undo();
            }
            if redo {
                self.redo();
            }
            if (ui.input(|i| i.modifiers.command || i.modifiers.ctrl) && ui.input(|i| i.key_pressed(egui::Key::E))) && self.export.is_none() {
                self.open_export();
            }
            let split_key = ui.input(|i| i.key_pressed(egui::Key::S) && !i.modifiers.command && !i.modifiers.ctrl && !i.modifiers.alt);
            let del_key = del_key_evt;
            let mark_key = ui.input(|i| i.key_pressed(egui::Key::M) && !i.modifiers.command && !i.modifiers.ctrl && !i.modifiers.alt);
            let esc_key = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if split_key && timeline::split_segment_at(&mut self.project, self.playhead).is_some() {
                self.mark_dirty();
                self.toast("已拆分片段", true);
            }
            if del_key {
                if let Some(sel) = self.selected_segment.clone() {
                    if let Some(i) = self.project.segments.iter().position(|s| s.id == sel) {
                        timeline::delete_segment(&mut self.project, i);
                        self.selected_segment = self.project.segments.get(i.min(self.project.segments.len().saturating_sub(1))).map(|s| s.id.clone());
                        self.mark_dirty();
                    }
                }
            }
            if mark_key {
                self.add_marker_at_playhead();
            }
            if esc_key {
                self.focus_pick = false;
                self.theater = false;
            }
        }

        // 顶栏（v0.18.8 编辑器工具栏：52px，返回 / 项目名 / 保存状态 / 比例 / 场景预设 / 导出）
        Panel::top("editor_top")
            .exact_size(52.0)
            .frame(Frame::new().fill(Color32::from_rgba_unmultiplied(255, 255, 255, 232)).inner_margin(Margin::symmetric(14, 0)).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 18))))
            .show_inside(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let (back_r, back_resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                    if back_resp.hovered() {
                        ui.painter().rect_filled(back_r, CornerRadius::same(8), HOVER);
                    }
                    icons::arrow_left(ui.painter(), Rect::from_center_size(back_r.center(), Vec2::splat(17.0)), TEXT2);
                    if back_resp.clicked() {
                        if self.dirty {
                            self.save_now(false);
                        }
                        self.close_requested = true;
                    }
                    ui.add_space(4.0);
                    let (logo_r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                    theme::draw_logo_at(ui.painter(), logo_r);
                    ui.add_space(8.0);
                    let name_w = ((self.project.name.chars().count() as f32) * 19.5 + 26.0).clamp(84.0, 340.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.project.name)
                            .desired_width(name_w)
                            .font(theme::bold_font(19.0))
                            .text_color(TEXT)
                            .frame(egui::Frame::NONE),
                    );
                    if resp.changed() {
                        self.mark_dirty();
                    }
                    let (pen_r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    icons::pencil(ui.painter(), Rect::from_center_size(pen_r.center(), Vec2::splat(13.0)), FAINT);
                    ui.add_space(8.0);
                    if self.dirty {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.5, Color32::from_rgb(224, 152, 30));
                        ui.label(theme::bold("未保存", 11.5, WARN));
                    } else {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        icons::check(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(14.0)), SUCCESS);
                        ui.label(theme::bold("已保存", 11.5, SUCCESS));
                    }
                    ui.add_space(10.0);
                    let (sep_r, _) = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                    ui.painter().line_segment([sep_r.left_center(), sep_r.right_center()], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 24)));
                    ui.add_space(10.0);
                    let fps = self.project.asset_list().first().map(|a| if a.fps > 0.5 { a.fps.round() as u32 } else { 30 }).unwrap_or(30);
                    ui.label(RichText::new(format!("{} · {} fps", self.project.scene.ratio, fps)).size(12.0).color(TEXT2));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::action_pill(ui, "导出  Ctrl E", Some(icons::download), Some(122.0), 34.0, PillKind::Primary).clicked() {
                            self.open_export();
                        }
                        ui.add_space(8.0);
                        let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
                        if sresp.hovered() { ui.painter().rect_filled(sr, CornerRadius::same(9), HOVER); }
                        icons::sliders(ui.painter(), Rect::from_center_size(sr.center(), Vec2::splat(17.0)), TEXT2);
                        if sresp.clicked() { self.settings_requested = true; }
                        ui.add_space(4.0);
                        let (ir, iresp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
                        if iresp.hovered() { ui.painter().rect_filled(ir, CornerRadius::same(9), HOVER); }
                        icons::image(ui.painter(), Rect::from_center_size(ir.center(), Vec2::splat(17.0)), TEXT2);
                        if iresp.clicked() { self.right_tab = 0; self.toast("已切到右侧「画布」，可替换背景图", true); }
                        ui.add_space(8.0);
                        egui::ComboBox::from_id_salt("scene_preset_top")
                            .width(106.0)
                            .selected_text(RichText::new("场景预设  ⌄").size(12.0).color(TEXT))
                            .show_ui(ui, |ui| {
                                for (id, label) in SCENE_PRESET_LIST {
                                    if ui.selectable_label(false, *label).clicked() {
                                        apply_scene_preset(&mut self.project.scene, id);
                                        self.mark_dirty();
                                        self.toast(format!("已应用场景预设「{label}」"), true);
                                    }
                                }
                            });
                    });
                });
            });

        if self.theater {
            egui::CentralPanel::default()
                .frame(Frame::new().fill(Color32::from_rgb(238, 240, 244)).inner_margin(Margin::symmetric(44, 8)))
                .show_inside(ui, |ui| {
                    self.show_stage(ui, frame, total);
                });
        } else {
            // v0.18.8 四列工作区：rail 64 | 素材面板 268 | 中央（监视器 + 292 时间线） | 检查器 304
            let area = ui.available_rect_before_wrap();
            let rail_w = 64.0_f32;
            let left_w = 268.0_f32;
            let insp_w = 304.0_f32;
            let tl_h = 292.0_f32;
            let rail_rect = Rect::from_min_max(area.min, egui::pos2(area.left() + rail_w, area.bottom()));
            let left_rect = Rect::from_min_max(egui::pos2(rail_rect.right(), area.top()), egui::pos2(rail_rect.right() + left_w, area.bottom()));
            let insp_rect = Rect::from_min_max(egui::pos2(area.right() - insp_w, area.top()), area.max);
            let center_rect = Rect::from_min_max(egui::pos2(left_rect.right(), area.top()), egui::pos2(insp_rect.left(), area.bottom()));
            let tl_rect = Rect::from_min_max(egui::pos2(center_rect.left(), center_rect.bottom() - tl_h), center_rect.max);
            let stage_rect = Rect::from_min_max(center_rect.min, egui::pos2(center_rect.right(), tl_rect.top()));
            let p = ui.painter();
            p.rect_filled(rail_rect, 0.0, Color32::from_rgb(238, 240, 244));
            p.rect_filled(left_rect, 0.0, Color32::WHITE);
            p.rect_filled(center_rect, 0.0, Color32::from_rgb(243, 245, 248));
            p.rect_filled(insp_rect, 0.0, Color32::from_rgb(254, 254, 254));
            // 中央监视器背后的径向蓝光（旧 .monitor radial-gradient）
            let glow_c = egui::pos2(center_rect.center().x, stage_rect.top() + stage_rect.height() * 0.42);
            for (rx, ry, a) in [(320.0_f32, 165.0_f32, 7_u8), (230.0, 118.0, 8), (140.0, 70.0, 9)] {
                p.add(egui::Shape::ellipse_filled(glow_c, Vec2::new(rx, ry), Color32::from_rgba_unmultiplied(46, 107, 255, a)));
            }
            let sep = Color32::from_rgba_unmultiplied(24, 24, 22, 18);
            p.line_segment([egui::pos2(rail_rect.right() - 0.5, rail_rect.top()), egui::pos2(rail_rect.right() - 0.5, rail_rect.bottom())], Stroke::new(1.0, sep));
            p.line_segment([egui::pos2(left_rect.right() - 0.5, left_rect.top()), egui::pos2(left_rect.right() - 0.5, left_rect.bottom())], Stroke::new(1.0, sep));
            p.line_segment([egui::pos2(insp_rect.left() + 0.5, insp_rect.top()), egui::pos2(insp_rect.left() + 0.5, insp_rect.bottom())], Stroke::new(1.0, sep));
            p.line_segment([egui::pos2(tl_rect.left(), tl_rect.top() + 0.5), egui::pos2(tl_rect.right(), tl_rect.top() + 0.5)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 14)));

            // 左 rail
            ui.scope_builder(egui::UiBuilder::new().max_rect(rail_rect).layout(Layout::top_down(Align::Min)), |ui| {
                ui.set_clip_rect(rail_rect);
                self.show_left_rail(ui, rail_rect);
            });
            // 左面板（.panel-scroll padding 15 14 20）
            let lp_rect = Rect::from_min_max(egui::pos2(left_rect.left() + 14.0, left_rect.top() + 15.0), egui::pos2(left_rect.right() - 14.0, left_rect.bottom() - 20.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(lp_rect).layout(Layout::top_down(Align::Min)), |ui| {
                ui.set_clip_rect(Rect::from_min_max(egui::pos2(left_rect.left(), left_rect.top()), egui::pos2(left_rect.right(), left_rect.bottom())));
                self.show_left_panel(ui);
            });
            // 中央监视器
            ui.scope_builder(egui::UiBuilder::new().max_rect(stage_rect).layout(Layout::top_down(Align::Min)), |ui| {
                ui.set_clip_rect(stage_rect);
                self.show_stage(ui, frame, total);
            });
            // 中央时间线
            ui.scope_builder(egui::UiBuilder::new().max_rect(tl_rect).layout(Layout::top_down(Align::Min)), |ui| {
                ui.set_clip_rect(tl_rect);
                self.show_timeline(ui, total);
            });
            // 右侧检查器
            ui.scope_builder(egui::UiBuilder::new().max_rect(insp_rect).layout(Layout::top_down(Align::Min)), |ui| {
                ui.set_clip_rect(insp_rect);
                self.show_inspector(ui);
            });
        }

        // 弹层

        if self.export.is_some() {
            self.show_export_modal(ui.ctx());
        }
    }

    fn show_left_rail(&mut self, ui: &mut Ui, rect: Rect) {
        let items: [(&str, theme::IconFn, usize); 8] = [
            ("素材", icons::video, 0),
            ("音乐", icons::music, 1),
            ("字幕", icons::captions, 2),
            ("标题", icons::title, 3),
            ("运镜", icons::sparkle, 4),
            ("场景", icons::layers, 5),
            ("助手", icons::wand, 6),
            ("素材库", icons::bookmark, 7),
        ];
        let mut y = rect.top() + 12.0;
        for (idx, (label, ic, _)) in items.iter().enumerate() {
            let sel = self.left_tab == idx;
            let r = Rect::from_min_size(egui::pos2(rect.left() + 6.0, y), Vec2::new(52.0, 52.0));
            let resp = ui.interact(r, ui.id().with(("rail_item", idx)), Sense::click());
            let hovered = resp.hovered();
            if sel {
                ui.painter().rect_filled(r, CornerRadius::same(12), Color32::from_rgba_unmultiplied(100, 140, 255, 33));
                ui.painter().rect_stroke(r, CornerRadius::same(12), Stroke::new(1.0, Color32::from_rgba_unmultiplied(100, 140, 255, 61)), egui::StrokeKind::Inside);
            } else if hovered {
                ui.painter().rect_filled(r, CornerRadius::same(12), Color32::from_rgba_unmultiplied(24, 24, 22, 8));
            }
            let color = if sel { Color32::from_rgb(36, 84, 199) } else if hovered { Color32::from_rgb(36, 84, 199) } else { Color32::from_rgb(75, 78, 90) };
            ic(ui.painter(), Rect::from_center_size(egui::pos2(r.center().x, r.top() + 19.0), Vec2::splat(18.0)), color);
            ui.painter().text(egui::pos2(r.center().x, r.top() + 39.0), Align2::CENTER_CENTER, *label, if sel { theme::bold_font(10.5) } else { FontId::proportional(10.5) }, color);
            if resp.clicked() {
                self.left_tab = idx;
                match idx {
                    0 => { self.right_tab = 0; }
                    2 => { self.right_tab = 4; }
                    4 => { self.right_tab = 2; }
                    5 => { self.right_tab = 0; self.new_scene_name.clear(); }
                    7 => { self.refresh_editor_library(); }
                    _ => {}
                }
            }
            y += 58.0;
        }
        // rail 底部：星标方块 + 版本号
        let star_r = Rect::from_center_size(egui::pos2(rect.center().x, rect.bottom() - 46.0), Vec2::splat(26.0));
        ui.painter().rect_filled(star_r, CornerRadius::same(8), Color32::from_rgba_unmultiplied(100, 140, 255, 26));
        icons::sparkle(ui.painter(), Rect::from_center_size(star_r.center(), Vec2::splat(15.0)), Color32::from_rgb(36, 84, 199));
        ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 16.0), Align2::CENTER_CENTER, env!("CARGO_PKG_VERSION"), FontId::proportional(9.0), Color32::from_rgb(110, 113, 125));
    }

    fn refresh_editor_library(&mut self) {
        self.library_items = library::list_library(&self.paths).unwrap_or_default();
        self.library_music = self.library_items.iter().filter(|i| i.kind == "audio").cloned().collect();
    }

    fn show_left_panel(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("left_scroll").auto_shrink([false, false]).show(ui, |ui| {
            match self.left_tab {
                0 => self.left_assets(ui),
                1 => self.left_music(ui),
                2 => self.left_captions(ui),
                3 => self.left_titles(ui),
                4 => self.left_motion(ui),
                5 => self.left_scenes(ui),
                6 => self.left_assistant(ui),
                _ => self.left_library(ui),
            }
        });
    }

    fn left_assets(&mut self, ui: &mut Ui) {
        let assets = self.project.asset_list();
        let seg_count = self.project.segments.len();
        ui.horizontal(|ui| {
            ui.label(theme::bold("素材", 16.0, TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::chip(ui, &format!("{} 条素材 · {} 段", assets.len(), seg_count), Color32::from_rgb(36, 84, 199), PRIMARY_SOFT);
            });
        });
        ui.add_space(10.0);
        Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 30))).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if theme::action_pill(ui, "继续导入视频", Some(icons::upload), Some(ui.available_width()), 38.0, theme::PillKind::Primary).clicked() {
                self.request_import = true;
            }
            ui.add_space(8.0);
            ui.label(RichText::new("可一次多选，新视频会按顺序接在时间线末尾，原工程不用重开。").size(11.0).color(MUTED));
        });
        ui.add_space(12.0);
        let mut click_asset: Option<usize> = None;
        for (i, a) in assets.iter().enumerate() {
            let tex = self.thumb_for(i, ui.ctx());
            let has_seg = self.project.segments.iter().any(|s| s.asset_index == i);
            let selected = self.project.segments.iter().find(|s| s.id == self.selected_segment.clone().unwrap_or_default()).map(|s| s.asset_index == i).unwrap_or(false);
            let w = ui.available_width();
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 118.0), Sense::click());
            let hovered = resp.hovered();
            let fill = if selected { Color32::from_rgb(243, 248, 255) } else if hovered { Color32::from_rgb(250, 252, 255) } else { SURFACE };
            ui.painter().rect(r, CornerRadius::same(15), fill, Stroke::new(if selected { 1.2 } else { 1.0 }, if selected { Color32::from_rgba_unmultiplied(100, 140, 255, 140) } else if hovered { Color32::from_rgba_unmultiplied(46, 107, 255, 70) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 18) }), egui::StrokeKind::Inside);
            let tr = Rect::from_min_size(r.min + Vec2::new(12.0, 16.0), Vec2::new(86.0, 86.0));
            ui.painter().rect_filled(tr, CornerRadius::same(10), Color32::from_rgb(22, 28, 42));
            if let Some(tex) = tex {
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                let draw_rect = cover_rect(tex.size_vec2(), tr).intersect(tr);
                ui.painter().add(egui::Shape::image(tex.id(), draw_rect, uv, Color32::WHITE));
            } else {
                icons::video(ui.painter(), Rect::from_center_size(tr.center(), Vec2::splat(26.0)), Color32::from_rgb(120, 140, 190));
            }
            // 时长角标
            let dur_txt = format_time(a.duration).trim_start_matches("00:").to_string();
            let drect = Rect::from_min_size(tr.right_bottom() - Vec2::new(42.0, 20.0), Vec2::new(36.0, 15.0));
            ui.painter().rect_filled(drect, CornerRadius::same(6), Color32::from_rgba_unmultiplied(8, 12, 22, 190));
            ui.painter().text(drect.center(), Align2::CENTER_CENTER, dur_txt, FontId::monospace(8.8), Color32::WHITE);
            if assets.len() > 1 {
                let bn = Rect::from_min_size(tr.min + Vec2::new(5.0, 5.0), Vec2::new(22.0, 16.0));
                ui.painter().rect_filled(bn, CornerRadius::same(5), Color32::from_rgba_unmultiplied(8, 12, 22, 185));
                ui.painter().text(bn.center(), Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(8.8), Color32::WHITE);
            }
            let name = if a.name.is_empty() { &a.file } else { &a.name };
            let tx = r.left() + 112.0;
            ui.painter().text(egui::pos2(tx, r.top() + 27.0), Align2::LEFT_CENTER, theme::truncate(name, 13), theme::bold_font(13.2), TEXT);
            ui.painter().text(egui::pos2(tx, r.top() + 47.0), Align2::LEFT_CENTER, format!("{}×{} · {:.0} fps", a.width, a.height, if a.fps > 0.5 { a.fps } else { 30.0 }), FontId::proportional(10.4), MUTED);
            let ratio = ratio_label(a.width, a.height);
            let mut x = tx;
            for tag in [ratio, "含原声".to_string()] {
                let tw = 10.0 + tag.chars().count() as f32 * 8.6 + 4.0;
                let cr = Rect::from_min_size(egui::pos2(x, r.top() + 62.0), Vec2::new(tw, 19.0));
                ui.painter().rect_filled(cr, CornerRadius::same(6), Color32::from_rgb(239, 243, 249));
                ui.painter().text(cr.center(), Align2::CENTER_CENTER, &tag, FontId::proportional(9.2), Color32::from_rgb(96, 104, 122));
                x += tw + 5.0;
            }
            if has_seg {
                let n = self.project.segments.iter().filter(|s| s.asset_index == i).count();
                let tag = format!("{} 段画面", n);
                let tw = 10.0 + tag.chars().count() as f32 * 8.6 + 4.0;
                let cr = Rect::from_min_size(egui::pos2(tx, r.top() + 86.0), Vec2::new(tw, 19.0));
                ui.painter().rect_filled(cr, CornerRadius::same(6), Color32::from_rgb(239, 243, 249));
                ui.painter().text(cr.center(), Align2::CENTER_CENTER, &tag, FontId::proportional(9.2), Color32::from_rgb(96, 104, 122));
            }
            if resp.clicked() {
                click_asset = Some(i);
            }
            ui.add_space(8.0);
        }
        if let Some(i) = click_asset {
            if let Some(seg) = self.project.segments.iter().find(|s| s.asset_index == i) {
                self.selected_segment = Some(seg.id.clone());
            }
            self.selected_caption = None;
            self.selected_title = None;
            self.right_tab = 1;
        }
    }

    fn thumb_for(&mut self, asset_index: usize, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        let (_, path) = self.thumb_paths.get(&asset_index)?.first()?.clone();
        let key = path.to_string_lossy().to_string();
        self.load_texture_file(ctx, &key, &path)
    }

    fn load_texture_file(&mut self, ctx: &egui::Context, key: &str, path: &Path) -> Option<egui::TextureHandle> {
        if let Some(t) = self.thumb_textures.get(key) {
            return Some(t.clone());
        }
        let img = image::open(path).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
        let tex = ctx.load_texture(format!("ed_tex_{}", self.thumb_textures.len()), color, egui::TextureOptions::LINEAR);
        self.thumb_textures.insert(key.to_string(), tex.clone());
        Some(tex)
    }

    fn left_music(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(theme::bold("音乐", 16.0, TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::action_pill(ui, if self.project.music.is_some() { "更换音乐" } else { "添加音乐" }, Some(icons::plus), None, 30.0, theme::PillKind::Primary).clicked() {
                    self.pick_music_file();
                }
            });
        });
        ui.add_space(10.0);
        if let Some(m) = self.project.music.clone() {
            Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 40))).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::new(38.0, 38.0), Sense::hover());
                    ui.painter().rect_filled(ir, CornerRadius::same(11), PRIMARY_SOFT);
                    icons::music(ui.painter(), Rect::from_center_size(ir.center(), Vec2::splat(18.0)), PRIMARY);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("配乐").size(10.5).color(PRIMARY_DARK));
                            theme::chip(ui, "已添加", Color32::from_rgb(36, 100, 72), Color32::from_rgb(232, 246, 238));
                        });
                        ui.label(theme::bold(&theme::truncate(if m.name.is_empty() { &m.file } else { &m.name }, 16), 12.5, TEXT));
                        ui.label(RichText::new(format!("时长 {} · 自动循环", format_time(m.duration))).size(10.0).color(MUTED));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("🗑").size(12.0).color(MUTED)).frame(false)).clicked() {
                            self.project.music = None;
                            self.mark_dirty();
                        }
                    });
                });
                ui.add_space(8.0);
                let mut music = self.project.music.clone().unwrap();
                let mut ch = false;
                ch |= insp_slider(ui, "配乐音量", &mut music.volume, 0.0, 100.0, 1.0, 80.0, |v| format!("{:.0}%", v));
                ch |= insp_slider(ui, "淡入", &mut music.fade_in, 0.0, 8.0, 0.1, 0.5, |v| format!("{:.1}s", v));
                ch |= insp_slider(ui, "淡出", &mut music.fade_out, 0.0, 8.0, 0.1, 0.5, |v| format!("{:.1}s", v));
                if ch {
                    self.project.music = Some(music);
                    self.mark_dirty();
                }
            });
        } else {
            Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::bold("还没有配乐", 12.5, TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("从素材库选择，或直接导入本地音乐；配乐会随成片自动混入。").size(10.5).color(MUTED));
            });
        }
        ui.add_space(14.0);
        ui.label(theme::bold("素材库", 14.0, TEXT));
        ui.add_space(3.0);
        ui.label(RichText::new("一次导入，之后每个工程都能直接复用，不用反复添加。").size(10.5).color(MUTED));
        ui.add_space(8.0);
        if theme::action_pill(ui, "一键扫描本地音乐", Some(icons::search), Some(ui.available_width()), 34.0, theme::PillKind::Primary).clicked() {
            self.scan_editor_music();
        }
        ui.add_space(6.0);
        if theme::action_pill(ui, "导入本地音乐", Some(icons::upload), Some(ui.available_width()), 34.0, theme::PillKind::Ghost).clicked() {
            if let Some(p) = pick_audio_file() {
                let path = p.to_string_lossy().to_string();
                match library::add_library_item(&self.paths, "audio", &path) {
                    Ok(_) => {
                        self.refresh_editor_library();
                        self.start_music_import(path);
                    }
                    Err(e) => self.toast(format!("导入失败：{e}"), false),
                }
            } else {
                self.srt_input_open = false;
                self.toast("可把音频文件拖入素材库，或在 Windows 上选择文件", false);
            }
        }
        ui.add_space(6.0);
        ui.label(RichText::new("扫描会检查系统音乐、下载、桌面等常用目录；也可以手动添加 mp3 / wav / flac / m4a / aac / ogg。").size(9.8).color(FAINT));
        ui.add_space(12.0);
        let mut items: Vec<LibraryItem> = self.library_items.iter().filter(|i| i.kind == "audio").cloned().collect();
        match self.music_sort.as_str() {
            "name" => items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            "dur" => items.sort_by(|a, b| b.duration.partial_cmp(&a.duration).unwrap_or(std::cmp::Ordering::Equal)),
            "size" => items.sort_by(|a, b| b.size.cmp(&a.size)),
            _ => items.sort_by(|a, b| b.added_at.cmp(&a.added_at)),
        }
        ui.horizontal(|ui| {
            ui.label(theme::bold(&format!("素材库 {}", items.len()), 12.0, TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let cur = match self.music_sort.as_str() { "name" => "名称", "dur" => "时长", "size" => "大小", _ => "最近添加" };
                egui::ComboBox::from_id_salt("ed_music_sort").selected_text(RichText::new(cur).size(10.5).color(TEXT2)).width(78.0).show_ui(ui, |ui| {
                    for (k, l) in [("added", "最近添加"), ("name", "名称"), ("dur", "时长"), ("size", "大小")] {
                        if ui.selectable_label(self.music_sort == k, l).clicked() { self.music_sort = k.to_string(); }
                    }
                });
                ui.label(RichText::new("排序").size(10.0).color(MUTED));
            });
        });
        ui.add_space(6.0);
        if items.is_empty() {
            ui.label(RichText::new("素材库里暂时没有音频。点上方按钮扫描或导入。").size(11.0).color(FAINT));
        }
        let mut use_item: Option<LibraryItem> = None;
        let mut remove_id: Option<String> = None;
        let mut audition_item: Option<String> = None;
        for it in &items {
            Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(13)).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::new(34.0, 34.0), Sense::hover());
                    ui.painter().rect_filled(ir, CornerRadius::same(10), Color32::from_rgb(244, 246, 250));
                    icons::music(ui.painter(), Rect::from_center_size(ir.center(), Vec2::splat(16.0)), Color32::from_rgb(100, 110, 130));
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(theme::bold(&theme::truncate(&it.name, 16), 11.8, TEXT));
                        ui.label(RichText::new(format!("{} · {}", format_time(it.duration), fmt_size(it.size))).size(9.8).color(MUTED));
                        ui.label(RichText::new(format!("文件 {} · 入库 {}", theme::truncate(&it.file, 14), fmt_date_ms(it.added_at))).size(9.0).color(FAINT));
                    });
                });
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    if theme::action_pill(ui, "试听", Some(icons::play), None, 26.0, theme::PillKind::Soft).clicked() {
                        audition_item = Some(it.source_path.clone());
                    }
                    if theme::action_pill(ui, "设为配乐", Some(icons::music), None, 26.0, theme::PillKind::Soft).clicked() {
                        use_item = Some(it.clone());
                    }
                });
                ui.add_space(3.0);
                if ui.add(egui::Button::new(RichText::new("移除").size(10.5).color(Color32::from_rgb(180, 64, 52))).frame(false)).clicked() {
                    remove_id = Some(it.id.clone());
                }
            });
            ui.add_space(7.0);
        }
        if let Some(path) = audition_item {
            open_media_file(&path);
        }
        if let Some(it) = use_item {
            self.start_music_import_library(it);
        }
        if let Some(id) = remove_id {
            let _ = library::remove_library_item(&self.paths, &id);
            self.refresh_editor_library();
        }
        if !self.music_path_input.trim().is_empty() {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.music_path_input).hint_text("音频文件路径").desired_width(ui.available_width() - 42.0));
                if theme::soft_button(ui, "使用").clicked() {
                    let p = self.music_path_input.trim().trim_matches('"').to_string();
                    if !p.is_empty() { self.start_music_import(p); }
                }
            });
        }
    }

    fn pick_music_file(&mut self) {
        if let Some(p) = pick_audio_file() {
            let path = p.to_string_lossy().to_string();
            match library::add_library_item(&self.paths, "audio", &path) {
                Ok(_) => self.refresh_editor_library(),
                Err(_) => {}
            }
            self.start_music_import(path);
        } else {
            self.toast("当前系统没有原生选择器，可在下方输入音频路径；Windows 上会自动打开选择器", false);
        }
    }

    fn scan_editor_music(&mut self) {
        match library::scan_local_media(&self.paths, "audio") {
            Ok(list) => {
                let n = list.len();
                let mut added = 0usize;
                for c in list {
                    if library::add_library_item(&self.paths, "audio", &c.path).is_ok() {
                        added += 1;
                    }
                }
                self.refresh_editor_library();
                if added > 0 {
                    self.toast(format!("已从本地找到并加入素材库 {added} 首音乐"), true);
                } else if n == 0 {
                    self.toast("常用目录里没有发现新的音频文件", false);
                } else {
                    self.toast("发现的音乐都已经在素材库里了", true);
                }
            }
            Err(e) => self.toast(format!("扫描失败：{e}"), false),
        }
    }

    fn start_music_import(&mut self, src: String) {
        let paths = self.paths.clone();
        let bus = self.bus.clone();
        let pid = self.project.id.clone();
        std::thread::spawn(move || {
            let result = services::import_music(&paths, &pid, &src);
            bus.push(AppEvent::MusicSelected { project_id: pid, source: src, result });
        });
    }

    fn start_music_import_library(&mut self, item: LibraryItem) {
        let dir = match self.paths.library_dir() {
            Ok(d) => d,
            Err(e) => {
                self.toast(e, false);
                return;
            }
        };
        let full = dir.join(&item.file);
        self.start_music_import(full.to_string_lossy().to_string());
    }

    fn left_captions(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(theme::bold("字幕", 16.0, TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::chip(ui, &format!("{} 条", self.project.captions.len()), MUTED, Color32::from_rgb(244, 246, 250));
            });
        });
        ui.add_space(10.0);
        if theme::action_pill(ui, "在播放头添加字幕", Some(icons::plus), Some(ui.available_width()), 36.0, theme::PillKind::Primary).clicked() {
            let total = timeline_duration(&self.project).max(0.2);
            let start = self.playhead.clamp(0.0, total);
            let end = (start + 2.5).min(total).max(start + 0.2);
            let cap = Caption { id: paths::new_id("cap"), start, end, text: "新字幕".into(), text2: None };
            self.project.captions.push(cap.clone());
            self.selected_caption = Some(cap.id.clone());
            self.selected_segment = None;
            self.selected_title = None;
            self.right_tab = 4;
            self.mark_dirty();
        }
        ui.add_space(8.0);
        let half = (ui.available_width() - 8.0) * 0.5;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if theme::action_pill(ui, "导入 SRT", Some(icons::upload), Some(half), 30.0, theme::PillKind::Ghost).clicked() {
                #[cfg(windows)]
                {
                    if let Some(p) = rfd::FileDialog::new().set_title("导入 SRT 字幕").add_filter("SRT 字幕", &["srt"]).pick_file() {
                        self.import_srt_path(&p.to_string_lossy());
                    }
                }
                #[cfg(not(windows))]
                {
                    self.srt_input_open = !self.srt_input_open;
                }
            }
            if theme::action_pill(ui, "导出 SRT", Some(icons::download), Some(half), 30.0, theme::PillKind::Ghost).clicked() {
                self.export_srt();
            }
        });
        if self.srt_input_open {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.srt_path).hint_text("SRT 文件路径").desired_width(ui.available_width() - 42.0));
                if theme::soft_button(ui, "导入").clicked() {
                    let p = self.srt_path.clone();
                    self.import_srt_path(&p);
                }
            });
        }
        ui.add_space(8.0);
        if theme::action_pill(ui, "查找替换 / 时间平移", Some(icons::search), Some(ui.available_width()), 30.0, theme::PillKind::Ghost).clicked() {
            self.cap_tools_open = !self.cap_tools_open;
        }
        if self.cap_tools_open {
            let mut do_replace = false;
            let mut shift_req = 0.0_f64;
            Frame::new()
                .fill(Color32::from_rgb(249, 250, 252))
                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 14)))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let w = ((ui.available_width() - 8.0) * 0.5).max(60.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.add(egui::TextEdit::singleline(&mut self.cap_find).hint_text("查找文字").desired_width(w));
                        ui.add(egui::TextEdit::singleline(&mut self.cap_replace).hint_text("替换为").desired_width(w));
                    });
                    ui.add_space(6.0);
                    if theme::soft_button(ui, "全部替换").clicked() { do_replace = true; }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        ui.label(RichText::new("整体平移").size(10.0).color(MUTED));
                        for (label, d) in [("-1s", -1.0_f64), ("-0.1s", -0.1), ("+0.1s", 0.1), ("+1s", 1.0)] {
                            let b = egui::Button::new(RichText::new(label).size(9.5).color(PRIMARY_DARK))
                                .fill(SURFACE)
                                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 60)))
                                .corner_radius(CornerRadius::same(6));
                            if ui.add(b).clicked() { shift_req = d; }
                        }
                    });
                });
            if do_replace {
                let find = self.cap_find.clone();
                if find.is_empty() {
                    self.toast("先输入要查找的文字", false);
                } else {
                    let rep = self.cap_replace.clone();
                    let mut n = 0usize;
                    for c in self.project.captions.iter_mut() {
                        let a = c.text.matches(&find).count();
                        if a > 0 { c.text = c.text.replace(&find, &rep); n += a; }
                        if let Some(t2) = c.text2.as_mut() {
                            let b = t2.matches(&find).count();
                            if b > 0 { *t2 = t2.replace(&find, &rep); n += b; }
                        }
                    }
                    if n > 0 {
                        self.mark_dirty();
                        self.toast(format!("已替换 {n} 处字幕"), true);
                    } else {
                        self.toast("没有找到匹配的字幕文字", false);
                    }
                }
            }
            if shift_req != 0.0 {
                if self.project.captions.is_empty() {
                    self.toast("还没有字幕可平移", false);
                } else {
                    let total = timeline_duration(&self.project);
                    let min_s = self.project.captions.iter().map(|c| c.start).fold(f64::INFINITY, f64::min);
                    let max_e = self.project.captions.iter().map(|c| c.end).fold(f64::NEG_INFINITY, f64::max);
                    let bound = total.max(max_e);
                    let d = if shift_req < 0.0 { shift_req.max(-min_s) } else { shift_req.min((bound - max_e).max(0.0)) };
                    if d.abs() < 1e-6 {
                        self.toast(if shift_req > 0.0 { "已到时间线末尾，无法继续右移" } else { "已到时间线开头，无法继续左移" }, false);
                    } else {
                        for c in self.project.captions.iter_mut() {
                            c.start = (c.start + d).clamp(0.0, bound);
                            c.end = (c.end + d).clamp(c.start + 0.05, bound);
                        }
                        self.mark_dirty();
                        self.toast(format!("字幕已整体平移 {}{:.1}s", if d > 0.0 { "+" } else { "" }, d), true);
                    }
                }
            }
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(theme::bold(&format!("全部字幕 {}", self.project.captions.len()), 12.0, TEXT2));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("点选后在右侧编辑").size(10.0).color(FAINT));
            });
        });
        ui.add_space(5.0);
        if self.project.captions.is_empty() {
            Frame::new().fill(Color32::from_rgb(249, 250, 252)).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 14))).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::bold("还没有字幕", 12.0, TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("点上方按钮会在播放头处新建一条，并在右侧编辑文字、时间与样式。").size(10.3).color(MUTED));
            });
        }
        let caps = self.project.captions.clone();
        let mut select: Option<String> = None;
        for c in &caps {
            let sel = self.selected_caption.as_deref() == Some(c.id.as_str());
            let w = ui.available_width();
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 42.0), Sense::click());
            let bg = if sel { Color32::from_rgb(240, 246, 255) } else if resp.hovered() { Color32::from_rgb(250, 251, 253) } else { SURFACE };
            let bd = if sel { Color32::from_rgba_unmultiplied(46, 107, 255, 150) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 14) };
            ui.painter().rect(r, CornerRadius::same(10), bg, Stroke::new(1.0, bd), egui::StrokeKind::Inside);
            let tc = format!("{} → {}", fmt_timecode(c.start), fmt_timecode(c.end));
            ui.painter().text(r.left_top() + Vec2::new(9.0, 10.0), Align2::LEFT_CENTER, tc, FontId::monospace(8.8), Color32::from_rgb(46, 107, 255));
            let txt = c.text.replace('\n', " ");
            ui.painter().text(r.left_top() + Vec2::new(9.0, 27.0), Align2::LEFT_CENTER, theme::truncate(&txt, 15), FontId::proportional(11.5), TEXT);
            if c.text2.as_deref().map(|t| !t.trim().is_empty()).unwrap_or(false) {
                ui.painter().circle_filled(egui::pos2(r.right() - 12.0, r.center().y), 3.0, PRIMARY);
            }
            if resp.clicked() { select = Some(c.id.clone()); }
            ui.add_space(5.0);
        }
        if let Some(id) = select {
            self.selected_caption = Some(id.clone());
            self.selected_segment = None;
            self.selected_title = None;
            self.right_tab = 4;
            if let Some(c) = self.project.captions.iter().find(|x| x.id == id) {
                self.playhead = c.start.clamp(0.0, timeline_duration(&self.project).max(0.0));
            }
        }
        ui.add_space(8.0);
        left_tip(ui, "自动识别字幕（Whisper 本地转写）已列入路线图；当前可以手动添加、导入 SRT 或粘贴文稿逐条校对。");
    }

    fn left_titles(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(theme::bold("标题", 16.0, TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::chip(ui, &format!("{} 条", self.project.titles.len()), PRIMARY_DARK, PRIMARY_SOFT);
            });
        });
        ui.add_space(10.0);
        let templates: [(&str, &str, &str); 4] = [
            ("hero", "居中大标题", "大字上浮，开场点题"),
            ("lower", "左下标语", "深色底条，讲解字幕"),
            ("tag", "角标标签", "圆角小标，轻量标注"),
            ("quote", "底部金句", "居中金句，缩放强调"),
        ];
        let cw = (ui.available_width() - 8.0) * 0.5;
        let mut add_preset: Option<&str> = None;
        for chunk in templates.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (id, title, desc) in chunk {
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, 54.0), Sense::click());
                    let hovered = resp.hovered();
                    ui.painter().rect(r, CornerRadius::same(13), if hovered { Color32::from_rgb(248, 251, 255) } else { SURFACE }, Stroke::new(1.0, if hovered { Color32::from_rgba_unmultiplied(46, 107, 255, 90) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 16) }), egui::StrokeKind::Inside);
                    let ir = Rect::from_min_size(r.min + Vec2::new(7.0, 7.0), Vec2::new(34.0, 40.0));
                    ui.painter().rect_filled(ir, CornerRadius::same(9), PRIMARY_SOFT);
                    ui.painter().text(egui::pos2(ir.center().x, ir.top() + 14.0), Align2::CENTER_CENTER, "T", theme::bold_font(13.0), PRIMARY);
                    let short = match *id { "hero" => "居中", "lower" => "左下", "tag" => "角标", _ => "底部" };
                    ui.painter().text(egui::pos2(ir.center().x, ir.top() + 30.0), Align2::CENTER_CENTER, short, FontId::proportional(7.6), PRIMARY_DARK);
                    ui.painter().text(egui::pos2(ir.right() + 6.0, r.top() + 15.0), Align2::LEFT_CENTER, *title, theme::bold_font(11.0), TEXT);
                    let (d1, d2) = desc.split_once('，').unwrap_or((desc, ""));
                    ui.painter().text(egui::pos2(ir.right() + 6.0, r.top() + 30.0), Align2::LEFT_CENTER, format!("{}，", d1), FontId::proportional(8.6), MUTED);
                    ui.painter().text(egui::pos2(ir.right() + 6.0, r.top() + 41.0), Align2::LEFT_CENTER, d2, FontId::proportional(8.6), MUTED);
                    if resp.clicked() { add_preset = Some(*id); }
                }
            });
            ui.add_space(8.0);
        }
        if let Some(id) = add_preset {
            let t = make_title_from_preset(id, self.playhead, timeline_duration(&self.project));
            self.project.titles.push(t.clone());
            self.selected_title = Some(t.id);
            self.selected_caption = None;
            self.mark_dirty();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(theme::bold(&format!("全部标题 {}", self.project.titles.len()), 12.0, TEXT2));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("点选后在下方编辑").size(10.0).color(FAINT));
            });
        });
        ui.add_space(6.0);
        if self.project.titles.is_empty() {
            Frame::new().fill(Color32::from_rgb(249, 250, 252)).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 14))).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::bold("还没有标题", 12.0, TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("点击上方任一模板即可在播放头处创建，并在这里直接改文字、位置和动画。").size(10.2).color(MUTED));
            });
        }
        let titles = self.project.titles.clone();
        let mut select: Option<String> = None;
        let mut delete: Option<String> = None;
        let mut pending: Option<TitleLayer> = None;
        let total = timeline_duration(&self.project).max(0.5);
        for t in &titles {
            let sel = self.selected_title.as_deref() == Some(t.id.as_str());
            let frame = Frame::new().fill(if sel { Color32::from_rgb(247, 250, 255) } else { SURFACE }).stroke(Stroke::new(if sel { 1.4 } else { 1.0 }, if sel { Color32::from_rgba_unmultiplied(46, 107, 255, 170) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 16) })).corner_radius(CornerRadius::same(13)).inner_margin(Margin::same(10));
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                let (h, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                let br = Rect::from_min_size(h.min, Vec2::splat(26.0));
                ui.painter().rect_filled(br, CornerRadius::same(8), PRIMARY_SOFT);
                ui.painter().text(br.center(), Align2::CENTER_CENTER, "T", theme::bold_font(12.0), PRIMARY);
                ui.painter().text(egui::pos2(br.right() + 7.0, h.top() + 10.0), Align2::LEFT_CENTER, theme::bold(&theme::truncate(&t.text, 14), 11.8, TEXT).text(), theme::bold_font(11.8), TEXT);
                ui.painter().text(egui::pos2(br.right() + 7.0, h.top() + 25.0), Align2::LEFT_CENTER, format!("{} → {}", fmt_timecode(t.start), fmt_timecode(t.end)), FontId::monospace(8.8), MUTED);
                let del_r = Rect::from_center_size(egui::pos2(h.right() - 10.0, h.center().y), Vec2::splat(24.0));
                let del_resp = ui.interact(del_r, ui.id().with(("ttl_del", &t.id)), Sense::click());
                icons::trash(ui.painter(), Rect::from_center_size(del_r.center(), Vec2::splat(14.0)), if del_resp.hovered() { Color32::from_rgb(190, 64, 52) } else { FAINT });
                if del_resp.clicked() {
                    delete = Some(t.id.clone());
                } else if resp.clicked() {
                    select = Some(t.id.clone());
                }
                if sel {
                    ui.add_space(4.0);
                    let mut cur = t.clone();
                    let mut ch = false;
                    ui.add_space(4.0);
                    ch |= ui.add(egui::TextEdit::multiline(&mut cur.text).hint_text("主标题").desired_rows(2).desired_width(f32::INFINITY)).changed();
                    ui.add_space(5.0);
                    ch |= ui.add(egui::TextEdit::singleline(&mut cur.subtext).hint_text("副标题 / 补充说明（可选）").desired_width(f32::INFINITY)).changed();
                    ui.add_space(6.0);
                    let hw = (ui.available_width() - 8.0) * 0.5;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.vertical(|ui| {
                            ui.set_width(hw);
                            ui.label(RichText::new("开始").size(9.5).color(MUTED));
                            let mut v = cur.start;
                            if ui.add_sized([hw, 26.0], egui::DragValue::new(&mut v).speed(0.1).range(0.0..=total).fixed_decimals(1)).changed() {
                                cur.start = v;
                                ch = true;
                            }
                        });
                        ui.vertical(|ui| {
                            ui.set_width(hw);
                            ui.label(RichText::new("结束").size(9.5).color(MUTED));
                            let mut v = cur.end;
                            if ui.add_sized([hw, 26.0], egui::DragValue::new(&mut v).speed(0.1).range(0.0..=(total + 5.0)).fixed_decimals(1)).changed() {
                                cur.end = v;
                                ch = true;
                            }
                        });
                    });
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        if mini_chip(ui, "起点 = 播放头", false).clicked() { cur.start = self.playhead.clamp(0.0, total); ch = true; }
                        if mini_chip(ui, "终点 = 播放头", false).clicked() { cur.end = self.playhead.clamp(0.0, total); ch = true; }
                    });
                    if cur.end < cur.start + 0.2 { cur.end = cur.start + 0.2; }
                    ui.add_space(8.0);
                    ui.label(RichText::new("套用样式").size(10.0).color(MUTED));
                    ui.add_space(3.0);
                    let tpls = [("hero", "居中大标题"), ("lower", "左下标语"), ("tag", "角标标签"), ("quote", "底部金句")];
                    for pair in tpls.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let bw = (ui.available_width() - 6.0) * 0.5;
                            for (id, label) in pair {
                                if chip_button(ui, label, false, bw).clicked() {
                                    apply_title_preset(&mut cur, id);
                                    ch = true;
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new("位置").size(10.0).color(MUTED));
                    ui.add_space(3.0);
                    let spots = [("tl", "左上", 20.0, 16.0), ("tc", "上中", 50.0, 14.0), ("tr", "右上", 80.0, 16.0), ("ml", "左中", 20.0, 50.0), ("mc", "居中", 50.0, 44.0), ("mr", "右中", 80.0, 50.0), ("bl", "左下", 24.0, 82.0), ("bc", "下中", 50.0, 84.0), ("br", "右下", 76.0, 82.0)];
                    for row in spots.chunks(3) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let bw = (ui.available_width() - 10.0) / 3.0;
                            for (_, label, sx, sy) in row {
                                let is_sel = (cur.x - sx).abs() < 0.5 && (cur.y - sy).abs() < 0.5;
                                if chip_button(ui, label, is_sel, bw).clicked() {
                                    cur.x = *sx; cur.y = *sy; ch = true;
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }
                    ui.add_space(2.0);
                    ch |= insp_slider(ui, "水平位置", &mut cur.x, 0.0, 100.0, 0.1, 50.0, |v| format!("{:.0}%", v));
                    ch |= insp_slider(ui, "垂直位置", &mut cur.y, 0.0, 100.0, 0.1, 40.0, |v| format!("{:.0}%", v));
                    ch |= insp_slider(ui, "字号", &mut cur.size, 2.2, 18.0, 0.1, 6.0, |v| format!("{:.1}", v));
                    ui.add_space(4.0);
                    ui.label(RichText::new("对齐").size(10.0).color(MUTED));
                    ui.add_space(2.0);
                    ch |= seg_big(ui, &mut cur.align, &[("left", "左"), ("center", "居中"), ("right", "右")], 28.0);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let mut b = cur.bold;
                        if ui.checkbox(&mut b, RichText::new("粗体").size(11.0).color(TEXT2)).changed() { cur.bold = b; ch = true; }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("文字色").size(10.0).color(MUTED));
                        if color_swatch(ui, &cur.color).clicked() {
                            cur.color = next_color(&cur.color, &["#FFFFFF", "#111318", "#F5C56B", "#7FB2FF", "#FF7A9C", "#5FE0C4"]);
                            ch = true;
                        }
                        let mut col = cur.color.clone();
                        if ui.add(egui::TextEdit::singleline(&mut col).desired_width(76.0).font(FontId::monospace(9.5))).changed() {
                            if parse_hex_color(&col).is_some() { cur.color = col; ch = true; }
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("底框色").size(10.0).color(MUTED));
                        if color_swatch(ui, &cur.bg_color).clicked() {
                            cur.bg_color = next_color(&cur.bg_color, &["#0B1220", "#14265A", "#111318", "#2B1E16", "#1B3A2E"]);
                            ch = true;
                        }
                        let mut bgc = cur.bg_color.clone();
                        if ui.add(egui::TextEdit::singleline(&mut bgc).desired_width(76.0).font(FontId::monospace(9.5))).changed() {
                            if parse_hex_color(&bgc).is_some() { cur.bg_color = bgc; ch = true; }
                        }
                    });
                    ui.add_space(4.0);
                    ch |= insp_slider(ui, "底框浓度", &mut cur.bg_opacity, 0.0, 100.0, 1.0, 0.0, |v| format!("{:.0}%", v));
                    ui.add_space(5.0);
                    ui.label(RichText::new("入场").size(10.0).color(MUTED));
                    ui.add_space(2.0);
                    ch |= chip_line(ui, &[("none", "无"), ("fade", "淡入"), ("rise", "上浮"), ("scale", "缩放")], &mut cur.enter);
                    ui.add_space(5.0);
                    ui.label(RichText::new("出场").size(10.0).color(MUTED));
                    ui.add_space(2.0);
                    ch |= chip_line(ui, &[("none", "无"), ("fade", "淡出"), ("rise", "上浮"), ("scale", "缩放")], &mut cur.exit);
                    ui.add_space(4.0);
                    ch |= insp_slider(ui, "动画时长", &mut cur.anim_duration, 0.15, 1.2, 0.05, 0.45, |v| format!("{:.2}s", v));
                    ui.add_space(6.0);
                    if ui.add(egui::Button::new(RichText::new("删除标题").size(10.5).color(Color32::from_rgb(186, 64, 52))).frame(false)).clicked() {
                        delete = Some(cur.id.clone());
                    }
                    if ch { pending = Some(cur); }
                }
            });
            ui.add_space(7.0);
        }
        if let Some(t) = pending {
            if let Some(dst) = self.project.titles.iter_mut().find(|x| x.id == t.id) {
                *dst = t;
            }
            self.mark_dirty();
        }
        if let Some(id) = delete {
            self.project.titles.retain(|t| t.id != id);
            if self.selected_title.as_deref() == Some(id.as_str()) {
                self.selected_title = None;
            }
            self.mark_dirty();
        }
        if let Some(id) = select {
            self.selected_title = Some(id);
            self.selected_caption = None;
        }
        ui.add_space(6.0);
        left_tip(ui, "标题保存后会立即出现在预览里；也可以直接在画面上拖动或点选标题微调位置。");
    }

    fn left_motion(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(theme::bold("运镜", 16.0, TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::chip(ui, "自动跟随点击", PRIMARY_DARK, PRIMARY_SOFT);
            });
        });
        ui.add_space(10.0);
        let mut zoom = self.project.zoom.clone();
        let mut ch = false;
        Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ch |= theme::switch_row(ui, "自动运镜", "点击时推近到焦点，停留后缓缓回落", &mut zoom.enabled);
        });
        if ch {
            self.project.zoom = zoom.clone();
            self.mark_dirty();
        }
        ui.add_space(12.0);
        ui.label(theme::bold("运镜节奏", 12.0, Color32::from_rgb(36, 84, 199)));
        ui.add_space(6.0);
        let presets: [(&str, &str, &str, f64, f64, &str); 3] = [
            ("讲解型", "1.8× · 停留 3.2s", "gentle", 1.8, 3.2, "柔和"),
            ("教程型", "1.9× · 停留 2.4s", "silky", 1.9, 2.4, "丝滑"),
            ("快节奏", "2.1× · 停留 1.6s", "snappy", 2.1, 1.6, "迅捷"),
        ];
        for (name, sub, easing, scale, dwell, tag) in presets {
            let sel = zoom.mode == "classic" && (zoom.scale - scale).abs() < 0.05 && (zoom.dwell - dwell).abs() < 0.08 && zoom.easing == easing;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
            ui.painter().rect(r, CornerRadius::same(11), if sel { Color32::from_rgb(240, 246, 255) } else if resp.hovered() { Color32::from_rgb(249, 251, 255) } else { SURFACE }, Stroke::new(1.0, if sel { Color32::from_rgba_unmultiplied(46, 107, 255, 120) } else { BORDER }), egui::StrokeKind::Inside);
            ui.painter().text(egui::pos2(r.left() + 12.0, r.top() + 16.0), Align2::LEFT_CENTER, name, theme::bold_font(11.5), TEXT);
            ui.painter().text(egui::pos2(r.left() + 12.0, r.top() + 32.0), Align2::LEFT_CENTER, sub, FontId::proportional(9.3), MUTED);
            let tag_r = Rect::from_center_size(egui::pos2(r.right() - 24.0, r.center().y), Vec2::new(32.0, 20.0));
            ui.painter().rect_filled(tag_r, CornerRadius::same(10), if sel { PRIMARY } else { Color32::from_rgb(244, 246, 250) });
            ui.painter().text(tag_r.center(), Align2::CENTER_CENTER, tag, theme::bold_font(9.2), if sel { Color32::WHITE } else { MUTED });
            if resp.clicked() && !sel {
                zoom.enabled = true;
                zoom.mode = "classic".into();
                zoom.scale = scale;
                zoom.dwell = dwell;
                zoom.easing = easing.into();
                self.project.zoom = zoom.clone();
                self.mark_dirty();
            }
            ui.add_space(6.0);
        }
        ui.add_space(6.0);
        let sessions = zoom_sessions(&self.project);
        ui.horizontal(|ui| {
            ui.label(theme::bold(&format!("本片运镜 {}", sessions.len()), 12.0, TEXT2));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if mini_chip(ui, "＋ 居中聚焦点", false).clicked() {
                    self.add_click_marker(0.5, 0.5);
                }
            });
        });
        ui.add_space(6.0);
        if theme::action_pill(ui, "在预览画面上拾取焦点", Some(icons::sliders), Some(ui.available_width()), 32.0, theme::PillKind::Ghost).clicked() {
            self.focus_pick = !self.focus_pick;
            if self.focus_pick {
                self.toast("拾取焦点：在预览画面上点一下要推近的位置", true);
            }
        }
        ui.add_space(8.0);
        if sessions.is_empty() {
            Frame::new().fill(Color32::from_rgb(249, 250, 252)).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(13)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::bold("还没有运镜会话", 11.8, TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("开启自动运镜后，点击记录会按时间合并成运镜段；也可以在上方添加一次居中聚焦。").size(10.0).color(MUTED));
            });
        }
        for (i, s) in sessions.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
            ui.painter().rect(r, CornerRadius::same(11), SURFACE, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
            ui.painter().text(egui::pos2(r.left() + 14.0, r.center().y), Align2::LEFT_CENTER, format!("{:02}", i + 1), FontId::monospace(9.0), FAINT);
            let title = if s.count == 1 { "单次点击推近".to_string() } else { format!("{} 次点击连续运镜", s.count) };
            ui.painter().text(egui::pos2(r.left() + 34.0, r.top() + 18.0), Align2::LEFT_CENTER, title, theme::bold_font(11.3), TEXT);
            ui.painter().text(egui::pos2(r.left() + 34.0, r.top() + 35.0), Align2::LEFT_CENTER, format!("{} · 停留 {:.1}s", fmt_timecode(s.start), zoom.dwell), FontId::proportional(9.3), MUTED);
            ui.painter().text(egui::pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, format!("{:.1}×", zoom.scale), theme::bold_font(11.0), PRIMARY_DARK);
            if resp.clicked() {
                self.playhead = s.start.clamp(0.0, timeline_duration(&self.project));
            }
            ui.add_space(6.0);
        }
        ui.add_space(4.0);
        left_tip(ui, "每次点击都会生成一段推近，停留结束后缓缓回落到全景。可在右侧「运镜」里精细调整风格与缓动。");
    }

    fn left_scenes(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(theme::bold("场景", 16.0, TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::chip(ui, &self.project.scene.ratio.clone(), MUTED, Color32::from_rgb(244, 246, 250));
            });
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(theme::bold(&format!("场景预设 {}", SCENE_PRESET_LIST.len()), 12.0, TEXT2));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("我的预设 {}/12", self.user_scenes.len())).size(9.8).color(FAINT));
            });
        });
        ui.add_space(6.0);
        let cw = (ui.available_width() - 8.0) * 0.5;
        let mut apply_id: Option<String> = None;
        for chunk in SCENE_PRESET_LIST.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (id, name) in chunk {
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, 112.0), Sense::click());
                    let mut test = Scene::default();
                    apply_scene_preset(&mut test, id);
                    let sel = self.project.scene.ratio == test.ratio && (self.project.scene.padding - test.padding).abs() < 0.05 && self.project.scene.frame == test.frame && self.project.scene.bg_name == test.bg_name;
                    let hovered = resp.hovered();
                    ui.painter().rect(r, CornerRadius::same(13), SURFACE, Stroke::new(if sel { 1.5 } else { 1.0 }, if sel { PRIMARY } else if hovered { Color32::from_rgba_unmultiplied(46, 107, 255, 80) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 18) }), egui::StrokeKind::Inside);
                    let prev = Rect::from_min_size(r.min + Vec2::new(5.0, 5.0), Vec2::new(cw - 10.0, 64.0));
                    let c1 = parse_hex_color(&test.bg_from).unwrap_or(Color32::from_rgb(30, 44, 90));
                    let c2 = parse_hex_color(&test.bg_to).unwrap_or(Color32::from_rgb(10, 14, 30));
                    paint_grad_mesh(ui.painter(), prev, c1, c2, test.bg_angle);
                    // 内部留白示意
                    let inner = prev.shrink2(Vec2::new(prev.width() * 0.14, prev.height() * 0.13));
                    let inner = match test.ratio.as_str() {
                        "9:16" | "3:4" | "1:2.39" => Rect::from_center_size(prev.center(), Vec2::new(prev.height() * 0.5, prev.height() * 0.7)),
                        "1:1" => Rect::from_center_size(prev.center(), Vec2::new(prev.height() * 0.62, prev.height() * 0.62)),
                        "2.39:1" | "21:9" => Rect::from_center_size(prev.center(), Vec2::new(prev.width() * 0.8, prev.width() * 0.3)),
                        _ => inner,
                    };
                    ui.painter().rect(inner, CornerRadius::same(4), Color32::from_rgba_unmultiplied(255, 255, 255, 70), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 110)), egui::StrokeKind::Inside);
                    if sel {
                        ui.painter().circle_filled(prev.right_top() + Vec2::new(-9.0, 9.0), 7.5, PRIMARY);
                        icons::check(ui.painter(), Rect::from_center_size(prev.right_top() + Vec2::new(-9.0, 9.0), Vec2::splat(10.0)), Color32::WHITE);
                    }
                    ui.painter().text(egui::pos2(r.left() + 9.0, r.top() + 84.0), Align2::LEFT_CENTER, *name, theme::bold_font(10.8), TEXT);
                    ui.painter().text(egui::pos2(r.left() + 9.0, r.top() + 100.0), Align2::LEFT_CENTER, format!("{} · 边距 {:.1}%", test.ratio, test.padding), FontId::proportional(8.1), MUTED);
                    if resp.clicked() { apply_id = Some((*id).to_string()); }
                }
            });
            ui.add_space(8.0);
        }
        if let Some(id) = apply_id {
            apply_scene_preset(&mut self.project.scene, &id);
            self.mark_dirty();
            let name = SCENE_PRESET_LIST.iter().find(|(k, _)| *k == id).map(|(_, n)| *n).unwrap_or(id.as_str());
            self.toast(format!("已套用场景预设「{name}」"), true);
        }
        if !self.user_scenes.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new("我的预设").size(10.5).color(MUTED));
            let mut remove: Option<usize> = None;
            let mut use_scene: Option<Scene> = None;
            for (i, (name, scene)) in self.user_scenes.iter().enumerate() {
                ui.horizontal(|ui| {
                    if mini_chip(ui, name, false).clicked() { use_scene = Some(scene.clone()); }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("删除").size(9.5).color(FAINT)).frame(false)).clicked() { remove = Some(i); }
                    });
                });
            }
            if let Some(s) = use_scene {
                self.project.scene = s;
                self.mark_dirty();
                self.toast("已应用我的场景预设", true);
            }
            if let Some(i) = remove {
                self.user_scenes.remove(i);
                services::save_scene_presets(&self.paths, &self.user_scenes);
                self.toast("已删除我的场景预设", true);
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_scene_name).hint_text("给当前场景起个名字").desired_width(ui.available_width() - 46.0));
            if theme::soft_button(ui, "保存").clicked() {
                let name = self.new_scene_name.trim().to_string();
                if name.is_empty() {
                    self.toast("先输入预设名称", false);
                } else if self.user_scenes.len() >= 12 {
                    self.toast("我的预设已满 12 个，先删除一个再保存", false);
                } else {
                    self.user_scenes.push((name.clone(), self.project.scene.clone()));
                    services::save_scene_presets(&self.paths, &self.user_scenes);
                    self.new_scene_name.clear();
                    self.toast(format!("已保存场景预设「{name}」"), true);
                }
            }
        });
        ui.add_space(14.0);
        ui.label(theme::bold("背景色", 12.0, TEXT2));
        ui.add_space(6.0);
        let sw = (ui.available_width() - 5.0 * 6.0) / 6.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for &(name, from, to, angle) in BG_THEMES {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(sw, 34.0), Sense::click());
                if let (Some(c1), Some(c2)) = (parse_hex_color(from), parse_hex_color(to)) {
                    paint_grad_mesh(ui.painter(), r.shrink(2.0), c1, c2, angle);
                }
                let sel = self.project.scene.bg_name == name && self.project.scene.bg_image.is_empty();
                ui.painter().rect(r, CornerRadius::same(8), Color32::TRANSPARENT, Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { PRIMARY } else { Color32::from_rgba_unmultiplied(24, 24, 22, 26) }), egui::StrokeKind::Outside);
                if resp.clicked() {
                    self.project.scene.bg_name = name.to_string();
                    self.project.scene.bg_from = from.to_string();
                    self.project.scene.bg_to = to.to_string();
                    self.project.scene.bg_angle = angle;
                    self.project.scene.bg_image.clear();
                    self.mark_dirty();
                }
            }
        });
        ui.add_space(8.0);
        left_tip(ui, "场景预设会同时调整画布比例、留白与外框；套用后仍可在右侧「画布」继续细调。");
    }

    fn left_assistant(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(theme::bold("星幕助手", 16.0, TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::chip(ui, "本地技能", PRIMARY_DARK, PRIMARY_SOFT);
            });
        });
        ui.add_space(10.0);
        Frame::new().fill(Color32::from_rgb(238, 245, 255)).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 36))).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(13)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                theme::draw_logo_at(ui.painter(), ir);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(theme::bold("每一步都能 Ctrl+Z 撤回", 12.5, TEXT));
                    ui.add_space(2.0);
                    ui.label(RichText::new("这些动作只修改当前工程，不会上传素材。").size(10.3).color(MUTED));
                });
            });
        });
        ui.add_space(12.0);
        ui.label(theme::bold("本地技能", 11.5, TEXT2));
        ui.add_space(2.0);
        ui.label(RichText::new("像一位剪辑助手：直接执行常用处理，可随时撤销。").size(10.0).color(MUTED));
        ui.add_space(8.0);
        let actions: [(&str, &str, theme::IconFn); 5] = [
            ("剪掉开头 1.5 秒", "首段从 1.5 秒开始，其余片段自动前移", icons::timer),
            ("按点击生成章节标记", "间隔超过 8 秒的点击会分章并打上标签", icons::bookmark),
            ("字幕停留 +0.4 秒", "每条字幕结尾顺延 0.4 秒，读起来更从容", icons::captions),
            ("画布统一为 16:9", "横屏发布最稳妥的画幅，保留已有背景", icons::monitor),
            ("恢复完整画面", "清除裁剪、旋转与裁切，还原完整取景", icons::refresh),
        ];
        let mut run: Option<usize> = None;
        for (i, (title, desc, ic)) in actions.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
            ui.painter().rect(r, CornerRadius::same(12), if resp.hovered() { Color32::from_rgb(248, 251, 255) } else { SURFACE }, Stroke::new(1.0, if resp.hovered() { Color32::from_rgba_unmultiplied(46, 107, 255, 70) } else { BORDER }), egui::StrokeKind::Inside);
            let ir = Rect::from_min_size(r.min + Vec2::new(10.0, 12.0), Vec2::splat(24.0));
            ui.painter().rect_filled(ir, CornerRadius::same(8), PRIMARY_SOFT);
            ic(ui.painter(), Rect::from_center_size(ir.center(), Vec2::splat(14.0)), PRIMARY);
            ui.painter().text(egui::pos2(ir.right() + 8.0, r.top() + 18.0), Align2::LEFT_CENTER, *title, theme::bold_font(11.4), TEXT);
            ui.painter().text(egui::pos2(ir.right() + 8.0, r.top() + 34.0), Align2::LEFT_CENTER, theme::truncate(desc, 22), FontId::proportional(9.1), MUTED);
            if resp.clicked() { run = Some(i); }
            ui.add_space(6.0);
        }
        if let Some(i) = run {
            self.run_assistant_action(i);
        }
        ui.add_space(10.0);
        Frame::new().fill(Color32::from_rgb(249, 250, 252)).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(13)).inner_margin(Margin::same(11)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::bold("目前工程", 11.0, TEXT2));
            ui.add_space(3.0);
            ui.label(RichText::new(format!("{} 段画面 · {} 条字幕 · {} 个标题 · {} 次点击", self.project.segments.len(), self.project.captions.len(), self.project.titles.len(), self.project.clicks.iter().filter(|c| c.enabled).count())).size(10.0).color(MUTED));
            ui.add_space(4.0);
            ui.label(RichText::new("所有助手动作都会进入撤销栈，随时可撤回。").size(9.5).color(FAINT));
        });
    }

    fn run_assistant_action(&mut self, idx: usize) {
        match idx {
            0 => {
                let first_asset = self.project.segments.first().map(|s| s.asset_index);
                if let Some(ai) = first_asset {
                    let asset_dur = self.project.asset_at(ai).duration;
                    let mut ok = false;
                    if let Some(seg) = self.project.segments.first_mut() {
                        if seg.start + 1.5 < seg.end.min(asset_dur) - 0.2 {
                            seg.start += 1.5;
                            seg.end = seg.end.min(asset_dur);
                            ok = true;
                        }
                    }
                    if ok {
                        self.mark_dirty();
                        self.toast("已剪掉开头 1.5 秒", true);
                    } else {
                        self.toast("首段太短，剪掉 1.5 秒后就不足 0.2 秒了", false);
                    }
                } else {
                    self.toast("当前工程还没有画面片段", false);
                }
            }
            1 => {
                let mut clicks: Vec<f64> = self.project.clicks.iter().filter(|c| c.enabled).map(|c| c.t).collect();
                clicks.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let mut last = -999.0;
                let mut n = 0usize;
                for t in clicks {
                    if t - last > 8.0 {
                        n += 1;
                        self.project.markers.push(crate::model::Marker { id: paths::new_id("mrk"), t, label: Some(format!("章节 {}", n)) });
                        last = t;
                    }
                }
                if n > 0 {
                    self.mark_dirty();
                    self.toast(format!("已生成 {n} 个章节标记"), true);
                } else {
                    self.toast("还没有可用的点击记录，先开启录制或手动添加焦点", false);
                }
            }
            2 => {
                if self.project.captions.is_empty() {
                    self.toast("还没有字幕可以延长", false);
                } else {
                    for c in self.project.captions.iter_mut() {
                        c.end += 0.4;
                    }
                    self.mark_dirty();
                    self.toast("全部字幕已顺延 0.4 秒", true);
                }
            }
            3 => {
                self.project.scene.ratio = "16:9".into();
                self.mark_dirty();
                self.toast("画布比例已统一为 16:9", true);
            }
            _ => {
                for seg in self.project.segments.iter_mut() {
                    seg.crop = CropRect::default();
                    seg.rotation = 0.0;
                }
                self.project.scene.frame = "none".into();
                self.mark_dirty();
                self.toast("已恢复完整画面与无外框取景", true);
            }
        }
    }

    fn left_library(&mut self, ui: &mut Ui) {
        ui.label(theme::bold("素材库", 16.0, TEXT));
        ui.add_space(2.0);
        ui.label(RichText::new("一次导入，之后每个工程都能直接用。").size(10.3).color(MUTED));
        ui.add_space(10.0);
        let mut kind = self.library_kind.clone();
        if seg_big(ui, &mut kind, &[("video", "视频"), ("audio", "音乐")], 30.0) && kind != self.library_kind {
            self.library_kind = kind;
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let bw = (ui.available_width() - 6.0) * 0.5;
            if theme::action_pill(ui, "扫描本地素材", Some(icons::search), Some(bw), 32.0, theme::PillKind::Soft).clicked() {
                let k = if self.library_kind == "audio" { "audio" } else { "video" };
                match library::scan_local_media(&self.paths, k) {
                    Ok(list) => {
                        let mut n = 0;
                        for c in list {
                            if library::add_library_item(&self.paths, k, &c.path).is_ok() { n += 1; }
                        }
                        self.refresh_editor_library();
                        if n > 0 { self.toast(format!("已加入素材库 {n} 项"), true); } else { self.toast("没有发现新的本地素材", false); }
                    }
                    Err(e) => self.toast(format!("扫描失败：{e}"), false),
                }
            }
            if theme::action_pill(ui, "导入本地素材", Some(icons::upload), Some(bw), 32.0, theme::PillKind::Ghost).clicked() {
                let k = if self.library_kind == "audio" { "audio" } else { "video" };
                let picked = if k == "audio" { pick_audio_file() } else { pick_video_file() };
                if let Some(p) = picked {
                    match library::add_library_item(&self.paths, k, &p.to_string_lossy()) {
                        Ok(_) => { self.refresh_editor_library(); self.toast("已导入素材库", true); }
                        Err(e) => self.toast(format!("导入失败：{e}"), false),
                    }
                }
            }
        });
        ui.add_space(10.0);
        let mut items: Vec<LibraryItem> = self.library_items.iter().filter(|i| (self.library_kind == "audio") == (i.kind == "audio")).cloned().collect();
        items.sort_by(|a, b| b.added_at.cmp(&a.added_at));
        ui.horizontal(|ui| {
            ui.label(theme::bold(&format!("素材库 {}", items.len()), 12.0, TEXT2));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(if self.library_kind == "audio" { "可设为配乐" } else { "可开新工程" }).size(9.5).color(FAINT));
            });
        });
        ui.add_space(6.0);
        if items.is_empty() {
            Frame::new().fill(Color32::from_rgb(249, 250, 252)).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(13)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::bold("素材库还是空的", 11.8, TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("点上方「扫描本地素材」自动找常用目录，或导入一个视频 / 音频文件。").size(10.0).color(MUTED));
            });
        }
        let mut open_new: Option<String> = None;
        let mut set_music: Option<LibraryItem> = None;
        let mut remove_id: Option<String> = None;
        for it in &items {
            let is_video = it.kind != "audio";
            Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(13)).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (tr, _) = ui.allocate_exact_size(Vec2::new(64.0, 44.0), Sense::hover());
                    ui.painter().rect_filled(tr, CornerRadius::same(9), if is_video { Color32::from_rgb(24, 30, 46) } else { Color32::from_rgb(238, 243, 252) });
                    if is_video { icons::video(ui.painter(), Rect::from_center_size(tr.center(), Vec2::splat(20.0)), Color32::from_rgb(124, 146, 196)); }
                    else { icons::music(ui.painter(), Rect::from_center_size(tr.center(), Vec2::splat(20.0)), PRIMARY); }
                    ui.add_space(5.0);
                    ui.vertical(|ui| {
                        ui.label(theme::bold(&theme::truncate(&it.name, 15), 11.5, TEXT));
                        let meta = if is_video {
                            format!("{} · {}", theme::format_duration_short(it.duration), fmt_size(it.size))
                        } else { format!("{} · {}", theme::format_duration_short(it.duration), fmt_size(it.size)) };
                        ui.label(RichText::new(meta).size(9.5).color(MUTED));
                        ui.label(RichText::new(format!("入库 {}", fmt_date_ms(it.added_at))).size(8.8).color(FAINT));
                    });
                });
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    if is_video {
                        if theme::soft_button(ui, "开新工程").clicked() { open_new = Some(it.id.clone()); }
                    } else if theme::soft_button(ui, "设为配乐").clicked() {
                        set_music = Some(it.clone());
                    }
                    if ui.add(egui::Button::new(RichText::new("移除").size(10.0).color(Color32::from_rgb(180, 64, 52))).frame(false)).clicked() { remove_id = Some(it.id.clone()); }
                });
            });
            ui.add_space(7.0);
        }
        if let Some(it) = set_music { self.start_music_import_library(it); }
        if let Some(id) = remove_id {
            let _ = library::remove_library_item(&self.paths, &id);
            self.refresh_editor_library();
        }
        if let Some(id) = open_new {
            match library::create_project_from_library(&self.paths, &id) {
                Ok(p) => {
                    self.switch_project(p);
                    self.toast("已用素材库视频打开新工程", true);
                }
                Err(e) => self.toast(format!("无法打开新工程：{e}"), false),
            }
        }
    }

    fn switch_project(&mut self, p: Project) {
        self.project = p;
        self.snapshot_base = self.project.clone();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.selected_segment = self.project.segments.first().map(|s| s.id.clone());
        self.selected_caption = None;
        self.selected_title = None;
        self.selected_click = None;
        self.playhead = 0.0;
        self.playing = false;
        self.preview_paths.clear();
        self.preview_loading = true;
        self.preview_error = None;
        self.thumb_paths.clear();
        self.thumb_textures.clear();
        self.thumbs_loading.clear();
        self.waveforms.clear();
        self.waveform_loading.clear();
        self.waveforms_started = false;
        self.bg_tex = None;
        self.bg_tex_key.clear();
        self.dirty = false;
        self.start_preview_prep();
        self.start_thumbs();
        self.start_waveforms();
    }

    fn show_stage(&mut self, ui: &mut Ui, frame: &eframe::Frame, total: f64) {
        let full = ui.available_rect_before_wrap();
        let ctrl_h = 56.0_f32;
        let stage_area = Rect::from_min_max(full.min, egui::pos2(full.right(), (full.bottom() - ctrl_h).max(full.top() + 160.0)));
        let transport_rect = Rect::from_min_max(egui::pos2(full.left(), stage_area.bottom()), egui::pos2(full.right(), stage_area.bottom() + 44.0));
        let scrub_rect = Rect::from_min_max(egui::pos2(full.left() + 22.0, stage_area.bottom() + 46.0), egui::pos2(full.right() - 22.0, stage_area.bottom() + 50.0));

        // 旧 .monitor-area padding 14px 22px 6px：圆角舞台阴影居中，不再是深藏蓝大屏
        let (bw, bh) = crate::exporter::canvas_size(&self.project.scene.ratio, 1080);
        let ratio = bw as f32 / bh.max(1) as f32;
        let max_w = (stage_area.width() - 44.0).max(120.0);
        let max_h = (stage_area.height() - 20.0).max(120.0);
        let (cw, ch) = if max_w / max_h > ratio { (max_h * ratio, max_h) } else { (max_w, max_w / ratio) };
        let usable = Rect::from_min_max(egui::pos2(stage_area.left() + 22.0, stage_area.top() + 14.0), egui::pos2(stage_area.right() - 22.0, stage_area.bottom() - 6.0));
        let c_rect = Rect::from_center_size(usable.center(), Vec2::new(cw, ch));
        self.preview_rect = Some(c_rect);

        // 舞台投影（旧 .stage-shadow：22px 60px 阴影 + 6px 宽淡蓝光）
        for (dy, ex, a) in [(22.0_f32, 6.0_f32, 26_u8), (14.0, 4.0, 22), (6.0, 2.0, 16)] {
            ui.painter().rect_filled(c_rect.translate(Vec2::new(0.0, dy)).expand(ex), CornerRadius::same(19), Color32::from_rgba_unmultiplied(24, 24, 22, a));
        }
        for (ex, a) in [(10.0_f32, 8_u8), (5.0, 8)] {
            ui.painter().rect_filled(c_rect.expand(ex), CornerRadius::same(20), Color32::from_rgba_unmultiplied(46, 107, 255, a));
        }
        ui.painter().rect_stroke(c_rect.expand(0.5), CornerRadius::same(15), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 18)), egui::StrokeKind::Outside);

        paint_stage_background(ui, c_rect, &self.project, &mut self.bg_tex, &mut self.bg_tex_key, &self.paths);

        if self.modal_open || self.export.is_some() {
            self.preview.hide(frame);
            let painter = ui.painter_at(c_rect);
            painter.rect_filled(c_rect, CornerRadius::same(15), Color32::from_rgba_unmultiplied(255, 255, 255, 225));
            painter.text(c_rect.center(), Align2::CENTER_CENTER, "预览已暂停（弹窗关闭后继续）", FontId::proportional(13.0), Color32::from_rgb(75, 78, 90));
        } else if self.preview_paths.is_empty() || self.preview_loading {
            let card = Rect::from_center_size(c_rect.center(), Vec2::new(318.0, 74.0));
            let cp = ui.painter_at(c_rect);
            cp.rect(card, CornerRadius::same(14), Color32::from_rgba_unmultiplied(255, 255, 255, 236), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 14)), egui::StrokeKind::Inside);
            cp.text(card.center() - Vec2::new(0.0, 11.0), Align2::CENTER_CENTER, "正在准备高清预览…", theme::bold_font(12.5), TEXT);
            cp.text(card.center() + Vec2::new(0.0, 13.0), Align2::CENTER_CENTER, "轻量视频直接播放；复杂编码会生成一次代理缓存", FontId::proportional(11.0), MUTED);
        } else if let Some(e) = self.preview_error.clone() {
            let painter = ui.painter_at(c_rect);
            painter.rect_filled(c_rect, CornerRadius::same(15), Color32::from_rgba_unmultiplied(255, 255, 255, 225));
            painter.text(c_rect.center(), Align2::CENTER_CENTER, format!("预览准备失败：{e}"), FontId::proportional(13.5), Color32::from_rgb(194, 54, 41));
        } else {
            let asset_paths = self.preview_paths.clone();
            self.preview.show(ui, frame, c_rect, &self.project, &asset_paths, self.playhead, self.playing);
            if let Some(err) = self.preview.error.clone() {
                let painter = ui.painter_at(c_rect);
                painter.rect_filled(c_rect, CornerRadius::same(15), Color32::from_rgba_unmultiplied(255, 255, 255, 225));
                painter.text(c_rect.center(), Align2::CENTER_CENTER, format!("预览渲染出错：{err}"), FontId::proportional(13.0), Color32::from_rgb(194, 54, 41));
            }
        }

        if self.focus_pick && !self.modal_open && self.export.is_none() {
            let resp = ui.interact(c_rect, ui.id().with("focus_pick_layer"), Sense::click());
            if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let x = ((pos.x - c_rect.left()) / c_rect.width()).clamp(0.0, 1.0) as f64;
                    let y = ((pos.y - c_rect.top()) / c_rect.height()).clamp(0.0, 1.0) as f64;
                    self.add_click_marker(x, y);
                    self.focus_pick = false;
                }
            }
            ui.painter_at(c_rect).rect_stroke(c_rect.shrink(2.0), CornerRadius::same(14), Stroke::new(2.0, Color32::from_rgb(120, 170, 255)), egui::StrokeKind::Inside);
            let hint = Rect::from_center_size(egui::pos2(c_rect.center().x, c_rect.top() + 34.0), Vec2::new(176.0, 28.0));
            ui.painter_at(c_rect).rect(hint, CornerRadius::same(255), Color32::from_rgba_unmultiplied(255, 255, 255, 240), Stroke::NONE, egui::StrokeKind::Inside);
            ui.painter_at(c_rect).text(hint.center(), Align2::CENTER_CENTER, "点击画面拾取缩放焦点", theme::bold_font(11.5), Color32::from_rgb(36, 84, 199));
        }

        // 舞台左下角标（相对舞台 c_rect：left 26 bottom 12）
        let btm_y = c_rect.bottom() - 12.0 - 10.0;
        let mut bx = c_rect.left() + 26.0;
        for txt in [ratio_display(&self.project.scene.ratio), format_time(self.playhead).trim_start_matches('0').to_string()] {
            let txt = if txt.starts_with(':') { format!("0{txt}") } else { txt };
            let galley = ui.painter().layout_no_wrap(txt, FontId::monospace(10.0), Color32::from_rgb(46, 107, 255));
            let chip = Rect::from_min_size(egui::pos2(bx, btm_y - 10.0), Vec2::new(galley.size().x + 14.0, 20.0));
            ui.painter().rect(chip, CornerRadius::same(6), Color32::from_rgb(238, 240, 244), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 16)), egui::StrokeKind::Inside);
            ui.painter().galley(chip.center() - galley.size() * 0.5, galley, Color32::from_rgb(46, 107, 255));
            bx = chip.right() + 6.0;
        }
        // 全屏 / 剧场按钮（right 24 bottom 12, 28×28）
        let th_rect = Rect::from_min_size(egui::pos2(c_rect.right() - 24.0 - 28.0, c_rect.bottom() - 12.0 - 28.0), Vec2::splat(28.0));
        let th_resp = ui.interact(th_rect, ui.id().with("theater_btn"), Sense::click());
        ui.painter().rect(th_rect, CornerRadius::same(8), if th_resp.hovered() { Color32::from_rgb(249, 250, 251) } else { Color32::from_rgb(238, 240, 244) }, Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 16)), egui::StrokeKind::Inside);
        if self.theater {
            icons::close(ui.painter(), Rect::from_center_size(th_rect.center(), Vec2::splat(14.0)), TEXT2);
        } else {
            icons::maximize(ui.painter(), Rect::from_center_size(th_rect.center(), Vec2::splat(14.0)), TEXT2);
        }
        if th_resp.clicked() {
            self.theater = !self.theater;
        }

        // 底部 transport（44px，左右 padding 22）
        let cy = transport_rect.center().y;
        let cx = transport_rect.center().x;
        let compact = full.width() < 640.0;
        ui.painter().text(egui::pos2(full.left() + 22.0, cy), Align2::LEFT_CENTER, format!("{} / {}", format_time(self.playhead), format_time(total)), FontId::monospace(12.5), Color32::from_rgb(36, 84, 199));

        // 播放按钮 36×36 圆形蓝渐变
        let play_c = egui::pos2(cx, cy);
        let play_resp = ui.interact(Rect::from_center_size(play_c, Vec2::splat(36.0)), ui.id().with("stage_play_btn"), Sense::click());
        let play_hover = play_resp.hovered();
        ui.painter().circle_filled(play_c + Vec2::new(0.0, 3.0), 18.5, Color32::from_rgba_unmultiplied(46, 107, 255, 64));
        ui.painter().circle_filled(play_c, 18.0, if play_hover { Color32::from_rgb(88, 132, 255) } else { Color32::from_rgb(100, 140, 255) });
        ui.painter().circle_filled(play_c - Vec2::new(4.0, 5.0), 10.0, Color32::from_rgba_unmultiplied(224, 233, 255, 50));
        if self.playing {
            icons::pause(ui.painter(), Rect::from_center_size(play_c, Vec2::splat(16.0)), Color32::WHITE);
        } else {
            icons::play(ui.painter(), Rect::from_center_size(play_c + Vec2::new(1.0, 0.0), Vec2::splat(16.0)), Color32::WHITE);
        }
        if play_resp.clicked() {
            self.playing = !self.playing;
            self.last_tick = Instant::now();
        }
        // 上一段 / 下一段
        for (dir, ox) in [(-1.0_f32, -46.0_f32), (1.0_f32, 46.0_f32)] {
            let c = egui::pos2(cx + ox, cy);
            let r = Rect::from_center_size(c, Vec2::splat(26.0));
            let resp = ui.interact(r, ui.id().with(("stage_skip", dir as i32)), Sense::click());
            let col = if resp.hovered() { Color32::from_rgb(36, 84, 199) } else { Color32::from_rgb(64, 76, 104) };
            let tri = if dir < 0.0 { egui::pos2(c.x - 3.5, c.y) } else { egui::pos2(c.x + 3.5, c.y) };
            ui.painter().add(egui::Shape::convex_polygon(vec![
                tri + Vec2::new(-dir * 5.5, -6.5), tri + Vec2::new(-dir * 5.5, 6.5), tri + Vec2::new(dir * 2.0, 0.0)
            ], col, Stroke::NONE));
            let bar_x = c.x + dir * 6.5;
            ui.painter().line_segment([egui::pos2(bar_x, c.y - 6.5), egui::pos2(bar_x, c.y + 6.5)], Stroke::new(2.0, col));
            if resp.clicked() {
                self.playing = false;
                self.playhead = 0.0;
                self.last_tick = Instant::now();
            }
        }
        // 拾取焦点胶囊
        let fx = if compact { cx + 100.0 } else { cx + 118.0 };
        let focus_w = if compact { 82.0 } else { 92.0 };
        let focus_rect = Rect::from_center_size(egui::pos2(fx, cy), Vec2::new(focus_w, 28.0));
        let focus_resp = ui.interact(focus_rect, ui.id().with("stage_focus_pill"), Sense::click());
        ui.painter().rect(focus_rect, CornerRadius::same(255), if self.focus_pick { Color32::from_rgba_unmultiplied(100, 140, 255, 33) } else if focus_resp.hovered() { Color32::from_rgb(247, 249, 253) } else { SURFACE }, Stroke::new(1.0, if self.focus_pick { PRIMARY } else { BORDER_STRONG }), egui::StrokeKind::Inside);
        icons::sparkle(ui.painter(), Rect::from_center_size(egui::pos2(focus_rect.left() + 15.0, cy), Vec2::splat(13.0)), if self.focus_pick { PRIMARY_DARK } else { TEXT2 });
        ui.painter().text(egui::pos2(focus_rect.left() + 25.0, cy), Align2::LEFT_CENTER, "拾取焦点", theme::bold_font(10.5), if self.focus_pick { PRIMARY_DARK } else { TEXT });
        if focus_resp.clicked() { self.focus_pick = !self.focus_pick; }

        // 倍速 / 循环 / 音量
        let sx = fx + focus_w * 0.5 + 20.0;
        let speed_rect = Rect::from_center_size(egui::pos2(sx, cy), Vec2::new(32.0, 24.0));
        let speed_resp = ui.interact(speed_rect, ui.id().with("stage_speed"), Sense::click());
        ui.painter().rect(speed_rect, CornerRadius::same(7), Color32::from_rgba_unmultiplied(24, 24, 22, 6), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 14)), egui::StrokeKind::Inside);
        ui.painter().text(speed_rect.center(), Align2::CENTER_CENTER, "1×", theme::bold_font(10.5), if speed_resp.hovered() { Color32::from_rgb(36, 84, 199) } else { TEXT2 });
        if speed_resp.clicked() { self.toast("预览倍速：1×（导出按原速度合成）", true); }
        let loop_rect = Rect::from_center_size(egui::pos2(sx + 28.0, cy), Vec2::splat(24.0));
        let loop_resp = ui.interact(loop_rect, ui.id().with("stage_loop"), Sense::click());
        icons::refresh(ui.painter(), Rect::from_center_size(loop_rect.center(), Vec2::splat(15.0)), if loop_resp.hovered() { TEXT } else { TEXT2 });
        if !compact {
            let vol_x = sx + 52.0;
            let vol_icon = Rect::from_center_size(egui::pos2(vol_x, cy), Vec2::splat(24.0));
            icons::speaker(ui.painter(), Rect::from_center_size(vol_icon.center(), Vec2::splat(16.0)), TEXT2);
            let track = Rect::from_min_size(egui::pos2(vol_x + 14.0, cy - 7.0), Vec2::new(54.0, 14.0));
            let vol = (self.project.original_volume / 100.0).clamp(0.0, 1.0) as f32;
            ui.painter().line_segment([egui::pos2(track.left(), cy), egui::pos2(track.right(), cy)], Stroke::new(2.0, Color32::from_rgba_unmultiplied(24, 24, 22, 33)));
            let knob_x = track.left() + track.width() * vol;
            ui.painter().line_segment([egui::pos2(track.left(), cy), egui::pos2(knob_x, cy)], Stroke::new(2.0, PRIMARY));
            ui.painter().circle_filled(egui::pos2(knob_x, cy), 4.0, SURFACE);
            ui.painter().circle_stroke(egui::pos2(knob_x, cy), 4.0, Stroke::new(1.5, PRIMARY));
            let vol_resp = ui.interact(track.expand2(Vec2::new(2.0, 8.0)), ui.id().with("stage_volume"), Sense::click_and_drag());
            if vol_resp.dragged() || vol_resp.clicked() {
                if let Some(p) = vol_resp.interact_pointer_pos() {
                    let t = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
                    self.project.original_volume = (t as f64 * 100.0).round();
                    self.mark_dirty();
                }
            }
        }

        // 监视器进度条（4px 高，margin 0 22 8，可点击/拖动 seek）
        let sp = ui.painter();
        sp.rect_filled(scrub_rect, CornerRadius::same(2), Color32::from_rgba_unmultiplied(24, 24, 22, 16));
        let frac = (self.playhead / total.max(0.01)).clamp(0.0, 1.0) as f32;
        if frac > 0.0 {
            let fr = Rect::from_min_size(scrub_rect.min, Vec2::new((scrub_rect.width() * frac).max(4.0), scrub_rect.height()));
            sp.rect_filled(fr, CornerRadius::same(2), Color32::from_rgb(100, 140, 255));
            sp.rect_filled(Rect::from_min_size(fr.min, Vec2::new((fr.width() * 0.45).max(0.0), fr.height())), CornerRadius::same(2), Color32::from_rgb(140, 168, 255));
        }
        for m in &self.project.markers {
            let mx = scrub_rect.left() + (m.t / total.max(0.01)).clamp(0.0, 1.0) as f32 * scrub_rect.width();
            sp.circle_filled(egui::pos2(mx, scrub_rect.center().y), 2.5, Color32::from_rgb(255, 244, 224));
        }
        let sresp = ui.interact(scrub_rect.expand2(Vec2::new(0.0, 6.0)), ui.id().with("monitor_scrub"), Sense::click_and_drag());
        if sresp.clicked() || sresp.dragged() {
            if let Some(p) = sresp.interact_pointer_pos() {
                let t = ((p.x - scrub_rect.left()) / scrub_rect.width()).clamp(0.0, 1.0) as f64;
                self.playhead = t * total;
                self.last_tick = Instant::now();
                self.playing = false;
            }
        }
        if sresp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    }

    fn open_export(&mut self) {
        let total = timeline_duration(&self.project).max(0.01);
        let asset_fps = self
            .project
            .asset_list()
            .first()
            .map(|a| if a.fps > 0.5 { a.fps.round() as u32 } else { 30 })
            .unwrap_or(30);
        let default_fps = asset_fps.min(self.settings.export_fps.max(15)).min(120);
        let exports = self.paths.data_dir.join("exports");
        let _ = std::fs::create_dir_all(&exports);
        let safe: String = self.project.name.chars().filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect();
        let ts = now_iso().replace([':', '-', 'T'], "").chars().take(15).collect::<String>();
        let out_path = exports.join(format!("{}_{}.mp4", if safe.trim().is_empty() { "成片" } else { safe.trim() }, ts));
        let codec = if self.settings.export_codec == "hevc" { "hevc" } else { "h264" };
        let height = match self.settings.export_height {
            720 | 1440 | 2160 => self.settings.export_height,
            _ => 1080,
        };
        let quality = match self.settings.export_quality {
            14 | 18 | 22 | 26 => self.settings.export_quality,
            _ => 18,
        };
        self.export = Some(ExportModal {
            token: 0,
            format: "mp4".into(),
            height,
            fps: default_fps.max(15),
            codec: codec.into(),
            quality,
            out_path: out_path.to_string_lossy().to_string(),
            running: false,
            job: None,
            progress: None,
            result: None,
            cancelling: false,
        });
        let _ = total;
        self.playing = false;
    }

    fn show_export_modal(&mut self, ctx: &egui::Context) {
        let Some(mut modal) = self.export.take() else { return };
        let screen = ctx.content_rect();
        let mut close = false;
        let mut start = false;
        let mut cancel = false;
        let mut open_folder: Option<String> = None;
        let mut pick_path = false;
        let total_dur = timeline_duration(&self.project).max(0.01);
        let clicks_n = self.project.clicks.iter().filter(|c| c.enabled).count();
        let seg_n = self.project.segments.len();
        let cap_n = self.project.captions.len();

        egui::Area::new(egui::Id::new("export_backdrop")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
            ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(120));
        });
        let w = 780.0_f32.min(screen.width() - 80.0);
        let h = 548.0_f32.min(screen.height() - 80.0);
        egui::Area::new(egui::Id::new("export_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                theme::soft_shadow(ui.painter(), rect, 24, 66);
                ui.painter().rect(rect, CornerRadius::same(24), Color32::from_rgb(250, 251, 253), Stroke::new(1.0, BORDER_STRONG), egui::StrokeKind::Inside);
                ui.painter().text(rect.min + Vec2::new(24.0, 16.0), Align2::LEFT_TOP, "导出成片", theme::bold_font(22.0), Color32::from_rgb(18, 20, 26));
                ui.painter().text(rect.min + Vec2::new(24.0, 50.0), Align2::LEFT_TOP, "选择规格，星幕会在本机逐帧合成画面与字幕。", FontId::proportional(11.5), Color32::from_rgb(120, 124, 138));
                let close_rect = Rect::from_min_size(egui::pos2(rect.right() - 24.0 - 32.0, rect.top() + 16.0), Vec2::splat(32.0));
                let close_resp = ui.interact(close_rect, ui.id().with("export_close"), Sense::click());
                if !modal.running {
                    ui.painter().circle_filled(close_rect.center(), 16.0, if close_resp.hovered() { Color32::from_rgb(228, 232, 240) } else { Color32::TRANSPARENT });
                    icons::close(ui.painter(), Rect::from_center_size(close_rect.center(), Vec2::splat(14.0)), TEXT2);
                    if close_resp.clicked() { close = true; }
                }
                ui.painter().line_segment([egui::pos2(rect.left(), rect.top() + 80.0), egui::pos2(rect.right(), rect.top() + 80.0)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 14)));

                // 左列：预览 + 工程信息
                let left_x = rect.left() + 24.0;
                let top_y = rect.top() + 96.0;
                let prev_rect = Rect::from_min_size(egui::pos2(left_x, top_y), Vec2::new(246.0, 160.0));
                ui.painter().rect(prev_rect, CornerRadius::same(16), Color32::from_rgb(244, 246, 250), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 18)), egui::StrokeKind::Inside);
                let inner = prev_rect.shrink(14.0);
                paint_grad_mesh(ui.painter(), inner, Color32::from_rgb(11, 19, 44), Color32::from_rgb(30, 55, 118), 150.0);
                let frame_rect = inner.shrink(8.0);
                ui.painter().rect_stroke(frame_rect, CornerRadius::same(8), Stroke::new(1.0, Color32::from_rgba_unmultiplied(150, 180, 255, 80)), egui::StrokeKind::Inside);
                theme::draw_logo_at(ui.painter(), Rect::from_center_size(inner.center() - Vec2::new(0.0, 6.0), Vec2::splat(24.0)));
                ui.painter().text(inner.center() + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, &self.project.scene.ratio, FontId::monospace(10.0), Color32::from_rgb(160, 190, 255));

                let info_rect = Rect::from_min_size(egui::pos2(left_x, prev_rect.bottom() + 10.0), Vec2::new(246.0, 132.0));
                ui.painter().rect(info_rect, CornerRadius::same(16), Color32::from_rgb(244, 246, 250), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 18)), egui::StrokeKind::Inside);
                ui.painter().text(info_rect.min + Vec2::new(14.0, 14.0), Align2::LEFT_TOP, theme::truncate(&self.project.name, 16), theme::bold_font(12.5), TEXT);
                let rows = [
                    ("时长", format_duration_short(total_dur), "画面", format!("{} 段", seg_n)),
                    ("自动运镜", format!("{} 处", clicks_n), "字幕", format!("{} 条", cap_n)),
                ];
                for (ri, (l1, v1, l2, v2)) in rows.iter().enumerate() {
                    let yy = info_rect.top() + 46.0 + ri as f32 * 38.0;
                    ui.painter().text(egui::pos2(info_rect.left() + 14.0, yy), Align2::LEFT_CENTER, *l1, FontId::proportional(10.0), MUTED);
                    ui.painter().text(egui::pos2(info_rect.left() + 14.0, yy + 16.0), Align2::LEFT_CENTER, v1, theme::bold_font(11.0), PRIMARY_DARK);
                    ui.painter().text(egui::pos2(info_rect.left() + 124.0, yy), Align2::LEFT_CENTER, *l2, FontId::proportional(10.0), MUTED);
                    ui.painter().text(egui::pos2(info_rect.left() + 124.0, yy + 16.0), Align2::LEFT_CENTER, v2, theme::bold_font(11.0), PRIMARY_DARK);
                }

                // 右列：规格
                let right_rect = Rect::from_min_max(egui::pos2(left_x + 246.0 + 22.0, rect.top() + 90.0), egui::pos2(rect.right() - 24.0, rect.bottom() - 16.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(right_rect).layout(Layout::top_down(Align::Min)), |ui| {
                    ui.set_width(right_rect.width());
                    ui.set_clip_rect(right_rect);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if let Some(res) = modal.result.clone() {
                        match res {
                            Ok(path) => {
                                theme::chip(ui, "导出完成", SUCCESS, SUCCESS_SOFT);
                                ui.add_space(10.0);
                                ui.label(RichText::new("成片已保存到：").size(12.0).color(MUTED));
                                Frame::new().fill(Color32::from_rgb(245, 247, 251)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(10)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(egui::Label::new(RichText::new(&path).size(11.5).color(TEXT)).wrap());
                                });
                                ui.add_space(14.0);
                                ui.horizontal(|ui| {
                                    if theme::action_pill(ui, "打开所在文件夹", Some(icons::folder), None, 36.0, PillKind::Primary).clicked() {
                                        open_folder = Some(path.clone());
                                    }
                                    ui.add_space(6.0);
                                    if theme::action_pill(ui, "再导出一个", None, None, 36.0, PillKind::Ghost).clicked() {
                                        modal.result = None;
                                        modal.progress = None;
                                    }
                                });
                            }
                            Err(e) => {
                                theme::chip(ui, "导出未完成", DANGER, DANGER_SOFT);
                                ui.add_space(10.0);
                                ui.label(RichText::new(&e).size(12.5).color(DANGER));
                                ui.add_space(14.0);
                                if theme::action_pill(ui, "返回修改", None, Some(110.0), 36.0, PillKind::Ghost).clicked() {
                                    modal.result = None;
                                    modal.progress = None;
                                }
                            }
                        }
                    } else if modal.running {
                        let pct = modal.progress.as_ref().map(|p| p.percent).unwrap_or(0);
                        let stage = modal.progress.as_ref().map(|p| p.stage.clone()).unwrap_or_else(|| "准备中".into());
                        ui.add_space(16.0);
                        ui.label(theme::bold(&format!("{}  {}%", stage, pct), 14.0, TEXT));
                        ui.add_space(8.0);
                        ui.add(egui::ProgressBar::new(pct as f32 / 100.0).animate(true).show_percentage());
                        ui.add_space(10.0);
                        ui.label(RichText::new("正在用原生合成器逐帧渲染并交给 FFmpeg 编码，期间可以继续等待或取消。").size(11.5).color(MUTED));
                        ui.add_space(14.0);
                        if modal.cancelling {
                            ui.label(RichText::new("正在取消…").size(12.5).color(WARN));
                        } else if theme::action_pill(ui, "取消导出", None, Some(110.0), 36.0, PillKind::Ghost).clicked() {
                            cancel = true;
                        }
                    } else {
                        // 格式卡片
                        let gap = 10.0;
                        let cw = (ui.available_width() - gap) * 0.5;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            if export_format_card(ui, cw, modal.format == "mp4", icons::video, "视频 · MP4", "H.265 / H.264 · AAC · 体积更小") {
                                if modal.format != "mp4" {
                                    modal.format = "mp4".into();
                                    modal.out_path = Path::new(&modal.out_path).with_extension("mp4").to_string_lossy().to_string();
                                }
                            }
                            if export_format_card(ui, cw, modal.format == "m4a", icons::music, "仅音频 · M4A", "AAC 192 kbps · 保留剪辑") {
                                if modal.format != "m4a" {
                                    modal.format = "m4a".into();
                                    modal.out_path = Path::new(&modal.out_path).with_extension("m4a").to_string_lossy().to_string();
                                }
                            }
                        });
                        ui.add_space(8.0);
                        if modal.format == "m4a" {
                            ui.label(RichText::new("只导出时间线对应的声音（原声、配乐或两者混音），不输出画面。").size(11.5).color(MUTED));
                            ui.add_space(14.0);
                        } else {
                            // 分辨率
                            let (cw_px, ch_px) = crate::exporter::canvas_size(&self.project.scene.ratio, modal.height);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("分辨率").size(11.5).color(TEXT2));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(format!("{} × {}", cw_px, ch_px)).size(10.5).color(MUTED));
                                });
                            });
                            ui.add_space(4.0);
                            let mut h_str = modal.height.to_string();
                            if seg_big(ui, &mut h_str, &[("720", "720p"), ("1080", "1080p"), ("2160", "4K")], 30.0) {
                                if let Ok(v) = h_str.parse::<u32>() { modal.height = v; }
                            }
                            ui.add_space(6.0);
                            // 帧率
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("帧率 · 15–240 无级调节").size(11.5).color(TEXT2));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(theme::bold(&format!("{} fps", modal.fps), 12.0, PRIMARY_DARK));
                                });
                            });
                            ui.add_space(2.0);
                            export_slider_u32(ui, &mut modal.fps, 15, 240);
                            ui.add_space(2.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                                for preset in [24u32, 30, 50, 60, 90, 120, 144, 180, 240] {
                                    let sel = modal.fps == preset;
                                    let b = egui::Button::new(theme::bold(preset.to_string(), 10.5, if sel { PRIMARY_DARK } else { TEXT2 }))
                                        .fill(if sel { PRIMARY_SOFT } else { Color32::from_rgb(244, 246, 250) })
                                        .stroke(Stroke::new(1.0, if sel { Color32::from_rgb(160, 192, 255) } else { BORDER }))
                                        .corner_radius(CornerRadius::same(9))
                                        .min_size(Vec2::new(36.0, 23.0));
                                    if ui.add(b).clicked() { modal.fps = preset; }
                                }
                            });
                            ui.add_space(4.0);
                            // 编码
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("视频编码").size(11.5).color(TEXT2));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new("HEVC · 体积更小").size(10.5).color(MUTED));
                                });
                            });
                            ui.add_space(4.0);
                            seg_big(ui, &mut modal.codec, &[("h264", "H.264"), ("hevc", "HEVC / H.265")], 30.0);
                            ui.add_space(6.0);
                            // 画质
                            let mbps = match modal.quality { 14 => 16.0, 18 => 10.0, 22 => 6.0, _ => 3.5 } * (cw_px as f64 * ch_px as f64 / (1920.0 * 1080.0)).max(0.25) * if modal.codec == "hevc" { 0.7 } else { 1.0 };
                            let est_mb = mbps * total_dur / 8.0;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("画质").size(11.5).color(TEXT2));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(format!("预计约 {:.1} MB", est_mb.max(0.1))).size(10.5).color(MUTED));
                                });
                            });
                            ui.add_space(4.0);
                            let mut q_str = modal.quality.to_string();
                            if seg_big(ui, &mut q_str, &[("14", "原画"), ("18", "精致"), ("22", "标准"), ("26", "轻量")], 30.0) {
                                if let Ok(v) = q_str.parse::<u32>() { modal.quality = v; }
                            }
                            ui.add_space(4.0);
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("导出在本机逐帧合成，期间请保持星幕运行、别让电脑休眠。").size(10.0).color(FAINT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::action_pill(ui, "开始导出", None, Some(112.0), 38.0, PillKind::Primary).clicked() {
                                    start = true;
                                }
                            });
                        });
                    }
                });
            });
        if pick_path {
            #[cfg(windows)]
            {
                let ext = if modal.format == "m4a" { "m4a" } else { "mp4" };
                let filter = if ext == "m4a" { "M4A 音频" } else { "MP4 视频" };
                if let Some(p) = rfd::FileDialog::new().set_title("导出成片").add_filter(filter, &[ext]).set_file_name(if ext == "m4a" { "starveil.m4a" } else { "starveil.mp4" }).save_file() {
                    modal.out_path = p.to_string_lossy().to_string();
                }
            }
        }
        if start {
            let out = modal.out_path.trim().trim_matches('"').to_string();
            if out.is_empty() {
                modal.result = Some(Err("请填写输出文件路径".into()));
            } else {
                modal.token += 1;
                let token = modal.token;
                let options = ExportOptions {
                    format: modal.format.clone(),
                    codec: modal.codec.clone(),
                    fps: modal.fps,
                    height: modal.height,
                    quality: modal.quality,
                    out_path: out,
                };
                if let Some(parent) = Path::new(&options.out_path).parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                self.save_now(false);
                let paths = self.paths.clone();
                let mut project = self.project.clone();
                project.normalize_assets();
                let bus = self.bus.clone();
                let ctx2 = ctx.clone();
                let bus_p = bus.clone();
                let ctx_p = ctx2.clone();
                let job = services::start_export(
                    paths,
                    project,
                    options,
                    move |p| {
                        bus_p.push(AppEvent::ExportProgress { token, progress: p });
                        ctx_p.request_repaint();
                    },
                    move |r| {
                        bus.push(AppEvent::ExportDone { token, result: r });
                        ctx2.request_repaint();
                    },
                );
                modal.job = Some(job);
                modal.running = true;
                modal.cancelling = false;
                modal.progress = None;
                modal.result = None;
            }
        }
        if cancel {
            modal.cancelling = true;
            if let Some(job) = modal.job.as_ref() {
                job.cancel.store(true, Ordering::SeqCst);
            }
        }
        if let Some(path) = open_folder {
            let dir = Path::new(&path).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from(&path));
            open_folder_path(&dir);
        }
        if close {
            self.export = None;
        } else {
            self.export = Some(modal);
        }
    }

    fn undo(&mut self) {
        let Some(prev) = self.undo_stack.pop() else {
            self.toast("没有可撤销的操作", false);
            return;
        };
        let cur = self.project.clone();
        self.redo_stack.push(cur);
        self.restore_project(prev);
        self.toast("已撤销", true);
    }

    fn redo(&mut self) {
        let Some(next) = self.redo_stack.pop() else {
            self.toast("没有可重做的操作", false);
            return;
        };
        let cur = self.snapshot_base.clone();
        self.undo_stack.push(cur);
        self.restore_project(next);
        self.toast("已重做", true);
    }

    fn restore_project(&mut self, project: Project) {
        let old_files: Vec<String> = self.project.asset_list().into_iter().map(|a| a.file).collect();
        self.project = project;
        self.project.normalize_assets();
        let new_files: Vec<String> = self.project.asset_list().into_iter().map(|a| a.file).collect();
        if old_files != new_files {
            self.preview_paths.clear();
            self.preview_loading = true;
            self.preview_error = None;
            self.start_preview_prep();
            self.thumb_paths.clear();
            self.thumb_textures.clear();
            self.thumbs_loading.clear();
            self.waveforms.clear();
            self.waveform_loading.clear();
            self.waveforms_started = false;
            self.start_thumbs();
            self.start_waveforms();
        }
        let total = timeline_duration(&self.project);
        self.playhead = self.playhead.clamp(0.0, total.max(0.0));
        if let Some(sel) = &self.selected_segment {
            if !self.project.segments.iter().any(|s| &s.id == sel) {
                self.selected_segment = self.project.segments.first().map(|s| s.id.clone());
            }
        }
        if let Some(sel) = &self.selected_caption {
            if !self.project.captions.iter().any(|s| &s.id == sel) {
                self.selected_caption = None;
            }
        }
        if let Some(sel) = &self.selected_title {
            if !self.project.titles.iter().any(|s| &s.id == sel) {
                self.selected_title = None;
            }
        }
        self.save_now(false);
    }

    fn add_marker_at_playhead(&mut self) {
        let t = self.playhead.clamp(0.0, timeline_duration(&self.project));
        self.project.markers.push(Marker { id: paths::new_id("mark"), t, label: None });
        self.mark_dirty();
        self.toast(format!("已在 {} 打标记", format_time(t)), true);
    }

    fn import_srt_path(&mut self, path: &str) {
        let path = path.trim().trim_matches('"');
        if path.is_empty() {
            self.toast("先填写 SRT 文件路径", false);
            return;
        }
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let mut caps = timeline::parse_srt(&text);
                if caps.is_empty() {
                    self.toast("这个 SRT 里没有可识别的字幕", false);
                    return;
                }
                for c in caps.iter_mut() {
                    c.id = paths::new_id("cap");
                }
                let total = timeline_duration(&self.project).max(0.1);
                for c in caps.iter_mut() {
                    c.start = c.start.clamp(0.0, total);
                    c.end = c.end.clamp(c.start + 0.05, total);
                }
                let n = caps.len();
                self.project.captions = caps;
                self.selected_caption = self.project.captions.first().map(|c| c.id.clone());
                self.selected_segment = None;
                self.selected_title = None;
                self.mark_dirty();
                self.toast(format!("已导入 {n} 条字幕"), true);
            }
            Err(e) => self.toast(format!("读取 SRT 失败：{e}"), false),
        }
    }

    fn export_srt(&mut self) {
        let content = timeline::format_srt(&self.project.captions);
        if content.trim().is_empty() {
            self.toast("当前还没有字幕可导出", false);
            return;
        }
        #[cfg(windows)]
        let target = rfd::FileDialog::new()
            .set_title("导出 SRT 字幕")
            .add_filter("SRT 字幕", &["srt"])
            .set_file_name("captions.srt")
            .save_file()
            .map(|p| p.to_string_lossy().to_string());
        #[cfg(not(windows))]
        let target = Some(self.paths.project_dir(&self.project.id).join("captions.srt").to_string_lossy().to_string());
        let Some(target) = target else { return };
        if let Some(dir) = Path::new(&target).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match std::fs::write(&target, content) {
            Ok(_) => self.toast(format!("已导出字幕：{target}"), true),
            Err(e) => self.toast(format!("写入 SRT 失败：{e}"), false),
        }
    }

    fn add_click_marker(&mut self, x: f64, y: f64) {
        let seg = self.active_segment();
        let Some(seg) = seg else {
            self.toast("时间线上还没有片段", false);
            return;
        };
        let ai = seg.asset_index;
        let seg_i = self.project.segments.iter().position(|s| s.id == seg.id).unwrap_or(0);
        let t = self.playhead.clamp(0.0, timeline_duration(&self.project));
        let _ = seg_i;
        let click = ClickEvent {
            id: paths::new_id("clk"),
            t,
            x,
            y,
            button: "left".into(),
            enabled: true,
            asset_index: ai,
        };
        self.project.clicks.push(click);
        self.mark_dirty();
        self.toast(format!("已在 {:.2}s 记录焦点（{:.0}%, {:.0}%）", t, x * 100.0, y * 100.0), true);
    }

    fn active_segment(&self) -> Option<&Segment> {
        if let Some(id) = self.selected_segment.as_deref() {
            if let Some(s) = self.project.segments.iter().find(|s| s.id == id) {
                return Some(s);
            }
        }
        let hit = timeline::hit_at(&self.project, self.playhead)?;
        self.project.segments.get(hit.index)
    }

    fn show_inspector(&mut self, ui: &mut Ui) {
        let titles = ["画布", "片段", "运镜", "调色", "字幕"];
        let full = ui.available_rect_before_wrap();
        if full.height() < 120.0 { return; }
        let head = Rect::from_min_max(full.min, egui::pos2(full.right(), full.top() + 47.0));
        let tab = self.right_tab.min(4);
        let p = ui.painter_at(head);
        p.text(egui::pos2(head.left() + 14.0, head.center().y), Align2::LEFT_CENTER, titles[tab], theme::bold_font(13.0), Color32::from_rgb(22, 22, 20));
        p.line_segment([egui::pos2(head.left(), head.bottom() - 0.5), egui::pos2(head.right(), head.bottom() - 0.5)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 10)));

        // 旧 .seg 胶囊轨道：bg #eef0f4，激活 #2e6bff 白字
        let item_font = FontId::proportional(11.0);
        let mut widths = [0.0_f32; 5];
        let mut total_w = 0.0_f32;
        for (i, t) in titles.iter().enumerate() {
            let tw = ui.painter().layout_no_wrap((*t).to_string(), item_font.clone(), TEXT2).size().x;
            widths[i] = tw + 14.0;
            total_w += widths[i];
        }
        let pad = 3.0_f32;
        let seg_w = total_w + pad * 2.0;
        let seg_r = Rect::from_min_size(egui::pos2(head.right() - 14.0 - seg_w, head.center().y - 13.0), Vec2::new(seg_w, 26.0));
        ui.painter_at(head).rect(seg_r, CornerRadius::same(255), Color32::from_rgb(238, 240, 244), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 13)), egui::StrokeKind::Inside);
        let mut x = seg_r.left() + pad;
        for i in 0..5 {
            let r = Rect::from_min_size(egui::pos2(x, seg_r.top() + pad), Vec2::new(widths[i], 20.0));
            let sel = self.right_tab == i;
            let resp = ui.interact(r, ui.id().with(("insp_tab", i)), Sense::click());
            if sel {
                ui.painter_at(head).rect_filled(r, CornerRadius::same(255), Color32::from_rgb(46, 107, 255));
            } else if resp.hovered() {
                ui.painter_at(head).rect_filled(r, CornerRadius::same(255), Color32::from_rgba_unmultiplied(24, 24, 22, 12));
            }
            ui.painter_at(head).text(r.center(), Align2::CENTER_CENTER, titles[i], if sel { theme::bold_font(11.0) } else { item_font.clone() }, if sel { Color32::WHITE } else { Color32::from_rgb(96, 100, 114) });
            if resp.clicked() {
                self.right_tab = i;
                if i == 0 && self.left_tab == 4 { self.left_tab = 0; }
            }
            x += widths[i];
        }

        let tab = self.right_tab.min(4);
        if tab == 1 && self.selected_segment.is_none() {
            self.selected_segment = self.project.segments.first().map(|s| s.id.clone());
        }
        let body = Rect::from_min_max(egui::pos2(full.left() + 14.0, head.bottom()), egui::pos2(full.right() - 14.0, full.bottom()));
        let clip = Rect::from_min_max(egui::pos2(full.left(), head.bottom()), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)), |ui| {
            ui.set_clip_rect(clip);
            ScrollArea::vertical().id_salt(("inspector_scroll", tab)).auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(6.0);
                match tab {
                    0 => self.canvas_inspector(ui),
                    1 => self.segment_inspector(ui),
                    2 => self.motion_inspector(ui),
                    3 => self.look_inspector(ui),
                    _ => self.captions_inspector(ui),
                }
                ui.add_space(24.0);
            });
        });
    }

    fn canvas_inspector(&mut self, ui: &mut Ui) {
        let mut scene = self.project.scene.clone();
        let mut ch = false;

        insp_header(ui, icons::layers, "画布比例", None);
        ui.add_space(7.0);
        if let Some(sel) = scene_tile_grid(ui, &["16:9", "9:16", "1:1", "4:3", "3:4", "21:9", "2.39:1", "1:2.39"], &scene.ratio, false) {
            scene.ratio = sel;
            ch = true;
        }
        ui.add_space(14.0);
        let frame_opts = [("none", "无外框"), ("window-light", "浅窗口"), ("window-dark", "深窗口"), ("browser-light", "浅浏览器"), ("browser-dark", "深浏览器"), ("phone", "手机"), ("tablet", "平板")];
        let cur_frame_label = frame_opts.iter().find(|(id, _)| *id == scene.frame.as_str()).map(|(_, l)| *l).unwrap_or("无外框");
        insp_header(ui, icons::monitor, "样机外框", Some(cur_frame_label));
        ui.add_space(7.0);
        let frame_keys: Vec<&str> = frame_opts.iter().map(|(id, _)| *id).collect();
        let frame_labels: Vec<&str> = frame_opts.iter().map(|(_, l)| *l).collect();
        if let Some(sel) = scene_tile_grid_slices(ui, &frame_keys, &frame_labels, &scene.frame, true) {
            scene.frame = sel;
            ch = true;
        }
        ui.add_space(16.0);
        insp_header(ui, icons::palette, "背景", Some(if scene.bg_image.is_empty() { &scene.bg_name } else { "自定义图片" }));
        ui.add_space(8.0);
        // 渐变色板
        let sw_w = ((ui.available_width() - 5.0 * 7.0) / 6.0).max(30.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            for &(name, from, to, angle) in BG_THEMES {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(sw_w, 42.0), Sense::click());
                let sel = scene.bg_name == name && scene.bg_image.is_empty();
                if let (Some(c1), Some(c2)) = (parse_hex_color(from), parse_hex_color(to)) {
                    paint_grad_mesh(ui.painter(), r.shrink(2.5), c1, c2, angle);
                }
                ui.painter().rect(r, CornerRadius::same(9), Color32::TRANSPARENT, Stroke::new(if sel { 2.5 } else { 1.0 }, if sel { PRIMARY } else { Color32::from_rgba_unmultiplied(24, 24, 22, 26) }), egui::StrokeKind::Outside);
                if resp.clicked() {
                    scene.bg_name = name.to_string();
                    scene.bg_from = from.to_string();
                    scene.bg_to = to.to_string();
                    scene.bg_angle = angle;
                    scene.bg_image.clear();
                    ch = true;
                }
            }
        });
        ui.add_space(10.0);
        // 两个 hex 输入
        let half = (ui.available_width() - 8.0) * 0.5;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (which, color_str) in [("from", scene.bg_from.clone()), ("to", scene.bg_to.clone())] {
                let (r, _) = ui.allocate_exact_size(Vec2::new(half, 34.0), Sense::hover());
                ui.painter().rect(r, CornerRadius::same(10), SURFACE, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
                let dot = Rect::from_center_size(r.left_center() + Vec2::new(17.0, 0.0), Vec2::splat(16.0));
                if let Some(c) = parse_hex_color(&color_str) {
                    ui.painter().rect_filled(dot, CornerRadius::same(5), c);
                }
                let mut val = color_str.clone();
                let edit_rect = Rect::from_min_max(egui::pos2(r.left() + 32.0, r.top() + 4.0), egui::pos2(r.right() - 8.0, r.bottom() - 4.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(edit_rect).layout(Layout::left_to_right(Align::Center)), |ui| {
                    let resp = ui.add(egui::TextEdit::singleline(&mut val).frame(egui::Frame::NONE).font(FontId::monospace(11.5)).text_color(TEXT2).desired_width(f32::INFINITY));
                    if resp.changed() && parse_hex_color(&val).is_some() {
                        if which == "from" { scene.bg_from = val.clone(); } else { scene.bg_to = val.clone(); }
                        scene.bg_name = "自定义".into();
                        ch = true;
                    }
                });
            }
        });
        ui.add_space(8.0);
        ch |= insp_slider(ui, "渐变角度", &mut scene.bg_angle, 0.0, 360.0, 1.0, 160.0, |v| format!("{:.0}°", v));
        ui.add_space(10.0);
        // 背景图片卡片
        Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (ic, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                ui.painter().rect_filled(ic, CornerRadius::same(11), Color32::from_rgb(243, 245, 249));
                icons::image(ui.painter(), Rect::from_center_size(ic.center(), Vec2::splat(20.0)), Color32::from_rgb(120, 130, 150));
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(theme::bold("背景图片", 12.0, TEXT));
                    ui.label(RichText::new(if scene.bg_image.is_empty() { "可选：JPG / PNG，自动铺满画布并居中裁切" } else { "已设置自定义背景图，覆盖渐变色" }).size(10.0).color(MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::soft_button(ui, if scene.bg_image.is_empty() { "选择图片" } else { "更换" }).clicked() {
                        #[cfg(windows)]
                        {
                            if let Some(p) = rfd::FileDialog::new().set_title("选择背景图").add_filter("图片", &["jpg", "jpeg", "png", "webp", "bmp"]).pick_file() {
                                self.start_bg_import(p.to_string_lossy().to_string());
                            }
                        }
                        #[cfg(not(windows))]
                        {
                            self.toast("请粘贴背景图路径到下方", false);
                        }
                    }
                });
            });
            if !scene.bg_image.is_empty() {
                ui.add_space(6.0);
                if theme::soft_button(ui, "移除背景图").clicked() {
                    scene.bg_image.clear();
                    ch = true;
                }
            }
        });
        ui.add_space(16.0);
        insp_header(ui, icons::layers, "布局与边框", Some("双击滑杆复位"));
        ui.add_space(4.0);
        ch |= insp_slider(ui, "边距", &mut scene.padding, 0.0, 12.0, 0.1, 3.2, |v| format!("{:.1}%", v));
        ch |= insp_slider(ui, "圆角", &mut scene.radius, 0.0, 8.0, 0.1, 2.2, |v| format!("{:.1}%", v));
        ch |= insp_slider(ui, "阴影", &mut scene.shadow, 0.0, 100.0, 1.0, 40.0, |v| format!("{:.0}", v));
        ui.add_space(14.0);
        insp_header(ui, icons::sparkle, "镜头质感", Some("双击滑杆复位"));
        ui.add_space(4.0);
        ch |= insp_slider(ui, "暗角", &mut scene.vignette, 0.0, 100.0, 1.0, 0.0, |v| format!("{:.0}%", v));
        ch |= insp_slider(ui, "胶片颗粒", &mut scene.grain, 0.0, 100.0, 1.0, 0.0, |v| format!("{:.0}%", v));
        ch |= insp_slider(ui, "点击聚光", &mut scene.spotlight, 0.0, 100.0, 1.0, 0.0, |v| format!("{:.0}%", v));
        ui.label(RichText::new("暗角与颗粒为整片增加镜头质感；点击聚光会在点击后短暂压暗四周，把视线聚到操作位置。").size(9.5).color(MUTED));
        ui.add_space(14.0);
        insp_header(ui, icons::image, "画面方向", Some("剪映式镜像翻转"));
        ui.add_space(6.0);
        Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(11)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ch |= theme::switch_row(ui, "水平镜像", "左右翻转画面，适合自拍或纠正镜像录屏", &mut scene.flip_h);
        });
        ui.add_space(6.0);
        Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(11)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ch |= theme::switch_row(ui, "垂直翻转", "上下翻转画面，字幕、涟漪与外框不受影响", &mut scene.flip_v);
        });
        ui.add_space(10.0);
        // 原声与配乐
        Frame::new().fill(Color32::from_rgb(249, 250, 252)).stroke(Stroke::new(1.0, BorderColor::rgb(24, 24, 22, 16))).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            insp_header(ui, icons::music, "原声与配乐", None);
            ui.add_space(4.0);
            let mut muted = self.project.audio_mute;
            if theme::switch_row(ui, "静音原声", "开启后预览与导出都不使用视频原音", &mut muted) {
                self.project.audio_mute = muted;
                self.mark_dirty();
            }
            let mut vol = self.project.original_volume;
            if insp_slider(ui, "原声音量", &mut vol, 0.0, 200.0, 1.0, 100.0, |v| format!("{:.0}%", v)) {
                self.project.original_volume = vol.clamp(0.0, 200.0);
                self.mark_dirty();
            }
            let music_txt = match &self.project.music {
                Some(m) => format!("当前配乐：{}（音量 {:.0}%）", theme::truncate(&m.file, 20), m.volume),
                None => "当前还没有配乐，可在左侧「音乐」添加".into(),
            };
            ui.label(RichText::new(music_txt).size(10.5).color(FAINT));
        });
        if ch {
            self.project.scene = scene;
            self.mark_dirty();
        }
    }

    fn captions_inspector(&mut self, ui: &mut Ui) {
        let selected = self.selected_caption.clone().filter(|id| self.project.captions.iter().any(|c| &c.id == id));
        let total = timeline_duration(&self.project).max(0.5);
        if let Some(id) = selected {
            if let Some(mut cap) = self.project.captions.iter().find(|c| c.id == id).cloned() {
                let idx = self.project.captions.iter().position(|c| c.id == id).unwrap_or(0) + 1;
                let count = self.project.captions.len();
                Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 34))).corner_radius(CornerRadius::same(15)).inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    insp_header(ui, icons::captions, &format!("选中的字幕 {idx} / {count}"), Some(&format!("{} 开始", fmt_timecode(cap.start))));
                    ui.add_space(8.0);
                    let mut ch = false;
                    ch |= ui.add(egui::TextEdit::multiline(&mut cap.text).hint_text("主字幕文字").desired_rows(2).desired_width(f32::INFINITY)).changed();
                    ui.add_space(5.0);
                    let mut t2 = cap.text2.clone().unwrap_or_default();
                    if ui.add(egui::TextEdit::multiline(&mut t2).hint_text("第二语言（可选，例如 English）").desired_rows(2).desired_width(f32::INFINITY)).changed() {
                        cap.text2 = if t2.trim().is_empty() { None } else { Some(t2) };
                        ch = true;
                    }
                    ui.add_space(6.0);
                    let hw = (ui.available_width() - 8.0) * 0.5;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.vertical(|ui| {
                            ui.set_width(hw);
                            ui.label(RichText::new("开始").size(9.5).color(MUTED));
                            let mut v = cap.start;
                            if ui.add_sized([hw, 28.0], egui::DragValue::new(&mut v).speed(0.05).range(0.0..=(cap.end - 0.1).max(0.0)).fixed_decimals(2)).changed() {
                                cap.start = v.max(0.0);
                                ch = true;
                            }
                        });
                        ui.vertical(|ui| {
                            ui.set_width(hw);
                            ui.label(RichText::new("结束").size(9.5).color(MUTED));
                            let mut v = cap.end;
                            if ui.add_sized([hw, 28.0], egui::DragValue::new(&mut v).speed(0.05).range((cap.start + 0.1)..=total).fixed_decimals(2)).changed() {
                                cap.end = v.max(cap.start + 0.1);
                                ch = true;
                            }
                        });
                    });
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        if mini_chip(ui, "起点 = 播放头", false).clicked() {
                            cap.start = self.playhead.clamp(0.0, (cap.end - 0.1).max(0.0));
                            ch = true;
                        }
                        if mini_chip(ui, "终点 = 播放头", false).clicked() {
                            cap.end = self.playhead.clamp(cap.start + 0.1, total);
                            ch = true;
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("时长 {:.2}s", (cap.end - cap.start).max(0.0))).size(10.3).color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::soft_button(ui, "从这里播放").clicked() {
                                self.playhead = cap.start.clamp(0.0, total);
                                self.playing = true;
                                self.last_tick = Instant::now();
                            }
                            if theme::soft_button(ui, "删除字幕").clicked() {
                                self.project.captions.retain(|c| c.id != id);
                                self.selected_caption = None;
                                self.mark_dirty();
                            }
                        });
                    });
                    if ch {
                        if let Some(dst) = self.project.captions.iter_mut().find(|c| c.id == id) {
                            *dst = cap;
                        }
                        self.mark_dirty();
                    }
                });
                ui.add_space(14.0);
            }
        } else {
            Frame::new().fill(Color32::from_rgb(249, 250, 252)).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(13)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::bold("还没有选中字幕", 12.0, TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("在左侧「字幕」里点一条，或点上方「在播放头添加字幕」，就能在这里编辑文字与时间。").size(10.2).color(MUTED));
            });
            ui.add_space(14.0);
        }
        // 全部字幕样式
        insp_header(ui, icons::palette, "全部字幕样式", Some("作用于全片"));
        ui.add_space(8.0);
        let mut scene = self.project.scene.clone();
        let mut sch = false;
        ui.horizontal(|ui| {
            if color_swatch(ui, &scene.caption_color).clicked() {
                scene.caption_color = next_color(&scene.caption_color, &["#FFFFFF", "#F5C56B", "#7FB2FF", "#111318", "#FFE8D6"]);
                sch = true;
            }
            let mut hex = scene.caption_color.clone();
            if ui.add(egui::TextEdit::singleline(&mut hex).desired_width(82.0).font(FontId::monospace(10.0))).changed() {
                if parse_hex_color(&hex).is_some() {
                    scene.caption_color = hex;
                    sch = true;
                }
            }
            ui.label(RichText::new("文字颜色").size(10.3).color(MUTED));
        });
        ui.add_space(5.0);
        sch |= insp_slider(ui, "字号", &mut scene.caption_size, 3.2, 6.0, 0.1, 4.4, |v| format!("{:.1} %", v));
        sch |= insp_slider(ui, "底框不透明度", &mut scene.caption_bg, 0.0, 100.0, 1.0, 73.0, |v| format!("{:.0}%", v));
        sch |= insp_slider(ui, "离底部", &mut scene.caption_bottom, 78.0, 94.0, 0.5, 88.5, |v| format!("{:.1}%", v));
        if sch {
            self.project.scene = scene;
            self.mark_dirty();
        }
        ui.add_space(3.0);
        ui.label(RichText::new("字幕样式会同时作用到预览与导出画面；双语字幕的第二语言会排在主字幕下方。").size(9.8).color(MUTED));
        ui.add_space(10.0);
        left_tip(ui, "调整全部字幕样式不会改动每条字幕的文字与时间；改完随时可在「画布」里预览。");
    }

    fn segment_inspector(&mut self, ui: &mut Ui) {
        let Some(seg_id) = self.selected_segment.clone().filter(|id| self.project.segments.iter().any(|s| &s.id == id)) else {
            Frame::new().fill(Color32::from_rgb(249, 250, 252)).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(13)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::bold("先在时间线上点选一个画面片段", 12.0, TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("选中后可以在这里调变速、裁剪、旋转、动画与转场；右侧也会显示片段的时长和速度。").size(10.2).color(MUTED));
            });
            return;
        };
        let mut seg = self.project.segments.iter().find(|s| s.id == seg_id).cloned().unwrap();
        let asset = self.project.asset_at(seg.asset_index);
        let asset_dur = asset.duration.max(0.1);
        let seg_idx = self.project.segments.iter().position(|s| s.id == seg_id).unwrap_or(0);
        let seg_len = self.project.segments.len();
        let asset_aspect = asset.width.max(1) as f64 / asset.height.max(1) as f64;
        let total = timeline_duration(&self.project).max(0.5);
        let mut ch = false;
        let mut split_now = false;
        let mut delete_now = false;

        ui.horizontal(|ui| {
            insp_header(ui, icons::video, &format!("片段 {} / {}", seg_idx + 1, seg_len), Some(&format!("{} → {} 源", fmt_timecode(seg.start), fmt_timecode(seg.end))));
        });
        ui.add_space(8.0);
        // 三段统计卡
        let out_dur = timeline::clip_out_duration(&seg);
        let gap = 8.0;
        let cw = (ui.available_width() - gap * 2.0) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (label, val) in [("源素材时长", format!("{:.2}s", asset_dur.min(9999.0))), ("变速后成片时长", format!("{:.2}s", out_dur)), ("当前速度", format!("{:.2}×", seg.speed))] {
                let (r, _) = ui.allocate_exact_size(Vec2::new(cw, 62.0), Sense::hover());
                ui.painter().rect(r, CornerRadius::same(11), Color32::from_rgb(248, 250, 253), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
                ui.painter().text(egui::pos2(r.center().x, r.top() + 21.0), Align2::CENTER_CENTER, val, theme::bold_font(12.5), Color32::from_rgb(36, 84, 199));
                ui.painter().text(egui::pos2(r.center().x, r.top() + 44.0), Align2::CENTER_CENTER, label, FontId::proportional(8.8), MUTED);
            }
        });
        ui.add_space(14.0);

        // 变速
        insp_header(ui, icons::sliders, "变速", Some("0.25× – 4× · 保持音高"));
        ui.add_space(4.0);
        ch |= insp_slider(ui, "播放速度", &mut seg.speed, timeline::SPEED_MIN, timeline::SPEED_MAX, 0.05, 1.0, |v| format!("{:.2}×", v));
        for row in [&[0.5_f64, 0.75, 1.0, 1.25, 1.5][..], &[2.0_f64, 4.0][..]] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let n = row.len().max(1) as f32;
                let bw = ((ui.available_width() - 5.0 * (n - 1.0)) / n).min(66.0);
                for v in row.iter() {
                    if chip_button(ui, &format!("{}×", v), (seg.speed - *v).abs() < 0.01, bw).clicked() {
                        seg.speed = *v;
                        ch = true;
                    }
                }
            });
            ui.add_space(4.0);
        }
        ui.label(RichText::new("慢动作最低 0.25×，快进最高 4×；时间线、字幕位置与导出会一起重算，原声变速时保持音高。").size(9.5).color(MUTED));
        ui.add_space(12.0);

        // 画面裁剪
        insp_header(ui, icons::image, "画面裁剪", Some(&format!("当前 {}", crop_preset_name(&seg.crop, asset_aspect))));
        ui.add_space(6.0);
        let crops: [(&str, &str, f64, f64); 6] = [("original", "原始", 1.0, 1.0), ("16:9", "16:9", 16.0, 9.0), ("9:16", "9:16", 9.0, 16.0), ("1:1", "1:1", 1.0, 1.0), ("4:3", "4:3", 4.0, 3.0), ("3:4", "3:4", 3.0, 4.0)];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let bw = ((ui.available_width() - 25.0) / 6.0).max(28.0);
            for (id, label, _w, _h) in crops.iter() {
                let cur = crop_preset_name(&seg.crop, asset_aspect);
                if chip_button(ui, label, cur == *label, bw).clicked() {
                    if *id == "original" {
                        seg.crop = CropRect::default();
                    } else {
                        let target = _w / _h;
                        let (w, h) = if asset_aspect > target { (target / asset_aspect, 1.0) } else { (1.0, asset_aspect / target) };
                        seg.crop = timeline::sanitize_crop(&CropRect { x: (1.0 - w) / 2.0, y: (1.0 - h) / 2.0, w, h });
                    }
                    ch = true;
                }
            }
        });
        ui.add_space(5.0);
        let crop = &mut seg.crop;
        if crop.w < 0.98 || crop.h < 0.98 {
            let max_x = (1.0 - crop.w).max(0.0);
            let max_y = (1.0 - crop.h).max(0.0);
            let mut tx = if max_x > 1e-4 { crop.x / max_x * 100.0 } else { 0.0 };
            let mut ty = if max_y > 1e-4 { crop.y / max_y * 100.0 } else { 0.0 };
            if insp_slider(ui, "水平取景", &mut tx, 0.0, 100.0, 1.0, 50.0, |v| format!("{:.0}%", v)) {
                crop.x = (tx / 100.0 * max_x).clamp(0.0, max_x);
                ch = true;
            }
            if insp_slider(ui, "垂直取景", &mut ty, 0.0, 100.0, 1.0, 50.0, |v| format!("{:.0}%", v)) {
                crop.y = (ty / 100.0 * max_y).clamp(0.0, max_y);
                ch = true;
            }
        }
        if theme::action_pill(ui, "还原完整画面", Some(icons::refresh), None, 30.0, theme::PillKind::Ghost).clicked() {
            seg.crop = CropRect::default();
            ch = true;
        }
        ui.add_space(12.0);

        // 旋转
        insp_header(ui, icons::refresh, "旋转", Some("自动放大铺满，不露黑边"));
        ui.add_space(4.0);
        ch |= insp_slider(ui, "旋转角度", &mut seg.rotation, -timeline::ROTATION_LIMIT, timeline::ROTATION_LIMIT, 1.0, 0.0, |v| format!("{:.0}°", v));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let bw = (ui.available_width() - 20.0) / 5.0;
            for deg in [-30.0_f64, -15.0, 0.0, 15.0, 30.0] {
                let label = if deg == 0.0 { "回正".to_string() } else { format!("{:+}°", deg as i32) };
                if chip_button(ui, &label, (seg.rotation - deg).abs() < 0.5, bw).clicked() {
                    seg.rotation = deg;
                    ch = true;
                }
            }
        });
        ui.add_space(12.0);

        // 入场 / 出场动画
        insp_header(ui, icons::sparkle, "入场 / 出场动画", Some("缩放、位移与透明度"));
        ui.add_space(6.0);
        let mut enter_type = seg.enter.r#type.clone();
        ui.label(RichText::new("入场").size(10.0).color(MUTED));
        ui.add_space(3.0);
        // 进入动画 5 项排两行（3 + 2）
        let enter_choices: Vec<(&str, &str)> = ENTER_ANIMATIONS.iter().map(|(k, l)| (*k, *l)).collect();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let n = enter_choices.len().max(1) as f32;
            let bw = ((ui.available_width() - 5.0 * (n - 1.0)) / n).min(70.0);
            for (id, label) in enter_choices.iter() {
                if chip_button(ui, label, enter_type == *id, bw).clicked() {
                    enter_type = (*id).to_string();
                }
            }
        });
        ui.add_space(4.0);
        if enter_type != seg.enter.r#type { seg.enter.r#type = enter_type; ch = true; }
        ch |= insp_slider(ui, "入场时长", &mut seg.enter.duration, timeline::ANIMATION_MIN, timeline::ANIMATION_MAX, 0.05, 0.5, |v| format!("{:.2}s", v));
        ui.add_space(4.0);
        let mut exit_type = seg.exit.r#type.clone();
        ui.label(RichText::new("出场").size(10.0).color(MUTED));
        ui.add_space(3.0);
        let exit_choices: Vec<(&str, &str)> = EXIT_ANIMATIONS.iter().map(|(k, l)| (*k, *l)).collect();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let n = exit_choices.len().max(1) as f32;
            let bw = ((ui.available_width() - 5.0 * (n - 1.0)) / n).min(70.0);
            for (id, label) in exit_choices.iter() {
                if chip_button(ui, label, exit_type == *id, bw).clicked() {
                    exit_type = (*id).to_string();
                }
            }
        });
        ui.add_space(4.0);
        if exit_type != seg.exit.r#type { seg.exit.r#type = exit_type; ch = true; }
        ch |= insp_slider(ui, "出场时长", &mut seg.exit.duration, timeline::ANIMATION_MIN, timeline::ANIMATION_MAX, 0.05, 0.5, |v| format!("{:.2}s", v));
        ui.label(RichText::new("动画只在片段开头与结尾生效，不会改变片段总时长。").size(9.5).color(MUTED));
        ui.add_space(12.0);

        // 片头转场
        insp_header(ui, icons::wand, "片头转场", Some(if seg_idx == 0 { "首段无片头" } else { "与上一段重叠过渡" }));
        ui.add_space(6.0);
        if seg_idx == 0 {
            Frame::new().fill(Color32::from_rgb(249, 250, 252)).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(11)).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("第 1 段前面没有片段，因此不需要转场。").size(10.5).color(MUTED));
                ui.add_space(2.0);
                ui.label(RichText::new("给第 2 段设置转场后，接缝处会出现圆角标记，时间线也可直接点开调整。").size(9.5).color(FAINT));
            });
        } else {
            let mut tr = seg.transition.r#type.clone();
            for row in TRANSITIONS.chunks(3) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let bw = (ui.available_width() - 10.0) / 3.0;
                    for (id, label) in row {
                        if chip_button(ui, label, tr == *id, bw).clicked() {
                            tr = (*id).to_string();
                        }
                    }
                });
                ui.add_space(4.0);
            }
            if tr != seg.transition.r#type {
                seg.transition.r#type = tr;
                if seg.transition.r#type == "none" { seg.transition.duration = 0.5; }
                ch = true;
            }
            if seg.transition.r#type != "none" {
                ch |= insp_slider(ui, "转场时长", &mut seg.transition.duration, timeline::TRANSITION_MIN, timeline::TRANSITION_MAX, 0.05, 0.5, |v| format!("{:.2}s", v));
            }
            ui.label(RichText::new("转场发生在两段衔接处，时长不会超过前后任一段的一半。").size(9.5).color(MUTED));
        }
        ui.add_space(14.0);

        // 重置片段
        insp_header(ui, icons::refresh, "重置片段", Some("还原变速、裁剪、旋转与动画"));
        ui.add_space(6.0);
        if theme::action_pill(ui, "还原变速、裁剪、旋转与动画", Some(icons::refresh), Some(ui.available_width()), 32.0, theme::PillKind::Ghost).clicked() {
            seg.speed = 1.0;
            seg.crop = CropRect::default();
            seg.rotation = 0.0;
            seg.enter = ClipAnimation::default();
            seg.exit = ClipAnimation::default();
            ch = true;
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if theme::soft_button(ui, "在播放头拆分").clicked() { split_now = true; }
            if seg_len > 1 && theme::danger_button(ui, "删除片段").clicked() { delete_now = true; }
        });
        let _ = total;

        if ch {
            if let Some(item) = self.project.segments.iter_mut().find(|s| s.id == seg_id) {
                *item = seg;
            }
            self.mark_dirty();
        }
        if split_now {
            if timeline::split_segment_at(&mut self.project, self.playhead).is_some() {
                self.mark_dirty();
                self.toast("已拆分片段", true);
            } else {
                self.toast("播放头不在可拆分的片段内部", false);
            }
        }
        if delete_now {
            if let Some(i) = self.project.segments.iter().position(|s| s.id == seg_id) {
                timeline::delete_segment(&mut self.project, i);
                self.selected_segment = self.project.segments.first().map(|s| s.id.clone());
                self.mark_dirty();
            }
        }
    }

    fn motion_inspector(&mut self, ui: &mut Ui) {
        let active_asset = self.active_segment().map(|s| s.asset_index).unwrap_or(0);
        let mut zoom = self.project.zoom.clone();
        // 兼容旧值，保证与导出端识别的枚举一致
        if zoom.mode == "smooth" || zoom.mode == "click" { zoom.mode = "classic".into(); }
        if !matches!(zoom.mode.as_str(), "classic" | "flow" | "push") { zoom.mode = "classic".into(); }
        if !matches!(zoom.easing.as_str(), "silky" | "snappy" | "gentle") { zoom.easing = "silky".into(); }
        let mut ch = false;
        Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ch |= theme::switch_row(ui, "自动运镜", "每次点击自动推近，停留后回落", &mut zoom.enabled);
        });
        ui.add_space(14.0);
        insp_header(ui, icons::sparkle, "运镜风格", None);
        ui.add_space(7.0);
        ch |= seg_big(ui, &mut zoom.mode, &[("classic", "经典"), ("flow", "连续"), ("push", "缓慢推进")], 32.0);
        ui.add_space(6.0);
        let mode_desc = match zoom.mode.as_str() {
            "flow" => "推近时顺着画面缓慢平移，适合教程、演示与需要呼吸感的长镜头。",
            "push" => "不跟随点击，全片围绕画面中心持续缓慢推进，适合口播与风景长镜头。",
            _ => "忠于点击的克制推近，焦点落在点击位置，适合大多数教程与演示。",
        };
        ui.label(RichText::new(mode_desc).size(10.0).color(MUTED));
        ui.add_space(12.0);
        if zoom.mode == "push" {
            insp_header(ui, icons::sliders, "缓慢推进幅度", None);
            ui.add_space(4.0);
            ch |= insp_slider(ui, "推进倍率", &mut zoom.scale, 1.02, 1.8, 0.01, 1.12, |v| format!("{:.2}×", v));
            ui.label(RichText::new("倍率越高，镜头推进得越明显；1.12× 左右最自然，不会让观众察觉画面在缩放。").size(9.5).color(MUTED));
        } else {
            insp_header(ui, icons::sliders, "节奏", None);
            ui.add_space(4.0);
            ch |= insp_slider(ui, "推近倍率", &mut zoom.scale, 1.2, 3.0, 0.05, 1.9, |v| format!("{:.2}×", v));
            ch |= insp_slider(ui, "停留时长", &mut zoom.dwell, 1.0, 5.0, 0.1, 2.4, |v| format!("{:.1} s", v));
            ui.add_space(4.0);
            ui.label(RichText::new("缓动").size(10.3).color(MUTED));
            ui.add_space(4.0);
            ch |= seg_big(ui, &mut zoom.easing, &[("silky", "丝滑"), ("snappy", "迅捷"), ("gentle", "柔和")], 30.0);
            ui.add_space(4.0);
            ui.label(RichText::new(if zoom.easing == "snappy" { "迅捷：推近与回落都更干脆，适合快节奏短片。" } else if zoom.easing == "gentle" { "柔和：起落很轻，停留更从容，适合讲解与抒情段落。" } else { "丝滑：推近与回落平滑自然，适合大多数场景。" }).size(9.5).color(MUTED));
        }
        if ch {
            self.project.zoom = zoom.clone();
            self.mark_dirty();
        }
        ui.add_space(14.0);
        // 点击记录（当前素材）
        let rows: Vec<(usize, ClickEvent)> = self.project.clicks.iter().enumerate().filter(|(_, c)| c.asset_index == active_asset).map(|(i, c)| (i, c.clone())).collect();
        ui.horizontal(|ui| {
            insp_header(ui, icons::wand, "点击记录", Some(&format!("{} 次 · 开关决定是否生成运镜", rows.len())));
        });
        ui.add_space(8.0);
        if rows.is_empty() {
            Frame::new().fill(Color32::from_rgb(249, 250, 252)).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::bold("这段素材还没有点击记录", 11.8, TEXT));
                ui.add_space(2.0);
                ui.label(RichText::new("录制时自动记录点击，也可以在播放头手动添加一次缩放，或在预览画面上拾取焦点。").size(10.0).color(MUTED));
                ui.add_space(8.0);
                if theme::action_pill(ui, "在播放头添加一次缩放", Some(icons::plus), None, 30.0, theme::PillKind::Ghost).clicked() {
                    let x = 0.5;
                    let y = 0.5;
                    self.add_click_marker(x, y);
                }
            });
        } else {
            let mut toggle_idx: Option<(usize, bool)> = None;
            let mut remove_idx: Option<usize> = None;
            let mut seek_t: Option<f64> = None;
            let mut select_idx: Option<usize> = None;
            for (i, c) in &rows {
                let sel = self.selected_click == Some(*i);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
                ui.painter().rect(r, CornerRadius::same(10), if sel { Color32::from_rgb(240, 246, 255) } else { SURFACE }, Stroke::new(1.0, if sel { Color32::from_rgba_unmultiplied(46, 107, 255, 130) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 14) }), egui::StrokeKind::Inside);
                ui.painter().text(egui::pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, format!("{:02}", i + 1), FontId::monospace(9.0), FAINT);
                ui.painter().text(egui::pos2(r.left() + 32.0, r.top() + 15.0), Align2::LEFT_CENTER, fmt_timecode(c.t), FontId::monospace(10.5), PRIMARY);
                ui.painter().text(egui::pos2(r.left() + 32.0, r.top() + 32.0), Align2::LEFT_CENTER, format!("位置 {:.0}% · {:.0}%", c.x * 100.0, c.y * 100.0), FontId::proportional(9.2), MUTED);
                let on = c.enabled;
                let bg = if on { PRIMARY } else { Color32::from_rgb(214, 219, 229) };
                let track = Rect::from_min_size(r.right_top() + Vec2::new(-80.0, 11.0), Vec2::new(44.0, 24.0));
                ui.painter().rect_filled(track, CornerRadius::same(12), bg);
                let cx = if on { track.right() - 12.0 } else { track.left() + 12.0 };
                ui.painter().circle_filled(egui::pos2(cx, track.center().y), 9.5, Color32::WHITE);
                let hit = ui.interact(track, ui.id().with(("click_sw_hit", i)), Sense::click());
                if hit.clicked() {
                    toggle_idx = Some((*i, !c.enabled));
                }
                let tr = Rect::from_center_size(r.right_top() + Vec2::new(-12.0, 23.0), Vec2::splat(24.0));
                let tr_resp = ui.interact(tr, ui.id().with(("click_del", i)), Sense::click());
                icons::trash(ui.painter(), Rect::from_center_size(tr.center(), Vec2::splat(13.0)), if tr_resp.hovered() { Color32::from_rgb(190, 64, 52) } else { FAINT });
                if tr_resp.clicked() {
                    remove_idx = Some(*i);
                } else if resp.clicked() {
                    seek_t = Some(c.t);
                    select_idx = Some(*i);
                }
                ui.add_space(5.0);
            }
            if let Some((i, v)) = toggle_idx {
                if let Some(c) = self.project.clicks.get_mut(i) { c.enabled = v; }
                self.mark_dirty();
            }
            if let Some(i) = remove_idx {
                if i < self.project.clicks.len() {
                    self.project.clicks.remove(i);
                    self.selected_click = None;
                    self.mark_dirty();
                }
            }
            if let Some(t) = seek_t {
                self.playhead = t.clamp(0.0, timeline_duration(&self.project));
            }
            if let Some(i) = select_idx {
                self.selected_click = Some(i);
            }
        }
        ui.add_space(12.0);
        // 选中的运镜
        if let Some(i) = self.selected_click {
            if let Some(c) = self.project.clicks.get(i).cloned() {
                insp_header(ui, icons::monitor, "选中的运镜", None);
                ui.add_space(6.0);
                Frame::new().fill(Color32::from_rgb(240, 246, 255)).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 40))).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(theme::bold(&format!("点击 {:02} · {} · 位置 {:.0}% / {:.0}%", i + 1, fmt_timecode(c.t), c.x * 100.0, c.y * 100.0), 11.0, TEXT));
                    ui.add_space(2.0);
                    ui.label(RichText::new("这次点击会在该时间点生成一段推近，结束后缓缓回落到全景。").size(9.5).color(MUTED));
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        if theme::soft_button(ui, "跳到这一次").clicked() {
                            self.playhead = c.t.clamp(0.0, timeline_duration(&self.project));
                        }
                        if theme::soft_button(ui, "删除这次点击").clicked() {
                            if i < self.project.clicks.len() { self.project.clicks.remove(i); }
                            self.selected_click = None;
                            self.mark_dirty();
                        }
                    });
                });
                ui.add_space(10.0);
            }
        }
        left_tip(ui, "点击记录来自录制时的鼠标操作；关闭某一条后它不会参与推近，但仍保留在工程里方便以后重新打开。");
    }

    fn look_inspector(&mut self, ui: &mut Ui) {
        let mut scene = self.project.scene.clone();
        let mut ch = false;
        insp_header(ui, icons::palette, "滤镜", Some("剪映式预设 · 可继续微调"));
        ui.add_space(8.0);
        let presets: [(&str, &str, [&str; 2]); 8] = [
            ("none", "原图", ["#DCE6F4", "#F7F9FE"]),
            ("clear", "清透", ["#C9E6FF", "#F2FBFF"]),
            ("warm", "暖阳", ["#FFD7A8", "#FFF0D9"]),
            ("cool", "冷调", ["#B8D5FF", "#EAF4FF"]),
            ("film", "胶片", ["#C9B99B", "#EFE6D4"]),
            ("vivid", "鲜明", ["#FF9D7A", "#FFE37A"]),
            ("mono", "黑白", ["#9FA4AD", "#E5E7EB"]),
            ("dusk", "暮色", ["#7A78B8", "#D8C7E8"]),
        ];
        let cur_filter = if scene.filter_id.is_empty() { "none".to_string() } else { scene.filter_id.clone() };
        for chunk in presets.chunks(4) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let cw = (ui.available_width() - 21.0) / 4.0;
                for (id, name, sw) in chunk {
                    let sel = cur_filter == *id;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, 70.0), Sense::click());
                    ui.painter().rect(r, CornerRadius::same(11), SURFACE, Stroke::new(if sel { 1.5 } else { 1.0 }, if sel { PRIMARY } else if resp.hovered() { Color32::from_rgba_unmultiplied(46, 107, 255, 80) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 18) }), egui::StrokeKind::Inside);
                    let swr = Rect::from_min_size(r.min + Vec2::new(7.0, 7.0), Vec2::new(cw - 14.0, 34.0));
                    let c1 = parse_hex_color(sw[0]).unwrap_or(Color32::from_rgb(210, 220, 235));
                    let c2 = parse_hex_color(sw[1]).unwrap_or(Color32::from_rgb(245, 248, 252));
                    paint_grad_mesh(ui.painter(), swr, c1, c2, 135.0);
                    ui.painter().rect(swr, CornerRadius::same(7), Color32::TRANSPARENT, Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 12)), egui::StrokeKind::Inside);
                    ui.painter().text(egui::pos2(r.center().x, r.top() + 54.0), Align2::CENTER_CENTER, *name, if sel { theme::bold_font(10.0) } else { FontId::proportional(10.0) }, if sel { Color32::from_rgb(36, 84, 199) } else { TEXT });
                    if sel {
                        ui.painter().circle_filled(swr.right_top() + Vec2::new(-1.0, 1.0), 7.0, PRIMARY);
                        icons::check(ui.painter(), Rect::from_center_size(swr.right_top() + Vec2::new(-1.0, 1.0), Vec2::splat(9.0)), Color32::WHITE);
                    }
                    if resp.clicked() && !sel {
                        apply_filter_preset(&mut scene, id);
                        ch = true;
                    }
                }
            });
            ui.add_space(7.0);
        }
        ui.add_space(6.0);
        insp_header(ui, icons::sliders, "调节", Some("双击滑杆复位"));
        ui.add_space(4.0);
        ch |= insp_slider(ui, "亮度", &mut scene.brightness, -100.0, 100.0, 1.0, 0.0, |v| format!("{:.0}", v));
        ch |= insp_slider(ui, "对比度", &mut scene.contrast, -100.0, 100.0, 1.0, 0.0, |v| format!("{:.0}", v));
        ch |= insp_slider(ui, "饱和度", &mut scene.saturation, -100.0, 100.0, 1.0, 0.0, |v| format!("{:.0}", v));
        ch |= insp_slider(ui, "色相", &mut scene.hue, -180.0, 180.0, 1.0, 0.0, |v| format!("{:.0}°", v));
        if ch {
            if scene.filter_id.is_empty() { scene.filter_id = "none".into(); }
        }
        ui.add_space(6.0);
        if theme::action_pill(ui, "还原原图", Some(icons::refresh), None, 30.0, theme::PillKind::Ghost).clicked() {
            apply_filter_preset(&mut scene, "none");
            ch = true;
        }
        ui.add_space(10.0);
        left_tip(ui, "调色只作用于视频画面，不改变背景与外框；预览与导出共用同一组参数，随时可还原。");
        if ch {
            self.project.scene = scene;
            self.mark_dirty();
        }
    }

    fn start_bg_import(&mut self, src: String) {
        let paths = self.paths.clone();
        let bus = self.bus.clone();
        let pid = self.project.id.clone();
        std::thread::spawn(move || {
            let result = services::import_background_image(&paths, &pid, &src);
            bus.push(AppEvent::BgImageSelected { project_id: pid, result });
        });
    }

    fn show_timeline(&mut self, ui: &mut Ui, total: f64) {
        // v0.18.8 时间线：高 292，工具条 42，标尺 36，底部全览条 26；位于中央列、不再是独立圆角卡片
        let full = ui.available_rect_before_wrap();
        if full.height() < 180.0 {
            return;
        }
        let tl_bg = Color32::from_rgb(243, 245, 248);
        ui.painter().rect_filled(full, 0.0, tl_bg);
        let toolbar_r = Rect::from_min_max(egui::pos2(full.left() + 12.0, full.top() + 7.0), egui::pos2(full.right() - 12.0, full.top() + 35.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(toolbar_r).layout(Layout::left_to_right(Align::Center)), |ui| {
            // 顶部工具栏
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if timeline_tool_button(ui, icons::split, "分割", true).clicked() {
                    if timeline::split_segment_at(&mut self.project, self.playhead).is_some() {
                        self.mark_dirty();
                        self.toast("已拆分片段", true);
                    } else {
                        self.toast("播放头不在可拆分片段内部", false);
                    }
                }
                let has_selection = self.selected_segment.is_some() || self.selected_caption.is_some() || self.selected_title.is_some();
                if timeline_tool_button(ui, icons::trash, "删除", has_selection).clicked() {
                    if let Some(cap_id) = self.selected_caption.clone() {
                        self.project.captions.retain(|c| c.id != cap_id);
                        self.selected_caption = None;
                        self.mark_dirty();
                    } else if let Some(tt_id) = self.selected_title.clone() {
                        self.project.titles.retain(|t| t.id != tt_id);
                        self.selected_title = None;
                        self.mark_dirty();
                    } else if let Some(sel) = self.selected_segment.clone() {
                        if let Some(i) = self.project.segments.iter().position(|s| s.id == sel) {
                            timeline::delete_segment(&mut self.project, i);
                            self.selected_segment = self.project.segments.get(i.min(self.project.segments.len().saturating_sub(1))).map(|s| s.id.clone());
                            self.mark_dirty();
                        }
                    }
                }
                if timeline_tool_button(ui, icons::copy, "复制", has_selection).clicked() {
                    self.duplicate_selection();
                }
                toolbar_divider(ui);
                if timeline_tool_icon(ui, icons::undo, "撤销 Ctrl+Z").clicked() { self.undo(); }
                if timeline_tool_icon(ui, icons::redo, "重做 Ctrl+Shift+Z").clicked() { self.redo(); }
                toolbar_divider(ui);
                if timeline_tool_button(ui, icons::captions, "字幕", true).clicked() {
                    if total <= 0.05 {
                        self.toast("请先导入视频再添加字幕", false);
                    } else {
                        let start = self.playhead.clamp(0.0, (total - 0.4).max(0.0));
                        let end = (start + 1.6).min(total.max(start + 0.4));
                        let cap = Caption { id: paths::new_id("cap"), start, end, text: "新字幕".into(), text2: None };
                        self.project.captions.push(cap.clone());
                        self.selected_caption = Some(cap.id.clone());
                        self.selected_segment = None;
                        self.selected_title = None;
                        self.right_tab = 4;
                        self.mark_dirty();
                        self.toast("已在播放头处添加字幕，可在右侧编辑", true);
                    }
                }
                if timeline_tool_button(ui, icons::title, "标题", true).clicked() {
                    if total <= 0.05 {
                        self.toast("请先导入视频再添加标题", false);
                    } else {
                        let start = self.playhead.clamp(0.0, (total - 0.6).max(0.0));
                        let end = (start + 2.4).min(total.max(start + 0.6));
                        let t = TitleLayer {
                            id: paths::new_id("ttl"), text: "标题".into(), subtext: String::new(), start, end,
                            x: 50.0, y: 38.0, size: 6.0, color: "#FFFFFF".into(), bg_color: "#0B1220".into(), bg_opacity: 0.0,
                            bold: true, align: "center".into(), enter: "rise".into(), exit: "fade".into(), anim_duration: 0.45,
                        };
                        self.project.titles.push(t.clone());
                        self.selected_title = Some(t.id.clone());
                        self.selected_segment = None;
                        self.selected_caption = None;
                        self.left_tab = 3;
                        self.mark_dirty();
                    }
                }
                if timeline_tool_button(ui, icons::flag, "标记", true).clicked() {
                    self.add_marker_at_playhead();
                }
                toolbar_divider(ui);
                let wf_on = self.settings.timeline_waveform;
                if timeline_toggle_button(ui, icons::waveform, "波形", wf_on).on_hover_text("在画面片段上显示原声波形").clicked() {
                    self.settings.timeline_waveform = !wf_on;
                    self.settings.save(&self.paths);
                }
                let snap_on = self.settings.timeline_snap;
                if timeline_toggle_button(ui, icons::magnet, "吸附", snap_on).on_hover_text("拖动字幕、标题或裁剪片段时吸附播放头与相邻边界").clicked() {
                    self.settings.timeline_snap = !snap_on;
                    self.settings.save(&self.paths);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if timeline_tool_icon(ui, icons::maximize, "适配全部").clicked() {
                        self.timeline_fitted = false;
                    }
                    if timeline_tool_icon(ui, icons::plus, "放大时间线").clicked() {
                        self.timeline_zoom = (self.timeline_zoom * 1.18).clamp(8.0, 220.0);
                        self.timeline_fitted = true;
                    }
                    // 旧 .slider-tl：84×14 细蓝轨 + 蓝边白心圆钮
                    let (sr, sresp) = ui.allocate_exact_size(Vec2::new(84.0, 18.0), Sense::click_and_drag());
                    let t = ((self.timeline_zoom - 8.0) / (220.0 - 8.0)).clamp(0.0, 1.0);
                    let track = Rect::from_min_size(egui::pos2(sr.left() + 2.0, sr.center().y - 2.0), Vec2::new(sr.width() - 4.0, 4.0));
                    ui.painter().rect_filled(track, CornerRadius::same(2), Color32::from_rgba_unmultiplied(24, 24, 22, 33));
                    let kx = track.left() + track.width() * t;
                    ui.painter().rect_filled(Rect::from_min_size(track.min, Vec2::new((kx - track.left()).max(1.0), track.height())), CornerRadius::same(2), PRIMARY);
                    ui.painter().circle_filled(egui::pos2(kx, sr.center().y), 6.0, Color32::WHITE);
                    ui.painter().circle_stroke(egui::pos2(kx, sr.center().y), 6.0, Stroke::new(2.0, PRIMARY));
                    if sresp.dragged() || sresp.clicked() {
                        if let Some(pos) = sresp.interact_pointer_pos() {
                            let nt = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
                            self.timeline_zoom = (8.0 + nt * (220.0 - 8.0)).clamp(8.0, 220.0);
                            self.timeline_fitted = true;
                        }
                    }
                    if timeline_tool_icon(ui, icons::minus, "缩小时间线").clicked() {
                        self.timeline_zoom = (self.timeline_zoom * 0.85).clamp(8.0, 220.0);
                        self.timeline_fitted = true;
                    }
                });
            });
        });
        ui.painter().line_segment([egui::pos2(full.left(), full.top() + 42.0), egui::pos2(full.right(), full.top() + 42.0)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 10)));

        let overview_bar_h = 26.0_f32;
        let rect = Rect::from_min_max(egui::pos2(full.left(), full.top() + 42.0), egui::pos2(full.right(), full.bottom() - overview_bar_h));
        let ov_bar = Rect::from_min_max(egui::pos2(full.left(), rect.bottom()), full.max);
        let gutter = 92.0_f32;
        let view_x = rect.left() + gutter;
        let view_w = (rect.width() - gutter).max(50.0);
        let ruler_h = 36.0_f32;
        let cap_h = 28.0_f32;
        let title_h = 28.0_f32;
        let video_h = 62.0_f32;
        let motion_h = 26.0_f32;
        let row_gap = 8.0_f32;
        let top = ruler_h + 4.0;
        let y_cap = rect.top() + top;
        let y_title = y_cap + cap_h + row_gap;
        let y_video = y_title + title_h + row_gap;
        let y_motion = y_video + video_h + row_gap;
        let y_overview = ov_bar.top() + 4.0;

        if !self.timeline_fitted {
            let fit = (view_w - 24.0) / (total.max(1.0) as f32);
            self.timeline_zoom = fit.clamp(8.0, 160.0);
            self.timeline_scroll = 0.0;
            self.timeline_fitted = true;
        }
        if self.playing && self.selected_segment.is_none() {
            let px = self.playhead as f32 * self.timeline_zoom;
            if px < self.timeline_scroll + 30.0 || px > self.timeline_scroll + view_w - 60.0 {
                self.timeline_scroll = (px - view_w * 0.35).max(0.0);
            }
        }
        let px_per_sec = self.timeline_zoom;
        let scroll = self.timeline_scroll;
        let content_w = (total as f32 * px_per_sec).max(view_w);
        let max_scroll = (content_w - view_w).max(0.0);
        self.timeline_scroll = self.timeline_scroll.clamp(0.0, max_scroll);
        let scroll = self.timeline_scroll;

        // 背景：平铺浅灰 + 92px gutter + 36px 标尺 + 四轨道浅底板
        let painter = ui.painter_at(rect);
        let sep_x = rect.left() + gutter;
        painter.line_segment([egui::pos2(sep_x, rect.top()), egui::pos2(sep_x, rect.bottom())], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 10)));
        let ruler = Rect::from_min_max(egui::pos2(view_x, rect.top()), egui::pos2(rect.right(), rect.top() + ruler_h));
        painter.rect_filled(ruler, 0.0, Color32::from_rgba_unmultiplied(24, 24, 22, 3));
        painter.line_segment([ruler.left_bottom(), ruler.right_bottom()], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 12)));
        for (y, h, motion) in [(y_cap, cap_h, false), (y_title, title_h, false), (y_video, video_h, false), (y_motion, motion_h, true)] {
            let lane = Rect::from_min_max(egui::pos2(view_x, y), egui::pos2(rect.right(), y + h));
            let bg = if motion { Color32::from_rgba_unmultiplied(100, 140, 255, 9) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 5) };
            let border = if motion { Color32::from_rgba_unmultiplied(100, 140, 255, 14) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 7) };
            painter.rect(lane, CornerRadius::same(7), bg, Stroke::new(1.0, border), egui::StrokeKind::Inside);
        }
        let hover_pos = ui.input(|i| i.pointer.hover_pos());

        // 数据快照，避免绘制时与贴图缓存可变借用冲突
        let segments = self.project.segments.clone();
        let assets = self.project.asset_list();
        let captions = self.project.captions.clone();
        let titles = self.project.titles.clone();
        let markers = self.project.markers.clone();
        let zoom_style = self.project.zoom.clone();
        let sessions = zoom_sessions(&self.project);
        let selected_segment = self.selected_segment.clone();
        let selected_caption = self.selected_caption.clone();
        let selected_title = self.selected_title.clone();
        let waveforms = self.waveforms.clone();
        let show_waveform = self.settings.timeline_waveform;
        let snap_enabled = self.settings.timeline_snap;

        // gutter 标签（旧 .tl-label：icon 蓝、文字 #4b4e5a 11px、计数 em 小胶囊）
        {
            let p = ui.painter_at(Rect::from_min_size(rect.min, Vec2::new(gutter, rect.height())));
            let label_col = Color32::from_rgb(75, 78, 90);
            let icon_col = Color32::from_rgb(46, 107, 255);
            for (icon, label, count, y, h) in [
                (icons::captions as theme::IconFn, "字幕", captions.len(), y_cap, cap_h),
                (icons::title as theme::IconFn, "标题", titles.len(), y_title, title_h),
                (icons::video as theme::IconFn, "画面", segments.len(), y_video, video_h),
                (icons::sparkle as theme::IconFn, "运镜", sessions.len(), y_motion, motion_h),
            ] {
                let cy = y + h * 0.5;
                let ir = Rect::from_center_size(egui::pos2(rect.left() + 19.0, cy), Vec2::splat(14.0));
                icon(&p, ir, icon_col);
                p.text(egui::pos2(rect.left() + 31.0, cy), Align2::LEFT_CENTER, label, FontId::proportional(11.0), label_col);
                if count > 0 {
                    let txt = format!("{count}");
                    let cw = txt.len() as f32 * 5.6 + 8.0;
                    let cr = Rect::from_min_size(egui::pos2(rect.left() + 31.0 + label.chars().count() as f32 * 11.0 + 6.0, cy - 7.0), Vec2::new(cw, 14.0));
                    p.rect_filled(cr, CornerRadius::same(4), Color32::from_rgba_unmultiplied(24, 24, 22, 12));
                    p.text(cr.center(), Align2::CENTER_CENTER, txt, FontId::proportional(9.0), Color32::from_rgb(110, 113, 125));
                }
            }
        }

        // 时间标尺：刻度在标尺底边，刻度文字在标尺下方（旧 .tl-tick/.tl-tick-label）
        let content_clip = Rect::from_min_max(egui::pos2(view_x, rect.top()), egui::pos2(rect.right(), rect.bottom()));
        let cp = ui.painter_at(content_clip);
        let nice_steps = [0.25_f64, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0];
        let step = nice_steps.iter().copied().find(|st| *st * px_per_sec as f64 >= 52.0).unwrap_or(120.0);
        let mut sec = 0.0_f64;
        loop {
            let x = view_x + sec as f32 * px_per_sec - scroll;
            if x > rect.right() + 20.0 { break; }
            if x >= view_x - 20.0 {
                cp.line_segment([egui::pos2(x, ruler.bottom() - 9.0), egui::pos2(x, ruler.bottom())], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 58)));
                cp.text(egui::pos2(x + 4.0, ruler.bottom() - 8.0), Align2::LEFT_CENTER, fmt_clock(sec), FontId::monospace(9.0), Color32::from_rgb(110, 113, 125));
            }
            for k in 1..4 {
                let t = sec + step * k as f64 / 4.0;
                let xm = view_x + t as f32 * px_per_sec - scroll;
                if xm >= view_x - 1.0 && xm <= rect.right() + 1.0 {
                    cp.line_segment([egui::pos2(xm, ruler.bottom() - 5.0), egui::pos2(xm, ruler.bottom())], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 27)));
                }
            }
            sec += step;
            if sec > 36000.0 { break; }
        }

        // 标记（旧 .tl-marker：标签胶囊压在标尺上方，蓝字浅底）
        for m in &markers {
            let mx = view_x + m.t as f32 * px_per_sec - scroll;
            if mx < view_x - 60.0 || mx > rect.right() + 60.0 { continue; }
            let label = m.label.clone().unwrap_or_else(|| "标记".into());
            let label = theme::truncate(&label, 10);
            let tw = label.chars().count() as f32 * 9.5 + 28.0;
            let pr = Rect::from_min_size(egui::pos2(mx - 10.0, rect.top() + 4.0), Vec2::new(tw, 18.0));
            cp.rect_filled(pr, CornerRadius::same(5), Color32::from_rgb(238, 240, 244));
            let fc = egui::pos2(pr.left() + 10.0, pr.center().y);
            cp.add(egui::Shape::convex_polygon(
                vec![fc + Vec2::new(-3.0, -5.0), fc + Vec2::new(4.5, -5.0), fc + Vec2::new(4.5, 5.0), fc + Vec2::new(-3.0, 5.0)],
                Color32::from_rgb(226, 146, 36), Stroke::NONE,
            ));
            cp.line_segment([egui::pos2(fc.x - 3.0, fc.y - 5.0), egui::pos2(fc.x - 3.0, fc.y + 5.0)], Stroke::new(1.4, Color32::from_rgb(180, 110, 20)));
            cp.text(egui::pos2(pr.left() + 19.0, pr.center().y), Align2::LEFT_CENTER, label, FontId::proportional(9.5), Color32::from_rgb(36, 84, 199));
        }

        // 画面片段
        let layout = build_timeline_layout(&segments);
        let mut seg_rects: Vec<(usize, Rect)> = Vec::new();
        let mut seam_buttons: Vec<(usize, egui::Pos2)> = Vec::new();
        for sp in &layout.spans {
            let x0 = view_x + sp.start as f32 * px_per_sec - scroll;
            let x1 = view_x + sp.end as f32 * px_per_sec - scroll;
            let r = Rect::from_min_max(egui::pos2(x0.max(view_x - 2400.0), y_video), egui::pos2(x1, y_video + video_h));
            seg_rects.push((sp.index, r));
            let sel = segments.get(sp.index).map(|s| selected_segment.as_deref() == Some(s.id.as_str())).unwrap_or(false);
            // 旧 .tl-clip：浅底 #f9fafb、深色投影、选中亮蓝边 + 外圈光
            cp.rect_filled(r.translate(Vec2::new(0.0, 4.0)).expand(1.0), CornerRadius::same(10), Color32::from_rgba_unmultiplied(24, 24, 22, 28));
            cp.rect_filled(r.translate(Vec2::new(0.0, 2.0)), CornerRadius::same(9), Color32::from_rgba_unmultiplied(24, 24, 22, 34));
            cp.rect_filled(r, CornerRadius::same(8), Color32::from_rgb(249, 250, 251));
            let clip_p = cp.with_clip_rect(r.intersect(content_clip));
            // 缩略图条
            let thumbs_opt = self.thumb_paths.get(&sp.asset_index).cloned();
            if let Some(thumbs) = thumbs_opt {
                let inner = r.shrink2(Vec2::new(1.0, 1.0));
                let per = 62.0_f32;
                let count = ((inner.width() / per).ceil() as usize).clamp(1, 36);
                for k in 0..count {
                    let t_local = sp.source_start + (sp.source_end - sp.source_start) * (k as f64 + 0.5) / count as f64;
                    let best = thumbs.iter().min_by(|a, b| (a.0 - t_local).abs().partial_cmp(&(b.0 - t_local).abs()).unwrap_or(std::cmp::Ordering::Equal));
                    let cell = Rect::from_min_size(egui::pos2(inner.left() + k as f32 * per, inner.top()), Vec2::new((per - 1.5).max(8.0), inner.height()));
                    if cell.left() > rect.right() || cell.right() < view_x { continue; }
                    if let Some((_, p)) = best {
                        let key = p.to_string_lossy().to_string();
                        if let Some(tex) = self.load_texture_file(ui.ctx(), &key, p) {
                            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                            let dst = cover_rect(tex.size_vec2(), cell);
                            clip_p.add(egui::Shape::image(tex.id(), dst, uv, Color32::from_white_alpha(218)));
                        }
                    }
                }
            }
            // v0.20：原声波形（画在缩略图条下半部，可随时用工具栏「波形」开关隐藏）
            if show_waveform {
                if let Some(peaks) = waveforms.get(&sp.asset_index) {
                    let adur = assets.get(sp.asset_index).map(|a| a.duration).unwrap_or(0.0);
                    if !peaks.is_empty() && adur > 0.01 && r.width() > 24.0 {
                        let band_top = r.top() + 23.0;
                        let band_bottom = r.bottom() - 20.0;
                        if band_bottom - band_top > 5.0 {
                            let band = Rect::from_min_max(egui::pos2(r.left() + 1.0, band_top), egui::pos2(r.right() - 1.0, band_bottom));
                            let band_clip = band.intersect(r.intersect(content_clip));
                            if band_clip.width() > 2.0 {
                                let bp = cp.with_clip_rect(band_clip);
                                bp.rect_filled(band, CornerRadius::same(3), Color32::from_rgba_unmultiplied(250, 252, 255, 168));
                                let cy = band.center().y;
                                let amp = (band.height() * 0.5 - 1.5).max(1.0) * 0.82;
                                let mut x = band.left() + 1.5;
                                while x < band.right() - 1.0 {
                                    let frac = ((x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0) as f64;
                                    let src_t = sp.source_start + (sp.source_end - sp.source_start) * frac;
                                    let pi = ((src_t / adur) * (peaks.len() as f64 - 1.0)).round().clamp(0.0, (peaks.len() - 1) as f64) as usize;
                                    let p = peaks[pi].clamp(0.0, 1.0);
                                    let h = (p * amp).max(0.6);
                                    bp.line_segment([egui::pos2(x, cy - h), egui::pos2(x, cy + h)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 150)));
                                    x += 2.7;
                                }
                            }
                        }
                    }
                }
            }
            if sel {
                cp.rect_stroke(r.expand(2.0), CornerRadius::same(10), Stroke::new(2.0, Color32::from_rgba_unmultiplied(100, 140, 255, 90)), egui::StrokeKind::Inside);
            }
            cp.rect_stroke(r, CornerRadius::same(8), Stroke::new(if sel { 1.5 } else { 1.0 }, if sel { Color32::from_rgb(100, 140, 255) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 20) }), egui::StrokeKind::Inside);
            // 标题标签（旧 .tl-clip-label：#eef0f4 底、#2454c7 字）
            let label = format!("第{}段  {:.1}s", sp.index + 1, sp.duration);
            let lab_text = theme::truncate(&label, ((r.width() - 24.0) / 5.8).max(2.0) as usize);
            let lab_galley = cp.layout_no_wrap(lab_text, FontId::proportional(10.0), Color32::from_rgb(36, 84, 199));
            let lab_r = Rect::from_min_size(r.min + Vec2::new(6.0, 5.0), Vec2::new((lab_galley.size().x + 12.0).min(r.width() - 10.0), 16.0));
            cp.rect_filled(lab_r, CornerRadius::same(5), Color32::from_rgb(238, 240, 244));
            cp.galley(lab_r.min + Vec2::new(6.0, (lab_r.height() - lab_galley.size().y) * 0.5), lab_galley, Color32::from_rgb(36, 84, 199));
            // 底部徽标：只保留变速 / 裁剪 / 动画（旧 .tl-clip-badges，不再显示“素材N”）
            let mut bx = r.left() + 6.0;
            let by = r.bottom() - 19.0;
            let mut tags: Vec<(String, bool)> = Vec::new();
            if let Some(seg) = segments.get(sp.index) {
                if (seg.speed - 1.0).abs() > 0.01 { tags.push((format!("{:.1}×", seg.speed), true)); }
                if seg.crop.w < 0.99 || seg.crop.h < 0.99 { tags.push(("裁剪".into(), false)); }
                if seg.enter.r#type != "none" || seg.exit.r#type != "none" { tags.push(("动画".into(), false)); }
            }
            for (tag, is_speed) in tags {
                let gw = cp.layout_no_wrap(tag.clone(), FontId::proportional(8.5), Color32::WHITE).size().x + 8.0;
                if bx + gw > r.right() - 4.0 { break; }
                let br = Rect::from_min_size(egui::pos2(bx, by), Vec2::new(gw, 14.0));
                cp.rect_filled(br, CornerRadius::same(4), if is_speed { Color32::from_rgba_unmultiplied(36, 84, 199, 235) } else { Color32::from_rgba_unmultiplied(18, 24, 38, 184) });
                cp.text(br.center(), Align2::CENTER_CENTER, &tag, FontId::proportional(8.5), Color32::from_rgb(244, 246, 251));
                bx += gw + 3.0;
            }
            // 选中把手：8px 渐变浅蓝（旧 .tl-handle）
            if sel {
                let hl = Rect::from_min_size(r.min, Vec2::new(8.0, r.height()));
                let hr = Rect::from_min_max(egui::pos2(r.right() - 8.0, r.top()), r.max);
                clip_p.rect_filled(hl, CornerRadius::same(8), Color32::from_rgba_unmultiplied(224, 233, 255, 200));
                clip_p.rect_filled(Rect::from_min_size(hl.min, Vec2::new(3.0, hl.height())), CornerRadius::same(3), Color32::from_rgba_unmultiplied(100, 140, 255, 120));
                clip_p.rect_filled(hr, CornerRadius::same(8), Color32::from_rgba_unmultiplied(224, 233, 255, 200));
                clip_p.rect_filled(Rect::from_min_max(egui::pos2(hr.right() - 3.0, hr.top()), hr.max), CornerRadius::same(3), Color32::from_rgba_unmultiplied(100, 140, 255, 120));
            }
            // 接缝转场圆钮：旧版空态只 hover 附近时显示（opacity .28）；已有转场常显
            if sp.index > 0 {
                let seam = egui::pos2(x0, y_video + 12.0);
                seam_buttons.push((sp.index, seam));
                let seg_tr = segments.get(sp.index).map(|s| s.transition.r#type.clone()).unwrap_or_else(|| "none".into());
                let (txt, has) = match seg_tr.as_str() {
                    "dissolve" => ("叠", true), "black" => ("黑", true), "white" => ("白", true),
                    "push-left" => ("左", true), "push-right" => ("右", true), _ => ("+", false),
                };
                let near = hover_pos.map(|h| (h.x - seam.x).abs() <= 22.0 && (h.y - seam.y).abs() <= 22.0).unwrap_or(false) || self.seg_move.is_some();
                if has || near {
                    cp.circle_filled(seam, 10.0, if has { Color32::from_rgb(46, 107, 255) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 235) });
                    cp.circle_stroke(seam, 10.0, Stroke::new(1.0, if has { Color32::from_rgb(46, 107, 255) } else { Color32::from_rgba_unmultiplied(46, 107, 255, 115) }));
                    cp.text(seam, Align2::CENTER_CENTER, txt, if has { theme::bold_font(8.8) } else { FontId::proportional(12.0) }, if has { Color32::WHITE } else { Color32::from_rgb(36, 84, 199) });
                }
            }
        }
        if layout.spans.is_empty() {
            cp.text(egui::pos2(view_x + view_w * 0.5, y_video + video_h * 0.5), Align2::CENTER_CENTER, "时间线为空，请从左侧导入视频", FontId::proportional(13.0), MUTED);
        }

        // 字幕轨道（旧 .tl-caption：浅灰底蓝字，选中蓝底浅边）
        for c in &captions {
            let x0 = view_x + c.start as f32 * px_per_sec - scroll;
            let x1 = view_x + c.end as f32 * px_per_sec - scroll;
            let r = Rect::from_min_max(egui::pos2(x0.max(view_x - 1800.0), y_cap), egui::pos2(x1, y_cap + cap_h));
            let sel = selected_caption.as_deref() == Some(c.id.as_str());
            if sel {
                cp.rect_stroke(r.expand(2.0), CornerRadius::same(9), Stroke::new(2.0, Color32::from_rgba_unmultiplied(100, 140, 255, 41)), egui::StrokeKind::Inside);
            }
            cp.rect_filled(r, CornerRadius::same(7), if sel { Color32::from_rgba_unmultiplied(100, 140, 255, 61) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 14) });
            cp.rect_stroke(r, CornerRadius::same(7), Stroke::new(if sel { 1.4 } else { 1.0 }, if sel { Color32::from_rgba_unmultiplied(224, 233, 255, 166) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 16) }), egui::StrokeKind::Inside);
            let pad = 8.0;
            let max_chars = ((r.width() - pad * 2.0) / 11.0).max(1.0) as usize;
            cp.text(r.min + Vec2::new(pad, cap_h * 0.5), Align2::LEFT_CENTER, theme::truncate(&c.text.replace('\n', " "), max_chars), FontId::proportional(11.0), Color32::from_rgb(36, 84, 199));
            if c.text2.as_deref().map(|t| !t.trim().is_empty()).unwrap_or(false) && r.width() > 24.0 {
                cp.circle_filled(egui::pos2(r.right() - 7.0, r.center().y), 2.4, Color32::from_rgb(46, 107, 255));
            }
        }
        // 标题轨道（旧 .tl-title-bar：紫蓝浅底；选中 #5b5bd6 白字）
        for t in &titles {
            let x0 = view_x + t.start as f32 * px_per_sec - scroll;
            let x1 = view_x + t.end as f32 * px_per_sec - scroll;
            let r = Rect::from_min_max(egui::pos2(x0.max(view_x - 1800.0), y_title), egui::pos2(x1, y_title + title_h));
            let sel = selected_title.as_deref() == Some(t.id.as_str());
            if sel {
                cp.rect_filled(r.translate(Vec2::new(0.0, 4.0)), CornerRadius::same(9), Color32::from_rgba_unmultiplied(91, 91, 214, 60));
            }
            cp.rect_filled(r, CornerRadius::same(7), if sel { Color32::from_rgb(91, 91, 214) } else { Color32::from_rgba_unmultiplied(91, 91, 214, 25) });
            cp.rect_stroke(r, CornerRadius::same(7), Stroke::new(1.0, if sel { Color32::from_rgb(68, 68, 184) } else { Color32::from_rgba_unmultiplied(91, 91, 214, 41) }), egui::StrokeKind::Inside);
            let tag = Rect::from_min_size(r.min + Vec2::new(6.0, (title_h - 15.0) * 0.5), Vec2::splat(15.0));
            if r.width() > 24.0 {
                cp.rect_filled(tag, CornerRadius::same(4), if sel { Color32::from_rgba_unmultiplied(255, 255, 255, 51) } else { Color32::from_rgba_unmultiplied(91, 91, 214, 41) });
                cp.text(tag.center(), Align2::CENTER_CENTER, "T", theme::bold_font(9.0), if sel { Color32::WHITE } else { Color32::from_rgb(71, 71, 184) });
            }
            let tx = if r.width() > 26.0 { tag.right() + 5.0 } else { r.left() + 6.0 };
            let max_chars = ((r.right() - tx - 6.0) / 11.0).max(0.0) as usize;
            if max_chars >= 1 {
                cp.text(egui::pos2(tx, r.center().y), Align2::LEFT_CENTER, theme::truncate(&t.text, max_chars), FontId::proportional(11.0), if sel { Color32::WHITE } else { Color32::from_rgb(71, 71, 184) });
            }
        }
        // 运镜轨道（旧 .tl-motion：浅蓝胶囊 #2454c7 字，只显示倍率）
        let mut session_rects: Vec<Rect> = Vec::new();
        for (i, s) in sessions.iter().enumerate() {
            let x0 = view_x + s.start as f32 * px_per_sec - scroll;
            let w = 54.0_f32.max((zoom_style.dwell.max(0.6) as f32 * px_per_sec * 0.42).min(88.0));
            let r = Rect::from_min_size(egui::pos2(x0, y_motion), Vec2::new(w, motion_h));
            if r.right() < view_x || r.left() > rect.right() { continue; }
            session_rects.push(r);
            cp.rect(r, CornerRadius::same(7), Color32::from_rgba_unmultiplied(100, 140, 255, 25), Stroke::new(1.0, Color32::from_rgba_unmultiplied(100, 140, 255, 61)), egui::StrokeKind::Inside);
            cp.text(egui::pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, format!("{:.1}×", zoom_style.scale), FontId::proportional(10.0), Color32::from_rgb(36, 84, 199));
            if s.count > 1 && r.width() > 46.0 {
                cp.text(egui::pos2(r.right() - 7.0, r.center().y), Align2::RIGHT_CENTER, format!("{}击", s.count), FontId::proportional(8.5), Color32::from_rgb(36, 84, 199).gamma_multiply(0.72));
            }
            let _ = i;
        }

        // 底部全览条（旧 .tl-overview：26px 通栏，左侧 76px 标签 + 4px 轨道）
        let op = ui.painter_at(ov_bar);
        op.line_segment([ov_bar.left_top(), ov_bar.right_top()], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 10)));
        op.text(egui::pos2(ov_bar.left() + 12.0, ov_bar.center().y), Align2::LEFT_CENTER, "全览", FontId::proportional(10.0), Color32::from_rgb(110, 113, 125));
        let ov = Rect::from_min_size(egui::pos2(ov_bar.left() + 96.0, ov_bar.center().y - 2.0), Vec2::new((ov_bar.width() - 108.0).max(20.0), 4.0));
        op.rect_filled(ov, CornerRadius::same(2), Color32::from_rgba_unmultiplied(24, 24, 22, 12));
        let ov_total = total.max(0.1) as f32;
        let ov_clip = op.with_clip_rect(Rect::from_min_max(egui::pos2(ov.left(), ov.top() - 4.0), egui::pos2(ov.right(), ov.bottom() + 4.0)));
        for sp in &layout.spans {
            let bx0 = ov.left() + (sp.start as f32 / ov_total) * ov.width();
            let bx1 = ov.left() + (sp.end as f32 / ov_total) * ov.width();
            let br = Rect::from_min_max(egui::pos2(bx0 + 0.5, ov.top() - 1.0), egui::pos2(bx1 - 0.5, ov.bottom() + 1.0));
            if br.width() > 1.0 {
                ov_clip.rect_filled(br, CornerRadius::same(3), Color32::from_rgba_unmultiplied(100, 140, 255, 115));
            }
        }
        // 视口范围
        if max_scroll > 0.5 {
            let content_full = (total as f32 * px_per_sec).max(1.0);
            let vx0 = ov.left() + (scroll / content_full) * ov.width();
            let vx1 = vx0 + (view_w / content_full) * ov.width();
            op.rect_stroke(Rect::from_min_max(egui::pos2(vx0, ov.top() - 3.0), egui::pos2(vx1.min(ov.right()), ov.bottom() + 3.0)), CornerRadius::same(4), Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 100)), egui::StrokeKind::Inside);
        }
        let ov_px = ov.left() + (self.playhead.clamp(0.0, total) as f32 / ov_total) * ov.width();
        op.line_segment([egui::pos2(ov_px, ov.top() - 4.0), egui::pos2(ov_px, ov.bottom() + 4.0)], Stroke::new(2.0, Color32::from_rgb(100, 140, 255)));

        // 播放头（旧 tl-playhead：1.5px 蓝线 + 顶部 11×12 浅蓝发光帽）
        let px = view_x + self.playhead as f32 * px_per_sec - scroll;
        if px >= view_x - 1.0 && px <= rect.right() + 1.0 {
            let lp = ui.painter_at(content_clip);
            lp.line_segment([egui::pos2(px, rect.top() + 6.0), egui::pos2(px, y_motion + motion_h + 4.0)], Stroke::new(4.0, Color32::from_rgba_unmultiplied(100, 140, 255, 36)));
            lp.line_segment([egui::pos2(px, rect.top() + 6.0), egui::pos2(px, y_motion + motion_h + 4.0)], Stroke::new(1.5, Color32::from_rgb(100, 140, 255)));
            let cap = Rect::from_center_size(egui::pos2(px, rect.top() + 6.0), Vec2::new(11.0, 12.0));
            lp.rect_filled(cap, CornerRadius::same(4), Color32::from_rgb(224, 233, 255));
            lp.rect_stroke(cap, CornerRadius::same(4), Stroke::new(1.0, Color32::from_rgba_unmultiplied(100, 140, 255, 140)), egui::StrokeKind::Inside);
        }

        // 交互层
        let content_hit = Rect::from_min_max(egui::pos2(view_x, rect.top()), egui::pos2(rect.right(), ov_bar.bottom()));
        let resp = ui.interact(content_hit, ui.id().with("timeline_interact"), Sense::click_and_drag());
        // 滚轮横向滚动 / Ctrl 缩放
        if resp.hovered() {
            let (scroll_delta, zoom_mod) = ui.input(|i| (i.smooth_scroll_delta.x + i.smooth_scroll_delta.y, i.modifiers));
            if scroll_delta.abs() > 0.5 {
                if zoom_mod.command || zoom_mod.ctrl {
                    let factor = if scroll_delta > 0.0 { 1.0 + scroll_delta.abs() * 0.002 } else { 1.0 / (1.0 + scroll_delta.abs() * 0.002) };
                    let old_zoom = self.timeline_zoom;
                    let new_zoom = (old_zoom * factor).clamp(8.0, 220.0);
                    if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                        let anchor_t = ((pos.x - view_x + scroll) / old_zoom).max(0.0);
                        self.timeline_zoom = new_zoom;
                        self.timeline_scroll = (anchor_t * new_zoom - (pos.x - view_x)).max(0.0);
                    } else {
                        self.timeline_zoom = new_zoom;
                    }
                } else {
                    self.timeline_scroll = (self.timeline_scroll - scroll_delta).clamp(0.0, max_scroll);
                }
            }
        }

        // 拖动开始分类
        let mut overview_seek: Option<f64> = None;
        if resp.drag_started() || resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if pos.y >= y_overview - 4.0 && pos.x >= view_x {
                    let frac = ((pos.x - ov.left()) / ov.width().max(1.0)).clamp(0.0, 1.0);
                    overview_seek = Some(frac as f64 * total);
                    self.scrubbing = false;
                    self.layer_drag = None;
                    self.trim_drag = None;
                    self.seg_move = None;
                } else if resp.drag_started() {
                    let t_press = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                    let mut hit_layer: Option<LayerDrag> = None;
                    if pos.y >= y_cap && pos.y <= y_cap + cap_h {
                        for (idx, c) in captions.iter().enumerate() {
                            let x0 = view_x + c.start as f32 * px_per_sec - scroll;
                            let x1 = view_x + c.end as f32 * px_per_sec - scroll;
                            if pos.x >= x0 && pos.x <= x1 {
                                let kind = if (pos.x - x0).abs() <= 6.0 { LayerDragKind::TrimLeft } else if (pos.x - x1).abs() <= 6.0 { LayerDragKind::TrimRight } else { LayerDragKind::Move };
                                hit_layer = Some(LayerDrag { caption: true, index: idx, kind, press_sec: t_press, orig_start: c.start, orig_end: c.end });
                                break;
                            }
                        }
                    } else if pos.y >= y_title && pos.y <= y_title + title_h {
                        for (idx, c) in titles.iter().enumerate() {
                            let x0 = view_x + c.start as f32 * px_per_sec - scroll;
                            let x1 = view_x + c.end as f32 * px_per_sec - scroll;
                            if pos.x >= x0 && pos.x <= x1 {
                                let kind = if (pos.x - x0).abs() <= 6.0 { LayerDragKind::TrimLeft } else if (pos.x - x1).abs() <= 6.0 { LayerDragKind::TrimRight } else { LayerDragKind::Move };
                                hit_layer = Some(LayerDrag { caption: false, index: idx, kind, press_sec: t_press, orig_start: c.start, orig_end: c.end });
                                break;
                            }
                        }
                    }
                    if hit_layer.is_some() {
                        self.layer_drag = hit_layer;
                        self.trim_drag = None;
                        self.seg_move = None;
                        self.scrubbing = false;
                    } else {
                        self.layer_drag = None;
                        let mut hit_trim = None;
                        let mut hit_move = None;
                        for (idx, r) in &seg_rects {
                            if pos.y >= y_video && pos.y <= y_video + video_h {
                                if (pos.x - r.left()).abs() <= 7.0 { hit_trim = Some(TrimDrag { index: *idx, left: true }); break; }
                                if (pos.x - r.right()).abs() <= 7.0 { hit_trim = Some(TrimDrag { index: *idx, left: false }); break; }
                                if pos.x > r.left() + 7.0 && pos.x < r.right() - 7.0 { hit_move = Some(*idx); break; }
                            }
                        }
                        if hit_trim.is_some() {
                            self.seg_move = None;
                            self.trim_drag = hit_trim;
                            self.scrubbing = false;
                        } else if hit_move.is_some() {
                            self.seg_move = hit_move;
                            self.trim_drag = None;
                            self.scrubbing = false;
                        } else {
                            self.seg_move = None;
                            self.trim_drag = None;
                            self.scrubbing = true;
                        }
                    }
                }
            }
        }
        if let Some(pos) = resp.interact_pointer_pos() {
            if let Some(ld) = self.layer_drag.clone() {
                if resp.dragged() {
                    let t_at = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                    let dt = t_at - ld.press_sec;
                    let dur = ld.orig_end - ld.orig_start;
                    let (mut ns, mut ne) = (ld.orig_start, ld.orig_end);
                    match ld.kind {
                        LayerDragKind::Move => { ns = (ld.orig_start + dt).clamp(0.0, (total - dur).max(0.0)); ne = ns + dur; }
                        LayerDragKind::TrimLeft => { ns = (ld.orig_start + dt).clamp(0.0, ld.orig_end - 0.1); }
                        LayerDragKind::TrimRight => { ne = (ld.orig_end + dt).clamp(ld.orig_start + 0.1, total.max(ld.orig_start + 0.1)); }
                    }
                    if snap_enabled {
                        let thresh = 6.0 / (px_per_sec as f64).max(1.0);
                        let mut cands = vec![0.0, total, self.playhead];
                        for (ci, c) in captions.iter().enumerate() {
                            if !(ld.caption && ci == ld.index) { cands.push(c.start); cands.push(c.end); }
                        }
                        for (ti, t) in titles.iter().enumerate() {
                            if !(!ld.caption && ti == ld.index) { cands.push(t.start); cands.push(t.end); }
                        }
                        for sp in &layout.spans { cands.push(sp.start); cands.push(sp.end); }
                        match ld.kind {
                            LayerDragKind::Move => {
                                let sn_s = nearest_snap(ns, &cands, thresh);
                                let sn_e = nearest_snap(ne, &cands, thresh);
                                if let Some(v) = sn_s {
                                    if sn_e.map(|w| (w - ne).abs() < (v - ns).abs()).unwrap_or(true) {
                                        ns = v; ne = ns + dur;
                                    } else {
                                        ne = sn_e.unwrap_or(ne); ns = ne - dur;
                                    }
                                } else if let Some(v) = sn_e {
                                    ne = v; ns = ne - dur;
                                }
                                ns = ns.clamp(0.0, (total - dur).max(0.0));
                                ne = ns + dur;
                            }
                            LayerDragKind::TrimLeft => {
                                if let Some(v) = nearest_snap(ns, &cands, thresh) { ns = v.clamp(0.0, ld.orig_end - 0.1); }
                            }
                            LayerDragKind::TrimRight => {
                                if let Some(v) = nearest_snap(ne, &cands, thresh) { ne = v.clamp(ld.orig_start + 0.1, total.max(ld.orig_start + 0.1)); }
                            }
                        }
                    }
                    let changed = if ld.caption {
                        if let Some(c) = self.project.captions.get_mut(ld.index) {
                            let moved = (c.start - ns).abs() > 1e-4 || (c.end - ne).abs() > 1e-4;
                            c.start = ns; c.end = ne; moved
                        } else { false }
                    } else if let Some(c) = self.project.titles.get_mut(ld.index) {
                        let moved = (c.start - ns).abs() > 1e-4 || (c.end - ne).abs() > 1e-4;
                        c.start = ns; c.end = ne; moved
                    } else { false };
                    if changed { self.mark_dirty(); }
                }
            } else if self.trim_drag.is_some() && resp.dragged() {
                if let Some(td) = self.trim_drag {
                    if let Some(sp) = layout.spans.get(td.index).cloned() {
                        if let Some(mut seg) = segments.get(td.index).cloned() {
                            let mut t_at = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                            if snap_enabled {
                                let thresh = 6.0 / (px_per_sec as f64).max(1.0);
                                let mut cands = vec![0.0, total, self.playhead];
                                for (j, other) in layout.spans.iter().enumerate() {
                                    if j != td.index { cands.push(other.start); cands.push(other.end); }
                                }
                                for c in &captions { cands.push(c.start); cands.push(c.end); }
                                for t in &titles { cands.push(t.start); cands.push(t.end); }
                                if let Some(v) = nearest_snap(t_at, &cands, thresh) { t_at = v; }
                            }
                            let asset = assets.get(seg.asset_index).cloned().unwrap_or_else(|| assets.first().cloned().unwrap_or_default());
                            if td.left {
                                let delta = (t_at - sp.start) * sp.speed;
                                seg.start = (seg.start + delta).clamp(0.0, seg.end - 0.1);
                            } else {
                                let delta = (t_at - sp.end) * sp.speed;
                                seg.end = (seg.end + delta).clamp(seg.start + 0.1, asset.duration.max(seg.start + 0.1));
                            }
                            if let Some(dst) = self.project.segments.get_mut(td.index) { *dst = seg; }
                            self.mark_dirty();
                        }
                    }
                }
            } else if overview_seek.is_some() && resp.dragged() {
                // 全览拖动 seek 在下方处理
            } else if (self.scrubbing || resp.clicked()) && pos.y >= rect.top() && pos.x >= view_x {
                if pos.y < y_overview - 4.0 {
                    let t = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                    self.playhead = t.clamp(0.0, total);
                    self.last_tick = Instant::now();
                    self.playing = false;
                    if resp.clicked() { self.scrubbing = false; }
                }
            }
        }
        // 全览点击或拖动
        if let Some(pos) = resp.interact_pointer_pos() {
            if (overview_seek.is_some() || (resp.clicked() && pos.y >= y_overview - 4.0)) && pos.x >= view_x {
                let frac = ((pos.x - ov.left()) / ov.width().max(1.0)).clamp(0.0, 1.0);
                self.playhead = frac as f64 * total;
                self.last_tick = Instant::now();
                self.playing = false;
            }
        }

        if resp.drag_stopped() || resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if let Some(from) = self.seg_move.take() {
                    let mut to = from;
                    for (idx, r) in &seg_rects {
                        if pos.x >= r.left() && pos.x <= r.right() { to = *idx; break; }
                    }
                    if to != from && from < self.project.segments.len() {
                        let seg = self.project.segments.remove(from);
                        let ins = to.min(self.project.segments.len());
                        self.project.segments.insert(ins, seg);
                        self.mark_dirty();
                    }
                }
                if self.trim_drag.is_none() && pos.x >= view_x && pos.y < y_overview - 4.0 {
                    // 接缝圆钮优先
                    let mut hit_seam = false;
                    for (seg_idx, seam_pos) in &seam_buttons {
                        if (pos.x - seam_pos.x).abs() <= 12.0 && (pos.y - seam_pos.y).abs() <= 13.0 {
                            if resp.clicked() {
                                let mut picked: Option<(String, String)> = None;
                                if let Some(seg) = self.project.segments.get_mut(*seg_idx) {
                                    let cur = seg.transition.r#type.clone();
                                    let options: Vec<&str> = TRANSITIONS.iter().map(|(k, _)| *k).collect();
                                    let next_i = options.iter().position(|k| *k == cur).map(|i| (i + 1) % options.len()).unwrap_or(1);
                                    seg.transition.r#type = options[next_i].to_string();
                                    if seg.transition.r#type == "none" { seg.transition.duration = 0.5; }
                                    let label = TRANSITIONS.iter().find(|(k, _)| *k == seg.transition.r#type).map(|(_, l)| *l).unwrap_or("转场").to_string();
                                    picked = Some((seg.id.clone(), label));
                                }
                                if let Some((sid, label)) = picked {
                                    self.selected_segment = Some(sid);
                                    self.right_tab = 1;
                                    self.mark_dirty();
                                    self.toast(format!("接缝转场：{label}"), true);
                                }
                            }
                            hit_seam = true;
                            break;
                        }
                    }
                    if !hit_seam {
                        if pos.y >= y_motion && pos.y <= y_motion + motion_h {
                            for (i, sr) in session_rects.iter().enumerate() {
                                if pos.x >= sr.left() && pos.x <= sr.right() {
                                    if let Some(s) = sessions.get(i) {
                                        self.playhead = s.start.clamp(0.0, total);
                                        self.last_tick = Instant::now();
                                    }
                                    break;
                                }
                            }
                        } else if pos.y >= y_video && pos.y <= y_video + video_h {
                            for (idx, r) in &seg_rects {
                                if pos.x >= r.left() && pos.x <= r.right() {
                                    if let Some(seg) = self.project.segments.get(*idx) {
                                        self.selected_segment = Some(seg.id.clone());
                                        self.right_tab = 1;
                                        self.selected_caption = None;
                                        self.selected_title = None;
                                        break;
                                    }
                                }
                            }
                        } else if pos.y >= y_cap && pos.y <= y_cap + cap_h {
                            let t = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                            if let Some(c) = self.project.captions.iter().find(|c| t >= c.start && t <= c.end) {
                                self.selected_caption = Some(c.id.clone());
                                self.selected_segment = None;
                                self.selected_title = None;
                                self.right_tab = 4;
                                self.playhead = c.start.clamp(0.0, total);
                            }
                        } else if pos.y >= y_title && pos.y <= y_title + title_h {
                            let t = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                            if let Some(tt) = self.project.titles.iter().find(|c| t >= c.start && t <= c.end) {
                                self.selected_title = Some(tt.id.clone());
                                self.selected_segment = None;
                                self.selected_caption = None;
                                self.left_tab = 3;
                            }
                        } else if pos.y < y_cap {
                            // 点击标记区跳到标记
                            let mut best: Option<(f32, f64)> = None;
                            for m in &markers {
                                let mx = view_x + m.t as f32 * px_per_sec - scroll;
                                if (pos.x - mx).abs() <= 16.0 {
                                    if best.map(|(d, _)| (pos.x - mx).abs() < d).unwrap_or(true) {
                                        best = Some(((pos.x - mx).abs(), m.t));
                                    }
                                }
                            }
                            if let Some((_, t)) = best {
                                self.playhead = t.clamp(0.0, total);
                                self.last_tick = Instant::now();
                            }
                        }
                    }
                }
                if let Some(t) = overview_seek {
                    self.playhead = t.clamp(0.0, total);
                    self.last_tick = Instant::now();
                }
            }
            self.trim_drag = None;
            self.layer_drag = None;
            self.seg_move = None;
            self.scrubbing = false;
        }

        // 鼠标指针形状
        if resp.hovered() {
            if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                let near_edge = seg_rects.iter().any(|(_, r)| pos.y >= y_video && pos.y <= y_video + video_h && ((pos.x - r.left()).abs() <= 6.0 || (pos.x - r.right()).abs() <= 6.0));
                let over_body = seg_rects.iter().any(|(_, r)| pos.y >= y_video && pos.y <= y_video + video_h && pos.x > r.left() + 7.0 && pos.x < r.right() - 7.0);
                if pos.y >= y_overview - 4.0 {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                } else if near_edge || self.trim_drag.is_some() || self.layer_drag.as_ref().map(|l| l.kind != LayerDragKind::Move).unwrap_or(false) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                } else if self.seg_move.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                } else if over_body || self.layer_drag.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                } else if seam_buttons.iter().any(|(_, sp)| (pos.x - sp.x).abs() <= 12.0 && (pos.y - sp.y).abs() <= 13.0) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        }
    }
}

fn paint_stage_background(ui: &Ui, rect: Rect, project: &Project, bg_tex: &mut Option<egui::TextureHandle>, bg_key: &mut String, paths: &AppPaths) {
    let scene = &project.scene;
    let painter = ui.painter_at(rect);
    let radius = CornerRadius::same(12);
    if !scene.bg_image.is_empty() {
        let path = paths.project_dir(&project.id).join(&scene.bg_image);
        let key = path.to_string_lossy().to_string();
        if *bg_key != key {
            *bg_key = key.clone();
            *bg_tex = image::open(&path).ok().map(|img| {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                ui.ctx().load_texture("stage_bg", color, egui::TextureOptions::LINEAR)
            });
        }
        if let Some(tex) = bg_tex.as_ref() {
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            let dst = cover_rect(tex.size_vec2(), rect);
            painter.add(egui::Shape::image(tex.id(), dst, uv, Color32::WHITE));
            return;
        }
    }
    let from = parse_hex_color(&scene.bg_from).unwrap_or(Color32::from_rgb(34, 23, 66));
    let to = parse_hex_color(&scene.bg_to).unwrap_or(Color32::from_rgb(7, 6, 15));
    // 用两层圆角矩形近似渐变：主色 + 右下更深的叠色
    painter.rect_filled(rect, radius, from);
    let lower = Rect::from_min_max(rect.min + Vec2::new(0.0, rect.height() * 0.45), rect.max);
    painter.rect_filled(lower, radius, to.linear_multiply(0.72));
}

pub fn parse_hex_color(s: &str) -> Option<Color32> {
    let t = s.trim().trim_start_matches('#');
    if t.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&t[0..2], 16).ok()?;
    let g = u8::from_str_radix(&t[2..4], 16).ok()?;
    let b = u8::from_str_radix(&t[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

fn apply_filter_preset(scene: &mut Scene, id: &str) {
    scene.filter_id = id.to_string();
    let (b, c, sat, hue) = match id {
        "clear" => (4.0, 6.0, 10.0, 0.0),
        "warm" => (5.0, 4.0, 12.0, -8.0),
        "cool" => (0.0, 6.0, 8.0, 14.0),
        "film" => (-3.0, 10.0, -14.0, -6.0),
        "vivid" => (3.0, 12.0, 24.0, 0.0),
        "mono" => (0.0, 8.0, -100.0, 0.0),
        "dusk" => (-6.0, 10.0, 6.0, -18.0),
        _ => (0.0, 0.0, 0.0, 0.0),
    };
    scene.brightness = b;
    scene.contrast = c;
    scene.saturation = sat;
    scene.hue = hue;
}

fn crop_preset_name(crop: &CropRect, _asset_aspect: f64) -> &'static str {
    let w = crop.w.max(0.001);
    let h = crop.h.max(0.001);
    if (w - 1.0).abs() < 0.01 && (h - 1.0).abs() < 0.01 {
        return "原始";
    }
    let r = w / h;
    for (name, target) in [("16:9", 16.0 / 9.0), ("9:16", 9.0 / 16.0), ("1:1", 1.0), ("4:3", 4.0 / 3.0), ("3:4", 3.0 / 4.0)] {
        if (r - target).abs() < 0.05 {
            return name;
        }
    }
    "自定义"
}

fn cover_rect(tex: Vec2, dst: Rect) -> Rect {
    if tex.x <= 0.0 || tex.y <= 0.0 {
        return dst;
    }
    let scale = (dst.width() / tex.x).max(dst.height() / tex.y);
    Rect::from_center_size(dst.center(), tex * scale)
}

fn open_media_file(path: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", path]).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

fn open_folder_path(dir: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(dir).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

fn fmt_clock(t: f64) -> String {
    theme::format_duration_short(t)
}

fn fmt_timecode(t: f64) -> String {
    let t = t.max(0.0);
    let m = (t / 60.0).floor() as i64;
    let s = t - m as f64 * 60.0;
    format!("{:02}:{:05.2}", m, s)
}

fn fmt_date_ms(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

fn fmt_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / 1024.0 / 1024.0 / 1024.0)
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn ratio_label(w: u32, h: u32) -> String {
    if w <= 0 || h <= 0 { return "16:9".into(); }
    let r = w as f64 / h as f64;
    for (label, val) in [("16:9", 16.0 / 9.0), ("9:16", 9.0 / 16.0), ("1:1", 1.0), ("4:3", 4.0 / 3.0), ("3:4", 3.0 / 4.0), ("21:9", 21.0 / 9.0), ("2.39:1", 2.39), ("1:2.39", 1.0 / 2.39)] {
        if (r - val).abs() < 0.05 { return label.to_string(); }
    }
    format!("{:.2}:1", r)
}

fn left_tip(ui: &mut Ui, text: &str) {
    Frame::new().fill(Color32::from_rgb(240, 246, 255)).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 28))).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(text).size(9.8).color(Color32::from_rgb(72, 96, 156)));
    });
}

fn mini_chip(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(10.5), Color32::WHITE);
    let w = galley.size().x + 20.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    let bg = if selected { PRIMARY } else if resp.hovered() { Color32::from_rgb(240, 246, 255) } else { SURFACE };
    let bd = if selected { PRIMARY } else { Color32::from_rgba_unmultiplied(46, 107, 255, 60) };
    ui.painter().rect(r, CornerRadius::same(255), bg, Stroke::new(1.0, bd), egui::StrokeKind::Inside);
    let col = if selected { Color32::WHITE } else { Color32::from_rgb(46, 107, 255) };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(10.5), col);
    resp
}

fn chip_button(ui: &mut Ui, label: &str, selected: bool, w: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 27.0), Sense::click());
    let bg = if selected { Color32::from_rgb(238, 245, 255) } else if resp.hovered() { Color32::from_rgb(249, 251, 255) } else { SURFACE };
    let bd = if selected { Color32::from_rgba_unmultiplied(46, 107, 255, 150) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 22) };
    ui.painter().rect(r, CornerRadius::same(8), bg, Stroke::new(1.0, bd), egui::StrokeKind::Inside);
    let col = if selected { Color32::from_rgb(36, 84, 199) } else { Color32::from_rgb(88, 94, 110) };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, if selected { theme::bold_font(10.3) } else { FontId::proportional(10.3) }, col);
    resp
}

fn chip_line(ui: &mut Ui, options: &[(&str, &str)], value: &mut String) -> bool {
    let mut changed = false;
    let n = options.len().max(1) as f32;
    let gap = 5.0;
    let bw = ((ui.available_width() - gap * (n - 1.0)) / n).max(30.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (id, label) in options {
            let sel = value.as_str() == *id;
            if chip_button(ui, label, sel, bw).clicked() && !sel {
                *value = (*id).to_string();
                changed = true;
            }
        }
    });
    changed
}

fn color_swatch(ui: &mut Ui, hex: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::click());
    let c = parse_hex_color(hex).unwrap_or(Color32::from_rgb(120, 120, 120));
    ui.painter().rect(r, CornerRadius::same(6), c, Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 40)), egui::StrokeKind::Inside);
    resp
}

fn next_color(cur: &str, list: &[&str]) -> String {
    let pos = list.iter().position(|c| c.eq_ignore_ascii_case(cur)).unwrap_or(0);
    list[(pos + 1) % list.len()].to_string()
}

fn insp_slider(ui: &mut Ui, label: &str, value: &mut f64, min: f64, max: f64, step: f64, default: f64, fmt: impl Fn(f64) -> String) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(11.0).color(Color32::from_rgb(92, 98, 114)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(theme::bold(fmt(*value), 11.0, Color32::from_rgb(36, 84, 199)));
        });
    });
    ui.add_space(3.0);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click_and_drag());
    let cy = rect.center().y;
    let x0 = rect.left() + 4.0;
    let x1 = rect.right() - 4.0;
    let t = (((*value - min) / (max - min).max(1e-6)).clamp(0.0, 1.0)) as f32;
    let kx = x0 + (x1 - x0) * t;
    ui.painter().line_segment([egui::pos2(x0, cy), egui::pos2(x1, cy)], Stroke::new(3.0, Color32::from_rgb(222, 227, 238)));
    ui.painter().line_segment([egui::pos2(x0, cy), egui::pos2(kx, cy)], Stroke::new(3.0, PRIMARY));
    ui.painter().circle_filled(egui::pos2(kx, cy), 6.0, Color32::WHITE);
    ui.painter().circle_stroke(egui::pos2(kx, cy), 6.0, Stroke::new(2.0, if resp.hovered() || resp.dragged() { PRIMARY_DARK } else { PRIMARY }));
    if resp.double_clicked() {
        if (*value - default).abs() > 1e-6 {
            *value = default;
            changed = true;
        }
    } else if resp.dragged() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let nt = ((p.x - x0) / (x1 - x0)).clamp(0.0, 1.0) as f64;
            let mut nv = min + nt * (max - min);
            if step > 0.0 { nv = (nv / step).round() * step; }
            nv = nv.clamp(min, max);
            if (nv - *value).abs() > 1e-9 {
                *value = nv;
                changed = true;
            }
        }
    }
    ui.add_space(4.0);
    changed
}

fn make_title_from_preset(id: &str, playhead: f64, total: f64) -> TitleLayer {
    let start = playhead.clamp(0.0, total.max(0.0));
    let mut t = TitleLayer {
        id: paths::new_id("ttl"),
        text: "在这里输入标题".into(),
        subtext: "一句话补充说明".into(),
        start,
        end: (start + 3.2).min((total + 2.0).max(start + 1.0)),
        x: 50.0, y: 40.0, size: 8.4, color: "#FFFFFF".into(), bg_color: "#0B1220".into(), bg_opacity: 0.0,
        bold: true, align: "center".into(), enter: "rise".into(), exit: "fade".into(), anim_duration: 0.45,
    };
    apply_title_preset(&mut t, id);
    t
}

fn apply_title_preset(t: &mut TitleLayer, id: &str) {
    match id {
        "hero" => {
            t.text = "在这里输入标题".into(); t.subtext = "一句话补充说明".into();
            t.x = 50.0; t.y = 40.0; t.size = 8.4; t.bold = true; t.align = "center".into();
            t.bg_opacity = 0.0; t.enter = "rise".into(); t.exit = "fade".into(); t.anim_duration = 0.45; t.color = "#FFFFFF".into();
        }
        "lower" => {
            t.text = "一句话重点".into(); t.subtext = "补充说明文字".into();
            t.x = 28.0; t.y = 80.0; t.size = 4.8; t.bold = true; t.align = "left".into();
            t.bg_color = "#0B1220".into(); t.bg_opacity = 70.0; t.enter = "rise".into(); t.exit = "fade".into(); t.anim_duration = 0.42; t.color = "#FFFFFF".into();
        }
        "tag" => {
            t.text = "星幕小课堂".into(); t.subtext = String::new();
            t.x = 17.0; t.y = 12.0; t.size = 3.3; t.bold = true; t.align = "left".into();
            t.bg_color = "#14265A".into(); t.bg_opacity = 82.0; t.enter = "scale".into(); t.exit = "fade".into(); t.anim_duration = 0.32; t.color = "#FFFFFF".into();
        }
        "quote" => {
            t.text = "把这一刻，留在星幕里".into(); t.subtext = String::new();
            t.x = 50.0; t.y = 83.0; t.size = 5.6; t.bold = true; t.align = "center".into();
            t.bg_opacity = 0.0; t.enter = "scale".into(); t.exit = "fade".into(); t.anim_duration = 0.40; t.color = "#FFFFFF".into();
        }
        _ => {}
    }
}

struct ZoomSession {
    start: f64,
    count: usize,
}

fn zoom_sessions(project: &Project) -> Vec<ZoomSession> {
    if project.zoom.mode == "push" { return Vec::new(); }
    let dwell = project.zoom.dwell.max(0.0);
    let zoom_out = match project.zoom.easing.as_str() { "snappy" => 0.36, "gentle" => 0.82, _ => 0.62 };
    let merge_gap = dwell + zoom_out * 0.55;
    let mut clicks: Vec<&ClickEvent> = project.clicks.iter().filter(|c| c.enabled).collect();
    clicks.sort_by(|a, b| a.asset_index.cmp(&b.asset_index).then(a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal)));
    let mut out: Vec<ZoomSession> = Vec::new();
    let mut last_asset = usize::MAX;
    let mut last_t = -999.0;
    for c in clicks {
        let can_merge = c.asset_index == last_asset && (c.t - last_t) <= merge_gap && !out.is_empty();
        if can_merge {
            if let Some(s) = out.last_mut() { s.count += 1; }
        } else {
            out.push(ZoomSession { start: c.t, count: 1 });
        }
        last_asset = c.asset_index;
        last_t = c.t;
    }
    out
}

fn pick_audio_file() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        rfd::FileDialog::new().set_title("选择配乐").add_filter("音频", &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus"]).pick_file()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn pick_video_file() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        rfd::FileDialog::new().set_title("选择视频").add_filter("视频", &["mp4", "mov", "mkv", "webm", "avi", "m4v"]).pick_file()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn insp_header(ui: &mut Ui, icon: theme::IconFn, title: &str, right: Option<&str>) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(17.0), Sense::hover());
        icon(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(16.0)), Color32::from_rgb(46, 107, 255));
        ui.add_space(1.0);
        ui.label(theme::bold(title, 12.5, Color32::from_rgb(24, 28, 40)));
        if let Some(t) = right {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(t).size(8.8).color(FAINT));
            });
        }
    });
}

fn scene_tile_grid(ui: &mut Ui, options: &[&str], current: &str, _frame: bool) -> Option<String> {
    let labels: Vec<&str> = options.to_vec();
    scene_tile_grid_slices(ui, options, &labels, current, false)
}

fn scene_tile_grid_slices(ui: &mut Ui, keys: &[&str], labels: &[&str], current: &str, frame: bool) -> Option<String> {
    let gap = 6.0_f32;
    let avail = ui.available_width();
    let cols = 4usize;
    let tile_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
    let tile_h = 50.0_f32;
    let mut selected: Option<String> = None;
    let mut idx = 0usize;
    while idx < keys.len() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for _ in 0..cols {
                if idx >= keys.len() { break; }
                let key = keys[idx];
                let label = labels.get(idx).copied().unwrap_or(key);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(tile_w, tile_h), Sense::click());
                let sel = current == key;
                let hovered = resp.hovered();
                let bg = if sel { Color32::from_rgb(238, 245, 255) } else if hovered { Color32::from_rgb(247, 249, 252) } else { SURFACE };
                let bd = if sel { PRIMARY } else if hovered { Color32::from_rgb(190, 203, 228) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 22) };
                ui.painter().rect(r, CornerRadius::same(11), bg, Stroke::new(if sel { 1.4 } else { 1.0 }, bd), egui::StrokeKind::Inside);
                let color = if sel { Color32::from_rgb(36, 84, 199) } else { Color32::from_rgb(96, 104, 122) };
                // 小图标
                if !frame {
                    // 画幅比例：按比例画一个圆角框
                    let (rw, rh) = key.split_once(':').and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))).unwrap_or((16.0, 9.0));
                    let ratio = (rw / rh.max(0.1)).clamp(0.3, 3.3);
                    let max_w = 24.0_f32;
                    let max_h = 16.0_f32;
                    let (w, h) = if max_w / max_h > ratio { (max_h * ratio, max_h) } else { (max_w, max_w / ratio) };
                    let ir = Rect::from_center_size(egui::pos2(r.center().x, r.top() + 16.0), Vec2::new(w, h));
                    ui.painter().rect(ir, CornerRadius::same(3), if sel { Color32::from_rgba_unmultiplied(46, 107, 255, 26) } else { Color32::from_rgb(243, 245, 249) }, Stroke::new(1.3, color), egui::StrokeKind::Inside);
                } else {
                    let ic = Rect::from_center_size(egui::pos2(r.center().x, r.top() + 17.0), Vec2::splat(19.0));
                    match key {
                        "none" => icons::close(ui.painter(), ic, color),
                        "phone" => icons::monitor(ui.painter(), Rect::from_center_size(ic.center(), Vec2::new(11.0, 18.0)), color),
                        "tablet" => icons::monitor(ui.painter(), Rect::from_center_size(ic.center(), Vec2::new(17.0, 15.0)), color),
                        _ => icons::window(ui.painter(), ic, color),
                    }
                }
                ui.painter().text(egui::pos2(r.center().x, r.top() + 39.0), Align2::CENTER_CENTER, label, if sel { theme::bold_font(9.5) } else { FontId::proportional(9.5) }, if sel { Color32::from_rgb(36, 84, 199) } else { TEXT2 });
                if resp.clicked() { selected = Some(key.to_string()); }
                idx += 1;
            }
        });
    }
    selected
}


fn paint_grad_mesh(painter: &egui::Painter, rect: Rect, c1: Color32, c2: Color32, angle_deg: f64) {
    let rad = (angle_deg as f32).to_radians();
    let dir = Vec2::new(rad.cos(), rad.sin());
    let center = rect.center();
    let half = rect.size() * 0.5;
    let proj = (half.x * dir.x.abs() + half.y * dir.y.abs()).max(1.0);
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let colors = corners.map(|c| {
        let t = (((c - center).dot(dir) / proj) * 0.5 + 0.5).clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
        Color32::from_rgb(lerp(c1.r(), c2.r()), lerp(c1.g(), c2.g()), lerp(c1.b(), c2.b()))
    });
    let mut mesh = egui::Mesh::default();
    for (pos, col) in corners.into_iter().zip(colors) {
        mesh.colored_vertex(pos, col);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

struct BorderColor;
impl BorderColor {
    fn rgb(r: u8, g: u8, b: u8, a: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }
}

fn timeline_tool_button(ui: &mut Ui, icon: theme::IconFn, label: &str, enabled: bool) -> egui::Response {
    let text_w = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(11.5), TEXT).size().x;
    let w = 12.0 + 15.0 + 5.0 + text_w + 10.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.painter().rect_filled(r, CornerRadius::same(8), SURFACE);
        ui.painter().rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    }
    let col = if !enabled { FAINT } else if hovered { PRIMARY_DARK } else { Color32::from_rgb(78, 86, 104) };
    icon(ui.painter(), Rect::from_center_size(egui::pos2(r.left() + 19.5, r.center().y), Vec2::splat(15.0)), col);
    ui.painter().text(egui::pos2(r.left() + 32.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(11.5), col);
    resp
}

fn nearest_snap(v: f64, cands: &[f64], thresh: f64) -> Option<f64> {
    let mut best: Option<(f64, f64)> = None;
    for &c in cands {
        if !c.is_finite() { continue; }
        let d = (c - v).abs();
        if d <= thresh && best.map(|(bd, _)| d < bd).unwrap_or(true) {
            best = Some((d, c));
        }
    }
    best.map(|(_, c)| c)
}

fn timeline_toggle_button(ui: &mut Ui, icon: theme::IconFn, label: &str, active: bool) -> egui::Response {
    let text_w = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(11.5), TEXT).size().x;
    let w = 12.0 + 15.0 + 5.0 + text_w + 10.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let hovered = resp.hovered();
    if active {
        ui.painter().rect_filled(r, CornerRadius::same(8), Color32::from_rgba_unmultiplied(46, 107, 255, 22));
        ui.painter().rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 86)), egui::StrokeKind::Inside);
    } else if hovered {
        ui.painter().rect_filled(r, CornerRadius::same(8), SURFACE);
        ui.painter().rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    }
    let col = if active { PRIMARY_DARK } else if hovered { PRIMARY_DARK } else { Color32::from_rgb(78, 86, 104) };
    icon(ui.painter(), Rect::from_center_size(egui::pos2(r.left() + 19.5, r.center().y), Vec2::splat(15.0)), col);
    ui.painter().text(egui::pos2(r.left() + 32.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(11.5), col);
    resp
}

fn timeline_tool_icon(ui: &mut Ui, icon: theme::IconFn, tip: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(r, CornerRadius::same(8), SURFACE);
        ui.painter().rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    }
    icon(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(15.0)), if hovered { PRIMARY_DARK } else { Color32::from_rgb(98, 106, 124) });
    resp.on_hover_text(tip)
}

fn toolbar_divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
    ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 24)));
    ui.add_space(3.0);
}

fn seg_big(ui: &mut Ui, value: &mut String, options: &[(&str, &str)], h: f32) -> bool {
    let mut changed = false;
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same((h * 0.5) as u8), Color32::from_rgb(237, 240, 245));
    let n = options.len().max(1) as f32;
    let iw = (w - 4.0) / n;
    for (i, (id, label)) in options.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + Vec2::new(2.0 + i as f32 * iw, 2.0), Vec2::new(iw - 2.0, h - 4.0));
        let sel = value.as_str() == *id;
        let resp = ui.interact(r, ui.id().with(("segb", i, label)), Sense::click());
        if sel {
            ui.painter().rect_filled(r, CornerRadius::same(((h - 4.0) * 0.5) as u8), PRIMARY);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(((h - 4.0) * 0.5) as u8), Color32::from_rgb(230, 234, 241));
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, if sel { theme::bold_font(11.5) } else { FontId::proportional(11.5) }, if sel { Color32::WHITE } else { Color32::from_rgb(72, 78, 94) });
        if resp.clicked() && !sel {
            *value = (*id).to_string();
            changed = true;
        }
    }
    changed
}

fn export_format_card(ui: &mut Ui, w: f32, selected: bool, icon: theme::IconFn, title: &str, desc: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 58.0), Sense::click());
    let hovered = resp.hovered();
    let bg = if selected { Color32::from_rgb(240, 246, 255) } else if hovered { Color32::from_rgb(247, 249, 252) } else { Color32::from_rgb(249, 250, 252) };
    let bd = if selected { PRIMARY } else if hovered { Color32::from_rgb(180, 196, 226) } else { BORDER_STRONG };
    ui.painter().rect(r, CornerRadius::same(14), bg, Stroke::new(if selected { 1.5 } else { 1.0 }, bd), egui::StrokeKind::Inside);
    let icon_col = if selected { PRIMARY } else { TEXT2 };
    icon(ui.painter(), Rect::from_center_size(r.left_center() + Vec2::new(24.0, 0.0), Vec2::splat(18.0)), icon_col);
    ui.painter().text(egui::pos2(r.left() + 42.0, r.center().y - 9.0), Align2::LEFT_CENTER, title, theme::bold_font(12.0), if selected { Color32::from_rgb(36, 84, 199) } else { TEXT });
    ui.painter().text(egui::pos2(r.left() + 42.0, r.center().y + 10.0), Align2::LEFT_CENTER, desc, FontId::proportional(9.5), MUTED);
    resp.clicked()
}

fn export_slider_u32(ui: &mut Ui, value: &mut u32, min: u32, max: u32) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click_and_drag());
    let cy = rect.center().y;
    let x0 = rect.left() + 4.0;
    let x1 = rect.right() - 4.0;
    let t = ((*value - min) as f32 / (max - min).max(1) as f32).clamp(0.0, 1.0);
    let kx = x0 + (x1 - x0) * t;
    ui.painter().line_segment([egui::pos2(x0, cy), egui::pos2(x1, cy)], Stroke::new(3.0, Color32::from_rgb(222, 227, 238)));
    ui.painter().line_segment([egui::pos2(x0, cy), egui::pos2(kx, cy)], Stroke::new(3.0, PRIMARY));
    ui.painter().circle_filled(egui::pos2(kx, cy), 6.5, Color32::WHITE);
    ui.painter().circle_stroke(egui::pos2(kx, cy), 6.5, Stroke::new(2.0, if resp.hovered() || resp.dragged() { PRIMARY_DARK } else { PRIMARY }));
    let mut changed = false;
    if resp.dragged() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let nt = ((p.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            let nv = (min as f32 + nt * (max - min) as f32).round() as u32;
            if nv != *value { *value = nv; changed = true; }
        }
    }
    changed
}

fn ratio_display(r: &str) -> String { r.to_string() }
