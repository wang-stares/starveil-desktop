//! 星幕原生客户端：主窗口、首页、导入、录制、素材库、设置与全局状态。

use crate::autostart;
use crate::bus::{AppEvent, Bus};
use crate::editor::EditorState;
use crate::ffmpeg;
use crate::library::{self, LibraryItem};
use crate::model::*;
use crate::paths::{self, AppPaths};
use crate::recorder;
use crate::services;
use crate::settings::AppSettings;
use crate::theme::{self, *};
use crate::app_pages::UpdateUi;
use crate::import_ui::ImportState;
use crate::record_ui::{self, RecordPhase, RecordState};
use crate::timeline::timeline_duration;
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const APP_TITLE: &str = "星幕 StarVeil";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Record,
    Library,
    Settings,
}

#[derive(Clone)]
pub struct Toast {
    pub text: String,
    pub ok: bool,
    pub born: Instant,
}

pub struct StarVeilApp {
    pub paths: AppPaths,
    pub settings: AppSettings,
    pub screen: Screen,
    pub bus: Bus,
    pub projects: Vec<Project>,
    pub editor: Option<EditorState>,
    pub import: Option<ImportState>,
    pub record: RecordState,
    pub library_items: Vec<LibraryItem>,
    pub library_loading: bool,
    pub library_scanned: bool,
    pub library_sort: String,
    pub library_filter: String,
    pub update: UpdateUi,
    pub toast: Option<Toast>,
    pub posters: HashMap<String, PathBuf>,
    pub poster_textures: HashMap<String, egui::TextureHandle>,
    pub pending_delete: Option<String>,
    pub ffmpeg_ok: bool,
    pub ffmpeg_version: String,
    pub home_query: String,
    pub home_sort: String,
    pub first_frame: bool,
    pub window_icon_done: bool,
    pub scan_candidates: Option<Vec<library::ScanCandidate>>,
    pub scan_busy: bool,
    pub pending_install: Option<String>,
    pub quitting: bool,
    pub tray: Option<crate::tray_native::TrayHandle>,
    pub announcement_open: bool,
    pub egui_ctx: egui::Context,
}

pub fn run() {
    let paths = AppPaths::discover();
    let start_hidden = std::env::args().any(|a| a == "--hidden");
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_app_id("cn.wangstares.starveil")
            .with_inner_size([1320.0, 840.0])
            .with_min_inner_size([1100.0, 700.0])
            .with_visible(!start_hidden)
            .with_icon(app_icon()),
        ..Default::default()
    };
    let p = paths.clone();
    let _ = eframe::run_native(
        APP_TITLE,
        native_options,
        Box::new(move |cc| {
            theme::setup(&cc.egui_ctx);
            Ok(Box::new(StarVeilApp::new(p, cc.egui_ctx.clone())))
        }),
    );
}

fn app_icon() -> egui::IconData {
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let fx = x as f32 - 31.5;
            let fy = y as f32 - 31.5;
            // 圆角方形
            let r = 14.0;
            let qx = fx.abs() - (31.0 - r);
            let qy = fy.abs() - (31.0 - r);
            let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            // 四角星
            let star = (fx.abs() * fy.abs()).sqrt() / 22.0;
            let sx = fx.abs();
            let sy = fy.abs();
            let star_d = if sx + sy < 1e-3 { 0.0 } else { (sx.powf(0.62) + sy.powf(0.62)).powf(1.0 / 0.62) - 13.5 };
            let is_star = (0.6 - star_d).clamp(0.0, 1.0);
            let _ = star;
            let base = [52.0, 130.0, 255.0];
            let c = [
                base[0] * (1.0 - is_star) + 255.0 * is_star,
                base[1] * (1.0 - is_star) + 255.0 * is_star,
                base[2] * (1.0 - is_star) + 255.0 * is_star,
            ];
            let i = (y * n + x) * 4;
            rgba[i] = c[0] as u8;
            rgba[i + 1] = c[1] as u8;
            rgba[i + 2] = c[2] as u8;
            rgba[i + 3] = (cov * 255.0) as u8;
        }
    }
    egui::IconData { rgba, width: n as u32, height: n as u32 }
}

