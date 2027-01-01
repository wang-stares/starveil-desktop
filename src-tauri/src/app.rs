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
use crate::icons;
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
    pub settings_modal: Option<usize>,
    pub pending_rename: Option<(String, String)>,
    pub rename_focus: bool,
    pub egui_ctx: egui::Context,
}

pub fn run() {
    let paths = AppPaths::discover();
    let start_hidden = std::env::args().any(|a| a == "--hidden");
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_app_id("cn.wangstares.starveil")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1120.0, 700.0])
            .with_decorations(false)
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
            settings_modal: None,
            pending_rename: None,
            rename_focus: false,
            egui_ctx,
        };
        let icon = app_icon();
        app.tray = crate::tray_native::init(app.egui_ctx.clone(), icon.rgba, icon.width, icon.height);
        app.reload_projects();
        app.refresh_library();
        if app.settings.auto_check {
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
                | AppEvent::WaveformReady { .. }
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
                        let auto = self.settings.auto_download && info.available && info.asset.is_some()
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

    fn show_titlebar(&mut self, ui: &mut Ui, ctx: &egui::Context, context: &str) {
        let mut minimize = false;
        let mut toggle_max = false;
        let mut close = false;
        let bar_rect = egui::Panel::top("app_titlebar")
            .exact_size(38.0)
            .frame(egui::Frame::new().fill(TITLEBAR).inner_margin(Margin::symmetric(0, 0)))
            .show_inside(ui, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 12)));
                let drag_rect = Rect::from_min_max(egui::pos2(rect.left() + 150.0, rect.top()), egui::pos2(rect.right() - 132.0, rect.bottom()));
                let drag = ui.interact(drag_rect, ui.id().with("titlebar_drag"), Sense::click_and_drag());
                if drag.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    let maxed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed));
                }
                ui.horizontal_centered(|ui| {
                    ui.add_space(14.0);
                    let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    theme::draw_logo_at(ui.painter(), logo_rect);
                    ui.add_space(5.0);
                    ui.label(theme::bold("StarVeil", 19.0, PRIMARY_DARK));
                    ui.add_space(3.0);
                    let (sep, _) = ui.allocate_exact_size(Vec2::new(1.0, 13.0), Sense::hover());
                    let p = ui.painter();
                    p.line_segment([sep.left_center(), sep.right_center()], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 30)));
                    ui.add_space(4.0);
                    ui.label(RichText::new(context).size(11.5).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (idx, w) in [("close", 44.0_f32), ("max", 44.0), ("min", 44.0)] {
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 38.0), Sense::click());
                            let hover = resp.hovered();
                            if hover {
                                ui.painter().rect_filled(r, 0.0, if idx == "close" { DANGER } else { Color32::from_rgba_unmultiplied(24, 24, 22, 18) });
                            }
                            let c = if hover && idx == "close" { Color32::WHITE } else { Color32::from_rgb(95, 98, 110) };
                            let ir = Rect::from_center_size(r.center(), Vec2::splat(14.0));
                            match idx {
                                "close" => icons::close(ui.painter(), ir, c),
                                "max" => {
                                    let maxed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                                    if maxed { icons::restore(ui.painter(), ir, c) } else { icons::maximize(ui.painter(), ir, c) }
                                }
                                _ => icons::minus(ui.painter(), ir, c),
                            }
                            if resp.clicked() {
                                match idx {
                                    "close" => close = true,
                                    "max" => toggle_max = true,
                                    _ => minimize = true,
                                }
                            }
                        }
                    });
                });
            });
        let _ = bar_rect;
        if minimize {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if toggle_max {
            let maxed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed));
        }
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn show_home(&mut self, ui: &mut Ui, _frame: &eframe::Frame) {
        self.ensure_poster_textures(ui.ctx());
        let mut open_settings = false;
        let mut start_import = false;
        let mut start_record = false;
        let mut to_open: Option<String> = None;
        let mut to_delete: Option<String> = None;
        let mut to_rename: Option<Project> = None;
        let mut to_dup: Option<String> = None;

        let mut list: Vec<Project> = self.projects.clone();
        let query = self.home_query.trim().to_lowercase();
        if !query.is_empty() {
            list.retain(|p| p.name.to_lowercase().contains(&query));
        }
        match self.home_sort.as_str() {
            "name" => list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            "created" => list.sort_by(|a, b| b.created_at.cmp(&a.created_at)),
            "longest" => list.sort_by(|a, b| timeline_duration(b).partial_cmp(&timeline_duration(a)).unwrap_or(std::cmp::Ordering::Equal)),
            _ => list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at)),
        }

        // 旧 .home-scroll 的柔和蓝光背景（右上 + 左下）
        {
            let hr = ui.max_rect();
            let p = ui.painter();
            let c1 = egui::pos2(hr.left() + hr.width() * 0.82, hr.top() - hr.height() * 0.10);
            for i in (1..=10).rev() {
                let t = i as f32 / 10.0;
                p.add(egui::Shape::ellipse_filled(c1, Vec2::new(820.0 * t, 420.0 * t), Color32::from_rgba_unmultiplied(46, 107, 255, 2)));
            }
            let c2 = egui::pos2(hr.left() + hr.width() * 0.02, hr.bottom() + hr.height() * 0.04);
            for i in (1..=8).rev() {
                let t = i as f32 / 8.0;
                p.add(egui::Shape::ellipse_filled(c2, Vec2::new(620.0 * t, 380.0 * t), Color32::from_rgba_unmultiplied(46, 107, 255, 1)));
            }
        }
        ScrollArea::vertical().id_salt("home_scroll").auto_shrink([false, false]).show(ui, |ui| {
            let outer_w = ui.available_width();
            let inner_total = outer_w.min(1480.0);
            let left_pad = (outer_w - inner_total) * 0.5 + 54.0;
            let content_w = inner_total - 108.0;
            ui.add_space(40.0);
            ui.horizontal(|ui| {
                ui.add_space(left_pad);
                ui.vertical(|ui| {
                    ui.set_width(content_w);
                    // 头部：文案 + 操作按钮
                    let (head_rect, _) = ui.allocate_exact_size(Vec2::new(content_w, 106.0), Sense::hover());
                    let p = ui.painter();
                    p.text(head_rect.min + Vec2::new(2.0, 2.0), Align2::LEFT_TOP, "STARVEIL · 创作台", theme::bold_font(10.0), Color32::from_rgb(46, 110, 255));
                    let title_galley = p.layout_no_wrap("我的项目".to_string(), theme::bold_font(38.0), Color32::from_rgb(20, 22, 28));
                    p.galley(head_rect.min + Vec2::new(0.0, 20.0), title_galley, Color32::from_rgb(20, 22, 28));
                    p.text(head_rect.min + Vec2::new(2.0, 80.0), Align2::LEFT_TOP, "继续上次的剪辑，或导入一段视频开始。", FontId::proportional(13.0), Color32::from_rgb(108, 112, 128));

                    let actions_rect = Rect::from_min_max(
                        egui::pos2(head_rect.right() - 430.0, head_rect.top() + 53.0),
                        egui::pos2(head_rect.right(), head_rect.top() + 99.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(actions_rect).layout(Layout::right_to_left(Align::Center)), |ui| {
                        if theme::round_icon_button(ui, 42.0, icons::sliders).clicked() {
                            open_settings = true;
                        }
                        if !self.ffmpeg_ok || self.update.info.as_ref().map(|i| i.available).unwrap_or(false) {
                            let dot = actions_rect.right_top() + Vec2::new(-9.0, 9.0);
                            ui.painter().circle_filled(dot, 5.0, Color32::from_rgb(46, 107, 255));
                            ui.painter().circle_filled(dot, 3.0, SURFACE);
                            ui.painter().circle_filled(dot, 2.0, Color32::from_rgb(46, 107, 255));
                        }
                        ui.add_space(10.0);
                        if theme::action_pill(ui, "开始录制", Some(icons::video), None, 42.0, PillKind::Ghost).clicked() {
                            start_record = true;
                        }
                        ui.add_space(10.0);
                        if theme::action_pill(ui, "导入视频 · 可多选", Some(icons::upload), None, 42.0, PillKind::Primary).clicked() {
                            start_import = true;
                        }
                    });

                    if !list.is_empty() {
                        ui.add_space(18.0);
                        let (lh, _) = ui.allocate_exact_size(Vec2::new(content_w, 24.0), Sense::hover());
                        ui.painter().text(lh.left_center() + Vec2::new(2.0, 0.0), Align2::LEFT_CENTER, "全部项目", theme::bold_font(13.0), Color32::from_rgb(59, 63, 77));
                        let count_txt = if query.is_empty() {
                            format!("共 {} 个项目", self.projects.len())
                        } else {
                            format!("找到 {} / {} 个项目", list.len(), self.projects.len())
                        };
                        let cg = ui.painter().layout_no_wrap(count_txt, FontId::proportional(11.5), Color32::from_rgb(138, 141, 153));
                        ui.painter().galley(lh.right_center() - Vec2::new(cg.size().x + 20.0, cg.size().y * 0.5), cg, Color32::from_rgb(138, 141, 153));
                        let fr = Rect::from_center_size(lh.right_center() - Vec2::new(6.0, 0.0), Vec2::splat(14.0));
                        icons::folder(ui.painter(), fr, Color32::from_rgb(138, 141, 153));
                        ui.add_space(8.0);
                        // v0.20：项目搜索与排序
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            Frame::new()
                                .fill(SURFACE)
                                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 24)))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(9, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                        icons::search(ui.painter(), ic_r, Color32::from_rgb(138, 141, 153));
                                        let te = egui::TextEdit::singleline(&mut self.home_query)
                                            .hint_text("搜索项目名称…")
                                            .frame(egui::Frame::NONE)
                                            .desired_width(220.0)
                                            .font(FontId::proportional(12.5))
                                            .text_color(TEXT);
                                        ui.add(te);
                                        if !self.home_query.is_empty() {
                                            let clear = ui.add(egui::Label::new(RichText::new("×").size(15.0).color(Color32::from_rgb(138, 141, 153))).sense(Sense::click())).on_hover_text("清除搜索");
                                            if clear.clicked() {
                                                self.home_query.clear();
                                            }
                                        }
                                    });
                                });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let sort_label = match self.home_sort.as_str() {
                                    "name" => "名称 A→Z",
                                    "created" => "最近创建",
                                    "longest" => "时长最长",
                                    _ => "最近编辑",
                                };
                                egui::ComboBox::from_id_salt("home_sort_combo")
                                    .selected_text(RichText::new(sort_label).size(11.5).color(TEXT2))
                                    .width(104.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.home_sort, "recent".into(), "最近编辑");
                                        ui.selectable_value(&mut self.home_sort, "created".into(), "最近创建");
                                        ui.selectable_value(&mut self.home_sort, "name".into(), "名称 A→Z");
                                        ui.selectable_value(&mut self.home_sort, "longest".into(), "时长最长");
                                    });
                                ui.label(RichText::new("排序").size(11.0).color(Color32::from_rgb(138, 141, 153)));
                            });
                        });
                        ui.add_space(12.0);

                        let gap = 20.0_f32;
                        let cols = (((content_w + gap) / (292.0 + gap)).floor() as usize).max(1);
                        let card_w = (content_w - gap * (cols.saturating_sub(1)) as f32) / cols as f32;
                        let cover_h = (card_w * 9.0 / 16.0).round();
                        let card_h = cover_h + 113.0;
                        let total = list.len() + 1;
                        let mut idx = 0usize;
                        while idx < total {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for _ in 0..cols {
                                    if idx >= total { break; }
                                    if idx == 0 {
                                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                        let hovered = resp.hovered();
                                        let painter = ui.painter().with_clip_rect(ui.clip_rect());
                                        let fill = if hovered { Color32::from_rgb(247, 250, 255) } else { SURFACE };
                                        let border = if hovered { PRIMARY } else { Color32::from_rgba_unmultiplied(24, 24, 22, 40) };
                                        painter.rect_filled(rect, CornerRadius::same(20), fill);
                                        paint_dashed_round_border(&painter, rect, 20.0, Stroke::new(1.5, border));
                                        let c = rect.center() - Vec2::new(0.0, 20.0);
                                        let (_, ic_resp_rect) = ((), Rect::from_center_size(c, Vec2::splat(44.0)));
                                        painter.rect_filled(ic_resp_rect, CornerRadius::same(14), PRIMARY_SOFT);
                                        icons::upload(&painter, Rect::from_center_size(c, Vec2::splat(20.0)), PRIMARY);
                                        painter.text(c + Vec2::new(0.0, 42.0), Align2::CENTER_CENTER, "导入视频", theme::bold_font(14.0), TEXT);
                                        painter.text(c + Vec2::new(0.0, 62.0), Align2::CENTER_CENTER, "多选视频 · 接到时间线", FontId::proportional(11.5), Color32::from_rgb(138, 141, 153));
                                        if resp.clicked() {
                                            start_import = true;
                                        }
                                    } else {
                                        let pj = &list[idx - 1];
                                        let card_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(card_w, card_h));
                                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                        paint_project_card(ui, rect, card_w, cover_h, pj, self.poster_textures.get(&pj.id), resp.hovered(), &mut to_open, &mut to_delete, &mut to_rename, &mut to_dup);
                                        let _ = card_rect;
                                    }
                                    idx += 1;
                                }
                            });
                            ui.add_space(gap);
                        }
                    } else if !self.projects.is_empty() {
                        // 搜索无结果
                        ui.add_space(8.0);
                        Frame::new()
                            .fill(SURFACE)
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 18)))
                            .corner_radius(CornerRadius::same(18))
                            .inner_margin(Margin::symmetric(24, 26))
                            .show(ui, |ui| {
                                ui.set_width(content_w - 50.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(theme::bold("没有找到匹配的项目", 15.0, TEXT));
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(format!("换个关键词试试，或清除搜索查看全部 {} 个项目。", self.projects.len())).size(11.5).color(MUTED));
                                    ui.add_space(10.0);
                                    if theme::action_pill(ui, "清除搜索", Some(icons::close), Some(112.0), 32.0, theme::PillKind::Ghost).clicked() {
                                        self.home_query.clear();
                                    }
                                });
                            });
                    } else {
                        ui.add_space(6.0);
                        // 空态：引导卡与三步骤
                        let center_w = content_w.min(980.0);
                        let left = ((content_w - center_w) * 0.5).max(0.0);
                        ui.horizontal(|ui| {
                            ui.add_space(left);
                            ui.vertical(|ui| {
                                ui.set_width(center_w);
                                ui.add_space(34.0);
                                ui.horizontal(|ui| {
                                    let (orb, _) = ui.allocate_exact_size(Vec2::splat(68.0), Sense::hover());
                                    ui.painter().rect_filled(orb, CornerRadius::same(20), PRIMARY);
                                    theme::draw_logo_at(ui.painter(), Rect::from_center_size(orb.center(), Vec2::splat(44.0)));
                                    ui.add_space(14.0);
                                    ui.vertical(|ui| {
                                        ui.add_space(8.0);
                                        ui.label(theme::bold("还没有项目", 24.0, TEXT));
                                        ui.add_space(3.0);
                                        ui.label(RichText::new("导入已有视频，或者录一段屏幕开始剪辑。").size(12.5).color(Color32::from_rgb(108, 112, 128)));
                                    });
                                });
                                ui.add_space(28.0);
                                ui.horizontal(|ui| {
                                    let cw = (center_w - 16.0) * 0.5;
                                    for (primary, title, desc, cta, is_import) in [
                                        (true, "导入已有视频", "支持一次多选 MP4 / MOV / MKV / WebM 等格式，新视频会按顺序接在同一条时间线上。", "选择视频", true),
                                        (false, "录制屏幕或窗口", "点击自动生成推近运镜，支持麦克风、系统声音与最高 240 fps。", "开始录制", false),
                                    ] {
                                        let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, 190.0), Sense::click());
                                        let bg = if primary { Color32::from_rgb(247, 250, 255) } else if resp.hovered() { Color32::from_rgb(248, 250, 255) } else { SURFACE };
                                        let bd = if resp.hovered() || primary { Color32::from_rgba_unmultiplied(46, 107, 255, if primary { 46 } else { 70 }) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 20) };
                                        ui.painter().rect_filled(r, CornerRadius::same(22), bg);
                                        ui.painter().rect_stroke(r, CornerRadius::same(22), Stroke::new(1.0, bd), egui::StrokeKind::Inside);
                                        let icon_r = Rect::from_min_size(r.min + Vec2::new(22.0, 22.0), Vec2::splat(44.0));
                                        ui.painter().rect_filled(icon_r, CornerRadius::same(14), if primary { PRIMARY } else { PRIMARY_SOFT });
                                        let icol = if primary { Color32::WHITE } else { PRIMARY };
                                        if is_import { icons::upload(ui.painter(), Rect::from_center_size(icon_r.center(), Vec2::splat(20.0)), icol); } else { icons::video(ui.painter(), Rect::from_center_size(icon_r.center(), Vec2::splat(20.0)), icol); }
                                        ui.painter().text(r.min + Vec2::new(22.0, 84.0), Align2::LEFT_CENTER, title, theme::bold_font(16.0), TEXT);
                                        ui.painter().text(r.min + Vec2::new(22.0, 112.0), Align2::LEFT_CENTER, desc, FontId::proportional(11.5), Color32::from_rgb(108, 112, 128));
                                        ui.painter().text(r.left_bottom() + Vec2::new(22.0, -26.0), Align2::LEFT_CENTER, cta, theme::bold_font(12.0), PRIMARY_DARK);
                                        icons::arrow_right(ui.painter(), Rect::from_center_size(r.left_bottom() + Vec2::new(22.0 + 72.0, -26.0), Vec2::splat(13.0)), PRIMARY_DARK);
                                        if resp.clicked() {
                                            if is_import { start_import = true; } else { start_record = true; }
                                        }
                                        ui.add_space(16.0);
                                    }
                                });
                                ui.add_space(30.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(RichText::new("01 导入或录制视频   ·   02 自动运镜、精剪与字幕   ·   03 导出 MP4 成片").size(11.5).color(Color32::from_rgb(138, 141, 153)));
                                });
                            });
                        });
                    }
                    ui.add_space(64.0);
                });
            });
        });

        if open_settings {
            self.settings_modal = Some(0);
            self.rename_focus = false;
        }
        if start_import {
            self.open_import_dialog(false);
        }
        if start_record {
            self.screen = Screen::Record;
            self.record.refresh_sources();
        }
        if let Some(p) = to_rename {
            self.pending_rename = Some((p.id.clone(), p.name.clone()));
            self.rename_focus = true;
        }
        if let Some(id) = to_dup {
            match services::duplicate_project(&self.paths, &id) {
                Ok(p) => {
                    self.toast(format!("已复制为「{}」", p.name), true);
                    self.reload_projects();
                }
                Err(e) => self.toast(format!("复制工程失败：{e}"), false),
            }
        }
        if let Some(id) = to_delete {
            self.pending_delete = Some(id);
        }
        if let Some(id) = to_open {
            self.open_project_by_id(&id);
        }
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
        theme::paint_backdrop(ui);

        // 编辑器弹层标记（原生子窗口会盖住 egui 弹层）
        if let Some(ed) = self.editor.as_mut() {
            ed.modal_open = self.import.is_some() || self.pending_delete.is_some() || self.pending_install.is_some() || self.announcement_open || self.pending_rename.is_some() || self.settings_modal.is_some();
            if ed.modal_open {
                ed.suspend_preview(frame);
            }
        }

        let editor_open = self.editor.is_some();
        let title_ctx = if let Some(ed) = self.editor.as_ref() {
            if ed.project.name.starts_with("星幕") { ed.project.name.clone() } else { format!("星幕 · {}", ed.project.name) }
        } else if self.screen == Screen::Record {
            "新建录制".to_string()
        } else {
            "创作台".to_string()
        };
        self.show_titlebar(ui, &ctx, &title_ctx);

        let mut ed_close = false;
        let mut ed_import = false;
        let mut ed_toast: Option<(String, bool)> = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::TRANSPARENT))
            .show_inside(ui, |ui| {
                if editor_open {
                    if let Some(ed) = self.editor.as_mut() {
                        ed.show(ui, frame);
                        ed_close = ed.close_requested;
                        ed_import = ed.request_import;
                        ed.request_import = false;
                        if ed.settings_requested {
                            ed.settings_requested = false;
                            ed.modal_open = true;
                            self.settings_modal = Some(0);
                        }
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
                        Screen::Home | Screen::Library | Screen::Settings => self.show_home(ui, frame),
                        Screen::Record => self.show_record_page(ui, &ctx),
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

        // 设置弹窗
        if self.settings_modal.is_some() {
            self.show_settings_modal(&ctx, frame);
        }
        if self.scan_candidates.is_some() {
            self.show_scan_modal(&ctx);
        }

        // 全局弹层
        self.show_modals(&ctx);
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

fn paint_dashed_round_border(painter: &egui::Painter, rect: Rect, radius: f32, stroke: Stroke) {
    // 沿圆角矩形周长采样，按固定间隔画虚线。
    let mut pts: Vec<Rect> = Vec::new();
    let _ = pts;
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let x0 = rect.left();
    let x1 = rect.right();
    let y0 = rect.top();
    let y1 = rect.bottom();
    let arc_steps = 16;
    let mut path: Vec<egui::Pos2> = Vec::new();
    // top edge left->right
    let mut x = x0 + r;
    while x <= x1 - r { path.push(egui::pos2(x, y0)); x += 4.0; }
    // top-right corner
    for i in 1..=arc_steps {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_2 * (i as f32 / arc_steps as f32);
        path.push(egui::pos2(x1 - r + r * a.cos(), y0 + r + r * a.sin()));
    }
    // right edge
    let mut y = y0 + r;
    while y <= y1 - r { path.push(egui::pos2(x1, y)); y += 4.0; }
    // bottom-right
    for i in 1..=arc_steps {
        let a = std::f32::consts::FRAC_PI_2 * (i as f32 / arc_steps as f32);
        path.push(egui::pos2(x1 - r + r * a.cos(), y1 - r + r * a.sin()));
    }
    // bottom edge
    let mut x = x1 - r;
    while x >= x0 + r { path.push(egui::pos2(x, y1)); x -= 4.0; }
    // bottom-left
    for i in 1..=arc_steps {
        let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_2 * (i as f32 / arc_steps as f32);
        path.push(egui::pos2(x0 + r + r * a.cos(), y1 - r + r * a.sin()));
    }
    // left edge
    let mut y = y1 - r;
    while y >= y0 + r { path.push(egui::pos2(x0, y)); y -= 4.0; }
    // top-left
    for i in 1..=arc_steps {
        let a = std::f32::consts::PI + std::f32::consts::FRAC_PI_2 * (i as f32 / arc_steps as f32);
        path.push(egui::pos2(x0 + r + r * a.cos(), y0 + r + r * a.sin()));
    }
    // dash pattern by cumulative length
    let mut acc = 0.0f32;
    let mut drawing = true;
    for w in path.windows(2) {
        let seg_len = (w[1] - w[0]).length();
        if drawing {
            painter.line_segment([w[0], w[1]], stroke);
        }
        acc += seg_len;
        if acc >= 8.0 {
            acc = 0.0;
            drawing = !drawing;
        }
    }
}

fn paint_project_card(
    ui: &mut Ui,
    rect: Rect,
    card_w: f32,
    cover_h: f32,
    pj: &Project,
    poster: Option<&egui::TextureHandle>,
    hovered: bool,
    to_open: &mut Option<String>,
    to_delete: &mut Option<String>,
    to_rename: &mut Option<Project>,
    to_dup: &mut Option<String>,
) {
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    if hovered {
        theme::soft_shadow(&painter, rect, 20, 42);
    } else {
        theme::soft_shadow(&painter, rect, 20, 18);
    }
    painter.rect_filled(rect, CornerRadius::same(20), SURFACE);
    let cover_rect = Rect::from_min_size(rect.min, Vec2::new(card_w, cover_h));
    let top_radius = CornerRadius { nw: 20, ne: 20, sw: 0, se: 0 };
    if let Some(tex) = poster {
        paint_cover_corners(ui, cover_rect, tex, top_radius);
    } else {
        painter.rect_filled(cover_rect, top_radius, Color32::from_rgb(233, 239, 250));
        theme::draw_logo_at(&painter, Rect::from_center_size(cover_rect.center() - Vec2::new(0.0, 12.0), Vec2::splat(40.0)));
        painter.text(cover_rect.center() + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, theme::truncate(&pj.name, 18), theme::bold_font(12.0), PRIMARY_DARK);
    }
    // 顶部画幅 / 剪辑数
    let ratio_txt = pj.scene.ratio.clone();
    let rg = painter.layout_no_wrap(ratio_txt, FontId::proportional(10.5), Color32::from_rgb(36, 84, 199));
    let ratio_rect = Rect::from_min_size(cover_rect.min + Vec2::new(10.0, 10.0), rg.size() + Vec2::new(14.0, 6.0));
    painter.rect_filled(ratio_rect, CornerRadius::same(255), Color32::from_rgba_unmultiplied(255, 255, 255, 232));
    painter.galley(ratio_rect.center() - rg.size() * 0.5, rg, PRIMARY_DARK);
    let stops = pj.segments.len().saturating_sub(1);
    if stops > 0 {
        let txt = format!("{} 处剪辑", stops);
        let g = painter.layout_no_wrap(txt, FontId::proportional(10.5), Color32::from_rgb(36, 84, 199));
        let r = Rect::from_min_size(ratio_rect.right_top() + Vec2::new(6.0, 0.0), g.size() + Vec2::new(14.0, 6.0));
        painter.rect_filled(r, CornerRadius::same(255), Color32::from_rgba_unmultiplied(255, 255, 255, 232));
        painter.galley(r.center() - g.size() * 0.5, g, PRIMARY_DARK);
    }
    // 底部时长与播放圆钮
    let dur_txt = theme::format_duration_short(timeline_duration(pj));
    let dg = painter.layout_no_wrap(dur_txt, FontId::monospace(10.5), Color32::from_rgb(36, 84, 199));
    let dur_rect = Rect::from_min_size(egui::pos2(cover_rect.left() + 12.0, cover_rect.bottom() - 28.0), dg.size() + Vec2::new(14.0, 7.0));
    painter.rect_filled(dur_rect, CornerRadius::same(7), Color32::from_rgba_unmultiplied(238, 240, 244, 236));
    painter.galley(dur_rect.center() - dg.size() * 0.5, dg, PRIMARY_DARK);
    let play_rect = Rect::from_center_size(cover_rect.right_bottom() - Vec2::new(26.0, 24.0), Vec2::splat(30.0));
    painter.circle_filled(play_rect.center(), 15.0, PRIMARY);
    icons::play(&painter, Rect::from_center_size(play_rect.center() + Vec2::new(1.0, 0.0), Vec2::splat(14.0)), Color32::WHITE);

    // 文本区域
    let meta_top = cover_rect.bottom();
    painter.text(egui::pos2(rect.left() + 14.0, meta_top + 14.0), Align2::LEFT_TOP, theme::truncate(&pj.name, 20), theme::bold_font(14.0), TEXT);
    let sub_y = meta_top + 39.0;
    icons::clock(&painter, Rect::from_center_size(egui::pos2(rect.left() + 21.0, sub_y), Vec2::splat(12.0)), Color32::from_rgb(138, 141, 153));
    let click_n = pj.clicks.iter().filter(|c| c.enabled).count();
    let date = pj.updated_at.get(0..10).unwrap_or("");
    let sub = format!("{}  ·  {} 次点击运镜", date, click_n);
    painter.text(egui::pos2(rect.left() + 31.0, sub_y), Align2::LEFT_CENTER, sub, FontId::proportional(11.0), Color32::from_rgb(138, 141, 153));
    let line_y = meta_top + 70.0;
    painter.line_segment([egui::pos2(rect.left() + 14.0, line_y), egui::pos2(rect.right() - 14.0, line_y)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 16)));
    let foot_y = meta_top + 90.0;
    painter.text(egui::pos2(rect.left() + 14.0, foot_y), Align2::LEFT_CENTER, "继续剪辑", theme::bold_font(11.5), PRIMARY_DARK);
    icons::arrow_right(&painter, Rect::from_center_size(egui::pos2(rect.left() + 74.0, foot_y), Vec2::splat(12.0)), PRIMARY_DARK);

    // 右下方工具按钮
    let del_rect = Rect::from_min_size(egui::pos2(rect.right() - 14.0 - 44.0, foot_y - 13.0), Vec2::new(44.0, 26.0));
    let ren_rect = Rect::from_min_size(egui::pos2(del_rect.left() - 54.0, foot_y - 13.0), Vec2::new(52.0, 26.0));
    let dup_rect = Rect::from_min_size(egui::pos2(ren_rect.left() - 46.0, foot_y - 13.0), Vec2::new(44.0, 26.0));
    let ptr = ui.ctx().pointer_hover_pos().or_else(|| ui.ctx().pointer_interact_pos());
    let del_hover = ptr.map(|q| del_rect.contains(q)).unwrap_or(false);
    let ren_hover = ptr.map(|q| ren_rect.contains(q)).unwrap_or(false);
    let dup_hover = ptr.map(|q| dup_rect.contains(q)).unwrap_or(false);
    if del_hover {
        painter.rect_filled(del_rect, CornerRadius::same(8), Color32::from_rgba_unmultiplied(194, 54, 41, 20));
    }
    if ren_hover || dup_hover {
        painter.rect_filled(if ren_hover { ren_rect } else { dup_rect }, CornerRadius::same(8), Color32::from_rgb(241, 244, 250));
    }
    let tool_c = Color32::from_rgb(138, 141, 153);
    icons::trash(&painter, Rect::from_center_size(egui::pos2(del_rect.left() + 11.0, foot_y), Vec2::splat(11.0)), if del_hover { DANGER } else { tool_c });
    painter.text(egui::pos2(del_rect.left() + 19.0, foot_y), Align2::LEFT_CENTER, "删除", FontId::proportional(10.5), if del_hover { DANGER } else { tool_c });
    icons::pencil(&painter, Rect::from_center_size(egui::pos2(ren_rect.left() + 11.0, foot_y), Vec2::splat(11.0)), if ren_hover { PRIMARY_DARK } else { tool_c });
    painter.text(egui::pos2(ren_rect.left() + 19.0, foot_y), Align2::LEFT_CENTER, "重命名", FontId::proportional(10.5), if ren_hover { PRIMARY_DARK } else { tool_c });
    icons::copy(&painter, Rect::from_center_size(egui::pos2(dup_rect.left() + 11.0, foot_y), Vec2::splat(11.0)), if dup_hover { PRIMARY_DARK } else { tool_c });
    painter.text(egui::pos2(dup_rect.left() + 19.0, foot_y), Align2::LEFT_CENTER, "复制", FontId::proportional(10.5), if dup_hover { PRIMARY_DARK } else { tool_c });

    let border = if hovered { Color32::from_rgba_unmultiplied(46, 107, 255, 72) } else { Color32::from_rgba_unmultiplied(24, 24, 22, 18) };
    painter.rect_stroke(rect, CornerRadius::same(20), Stroke::new(1.0, border), egui::StrokeKind::Inside);

    if ui.interact(rect, ui.id().with(("card_open", &pj.id)), Sense::click()).clicked() {
        let pointer = ui.ctx().pointer_interact_pos();
        if pointer.map(|q| del_rect.contains(q)).unwrap_or(false) {
            *to_delete = Some(pj.id.clone());
        } else if pointer.map(|q| ren_rect.contains(q)).unwrap_or(false) {
            *to_rename = Some(pj.clone());
        } else if pointer.map(|q| dup_rect.contains(q)).unwrap_or(false) {
            *to_dup = Some(pj.id.clone());
        } else {
            *to_open = Some(pj.id.clone());
        }
    }
}

fn paint_cover_corners(ui: &mut Ui, rect: Rect, tex: &egui::TextureHandle, corners: CornerRadius) {
    let mut uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    let img = tex.size_vec2();
    let img_ratio = img.x / img.y.max(1.0);
    let rect_ratio = rect.width() / rect.height().max(1.0);
    if img_ratio > rect_ratio {
        let visible = rect_ratio / img_ratio;
        let pad = (1.0 - visible) * 0.5;
        uv.min.x = pad;
        uv.max.x = 1.0 - pad;
    } else {
        let visible = img_ratio / rect_ratio;
        let pad = (1.0 - visible) * 0.5;
        uv.min.y = pad;
        uv.max.y = 1.0 - pad;
    }
    let image = egui::Image::new(egui::load::SizedTexture::new(tex.id(), rect.size())).uv(uv).corner_radius(corners);
    ui.put(rect, image);
}
