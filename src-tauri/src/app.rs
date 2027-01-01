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
            .exact_size(62.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 244))
                    .inner_margin(Margin::symmetric(24, 12))
                    .stroke(Stroke::new(1.0, BORDER)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    theme::draw_logo(ui, 32.0);
                    ui.add_space(2.0);
                    ui.label(theme::bold("星幕", 18.0, TEXT));
                    ui.add_space(2.0);
                    ui.label(RichText::new("StarVeil").size(12.5).color(FAINT));
                    ui.add_space(18.0);
                    let items = [
                        (Screen::Home, "首页"),
                        (Screen::Record, "录制"),
                        (Screen::Library, "素材库"),
                        (Screen::Settings, "设置"),
                    ];
                    for (s, label) in items {
                        let sel = self.screen == s && self.editor.is_none();
                        if theme::nav_tab(ui, label, sel).clicked() {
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
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::primary_pill_button_sized(ui, "＋ 导入视频", 118.0, 36.0).clicked() {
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
        let avail_w = ui.available_width();
        let content_w = 1120.0_f32.min(avail_w - 72.0).max(640.0);
        let left_pad = ((avail_w - content_w) * 0.5).max(24.0);
        let mut to_open: Option<String> = None;
        let mut to_delete: Option<String> = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(left_pad);
                ui.vertical(|ui| {
                    ui.set_width(content_w);
                    ui.add_space(34.0);
                    ui.label(theme::bold("STARVEIL · 创作台", 11.5, PRIMARY));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(theme::bold("我的项目", 34.0, TEXT));
                            ui.add_space(2.0);
                            ui.label(RichText::new("继续上一次的剪辑，或从一段新的录制开始。").size(14.0).color(MUTED));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::secondary_button_sized(ui, "● 开始录制", 128.0, 42.0).clicked() {
                                self.screen = Screen::Record;
                                self.record.refresh_sources();
                            }
                            ui.add_space(6.0);
                            if theme::primary_pill_button_sized(ui, "↑ 导入视频 · 可多选", 190.0, 42.0).clicked() {
                                self.open_import_dialog(false);
                            }
                        });
                    });
                    ui.add_space(26.0);

                    let total_dur: f64 = self.projects.iter().map(|p| timeline_duration(p)).sum();
                    let total_clips: usize = self.projects.iter().map(|p| p.segments.len()).sum();
                    let stats = format!(
                        "{} 个工程  ·  总时长 {}  ·  {} 段片段  ·  素材库 {} 项",
                        self.projects.len(),
                        format_duration_short(total_dur),
                        total_clips,
                        self.library_items.len()
                    );
                    ui.horizontal(|ui| {
                        ui.label(theme::bold("全部项目", 15.0, TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::soft_button(ui, "刷新").clicked() {
                                self.reload_projects();
                            }
                            ui.add_space(2.0);
                            egui::ComboBox::from_id_salt("home_sort")
                                .selected_text(match self.home_sort.as_str() {
                                    "name" => "按名称",
                                    "duration" => "按时长",
                                    _ => "最近编辑",
                                })
                                .width(102.0)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.home_sort, "recent".into(), "最近编辑");
                                    ui.selectable_value(&mut self.home_sort, "name".into(), "按名称");
                                    ui.selectable_value(&mut self.home_sort, "duration".into(), "按时长");
                                });
                            ui.add_space(4.0);
                            let mut query = self.home_query.clone();
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut query)
                                    .hint_text("搜索工程名称…")
                                    .desired_width(220.0),
                            );
                            if resp.changed() {
                                self.home_query = query;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new(stats).size(12.0).color(FAINT));
                    ui.add_space(16.0);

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

                    let gap = 20.0;
                    let cols = (((content_w + gap) / (300.0 + gap)).floor() as usize).max(1);
                    let card_w = (content_w - gap * (cols.saturating_sub(1)) as f32) / cols as f32;
                    let cover_h = ((card_w - 24.0) * 9.0 / 16.0).round();
                    let card_h = 12.0 + cover_h + 104.0;
                    let total_cells = list.len() + 1;
                    let mut idx = 0usize;
                    while idx < total_cells {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for _ in 0..cols {
                                if idx >= total_cells { break; }
                                if idx == 0 {
                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                    let hovered = resp.hovered();
                                    let p = ui.painter();
                                    p.rect_filled(rect.translate(Vec2::new(0.0, 3.0)), CornerRadius::same(19), Color32::from_black_alpha(8));
                                    p.rect(rect, CornerRadius::same(18), if hovered { Color32::from_rgb(247, 250, 255) } else { SURFACE }, Stroke::new(1.2, if hovered { Color32::from_rgb(150, 184, 255) } else { BORDER_STRONG }), egui::StrokeKind::Inside);
                                    let c = rect.center() - Vec2::new(0.0, 24.0);
                                    p.circle_filled(c, 28.0, PRIMARY_SOFT);
                                    p.text(c, Align2::CENTER_CENTER, "＋", FontId::proportional(26.0), PRIMARY);
                                    p.text(rect.center() + Vec2::new(0.0, 24.0), Align2::CENTER_CENTER, "导入视频", theme::bold_font(15.5), TEXT);
                                    p.text(rect.center() + Vec2::new(0.0, 46.0), Align2::CENTER_CENTER, "可一次多选，顺序接在时间线上", FontId::proportional(12.0), MUTED);
                                    if resp.clicked() {
                                        self.open_import_dialog(false);
                                    }
                                } else {
                                    let pj = &list[idx - 1];
                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                    let hovered = resp.hovered();
                                    let painter = ui.painter();
                                    painter.rect_filled(rect.translate(Vec2::new(0.0, 4.0)), CornerRadius::same(19), Color32::from_black_alpha(if hovered { 16 } else { 9 }));
                                    painter.rect(rect, CornerRadius::same(18), SURFACE, Stroke::new(1.2, if hovered { Color32::from_rgb(150, 184, 255) } else { BORDER }), egui::StrokeKind::Inside);
                                    let thumb_rect = Rect::from_min_size(rect.min + Vec2::new(12.0, 12.0), Vec2::new(card_w - 24.0, cover_h));
                                    if let Some(tex) = self.poster_textures.get(&pj.id) {
                                        paint_cover(ui, thumb_rect, tex, 12);
                                    } else {
                                        paint_thumb_placeholder(ui, thumb_rect, 12);
                                    }
                                    // 左上角画幅、右下角时长
                                    let ratio = format!("{:.0}:{:.0}", 16.0 * (pj.asset.width as f64 / pj.asset.height.max(1) as f64).min(1.0), if pj.asset.width >= pj.asset.height { 9.0 } else { 16.0 * pj.asset.height as f64 / pj.asset.width.max(1) as f64 });
                                    let _ = ratio;
                                    let ratio_label = aspect_label(pj.asset.width, pj.asset.height);
                                    paint_light_badge(ui, thumb_rect.left_top() + Vec2::new(34.0, 16.0), &ratio_label);
                                    let dur = timeline_duration(pj);
                                    paint_badge(ui, thumb_rect.right_bottom() - Vec2::new(8.0, 8.0), &format_duration_short(dur));
                                    if hovered {
                                        painter.circle_filled(thumb_rect.center(), 20.0, PRIMARY);
                                        let c = thumb_rect.center();
                                        painter.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-5.0, -8.0), c + Vec2::new(9.0, 0.0), c + Vec2::new(-5.0, 8.0)], Color32::WHITE, Stroke::NONE));
                                    }
                                    let text_x = rect.left() + 18.0;
                                    painter.text(egui::pos2(text_x, thumb_rect.bottom() + 24.0), Align2::LEFT_CENTER, theme::truncate(&pj.name, 18), theme::bold_font(15.5), TEXT);
                                    let info = format!(
                                        "{}×{}  ·  {} 段素材  ·  {}",
                                        pj.asset.width,
                                        pj.asset.height,
                                        pj.asset_list().len(),
                                        pj.updated_at.get(0..10).unwrap_or("")
                                    );
                                    painter.text(egui::pos2(text_x, thumb_rect.bottom() + 47.0), Align2::LEFT_CENTER, info, FontId::proportional(12.0), MUTED);
                                    let line_y = rect.bottom() - 42.0;
                                    painter.line_segment([egui::pos2(rect.left() + 18.0, line_y), egui::pos2(rect.right() - 18.0, line_y)], Stroke::new(1.0, BORDER));
                                    painter.text(egui::pos2(text_x, rect.bottom() - 21.0), Align2::LEFT_CENTER, "继续剪辑  →", theme::bold_font(12.5), PRIMARY);
                                    if hovered {
                                        let del_rect = Rect::from_min_size(egui::pos2(rect.right() - 58.0, rect.bottom() - 36.0), Vec2::new(42.0, 30.0));
                                        let del_resp = ui.interact(del_rect, ui.id().with(("del", &pj.id)), Sense::click());
                                        painter.text(del_rect.center(), Align2::CENTER_CENTER, "删除", FontId::proportional(12.0), if del_resp.hovered() { DANGER } else { FAINT });
                                        if del_resp.clicked() {
                                            to_delete = Some(pj.id.clone());
                                            to_open = None;
                                        }
                                    }
                                    if resp.clicked() {
                                        to_open = Some(pj.id.clone());
                                    }
                                }
                                idx += 1;
                            }
                        });
                        ui.add_space(gap);
                    }
                    if list.is_empty() && !self.home_query.trim().is_empty() {
                        ui.add_space(30.0);
                        ui.vertical_centered(|ui| ui.label(RichText::new("没有匹配的工程，换个关键词试试").size(13.5).color(MUTED)));
                    }
                    ui.add_space(40.0);
                });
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
                ui.label(theme::bold(value, 13.5, TEXT));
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

pub fn aspect_label(w: u32, h: u32) -> String {
    let (w, h) = (w.max(1) as f64, h.max(1) as f64);
    let r = w / h;
    for (label, v) in [("16:9", 16.0 / 9.0), ("9:16", 9.0 / 16.0), ("1:1", 1.0), ("4:3", 4.0 / 3.0), ("3:4", 3.0 / 4.0), ("21:9", 21.0 / 9.0)] {
        if (r - v).abs() / v < 0.04 { return label.to_string(); }
    }
    format!("{:.0}:{:.0}", w, h)
}

pub fn paint_light_badge(ui: &Ui, center: egui::Pos2, text: &str) {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, TEXT);
    let rect = Rect::from_center_size(center, galley.size() + Vec2::new(14.0, 6.0));
    ui.painter().rect_filled(rect, CornerRadius::same(8), Color32::from_white_alpha(232));
    ui.painter().galley(rect.center() - galley.size() * 0.5, galley, TEXT);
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
        // 背景：浅灰画布 + 右上淡蓝光晕 + 左下暖光
        theme::paint_backdrop(ui);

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
            .frame(egui::Frame::new().fill(Color32::TRANSPARENT))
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
