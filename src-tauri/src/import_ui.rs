//! 导入弹窗：选择视频 → 左侧列表 + 右侧原生预览 → 顺序导入。

use crate::app::StarVeilApp;
use crate::bus::{AppEvent, Bus};
use crate::model::*;
use crate::paths::AppPaths;
use crate::preview::PreviewController;
use crate::services::{self, ImportVideoCandidate};
use crate::icons;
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
            ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(120));
            if resp.clicked() {
                backdrop_clicked = true;
            }
        });

    let modal_w = (screen.width() - 64.0).min(904.0);
    let modal_h = (screen.height() - 64.0).min(616.0);
    egui::Area::new(egui::Id::new("import_modal"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(modal_w, modal_h), Sense::hover());
            theme::soft_shadow(ui.painter(), rect, 22, 64);
            ui.painter().rect(rect, CornerRadius::same(22), Color32::from_rgb(250, 251, 253), Stroke::new(1.0, BORDER_STRONG), egui::StrokeKind::Inside);

            let title = if imp.library_mode { "导入素材到素材库" } else { "选择要导入的视频" };
            let desc = if imp.library_mode {
                "先预览画面，再勾选要收进素材库的视频；原文件不会被改动。"
            } else if imp.append_to_editor {
                "先预览画面，再勾选要接到当前工程的视频；确认后会按列表顺序接在时间线末尾。"
            } else {
                "先预览画面，再勾选要加入工程的视频；确认后会按列表顺序接在时间线末尾。"
            };
            ui.painter().text(rect.min + Vec2::new(26.0, 16.0), Align2::LEFT_TOP, title, theme::bold_font(19.0), TEXT);
            ui.painter().text(rect.min + Vec2::new(26.0, 48.0), Align2::LEFT_TOP, desc, FontId::proportional(11.5), MUTED);
            let close_rect = Rect::from_min_size(egui::pos2(rect.right() - 26.0 - 32.0, rect.top() + 16.0), Vec2::splat(32.0));
            let close_resp = ui.interact(close_rect, ui.id().with("import_close"), Sense::click());
            ui.painter().circle_filled(close_rect.center(), 16.0, if close_resp.hovered() { Color32::from_rgb(226, 230, 238) } else { Color32::from_rgb(236, 238, 243) });
            icons::close(ui.painter(), Rect::from_center_size(close_rect.center(), Vec2::splat(14.0)), TEXT2);
            if close_resp.clicked() {
                close = true;
            }

            let body_rect = Rect::from_min_max(egui::pos2(rect.left() + 24.0, rect.top() + 76.0), egui::pos2(rect.right() - 24.0, rect.bottom() - 62.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect).layout(Layout::top_down(Align::Min)), |ui| {
                if imp.candidates.is_empty() {
                    draw_pick_stage(ui, &mut imp, app, ctx, body_rect.width(), body_rect.height());
                } else {
                    draw_candidates_stage(ui, &mut imp, app, frame, ctx, body_rect.width(), body_rect.height());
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
                Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(16)).inner_margin(Margin::symmetric(26, 20)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("正在导入视频并写入工程…").size(13.5).color(TEXT));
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
    Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(18)).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(24)).show(ui, |ui| {
        ui.set_width(w - 48.0);
        ui.set_min_height((h - 48.0).max(280.0));
        ui.vertical_centered(|ui| {
            ui.add_space(13.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(60.0, 60.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(18), PRIMARY_SOFT);
            icons::upload(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(26.0)), PRIMARY);
            ui.add_space(9.0);
            ui.label(theme::bold("选择要导入的视频", 18.0, TEXT));
            ui.label(RichText::new("支持 MP4 / MOV / MKV / WebM 等常见格式；导入前会先生成预览缩略图和可直接播放的预览文件。").size(11.5).color(MUTED));
            ui.add_space(11.0);
            if theme::action_pill(ui, "选择视频文件…", Some(icons::upload), Some(190.0), 40.0, PillKind::Primary).clicked() {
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
                    ui.add_space((ui.available_width() - 180.0) * 0.5);
                    ui.spinner();
                    ui.label(RichText::new("正在读取视频信息并生成缩略图…").size(11.5).color(MUTED));
                });
            }
            ui.add_space(10.0);
            ui.label(RichText::new("也可以粘贴本地视频路径（每行一个）：").size(11.5).color(MUTED));
            ui.add_space(4.0);
            ScrollArea::vertical().id_salt("manual_paths_scroll").auto_shrink([false, false]).max_height(84.0).show(ui, |ui| {
                Frame::new().fill(Color32::from_rgb(247, 248, 251)).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(8)).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut imp.manual_paths)
                            .frame(egui::Frame::new().fill(Color32::TRANSPARENT))
                            .hint_text("D:\\Videos\\clip1.mp4")
                            .desired_rows(3)
                            .font(FontId::monospace(11.5))
                            .desired_width((w - 180.0).max(320.0)),
                    );
                });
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
                if theme::action_pill(ui, "读取这些路径", None, Some(150.0), 34.0, PillKind::Primary).clicked() {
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
                if theme::action_pill(ui, "清空路径", None, Some(100.0), 34.0, PillKind::Ghost).clicked() {
                    imp.manual_paths.clear();
                }
            });
            if let Some(e) = imp.error.clone() {
                ui.add_space(8.0);
                ui.colored_label(DANGER, RichText::new(e).size(11.5));
            }
        });
    });
}