impl StarVeilApp {
    pub fn new(paths: AppPaths, egui_ctx: egui::Context) -> Self {
        let first_run = !paths.data_dir.join("settings.json").exists();
        let mut settings = AppSettings::load(&paths);
        if first_run {
            let _ = autostart::set_autostart(settings.autostart);
            settings.save(&paths);
        }
        let status = ffmpeg::ffmpeg_status(&paths);
        let announcement_open = settings.last_seen_version != APP_VERSION && crate::announcements::current_release().is_some();
        let mut app = Self {
            paths,
            settings,
            screen: Screen::Home,
            bus: Bus::new(),
            projects: Vec::new(),
            editor: None,
            import: None,
            record: RecordState::new(),
            library_items: Vec::new(),
            library_loading: false,
            library_scanned: false,
            library_sort: "recent".into(),
            library_filter: "all".into(),
            update: UpdateUi::new(),
            toast: None,
            posters: HashMap::new(),
            poster_textures: HashMap::new(),
            pending_delete: None,
            ffmpeg_ok: status.ok,
            ffmpeg_version: status.version,
            home_query: String::new(),
            home_sort: "recent".into(),
            first_frame: true,
            window_icon_done: false,
            scan_candidates: None,
            scan_busy: false,
            pending_install: None,
            quitting: false,
            tray: None,
            announcement_open,
            egui_ctx,
        };
        let icon = app_icon();
        app.tray = crate::tray_native::init(app.egui_ctx.clone(), icon.rgba, icon.width, icon.height);
        app.reload_projects();
        app.refresh_library();
        if app.settings.auto_update {
            app.check_update_now();
        }
        app
    }

    pub fn toast(&mut self, text: impl Into<String>, ok: bool) {
        self.toast = Some(Toast { text: text.into(), ok, born: Instant::now() });
    }

    pub fn reload_projects(&mut self) {
        self.projects = services::list_projects(&self.paths).unwrap_or_default();
        self.request_posters();
    }

    fn request_posters(&mut self) {
        let paths = self.paths.clone();
        let bus = self.bus.clone();
        let projects = self.projects.clone();
        std::thread::spawn(move || {
            for p in projects {
                if p.asset.width > 0 && p.asset.height > 0 {
                    let r = services::asset_poster(&paths, &p.id, 0).ok().map(PathBuf::from);
                    bus.push(AppEvent::PosterReady { project_id: p.id, path: r });
                }
            }
        });
    }

    pub fn refresh_library(&mut self) {
        let paths = self.paths.clone();
        let bus = self.bus.clone();
        self.library_loading = true;
        self.library_scanned = true;
        std::thread::spawn(move || {
            let res = library::list_library(&paths);
            bus.push(AppEvent::LibraryLoaded(res));
        });
    }

    pub fn open_editor(&mut self, project: Project) {
        let mut ed = EditorState::new(project, self.paths.clone(), self.bus.clone(), self.settings.clone());
        ed.start_preview_prep();
        self.editor = Some(ed);
        self.import = None;
    }

    pub fn open_project_by_id(&mut self, id: &str) {
        match paths::read_project_from_dir(&self.paths.project_dir(id)) {
            Ok(p) => self.open_editor(p),
            Err(e) => self.toast(format!("无法打开工程：{e}"), false),
        }
    }

    fn handle_bus(&mut self, ctx: &egui::Context) {
        let events = self.bus.drain();
        for ev in events {
            match ev {
                AppEvent::ProjectPreviews { .. }
                | AppEvent::ThumbsReady { .. }
                | AppEvent::BgImageSelected { .. }
                | AppEvent::MusicSelected { .. }
                | AppEvent::ExportProgress { .. }
                | AppEvent::ExportDone { .. } => {
                    if let Some(ed) = self.editor.as_mut() {
                        let consumed = ed.handle_event(&ev);
                        if consumed {
                            continue;
                        }
                    }
                    self.handle_app_event(ev, ctx);
                }
                other => self.handle_app_event(other, ctx),
            }
        }
    }

