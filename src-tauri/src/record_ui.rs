//! 录制页与录制悬浮岛（原生多视口实现）。

use crate::app::StarVeilApp;
use crate::input_hook::EventSink;
use crate::icons;
use crate::model::*;
use crate::recorder::{self, RecordingSession};
use crate::sources;
use crate::theme::{self, *};
use crate::timeline::timeline_duration;
use eframe::egui::{self, Align, Align2, CentralPanel, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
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
    Cancel,
}

pub struct IslandUiState {
    pub expanded: bool,
    pub cancel_armed_until: Option<Instant>,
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
    pub fps: u32,
    pub mic: bool,
    pub system_audio: bool,
    pub error: Option<String>,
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
    pub island_ui: Arc<Mutex<IslandUiState>>,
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
                fps: 30,
                mic: true,
                system_audio: true,
                error: None,
            })),
            island_ui: Arc::new(Mutex::new(IslandUiState { expanded: false, cancel_armed_until: None })),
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
            let was_expanded = {
                let mut ui_state = rec.island_ui.lock();
                let was = ui_state.expanded;
                ui_state.expanded = false;
                ui_state.cancel_armed_until = None;
                was
            };
            if was_expanded {
                ctx.send_viewport_cmd_to(ViewportId::from_hash_of("starveil-record-island"), ViewportCommand::InnerSize(Vec2::new(ISLAND_W, ISLAND_COMPACT_H)));
            }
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

    pub fn cancel(&mut self) {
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
                IslandAction::Cancel => {
                    let saved = if app.record.window_hidden { app.record.saved_pos } else { None };
                    app.record.cancel();
                    app.toast("已放弃本次录制", true);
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
            sh.fps = snap.fps;
            sh.mic = snap.mic;
            sh.system_audio = snap.system_audio;
            sh.error = app.record.error.clone();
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
        let mut go_home = false;
        let mut dirty = false;
        let mut start_now = false;

        ScrollArea::vertical().id_salt("record_scroll").auto_shrink([false, false]).show(ui, |ui| {
            let outer = ui.available_width();
            let total = 1228.0_f32.min(outer - 72.0).max(880.0);
            let left_pad = ((outer - total) * 0.5).max(24.0);
            ui.add_space(30.0);
            ui.horizontal(|ui| {
                ui.add_space(left_pad);
                ui.vertical(|ui| {
                    ui.set_width(total);

                    // 标题区
                    let (head_rect, _) = ui.allocate_exact_size(Vec2::new(total, 62.0), Sense::hover());
                    let back_rect = Rect::from_min_size(head_rect.min + Vec2::new(0.0, 8.0), Vec2::splat(34.0));
                    let back_resp = ui.interact(back_rect, ui.id().with("record_back"), Sense::click());
                    ui.painter().rect_filled(back_rect, CornerRadius::same(10), if back_resp.hovered() { Color32::from_rgb(231, 235, 242) } else { Color32::from_rgb(238, 241, 246) });
                    icons::arrow_left(ui.painter(), Rect::from_center_size(back_rect.center(), Vec2::splat(17.0)), TEXT2);
                    if back_resp.clicked() {
                        go_home = true;
                    }
                    ui.painter().text(back_rect.right_center() + Vec2::new(10.0, -9.0), Align2::LEFT_CENTER, "新建录制", theme::bold_font(24.0), TEXT);
                    ui.painter().text(back_rect.right_center() + Vec2::new(11.0, 13.0), Align2::LEFT_CENTER, "选好要录制的画面，星幕会在录屏时同步记录点击与光标位置。", FontId::proportional(11.5), MUTED);
                    let ready_txt = if self.ffmpeg_ok { "● FFmpeg 就绪" } else { "● FFmpeg 不可用" };
                    let rg = ui.painter().layout_no_wrap(ready_txt.to_string(), theme::bold_font(11.5), if self.ffmpeg_ok { SUCCESS } else { DANGER });
                    let rr = Rect::from_min_size(egui::pos2(head_rect.right() - rg.size().x - 26.0, head_rect.top() + 15.0), rg.size() + Vec2::new(18.0, 12.0));
                    ui.painter().rect_filled(rr, CornerRadius::same(255), if self.ffmpeg_ok { SUCCESS_SOFT } else { DANGER_SOFT });
                    ui.painter().galley(rr.center() - rg.size() * 0.5, rg, if self.ffmpeg_ok { SUCCESS } else { DANGER });

                    if let Some(e) = self.record.error.clone() {
                        ui.add_space(6.0);
                        Frame::new().fill(DANGER_SOFT).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(12)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(e).color(DANGER).size(12.5));
                        });
                    }
                    ui.add_space(16.0);

                    let left_w = 742.0_f32.min((total - 20.0) * 0.60);
                    let right_w = total - 20.0 - left_w;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 20.0;
                        // ============ 左列 ============
                        ui.vertical(|ui| {
                            ui.set_width(left_w);
                            Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(20)).inner_margin(Margin::same(20)).show(ui, |ui| {
                                ui.set_width(left_w - 40.0);
                                ui.horizontal(|ui| {
                                    ui.label(theme::bold("录制来源", 15.0, TEXT));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let mut kind = self.record.kind.clone();
                                        ui.allocate_ui(Vec2::new(146.0, 30.0), |ui| {
                                            if theme::segmented_pill(ui, &mut kind, &[("monitor".to_string(), "屏幕"), ("window".to_string(), "窗口")]) {
                                                self.record.kind = kind;
                                            }
                                        });
                                        if ui.add(egui::Button::new(RichText::new("刷新").size(11.5).color(MUTED)).frame(false)).clicked() {
                                            self.record.refresh_sources();
                                        }
                                    });
                                });
                                ui.add_space(12.0);
                                if self.record.kind == "monitor" {
                                    let monitors = self.record.sources.as_ref().map(|s| s.monitors.clone()).unwrap_or_default();
                                    if monitors.is_empty() {
                                        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), Sense::hover());
                                        ui.painter().rect(r, CornerRadius::same(14), SURFACE_SOFT, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
                                        ui.painter().text(r.center(), Align2::CENTER_CENTER, "没有检测到可用显示器（屏幕捕获仅支持 Windows 桌面端）。", FontId::proportional(12.5), MUTED);
                                    } else {
                                        for (i, m) in monitors.iter().enumerate() {
                                            let sel = self.record.monitor_index == m.index;
                                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 190.0), Sense::click());
                                            let hovered = resp.hovered();
                                            ui.painter().rect(rect, CornerRadius::same(16), if sel { Color32::from_rgb(242, 247, 255) } else if hovered { Color32::from_rgb(250, 251, 253) } else { SURFACE }, Stroke::new(if sel { 1.5 } else { 1.0 }, if sel { PRIMARY } else { BORDER_STRONG }), egui::StrokeKind::Inside);
                                            let prev = Rect::from_min_size(rect.min + Vec2::new(10.0, 10.0), Vec2::new(rect.width() - 20.0, 122.0));
                                            paint_monitor_preview(ui.painter(), prev, m.width, m.height);
                                            ui.painter().rect_stroke(prev, CornerRadius::same(12), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 90)), egui::StrokeKind::Inside);
                                            if i == 0 {
                                                let (pr, _) = (Rect::from_min_size(prev.min + Vec2::new(10.0, 10.0), Vec2::new(62.0, 22.0)), 0);
                                                ui.painter().rect_filled(pr, CornerRadius::same(255), Color32::from_rgba_unmultiplied(36, 52, 86, 150));
                                                ui.painter().text(pr.center(), Align2::CENTER_CENTER, "主显示器", theme::bold_font(10.0), Color32::WHITE);
                                            }
                                            let res_txt = format!("{} × {}", m.width, m.height);
                                            let rg = ui.painter().layout_no_wrap(res_txt, FontId::proportional(10.5), Color32::WHITE);
                                            let rrect = Rect::from_min_size(prev.right_bottom() - Vec2::new(rg.size().x + 24.0, 28.0), rg.size() + Vec2::new(14.0, 7.0));
                                            ui.painter().rect_filled(rrect, CornerRadius::same(8), Color32::from_rgba_unmultiplied(20, 32, 58, 145));
                                            ui.painter().galley(rrect.center() - rg.size() * 0.5, rg, Color32::WHITE);
                                            if sel {
                                                let cr = prev.right_top() + Vec2::new(-24.0, 24.0);
                                                ui.painter().circle_filled(cr, 12.0, PRIMARY);
                                                icons::check(ui.painter(), Rect::from_center_size(cr, Vec2::splat(14.0)), Color32::WHITE);
                                            }
                                            ui.painter().text(rect.left_bottom() + Vec2::new(18.0, -30.0), Align2::LEFT_CENTER, &m.name, theme::bold_font(13.0), TEXT);
                                            let name_w = ui.painter().layout_no_wrap(m.name.clone(), theme::bold_font(13.0), TEXT).size().x;
                                            let chip_rect = Rect::from_min_size(rect.left_bottom() + Vec2::new(18.0 + name_w + 8.0, -42.0), Vec2::new(58.0, 22.0));
                                            ui.painter().rect_filled(chip_rect, CornerRadius::same(255), PRIMARY_SOFT);
                                            ui.painter().text(chip_rect.center(), Align2::CENTER_CENTER, "主显示器", theme::bold_font(10.0), PRIMARY_DARK);
                                            ui.painter().text(rect.left_bottom() + Vec2::new(18.0, -13.0), Align2::LEFT_CENTER, format!("{}×{}  ·  显示器 {}", m.width, m.height, m.index + 1), FontId::proportional(10.5), MUTED);
                                            if resp.clicked() {
                                                self.record.monitor_index = m.index;
                                            }
                                            ui.add_space(10.0);
                                        }
                                    }
                                } else {
                                    let windows = self.record.sources.as_ref().map(|s| s.windows.clone()).unwrap_or_default();
                                    if windows.is_empty() {
                                        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), Sense::hover());
                                        ui.painter().rect(r, CornerRadius::same(14), SURFACE_SOFT, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
                                        ui.painter().text(r.center(), Align2::CENTER_CENTER, "没有检测到可录制的窗口（屏幕捕获仅支持 Windows 桌面端）。", FontId::proportional(12.5), MUTED);
                                    } else {
                                        ScrollArea::vertical().id_salt("record_windows_scroll").max_height(330.0).auto_shrink([false, false]).show(ui, |ui| {
                                            for w in windows.iter() {
                                                let sel = self.record.hwnd == Some(w.hwnd);
                                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.0), Sense::click());
                                                ui.painter().rect(rect, CornerRadius::same(12), if sel { Color32::from_rgb(242, 247, 255) } else { SURFACE_SOFT }, Stroke::new(if sel { 1.5 } else { 1.0 }, if sel { PRIMARY } else { BORDER }), egui::StrokeKind::Inside);
                                                icons::window(ui.painter(), Rect::from_center_size(rect.left_center() + Vec2::new(24.0, 0.0), Vec2::splat(18.0)), if sel { PRIMARY } else { MUTED });
                                                ui.painter().text(rect.min + Vec2::new(46.0, 19.0), Align2::LEFT_CENTER, theme::truncate(&w.title, 44), theme::bold_font(12.5), TEXT);
                                                ui.painter().text(rect.min + Vec2::new(46.0, 38.0), Align2::LEFT_CENTER, format!("{} · {}×{}", w.process, w.width, w.height), FontId::proportional(10.5), MUTED);
                                                if sel {
                                                    ui.painter().circle_filled(rect.right_center() - Vec2::new(24.0, 0.0), 10.0, PRIMARY);
                                                    icons::check(ui.painter(), Rect::from_center_size(rect.right_center() - Vec2::new(24.0, 0.0), Vec2::splat(12.0)), Color32::WHITE);
                                                }
                                                if resp.clicked() {
                                                    self.record.hwnd = Some(w.hwnd);
                                                }
                                                ui.add_space(6.0);
                                            }
                                        });
                                    }
                                }
                                ui.add_space(12.0);
                                // 蓝色提示条
                                let (tip, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.0), Sense::hover());
                                ui.painter().rect_filled(tip, CornerRadius::same(12), Color32::from_rgb(235, 242, 255));
                                let ic = Rect::from_center_size(tip.left_center() + Vec2::new(24.0, 0.0), Vec2::splat(17.0));
                                if self.record.kind == "monitor" {
                                    icons::monitor(ui.painter(), ic, PRIMARY);
                                    ui.painter().text(tip.min + Vec2::new(44.0, 18.0), Align2::LEFT_CENTER, "整屏录制", theme::bold_font(11.5), PRIMARY_DEEP);
                                    ui.painter().text(tip.min + Vec2::new(44.0, 36.0), Align2::LEFT_CENTER, "屏幕上的所有窗口都会被录下；只想录一个窗口请切到「窗口」。", FontId::proportional(10.5), Color32::from_rgb(62, 92, 158));
                                } else {
                                    icons::window(ui.painter(), ic, PRIMARY);
                                    ui.painter().text(tip.min + Vec2::new(44.0, 18.0), Align2::LEFT_CENTER, "单窗口录制", theme::bold_font(11.5), PRIMARY_DEEP);
                                    ui.painter().text(tip.min + Vec2::new(44.0, 36.0), Align2::LEFT_CENTER, "只录所选窗口的内容，其他窗口和桌面不会被录进去。", FontId::proportional(10.5), Color32::from_rgb(62, 92, 158));
                                }
                                ui.add_space(12.0);
                                // 录制时收起星幕 + 悬浮岛位置
                                Frame::new().fill(Color32::from_rgb(250, 251, 253)).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(14)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let old_hide = self.record.hide_window;
                                    let mut hide = self.record.hide_window;
                                    theme::switch_row(ui, "录制时收起星幕", "开始录制后隐藏主窗口，只保留小悬浮岛，避免把星幕自己录进画面。", &mut hide);
                                    self.record.hide_window = hide;
                                    if hide != old_hide { self.settings.record_hide_window = hide; dirty = true; }
                                    ui.add_space(6.0);
                                    let w = ui.available_width();
                                    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
                                    ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(24, 24, 22, 14));
                                    ui.add_space(10.0);
                                    ui.label(theme::bold("悬浮岛位置", 12.5, TEXT));
                                    ui.add_space(2.0);
                                    ui.label(RichText::new("放在录制屏幕的哪里；录制时也可以按住悬浮岛左侧直接拖动。").size(10.2).color(MUTED));
                                    ui.add_space(8.0);
                                    let mut pos = self.record.island_position.clone();
                                    if theme::segmented_pill(ui, &mut pos, &[("top-center".to_string(), "顶部居中"), ("top-left".to_string(), "左上"), ("left-center".to_string(), "左侧"), ("top-right".to_string(), "右上")]) {
                                        self.record.island_position = pos.clone();
                                        self.settings.island_position = pos;
                                        dirty = true;
                                    }
                                });
                            });
                            ui.add_space(16.0);
                            // 左下方补充说明卡
                            Frame::new().fill(Color32::from_rgb(244, 247, 252)).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 18))).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(16)).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    icons::sparkle(ui.painter(), Rect::from_center_size(ui.cursor().min + Vec2::new(9.0, 10.0), Vec2::splat(16.0)), PRIMARY);
                                    ui.add_space(16.0);
                                    ui.label(theme::bold("录完直接进剪辑台", 12.0, TEXT));
                                });
                                ui.add_space(2.0);
                                ui.label(RichText::new("保存后自动生成可编辑工程：点击位置会变成运镜与点击涟漪，还能继续加字幕、配乐和标题。").size(11.0).color(MUTED));
                            });
                        });

                        // ============ 右列 ============
                        ui.vertical(|ui| {
                            ui.set_width(right_w);
                            Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(20)).inner_margin(Margin::same(20)).show(ui, |ui| {
                                ui.set_width(right_w - 40.0);
                                ui.horizontal(|ui| {
                                    icons::sliders(ui.painter(), Rect::from_center_size(ui.cursor().min + Vec2::new(9.0, 10.0), Vec2::splat(17.0)), PRIMARY);
                                    ui.add_space(18.0);
                                    ui.vertical(|ui| {
                                        ui.label(theme::bold("录制设置", 15.0, TEXT));
                                        ui.label(RichText::new("帧率、画质与声音，都会写进录制原片。").size(10.5).color(MUTED));
                                    });
                                });
                                ui.add_space(12.0);
                                // 帧率
                                ui.horizontal(|ui| {
                                    ui.label(theme::bold("帧率", 12.5, TEXT));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(theme::bold(&format!("{} fps", self.record.fps), 12.5, PRIMARY));
                                    });
                                });
                                ui.add_space(2.0);
                                ui.spacing_mut().slider_width = ui.available_width();
                                ui.add(egui::Slider::new(&mut self.record.fps, 15..=240).show_value(false));
                                ui.add_space(2.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                                    for preset in [24u32, 30, 50, 60, 90, 120, 144, 165, 180, 185, 240] {
                                        let sel = self.record.fps == preset;
                                        let btn = egui::Button::new(theme::bold(preset.to_string(), 10.5, if sel { PRIMARY_DARK } else { TEXT2 }))
                                            .fill(if sel { PRIMARY_SOFT } else { Color32::from_rgb(247, 248, 251) })
                                            .stroke(Stroke::new(1.0, if sel { Color32::from_rgb(170, 201, 255) } else { BORDER }))
                                            .corner_radius(CornerRadius::same(9))
                                            .min_size(Vec2::new(38.0, 24.0));
                                        if ui.add(btn).clicked() {
                                            self.record.fps = preset;
                                        }
                                    }
                                });
                                ui.add_space(10.0);
                                divider_row(ui);
                                ui.add_space(10.0);
                                ui.label(theme::bold("画质", 12.5, TEXT));
                                ui.add_space(4.0);
                                let mut q = self.record.crf.to_string();
                                if theme::segmented_pill(ui, &mut q, &[("22".to_string(), "标准"), ("18".to_string(), "精细"), ("14".to_string(), "无损")]) {
                                    if let Ok(v) = q.parse::<u32>() { self.record.crf = v; }
                                }
                                ui.add_space(10.0);
                                divider_row(ui);
                                ui.add_space(8.0);
                                theme::switch_row(ui, "麦克风讲解", "录制时同时采集麦克风声音并合成进成片。", &mut self.record.mic);
                                ui.add_space(8.0);
                                divider_row(ui);
                                ui.add_space(8.0);
                                theme::switch_row(ui, "系统声音", "采集电脑正在播放的声音（Windows 10 2004 及以上）。", &mut self.record.system_audio);
                                ui.add_space(8.0);
                                divider_row(ui);
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(theme::bold("点击自动运镜", 12.5, TEXT));
                                        ui.add_space(2.0);
                                        ui.label(RichText::new("记录每次点击的位置与时间，剪辑时生成推近运镜。").size(10.5).color(MUTED));
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if self.record.clicks {
                                            let (r, _) = ui.allocate_exact_size(Vec2::new(72.0, 24.0), Sense::hover());
                                            ui.painter().rect_filled(r, CornerRadius::same(255), PRIMARY_SOFT);
                                            ui.painter().text(r.center(), Align2::CENTER_CENTER, "始终开启", theme::bold_font(10.5), PRIMARY_DARK);
                                        } else {
                                            let (r, _) = ui.allocate_exact_size(Vec2::new(56.0, 24.0), Sense::hover());
                                            ui.painter().rect_filled(r, CornerRadius::same(255), Color32::from_rgb(240, 241, 245));
                                            ui.painter().text(r.center(), Align2::CENTER_CENTER, "已关闭", FontId::proportional(10.5), MUTED);
                                        }
                                    });
                                });
                                ui.add_space(10.0);
                                divider_row(ui);
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.label(theme::bold("开始前倒计时", 12.5, TEXT));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let mut cd = self.record.countdown_secs.to_string();
                                        ui.allocate_ui(Vec2::new(186.0, 30.0), |ui| {
                                            if theme::segmented_pill(ui, &mut cd, &[("0".to_string(), "关闭"), ("3".to_string(), "3 秒"), ("5".to_string(), "5 秒")]) {
                                                if let Ok(v) = cd.parse::<u32>() { self.record.countdown_secs = v; }
                                            }
                                        });
                                    });
                                });
                                ui.add_space(12.0);
                                divider_row(ui);
                                ui.add_space(10.0);
                                ui.label(theme::bold("工程名称", 12.5, TEXT));
                                ui.add_space(4.0);
                                Frame::new().fill(Color32::from_rgb(248, 249, 252)).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(10, 7)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(egui::TextEdit::singleline(&mut self.record.title).frame(egui::Frame::new().fill(Color32::TRANSPARENT)).hint_text("留空自动生成，例如 录制_20270101_1530").desired_width(f32::INFINITY).font(FontId::proportional(12.0)));
                                });
                                ui.add_space(16.0);
                                let (target, res, _, _) = self.record.selected_target();
                                ui.horizontal(|ui| {
                                    icons::monitor(ui.painter(), Rect::from_center_size(ui.cursor().min + Vec2::new(8.0, 10.0), Vec2::splat(14.0)), MUTED);
                                    ui.add_space(16.0);
                                    ui.label(RichText::new(theme::truncate(&format!("将录制：{} · {} · {} fps", target, res, self.record.fps), 34)).size(10.5).color(MUTED));
                                });
                                ui.add_space(8.0);
                                let enabled = self.record.sources.as_ref().map(|s| {
                                    if self.record.kind == "monitor" { !s.monitors.is_empty() } else { !s.windows.is_empty() }
                                }).unwrap_or(false);
                                let btn = egui::Button::new(theme::bold("● 开始录制", 14.0, Color32::WHITE))
                                    .fill(if enabled { PRIMARY } else { Color32::from_rgb(154, 184, 250) })
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(13))
                                    .min_size(Vec2::new(ui.available_width(), 46.0));
                                if ui.add_enabled(enabled, btn).clicked() {
                                    start_now = true;
                                }
                                ui.add_space(8.0);
                                ui.label(RichText::new("开始后主窗口会自动隐藏，屏幕上方出现可暂停 / 标记 / 停止的小悬浮岛；保存时自动合成可编辑工程。").size(10.5).color(FAINT));
                                if !enabled {
                                    ui.add_space(4.0);
                                    ui.label(RichText::new("当前没有可用的录制来源：屏幕与窗口捕获仅支持 Windows 桌面端。").size(10.5).color(WARN));
                                }
                            });
                        });
                    });
                    ui.add_space(36.0);
                });
            });
        });

        if self.record.hide_window != self.settings.record_hide_window {
            self.settings.record_hide_window = self.record.hide_window;
            dirty = true;
        }
        if dirty || self.record.fps != self.settings.record_fps || self.record.crf != self.settings.record_crf || self.record.mic != self.settings.record_mic || self.record.system_audio != self.settings.record_system_audio {
            self.settings.record_fps = self.record.fps;
            self.settings.record_crf = self.record.crf;
            self.settings.record_mic = self.record.mic;
            self.settings.record_system_audio = self.record.system_audio;
            self.settings.record_clicks = self.record.clicks;
            self.settings.record_hide_window = self.record.hide_window;
            self.settings.save(&self.paths);
        }
        if go_home {
            self.screen = crate::app::Screen::Home;
        }
        if start_now {
            prepare_start(self, ctx);
        }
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
                    ui.label(RichText::new("● 正在录制").strong().size(16.0).color(DANGER));
                    ui.add_space(8.0);
                    let snap = self.record.snapshot.clone();
                    let elapsed = snap.as_ref().map(|s| s.elapsed).unwrap_or(0.0);
                    let paused = snap.as_ref().map(|s| s.paused).unwrap_or(false);
                    ui.label(RichText::new(format_time(elapsed)).strong().size(54.0).color(TEXT));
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
const ISLAND_W: f32 = 420.0;
const ISLAND_COMPACT_H: f32 = 56.0;
const ISLAND_EXPANDED_H: f32 = 192.0;

