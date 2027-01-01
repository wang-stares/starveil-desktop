//! 导入弹窗：选择视频 → 左侧列表 + 右侧原生预览 → 顺序导入。

use crate::app::StarVeilApp;
use crate::bus::{AppEvent, Bus};
use crate::model::*;
use crate::paths::AppPaths;
use crate::preview::PreviewController;
use crate::services::{self, ImportVideoCandidate};
use crate::theme::{self, *};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[cfg(windows)]
pub fn pick_video_files() -> Vec<String> {
    rfd::FileDialog::new()
        .set_title("选择要导入的视频")
        .add_filter("视频", &["mp4", "mov", "mkv", "webm", "avi", "m4v", "flv", "ts"])
        .pick_files()
        .map(|v| v.into_iter().map(|p| p.to_string_lossy().to_string()).collect())
        .unwrap_or_default()
}

#[cfg(not(windows))]
pub fn pick_video_files() -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
pub fn pick_video_audio_files() -> Vec<String> {
    rfd::FileDialog::new()
        .set_title("选择要加入素材库的文件")
        .add_filter("媒体文件", &["mp4", "mov", "mkv", "webm", "avi", "m4v", "mp3", "wav", "flac", "m4a", "aac", "ogg", "opus"])
        .pick_files()
        .map(|v| v.into_iter().map(|p| p.to_string_lossy().to_string()).collect())
        .unwrap_or_default()
}

#[cfg(not(windows))]
pub fn pick_video_audio_files() -> Vec<String> {
    Vec::new()
}

pub struct ImportState {
    pub append_to_editor: bool,
    pub project_id: Option<String>,
    pub library_mode: bool,
    pub manual_paths: String,
    pub candidates: Vec<ImportVideoCandidate>,
    pub selected: Vec<bool>,
    pub inspecting: bool,
    pub error: Option<String>,
    pub token: u64,
    pub active: usize,
    pub preview: PreviewController,
    pub preview_proxy: Option<PathBuf>,
    pub preview_loading: bool,
    pub preview_error: Option<String>,
    pub preview_token: u64,
    pub time: f64,
    pub playing: bool,
    pub last_tick: Instant,
    pub textures: HashMap<String, egui::TextureHandle>,
    pub importing: bool,
    pub import_token: u64,
}

impl ImportState {
    pub fn new(append_to_editor: bool, project_id: Option<String>) -> Self {
        Self::base(append_to_editor, project_id, false)
    }

    pub fn new_library() -> Self {
        Self::base(false, None, true)
    }

    fn base(append_to_editor: bool, project_id: Option<String>, library_mode: bool) -> Self {
        Self {
            append_to_editor,
            project_id,
            library_mode,
            manual_paths: String::new(),
            candidates: Vec::new(),
            selected: Vec::new(),
            inspecting: false,
            error: None,
            token: 0,
            active: 0,
            preview: PreviewController::new(),
            preview_proxy: None,
            preview_loading: false,
            preview_error: None,
            preview_token: 0,
            time: 0.0,
            playing: false,
            last_tick: Instant::now(),
            textures: HashMap::new(),
            importing: false,
            import_token: 0,
        }
    }

    pub fn select_first(&mut self) {
        self.active = 0;
    }

    pub fn active_path(&self) -> Option<&str> {
        self.candidates.get(self.active).map(|c| c.path.as_str())
    }

    pub fn set_candidates(&mut self, cands: Vec<ImportVideoCandidate>) {
        self.selected = cands.iter().map(|c| c.error.is_none()).collect();
        self.candidates = cands;
        self.active = 0;
        self.preview_proxy = None;
        self.preview_loading = false;
        self.preview_error = None;
        self.preview_token += 1;
        self.time = 0.0;
        self.playing = false;
    }

