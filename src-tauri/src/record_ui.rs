//! 录制页与录制悬浮岛（原生多视口实现）。

use crate::app::StarVeilApp;
use crate::input_hook::EventSink;
use crate::model::*;
use crate::recorder::{self, RecordingSession};
use crate::sources;
use crate::theme::{self, *};
use crate::timeline::timeline_duration;
use eframe::egui::{self, Align, Align2, CentralPanel, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea, Stroke, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RecordPhase {
    Setup,
    Countdown,
    Starting,
    Recording,
    Stopping,
}

#[derive(Clone, Copy, Debug)]
pub enum IslandAction {
    TogglePause,
    Mark,
    Stop,
}

#[derive(Clone)]
pub struct IslandShared {
    pub elapsed: f64,
    pub paused: bool,
    pub clicks: usize,
    pub markers: usize,
    pub title: String,
    pub target: String,
    pub res: String,
    pub state: String,
}

pub struct RecordState {
    pub sources: Option<SourceList>,
    pub kind: String,
    pub monitor_index: u32,
    pub hwnd: Option<i64>,
    pub fps: u32,
    pub crf: u32,
    pub mic: bool,
    pub system_audio: bool,
    pub clicks: bool,
    pub hide_window: bool,
    pub countdown_secs: u32,
    pub title: String,
    pub island_position: String,
    pub phase: RecordPhase,
    pub session: Option<RecordingSession>,
    pub snapshot: Option<RecordingSnapshot>,
    pub events: Arc<Mutex<Vec<RecordingEvent>>>,
    pub sink: EventSink,
    pub island_actions: Arc<Mutex<Vec<IslandAction>>>,
    pub island_shared: Arc<Mutex<IslandShared>>,
    pub countdown_left: f64,
    pub last_tick: Instant,
    pub error: Option<String>,
    pub setup_synced: bool,
    pub window_hidden: bool,
    pub saved_pos: Option<egui::Pos2>,
    pub target_label: String,
    pub res_label: String,
}

impl RecordState {
    pub fn new() -> Self {
        let events: Arc<Mutex<Vec<RecordingEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let ev2 = events.clone();
        let sink: EventSink = Arc::new(move |ev| {
            ev2.lock().push(ev);
        });
        Self {
            sources: None,
            kind: "monitor".into(),
            monitor_index: 0,
            hwnd: None,
            fps: 30,
            crf: 18,
            mic: true,
            system_audio: true,
            clicks: true,
            hide_window: true,
            countdown_secs: 3,
            title: String::new(),
            island_position: "top-center".into(),
            phase: RecordPhase::Setup,
            session: None,
            snapshot: None,
            events,
            sink,
            island_actions: Arc::new(Mutex::new(Vec::new())),
            island_shared: Arc::new(Mutex::new(IslandShared {
                elapsed: 0.0,
                paused: false,
                clicks: 0,
                markers: 0,
                title: String::new(),
                target: String::new(),
                res: String::new(),
                state: "preparing".into(),
            })),
            countdown_left: 0.0,
            last_tick: Instant::now(),
            error: None,
            setup_synced: false,
            window_hidden: false,
            saved_pos: None,
            target_label: String::new(),
            res_label: String::new(),
        }
    }

    pub fn refresh_sources(&mut self) {
        let list = sources::list_sources();
        if let Some(m) = list.monitors.first() {
            if !list.monitors.iter().any(|x| x.index == self.monitor_index) {
                self.monitor_index = m.index;
            }
        }
        if self.hwnd.is_none() {
            if let Some(w) = list.windows.first() {
                self.hwnd = Some(w.hwnd);
            }
        }
        self.sources = Some(list);
    }

    pub fn sync_from_settings(&mut self, settings: &crate::settings::AppSettings) {
        if self.setup_synced {
            return;
        }
        self.setup_synced = true;
        self.fps = settings.record_fps;
        self.crf = settings.record_crf;
        self.mic = settings.record_mic;
        self.system_audio = settings.record_system_audio;
        self.clicks = settings.record_clicks;
        self.hide_window = settings.record_hide_window;
        self.island_position = settings.island_position.clone();
    }

    fn selected_target(&self) -> (String, String, Option<u32>, Option<i64>) {
        let Some(list) = self.sources.as_ref() else {
            return ("屏幕".into(), String::new(), Some(self.monitor_index), None);
        };
        if self.kind == "window" {
            if let Some(w) = list.windows.iter().find(|w| Some(w.hwnd) == self.hwnd) {
                return (
                    theme::truncate(&w.title, 26),
                    format!("{}×{}", w.width, w.height),
                    None,
                    Some(w.hwnd),
                );
            }
            if let Some(w) = list.windows.first() {
                return (
                    theme::truncate(&w.title, 26),
                    format!("{}×{}", w.width, w.height),
                    None,
                    Some(w.hwnd),
                );
            }
            return ("未选择窗口".into(), String::new(), None, None);
        }
        if let Some(m) = list.monitors.iter().find(|m| m.index == self.monitor_index) {
            return (m.name.clone(), format!("{}×{}", m.width, m.height), Some(m.index), None);
        }
        ("显示器".into(), String::new(), Some(self.monitor_index), None)
    }

}

pub fn prepare_start(app: &mut StarVeilApp, ctx: &egui::Context) {
    let rec = &mut app.record;
    rec.error = None;
    if rec.kind == "window" && rec.hwnd.is_none() {
        rec.error = Some("请选择一个要录制的窗口".into());
        return;
    }
    let (target, res, mon, hw) = rec.selected_target();
    if res.is_empty() {
        rec.error = Some("没有可用的录制目标，请点击刷新。".into());
        return;
    }
    if rec.kind == "monitor" && mon.is_none() {
        rec.error = Some("请选择一个显示器".into());
        return;
    }
    rec.target_label = target;
    rec.res_label = res;
    rec.monitor_index = mon.unwrap_or(rec.monitor_index);
    if rec.kind == "window" {
        rec.hwnd = hw;
    }
    rec.countdown_left = rec.countdown_secs as f64;
    rec.last_tick = Instant::now();
    if rec.countdown_secs > 0 {
        rec.phase = RecordPhase::Countdown;
    } else {
        begin_start(app, ctx);
    }
}

pub fn begin_start(app: &mut StarVeilApp, ctx: &egui::Context) {
    let rec = &mut app.record;
    rec.phase = RecordPhase::Starting;
    let events = rec.events.clone();
    let ctx2 = ctx.clone();
    let sink: EventSink = Arc::new(move |ev| {
        events.lock().push(ev);
        ctx2.request_repaint();
    });
    rec.sink = sink.clone();
    let req = RecordRequest {
        kind: rec.kind.clone(),
        monitor_index: if rec.kind == "monitor" { Some(rec.monitor_index) } else { None },
        hwnd: if rec.kind == "window" { rec.hwnd } else { None },
        fps: rec.fps,
        crf: rec.crf,
        mic: rec.mic,
        system_audio: rec.system_audio,
        clicks: rec.clicks,
        title: rec.title.trim().to_string(),
        target_label: rec.target_label.clone(),
        res_label: rec.res_label.clone(),
    };
    match recorder::start_recording(&app.paths, &req, sink) {
        Ok(session) => {
            let snap = recorder::snapshot(&session);
            let rec = &mut app.record;
            rec.snapshot = Some(snap);
            rec.session = Some(session);
            rec.phase = RecordPhase::Recording;
            rec.error = None;
            rec.events.lock().clear();
            rec.island_actions.lock().clear();
            if rec.hide_window {
                let cur = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
                rec.saved_pos = cur;
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(-32000.0, -32000.0)));
                rec.window_hidden = true;
            }
            ctx.request_repaint();
        }
        Err(e) => {
            let rec = &mut app.record;
            rec.phase = RecordPhase::Setup;
            rec.error = Some(e);
        }
    }
}