fn island_xy(position: &str, mon: Vec2, w: f32, h: f32) -> [f32; 2] {
    match position {
        "top-left" => [18.0, 22.0],
        "left-center" => [18.0, ((mon.y - h) * 0.5).max(0.0)],
        "top-right" => [(mon.x - w - 18.0).max(0.0), 22.0],
        "bottom-center" => [((mon.x - w) * 0.5).max(0.0), (mon.y - h - 54.0).max(0.0)],
        _ => [((mon.x - w) * 0.5).max(0.0), 18.0],
    }
}

pub fn show_island(ctx: &egui::Context, app: &StarVeilApp) {
    if app.record.phase != RecordPhase::Recording {
        return;
    }
    let shared = app.record.island_shared.lock().clone();
    let actions = app.record.island_actions.clone();
    let ui_state = app.record.island_ui.clone();
    let expanded = ui_state.lock().expanded;
    let w = ISLAND_W;
    let h = if expanded { ISLAND_EXPANDED_H } else { ISLAND_COMPACT_H };
    let screen = ctx.content_rect().size();
    let mon = ctx.input(|i| i.viewport().monitor_size).unwrap_or(screen);
    let pos = island_xy(&app.record.island_position, mon, w, h);
    let pos_key = app.record.island_position.clone();
    let id = ViewportId::from_hash_of("starveil-record-island");
    let builder = ViewportBuilder::default()
        .with_title("StarVeil 录制悬浮岛")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_always_on_top()
        .with_inner_size([w, h])
        .with_position([pos[0], pos[1]]);
    let shared2 = shared.clone();
    ctx.show_viewport_immediate(id, builder, |ui, _class| {
        draw_island_ui(ui, &shared2, &actions, &ui_state, &pos_key, mon);
    });
}