    fn start_inspect(&mut self, paths: &[String], app_paths: &AppPaths, bus: &Bus, ctx: &egui::Context) {
        if paths.is_empty() {
            self.error = Some("请先选择视频文件，或粘贴视频路径。".into());
            return;
        }
        self.error = None;
        self.inspecting = true;
        self.token += 1;
        let token = self.token;
        let paths_owned = paths.to_vec();
        let app_paths = app_paths.clone();
        let bus = bus.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = services::inspect_import_videos(&app_paths, paths_owned);
            match res {
                Ok(candidates) => bus.push(AppEvent::ImportInspect { token, candidates, error: None }),
                Err(e) => bus.push(AppEvent::ImportInspect { token, candidates: Vec::new(), error: Some(e) }),
            }
            ctx.request_repaint();
        });
    }

    pub fn request_preview(&mut self, paths: &AppPaths, bus: &Bus, ctx: &egui::Context) {
        let Some(c) = self.candidates.get(self.active).cloned() else { return };
        self.preview_token += 1;
        let token = self.preview_token;
        self.preview_proxy = None;
        self.preview_error = None;
        self.time = 0.0;
        self.playing = false;
        if let Some(e) = &c.error {
            self.preview_loading = false;
            self.preview_error = Some(e.clone());
            return;
        }
        self.preview_loading = true;
        let paths = paths.clone();
        let bus = bus.clone();
        let ctx = ctx.clone();
        let src = c.path.clone();
        std::thread::spawn(move || {
            let result = services::ensure_import_preview(&paths, &src);
            bus.push(AppEvent::ImportPreview { token, source: src, result });
            ctx.request_repaint();
        });
    }

    fn start_import(&mut self, app: &StarVeilApp, ctx: &egui::Context) {
        let picked: Vec<String> = self
            .candidates
            .iter()
            .zip(self.selected.iter())
            .filter(|(c, sel)| **sel && c.error.is_none())
            .map(|(c, _)| c.path.clone())
            .collect();
        if picked.is_empty() {
            self.error = Some("请至少勾选一条可用的视频。".into());
            return;
        }
        self.importing = true;
        self.error = None;
        self.import_token += 1;
        let token = self.import_token;
        let app_paths = app.paths.clone();
        let bus = app.bus.clone();
        let ctx = ctx.clone();
        let append = self.append_to_editor;
        let project_id = self.project_id.clone();
        std::thread::spawn(move || {
            let result = if append {
                import_append(&app_paths, project_id.as_deref(), &picked)
            } else {
                import_new(&app_paths, &picked)
            };
            bus.push(AppEvent::ImportDone { token, result });
            ctx.request_repaint();
        });
    }

    fn texture_for(&mut self, ctx: &egui::Context, index: usize) -> Option<&egui::TextureHandle> {
        let cand = self.candidates.get(index)?;
        let tp = cand.thumb_path.clone()?;
        let key = format!("thumb-{index}-{tp}");
        if !self.textures.contains_key(&key) {
            if let Ok(img) = image::open(&tp) {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                let tex = ctx.load_texture(format!("import_{index}"), color, egui::TextureOptions::LINEAR);
                self.textures.insert(key.clone(), tex);
            }
        }
        self.textures.get(&key)
    }
}

fn import_new(paths: &AppPaths, files: &[String]) -> Result<(Option<Project>, Vec<Asset>), String> {
    let mut project: Option<Project> = None;
    for f in files {
        if project.is_none() {
            project = Some(services::import_video(paths, f)?);
            continue;
        }
        let p = project.as_mut().unwrap();
        let asset = services::add_video_asset(paths, &p.id, f)?;
        p.normalize_assets();
        let ai = p.assets.len();
        p.assets.push(asset.clone());
        let sid = crate::paths::new_id("seg");
        p.segments.push(Segment {
            id: sid,
            asset_index: ai,
            start: 0.0,
            end: (asset.duration * 1000.0).round() / 1000.0,
            ..Default::default()
        });
        p.updated_at = now_iso();
        *p = services::save_project(paths, p.clone())?;
    }
    Ok((project, Vec::new()))
}