pub fn finish_record(app: &mut StarVeilApp) {
    let Some(session) = app.record.session.take() else { return };
    app.record.phase = RecordPhase::Stopping;
    let sink = app.record.sink.clone();
    match recorder::stop_recording(session, &sink) {
        Ok(project) => {
            let was_editor = app.editor.is_some();
            if was_editor {
                app.close_editor();
            }
            app.screen = crate::app::Screen::Home;
            app.reload_projects();
            app.open_editor(project);
            app.toast("录制完成，已生成工程", true);
        }
        Err(e) => {
            app.toast(format!("录制合成失败：{e}"), false);
        }
    }
    let rec = &mut app.record;
    rec.phase = RecordPhase::Setup;
    rec.session = None;
    rec.snapshot = None;
    rec.window_hidden = false;
}

impl RecordState {
    pub fn toggle_pause(&mut self) {
        let Some(session) = self.session.as_ref() else { return };
        let paused = !session.paused.load(std::sync::atomic::Ordering::Relaxed);
        recorder::pause_recording(session, paused, &self.sink);
        if let Some(s) = self.snapshot.as_mut() {
            s.paused = paused;
        }
    }

    pub fn add_marker(&mut self) {
        if let Some(session) = self.session.as_ref() {
            recorder::add_marker(session, &self.sink);
        }
    }