    fn handle_app_event(&mut self, ev: AppEvent, ctx: &egui::Context) {
        match ev {
            AppEvent::PosterReady { project_id, path } => {
                if let Some(p) = path {
                    self.posters.insert(project_id, p);
                }
            }
            AppEvent::ImportInspect { token, candidates, error } => {
                let mut start_preview = false;
                if let Some(imp) = self.import.as_mut() {
                    if imp.token == token {
                        imp.inspecting = false;
                        if let Some(e) = error {
                            imp.error = Some(e);
                        } else {
                            imp.select_first();
                            imp.set_candidates(candidates);
                            start_preview = true;
                        }
                    }
                }
                if start_preview {
                    let paths = self.paths.clone();
                    let bus = self.bus.clone();
                    if let Some(imp) = self.import.as_mut() {
                        imp.request_preview(&paths, &bus, ctx);
                    }
                }
            }
            AppEvent::ImportDone { token, result } => {
                let mut close = false;
                if let Some(imp) = self.import.as_ref() {
                    if imp.import_token == token {
                        close = true;
                    }
                }
                if close {
                    if let Some(mut imp) = self.import.take() {
                        imp.preview.hide_now();
                    }
                    match result {
                        Ok((Some(project), _)) => {
                            self.reload_projects();
                            self.open_editor(project);
                            self.toast("导入完成，已打开工程", true);
                        }
                        Ok((None, assets)) => {
                            let n = assets.len();
                            if let Some(ed) = self.editor.as_mut() {
                                ed.append_assets(assets);
                            }
                            self.toast(format!("已导入 {n} 段视频并接到时间线末尾"), true);
                        }
                        Err(e) => self.toast(format!("导入失败：{e}"), false),
                    }
                }
            }
            AppEvent::ImportPreview { token, source, result } => {
                if let Some(imp) = self.import.as_mut() {
                    if imp.preview_token == token && imp.active_path() == Some(source.as_str()) {
                        imp.preview_loading = false;
                        match result {
                            Ok(p) => {
                                imp.preview_proxy = Some(p);
                                imp.preview_error = None;
                                imp.time = 0.0;
                                imp.playing = true;
                                imp.last_tick = Instant::now();
                            }
                            Err(e) => {
                                imp.preview_proxy = None;
                                imp.preview_error = Some(e);
                            }
                        }
                    }
                }
            }
            AppEvent::LibraryLoaded(res) => {
                self.library_loading = false;
                match res {
                    Ok(items) => self.library_items = items,
                    Err(e) => self.toast(format!("读取素材库失败：{e}"), false),
                }
            }
            AppEvent::UpdateChecked(res) => {
                self.update.checking = false;
                match res {
                    Ok(info) => {
                        let auto = self.settings.auto_update && info.available && info.asset.is_some()
                            && info.downloaded_path.is_none() && !self.update.downloading;
                        if auto {
                            self.start_update_download(&info, ctx);
                        }
                        self.update.info = Some(info);
                        self.update.error = None;
                    }
                    Err(e) => self.update.error = Some(e),
                }
            }
            AppEvent::UpdateProgress { token, progress } => {
                if self.update.download_token == token {
                    self.update.progress = Some(progress);
                }
            }
            AppEvent::UpdateDownloaded { token, result } => {
                if self.update.download_token == token {
                    self.update.downloading = false;
                    match result {
                        Ok(path) => {
                            if let Some(info) = self.update.info.as_mut() {
                                info.downloaded_path = Some(path);
                            }
                            self.update.error = None;
                            self.toast("新版本已下载完成，可在「设置 · 关于与更新」中安装", true);
                        }
                        Err(e) => self.update.error = Some(e),
                    }
                }
            }
            AppEvent::Toast { text, ok } => self.toast(text, ok),
            _ => {}
        }
    }

    fn pump_record(&mut self, ctx: &egui::Context) {
        record_ui::pump_record(self, ctx);
    }

    pub fn close_editor(&mut self) {
        if let Some(mut ed) = self.editor.take() {
            ed.preview.hide_now();
            ed.close_now(&self.paths);
        }
        self.reload_projects();
    }

    fn ensure_poster_textures(&mut self, ctx: &egui::Context) {
        let posters = self.posters.clone();
        for (id, path) in posters {
            if self.poster_textures.contains_key(&id) {
                continue;
            }
            if let Ok(img) = image::open(&path) {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                let tex = ctx.load_texture(format!("poster_{id}"), color, egui::TextureOptions::LINEAR);
                self.poster_textures.insert(id, tex);
            }
        }
    }