fn import_append(paths: &AppPaths, project_id: Option<&str>, files: &[String]) -> Result<(Option<Project>, Vec<Asset>), String> {
    let id = project_id.ok_or_else(|| "当前没有打开的工程".to_string())?;
    let mut assets = Vec::new();
    for f in files {
        let asset = services::add_video_asset(paths, id, f)?;
        assets.push(asset);
    }
    Ok((None, assets))
}

fn fake_project(cand: &ImportVideoCandidate) -> Project {
    let asset = Asset {
        file: PathBuf::from(&cand.path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| cand.name.clone()),
        name: cand.name.clone(),
        width: cand.width,
        height: cand.height,
        duration: cand.duration,
        fps: if cand.fps > 0.5 { cand.fps } else { 30.0 },
        has_audio: cand.has_audio,
    };
    Project {
        id: "preview".into(),
        name: cand.name.clone(),
        created_at: String::new(),
        updated_at: String::new(),
        asset: asset.clone(),
        assets: vec![asset],
        clicks: vec![],
        segments: vec![Segment { id: "preview-seg".into(), start: 0.0, end: cand.duration, speed: 1.0, ..Default::default() }],
        captions: vec![],
        titles: vec![],
        markers: vec![],
        scene: Scene::default(),
        zoom: ZoomStyle::default(),
        audio_mute: false,
        original_volume: 100.0,
        music: None,
    }
}

/// 绘制导入弹窗。返回 true 表示需要关闭。
pub fn show_import_modal(app: &mut StarVeilApp, frame: &eframe::Frame, ctx: &egui::Context) {
    let Some(mut imp) = app.import.take() else { return };
    let screen = ctx.content_rect();
    let mut close = false;
    let mut backdrop_clicked = false;

    egui::Area::new(egui::Id::new("import_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(92));
            if resp.clicked() {
                backdrop_clicked = true;
            }
        });

    let modal_w = (screen.width() - 64.0).min(1120.0);
    let modal_h = if imp.candidates.is_empty() {
        (screen.height() - 72.0).min(470.0)
    } else {
        (screen.height() - 72.0).min(690.0)
    };
    egui::Area::new(egui::Id::new("import_modal"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            Frame::new()
                .fill(SURFACE)
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::same(18))
                .stroke(Stroke::new(1.0, BORDER))
                .show(ui, |ui| {
                    ui.set_width(modal_w - 36.0);
                    ui.set_height(modal_h - 36.0);

                    // 顶栏
                    ui.horizontal(|ui| {
                        ui.label(theme::bold(if imp.library_mode { "加入素材库" } else { "导入视频" }, 19.0, TEXT));
                        ui.add_space(8.0);
                        if imp.append_to_editor && !imp.library_mode {
                            theme::chip(ui, "接到当前工程时间线末尾", PRIMARY, PRIMARY_SOFT);
                        } else if imp.library_mode {
                            theme::chip(ui, "可一次多选", PRIMARY, PRIMARY_SOFT);
                        } else {
                            theme::chip(ui, "可一次多选 · 顺序接成片", PRIMARY, PRIMARY_SOFT);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("✕").size(16.0).color(MUTED)).frame(false)).clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(10.0);

                    if imp.candidates.is_empty() {
                        draw_pick_stage(ui, &mut imp, app, ctx, modal_w - 36.0, modal_h - 110.0);
                    } else {
                        draw_candidates_stage(ui, &mut imp, app, frame, ctx, modal_w - 36.0, modal_h - 100.0);
                    }
                });
        });

    if imp.importing && !close {
        let screen2 = ctx.content_rect();
        egui::Area::new(egui::Id::new("import_busy_backdrop"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen2.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen2.size(), Sense::hover());
                ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(110));
            });
        egui::Area::new(egui::Id::new("import_busy"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(14)).inner_margin(Margin::symmetric(26, 20)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("正在导入视频并写入工程…").size(14.0).color(TEXT));
                    });
                });
            });
        ctx.request_repaint_after(Duration::from_millis(50));
        backdrop_clicked = false;
        close = false;
    }

    if backdrop_clicked && !imp.importing {
        close = true;
    }
    if close {
        imp.preview.hide(frame);
    } else {
        app.import = Some(imp);
    }
}