fn draw_island_ui(ui: &mut Ui, shared: &IslandShared, actions: &Arc<Mutex<Vec<IslandAction>>>, ui_state: &Arc<Mutex<IslandUiState>>, position: &str, mon: Vec2) {
    let (expanded, cancel_armed) = {
        let st = ui_state.lock();
        let armed = st.cancel_armed_until.map(|t| Instant::now() < t).unwrap_or(false);
        (st.expanded, armed)
    };
    let h = if expanded { ISLAND_EXPANDED_H } else { ISLAND_COMPACT_H };
    CentralPanel::default().frame(Frame::new().fill(Color32::TRANSPARENT)).show_inside(ui, |ui| {
        ui.set_min_size(Vec2::new(ISLAND_W, h));
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ISLAND_W, h), Sense::hover());
        let painter = ui.painter_at(rect);
        let radius = CornerRadius::same(if expanded { 26 } else { 28 });
        painter.rect_filled(rect, radius, Color32::from_rgb(19, 22, 30));
        // 顶部轻微高光与描边
        let top_glow = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 30.0));
        painter.rect_filled(top_glow, CornerRadius::same(26), Color32::from_rgba_unmultiplied(255, 255, 255, 10));
        painter.rect_stroke(rect, radius, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36)), egui::StrokeKind::Inside);

        let row_h = 56.0_f32;
        // 拖动区域（左侧主要信息区）
        let drag_rect = Rect::from_min_max(rect.min + Vec2::new(6.0, 2.0), egui::pos2(rect.right() - 138.0, rect.top() + row_h - 2.0));
        let drag = ui.interact(drag_rect, ui.id().with("island_drag_zone"), Sense::drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        // 录制红点（带呼吸光晕）
        let dot = if shared.paused { Color32::from_rgb(245, 184, 75) } else { Color32::from_rgb(255, 91, 82) };
        let pulse = ((shared.elapsed as f32 * 1.8).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        let halo_alpha = if shared.paused { 26 } else { (14.0 + pulse * 16.0) as u8 };
        let dot_c = egui::pos2(rect.left() + 21.0, rect.top() + row_h * 0.5);
        painter.circle_filled(dot_c, 7.5 + pulse * 1.5, Color32::from_rgba_unmultiplied(dot.r(), dot.g(), dot.b(), halo_alpha));
        painter.circle_filled(dot_c, 4.5, dot);
        // 计时
        let secs = shared.elapsed.max(0.0) as i64;
        let timer_txt = format!("{:02}:{:02}", secs / 60, secs % 60);
        let timer_font = FontId::monospace(15.5);
        painter.text(egui::pos2(rect.left() + 34.0, rect.top() + row_h * 0.5), Align2::LEFT_CENTER, &timer_txt, timer_font, Color32::WHITE);
        // 状态小胶囊
        let (state_txt, state_fg, state_bg) = if shared.paused {
            ("已暂停", Color32::from_rgb(255, 210, 138), Color32::from_rgba_unmultiplied(245, 184, 75, 36))
        } else {
            ("录制中", Color32::from_rgb(255, 141, 134), Color32::from_rgba_unmultiplied(255, 91, 82, 36))
        };
        let stw = painter.layout_no_wrap(state_txt.to_string(), theme::bold_font(10.0), state_fg).size().x;
        let st_rect = Rect::from_min_size(egui::pos2(rect.left() + 96.0, rect.top() + row_h * 0.5 - 9.0), Vec2::new(stw + 13.0, 18.0));
        painter.rect_filled(st_rect, CornerRadius::same(9), state_bg);
        painter.text(st_rect.center(), Align2::CENTER_CENTER, state_txt, theme::bold_font(10.0), state_fg);
        // 目标 / 错误
        let target = if let Some(err) = shared.error.as_deref() { err.to_string() } else if !shared.target.is_empty() { shared.target.clone() } else { "正在录制".into() };
        let tx = st_rect.right() + 8.0;
        let avail = (rect.right() - 136.0 - tx).max(0.0);
        let max_chars = ((avail / 7.5) as usize).clamp(2, 20);
        painter.text(egui::pos2(tx, rect.top() + row_h * 0.5), Align2::LEFT_CENTER, theme::truncate(&target, max_chars), FontId::proportional(11.5), if shared.error.is_some() { Color32::from_rgb(255, 157, 149) } else { Color32::from_rgba_unmultiplied(235, 240, 255, 170) });

        // 右侧圆形图标按钮
        let mut icon_btn = |ui: &mut Ui, cx: f32, name: &str| -> (Rect, egui::Response) {
            let r = Rect::from_center_size(egui::pos2(rect.right() - cx, rect.top() + row_h * 0.5), Vec2::splat(30.0));
            let resp = ui.interact(r, ui.id().with(("island_btn", name)), Sense::click());
            if resp.hovered() {
                painter.circle_filled(r.center(), 15.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28));
            }
            (r, resp)
        };
        // 收起 / 展开
        let (chev_r, chev) = icon_btn(ui, 24.0, "chevron");
        let chev_col = Color32::from_rgba_unmultiplied(240, 244, 255, 160);
        let cc = chev_r.center();
        if expanded {
            painter.line_segment([cc + Vec2::new(-4.5, 2.5), cc + Vec2::new(0.0, -2.5)], Stroke::new(1.6, chev_col));
            painter.line_segment([cc + Vec2::new(0.0, -2.5), cc + Vec2::new(4.5, 2.5)], Stroke::new(1.6, chev_col));
        } else {
            painter.line_segment([cc + Vec2::new(-4.5, -2.5), cc + Vec2::new(0.0, 2.5)], Stroke::new(1.6, chev_col));
            painter.line_segment([cc + Vec2::new(0.0, 2.5), cc + Vec2::new(4.5, -2.5)], Stroke::new(1.6, chev_col));
        }
        if chev.clicked() {
            let new_exp = {
                let mut st = ui_state.lock();
                st.expanded = !st.expanded;
                if !st.expanded { st.cancel_armed_until = None; }
                st.expanded
            };
            let nh = if new_exp { ISLAND_EXPANDED_H } else { ISLAND_COMPACT_H };
            ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(ISLAND_W, nh)));
            let np = island_xy(position, mon, ISLAND_W, nh);
            ui.ctx().send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(np[0], np[1])));
            ui.ctx().request_repaint();
        }
        // 停止
        let (stop_r, stop) = icon_btn(ui, 57.0, "stop");
        painter.circle_filled(stop_r.center(), 15.0, Color32::from_rgba_unmultiplied(255, 91, 82, 42));
        if stop.hovered() {
            painter.circle_filled(stop_r.center(), 15.0, Color32::from_rgba_unmultiplied(255, 91, 82, 86));
        }
        let sr = Rect::from_center_size(stop_r.center(), Vec2::splat(9.0));
        painter.rect_filled(sr, CornerRadius::same(2), Color32::from_rgb(255, 141, 134));
        if stop.clicked() {
            actions.lock().push(IslandAction::Stop);
        }
        // 暂停 / 继续
        let (pause_r, pause) = icon_btn(ui, 90.0, "pause");
        let ic_col = Color32::from_rgba_unmultiplied(240, 244, 255, 208);
        if shared.paused {
            let c = pause_r.center();
            painter.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-3.5, -5.5), c + Vec2::new(5.5, 0.0), c + Vec2::new(-3.5, 5.5)], ic_col, Stroke::NONE));
        } else {
            let c = pause_r.center();
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(-2.6, 0.0), Vec2::new(3.0, 10.5)), CornerRadius::same(1), ic_col);
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(2.6, 0.0), Vec2::new(3.0, 10.5)), CornerRadius::same(1), ic_col);
        }
        if pause.clicked() {
            actions.lock().push(IslandAction::TogglePause);
        }
        // 标记
        let (flag_r, flag) = icon_btn(ui, 123.0, "flag");
        icons::flag(&painter, Rect::from_center_size(flag_r.center(), Vec2::splat(14.0)), ic_col);
        if flag.clicked() {
            actions.lock().push(IslandAction::Mark);
        }

        if expanded {
            // 分隔线
            let dy = rect.top() + row_h;
            painter.line_segment([egui::pos2(rect.left() + 16.0, dy), egui::pos2(rect.right() - 16.0, dy)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)));
            // meta chips
            let chip_fg = Color32::from_rgba_unmultiplied(232, 238, 255, 190);
            let chip_bg = Color32::from_rgba_unmultiplied(255, 255, 255, 16);
            let chip_bd = Color32::from_rgba_unmultiplied(255, 255, 255, 16);
            let res = if shared.res.is_empty() { "--".to_string() } else { shared.res.clone() };
            let mic_txt = if shared.mic { "麦克风开" } else { "麦克风关" };
            let sys_txt = if shared.system_audio { "系统声音开" } else { "系统声音关" };
            let chips: Vec<(String, u8)> = vec![
                (format!("{} · {} fps", res, shared.fps), 0),
                (format!("点击 {}", shared.clicks), 1),
                (format!("标记 {}", shared.markers), 2),
                (mic_txt.to_string(), 3),
                (sys_txt.to_string(), 4),
            ];
            let mut cx = rect.left() + 17.0;
            let mut cy = dy + 10.0;
            for (txt, icon_kind) in chips {
                let galley = painter.layout_no_wrap(txt.clone(), FontId::proportional(9.6), chip_fg);
                let tw = galley.size().x;
                let icon_w = if icon_kind == 0 { 0.0 } else { 11.0 + 4.0 };
                let cw = 7.0 + icon_w + tw + 7.0;
                if cx + cw > rect.right() - 12.0 && cx > rect.left() + 18.0 {
                    cx = rect.left() + 17.0;
                    cy += 26.0;
                }
                let cr = Rect::from_min_size(egui::pos2(cx, cy), Vec2::new(cw, 20.0));
                painter.rect(cr, CornerRadius::same(10), chip_bg, Stroke::new(1.0, chip_bd), egui::StrokeKind::Inside);
                let ic = Color32::from_rgba_unmultiplied(232, 238, 255, 170);
                match icon_kind {
                    1 => {
                        // 小鼠标指针
                        let ip = egui::pos2(cx + 7.0, cy + 5.0);
                        painter.add(egui::Shape::convex_polygon(vec![ip, ip + Vec2::new(0.0, 8.5), ip + Vec2::new(2.3, 6.2), ip + Vec2::new(4.6, 9.2), ip + Vec2::new(6.0, 8.3), ip + Vec2::new(3.7, 5.4), ip + Vec2::new(6.6, 5.0)], ic, Stroke::NONE));
                    }
                    2 => {
                        icons::flag(&painter, Rect::from_center_size(egui::pos2(cx + 12.0, cy + 10.0), Vec2::splat(10.0)), ic);
                    }
                    3 => {
                        icons::mic(&painter, Rect::from_center_size(egui::pos2(cx + 12.0, cy + 10.0), Vec2::splat(11.0)), ic);
                    }
                    4 => {
                        icons::speaker(&painter, Rect::from_center_size(egui::pos2(cx + 12.0, cy + 10.0), Vec2::splat(11.0)), ic);
                    }
                    _ => {}
                }
                painter.galley(egui::pos2(cx + 7.0 + icon_w, cy + 4.0), galley, chip_fg);
                cx += cw + 6.0;
            }
            let tip_y = cy + 27.0;
            let (tip, tip_col) = if let Some(err) = shared.error.as_deref() {
                (err.to_string(), Color32::from_rgb(255, 176, 168))
            } else if shared.paused {
                ("已暂停：画面与计时停在这一刻，点继续接着录".to_string(), Color32::from_rgba_unmultiplied(230, 236, 255, 120))
            } else {
                ("每次点击自动生成运镜，按 M 给这一刻打个标记".to_string(), Color32::from_rgba_unmultiplied(230, 236, 255, 120))
            };
            if let Some(err) = shared.error.as_deref() {
                let er = Rect::from_min_size(egui::pos2(rect.left() + 16.0, tip_y - 2.0), Vec2::new(rect.width() - 32.0, 18.0));
                painter.rect(er, CornerRadius::same(6), Color32::from_rgba_unmultiplied(255, 91, 82, 34), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 91, 82, 64)), egui::StrokeKind::Inside);
                painter.text(er.left_center() + Vec2::new(7.0, 0.0), Align2::LEFT_CENTER, theme::truncate(err, 40), FontId::proportional(9.6), tip_col);
            } else {
                let _ = tip;
                painter.text(egui::pos2(rect.left() + 17.0, tip_y + 7.0), Align2::LEFT_CENTER, theme::truncate(&tip, 42), FontId::proportional(9.4), tip_col);
            }
            // 底部拖拽提示与放弃录制
            let foot_y = rect.bottom() - 15.0;
            // grip 小点
            for k in 0..3 {
                painter.circle_filled(egui::pos2(rect.left() + 18.0, foot_y - 4.0 + k as f32 * 4.0), 1.1, Color32::from_rgba_unmultiplied(230, 236, 255, 90));
            }
            painter.text(egui::pos2(rect.left() + 25.0, foot_y), Align2::LEFT_CENTER, "按住左侧拖动", FontId::proportional(9.4), Color32::from_rgba_unmultiplied(230, 236, 255, 110));
            // 放弃按钮
            let cancel_txt = if cancel_armed { "再点一次确认放弃" } else { "放弃本次录制" };
            let cf = FontId::proportional(10.0);
            let ctw = painter.layout_no_wrap(cancel_txt.to_string(), cf.clone(), Color32::WHITE).size().x;
            let cbtn = Rect::from_min_size(egui::pos2(rect.right() - 16.0 - ctw - 18.0, foot_y - 11.0), Vec2::new(ctw + 18.0, 22.0));
            let c_resp = ui.interact(cbtn, ui.id().with("island_cancel"), Sense::click());
            let (cbg, cbd, cfg) = if cancel_armed {
                (Color32::from_rgba_unmultiplied(255, 91, 82, 72), Color32::from_rgba_unmultiplied(255, 91, 82, 130), Color32::from_rgb(255, 214, 210))
            } else if c_resp.hovered() {
                (Color32::from_rgba_unmultiplied(255, 91, 82, 42), Color32::from_rgba_unmultiplied(255, 91, 82, 86), Color32::from_rgb(255, 182, 174))
            } else {
                (Color32::from_rgba_unmultiplied(255, 255, 255, 14), Color32::from_rgba_unmultiplied(255, 255, 255, 26), Color32::from_rgba_unmultiplied(255, 160, 150, 232))
            };
            painter.rect(cbtn, CornerRadius::same(11), cbg, Stroke::new(1.0, cbd), egui::StrokeKind::Inside);
            painter.text(cbtn.center(), Align2::CENTER_CENTER, cancel_txt, cf, cfg);
            if c_resp.clicked() {
                let now = Instant::now();
                let mut st = ui_state.lock();
                if st.cancel_armed_until.map(|t| now < t).unwrap_or(false) {
                    st.cancel_armed_until = None;
                    actions.lock().push(IslandAction::Cancel);
                } else {
                    st.cancel_armed_until = Some(now + Duration::from_millis(3200));
                }
            }
            if cancel_armed {
                ui.ctx().request_repaint_after(Duration::from_millis(120));
            }
        }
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

fn divider_row(ui: &mut Ui) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(24, 24, 22, 14));
}

fn paint_monitor_preview(painter: &egui::Painter, rect: Rect, _w: i32, _h: i32) {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let cols = [
        Color32::from_rgb(62, 106, 232),
        Color32::from_rgb(120, 160, 255),
        Color32::from_rgb(28, 44, 104),
        Color32::from_rgb(20, 34, 78),
    ];
    let mut mesh = egui::Mesh::default();
    for (pos, col) in corners.into_iter().zip(cols) {
        mesh.colored_vertex(pos, col);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
    // 模拟桌面窗口的小高光
    let w = rect.width();
    let h = rect.height();
    painter.rect_filled(Rect::from_min_size(rect.min + Vec2::new(w * 0.08, h * 0.16), Vec2::new(w * 0.34, h * 0.40)), CornerRadius::same(8), Color32::from_rgba_unmultiplied(255, 255, 255, 18));
    painter.rect_filled(Rect::from_min_size(rect.min + Vec2::new(w * 0.46, h * 0.24), Vec2::new(w * 0.30, h * 0.48)), CornerRadius::same(8), Color32::from_rgba_unmultiplied(255, 255, 255, 12));
}