    pub fn cancel(&mut self, _app: &mut StarVeilApp) {
        if let Some(session) = self.session.take() {
            recorder::cancel_recording(session);
        }
        self.phase = RecordPhase::Setup;
        self.snapshot = None;
        self.window_hidden = false;
    }
}

pub fn pump_record(app: &mut StarVeilApp, ctx: &egui::Context) {
    if app.record.phase == RecordPhase::Countdown {
        let now = Instant::now();
        let dt = now.duration_since(app.record.last_tick).as_secs_f64();
        app.record.last_tick = now;
        app.record.countdown_left -= dt;
        if app.record.countdown_left <= 0.0 {
            begin_start(app, ctx);
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }
    if app.record.phase == RecordPhase::Recording {
        let evs = {
            let mut q = app.record.events.lock();
            std::mem::take(&mut *q)
        };
        for ev in evs {
            match ev.kind.as_str() {
                "click" => {
                    if let Some(c) = ev.count {
                        if let Some(s) = app.record.snapshot.as_mut() {
                            s.clicks = c;
                        }
                    }
                }
                "marker" => {
                    if let Some(c) = ev.count {
                        if let Some(s) = app.record.snapshot.as_mut() {
                            s.markers = c;
                        }
                    }
                }
                "paused" => {
                    if let Some(p) = ev.paused {
                        if let Some(s) = app.record.snapshot.as_mut() {
                            s.paused = p;
                        }
                    }
                }
                "error" => {
                    if let Some(m) = ev.message {
                        app.record.error = Some(m);
                    }
                }
                _ => {}
            }
        }
        let actions: Vec<IslandAction> = {
            let mut q = app.record.island_actions.lock();
            std::mem::take(&mut *q)
        };
        for a in actions {
            match a {
                IslandAction::TogglePause => app.record.toggle_pause(),
                IslandAction::Mark => app.record.add_marker(),
                IslandAction::Stop => {
                    let saved = if app.record.window_hidden { app.record.saved_pos } else { None };
                    finish_record(app);
                    if let Some(p) = saved {
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(p));
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                    }
                }
            }
        }
        if let Some(sess) = app.record.session.as_ref() {
            app.record.snapshot = Some(recorder::snapshot(sess));
        }
        if let Some(snap) = app.record.snapshot.as_ref() {
            let mut sh = app.record.island_shared.lock();
            sh.elapsed = snap.elapsed;
            sh.paused = snap.paused;
            sh.clicks = snap.clicks;
            sh.markers = snap.markers;
            sh.title = snap.title.clone();
            sh.target = snap.target_label.clone();
            sh.res = snap.res_label.clone();
            sh.state = "recording".into();
        }
        ctx.request_repaint_after(Duration::from_millis(60));
    }
}