fn draw_pick_stage(ui: &mut Ui, imp: &mut ImportState, app: &mut StarVeilApp, ctx: &egui::Context, w: f32, h: f32) {
    Frame::new().fill(SURFACE_SOFT).corner_radius(CornerRadius::same(14)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(24)).show(ui, |ui| {
        ui.set_width(w - 48.0);
        ui.set_min_height((h - 48.0).max(280.0));
        ui.vertical_centered(|ui| {
            ui.add_space(26.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 64.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 32.0, PRIMARY_SOFT);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "⬇", FontId::proportional(28.0), PRIMARY);
            ui.add_space(10.0);
            ui.label(theme::bold("选择要导入的视频", 19.0, TEXT));
            ui.label(RichText::new("支持 MP4 / MOV / MKV / WebM 等常见格式；导入前会先生成预览缩略图和可直接播放的预览文件。").size(12.5).color(MUTED));
            ui.add_space(14.0);
            if theme::primary_button_sized(ui, "选择视频文件…", 190.0, 40.0).clicked() {
                let files = crate::import_ui::pick_video_files();
                if !files.is_empty() {
                    if imp.library_mode {
                        app.add_files_to_library(files, "video");
                        app.import = None;
                    } else {
                        imp.start_inspect(&files, &app.paths, &app.bus, ctx);
                    }
                } else if cfg!(windows) {
                    imp.error = Some("没有选择文件（或在文件选择器里取消了）。也可以在下方直接粘贴路径。".into());
                } else {
                    ui.ctx().copy_text(String::new());
                }
            }
            if imp.inspecting {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 150.0) * 0.5);
                    ui.spinner();
                    ui.label(RichText::new("正在读取视频信息并生成缩略图…").size(12.5).color(MUTED));
                });
            }
            ui.add_space(16.0);
            ui.label(RichText::new("也可以粘贴本地视频路径（每行一个）：").size(12.5).color(MUTED));
            ui.add_space(4.0);
            ScrollArea::vertical().id_salt("manual_paths_scroll").auto_shrink([false, false]).max_height(90.0).show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut imp.manual_paths)
                        .hint_text("D:\\Videos\\clip1.mp4")
                        .desired_rows(3)
                        .desired_width((w - 140.0).max(320.0)),
                );
            });
            ui.add_space(8.0);
            let paths: Vec<String> = imp
                .manual_paths
                .lines()
                .map(|l| l.trim().trim_matches('"').to_string())
                .filter(|l| !l.is_empty())
                .collect();
            ui.horizontal(|ui| {
                let bw = 150.0;
                ui.add_space((ui.available_width() - bw * 2.0 - 10.0).max(0.0) * 0.5);
                if theme::primary_button_sized(ui, "读取这些路径", 150.0, 36.0).clicked() {
                    if imp.library_mode {
                        if paths.is_empty() {
                            imp.error = Some("请先粘贴文件路径".into());
                        } else {
                            app.add_files_to_library(paths, "video");
                            app.import = None;
                        }
                    } else {
                        imp.start_inspect(&paths, &app.paths, &app.bus, ctx);
                    }
                }
                if theme::soft_button(ui, "清空路径").clicked() {
                    imp.manual_paths.clear();
                }
            });
            if let Some(e) = imp.error.clone() {
                ui.add_space(10.0);
                ui.colored_label(DANGER, RichText::new(e).size(12.5));
            }
        });
    });
}

