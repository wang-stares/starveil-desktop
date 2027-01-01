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

fn apply_scene_preset(s: &mut Scene, id: &str) {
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
        };
        ed.selected_segment = ed.project.segments.first().map(|s| s.id.clone());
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
            let del_key = ui.input(|i| (i.key_pressed(egui::Key::D) || i.key_pressed(egui::Key::Delete)) && !i.modifiers.command && !i.modifiers.ctrl);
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

        // 顶栏（旧版 56px 独立剪辑台顶栏）
        Panel::top("editor_top")
            .exact_size(56.0)
            .frame(Frame::new().fill(SURFACE).inner_margin(Margin::symmetric(16, 0)).stroke(Stroke::new(1.0, BORDER)))
            .show_inside(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let (back_r, back_resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                    if back_resp.hovered() {
                        ui.painter().rect_filled(back_r, CornerRadius::same(9), HOVER);
                    }
                    icons::arrow_left(ui.painter(), Rect::from_center_size(back_r.center(), Vec2::splat(17.0)), TEXT2);
                    if back_resp.clicked() {
                        if self.dirty {
                            self.save_now(false);
                        }
                        self.close_requested = true;
                    }
                    ui.add_space(6.0);
                    let (logo_r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                    theme::draw_logo_at(ui.painter(), logo_r);
                    ui.add_space(8.0);
                    let name_w = ((self.project.name.chars().count() as f32) * 12.5 + 24.0).clamp(84.0, 260.0);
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
                    let (sep_r, _) = ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover());
                    ui.painter().line_segment([sep_r.left_center(), sep_r.right_center()], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 28)));
                    ui.add_space(10.0);
                    let fps = self.project.asset_list().first().map(|a| if a.fps > 0.5 { a.fps.round() as u32 } else { 30 }).unwrap_or(30);
                    ui.label(RichText::new(format!("{} · {} fps", self.project.scene.ratio, fps)).size(12.0).color(TEXT2));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::action_pill(ui, "导出  Ctrl E", Some(icons::download), Some(124.0), 36.0, PillKind::Primary).clicked() {
                            self.open_export();
                        }
                        ui.add_space(8.0);
                        // 右侧设置图标：打开设置弹窗
                        let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                        if sresp.hovered() { ui.painter().rect_filled(sr, CornerRadius::same(10), HOVER); }
                        icons::sliders(ui.painter(), Rect::from_center_size(sr.center(), Vec2::splat(18.0)), TEXT2);
                        if sresp.clicked() { self.settings_requested = true; }
                        ui.add_space(4.0);
                        let (ir, iresp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                        if iresp.hovered() { ui.painter().rect_filled(ir, CornerRadius::same(10), HOVER); }
                        icons::image(ui.painter(), Rect::from_center_size(ir.center(), Vec2::splat(18.0)), TEXT2);
                        if iresp.clicked() { self.right_tab = 0; self.toast("已切到右侧「画布」，可替换背景图", true); }
                        ui.add_space(8.0);
                        // 场景预设下拉
                        egui::ComboBox::from_id_salt("scene_preset_top")
                            .width(104.0)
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

        // 底部时间线
        Panel::bottom("editor_timeline")
            .resizable(true)
            .default_size(300.0)
            .min_size(236.0)
            .max_size(420.0)
            .frame(Frame::new().fill(Color32::from_rgb(247, 249, 252)).inner_margin(Margin::symmetric(14, 8)).stroke(Stroke::new(1.0, BORDER)))
            .show_inside(ui, |ui| {
                self.show_timeline(ui, total);
            });

        // 左侧：60px 竖向图标栏 + 素材面板
        if !self.theater {
            Panel::left("editor_left")
                .exact_size(328.0)
                .resizable(false)
                .frame(Frame::new().fill(SURFACE).inner_margin(Margin::same(0)).stroke(Stroke::new(1.0, BORDER)))
                .show_inside(ui, |ui| {
                    let full = ui.max_rect();
                    let rail_w = 60.0_f32;
                    ui.painter().rect_filled(Rect::from_min_size(full.min, Vec2::new(rail_w, full.height())), 0.0, Color32::from_rgb(249, 250, 252));
                    ui.painter().line_segment([egui::pos2(full.left() + rail_w, full.top()), egui::pos2(full.left() + rail_w, full.bottom())], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 16)));
                    self.show_left_rail(ui, Rect::from_min_size(full.min, Vec2::new(rail_w, full.height())));
                    let panel_rect = Rect::from_min_max(
                        egui::pos2(full.left() + rail_w + 14.0, full.top() + 12.0),
                        egui::pos2(full.right() - 14.0, full.bottom() - 12.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(panel_rect).layout(Layout::top_down(Align::Min)), |ui| {
                        ui.set_clip_rect(panel_rect);
                        self.show_left_panel(ui);
                    });
                });
        }

        // 右侧检查器
        if !self.theater {
            Panel::right("editor_right")
                .exact_size(296.0)
                .resizable(false)
                .frame(Frame::new().fill(SURFACE).inner_margin(Margin::symmetric(14, 12)).stroke(Stroke::new(1.0, BORDER)))
                .show_inside(ui, |ui| {
                    self.show_inspector(ui);
                });
        }

        // 中间预览区
        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::from_rgb(237, 241, 247)).inner_margin(Margin::symmetric(14, 12)))
            .show_inside(ui, |ui| {
                self.show_stage(ui, frame, total);
            });

        // 弹层
        if let Some((msg, ok, born)) = self.toast.clone() {
            if born.elapsed() > Duration::from_millis(2600) {
                self.toast = None;
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(120));
                egui::Area::new(egui::Id::new("editor_toast"))
                    .order(egui::Order::Tooltip)
                    .anchor(Align2::CENTER_BOTTOM, [0.0, -270.0])
                    .show(ui.ctx(), |ui| {
                        Frame::new()
                            .fill(if ok { Color32::from_rgb(24, 30, 42) } else { Color32::from_rgb(120, 32, 38) })
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(14, 8))
                            .show(ui, |ui| {
                                ui.label(RichText::new(&msg).size(12.5).color(Color32::WHITE));
                            });
                    });
            }
        }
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
        let mut y = rect.top() + 10.0;
        for (idx, (label, ic, _)) in items.iter().enumerate() {
            let sel = match idx {
                0..=3 => self.left_tab == idx && self.right_tab != 2,
                4 => self.right_tab == 2,
                _ => false,
            };
            let r = Rect::from_min_size(egui::pos2(rect.left() + 7.0, y), Vec2::new(46.0, 52.0));
            let resp = ui.interact(r, ui.id().with(("rail_item", idx)), Sense::click());
            let hovered = resp.hovered();
            if sel {
                ui.painter().rect_filled(r, CornerRadius::same(12), PRIMARY_SOFT);
            } else if hovered {
                ui.painter().rect_filled(r, CornerRadius::same(12), Color32::from_rgb(240, 243, 248));
            }
            let color = if sel { PRIMARY_DEEP } else if hovered { TEXT } else { Color32::from_rgb(88, 94, 110) };
            ic(ui.painter(), Rect::from_center_size(egui::pos2(r.center().x, r.top() + 19.0), Vec2::splat(19.0)), color);
            ui.painter().text(egui::pos2(r.center().x, r.top() + 40.0), Align2::CENTER_CENTER, *label, if sel { theme::bold_font(10.0) } else { FontId::proportional(10.0) }, color);
            if resp.clicked() {
                match idx {
                    0..=3 => self.left_tab = idx,
                    4 => self.right_tab = 2,
                    5 => self.right_tab = 0,
                    6 => self.toast("助手：可先用左侧「字幕」自动生成字幕，再在右侧微调样式", true),
                    _ => self.toast("素材库：可在左侧「音乐」页选择素材库音频，或在首页设置中管理视频素材", true),
                }
            }
            y += 56.0;
        }
        let ver = format!("v{}", env!("CARGO_PKG_VERSION"));
        ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 14.0), Align2::CENTER_CENTER, ver, FontId::proportional(9.5), FAINT);
    }

    fn show_left_panel(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("left_scroll").auto_shrink([false, false]).show(ui, |ui| {
            match self.left_tab {
                0 => self.left_assets(ui),
                1 => self.left_music(ui),
                2 => self.left_captions(ui),
                _ => self.left_titles(ui),
            }
        });
    }

    fn left_assets(&mut self, ui: &mut Ui) {
        let assets = self.project.asset_list();
        let seg_count = self.project.segments.len();
        ui.horizontal(|ui| {
            ui.label(RichText::new("素材").strong().size(15.0).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::chip(ui, &format!("{} 条素材 · {} 段", assets.len(), seg_count), MUTED, SURFACE_SOFT);
            });
        });
        ui.add_space(8.0);
        if theme::primary_button_sized(ui, "＋ 导入视频到时间线末尾", ui.available_width(), 38.0).clicked() {
            self.request_import = true;
        }
        ui.add_space(6.0);
        ui.label(RichText::new("可一次多选，新视频会按顺序接在时间线末尾，原工程不用重开。").size(11.5).color(FAINT));
        ui.add_space(10.0);
        for (i, a) in assets.iter().enumerate() {
            Frame::new().fill(SURFACE_SOFT).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (trect, _) = ui.allocate_exact_size(Vec2::new(78.0, 54.0), Sense::hover());
                    if let Some(tex) = self.thumb_for(i, ui.ctx()) {
                        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                        ui.painter().rect_filled(trect, CornerRadius::same(8), Color32::from_rgb(20, 24, 34));
                        ui.painter().add(egui::Shape::image(tex.id(), cover_rect(tex.size_vec2(), trect), uv, Color32::WHITE));
                    } else {
                        crate::app::paint_thumb_placeholder(ui, trect, 8);
                    }
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(theme::truncate(if a.name.is_empty() { &a.file } else { &a.name }, 18)).strong().size(13.0).color(TEXT));
                        ui.label(RichText::new(format!("{}×{} · {:.0} fps", a.width, a.height, if a.fps > 0.5 { a.fps } else { 30.0 })).size(11.0).color(MUTED));
                        let mut extra = format!("素材 {} · {}", i + 1, format_time(a.duration));
                        if i == 0 && self.project.segments.iter().any(|s| s.asset_index == 0) {
                            extra.push_str(" · 已接时间线");
                        }
                        ui.label(RichText::new(extra).size(11.0).color(FAINT));
                    });
                });
            });
            ui.add_space(8.0);
        }
        ui.add_space(8.0);
        ui.label(RichText::new("选择哪段素材、裁剪、旋转、变速、转场、点击运镜都在右侧调整。").size(11.5).color(FAINT));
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
        ui.label(RichText::new("配乐").strong().size(15.0).color(TEXT));
        ui.add_space(6.0);
        if let Some(m) = self.project.music.clone() {
            Frame::new().fill(SURFACE_SOFT).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("♪").size(20.0).color(PRIMARY));
                    ui.vertical(|ui| {
                        ui.label(RichText::new(theme::truncate(if m.name.is_empty() { &m.file } else { &m.name }, 20)).strong().size(13.0).color(TEXT));
                        ui.label(RichText::new(format!("时长 {} · 音量 {:.0}%", format_time(m.duration), m.volume)).size(11.0).color(MUTED));
                    });
                });
            });
            ui.add_space(8.0);
            let mut music = self.project.music.clone().unwrap();
            let mut ch = false;
            ch |= theme::slider_row(ui, "音乐音量", &mut music.volume, 0.0..=100.0, "%");
            ch |= theme::slider_row(ui, "淡入", &mut music.fade_in, 0.0..=8.0, "s");
            ch |= theme::slider_row(ui, "淡出", &mut music.fade_out, 0.0..=8.0, "s");
            if ch {
                self.project.music = Some(music);
                self.mark_dirty();
            }
            ui.add_space(4.0);
            if theme::danger_button(ui, "移除配乐").clicked() {
                self.project.music = None;
                self.mark_dirty();
            }
        } else {
            ui.label(RichText::new("还没有配乐。可以导入本地音频，或从素材库里的音频中选择。").size(12.0).color(MUTED));
        }
        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(RichText::new("导入音频文件").strong().size(13.5).color(TEXT));
        ui.add_space(4.0);
        if theme::soft_button(ui, "选择音频文件…").clicked() {
            #[cfg(windows)]
            {
                if let Some(p) = rfd::FileDialog::new().set_title("选择配乐").add_filter("音频", &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus"]).pick_file() {
                    self.start_music_import(p.to_string_lossy().to_string());
                }
            }
            #[cfg(not(windows))]
            {
                self.toast("当前系统没有原生文件选择器，请在下方粘贴音频路径", false);
            }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.music_path_input).hint_text("或粘贴音频路径").desired_width(ui.available_width() - 56.0));
            if theme::soft_button(ui, "使用").clicked() {
                let p = self.music_path_input.trim().trim_matches('"').to_string();
                if !p.is_empty() {
                    self.start_music_import(p);
                }
            }
        });
        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("素材库音频").strong().size(13.5).color(TEXT));
            if ui.add(egui::Button::new(RichText::new("刷新").size(11.5).color(MUTED)).frame(false)).clicked() {
                self.library_music = library::list_library(&self.paths).unwrap_or_default().into_iter().filter(|i| i.kind == "audio").collect();
            }
        });
        if self.library_music.is_empty() {
            ui.label(RichText::new("素材库里暂时没有音频。").size(12.0).color(FAINT));
        }
        let items = self.library_music.clone();
        for it in items {
            ui.horizontal(|ui| {
                ui.label(RichText::new(theme::truncate(&it.name, 18)).size(12.5).color(TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::soft_button(ui, "使用").clicked() {
                        self.start_music_import_library(it.clone());
                    }
                });
            });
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
        ui.label(RichText::new("字幕").strong().size(15.0).color(TEXT));
        ui.add_space(6.0);
        ui.label(RichText::new(format!("在播放头 {} 处添加", format_time(self.playhead))).size(11.5).color(MUTED));
        ui.add_space(4.0);
        ui.add(egui::TextEdit::multiline(&mut self.new_caption_text).hint_text("输入字幕内容（主行）…").desired_rows(2).desired_width(ui.available_width()));
        ui.add_space(4.0);
        ui.add(egui::TextEdit::singleline(&mut self.new_caption_text2).hint_text("副行（可选，双语/翻译）").desired_width(ui.available_width()));
        ui.add_space(6.0);
        if theme::primary_button_sized(ui, "＋ 添加字幕", ui.available_width(), 34.0).clicked() {
            let text = self.new_caption_text.trim().to_string();
            if text.is_empty() {
                self.toast("先输入字幕内容", false);
            } else {
                let total = timeline_duration(&self.project).max(0.1);
                let start = self.playhead.clamp(0.0, total);
                let end = (start + 2.5).min(total).max(start + 0.2);
                let text2 = {
                    let t = self.new_caption_text2.trim().to_string();
                    if t.is_empty() { None } else { Some(t) }
                };
                let cap = Caption { id: paths::new_id("cap"), start, end, text, text2 };
                self.project.captions.push(cap.clone());
                self.selected_caption = Some(cap.id.clone());
                self.selected_segment = None;
                self.selected_title = None;
                self.right_tab = 4;
                self.new_caption_text.clear();
                self.new_caption_text2.clear();
                self.mark_dirty();
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.srt_path).hint_text("SRT 文件路径").desired_width((ui.available_width() - 150.0).max(90.0)));
            #[cfg(windows)]
            if theme::soft_button(ui, "选择…").clicked() {
                if let Some(p) = rfd::FileDialog::new().set_title("导入 SRT 字幕").add_filter("SRT 字幕", &["srt"]).pick_file() {
                    self.srt_path = p.to_string_lossy().to_string();
                }
            }
            if theme::soft_button(ui, "导入").clicked() {
                let p = self.srt_path.clone();
                self.import_srt_path(&p);
            }
        });
        ui.horizontal(|ui| {
            if theme::soft_button(ui, "导出 SRT").clicked() {
                self.export_srt();
            }
            ui.label(RichText::new("双语字幕可导入/导出标准 SRT").size(11.0).color(FAINT));
        });
        ui.add_space(8.0);
        if self.project.captions.is_empty() {
            ui.label(RichText::new("还没有字幕。字幕会显示在预览画面底部，并随成片导出。").size(12.0).color(FAINT));
        }
        let caps = self.project.captions.clone();
        let mut to_delete: Option<String> = None;
        for c in caps {
            let sel = self.selected_caption.as_deref() == Some(c.id.as_str());
            Frame::new().fill(if sel { PRIMARY_SOFT } else { SURFACE_SOFT }).corner_radius(CornerRadius::same(10)).stroke(Stroke::new(if sel { 1.5 } else { 1.0 }, if sel { PRIMARY } else { BORDER })).inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let title_txt = match c.text2.as_deref().filter(|t| !t.trim().is_empty()) {
                        Some(t2) => format!("{} / {}", theme::truncate(&c.text, 14), theme::truncate(t2, 14)),
                        None => theme::truncate(&c.text, 20),
                    };
                    let r = ui.add(egui::Label::new(RichText::new(title_txt).size(12.5).color(TEXT)).sense(Sense::click()));
                    if r.clicked() {
                        self.selected_caption = Some(c.id.clone());
                        self.selected_segment = None;
                        self.selected_title = None;
                        self.right_tab = 4;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("×").color(DANGER)).frame(false)).clicked() {
                            to_delete = Some(c.id.clone());
                        }
                        ui.label(RichText::new(format!("{}–{}", format_time(c.start), format_time(c.end))).size(10.5).color(MUTED));
                    });
                });
            });
            ui.add_space(6.0);
        }
        if let Some(id) = to_delete {
            self.project.captions.retain(|c| c.id != id);
            if self.selected_caption.as_deref() == Some(id.as_str()) {
                self.selected_caption = None;
            }
            self.mark_dirty();
        }
    }

    fn left_titles(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("标题").strong().size(15.0).color(TEXT));
        ui.add_space(6.0);
        ui.add(egui::TextEdit::singleline(&mut self.new_title_text).hint_text("主标题，例如：星幕小课堂").desired_width(ui.available_width()));
        ui.add_space(4.0);
        ui.add(egui::TextEdit::singleline(&mut self.new_title_sub).hint_text("副标题（可选）").desired_width(ui.available_width()));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("持续").size(12.0).color(MUTED));
            let mut dur = self.new_title_dur;
            if ui.add(egui::DragValue::new(&mut dur).speed(0.1).range(0.5..=20.0).suffix(" s")).changed() {
                self.new_title_dur = dur;
            }
            ui.label(RichText::new(format!("从 {}", format_time(self.playhead))).size(11.0).color(FAINT));
        });
        ui.add_space(6.0);
        if theme::primary_button_sized(ui, "＋ 添加标题", ui.available_width(), 34.0).clicked() {
            let text = self.new_title_text.trim().to_string();
            if text.is_empty() {
                self.toast("先输入标题文字", false);
            } else {
                let total = timeline_duration(&self.project).max(0.1);
                let start = self.playhead.clamp(0.0, total);
                let end = (start + self.new_title_dur).min(total.max(start + 0.5));
                let id = paths::new_id("ttl");
                let t = TitleLayer {
                    id: id.clone(),
                    text,
                    subtext: self.new_title_sub.trim().to_string(),
                    start,
                    end,
                    x: 50.0,
                    y: 40.0,
                    size: 6.0,
                    color: "#FFFFFF".into(),
                    bg_color: "#0B1220".into(),
                    bg_opacity: 0.0,
                    bold: true,
                    align: "center".into(),
                    enter: "rise".into(),
                    exit: "fade".into(),
                    anim_duration: 0.45,
                };
                self.project.titles.push(t);
                self.selected_title = Some(id);
                self.selected_segment = None;
                self.selected_caption = None;
                self.right_tab = 1;
                self.new_title_text.clear();
                self.new_title_sub.clear();
                self.mark_dirty();
            }
        }
        ui.add_space(10.0);
        if self.project.titles.is_empty() {
            ui.label(RichText::new("还没有标题图层。标题可设置位置、字号、颜色、对齐与入场 / 出场动画。").size(12.0).color(FAINT));
        }
        let titles = self.project.titles.clone();
        let mut to_delete: Option<String> = None;
        for t in titles {
            let sel = self.selected_title.as_deref() == Some(t.id.as_str());
            Frame::new().fill(if sel { PRIMARY_SOFT } else { SURFACE_SOFT }).corner_radius(CornerRadius::same(10)).stroke(Stroke::new(if sel { 1.5 } else { 1.0 }, if sel { PRIMARY } else { BORDER })).inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let r = ui.add(egui::Label::new(RichText::new(theme::truncate(&t.text, 18)).strong().size(12.5).color(TEXT)).sense(Sense::click()));
                    if r.clicked() {
                        self.selected_title = Some(t.id.clone());
                        self.selected_segment = None;
                        self.selected_caption = None;
                        self.right_tab = 1;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("×").color(DANGER)).frame(false)).clicked() {
                            to_delete = Some(t.id.clone());
                        }
                        ui.label(RichText::new(format!("{}–{}", format_time(t.start), format_time(t.end))).size(10.5).color(MUTED));
                    });
                });
            });
            ui.add_space(6.0);
        }
        if let Some(id) = to_delete {
            self.project.titles.retain(|t| t.id != id);
            if self.selected_title.as_deref() == Some(id.as_str()) {
                self.selected_title = None;
            }
            self.mark_dirty();
        }
    }

    fn show_stage(&mut self, ui: &mut Ui, frame: &eframe::Frame, total: f64) {
        let full = ui.available_rect_before_wrap();
        let ctrl_h = 54.0_f32;
        let stage_rect = Rect::from_min_max(full.min, egui::pos2(full.right(), (full.bottom() - ctrl_h).max(full.top() + 160.0)));
        let ctrl_rect = Rect::from_min_max(egui::pos2(full.left(), stage_rect.bottom()), full.max);

        // 舞台：深藏蓝圆角大屏
        ui.painter().rect(stage_rect, CornerRadius::same(18), Color32::from_rgb(13, 19, 34), Stroke::new(1.0, Color32::from_rgb(26, 36, 58)), egui::StrokeKind::Inside);
        let (bw, bh) = crate::exporter::canvas_size(&self.project.scene.ratio, 1080);
        let ratio = bw as f32 / bh.max(1) as f32;
        let pad_x = 22.0_f32;
        let pad_top = 18.0_f32;
        let pad_bottom = 38.0_f32;
        let max_w = (stage_rect.width() - pad_x * 2.0).max(120.0);
        let max_h = (stage_rect.height() - pad_top - pad_bottom).max(120.0);
        let (cw, ch) = if max_w / max_h > ratio { (max_h * ratio, max_h) } else { (max_w, max_w / ratio) };
        let c_rect = Rect::from_center_size(
            egui::pos2(stage_rect.center().x, stage_rect.top() + pad_top + max_h * 0.5),
            Vec2::new(cw, ch),
        );
        self.preview_rect = Some(c_rect);

        paint_stage_background(ui, c_rect, &self.project, &mut self.bg_tex, &mut self.bg_tex_key, &self.paths);

        if self.modal_open || self.export.is_some() {
            self.preview.hide(frame);
            let painter = ui.painter_at(c_rect.shrink(1.0));
            painter.text(c_rect.center(), Align2::CENTER_CENTER, "预览已暂停（弹窗关闭后继续）", FontId::proportional(14.0), Color32::from_rgb(180, 188, 205));
        } else if self.preview_paths.is_empty() || self.preview_loading {
            let painter = ui.painter_at(c_rect.shrink(1.0));
            painter.text(c_rect.center() - Vec2::new(0.0, 10.0), Align2::CENTER_CENTER, "正在准备原生预览…", FontId::proportional(16.0), Color32::from_rgb(225, 230, 242));
            painter.text(c_rect.center() + Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, "轻量视频直接播放；复杂编码会生成一次代理缓存", FontId::proportional(12.0), Color32::from_rgb(150, 158, 176));
        } else if let Some(e) = self.preview_error.clone() {
            let painter = ui.painter_at(c_rect.shrink(1.0));
            painter.text(c_rect.center(), Align2::CENTER_CENTER, format!("预览准备失败：{e}"), FontId::proportional(14.0), Color32::from_rgb(238, 130, 130));
        } else {
            let asset_paths = self.preview_paths.clone();
            self.preview.show(ui, frame, c_rect, &self.project, &asset_paths, self.playhead, self.playing);
            if let Some(err) = self.preview.error.clone() {
                let painter = ui.painter_at(c_rect.shrink(1.0));
                painter.text(c_rect.center(), Align2::CENTER_CENTER, format!("预览渲染出错：{err}"), FontId::proportional(13.0), Color32::from_rgb(238, 130, 130));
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
            ui.painter_at(c_rect).rect_stroke(c_rect.shrink(2.0), CornerRadius::same(8), Stroke::new(2.0, Color32::from_rgb(120, 170, 255)), egui::StrokeKind::Inside);
            ui.painter_at(c_rect).text(c_rect.center_top() + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, "点击画面拾取缩放的焦点", FontId::proportional(13.0), Color32::WHITE);
        }

        // 舞台左下角标：画幅 + 当前时间
        let btm_y = stage_rect.bottom() - 20.0;
        let mut bx = stage_rect.left() + 24.0;
        for txt in [self.project.scene.ratio.clone(), format!("{:.2}", self.playhead)] {
            let galley = ui.painter().layout_no_wrap(txt, FontId::monospace(11.0), Color32::from_rgb(36, 84, 199));
            let r = Rect::from_min_size(egui::pos2(bx, btm_y - (galley.size().y + 8.0) * 0.5), galley.size() + Vec2::new(16.0, 8.0));
            ui.painter().rect_filled(r, CornerRadius::same(7), Color32::from_rgb(244, 247, 252));
            ui.painter().galley(r.center() - galley.size() * 0.5, galley, Color32::from_rgb(36, 84, 199));
            bx = r.right() + 8.0;
        }
        // 剧场模式按钮
        let th_rect = Rect::from_center_size(egui::pos2(stage_rect.right() - 30.0, btm_y), Vec2::new(30.0, 26.0));
        let th_resp = ui.interact(th_rect, ui.id().with("theater_btn"), Sense::click());
        ui.painter().rect(th_rect, CornerRadius::same(8), if th_resp.hovered() { Color32::WHITE } else { Color32::from_rgb(244, 247, 252) }, Stroke::NONE, egui::StrokeKind::Inside);
        if self.theater {
            icons::close(ui.painter(), Rect::from_center_size(th_rect.center(), Vec2::splat(14.0)), Color32::from_rgb(52, 60, 78));
        } else {
            icons::maximize(ui.painter(), Rect::from_center_size(th_rect.center(), Vec2::splat(14.0)), Color32::from_rgb(52, 60, 78));
        }
        if th_resp.clicked() {
            self.theater = !self.theater;
        }

        // 底部浅底播放控制条
        let cy = ctrl_rect.center().y;
        let cx = stage_rect.center().x;
        let compact = full.width() < 640.0;
        // 左侧时间
        ui.painter().text(egui::pos2(full.left() + 4.0, cy), Align2::LEFT_CENTER, format!("{} / {}", format_time(self.playhead), format_time(total)), FontId::monospace(12.0), Color32::from_rgb(36, 84, 199));

        let play_r = Rect::from_center_size(egui::pos2(cx, cy), Vec2::splat(44.0));
        let play_resp = ui.interact(play_r, ui.id().with("stage_play_btn"), Sense::click());
        let play_hover = play_resp.hovered();
        ui.painter().circle_filled(play_r.center(), 21.0, if play_hover { Color32::from_rgb(37, 94, 235) } else { PRIMARY });
        if self.playing {
            icons::pause(ui.painter(), Rect::from_center_size(play_r.center(), Vec2::splat(18.0)), Color32::WHITE);
        } else {
            icons::play(ui.painter(), Rect::from_center_size(play_r.center() + Vec2::new(1.0, 0.0), Vec2::splat(18.0)), Color32::WHITE);
        }
        if play_resp.clicked() {
            self.playing = !self.playing;
            self.last_tick = Instant::now();
        }
        // 上一段 / 下一段
        let skip_d = if compact { 52.0 } else { 62.0 };
        for (dir, ox) in [(-1.0_f32, -skip_d), (1.0_f32, skip_d)] {
            let c = egui::pos2(cx + ox, cy);
            let r = Rect::from_center_size(c, Vec2::splat(26.0));
            let resp = ui.interact(r, ui.id().with(("stage_skip", dir as i32)), Sense::click());
            let col = if resp.hovered() { TEXT } else { Color32::from_rgb(76, 86, 108) };
            let tri = if dir < 0.0 { egui::pos2(c.x - 4.0, c.y) } else { egui::pos2(c.x + 4.0, c.y) };
            ui.painter().add(egui::Shape::convex_polygon(vec![
                tri + Vec2::new(-dir * 6.0, -7.0), tri + Vec2::new(-dir * 6.0, 7.0), tri + Vec2::new(dir * 2.0, 0.0)
            ], col, Stroke::NONE));
            let bar_x = c.x + dir * 7.0;
            ui.painter().line_segment([egui::pos2(bar_x, c.y - 7.0), egui::pos2(bar_x, c.y + 7.0)], Stroke::new(2.0, col));
            if resp.clicked() {
                self.playing = false;
                self.playhead = 0.0;
                self.last_tick = Instant::now();
            }
        }
        // 拾取焦点胶囊
        let fx = if compact { cx + 102.0 } else { cx + 112.0 };
        let focus_rect = Rect::from_center_size(egui::pos2(fx, cy), Vec2::new(if compact { 82.0 } else { 88.0 }, 28.0));
        let focus_resp = ui.interact(focus_rect, ui.id().with("stage_focus_pill"), Sense::click());
        let f_active = self.focus_pick || focus_resp.hovered();
        ui.painter().rect(focus_rect, CornerRadius::same(255), if self.focus_pick { PRIMARY_SOFT } else if focus_resp.hovered() { Color32::from_rgb(247, 249, 253) } else { SURFACE }, Stroke::new(1.0, if self.focus_pick { PRIMARY } else { BORDER_STRONG }), egui::StrokeKind::Inside);
        icons::sparkle(ui.painter(), Rect::from_center_size(egui::pos2(focus_rect.left() + 15.0, cy), Vec2::splat(13.0)), if self.focus_pick { PRIMARY_DARK } else { TEXT2 });
        ui.painter().text(egui::pos2(focus_rect.left() + 25.0, cy), Align2::LEFT_CENTER, "拾取焦点", theme::bold_font(10.5), if self.focus_pick { PRIMARY_DARK } else { TEXT });
        if focus_resp.clicked() { self.focus_pick = !self.focus_pick; }

        // 倍速 / 循环 / 音量
        let sx = fx + if compact { 58.0 } else { 64.0 };
        let speed_rect = Rect::from_center_size(egui::pos2(sx, cy), Vec2::new(34.0, 26.0));
        let speed_resp = ui.interact(speed_rect, ui.id().with("stage_speed"), Sense::click());
        ui.painter().text(speed_rect.center(), Align2::CENTER_CENTER, "1×", theme::bold_font(11.0), if speed_resp.hovered() { TEXT } else { TEXT2 });
        if speed_resp.clicked() { self.toast("预览倍速：1×（导出按原速度合成）", true); }
        let loop_rect = Rect::from_center_size(egui::pos2(sx + 26.0, cy), Vec2::splat(24.0));
        let loop_resp = ui.interact(loop_rect, ui.id().with("stage_loop"), Sense::click());
        icons::refresh(ui.painter(), Rect::from_center_size(loop_rect.center(), Vec2::splat(15.0)), if loop_resp.hovered() { TEXT } else { TEXT2 });
        if !compact {
            let vol_x = sx + 48.0;
            let vol_icon = Rect::from_center_size(egui::pos2(vol_x, cy), Vec2::splat(24.0));
            icons::speaker(ui.painter(), Rect::from_center_size(vol_icon.center(), Vec2::splat(16.0)), TEXT2);
            let track = Rect::from_min_size(egui::pos2(vol_x + 14.0, cy - 7.0), Vec2::new(54.0, 14.0));
            let vol = (self.project.original_volume / 100.0).clamp(0.0, 1.0) as f32;
            ui.painter().line_segment([egui::pos2(track.left(), cy), egui::pos2(track.right(), cy)], Stroke::new(2.0, Color32::from_rgb(219, 225, 236)));
            let knob_x = track.left() + track.width() * vol;
            ui.painter().line_segment([egui::pos2(track.left(), cy), egui::pos2(knob_x, cy)], Stroke::new(2.0, PRIMARY));
            ui.painter().circle_filled(egui::pos2(knob_x, cy), 4.5, SURFACE);
            ui.painter().circle_stroke(egui::pos2(knob_x, cy), 4.5, Stroke::new(1.5, PRIMARY));
            let vol_resp = ui.interact(track.expand2(Vec2::new(2.0, 8.0)), ui.id().with("stage_volume"), Sense::click_and_drag());
            if vol_resp.dragged() || vol_resp.clicked() {
                if let Some(p) = vol_resp.interact_pointer_pos() {
                    let t = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
                    self.project.original_volume = (t as f64 * 100.0).round();
                    self.mark_dirty();
                }
            }
        }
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
        let w = 804.0_f32.min(screen.width() - 80.0);
        let h = 632.0_f32.min(screen.height() - 80.0);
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
                let prev_rect = Rect::from_min_size(egui::pos2(left_x, top_y), Vec2::new(208.0, 142.0));
                ui.painter().rect(prev_rect, CornerRadius::same(16), Color32::from_rgb(244, 246, 250), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 18)), egui::StrokeKind::Inside);
                let inner = prev_rect.shrink(14.0);
                paint_grad_mesh(ui.painter(), inner, Color32::from_rgb(16, 28, 62), Color32::from_rgb(48, 86, 180), 150.0);
                let frame_rect = inner.shrink(8.0);
                ui.painter().rect_stroke(frame_rect, CornerRadius::same(8), Stroke::new(1.0, Color32::from_rgba_unmultiplied(150, 180, 255, 80)), egui::StrokeKind::Inside);
                theme::draw_logo_at(ui.painter(), Rect::from_center_size(inner.center() - Vec2::new(0.0, 6.0), Vec2::splat(24.0)));
                ui.painter().text(inner.center() + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, &self.project.scene.ratio, FontId::monospace(10.0), Color32::from_rgb(160, 190, 255));

                let info_rect = Rect::from_min_size(egui::pos2(left_x, prev_rect.bottom() + 10.0), Vec2::new(208.0, 142.0));
                ui.painter().rect(info_rect, CornerRadius::same(16), Color32::from_rgb(244, 246, 250), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 18)), egui::StrokeKind::Inside);
                ui.painter().text(info_rect.min + Vec2::new(14.0, 14.0), Align2::LEFT_TOP, theme::truncate(&self.project.name, 16), theme::bold_font(12.5), TEXT);
                let rows = [
                    ("时长", format_duration_short(total_dur), "画面", format!("{} 段", seg_n)),
                    ("自动运镜", format!("{} 处", clicks_n), "字幕", format!("{} 条", cap_n)),
                ];
                for (ri, (l1, v1, l2, v2)) in rows.iter().enumerate() {
                    let yy = info_rect.top() + 46.0 + ri as f32 * 42.0;
                    ui.painter().text(egui::pos2(info_rect.left() + 14.0, yy), Align2::LEFT_CENTER, *l1, FontId::proportional(10.0), MUTED);
                    ui.painter().text(egui::pos2(info_rect.left() + 14.0, yy + 16.0), Align2::LEFT_CENTER, v1, theme::bold_font(11.0), PRIMARY_DARK);
                    ui.painter().text(egui::pos2(info_rect.left() + 108.0, yy), Align2::LEFT_CENTER, *l2, FontId::proportional(10.0), MUTED);
                    ui.painter().text(egui::pos2(info_rect.left() + 108.0, yy + 16.0), Align2::LEFT_CENTER, v2, theme::bold_font(11.0), PRIMARY_DARK);
                }

                // 右列：规格
                let right_rect = Rect::from_min_max(egui::pos2(left_x + 208.0 + 22.0, rect.top() + 92.0), egui::pos2(rect.right() - 24.0, rect.bottom() - 18.0));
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
                        ui.add_space(12.0);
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
                            if seg_big(ui, &mut h_str, &[("720", "720p"), ("1080", "1080p"), ("1440", "2K"), ("2160", "4K")], 36.0) {
                                if let Ok(v) = h_str.parse::<u32>() { modal.height = v; }
                            }
                            ui.add_space(9.0);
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
                            ui.add_space(8.0);
                            // 编码
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("视频编码").size(11.5).color(TEXT2));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new("HEVC · 体积更小").size(10.5).color(MUTED));
                                });
                            });
                            ui.add_space(4.0);
                            seg_big(ui, &mut modal.codec, &[("h264", "H.264"), ("hevc", "HEVC / H.265")], 36.0);
                            ui.add_space(9.0);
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
                            if seg_big(ui, &mut q_str, &[("14", "原画"), ("18", "精致"), ("22", "标准"), ("26", "轻量")], 36.0) {
                                if let Ok(v) = q_str.parse::<u32>() { modal.quality = v; }
                            }
                            ui.add_space(8.0);
                        }
                        // 输出文件
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("输出文件").size(11.0).color(TEXT2));
                            ui.add_space(4.0);
                            ui.add(egui::TextEdit::singleline(&mut modal.out_path).frame(egui::Frame::new().fill(Color32::from_rgb(244, 246, 250)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(8, 4))).font(FontId::monospace(10.0)).desired_width(ui.available_width() - 66.0));
                            if theme::soft_button(ui, "浏览…").clicked() { pick_path = true; }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("导出在本机逐帧合成，期间请保持星幕运行、别让电脑休眠。").size(10.0).color(FAINT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::action_pill(ui, "开始导出", None, Some(112.0), 40.0, PillKind::Primary).clicked() {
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
            self.start_thumbs();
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
        let tab = self.right_tab.min(4);
        ui.horizontal(|ui| {
            ui.label(theme::bold(titles[tab], 18.0, Color32::from_rgb(20, 22, 28)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for i in (0..5).rev() {
                    let sel = self.right_tab == i;
                    let btn = egui::Button::new(theme::bold(titles[i], 10.5, if sel { Color32::WHITE } else { TEXT2 }))
                        .fill(if sel { PRIMARY } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(255))
                        .min_size(Vec2::new(40.0, 25.0));
                    if ui.add(btn).clicked() {
                        self.right_tab = i;
                    }
                }
            });
        });
        ui.add_space(10.0);
        let tab = self.right_tab.min(4);
        ScrollArea::vertical().id_salt(("inspector_scroll", tab)).auto_shrink([false, false]).show(ui, |ui| {
            match tab {
                0 => self.canvas_inspector(ui),
                1 => {
                    if let Some(cap_id) = self.selected_caption.clone() {
                        self.caption_inspector(ui, &cap_id);
                    } else if let Some(ttl_id) = self.selected_title.clone() {
                        self.title_inspector(ui, &ttl_id);
                    } else {
                        self.segment_inspector(ui);
                    }
                }
                2 => self.motion_inspector(ui),
                3 => self.look_inspector(ui),
                _ => self.captions_inspector(ui),
            }
            ui.add_space(20.0);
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
        ch |= theme::slider_row(ui, "渐变角度", &mut scene.bg_angle, 0.0..=360.0, "°");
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
        ch |= theme::slider_row(ui, "边距", &mut scene.padding, 0.0..=12.0, "%");
        ch |= theme::slider_row(ui, "圆角", &mut scene.radius, 0.0..=8.0, "%");
        ch |= theme::slider_row(ui, "阴影", &mut scene.shadow, 0.0..=100.0, "%");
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
            if theme::slider_row(ui, "原声音量", &mut vol, 0.0..=200.0, "%") {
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
        if let Some(cap_id) = self.selected_caption.clone() {
            if self.project.captions.iter().any(|c| c.id == cap_id) {
                self.caption_inspector(ui, &cap_id);
                return;
            } else {
                self.selected_caption = None;
            }
        }
        insp_header(ui, icons::captions, "字幕列表", None);
        ui.add_space(6.0);
        let caps = self.project.captions.clone();
        if caps.is_empty() {
            ui.label(RichText::new("还没有字幕。切到左侧「字幕」页，可以手动添加或从 SRT 导入；也可以为选中段落自动生成字幕。").size(11.5).color(MUTED));
            return;
        }
        let mut select: Option<String> = None;
        for (i, c) in caps.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
            let active = self.selected_caption.as_deref() == Some(c.id.as_str());
            ui.painter().rect(r, CornerRadius::same(10), if active { PRIMARY_SOFT } else { Color32::from_rgb(249, 250, 252) }, Stroke::new(1.0, if active { PRIMARY } else { BORDER }), egui::StrokeKind::Inside);
            ui.painter().text(r.min + Vec2::new(10.0, 15.0), Align2::LEFT_CENTER, format!("字幕 {}", i + 1), theme::bold_font(11.5), TEXT);
            ui.painter().text(r.min + Vec2::new(10.0, 32.0), Align2::LEFT_CENTER, theme::truncate(&c.text.replace('\n', " "), 22), FontId::proportional(10.5), MUTED);
            if resp.clicked() { select = Some(c.id.clone()); }
            ui.add_space(6.0);
        }
        if let Some(id) = select {
            self.selected_caption = Some(id);
        }
    }

    fn caption_inspector(&mut self, ui: &mut Ui, id: &str) {
        let Some(mut cap) = self.project.captions.iter().find(|c| c.id == id).cloned() else { return };
        Frame::new().fill(SURFACE_SOFT).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(12)).show(ui, |ui| {
            theme::section_title(ui, "选中字幕");
            ui.add_space(6.0);
            let mut ch = false;
            ch |= ui.add(egui::TextEdit::multiline(&mut cap.text).hint_text("主字幕").desired_width(ui.available_width()).desired_rows(2)).changed();
            let mut t2 = cap.text2.clone().unwrap_or_default();
            if ui.add(egui::TextEdit::multiline(&mut t2).hint_text("副行（可选，双语/翻译）").desired_width(ui.available_width()).desired_rows(1)).changed() {
                cap.text2 = if t2.trim().is_empty() { None } else { Some(t2) };
                ch = true;
            }
            ch |= theme::slider_row(ui, "开始", &mut cap.start, 0.0..=timeline_duration(&self.project).max(1.0), "s");
            ch |= theme::slider_row(ui, "结束", &mut cap.end, 0.0..=timeline_duration(&self.project).max(1.0), "s");
            if cap.end <= cap.start + 0.1 {
                cap.end = cap.start + 0.1;
            }
            if ch {
                if let Some(c) = self.project.captions.iter_mut().find(|c| c.id == id) {
                    *c = cap;
                }
                self.mark_dirty();
            }
            ui.add_space(6.0);
            let mut scene = self.project.scene.clone();
            let mut sch = false;
            sch |= theme::slider_row(ui, "字号", &mut scene.caption_size, 2.0..=10.0, "%");
            sch |= theme::slider_row(ui, "底部位置", &mut scene.caption_bottom, 0.0..=100.0, "%");
            sch |= theme::slider_row(ui, "字幕底色", &mut scene.caption_bg, 0.0..=100.0, "%");
            if sch {
                self.project.scene = scene;
                self.mark_dirty();
            }
        });
    }

    fn title_inspector(&mut self, ui: &mut Ui, id: &str) {
        let Some(mut t) = self.project.titles.iter().find(|t| t.id == id).cloned() else { return };
        Frame::new().fill(SURFACE_SOFT).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(12)).show(ui, |ui| {
            theme::section_title(ui, "选中标题");
            ui.add_space(6.0);
            let mut ch = false;
            ch |= ui.add(egui::TextEdit::singleline(&mut t.text).desired_width(ui.available_width())).changed();
            ui.add_space(4.0);
            ch |= ui.add(egui::TextEdit::singleline(&mut t.subtext).hint_text("副标题").desired_width(ui.available_width())).changed();
            ui.add_space(4.0);
            ch |= theme::slider_row(ui, "开始", &mut t.start, 0.0..=timeline_duration(&self.project).max(1.0), "s");
            ch |= theme::slider_row(ui, "结束", &mut t.end, 0.0..=timeline_duration(&self.project).max(1.0), "s");
            ch |= theme::slider_row(ui, "横向位置", &mut t.x, 0.0..=100.0, "%");
            ch |= theme::slider_row(ui, "纵向位置", &mut t.y, 0.0..=100.0, "%");
            ch |= theme::slider_row(ui, "字号", &mut t.size, 2.0..=14.0, "%");
            ch |= theme::slider_row(ui, "动画时长", &mut t.anim_duration, 0.1..=1.5, "s");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("预设").size(12.5).color(MUTED));
                for (name, size, bold, bg_op, enter) in [
                    ("电影标题", 7.5, true, 0.0, "rise"),
                    ("字幕条", 5.2, false, 62.0, "fade"),
                    ("大字报", 10.5, true, 0.0, "zoom"),
                    ("极简", 4.4, false, 0.0, "none"),
                ] {
                    if theme::pill(ui, name, false).clicked() {
                        t.size = size;
                        t.bold = bold;
                        t.bg_opacity = bg_op;
                        t.enter = enter.to_string();
                        ch = true;
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("九宫格").size(12.5).color(MUTED));
                ui.add_space(4.0);
                for (i, label) in ["↖", "↑", "↗", "←", "·", "→", "↙", "↓", "↘"].iter().enumerate() {
                    let gx = [10.0, 50.0, 90.0][i % 3];
                    let gy = [14.0, 50.0, 86.0][i / 3];
                    let current = (t.x - gx).abs() < 1.0 && (t.y - gy).abs() < 1.0;
                    if theme::pill(ui, label, current).clicked() {
                        t.x = gx;
                        t.y = gy;
                        ch = true;
                    }
                }
            });
            {
                let mut v = t.enter.clone();
                if theme::combo_row(ui, "入场", &mut v, &[("none", "无"), ("rise", "上浮"), ("fade", "淡入"), ("zoom", "放大"), ("slide", "侧滑")]) {
                    t.enter = v;
                    ch = true;
                }
                let mut v2 = t.exit.clone();
                if theme::combo_row(ui, "出场", &mut v2, &[("none", "无"), ("fade", "淡出"), ("zoom", "缩小"), ("slide", "侧滑")]) {
                    t.exit = v2;
                    ch = true;
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("对齐").size(12.5).color(MUTED));
                ui.add_space(4.0);
                let mut al = t.align.clone();
                if theme::segmented(ui, &mut al, &[("left", "左"), ("center", "居中"), ("right", "右")]) && al != t.align {
                    t.align = al;
                    ch = true;
                }
                let mut bold = t.bold;
                if ui.checkbox(&mut bold, "加粗").changed() {
                    t.bold = bold;
                    ch = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("文字色").size(12.5).color(MUTED));
                let mut col = t.color.clone();
                if ui.add(egui::TextEdit::singleline(&mut col).desired_width(82.0)).changed() {
                    t.color = col;
                    ch = true;
                }
                ui.label(RichText::new("底色").size(12.5).color(MUTED));
                let mut bg = t.bg_color.clone();
                if ui.add(egui::TextEdit::singleline(&mut bg).desired_width(82.0)).changed() {
                    t.bg_color = bg;
                    ch = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("取色").size(12.5).color(MUTED));
                for (label, hex) in [("白", "#FFFFFF"), ("墨黑", "#111318"), ("暖金", "#F5C56B"), ("星蓝", "#7FB2FF"), ("玫红", "#FF7A9C"), ("青绿", "#5FE0C4")] {
                    if theme::pill(ui, label, t.color.eq_ignore_ascii_case(hex)).clicked() {
                        t.color = hex.to_string();
                        ch = true;
                    }
                }
            });
            ch |= theme::slider_row(ui, "底色不透明度", &mut t.bg_opacity, 0.0..=100.0, "%");
            if ch {
                if let Some(item) = self.project.titles.iter_mut().find(|x| x.id == id) {
                    *item = t;
                }
                self.mark_dirty();
            }
        });
    }

    fn segment_inspector(&mut self, ui: &mut Ui) {
        let Some(seg_id) = self.selected_segment.clone() else {
            Frame::new().fill(SURFACE_SOFT).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(12)).show(ui, |ui| {
                theme::section_title(ui, "片段");
                ui.label(RichText::new("在时间线上点选一个片段，或在画面中点击拾取焦点。").size(12.0).color(MUTED));
            });
            return;
        };
        let Some(mut seg) = self.project.segments.iter().find(|s| s.id == seg_id).cloned() else { return };
        let asset_dur = self.project.asset_at(seg.asset_index).duration.max(0.1);
        let seg_idx = self.project.segments.iter().position(|s| s.id == seg_id).unwrap_or(0);
        let seg_len = self.project.segments.len();
        Frame::new().fill(SURFACE_SOFT).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.horizontal(|ui| {
                theme::section_title(ui, "选中片段");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    theme::chip(ui, &format!("第 {} 段 · 素材 {}", seg_idx + 1, seg.asset_index + 1), MUTED, SURFACE);
                });
            });
            ui.add_space(6.0);
            let mut ch = false;
            ui.label(RichText::new(format!("源范围（素材时长 {:.1}s）", asset_dur)).size(12.0).color(MUTED));
            ch |= theme::slider_row(ui, "起点", &mut seg.start, 0.0..=asset_dur.max(0.2), "s");
            ch |= theme::slider_row(ui, "终点", &mut seg.end, 0.0..=asset_dur.max(0.2), "s");
            if seg.end < seg.start + 0.1 {
                seg.end = (seg.start + 0.1).min(asset_dur);
            }
            let out_dur = timeline::clip_out_duration(&seg);
            ui.label(RichText::new(format!("成片占用 {:.2}s", out_dur)).size(11.5).color(FAINT));
            ui.add_space(4.0);
            ch |= theme::slider_row(ui, "变速", &mut seg.speed, timeline::SPEED_MIN..=timeline::SPEED_MAX, "×");
            ch |= theme::slider_row(ui, "旋转", &mut seg.rotation, -timeline::ROTATION_LIMIT..=timeline::ROTATION_LIMIT, "°");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("裁剪").size(12.5).color(MUTED));
                if ui.add(egui::Button::new(RichText::new("重置").size(11.5)).frame(false)).clicked() {
                    seg.crop = CropRect::default();
                    ch = true;
                }
                let asset_aspect = self.project.asset_at(seg.asset_index).width as f64 / self.project.asset_at(seg.asset_index).height.max(1) as f64;
                for (label, target) in [("16:9", 16.0 / 9.0), ("9:16", 9.0 / 16.0), ("1:1", 1.0), ("4:3", 4.0 / 3.0), ("3:4", 3.0 / 4.0)] {
                    if theme::pill(ui, label, false).clicked() {
                        let (w, h) = if asset_aspect > target { (target / asset_aspect, 1.0) } else { (1.0, asset_aspect / target) };
                        seg.crop = CropRect { x: (1.0 - w) / 2.0, y: (1.0 - h) / 2.0, w, h };
                        ch = true;
                    }
                }
            });
            {
                let mut crop = timeline::sanitize_crop(&seg.crop);
                let before = crop.clone();
                let mut changed = false;
                changed |= theme::slider_row(ui, "裁剪 X", &mut crop.x, 0.0..=1.0, "");
                changed |= theme::slider_row(ui, "裁剪 Y", &mut crop.y, 0.0..=1.0, "");
                changed |= theme::slider_row(ui, "裁剪宽", &mut crop.w, 0.05..=1.0, "");
                changed |= theme::slider_row(ui, "裁剪高", &mut crop.h, 0.05..=1.0, "");
                if changed {
                    crop = timeline::sanitize_crop(&crop);
                    seg.crop = crop;
                    if before.w != seg.crop.w || before.h != seg.crop.h || before.x != seg.crop.x || before.y != seg.crop.y {
                        ch = true;
                    }
                }
            }
            ui.add_space(4.0);
            {
                let mut en = seg.enter.r#type.clone();
                if theme::combo_row(ui, "入场", &mut en, ENTER_ANIMATIONS) {
                    if en != seg.enter.r#type {
                        seg.enter.r#type = en;
                        ch = true;
                    }
                }
                let mut ex = seg.exit.r#type.clone();
                if theme::combo_row(ui, "出场", &mut ex, EXIT_ANIMATIONS) {
                    if ex != seg.exit.r#type {
                        seg.exit.r#type = ex;
                        ch = true;
                    }
                }
            }
            let mut enter = seg.enter.clone();
            let mut exit = seg.exit.clone();
            if theme::slider_row(ui, "入/出场时长", &mut enter.duration, timeline::ANIMATION_MIN..=timeline::ANIMATION_MAX, "s") {
                seg.enter = enter.clone();
                ch = true;
            }
            let _ = &mut exit;
            if seg_idx > 0 {
                ui.add_space(4.0);
                let mut tr_type = seg.transition.r#type.clone();
                if theme::combo_row(ui, "转场", &mut tr_type, TRANSITIONS) {
                    if tr_type != seg.transition.r#type {
                        seg.transition.r#type = tr_type;
                        ch = true;
                    }
                }
                if seg.transition.r#type != "none" {
                    ch |= theme::slider_row(ui, "转场时长", &mut seg.transition.duration, timeline::TRANSITION_MIN..=timeline::TRANSITION_MAX, "s");
                }
            } else {
                ui.label(RichText::new("转场作用于每一段与上一段之间；拆分后可在后续段上设置。").size(11.0).color(FAINT));
            }
            if ch {
                if let Some(item) = self.project.segments.iter_mut().find(|s| s.id == seg_id) {
                    *item = seg;
                }
                self.mark_dirty();
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if theme::soft_button(ui, "在播放头拆分").clicked() {
                    if timeline::split_segment_at(&mut self.project, self.playhead).is_some() {
                        self.mark_dirty();
                        self.toast("已拆分片段", true);
                    } else {
                        self.toast("播放头不在可拆分的片段内部", false);
                    }
                }
                if seg_len > 1 && theme::danger_button(ui, "删除片段").clicked() {
                    if let Some(i) = self.project.segments.iter().position(|s| s.id == seg_id) {
                        timeline::delete_segment(&mut self.project, i);
                        self.selected_segment = self.project.segments.first().map(|s| s.id.clone());
                        self.mark_dirty();
                    }
                }
            });
        });
    }

    fn motion_inspector(&mut self, ui: &mut Ui) {
        let active_asset = self.active_segment().map(|s| s.asset_index).unwrap_or(0);
        Frame::new().fill(SURFACE_SOFT).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(12)).show(ui, |ui| {
            theme::section_title(ui, "运镜与点击记录");
            ui.add_space(6.0);
            let mut zoom = self.project.zoom.clone();
            let mut ch = false;
            ch |= theme::switch_row(ui, "自动运镜", "根据点击记录与缓慢推进，让画面自然地推近、停留、回到全景。", &mut zoom.enabled);
            if zoom.enabled {
                let mut mode = zoom.mode.clone();
                if theme::combo_row(ui, "运镜方式", &mut mode, &[("classic", "点击推近 + 回全景"), ("smooth", "平滑缓慢推进"), ("click", "仅点击推近")]) && mode != zoom.mode {
                    zoom.mode = mode;
                    ch = true;
                }
                ch |= theme::slider_row(ui, "放大倍数", &mut zoom.scale, 1.05..=3.0, "×");
                ch |= theme::slider_row(ui, "停留时长", &mut zoom.dwell, 0.4..=6.0, "s");
                let mut easing = zoom.easing.clone();
                if theme::combo_row(ui, "缓动", &mut easing, &[("silky", "丝滑"), ("smooth", "柔和"), ("linear", "线性")]) && easing != zoom.easing {
                    zoom.easing = easing;
                    ch = true;
                }
            }
            if ch {
                self.project.zoom = zoom;
                self.mark_dirty();
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let mut scene = self.project.scene.clone();
                if ui.checkbox(&mut scene.show_clicks, "显示点击涟漪").changed() {
                    self.project.scene.show_clicks = scene.show_clicks;
                    self.mark_dirty();
                }
                let pick_label = if self.focus_pick { "拾取中…点击画面" } else { "◎ 拾取焦点" };
                if theme::soft_button(ui, pick_label).clicked() {
                    self.focus_pick = !self.focus_pick;
                }
                if theme::soft_button(ui, "＋ 添加一次手动缩放").clicked() {
                    let p = 0.5;
                    self.add_click_marker(p, p);
                }
            });
            ui.add_space(8.0);
            let clicks: Vec<(usize, ClickEvent)> = self
                .project
                .clicks
                .iter()
                .enumerate()
                .filter(|(_, c)| c.asset_index == active_asset && c.enabled)
                .map(|(i, c)| (i, c.clone()))
                .collect();
            if clicks.is_empty() {
                Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(10)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(10)).show(ui, |ui| {
                    ui.label(RichText::new("这段素材还没有点击记录。").size(12.0).color(MUTED));
                    ui.add_space(4.0);
                    ui.label(RichText::new("可以录制时自动记录，或点击上方拾取焦点 / 手动缩放。").size(11.0).color(FAINT));
                });
            } else {
                ScrollArea::vertical().id_salt("clicks_scroll").max_height(180.0).auto_shrink([false, false]).show(ui, |ui| {
                    for (idx, c) in clicks {
                        Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(8)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let mut enabled = c.enabled;
                                if ui.checkbox(&mut enabled, "").changed() {
                                    if let Some(cc) = self.project.clicks.get_mut(idx) {
                                        cc.enabled = enabled;
                                    }
                                    self.mark_dirty();
                                }
                                let r = ui.add(egui::Label::new(RichText::new(format!("{:.2}s · 缩放焦点（{:.0}%, {:.0}%）", c.t, c.x * 100.0, c.y * 100.0)).size(12.0).color(TEXT)).sense(Sense::click()));
                                if r.clicked() {
                                    self.playhead = c.t.clamp(0.0, timeline_duration(&self.project));
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.add(egui::Button::new(RichText::new("×").color(DANGER)).frame(false)).clicked() {
                                        self.project.clicks.remove(idx);
                                        self.mark_dirty();
                                    }
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
            }
        });
    }

    fn look_inspector(&mut self, ui: &mut Ui) {
        Frame::new().fill(SURFACE_SOFT).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(12)).show(ui, |ui| {
            theme::section_title(ui, "调色与效果");
            ui.add_space(6.0);
            let mut scene = self.project.scene.clone();
            let mut ch = false;
            ui.horizontal(|ui| {
                let presets = [("none", "原片"), ("warm", "暖阳"), ("cool", "清冷"), ("film", "胶片"), ("mono", "黑白")];
                let mut preset = scene.filter_id.clone();
                if preset.is_empty() { preset = "none".into(); }
                for (id, label) in presets {
                    if theme::pill(ui, label, preset == id).clicked() {
                        apply_filter_preset(&mut scene, id);
                        ch = true;
                    }
                }
            });
            ui.add_space(4.0);
            ch |= theme::slider_row(ui, "亮度", &mut scene.brightness, -100.0..=100.0, "");
            ch |= theme::slider_row(ui, "对比度", &mut scene.contrast, -100.0..=100.0, "");
            ch |= theme::slider_row(ui, "饱和度", &mut scene.saturation, -100.0..=100.0, "");
            ch |= theme::slider_row(ui, "色相", &mut scene.hue, -180.0..=180.0, "°");
            ch |= theme::slider_row(ui, "暗角", &mut scene.vignette, 0.0..=100.0, "%");
            ch |= theme::slider_row(ui, "颗粒", &mut scene.grain, 0.0..=100.0, "%");
            ch |= theme::slider_row(ui, "聚光", &mut scene.spotlight, 0.0..=100.0, "%");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let mut fh = scene.flip_h;
                if ui.checkbox(&mut fh, "水平翻转").changed() {
                    scene.flip_h = fh;
                    ch = true;
                }
                let mut fv = scene.flip_v;
                if ui.checkbox(&mut fv, "垂直翻转").changed() {
                    scene.flip_v = fv;
                    ch = true;
                }
                if ui.add(egui::Button::new(RichText::new("重置调色").size(11.5).color(MUTED)).frame(false)).clicked() {
                    scene.brightness = 0.0;
                    scene.contrast = 0.0;
                    scene.saturation = 0.0;
                    scene.hue = 0.0;
                    scene.filter_id = "none".into();
                    ch = true;
                }
            });
            if ch {
                self.project.scene = scene;
                self.mark_dirty();
            }
        });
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
        // 工具栏（旧版图标 + 文字操作）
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
            toolbar_divider(ui);
            if timeline_tool_icon(ui, icons::undo, "撤销 Ctrl+Z").clicked() {
                self.undo();
            }
            if timeline_tool_icon(ui, icons::redo, "重做 Ctrl+Shift+Z").clicked() {
                self.redo();
            }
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
                        id: paths::new_id("title"), text: "标题".into(), subtext: String::new(), start, end,
                        x: 50.0, y: 38.0, size: 6.0, color: "#FFFFFF".into(), bg_color: "#0B1220".into(), bg_opacity: 0.0,
                        bold: true, align: "center".into(), enter: "rise".into(), exit: "fade".into(), anim_duration: 0.45,
                    };
                    self.project.titles.push(t.clone());
                    self.selected_title = Some(t.id.clone());
                    self.selected_segment = None;
                    self.selected_caption = None;
                    self.right_tab = 1;
                    self.mark_dirty();
                    self.toast("已在播放头处添加标题，可在右侧编辑", true);
                }
            }
            if timeline_tool_button(ui, icons::flag, "标记", true).clicked() {
                self.add_marker_at_playhead();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("播放头 {}", format_time(self.playhead))).size(11.0).color(MUTED));
                ui.add_space(10.0);
                let total_now = timeline_duration(&self.project).max(0.01);
                let view_w = (ui.available_width() - 170.0).max(160.0);
                let mut zoom_pct = self.timeline_zoom;
                // 以像素/秒映射为控件值
                ui.spacing_mut().slider_width = 96.0;
                let resp = ui.add(egui::Slider::new(&mut zoom_pct, 8.0..=160.0).show_value(false));
                if resp.changed() {
                    self.timeline_zoom = zoom_pct.clamp(8.0, 180.0);
                    self.timeline_fitted = true;
                }
                ui.label(RichText::new(format!("{:.0}px/s", self.timeline_zoom)).size(10.5).color(FAINT));
                if ui.add(egui::Button::new(RichText::new("＋").size(13.0).color(TEXT2)).frame(false)).clicked() {
                    self.timeline_zoom = (self.timeline_zoom * 1.18).clamp(8.0, 180.0);
                    self.timeline_fitted = true;
                }
                if ui.add(egui::Button::new(RichText::new("−").size(14.0).color(TEXT2)).frame(false)).clicked() {
                    self.timeline_zoom = (self.timeline_zoom * 0.85).clamp(8.0, 180.0);
                    self.timeline_fitted = true;
                }
                if ui.add(egui::Button::new(RichText::new("适配").size(11.0).color(TEXT2)).frame(false)).clicked() {
                    self.timeline_fitted = false;
                }
                let _ = (total_now, view_w);
            });
        });
        ui.add_space(4.0);

        let rect = ui.available_rect_before_wrap();
        if rect.height() < 40.0 {
            return;
        }
        let header_w = 62.0_f32;
        let view_x = rect.left() + header_w;
        let view_w = (rect.width() - header_w).max(50.0);
        if !self.timeline_fitted {
            let fit = (view_w - 24.0) / (total.max(1.0) as f32);
            self.timeline_zoom = fit.clamp(8.0, 160.0);
            self.timeline_scroll = 0.0;
            self.timeline_fitted = true;
        }
        if self.playing && self.selected_segment.is_none() {
            // 播放时自动跟随
            let px = self.playhead as f32 * self.timeline_zoom;
            if px < self.timeline_scroll + 30.0 || px > self.timeline_scroll + view_w - 60.0 {
                self.timeline_scroll = (px - view_w * 0.35).max(0.0);
            }
        }
        let content_w = (total as f32 * self.timeline_zoom).max(view_w);
        let max_scroll = (content_w - view_w).max(0.0);
        self.timeline_scroll = self.timeline_scroll.clamp(0.0, max_scroll);

        let ruler_h = 20.0_f32;
        let video_h = 70.0_f32;
        let cap_h = 34.0_f32;
        let title_h = 34.0_f32;
        let gap = 4.0_f32;
        let y_ruler = rect.top();
        let y_video = y_ruler + ruler_h + 2.0;
        let y_cap = y_video + video_h + gap;
        let y_title = y_cap + cap_h + gap;
        let row_bg = Color32::from_rgb(245, 247, 251);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(10), row_bg);
        // 轨道标签
        for (label, y, h) in [("片段", y_video, video_h), ("字幕", y_cap, cap_h), ("标题", y_title, title_h)] {
            painter.text(egui::pos2(rect.left() + 10.0, y + h * 0.5), Align2::LEFT_CENTER, label, FontId::proportional(11.5), MUTED);
        }
        // 时间刻度
        let px_per_sec = self.timeline_zoom;
        let scroll = self.timeline_scroll;
        let step = if px_per_sec >= 60.0 { 1 } else if px_per_sec >= 25.0 { 2 } else if px_per_sec >= 12.0 { 5 } else { 10 };
        let mut sec = 0i64;
        loop {
            let x = view_x + sec as f32 * px_per_sec - scroll;
            if x > rect.right() + 10.0 {
                break;
            }
            if x >= view_x - 20.0 {
                painter.line_segment([egui::pos2(x, y_ruler + 6.0), egui::pos2(x, y_title + title_h)], Stroke::new(1.0, Color32::from_rgb(232, 237, 246)));
                painter.text(egui::pos2(x + 4.0, y_ruler + 9.0), Align2::LEFT_CENTER, format_time(sec as f64), FontId::proportional(10.5), FAINT);
            }
            sec += step;
            if sec > 36000 {
                break;
            }
        }
        // 标记点
        for m in &self.project.markers {
            let mx = view_x + m.t as f32 * px_per_sec - scroll;
            if mx < view_x - 8.0 || mx > rect.right() + 8.0 {
                continue;
            }
            let c = egui::pos2(mx, y_ruler + 4.0);
            painter.add(egui::Shape::convex_polygon(
                vec![c + Vec2::new(0.0, 0.0), c + Vec2::new(5.0, 5.0), c + Vec2::new(0.0, 10.0), c + Vec2::new(-5.0, 5.0)],
                Color32::from_rgb(245, 166, 35),
                Stroke::new(1.0, Color32::WHITE),
            ));
        }
        // 用 clip 防止内容画到左侧标签区与外部
        let content_clip = Rect::from_min_max(egui::pos2(view_x, y_ruler), egui::pos2(rect.right(), rect.bottom()));
        let cp = ui.painter_at(content_clip);

        // 片段
        let layout = build_timeline_layout(&self.project.segments);
        let mut seg_rects: Vec<(usize, Rect)> = Vec::new();
        for sp in &layout.spans {
            let x0 = view_x + sp.start as f32 * px_per_sec - scroll;
            let x1 = view_x + sp.end as f32 * px_per_sec - scroll;
            let r = Rect::from_min_max(egui::pos2(x0.max(view_x - 2000.0), y_video), egui::pos2(x1, y_video + video_h));
            seg_rects.push((sp.index, r));
            let sel = self.project.segments.get(sp.index).map(|s| self.selected_segment.as_deref() == Some(s.id.as_str())).unwrap_or(false);
            let fill = if sel { Color32::from_rgb(214, 231, 255) } else { Color32::from_rgb(233, 241, 255) };
            let stroke = if sel { Stroke::new(2.0, PRIMARY) } else { Stroke::new(1.0, Color32::from_rgb(190, 213, 248)) };
            cp.rect_filled(r, CornerRadius::same(10), fill);
            // 缩略图条
            if let Some(thumbs) = self.thumb_paths.get(&sp.asset_index).cloned() {
                let inner = r.shrink2(Vec2::new(6.0, 5.0));
                let inner = Rect::from_min_max(egui::pos2(inner.left(), inner.top() + 20.0), inner.max);
                let per = 66.0;
                let count = ((inner.width() / per).ceil() as usize).clamp(1, 32);
                let clip_p = cp.with_clip_rect(r.intersect(content_clip));
                for k in 0..count {
                    let t_local = sp.source_start + (sp.source_end - sp.source_start) * (k as f64 + 0.5) / count as f64;
                    let best = thumbs.iter().min_by(|a, b| {
                        (a.0 - t_local).abs().partial_cmp(&(b.0 - t_local).abs()).unwrap_or(std::cmp::Ordering::Equal)
                    });
                    let cell = Rect::from_min_size(egui::pos2(inner.left() + k as f32 * per, inner.top()), Vec2::new((per - 3.0).max(8.0), inner.height().max(8.0)));
                    if cell.left() > rect.right() || cell.right() < view_x {
                        continue;
                    }
                    if let Some((_, p)) = best {
                        let key = p.to_string_lossy().to_string();
                        if let Some(tex) = self.load_texture_file(ui.ctx(), &key, p) {
                            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                            let dst = cover_rect(tex.size_vec2(), cell.shrink(1.0));
                            clip_p.add(egui::Shape::image(tex.id(), dst, uv, Color32::from_white_alpha(235)));
                        }
                    }
                }
            }
            cp.rect_stroke(r, CornerRadius::same(10), stroke, egui::StrokeKind::Inside);
            let label = format!("第 {} 段  {:.1}s", sp.index + 1, sp.duration);
            cp.text(r.min + Vec2::new(10.0, 14.0), Align2::LEFT_CENTER, label, FontId::proportional(11.5), Color32::from_rgb(38, 92, 196));
            let badge = Rect::from_min_size(egui::pos2(r.left() + 7.0, r.bottom() - 20.0), Vec2::new(52.0, 15.0));
            cp.rect_filled(badge, CornerRadius::same(4), Color32::from_rgb(52, 96, 200));
            cp.text(badge.center(), Align2::CENTER_CENTER, format!("素材{}", sp.asset_index + 1), FontId::proportional(9.5), Color32::WHITE);
            // 转场标识
            if sp.transition_duration > 0.0 {
                let tr = Rect::from_center_size(egui::pos2(x0, y_video + video_h * 0.5), Vec2::new(22.0, 22.0));
                cp.circle_filled(tr.center(), 11.0, Color32::WHITE);
                cp.circle_stroke(tr.center(), 11.0, Stroke::new(1.0, PRIMARY));
                cp.text(tr.center(), Align2::CENTER_CENTER, "◇", FontId::proportional(11.0), PRIMARY);
            }
        }
        // 字幕轨道
        for c in &self.project.captions {
            let x0 = view_x + c.start as f32 * px_per_sec - scroll;
            let x1 = view_x + c.end as f32 * px_per_sec - scroll;
            let r = Rect::from_min_max(egui::pos2(x0.max(view_x - 1500.0), y_cap), egui::pos2(x1, y_cap + cap_h));
            let sel = self.selected_caption.as_deref() == Some(c.id.as_str());
            cp.rect_filled(r, CornerRadius::same(8), if sel { Color32::from_rgb(255, 231, 178) } else { Color32::from_rgb(255, 244, 219) });
            cp.rect_stroke(r, CornerRadius::same(8), Stroke::new(if sel { 1.6 } else { 1.0 }, if sel { WARN } else { Color32::from_rgb(236, 210, 160) }), egui::StrokeKind::Inside);
            cp.text(r.min + Vec2::new(8.0, cap_h * 0.5), Align2::LEFT_CENTER, theme::truncate(&c.text, ((r.width() / 13.0) as usize).max(2)), FontId::proportional(11.0), Color32::from_rgb(130, 96, 34));
        }
        // 标题轨道
        for t in &self.project.titles {
            let x0 = view_x + t.start as f32 * px_per_sec - scroll;
            let x1 = view_x + t.end as f32 * px_per_sec - scroll;
            let r = Rect::from_min_max(egui::pos2(x0.max(view_x - 1500.0), y_title), egui::pos2(x1, y_title + title_h));
            let sel = self.selected_title.as_deref() == Some(t.id.as_str());
            cp.rect_filled(r, CornerRadius::same(8), if sel { Color32::from_rgb(210, 240, 222) } else { Color32::from_rgb(231, 247, 238) });
            cp.rect_stroke(r, CornerRadius::same(8), Stroke::new(if sel { 1.6 } else { 1.0 }, if sel { SUCCESS } else { Color32::from_rgb(178, 218, 196) }), egui::StrokeKind::Inside);
            cp.text(r.min + Vec2::new(8.0, title_h * 0.5), Align2::LEFT_CENTER, theme::truncate(&t.text, ((r.width() / 13.0) as usize).max(2)), FontId::proportional(11.0), Color32::from_rgb(34, 108, 72));
        }
        // 空态
        if layout.spans.is_empty() {
            cp.text(egui::pos2(view_x + view_w * 0.5, y_video + video_h * 0.5), Align2::CENTER_CENTER, "时间线为空，请从左侧导入视频", FontId::proportional(13.0), MUTED);
        }

        // 交互层
        let content_hit = Rect::from_min_max(egui::pos2(view_x, y_ruler), egui::pos2(rect.right(), rect.bottom()));
        let resp = ui.interact(content_hit, ui.id().with("timeline_interact"), Sense::click_and_drag());
        // 滚轮横向滚动
        if resp.hovered() {
            let (scroll_delta, zoom_mod) = ui.input(|i| (i.smooth_scroll_delta.x + i.smooth_scroll_delta.y, i.modifiers));
            if scroll_delta.abs() > 0.5 {
                if zoom_mod.command || zoom_mod.ctrl {
                    let factor = if scroll_delta > 0.0 { 1.0 + scroll_delta.abs() * 0.002 } else { 1.0 / (1.0 + scroll_delta.abs() * 0.002) };
                    let old_zoom = self.timeline_zoom;
                    let new_zoom = (old_zoom * factor).clamp(8.0, 180.0);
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

        // 拖动裁剪把手
        if resp.drag_started() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t_press = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                // 字幕 / 标题条：拖中段移动、拖两端修剪
                let mut hit_layer: Option<LayerDrag> = None;
                let in_cap = pos.y >= y_cap && pos.y <= y_cap + cap_h;
                let in_title = pos.y >= y_title && pos.y <= y_title + title_h;
                if in_cap {
                    for (idx, c) in self.project.captions.iter().enumerate() {
                        let x0 = view_x + c.start as f32 * px_per_sec - scroll;
                        let x1 = view_x + c.end as f32 * px_per_sec - scroll;
                        if pos.x >= x0 && pos.x <= x1 {
                            let kind = if (pos.x - x0).abs() <= 6.0 { LayerDragKind::TrimLeft } else if (pos.x - x1).abs() <= 6.0 { LayerDragKind::TrimRight } else { LayerDragKind::Move };
                            hit_layer = Some(LayerDrag { caption: true, index: idx, kind, press_sec: t_press, orig_start: c.start, orig_end: c.end });
                            break;
                        }
                    }
                } else if in_title {
                    for (idx, c) in self.project.titles.iter().enumerate() {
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
                    self.scrubbing = false;
                } else {
                self.layer_drag = None;
                // 检查是否抓住某段选区边缘 / 拖动片段排序
                let mut hit_trim = None;
                let mut hit_move = None;
                for (idx, r) in &seg_rects {
                    if pos.y >= y_video && pos.y <= y_video + video_h {
                        if (pos.x - r.left()).abs() <= 7.0 {
                            hit_trim = Some(TrimDrag { index: *idx, left: true });
                            break;
                        }
                        if (pos.x - r.right()).abs() <= 7.0 {
                            hit_trim = Some(TrimDrag { index: *idx, left: false });
                            break;
                        }
                        if pos.x > r.left() + 7.0 && pos.x < r.right() - 7.0 {
                            hit_move = Some(*idx);
                            break;
                        }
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
        if let Some(pos) = resp.interact_pointer_pos() {
            if let Some(ld) = self.layer_drag.clone() {
                if resp.dragged() {
                    let t_at = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                    let dt = t_at - ld.press_sec;
                    let dur = ld.orig_end - ld.orig_start;
                    let (mut ns, mut ne) = (ld.orig_start, ld.orig_end);
                    match ld.kind {
                        LayerDragKind::Move => {
                            ns = (ld.orig_start + dt).clamp(0.0, (total - dur).max(0.0));
                            ne = ns + dur;
                        }
                        LayerDragKind::TrimLeft => {
                            ns = (ld.orig_start + dt).clamp(0.0, ld.orig_end - 0.1);
                        }
                        LayerDragKind::TrimRight => {
                            ne = (ld.orig_end + dt).clamp(ld.orig_start + 0.1, total.max(ld.orig_start + 0.1));
                        }
                    }
                    let changed = if ld.caption {
                        if let Some(c) = self.project.captions.get_mut(ld.index) {
                            let moved = (c.start - ns).abs() > 1e-4 || (c.end - ne).abs() > 1e-4;
                            c.start = ns; c.end = ne; moved
                        } else { false }
                    } else {
                        if let Some(c) = self.project.titles.get_mut(ld.index) {
                            let moved = (c.start - ns).abs() > 1e-4 || (c.end - ne).abs() > 1e-4;
                            c.start = ns; c.end = ne; moved
                        } else { false }
                    };
                    if changed { self.mark_dirty(); }
                }
            } else if self.trim_drag.is_some() && resp.dragged() {
                if let Some(td) = self.trim_drag {
                    let sp = layout.spans.get(td.index).cloned();
                    if let Some(sp) = sp {
                        let seg_opt = self.project.segments.get(td.index).cloned();
                        if let Some(mut seg) = seg_opt {
                            let t_at = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                            let asset = self.project.asset_at(seg.asset_index);
                            if td.left {
                                let delta = (t_at - sp.start) * sp.speed;
                                let new_start = (seg.start + delta).clamp(0.0, seg.end - 0.1);
                                seg.start = new_start;
                            } else {
                                let delta = (t_at - sp.end) * sp.speed;
                                let new_end = (seg.end + delta).clamp(seg.start + 0.1, asset.duration.max(seg.start + 0.1));
                                seg.end = new_end;
                            }
                            self.project.segments[td.index] = seg;
                            self.mark_dirty();
                        }
                    }
                }
            } else if (self.scrubbing || resp.clicked()) && pos.y >= y_ruler && pos.x >= view_x {
                let t = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                self.playhead = t.clamp(0.0, total);
                self.last_tick = Instant::now();
                self.playing = false;
                if resp.drag_stopped() || resp.clicked() {
                    self.scrubbing = false;
                }
            }
        }
        if resp.drag_stopped() || resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if let Some(from) = self.seg_move.take() {
                    let mut to = from;
                    for (idx, r) in &seg_rects {
                        if pos.x >= r.left() && pos.x <= r.right() {
                            to = *idx;
                            break;
                        }
                    }
                    if to != from && from < self.project.segments.len() {
                        let seg = self.project.segments.remove(from);
                        let ins = to.min(self.project.segments.len());
                        self.project.segments.insert(ins, seg);
                        self.mark_dirty();
                    }
                }
                if resp.drag_stopped() && self.trim_drag.is_none() && !self.scrubbing {
                    // 已经点击处理
                }
                // 点击片段/字幕/标题选中
                if self.trim_drag.is_none() && pos.x >= view_x {
                    if pos.y >= y_video && pos.y <= y_video + video_h {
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
                        }
                    } else if pos.y >= y_title && pos.y <= y_title + title_h {
                        let t = ((pos.x - view_x + scroll) / px_per_sec) as f64;
                        if let Some(tt) = self.project.titles.iter().find(|c| t >= c.start && t <= c.end) {
                            self.selected_title = Some(tt.id.clone());
                            self.selected_segment = None;
                            self.selected_caption = None;
                            self.right_tab = 1;
                        }
                    }
                }
            }
            self.trim_drag = None;
            self.layer_drag = None;
            self.scrubbing = false;
        }

        // 播放头竖线
        let px = view_x + self.playhead as f32 * px_per_sec - scroll;
        if px >= view_x - 1.0 && px <= rect.right() + 1.0 {
            let lp = ui.painter_at(content_clip);
            lp.line_segment([egui::pos2(px, y_ruler), egui::pos2(px, rect.bottom().min(y_title + title_h + 4.0))], Stroke::new(1.6, Color32::from_rgb(38, 110, 255)));
            lp.circle_filled(egui::pos2(px, y_ruler + 3.0), 4.0, PRIMARY);
        }
        // 鼠标指针形状
        if resp.hovered() {
            if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                let near_edge = seg_rects.iter().any(|(_, r)| pos.y >= y_video && pos.y <= y_video + video_h && ((pos.x - r.left()).abs() <= 6.0 || (pos.x - r.right()).abs() <= 6.0));
                let over_body = seg_rects.iter().any(|(_, r)| pos.y >= y_video && pos.y <= y_video + video_h && pos.x > r.left() + 7.0 && pos.x < r.right() - 7.0);
                if near_edge || self.trim_drag.is_some() || self.layer_drag.as_ref().map(|l| l.kind != LayerDragKind::Move).unwrap_or(false) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                } else if self.seg_move.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                } else if over_body || self.layer_drag.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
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
    match id {
        "warm" => {
            scene.brightness = 4.0;
            scene.contrast = 6.0;
            scene.saturation = 12.0;
            scene.hue = -6.0;
        }
        "cool" => {
            scene.brightness = 0.0;
            scene.contrast = 8.0;
            scene.saturation = -8.0;
            scene.hue = 12.0;
        }
        "film" => {
            scene.brightness = -2.0;
            scene.contrast = 12.0;
            scene.saturation = -18.0;
            scene.hue = 4.0;
        }
        "mono" => {
            scene.brightness = 0.0;
            scene.contrast = 8.0;
            scene.saturation = -100.0;
            scene.hue = 0.0;
        }
        _ => {
            scene.brightness = 0.0;
            scene.contrast = 0.0;
            scene.saturation = 0.0;
            scene.hue = 0.0;
        }
    }
}

fn cover_rect(tex: Vec2, dst: Rect) -> Rect {
    if tex.x <= 0.0 || tex.y <= 0.0 {
        return dst;
    }
    let scale = (dst.width() / tex.x).max(dst.height() / tex.y);
    Rect::from_center_size(dst.center(), tex * scale)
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

fn insp_header(ui: &mut Ui, icon: theme::IconFn, title: &str, right: Option<&str>) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(17.0), Sense::hover());
        icon(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(16.0)), Color32::from_rgb(46, 107, 255));
        ui.add_space(1.0);
        ui.label(theme::bold(title, 12.5, Color32::from_rgb(24, 28, 40)));
        if let Some(t) = right {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(t).size(10.5).color(FAINT));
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