impl StarVeilApp {
    pub fn show_record_page(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        self.record.sync_from_settings(&self.settings);
        if self.record.sources.is_none() {
            self.record.refresh_sources();
        }
        if self.record.phase == RecordPhase::Recording && !self.record.window_hidden {
            self.show_recording_active(ui, ctx);
            return;
        }
        if self.record.phase == RecordPhase::Countdown {
            self.show_countdown(ui, ctx);
            return;
        }
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(22.0);
            let w = 820.0_f32.min(ui.available_width() - 40.0);
            let left = ((ui.available_width() - w) * 0.5).max(20.0);
            ui.horizontal(|ui| {
                ui.add_space(left);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.label(theme::bold("STARVEIL · 录制", 11.5, PRIMARY));
                    ui.add_space(4.0);
                    ui.label(theme::bold("录制屏幕", 30.0, TEXT));
                    ui.label(RichText::new("开始后主窗口会自动收起，只在屏幕上方（或你选的位置）保留一个小悬浮岛。").size(13.5).color(MUTED));
                    ui.add_space(20.0);

                    if let Some(e) = self.record.error.clone() {
                        Frame::new().fill(DANGER_SOFT).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(12)).show(ui, |ui| {
                            ui.label(RichText::new(e).color(DANGER).size(13.0));
                        });
                        ui.add_space(10.0);
                    }

                    // 来源卡片
                    theme::card().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            theme::section_title(ui, "录制来源");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::soft_button(ui, "刷新").clicked() {
                                    self.record.refresh_sources();
                                }
                            });
                        });
                        ui.add_space(6.0);
                        let mut kind = self.record.kind.clone();
                        if theme::segmented(ui, &mut kind, &[("monitor", "整个屏幕"), ("window", "指定窗口")]) {
                            self.record.kind = kind;
                        }
                        ui.add_space(8.0);
                        if self.record.kind == "monitor" {
                            let monitors = self.record.sources.as_ref().map(|s| s.monitors.clone()).unwrap_or_default();
                            if monitors.is_empty() {
                                ui.label(RichText::new("没有检测到可用显示器（屏幕捕获仅支持 Windows 桌面端）。").color(MUTED).size(13.0));
                            } else {
                                let cols = 2.max((ui.available_width() / 260.0).floor() as usize);
                                egui::Grid::new("monitor_grid").num_columns(cols).spacing([10.0, 10.0]).show(ui, |ui| {
                                    for (i, m) in monitors.iter().enumerate() {
                                        let sel = self.record.monitor_index == m.index;
                                        let (rect, resp) = ui.allocate_exact_size(Vec2::new((ui.available_width() - 10.0 * (cols as f32 - 1.0)) / cols as f32, 62.0), egui::Sense::click());
                                        ui.painter().rect(rect, CornerRadius::same(12), if sel { PRIMARY_SOFT } else { SURFACE_SOFT }, Stroke::new(if sel { 1.5 } else { 1.0 }, if sel { PRIMARY } else { BORDER }), egui::StrokeKind::Inside);
                                        ui.painter().text(rect.min + Vec2::new(14.0, 20.0), Align2::LEFT_CENTER, &m.name, FontId::proportional(14.0), TEXT);
                                        ui.painter().text(rect.min + Vec2::new(14.0, 43.0), Align2::LEFT_CENTER, format!("{}×{} · 显示器 {}", m.width, m.height, m.index + 1), FontId::proportional(12.0), MUTED);
                                        if resp.clicked() {
                                            self.record.monitor_index = m.index;
                                        }
                                        if (i + 1) % cols == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });
                            }
                        } else {
                            let windows = self.record.sources.as_ref().map(|s| s.windows.clone()).unwrap_or_default();
                            if windows.is_empty() {
                                ui.label(RichText::new("没有检测到可录制的窗口（屏幕捕获仅支持 Windows 桌面端）。").color(MUTED).size(13.0));
                            } else {
                                ScrollArea::vertical().max_height(230.0).auto_shrink([false, false]).show(ui, |ui| {
                                    for w in windows.iter() {
                                        let sel = self.record.hwnd == Some(w.hwnd);
                                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), egui::Sense::click());
                                        ui.painter().rect(rect, CornerRadius::same(10), if sel { PRIMARY_SOFT } else { SURFACE_SOFT }, Stroke::new(if sel { 1.5 } else { 1.0 }, if sel { PRIMARY } else { BORDER }), egui::StrokeKind::Inside);
                                        ui.painter().text(rect.min + Vec2::new(14.0, 17.0), Align2::LEFT_CENTER, theme::truncate(&w.title, 56), FontId::proportional(13.5), TEXT);
                                        ui.painter().text(rect.min + Vec2::new(14.0, 35.0), Align2::LEFT_CENTER, format!("{} · {}×{}", w.process, w.width, w.height), FontId::proportional(11.5), MUTED);
                                        if resp.clicked() {
                                            self.record.hwnd = Some(w.hwnd);
                                        }
                                        ui.add_space(6.0);
                                    }
                                });
                            }
                        }
                    });
                    ui.add_space(12.0);

                    // 设置卡片
                    theme::card().show(ui, |ui| {
                        theme::section_title(ui, "录制设置");
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("帧率").size(13.5).color(TEXT));
                            ui.add_space(8.0);
                            ui.label(RichText::new(format!("{} fps", self.record.fps)).size(13.0).color(MUTED));
                        });
                        ui.add_space(2.0);
                        ui.spacing_mut().slider_width = 520.0;
                        ui.add(egui::Slider::new(&mut self.record.fps, 15..=240).show_value(false));
                        ui.horizontal_wrapped(|ui| {
                            for preset in [24u32, 30, 50, 60, 90, 120, 144, 165, 180, 185, 240] {
                                if theme::pill(ui, &preset.to_string(), self.record.fps == preset).clicked() {
                                    self.record.fps = preset;
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("画质").size(13.5).color(TEXT));
                            ui.add_space(8.0);
                            let mut q = self.record.crf.to_string();
                            if theme::segmented(ui, &mut q, &[("22", "标准"), ("18", "精细"), ("14", "无损")]) {
                                if let Ok(v) = q.parse::<u32>() {
                                    self.record.crf = v;
                                }
                            }
                            ui.add_space(18.0);
                            ui.label(RichText::new("倒计时").size(13.5).color(TEXT));
                            ui.add_space(8.0);
                            let mut cd = self.record.countdown_secs.to_string();
                            if theme::segmented(ui, &mut cd, &[("0", "关闭"), ("3", "3 秒"), ("5", "5 秒")]) {
                                if let Ok(v) = cd.parse::<u32>() {
                                    self.record.countdown_secs = v;
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        let mut changed = false;
                        changed |= theme::switch_row(ui, "麦克风", "录制时同时采集麦克风声音，并合成进成片。", &mut self.record.mic);
                        changed |= theme::switch_row(ui, "系统声音", "采集电脑正在播放的声音（Windows 10 2004 及以上）。", &mut self.record.system_audio);
                        changed |= theme::switch_row(ui, "记录鼠标点击", "自动记录点击位置与时间，剪辑时可生成运镜和点击涟漪。", &mut self.record.clicks);
                        changed |= theme::switch_row(ui, "录制时收起主窗口", "开始录制后隐藏星幕主窗口，只保留悬浮岛，避免把自己录进画面。", &mut self.record.hide_window);
                        if changed {
                            self.settings.record_fps = self.record.fps;
                            self.settings.record_crf = self.record.crf;
                            self.settings.record_mic = self.record.mic;
                            self.settings.record_system_audio = self.record.system_audio;
                            self.settings.record_clicks = self.record.clicks;
                            self.settings.record_hide_window = self.record.hide_window;
                            self.settings.save(&self.paths);
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("工程名称").size(13.5).color(TEXT));
                            ui.add_space(10.0);
                            ui.add(egui::TextEdit::singleline(&mut self.record.title).hint_text("留空自动生成，例如 录制_20270101_1530").desired_width(360.0));
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("悬浮岛位置").size(13.5).color(TEXT));
                            ui.add_space(10.0);
                            let cur = match self.record.island_position.as_str() {
                                "top-left" => "左上角",
                                "top-right" => "右上角",
                                "bottom-center" => "底部居中",
                                _ => "顶部居中",
                            };
                            egui::ComboBox::from_id_salt("island_pos")
                                .selected_text(cur)
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    for (v, l) in [("top-center", "顶部居中"), ("top-left", "左上角"), ("top-right", "右上角"), ("bottom-center", "底部居中")] {
                                        if ui.selectable_label(self.record.island_position == v, l).clicked() {
                                            self.record.island_position = v.to_string();
                                            self.settings.island_position = v.to_string();
                                            self.settings.save(&self.paths);
                                        }
                                    }
                                });
                            ui.label(RichText::new("录制时可用鼠标拖动悬浮岛，位置会记住。").size(12.0).color(FAINT));
                        });
                    });
                    ui.add_space(16.0);

                    let (target, res, _, _) = self.record.selected_target();
                    ui.horizontal(|ui| {
                        let enabled = self.record.sources.as_ref().map(|s| {
                            if self.record.kind == "monitor" { !s.monitors.is_empty() } else { !s.windows.is_empty() }
                        }).unwrap_or(false);
                        ui.add_enabled_ui(enabled, |ui| {
                            if theme::primary_button_sized(ui, "● 开始录制", 170.0, 42.0).clicked() {
                                prepare_start(self, ctx);
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(RichText::new(format!("将录制：{target}　{res}　{} fps", self.record.fps)).size(12.5).color(MUTED));
                    });
                    ui.add_space(8.0);
                    ui.label(RichText::new("开始后主窗口会自动隐藏，屏幕上方出现可暂停 / 标记 / 停止的小悬浮岛；保存时自动合成可编辑工程。").size(12.0).color(FAINT));
                    ui.add_space(24.0);
                });
            });
        });
    }

    fn show_countdown(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let n = self.record.countdown_left.ceil().max(1.0) as u32;
        ui.centered_and_justified(|ui| {
            theme::card().inner_margin(Margin::same(34)).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("准备录制").size(16.0).color(MUTED));
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("{n}")).strong().size(84.0).color(PRIMARY));
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("{}　{}", self.record.target_label, self.record.res_label)).size(13.5).color(MUTED));
                    ui.add_space(16.0);
                    if theme::secondary_button(ui, "取消").clicked() {
                        self.record.phase = RecordPhase::Setup;
                    }
                });
            });
        });
    }

    fn show_recording_active(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        ui.centered_and_justified(|ui| {
            theme::card().inner_margin(Margin::same(30)).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(theme::bold("● 正在录制", 16.0, DANGER));
                    ui.add_space(8.0);
                    let snap = self.record.snapshot.clone();
                    let elapsed = snap.as_ref().map(|s| s.elapsed).unwrap_or(0.0);
                    let paused = snap.as_ref().map(|s| s.paused).unwrap_or(false);
                    ui.label(theme::bold(&format_time(elapsed), 54.0, TEXT));
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("{}　{}", self.record.target_label, self.record.res_label)).size(13.0).color(MUTED));
                    ui.add_space(14.0);
                    if paused {
                        theme::chip(ui, "已暂停", WARN, WARN_SOFT);
                    }
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if theme::secondary_button(ui, if paused { "继续录制" } else { "暂停" }).clicked() {
                            self.record.toggle_pause();
                        }
                        if theme::secondary_button(ui, "标记").clicked() {
                            self.record.add_marker();
                        }
                        if theme::danger_button(ui, "停止并保存").clicked() {
                            let saved = if self.record.window_hidden { self.record.saved_pos } else { None };
                            finish_record(self);
                            if let Some(p) = saved {
                                ui.ctx().send_viewport_cmd(ViewportCommand::OuterPosition(p));
                                ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
                            }
                        }
                    });
                });
            });
        });
    }
}