    fn show_top_nav(&mut self, ui: &mut Ui) {
        egui::Panel::top("main_nav")
            .exact_size(64.0)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(Margin::symmetric(22, 10))
                    .stroke(Stroke::new(1.0, BORDER)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    draw_logo(ui, 34.0);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("星幕").strong().size(19.0).color(TEXT));
                        ui.label(RichText::new("StarVeil · 原生剪辑").size(10.5).color(FAINT));
                    });
                    ui.add_space(22.0);
                    let items = [
                        (Screen::Home, "首页"),
                        (Screen::Record, "录制"),
                        (Screen::Library, "素材库"),
                        (Screen::Settings, "设置"),
                    ];
                    for (s, label) in items {
                        let sel = self.screen == s && self.editor.is_none();
                        if theme::pill(ui, label, sel).clicked() {
                            if self.editor.is_some() {
                                self.close_editor();
                            }
                            self.screen = s;
                            if s == Screen::Record {
                                self.record.refresh_sources();
                            }
                            if s == Screen::Library && !self.library_scanned {
                                self.refresh_library();
                            }
                        }
                        ui.add_space(2.0);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::soft_button(ui, "＋ 导入视频").clicked() {
                            self.open_import_dialog(false);
                        }
                        if !self.ffmpeg_ok {
                            theme::chip(ui, "FFmpeg 不可用", DANGER, DANGER_SOFT);
                        }
                    });
                });
            });
    }

    fn show_home(&mut self, ui: &mut Ui, _frame: &eframe::Frame) {
        self.ensure_poster_textures(ui.ctx());
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(24.0);
            ui.horizontal(|ui| {
                ui.add_space(28.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("把每一段画面，剪成想要的样子。").strong().size(27.0).color(TEXT));
                    ui.add_space(2.0);
                    ui.label(RichText::new("原生解码、原生合成、原生时间线。导入视频就能开始。").size(13.5).color(MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(28.0);
                    if theme::secondary_button(ui, "● 录制屏幕 / 窗口").clicked() {
                        self.screen = Screen::Record;
                        self.record.refresh_sources();
                    }
                    if theme::primary_button(ui, "⬇ 导入视频").clicked() {
                        self.open_import_dialog(false);
                    }
                });
            });
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(28.0);
                let total_dur: f64 = self.projects.iter().map(|p| timeline_duration(p)).sum();
                let total_clips: usize = self.projects.iter().map(|p| p.segments.len()).sum();
                mini_stat(ui, "工程", &format!("{} 个", self.projects.len()));
                mini_stat(ui, "成片总时长", &format_duration_short(total_dur));
                mini_stat(ui, "片段", &format!("{} 段", total_clips));
                mini_stat(ui, "素材库", &format!("{} 项", self.library_items.len()));
            });
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(28.0);
                let mut query = self.home_query.clone();
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut query)
                        .hint_text("搜索工程名称…")
                        .desired_width(260.0),
                );
                if resp.changed() {
                    self.home_query = query;
                }
                ui.add_space(4.0);
                egui::ComboBox::from_id_salt("home_sort")
                    .selected_text(match self.home_sort.as_str() {
                        "name" => "按名称",
                        "duration" => "按时长",
                        _ => "最近编辑",
                    })
                    .width(116.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.home_sort, "recent".into(), "最近编辑");
                        ui.selectable_value(&mut self.home_sort, "name".into(), "按名称");
                        ui.selectable_value(&mut self.home_sort, "duration".into(), "按时长");
                    });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(28.0);
                    if theme::soft_button(ui, "刷新").clicked() {
                        self.reload_projects();
                    }
                });
            });
            ui.add_space(14.0);

            let mut list: Vec<Project> = self
                .projects
                .iter()
                .filter(|p| {
                    self.home_query.trim().is_empty()
                        || p.name.to_lowercase().contains(&self.home_query.trim().to_lowercase())
                })
                .cloned()
                .collect();
            match self.home_sort.as_str() {
                "name" => list.sort_by(|a, b| a.name.cmp(&b.name)),
                "duration" => list.sort_by(|a, b| timeline_duration(b).partial_cmp(&timeline_duration(a)).unwrap_or(std::cmp::Ordering::Equal)),
                _ => list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at)),
            }

            let mut to_open: Option<String> = None;
            let mut to_delete: Option<String> = None;
            ui.horizontal(|ui| {
                ui.add_space(28.0);
            });
            let card_w = 250.0;
            let card_h = 236.0;
            let spacing = 16.0;
            let avail = (ui.available_width() - 56.0).max(card_w);
            let cols = (((avail + spacing) / (card_w + spacing)).floor() as usize).max(1);
            let grid_w = cols as f32 * card_w + (cols.saturating_sub(1)) as f32 * spacing;
            let left_pad = ((ui.available_width() - grid_w) * 0.5).max(24.0);
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let mut idx = 0usize;
                // 第一个格子是「导入视频」入口
                let total_cells = list.len() + 1;
                while idx < total_cells {
                    ui.horizontal(|ui| {
                        ui.add_space(left_pad);
                        for _ in 0..cols {
                            if idx >= total_cells {
                                break;
                            }
                            if idx == 0 {
                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                let fill = if resp.hovered() { Color32::from_rgb(239, 246, 255) } else { SURFACE_SOFT };
                                let stroke_col = if resp.hovered() { Color32::from_rgb(150, 188, 255) } else { BORDER_STRONG };
                                ui.painter().rect(rect, CornerRadius::same(16), fill, Stroke::new(1.0, stroke_col), egui::StrokeKind::Inside);
                                let c = rect.center() - Vec2::new(0.0, 18.0);
                                ui.painter().circle_filled(c, 26.0, PRIMARY_SOFT);
                                ui.painter().text(c, Align2::CENTER_CENTER, "＋", FontId::proportional(28.0), PRIMARY);
                                ui.painter().text(rect.center() + Vec2::new(0.0, 30.0), Align2::CENTER_CENTER, "导入视频", FontId::proportional(16.0), TEXT);
                                ui.painter().text(rect.center() + Vec2::new(0.0, 52.0), Align2::CENTER_CENTER, "可一次多选，顺序接在时间线上", FontId::proportional(12.0), MUTED);
                                if resp.clicked() {
                                    self.open_import_dialog(false);
                                }
                            } else {
                                let p = &list[idx - 1];
                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                let hovered = resp.hovered();
                                ui.painter().rect(rect, CornerRadius::same(16), SURFACE, Stroke::new(1.0, if hovered { Color32::from_rgb(150, 188, 255) } else { BORDER }), egui::StrokeKind::Inside);
                                let thumb_rect = Rect::from_min_size(rect.min + Vec2::new(10.0, 10.0), Vec2::new(card_w - 20.0, 132.0));
                                if let Some(tex) = self.poster_textures.get(&p.id) {
                                    paint_cover(ui, thumb_rect, tex, 12);
                                } else {
                                    paint_thumb_placeholder(ui, thumb_rect, 12);
                                }
                                let dur = timeline_duration(p);
                                paint_badge(ui, thumb_rect.right_bottom() - Vec2::new(8.0, 8.0), &format_duration_short(dur));
                                ui.painter().text(rect.min + Vec2::new(14.0, 158.0), Align2::LEFT_CENTER, theme::truncate(&p.name, 15), FontId::proportional(15.0), TEXT);
                                let info = format!(
                                    "{}×{} · {} 段素材",
                                    p.asset.width,
                                    p.asset.height,
                                    p.asset_list().len()
                                );
                                ui.painter().text(rect.min + Vec2::new(14.0, 181.0), Align2::LEFT_CENTER, info, FontId::proportional(12.0), MUTED);
                                let date = p.updated_at.get(0..10).unwrap_or("");
                                ui.painter().text(rect.min + Vec2::new(14.0, 211.0), Align2::LEFT_CENTER, date, FontId::proportional(11.5), FAINT);
                                if resp.clicked() {
                                    to_open = Some(p.id.clone());
                                }
                                // hover 时右上角删除
                                if hovered {
                                    let del_rect = Rect::from_center_size(rect.right_top() + Vec2::new(-26.0, 26.0), Vec2::new(26.0, 26.0));
                                    let del_resp = ui.interact(del_rect, ui.id().with(("del", &p.id)), Sense::click());
                                    ui.painter().circle_filled(del_rect.center(), 13.0, Color32::from_white_alpha(230));
                                    ui.painter().text(del_rect.center(), Align2::CENTER_CENTER, "×", FontId::proportional(16.0), DANGER);
                                    if del_resp.clicked() {
                                        to_delete = Some(p.id.clone());
                                        to_open = None;
                                    }
                                }
                            }
                            idx += 1;
                        }
                    });
                    ui.add_space(spacing);
                }
                if list.is_empty() && !self.home_query.is_empty() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new("没有匹配的工程").color(MUTED)));
                }
                ui.add_space(20.0);
            });
            if let Some(id) = to_delete {
                self.pending_delete = Some(id);
            }
            if let Some(id) = to_open {
                self.open_project_by_id(&id);
            }
        });
    }

    // 其它页面在 app_pages.rs 中实现
    pub fn open_import_dialog(&mut self, append_to_editor: bool) {
        let project_id = self.editor.as_ref().map(|e| e.project.id.clone());
        self.import = Some(ImportState::new(append_to_editor, project_id));
    }
}