fn draw_candidates_stage(ui: &mut Ui, imp: &mut ImportState, app: &mut StarVeilApp, frame: &eframe::Frame, ctx: &egui::Context, w: f32, h: f32) {
    // 用户点击左侧卡片切换时，延后到布局之后请求预览
    let mut switch_to: Option<usize> = None;
    let mut remove_index: Option<usize> = None;

    let body_h = (h - 58.0).max(320.0);
    ui.horizontal(|ui| {
        // 左列：候选列表
        let left_w = 300.0_f32.min(w * 0.34);
        ui.allocate_ui_with_layout(Vec2::new(left_w, body_h), Layout::top_down(Align::LEFT), |ui| {
            ui.horizontal(|ui| {
                let selectable: Vec<usize> = (0..imp.candidates.len()).filter(|i| imp.candidates.get(*i).map(|c| c.error.is_none()).unwrap_or(false)).collect();
                let all_selected = !selectable.is_empty() && selectable.iter().all(|i| imp.selected[*i]);
                let mut all = all_selected;
                if ui.checkbox(&mut all, if all_selected { "取消全选" } else { "全选" }).changed() {
                    for i in selectable {
                        imp.selected[i] = all;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{} 个视频", imp.candidates.len())).size(12.0).color(MUTED));
                });
            });
            ui.add_space(4.0);
            ScrollArea::vertical().id_salt("import_list_scroll").auto_shrink([false, false]).max_height(body_h - 34.0).show(ui, |ui| {
                for i in 0..imp.candidates.len() {
                    let c = imp.candidates[i].clone();
                    let is_active = imp.active == i;
                    let frame_bg = if is_active { PRIMARY_SOFT } else { SURFACE_SOFT };
                    let stroke = Stroke::new(if is_active { 1.5 } else { 1.0 }, if is_active { PRIMARY } else { BORDER });
                    Frame::new().fill(frame_bg).corner_radius(CornerRadius::same(10)).stroke(stroke).inner_margin(Margin::symmetric(8, 8)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (thumb_rect, thumb_resp) = ui.allocate_exact_size(Vec2::new(66.0, 40.0), if c.error.is_none() { Sense::click() } else { Sense::hover() });
                            if let Some(tex) = imp.texture_for(ctx, i) {
                                let p = ui.painter();
                                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                                p.rect_filled(thumb_rect, CornerRadius::same(6), Color32::from_rgb(18, 21, 28));
                                p.add(egui::Shape::image(tex.id(), fit_rect(tex.size_vec2(), thumb_rect), uv, Color32::WHITE));
                            } else {
                                let p = ui.painter();
                                p.rect_filled(thumb_rect, CornerRadius::same(6), Color32::from_rgb(226, 234, 248));
                                p.text(thumb_rect.center(), Align2::CENTER_CENTER, if c.error.is_some() { "!" } else { "▶" }, FontId::proportional(15.0), if c.error.is_some() { DANGER } else { Color32::from_rgb(74, 120, 210) });
                            }
                            ui.add_space(2.0);
                            ui.vertical(|ui| {
                                ui.set_width((left_w - 66.0 - 62.0 - 24.0).max(70.0));
                                if c.error.is_some() {
                                    ui.add(egui::Label::new(RichText::new(theme::truncate(&c.name, 18)).size(12.5).color(TEXT)).wrap());
                                    ui.add(egui::Label::new(RichText::new("无法读取，可移除").size(10.5).color(DANGER)).wrap());
                                } else {
                                    let name_resp = ui.add(egui::Label::new(RichText::new(theme::truncate(&c.name, 18)).size(12.5).color(TEXT)).sense(Sense::click()));
                                    let meta = format!("{}×{} · {}", c.width, c.height, format_time(c.duration));
                                    let meta_resp = ui.add(egui::Label::new(RichText::new(meta).size(10.5).color(MUTED)).sense(Sense::click()));
                                    if name_resp.clicked() || meta_resp.clicked() || thumb_resp.clicked() {
                                        switch_to = Some(i);
                                    }
                                }
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if c.error.is_some() {
                                    if ui.add(egui::Button::new(RichText::new("×").color(DANGER)).frame(false)).clicked() {
                                        remove_index = Some(i);
                                    }
                                } else {
                                    ui.checkbox(&mut imp.selected[i], "");
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(12.0);

        // 右列：预览 + 信息
        ui.allocate_ui_with_layout(Vec2::new((w - left_w - 36.0).max(300.0), body_h), Layout::top_down(Align::LEFT), |ui| {
            let cand = imp.candidates.get(imp.active).cloned();
            let Some(c) = cand else {
                ui.label(RichText::new("选择左侧视频查看预览").color(MUTED));
                return;
            };
            let pw = ui.available_width();
            let ph = ((pw * 9.0 / 16.0).min(body_h - 150.0)).max(180.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(pw, ph), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(12), Color32::from_rgb(12, 14, 19));
            let inner = rect.shrink(2.0);
            if let Some(proxy) = imp.preview_proxy.clone() {
                let dur = c.duration.max(0.01);
                if imp.playing {
                    let now = Instant::now();
                    let dt = now.duration_since(imp.last_tick).as_secs_f64();
                    imp.last_tick = now;
                    imp.time += dt;
                    if imp.time >= dur {
                        imp.time = 0.0;
                    }
                    ctx.request_repaint_after(Duration::from_millis(16));
                } else {
                    imp.last_tick = Instant::now();
                }
                let proj = fake_project(&c);
                let paths = vec![proxy];
                let scale = (inner.width() / 16.0).max(1.0);
                let _ = scale;
                imp.preview.show(ui, frame, inner, &proj, &paths, imp.time, imp.playing);
                if let Some(err) = imp.preview.error.clone() {
                    ui.painter_at(inner).text(inner.center(), Align2::CENTER_CENTER, err, FontId::proportional(13.0), Color32::from_rgb(230, 120, 120));
                }
            } else {
                let painter = ui.painter_at(inner);
                if imp.preview_loading {
                    painter.text(inner.center() - Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, "正在生成预览…", FontId::proportional(15.0), Color32::from_rgb(180, 190, 210));
                    painter.text(inner.center() + Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, "首次打开会生成 720p 代理，之后秒开", FontId::proportional(12.0), Color32::from_rgb(120, 130, 150));
                } else if let Some(e) = imp.preview_error.clone() {
                    painter.text(inner.center(), Align2::CENTER_CENTER, format!("无法预览：{e}"), FontId::proportional(13.0), Color32::from_rgb(230, 120, 120));
                } else {
                    painter.text(inner.center(), Align2::CENTER_CENTER, "点击左侧视频加载预览", FontId::proportional(13.0), Color32::from_rgb(130, 140, 160));
                }
            }
            // 预览区右下角时间
            if c.error.is_none() {
                let badge = format!("{} / {}", format_time(imp.time), format_time(c.duration));
                let galley = ui.painter().layout_no_wrap(badge, FontId::proportional(11.0), Color32::WHITE);
                let br = Rect::from_center_size(rect.right_bottom() - Vec2::new(46.0, 14.0), galley.size() + Vec2::new(12.0, 4.0));
                ui.painter().rect_filled(br, CornerRadius::same(6), Color32::from_black_alpha(150));
                ui.painter().galley(br.center() - galley.size() * 0.5, galley, Color32::WHITE);
            }
            ui.add_space(8.0);
            // 播放控制
            ui.horizontal(|ui| {
                let ready = imp.preview_proxy.is_some() && c.error.is_none();
                ui.add_enabled_ui(ready, |ui| {
                    let label = if imp.playing { "⏸ 暂停" } else { "▶ 播放" };
                    if theme::primary_button_sized(ui, label, 92.0, 30.0).clicked() {
                        imp.playing = !imp.playing;
                        imp.last_tick = Instant::now();
                    }
                });
                ui.add_space(4.0);
                if theme::soft_button(ui, "回到开头").clicked() {
                    imp.time = 0.0;
                    imp.last_tick = Instant::now();
                }
                ui.add_space(8.0);
                let dur = c.duration.max(0.01) as f32;
                let mut t = imp.time as f32;
                ui.spacing_mut().slider_width = (ui.available_width() - 12.0).max(120.0);
                let slider = egui::Slider::new(&mut t, 0.0..=dur).show_value(false);
                if ui.add_enabled(ready, slider).changed() {
                    imp.time = t as f64;
                    imp.last_tick = Instant::now();
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(theme::bold(&theme::truncate(&c.name, 46), 14.0, TEXT));
            });
            let info = if let Some(e) = &c.error {
                format!("无法读取：{e}")
            } else {
                format!(
                    "{}×{} · {:.2} fps · {} · {}",
                    c.width,
                    c.height,
                    if c.fps > 0.5 { c.fps } else { 30.0 },
                    format_time(c.duration),
                    if c.has_audio { "含原声" } else { "无原声" }
                )
            };
            ui.label(RichText::new(info).size(12.5).color(if c.error.is_some() { DANGER } else { MUTED }));
            ui.label(RichText::new(format!("源文件：{}", c.path)).size(11.0).color(FAINT));
            let _ = (remove_index, &c);
        });
    });

    if let Some(i) = switch_to {
        if i != imp.active {
            imp.active = i;
            imp.preview_proxy = None;
            imp.preview_loading = false;
            imp.preview_error = None;
            imp.playing = false;
            imp.time = 0.0;
            imp.preview_token += 1; // 作废进行中的旧请求
            imp.preview.hide(frame);
            start_preview_for_active(imp, &app.paths, &app.bus, ctx);
        }
    }
    if let Some(i) = remove_index {
        if i < imp.candidates.len() {
            imp.candidates.remove(i);
            imp.selected.remove(i);
            if imp.active >= imp.candidates.len() {
                imp.active = imp.candidates.len().saturating_sub(1);
            }
            imp.preview_token += 1;
            imp.preview_proxy = None;
            imp.preview_loading = false;
            imp.preview_error = None;
            imp.playing = false;
            imp.time = 0.0;
            imp.preview.hide(frame);
            if !imp.candidates.is_empty() {
                start_preview_for_active(imp, &app.paths, &app.bus, ctx);
            }
        }
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if let Some(e) = imp.error.clone() {
            ui.label(RichText::new(e).size(12.5).color(DANGER));
        } else if imp.library_mode {
            ui.label(RichText::new("确认后会复制到素材库，之后可随时开工程或配乐。").size(12.0).color(MUTED));
        } else if imp.append_to_editor {
            ui.label(RichText::new("新视频会按顺序接在当前工程时间线末尾。").size(12.0).color(MUTED));
        } else {
            ui.label(RichText::new("多选的视频会按列表顺序接成一个工程，打开后就是完整成片。").size(12.0).color(MUTED));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let count = imp.candidates.iter().zip(imp.selected.iter()).filter(|(c, s)| **s && c.error.is_none()).count();
            let label = if imp.library_mode { format!("加入素材库（{count}）") } else if imp.append_to_editor { format!("导入并接到末尾（{count}）") } else { format!("导入并创建工程（{count}）") };
            ui.add_enabled_ui(count > 0, |ui| {
                if theme::primary_button(ui, &label).clicked() {
                    if imp.library_mode {
                        let files: Vec<String> = imp.candidates.iter().zip(imp.selected.iter()).filter(|(c, s)| **s && c.error.is_none()).map(|(c, _)| c.path.clone()).collect();
                        app.add_files_to_library(files, "video");
                        app.import = None;
                    } else {
                        imp.start_import(app, ctx);
                    }
                }
            });
            ui.add_space(6.0);
            if theme::secondary_button(ui, "重新选择").clicked() {
                imp.candidates.clear();
                imp.selected.clear();
                imp.preview_token += 1;
                imp.preview_proxy = None;
                imp.preview.hide(frame);
            }
        });
    });
}

fn start_preview_for_active(imp: &mut ImportState, paths: &AppPaths, bus: &Bus, ctx: &egui::Context) {
    imp.request_preview(paths, bus, ctx);
}

fn fit_rect(tex_size: Vec2, dst: Rect) -> Rect {
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 {
        return dst;
    }
    let scale = (dst.width() / tex_size.x).min(dst.height() / tex_size.y);
    let size = tex_size * scale;
    Rect::from_center_size(dst.center(), size)
}