fn blue_check(ui: &mut Ui, checked: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
    let center = rect.center();
    let r = Rect::from_center_size(center, Vec2::splat(15.0));
    if *checked {
        ui.painter().rect_filled(r, CornerRadius::same(4), PRIMARY);
        icons::check(ui.painter(), Rect::from_center_size(center, Vec2::splat(11.0)), Color32::WHITE);
    } else {
        ui.painter().rect(r, CornerRadius::same(4), SURFACE, Stroke::new(1.2, Color32::from_rgb(184, 190, 202)), egui::StrokeKind::Inside);
    }
    if resp.clicked() {
        *checked = !*checked;
        true
    } else {
        false
    }
}

fn draw_candidates_stage(ui: &mut Ui, imp: &mut ImportState, app: &mut StarVeilApp, frame: &eframe::Frame, ctx: &egui::Context, w: f32, h: f32) {
    let mut switch_to: Option<usize> = None;
    let mut remove_index: Option<usize> = None;

    // 列表卡片
    let left_w = 306.0_f32.min(w * 0.36);
    let right_w = (w - left_w - 16.0).max(300.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        // ===== 左：候选列表 =====
        let (card_rect, _) = ui.allocate_exact_size(Vec2::new(left_w, h), Sense::hover());
        ui.painter().rect(card_rect, CornerRadius::same(16), SURFACE, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
        let inner = card_rect.shrink(12.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)), |ui| {
            ui.set_width(inner.width());
            ui.horizontal(|ui| {
                let selectable: Vec<usize> = (0..imp.candidates.len()).filter(|i| imp.candidates.get(*i).map(|c| c.error.is_none()).unwrap_or(false)).collect();
                let all_selected = !selectable.is_empty() && selectable.iter().all(|i| imp.selected[*i]);
                ui.label(theme::bold(&format!("已选 {}/{} 个", selectable.iter().filter(|i| imp.selected[**i]).count(), imp.candidates.len()), 12.5, TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new(if all_selected { "取消全选" } else { "全选" }).size(11.5).color(PRIMARY_DARK)).frame(false)).clicked() {
                        for i in selectable.clone() {
                            imp.selected[i] = !all_selected;
                        }
                    }
                });
            });
            ui.add_space(6.0);
            ScrollArea::vertical().id_salt("import_list_scroll").auto_shrink([false, false]).max_height((h - 52.0).max(160.0)).show(ui, |ui| {
                for i in 0..imp.candidates.len() {
                    let c = imp.candidates[i].clone();
                    let is_active = imp.active == i;
                    let sel = imp.selected[i];
                    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
                    let bg = if is_active { Color32::from_rgb(246, 250, 255) } else { SURFACE };
                    let bd = if is_active { Color32::from_rgba_unmultiplied(46, 107, 255, 110) } else { BORDER };
                    ui.painter().rect(row, CornerRadius::same(12), bg, Stroke::new(1.0, bd), egui::StrokeKind::Inside);
                    let cb_rect = Rect::from_center_size(row.left_center() + Vec2::new(16.0, 0.0), Vec2::splat(24.0));
                    let cb_resp = ui.interact(cb_rect, ui.id().with(("imp_cb", i)), Sense::click());
                    if c.error.is_none() {
                        let cr = Rect::from_center_size(cb_rect.center(), Vec2::splat(15.0));
                        if sel {
                            ui.painter().rect_filled(cr, CornerRadius::same(4), PRIMARY);
                            icons::check(ui.painter(), Rect::from_center_size(cr.center(), Vec2::splat(11.0)), Color32::WHITE);
                        } else {
                            ui.painter().rect(cr, CornerRadius::same(4), SURFACE, Stroke::new(1.2, Color32::from_rgb(184, 190, 202)), egui::StrokeKind::Inside);
                        }
                    } else {
                        icons::close(ui.painter(), Rect::from_center_size(cb_rect.center(), Vec2::splat(12.0)), DANGER);
                    }
                    let thumb_rect = Rect::from_min_size(row.min + Vec2::new(36.0, 10.0), Vec2::new(74.0, 44.0));
                    if let Some(tex) = imp.texture_for(ctx, i).cloned() {
                        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                        ui.painter().rect_filled(thumb_rect, CornerRadius::same(7), Color32::from_rgb(18, 21, 28));
                        ui.painter().with_clip_rect(thumb_rect).add(egui::Shape::image(tex.id(), fit_rect(tex.size_vec2(), thumb_rect), uv, Color32::WHITE));
                    } else {
                        ui.painter().rect_filled(thumb_rect, CornerRadius::same(7), Color32::from_rgb(226, 234, 248));
                        ui.painter().text(thumb_rect.center(), Align2::CENTER_CENTER, if c.error.is_some() { "!" } else { "▶" }, FontId::proportional(14.0), if c.error.is_some() { DANGER } else { Color32::from_rgb(74, 120, 210) });
                    }
                    let text_x = row.left() + 120.0;
                    let max_w = (row.right() - 10.0 - text_x).max(60.0);
                    let name = truncate_to_width(ui, &c.name, max_w, 12.5);
                    ui.painter().text(egui::pos2(text_x, row.center().y - 11.0), Align2::LEFT_CENTER, name, theme::bold_font(12.5), TEXT);
                    let meta = if c.error.is_some() { "无法读取，可移除".to_string() } else { format!("{} · {}×{} · {} fps", format_time(c.duration), c.width, c.height, if c.fps > 0.5 { c.fps.round() as i32 } else { 30 }) };
                    ui.painter().text(egui::pos2(text_x, row.center().y + 11.0), Align2::LEFT_CENTER, theme::truncate(&meta, 28), FontId::proportional(10.5), if c.error.is_some() { DANGER } else { MUTED });
                    let row_resp = ui.interact(row, ui.id().with(("imp_row", i)), Sense::click());
                    if cb_resp.clicked() && c.error.is_none() {
                        imp.selected[i] = !imp.selected[i];
                    } else if row_resp.clicked() {
                        if c.error.is_some() {
                            // 移除坏文件
                        } else {
                            switch_to = Some(i);
                        }
                    }
                    ui.add_space(5.0);
                }
            });
        });

        // ===== 右：预览卡片 =====
        let (card_rect, _) = ui.allocate_exact_size(Vec2::new(right_w, h), Sense::hover());
        ui.painter().rect(card_rect, CornerRadius::same(16), SURFACE, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
        let inner = card_rect.shrink(12.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)), |ui| {
            ui.set_width(inner.width());
            let cand = imp.candidates.get(imp.active).cloned();
            let Some(c) = cand else {
                ui.label(RichText::new("选择左侧视频查看预览").color(MUTED));
                return;
            };
            // 顶部文件信息
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(theme::bold(&theme::truncate(&c.name, 36), 13.5, TEXT)).wrap());
                    let info = if let Some(e) = &c.error {
                        format!("无法读取：{e}")
                    } else {
                        format!("{}×{} · {:.2} fps · {}", c.width, c.height, if c.fps > 0.5 { c.fps } else { 30.0 }, format_time(c.duration))
                    };
                    ui.label(RichText::new(info).size(10.5).color(if c.error.is_some() { DANGER } else { MUTED }));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if c.has_audio {
                        theme::chip(ui, "含原声", PRIMARY_DARK, PRIMARY_SOFT);
                    } else {
                        theme::chip(ui, "无原声", MUTED, Color32::from_rgb(241, 243, 247));
                    }
                });
            });
            ui.add_space(8.0);
            let pw = ui.available_width();
            let ph = (pw * 9.0 / 16.0).min(h - 138.0).max(150.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(pw, ph), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(12), Color32::from_rgb(12, 14, 19));
            let inner_prev = rect.shrink(1.0);
            if let Some(proxy) = imp.preview_proxy.clone() {
                let dur = c.duration.max(0.01);
                if imp.playing {
                    let now = Instant::now();
                    let dt = now.duration_since(imp.last_tick).as_secs_f64();
                    imp.last_tick = now;
                    imp.time += dt;
                    if imp.time >= dur { imp.time = 0.0; }
                    ctx.request_repaint_after(Duration::from_millis(16));
                } else {
                    imp.last_tick = Instant::now();
                }
                let proj = fake_project(&c);
                let paths = vec![proxy];
                imp.preview.show(ui, frame, inner_prev, &proj, &paths, imp.time, imp.playing);
                if let Some(err) = imp.preview.error.clone() {
                    ui.painter_at(inner_prev).text(inner_prev.center(), Align2::CENTER_CENTER, err, FontId::proportional(13.0), Color32::from_rgb(230, 120, 120));
                }
            } else {
                let painter = ui.painter_at(inner_prev);
                if imp.preview_loading {
                    painter.text(inner_prev.center() - Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, "正在生成预览…", FontId::proportional(14.0), Color32::from_rgb(180, 190, 210));
                    painter.text(inner_prev.center() + Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, "首次打开会生成 720p 代理，之后秒开", FontId::proportional(11.5), Color32::from_rgb(120, 130, 150));
                } else if let Some(e) = imp.preview_error.clone() {
                    painter.text(inner_prev.center(), Align2::CENTER_CENTER, format!("无法预览：{e}"), FontId::proportional(13.0), Color32::from_rgb(230, 120, 120));
                } else {
                    painter.text(inner_prev.center(), Align2::CENTER_CENTER, "点击左侧视频加载预览", FontId::proportional(13.0), Color32::from_rgb(130, 140, 160));
                }
            }
            if c.error.is_none() {
                let badge = format!("{} / {}", format_time(imp.time), format_time(c.duration));
                let galley = ui.painter().layout_no_wrap(badge, FontId::proportional(10.5), Color32::WHITE);
                let br = Rect::from_center_size(rect.right_bottom() - Vec2::new(44.0, 14.0), galley.size() + Vec2::new(12.0, 4.0));
                ui.painter().rect_filled(br, CornerRadius::same(6), Color32::from_black_alpha(150));
                ui.painter().galley(br.center() - galley.size() * 0.5, galley, Color32::WHITE);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let ready = imp.preview_proxy.is_some() && c.error.is_none();
                let label = if imp.playing { "暂停" } else { "播放" };
                ui.add_enabled_ui(ready, |ui| {
                    if theme::action_pill(ui, label, Some(if imp.playing { icons::pause } else { icons::play }), Some(76.0), 30.0, PillKind::Primary).clicked() {
                        imp.playing = !imp.playing;
                        imp.last_tick = Instant::now();
                    }
                });
                ui.add_space(4.0);
                if ui.add_enabled(ready, egui::Button::new(RichText::new("回到开头").size(11.5).color(PRIMARY_DARK)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).clicked() {
                    imp.time = 0.0;
                    imp.last_tick = Instant::now();
                }
                let dur = c.duration.max(0.01) as f32;
                let mut t = imp.time as f32;
                ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(80.0);
                let slider = egui::Slider::new(&mut t, 0.0..=dur).show_value(false);
                if ui.add_enabled(ready, slider).changed() {
                    imp.time = t as f64;
                    imp.last_tick = Instant::now();
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new(theme::truncate(&format!("源文件：{}", c.path), 72)).size(10.5).color(FAINT));
            if c.error.is_some() {
                ui.add_space(4.0);
                if ui.add(egui::Button::new(RichText::new("移除这个文件").size(11.5).color(DANGER)).frame(false)).clicked() {
                    remove_index = Some(imp.active);
                }
            }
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
            imp.preview_token += 1;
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
    ui.horizontal(|ui| {
        let count = imp.candidates.iter().zip(imp.selected.iter()).filter(|(c, s)| **s && c.error.is_none()).count();
        if let Some(e) = imp.error.clone() {
            ui.label(RichText::new(e).size(11.5).color(DANGER));
        } else if imp.library_mode {
            ui.label(RichText::new(format!("将加入素材库 {} 个视频，原文件不会被改动。", count)).size(11.0).color(MUTED));
        } else if imp.append_to_editor {
            ui.label(RichText::new(format!("将导入 {} 个视频，按列表顺序接在当前时间线末尾。", count)).size(11.0).color(MUTED));
        } else {
            ui.label(RichText::new(format!("将导入 {} 个视频，顺序与列表一致，打开后就是完整成片。", count)).size(11.0).color(MUTED));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = if imp.library_mode { format!("导入所选 ({count})") } else { format!("导入所选 ({count})") };
            ui.add_enabled_ui(count > 0, |ui| {
                if theme::action_pill(ui, &label, None, Some(108.0), 34.0, PillKind::Primary).clicked() {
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
            if theme::action_pill(ui, "取消", None, Some(68.0), 34.0, PillKind::Ghost).clicked() {
                if imp.candidates.is_empty() {
                    app.import = None;
                } else {
                    imp.candidates.clear();
                    imp.selected.clear();
                    imp.preview_token += 1;
                    imp.preview_proxy = None;
                    imp.preview.hide(frame);
                }
            }
        });
    });
}

fn truncate_to_width(ui: &Ui, text: &str, max_w: f32, size: f32) -> String {
    let font = theme::bold_font(size);
    if ui.painter().layout_no_wrap(text.to_string(), font.clone(), TEXT).size().x <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut test = out.clone();
        test.push(ch);
        test.push('…');
        if ui.painter().layout_no_wrap(test.clone(), font.clone(), TEXT).size().x > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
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