/// 绘制悬浮岛（仅在录制中调用）。
pub fn show_island(ctx: &egui::Context, app: &StarVeilApp) {
    if app.record.phase != RecordPhase::Recording {
        return;
    }
    let shared = app.record.island_shared.lock().clone();
    let actions = app.record.island_actions.clone();
    let w = 452.0_f32;
    let h = 64.0_f32;
    let screen = ctx.content_rect().size();
    let mon = ctx.input(|i| i.viewport().monitor_size).unwrap_or(screen);
    let pos = match app.record.island_position.as_str() {
        "top-left" => [18.0, 22.0],
        "top-right" => [(mon.x - w - 18.0).max(0.0), 22.0],
        "bottom-center" => [((mon.x - w) * 0.5).max(0.0), (mon.y - h - 54.0).max(0.0)],
        _ => [((mon.x - w) * 0.5).max(0.0), 18.0],
    };
    let id = ViewportId::from_hash_of("starveil-record-island");
    let builder = ViewportBuilder::default()
        .with_title("星幕录制")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_always_on_top()
        .with_inner_size([w, h])
        .with_position([pos[0], pos[1]]);
    let shared2 = shared.clone();
    ctx.show_viewport_immediate(id, builder, |ui, _class| {
        draw_island_ui(ui, &shared2, &actions);
    });
}