fn mini_stat(ui: &mut Ui, label: &str, value: &str) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(12.0).color(MUTED));
                ui.label(RichText::new(value).strong().size(13.5).color(TEXT));
            });
        });
}

pub fn paint_cover(ui: &Ui, rect: Rect, tex: &egui::TextureHandle, radius: u8) {
    let painter = ui.painter();
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.add(egui::Shape::image(tex.id(), rect, uv, Color32::WHITE));
    // 简单圆角遮罩：在四角画背景色小三角太粗糙，直接用圆角描边柔化
    let _ = radius;
}

pub fn paint_thumb_placeholder(ui: &Ui, rect: Rect, radius: u8) {
    let painter = ui.painter();
    let c = rect.center();
    let p = painter.with_clip_rect(rect);
    p.rect_filled(rect, CornerRadius::same(radius), Color32::from_rgb(214, 224, 242));
    // 星形占位
    let r = rect.height() * 0.16;
    let pts = vec![
        c + Vec2::new(0.0, -r),
        c + Vec2::new(r * 0.26, -r * 0.26),
        c + Vec2::new(r, 0.0),
        c + Vec2::new(r * 0.26, r * 0.26),
        c + Vec2::new(0.0, r),
        c + Vec2::new(-r * 0.26, r * 0.26),
        c + Vec2::new(-r, 0.0),
        c + Vec2::new(-r * 0.26, -r * 0.26),
    ];
    p.add(egui::Shape::convex_polygon(pts, Color32::from_rgb(88, 132, 214), Stroke::NONE));
}

pub fn paint_badge(ui: &Ui, center: egui::Pos2, text: &str) {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let rect = Rect::from_center_size(center, galley.size() + Vec2::new(12.0, 5.0));
    ui.painter().rect_filled(rect, CornerRadius::same(6), Color32::from_black_alpha(160));
    ui.painter().galley(rect.center() - galley.size() * 0.5, galley, Color32::WHITE);
}


impl eframe::App for StarVeilApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(ed) = self.editor.as_mut() {
            if ed.dirty {
                ed.save_now(false);
            }
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && self.settings.close_to_tray && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if crate::tray_native::take_show() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if crate::tray_native::take_hide() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if crate::tray_native::take_quit() {
            self.quitting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.handle_bus(ctx);
        self.pump_record(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // 背景
        ui.painter().rect_filled(ui.max_rect(), 0, BG);

        // 编辑器弹层标记（原生子窗口会盖住 egui 弹层）
        if let Some(ed) = self.editor.as_mut() {
            ed.modal_open = self.import.is_some() || self.pending_delete.is_some() || self.pending_install.is_some() || self.announcement_open;
            if ed.modal_open {
                ed.suspend_preview(frame);
            }
        }

        self.show_top_nav(ui);

        let mut ed_close = false;
        let mut ed_import = false;
        let mut ed_toast: Option<(String, bool)> = None;
        let editor_open = self.editor.is_some();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG))
            .show_inside(ui, |ui| {
                if editor_open {
                    if let Some(ed) = self.editor.as_mut() {
                        ed.show(ui, frame);
                        ed_close = ed.close_requested;
                        ed_import = ed.request_import;
                        ed.request_import = false;
                        if let Some((msg, ok, born)) = ed.toast.take() {
                            if born.elapsed() < Duration::from_millis(2600) {
                                ed_toast = Some((msg, ok));
                            } else {
                                ed.toast = Some((msg, ok, born));
                            }
                        }
                    }
                } else {
                    match self.screen {
                        Screen::Home => self.show_home(ui, frame),
                        Screen::Record => self.show_record_page(ui, &ctx),
                        Screen::Library => self.show_library_page(ui, frame),
                        Screen::Settings => self.show_settings_page(ui, frame),
                    }
                }
            });

        if let Some((msg, ok)) = ed_toast {
            self.toast(msg, ok);
        }
        if ed_import {
            self.open_import_dialog(true);
        }
        if ed_close {
            self.close_editor();
        }

        // 录制悬浮岛
        record_ui::show_island(&ctx, self);

        // 全局弹层
        if self.editor.is_none() {
            self.show_modals(&ctx);
        }
        if self.import.is_some() {
            if let Some(ed) = self.editor.as_mut() {
                ed.suspend_preview(frame);
            }
            crate::import_ui::show_import_modal(self, frame, &ctx);
        }
        self.show_toast(&ctx);

        if self.first_frame {
            self.first_frame = false;
            ctx.request_repaint();
        }
    }
}