fn draw_island_ui(ui: &mut Ui, shared: &IslandShared, actions: &Arc<Mutex<Vec<IslandAction>>>) {
    let frame = Frame::new()
        .fill(Color32::from_rgba_unmultiplied(16, 19, 27, 246))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::symmetric(14, 8))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26)));
    CentralPanel::default().frame(frame).show_inside(ui, |ui| {
        ui.set_height(48.0);
        ui.horizontal_centered(|ui| {
            // 拖动区域
            let drag = ui.interact(ui.max_rect(), ui.id().with("island_drag_zone"), egui::Sense::drag());
            if drag.drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }
            let dot = if shared.paused { Color32::from_rgb(255, 190, 70) } else { Color32::from_rgb(255, 82, 90) };
            let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 6.0, dot);
            ui.add_space(4.0);
            ui.label(RichText::new(format_time(shared.elapsed)).strong().size(21.0).color(Color32::WHITE));
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                let title = if shared.paused { "已暂停".to_string() } else if shared.title.is_empty() { "正在录制".to_string() } else { shared.title.clone() };
                ui.label(RichText::new(theme::truncate(&title, 20)).size(11.5).color(Color32::from_rgb(226, 232, 244)));
                ui.label(RichText::new(format!("{} · 点击 {} · 标记 {}", theme::truncate(&shared.target, 14), shared.clicks, shared.markers)).size(10.5).color(Color32::from_rgb(150, 160, 180)));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if island_btn(ui, "■ 停止", Color32::from_rgb(226, 70, 78), Color32::WHITE).clicked() {
                    actions.lock().push(IslandAction::Stop);
                }
                ui.add_space(4.0);
                if island_btn(ui, "标记", Color32::from_rgb(48, 54, 70), Color32::from_rgb(230, 235, 245)).clicked() {
                    actions.lock().push(IslandAction::Mark);
                }
                ui.add_space(4.0);
                let label = if shared.paused { "▶ 继续" } else { "II 暂停" };
                if island_btn(ui, label, Color32::from_rgb(48, 54, 70), Color32::from_rgb(230, 235, 245)).clicked() {
                    actions.lock().push(IslandAction::TogglePause);
                }
            });
        });
    });
}

fn island_btn(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).size(12.5).color(fg))
        .fill(bg)
        .corner_radius(CornerRadius::same(10))
        .stroke(Stroke::NONE)
        .min_size(Vec2::new(62.0, 30.0));
    ui.add(btn)
}
