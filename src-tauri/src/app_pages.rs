//! 素材库、设置、更新与全局弹层。

use crate::app::{paint_badge, paint_thumb_placeholder, Screen, StarVeilApp, Toast, APP_VERSION};
use crate::bus::AppEvent;
use crate::library::{self, LibraryItem};
use crate::theme::{self, *};
use crate::updater::{self, DownloadRequest, UpdateInfo, UpdateProgress};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct UpdateUi {
    pub checking: bool,
    pub info: Option<UpdateInfo>,
    pub error: Option<String>,
    pub downloading: bool,
    pub progress: Option<UpdateProgress>,
    pub download_token: u64,
    pub cancel: Option<Arc<AtomicBool>>,
}

impl UpdateUi {
    pub fn new() -> Self {
        Self {
            checking: false,
            info: None,
            error: None,
            downloading: false,
            progress: None,
            download_token: 0,
            cancel: None,
        }
    }
}

impl StarVeilApp {
    pub fn show_library_page(&mut self, ui: &mut Ui, _frame: &eframe::Frame) {
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(22.0);
            let w = 980.0_f32.min(ui.available_width() - 40.0);
            let left = ((ui.available_width() - w) * 0.5).max(20.0);
            ui.horizontal(|ui| {
                ui.add_space(left);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(theme::bold("STARVEIL · 素材库", 11.5, PRIMARY));
                            ui.add_space(4.0);
                            ui.label(theme::bold("素材库", 30.0, TEXT));
                            ui.label(RichText::new("把常用视频、配乐收进来，随时拿去开工程或配乐。").size(13.5).color(MUTED));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::soft_button(ui, "扫描本地媒体").clicked() {
                                self.scan_local();
                            }
                            if theme::primary_button(ui, "＋ 导入素材").clicked() {
                                self.import_library_files();
                            }
                            if ui.add(egui::Button::new(RichText::new("刷新").color(MUTED)).frame(false)).clicked() {
                                self.refresh_library();
                            }
                        });
                    });
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let mut f = self.library_filter.clone();
                        if theme::segmented(ui, &mut f, &[("all", "全部"), ("video", "视频"), ("audio", "配乐")]) {
                            self.library_filter = f;
                        }
                        ui.add_space(10.0);
                        egui::ComboBox::from_id_salt("library_sort")
                            .selected_text(match self.library_sort.as_str() {
                                "name" => "名称 A→Z",
                                "name_desc" => "名称 Z→A",
                                "dur_long" => "时长最长",
                                "dur_short" => "时长最短",
                                "size_big" => "文件最大",
                                "size_small" => "文件最小",
                                _ => "最近添加",
                            })
                            .width(126.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.library_sort, "recent".into(), "最近添加");
                                ui.selectable_value(&mut self.library_sort, "name".into(), "名称 A→Z");
                                ui.selectable_value(&mut self.library_sort, "name_desc".into(), "名称 Z→A");
                                ui.selectable_value(&mut self.library_sort, "dur_long".into(), "时长最长");
                                ui.selectable_value(&mut self.library_sort, "dur_short".into(), "时长最短");
                                ui.selectable_value(&mut self.library_sort, "size_big".into(), "文件最大");
                                ui.selectable_value(&mut self.library_sort, "size_small".into(), "文件最小");
                            });
                    });
                    ui.add_space(12.0);

                    if self.library_loading {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("正在读取素材库…").color(MUTED));
                        });
                    }
                    if self.library_items.is_empty() && !self.library_loading {
                        theme::card().inner_margin(Margin::same(26)).show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.label(theme::bold("素材库还是空的", 17.0, TEXT));
                                ui.add_space(4.0);
                                ui.label(RichText::new("导入一段视频或一首配乐，之后开新工程时就不必反复找文件。").size(13.0).color(MUTED));
                                ui.add_space(12.0);
                                if theme::primary_button(ui, "＋ 导入素材").clicked() {
                                    self.import_library_files();
                                }
                            });
                        });
                    }

                    let mut items: Vec<LibraryItem> = self.library_items.iter()
                        .filter(|it| self.library_filter == "all" || it.kind == self.library_filter)
                        .cloned().collect();
                    match self.library_sort.as_str() {
                        "name" => items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
                        "name_desc" => items.sort_by(|a, b| b.name.to_lowercase().cmp(&a.name.to_lowercase())),
                        "dur_long" => items.sort_by(|a, b| b.duration.partial_cmp(&a.duration).unwrap_or(std::cmp::Ordering::Equal)),
                        "dur_short" => items.sort_by(|a, b| a.duration.partial_cmp(&b.duration).unwrap_or(std::cmp::Ordering::Equal)),
                        "size_big" => items.sort_by(|a, b| b.size.cmp(&a.size)),
                        "size_small" => items.sort_by(|a, b| a.size.cmp(&b.size)),
                        _ => items.sort_by(|a, b| b.added_at.cmp(&a.added_at)),
                    }
                    let mut to_remove: Option<String> = None;
                    let mut to_open: Option<String> = None;
                    let mut to_attach: Option<String> = None;
                    let cols = 3usize.max((w / 300.0).floor() as usize);
                    let gap = 12.0;
                    let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
                    let mut idx = 0;
                    while idx < items.len() {
                        ui.horizontal(|ui| {
                            for _ in 0..cols {
                                if idx >= items.len() {
                                    break;
                                }
                                let it = &items[idx];
                                let frame_resp = Frame::new()
                                    .fill(SURFACE)
                                    .stroke(Stroke::new(1.0, BORDER))
                                    .corner_radius(CornerRadius::same(14))
                                    .inner_margin(Margin::same(14))
                                    .show(ui, |ui| {
                                        ui.set_width(cw - 28.0);
                                        let is_video = it.kind == "video";
                                        let (rect, _) = ui.allocate_exact_size(Vec2::new(cw - 28.0, 92.0), Sense::hover());
                                        ui.painter().rect_filled(rect, CornerRadius::same(10), if is_video { Color32::from_rgb(226, 234, 248) } else { Color32::from_rgb(232, 242, 238) });
                                        let icon = if is_video { "▶" } else { "♪" };
                                        ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(30.0), if is_video { Color32::from_rgb(74, 120, 210) } else { Color32::from_rgb(48, 144, 102) });
                                        ui.add_space(8.0);
                                        ui.label(RichText::new(theme::truncate(&it.name, 22)).strong().size(14.0).color(TEXT));
                                        let meta = if is_video {
                                            format!("{}×{} · {} · {}", it.width, it.height, format_duration_short(it.duration), fmt_size(it.size))
                                        } else {
                                            format!("{} · {}", format_duration_short(it.duration), fmt_size(it.size))
                                        };
                                        ui.label(RichText::new(meta).size(11.5).color(MUTED));
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            if is_video {
                                                if theme::soft_button(ui, "开新工程").clicked() {
                                                    to_open = Some(it.id.clone());
                                                }
                                            } else {
                                                let in_editor = self.editor.is_some();
                                                ui.add_enabled_ui(in_editor, |ui| {
                                                    if theme::soft_button(ui, "加入当前工程").clicked() {
                                                        to_attach = Some(it.id.clone());
                                                    }
                                                });
                                            }
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ui.add(egui::Button::new(RichText::new("移除").size(12.0).color(DANGER)).frame(false)).clicked() {
                                                    to_remove = Some(it.id.clone());
                                                }
                                            });
                                        });
                                    });
                                let _ = frame_resp;
                                ui.add_space(gap);
                                idx += 1;
                            }
                        });
                        ui.add_space(gap);
                    }
                    if let Some(id) = to_remove {
                        match library::remove_library_item(&self.paths, &id) {
                            Ok(_) => {
                                self.toast("已从素材库移除", true);
                                self.refresh_library();
                            }
                            Err(e) => self.toast(format!("移除失败：{e}"), false),
                        }
                    }
                    if let Some(id) = to_open {
                        match library::create_project_from_library(&self.paths, &id) {
                            Ok(p) => {
                                self.screen = Screen::Home;
                                self.open_editor(p);
                                self.reload_projects();
                            }
                            Err(e) => self.toast(format!("创建工程失败：{e}"), false),
                        }
                    }
                    if let Some(id) = to_attach {
                        if let Some(ed) = self.editor.as_mut() {
                            match library::attach_library_music(&self.paths, &ed.project.id, &id) {
                                Ok(track) => {
                                    ed.apply_music(track);
                                    self.toast("已设为当前工程配乐", true);
                                }
                                Err(e) => self.toast(format!("设置配乐失败：{e}"), false),
                            }
                        }
                    }
                    ui.add_space(24.0);
                });
            });
        });

        self.show_scan_modal(ui.ctx());
    }

    fn import_library_files(&mut self) {
        let files = crate::import_ui::pick_video_audio_files();
        if files.is_empty() {
            // Linux 或无对话框环境：打开一个简单路径输入弹层
            self.import = Some(crate::import_ui::ImportState::new_library());
            return;
        }
        self.add_files_to_library(files, "video");
    }

    pub fn add_files_to_library(&mut self, files: Vec<String>, _default_kind: &str) {
        let paths = self.paths.clone();
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            let mut ok = 0usize;
            let mut errs = Vec::new();
            for f in files {
                let lower = f.to_lowercase();
                let kind = if [".mp3", ".wav", ".flac", ".m4a", ".aac", ".ogg", ".opus"].iter().any(|e| lower.ends_with(e)) { "audio" } else { "video" };
                match library::add_library_item(&paths, kind, &f) {
                    Ok(_) => ok += 1,
                    Err(e) => errs.push(e),
                }
            }
            if errs.is_empty() {
                bus.push(AppEvent::Toast { text: format!("已加入素材库 {ok} 项"), ok: true });
            } else {
                bus.push(AppEvent::Toast { text: errs.join("；"), ok: false });
            }
            let res = library::list_library(&paths);
            bus.push(AppEvent::LibraryLoaded(res));
        });
    }

    fn scan_local(&mut self) {
        match library::scan_local_media(&self.paths, "video") {
            Ok(list) => self.scan_candidates = Some(list),
            Err(e) => self.toast(format!("扫描失败：{e}"), false),
        }
    }

    fn show_scan_modal(&mut self, ctx: &egui::Context) {
        let Some(list) = self.scan_candidates.clone() else { return };
        let screen = ctx.content_rect();
        let mut close = false;
        let mut add: Vec<String> = Vec::new();
        egui::Area::new(egui::Id::new("scan_modal_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(80));
                if resp.clicked() {
                    close = true;
                }
            });
        egui::Area::new(egui::Id::new("scan_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(20)).stroke(Stroke::new(1.0, BORDER)).show(ui, |ui| {
                    ui.set_width(600.0);
                    ui.horizontal(|ui| {
                        ui.label(theme::bold("本地视频", 18.0, TEXT));
                        ui.label(RichText::new(format!("发现 {} 个", list.len())).size(12.0).color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("关闭").color(MUTED)).frame(false)).clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    if list.is_empty() {
                        ui.label(RichText::new("在常用目录（视频、下载、桌面）里没有找到视频文件。").color(MUTED));
                    } else {
                        ScrollArea::vertical().max_height(380.0).auto_shrink([false, false]).show(ui, |ui| {
                            for c in &list {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(theme::truncate(&c.name, 46)).size(13.0).color(TEXT));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if c.in_library {
                                            theme::chip(ui, "已在素材库", MUTED, SURFACE_SOFT);
                                        } else if ui.add(egui::Button::new(RichText::new("加入").color(PRIMARY)).frame(false)).clicked() {
                                            add.push(c.path.clone());
                                        }
                                    });
                                });
                            }
                        });
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, "全部加入素材库").clicked() {
                            add = list.iter().filter(|c| !c.in_library).map(|c| c.path.clone()).collect();
                            close = add.is_empty();
                        }
                        if theme::secondary_button(ui, "完成").clicked() {
                            close = true;
                        }
                    });
                });
            });
        if !add.is_empty() {
            let paths = self.paths.clone();
            let bus = self.bus.clone();
            std::thread::spawn(move || {
                for f in add {
                    let _ = library::add_library_item(&paths, "video", &f);
                }
                let res = library::list_library(&paths);
                bus.push(AppEvent::LibraryLoaded(res));
            });
        }
        if close {
            self.scan_candidates = None;
        }
    }

    pub fn show_settings_page(&mut self, ui: &mut Ui, _frame: &eframe::Frame) {
        let mut changed = false;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(22.0);
            let w = 860.0_f32.min(ui.available_width() - 40.0);
            let left = ((ui.available_width() - w) * 0.5).max(20.0);
            ui.horizontal(|ui| {
                ui.add_space(left);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.label(theme::bold("STARVEIL · 设置", 11.5, PRIMARY));
                    ui.add_space(4.0);
                    ui.label(theme::bold("设置", 30.0, TEXT));
                    ui.label(RichText::new("偏好会自动保存，关闭主窗口后依然生效。").size(13.5).color(MUTED));
                    ui.add_space(20.0);

                    // 通用
                    theme::card().show(ui, |ui| {
                        ui.set_width(w - 40.0);
                        theme::section_title(ui, "通用");
                        ui.add_space(6.0);
                        let mut auto = self.settings.autostart;
                        if theme::switch_row(ui, "开机自启动", "登录 Windows 后自动启动星幕，默认开启。", &mut auto) {
                            match crate::autostart::set_autostart(auto) {
                                Ok(_) => {
                                    self.settings.autostart = auto;
                                    changed = true;
                                }
                                Err(e) => self.toast(format!("设置开机自启动失败：{e}"), false),
                            }
                        }
                        let mut au = self.settings.auto_update;
                        if theme::switch_row(ui, "自动检查并下载更新", "启动时静默检查新版本，发现后自动在后台下载安装包，下载完成再提示安装。", &mut au) {
                            self.settings.auto_update = au;
                            changed = true;
                        }
                        let mut ctt = self.settings.close_to_tray;
                        if theme::switch_row(ui, "关闭时留在系统托盘", "点右上角关闭只隐藏主窗口，录制、导出和下载继续运行；从托盘菜单可彻底退出。", &mut ctt) {
                            self.settings.close_to_tray = ctt;
                            changed = true;
                        }
                        let mut hide = self.settings.record_hide_window;
                        if theme::switch_row(ui, "录制时收起主窗口", "开始录制后只保留小悬浮岛，避免把星幕自己录进画面。", &mut hide) {
                            self.settings.record_hide_window = hide;
                            self.record.hide_window = hide;
                            changed = true;
                        }
                    });
                    ui.add_space(12.0);

                    // 导出默认值
                    theme::card().show(ui, |ui| {
                        ui.set_width(w - 40.0);
                        theme::section_title(ui, "默认导出设置");
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("编码").size(13.5).color(TEXT));
                            ui.add_space(6.0);
                            let mut codec = self.settings.export_codec.clone();
                            if theme::segmented(ui, &mut codec, &[("h264", "H.264"), ("hevc", "H.265 / HEVC")]) && codec != self.settings.export_codec {
                                self.settings.export_codec = codec;
                                changed = true;
                            }
                            ui.add_space(16.0);
                            ui.label(RichText::new("高度").size(13.5).color(TEXT));
                            ui.add_space(6.0);
                            let mut h = self.settings.export_height.to_string();
                            if theme::segmented(ui, &mut h, &[("720", "720p"), ("1080", "1080p"), ("1440", "2K"), ("2160", "4K")]) {
                                if let Ok(v) = h.parse::<u32>() {
                                    self.settings.export_height = v;
                                    changed = true;
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("帧率上限").size(13.5).color(TEXT));
                            ui.add_space(6.0);
                            let mut f = self.settings.export_fps.to_string();
                            if theme::segmented(ui, &mut f, &[("30", "30"), ("60", "60"), ("120", "120")]) {
                                if let Ok(v) = f.parse::<u32>() {
                                    self.settings.export_fps = v;
                                    changed = true;
                                }
                            }
                            ui.add_space(16.0);
                            ui.label(RichText::new("质量").size(13.5).color(TEXT));
                            ui.add_space(6.0);
                            let mut q = self.settings.export_quality.to_string();
                            if theme::segmented(ui, &mut q, &[("14", "极佳"), ("18", "高质量"), ("22", "标准"), ("26", "更小")]) {
                                if let Ok(v) = q.parse::<u32>() {
                                    self.settings.export_quality = v;
                                    changed = true;
                                }
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new("导出对话框会以这里的值作为默认，单个工程仍可单独调整。").size(12.0).color(FAINT));
                    });
                    ui.add_space(12.0);

                    // 录制默认值
                    theme::card().show(ui, |ui| {
                        ui.set_width(w - 40.0);
                        theme::section_title(ui, "默认录制设置");
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("帧率").size(13.5).color(TEXT));
                            ui.add_space(6.0);
                            let mut f = self.settings.record_fps.to_string();
                            if theme::segmented(ui, &mut f, &[("30", "30 fps"), ("60", "60 fps"), ("90", "90"), ("120", "120"), ("144", "144")]) {
                                if let Ok(v) = f.parse::<u32>() {
                                    self.settings.record_fps = v;
                                    self.record.fps = v;
                                    changed = true;
                                }
                            }
                            ui.add_space(16.0);
                            ui.label(RichText::new("画质").size(13.5).color(TEXT));
                            ui.add_space(6.0);
                            let mut q = self.settings.record_crf.to_string();
                            if theme::segmented(ui, &mut q, &[("22", "标准"), ("18", "精细"), ("14", "无损")]) {
                                if let Ok(v) = q.parse::<u32>() {
                                    self.settings.record_crf = v;
                                    self.record.crf = v;
                                    changed = true;
                                }
                            }
                        });
                        ui.add_space(6.0);
                        let mut mic = self.settings.record_mic;
                        if theme::switch_row(ui, "麦克风", "同时录下麦克风声音。", &mut mic) {
                            self.settings.record_mic = mic;
                            self.record.mic = mic;
                            changed = true;
                        }
                        let mut sys = self.settings.record_system_audio;
                        if theme::switch_row(ui, "系统声音", "录下正在播放的电脑声音。", &mut sys) {
                            self.settings.record_system_audio = sys;
                            self.record.system_audio = sys;
                            changed = true;
                        }
                        let mut clicks = self.settings.record_clicks;
                        if theme::switch_row(ui, "记录鼠标点击", "自动记录点击，供运镜与点击涟漪使用。", &mut clicks) {
                            self.settings.record_clicks = clicks;
                            self.record.clicks = clicks;
                            changed = true;
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("悬浮岛位置").size(13.5).color(TEXT));
                            ui.add_space(8.0);
                            let cur = match self.settings.island_position.as_str() {
                                "top-left" => "左上角",
                                "top-right" => "右上角",
                                "bottom-center" => "底部居中",
                                _ => "顶部居中",
                            };
                            egui::ComboBox::from_id_salt("settings_island_pos")
                                .selected_text(cur)
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    for (v, l) in [("top-center", "顶部居中"), ("top-left", "左上角"), ("top-right", "右上角"), ("bottom-center", "底部居中")] {
                                        if ui.selectable_label(self.settings.island_position == v, l).clicked() {
                                            self.settings.island_position = v.to_string();
                                            self.record.island_position = v.to_string();
                                            changed = true;
                                        }
                                    }
                                });
                        });
                    });
                    ui.add_space(12.0);

                    // FFmpeg
                    theme::card().show(ui, |ui| {
                        ui.set_width(w - 40.0);
                        theme::section_title(ui, "FFmpeg 与合成引擎");
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if self.ffmpeg_ok {
                                theme::chip(ui, "● 可用", SUCCESS, SUCCESS_SOFT);
                            } else {
                                theme::chip(ui, "● 不可用", DANGER, DANGER_SOFT);
                            }
                            ui.label(RichText::new(theme::truncate(&self.ffmpeg_version, 70)).size(12.5).color(MUTED));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::soft_button(ui, "重新检测").clicked() {
                                    let st = crate::ffmpeg::ffmpeg_status(&self.paths);
                                    self.ffmpeg_ok = st.ok;
                                    self.ffmpeg_version = st.version;
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new("预览由原生 D3D11 + Media Foundation 解码渲染；导出由内置逐帧合成器 + FFmpeg 编码，画质与预览一致。").size(12.0).color(FAINT));
                    });
                    ui.add_space(12.0);

                    // 关于与更新
                    theme::card().show(ui, |ui| {
                        ui.set_width(w - 40.0);
                        theme::section_title(ui, "关于与更新");
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("星幕 StarVeil v{APP_VERSION}")).strong().size(15.0).color(TEXT));
                            ui.label(RichText::new("原生桌面剪辑").size(12.0).color(FAINT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if self.update.checking {
                                    ui.spinner();
                                    ui.label(RichText::new("正在检查…").size(12.0).color(MUTED));
                                } else if theme::soft_button(ui, "检查更新").clicked() {
                                    self.check_update_now();
                                }
                                if theme::soft_button(ui, "更新公告").clicked() {
                                    self.announcement_open = true;
                                }
                            });
                        });
                        ui.add_space(8.0);
                        let c = ui.ctx().clone();
                        self.show_update_block(ui, &c);
                    });
                    ui.add_space(26.0);
                });
            });
        });
        if changed {
            self.settings.save(&self.paths);
        }
    }

    pub fn check_update_now(&mut self) {
        self.update.checking = true;
        self.update.error = None;
        let paths = self.paths.clone();
        let bus = self.bus.clone();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let res = updater::check_update(&paths);
            bus.push(AppEvent::UpdateChecked(res));
            ctx.request_repaint();
        });
    }

    fn show_update_block(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if let Some(err) = self.update.error.clone() {
            Frame::new().fill(DANGER_SOFT).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.label(RichText::new(err).color(DANGER).size(12.5));
            });
            ui.add_space(6.0);
        }
        let Some(info) = self.update.info.clone() else {
            ui.label(RichText::new("点击「检查更新」获取最新版本。").size(12.5).color(MUTED));
            return;
        };
        if !info.available {
            ui.horizontal(|ui| {
                theme::chip(ui, "已是最新版本", SUCCESS, SUCCESS_SOFT);
                ui.label(RichText::new(format!("当前 v{}，最新 v{}", info.current_version, info.latest_version)).size(12.5).color(MUTED));
            });
            return;
        }
        ui.horizontal(|ui| {
            theme::chip(ui, "发现新版本", PRIMARY, PRIMARY_SOFT);
            ui.label(RichText::new(format!("v{} → v{}", info.current_version, info.latest_version)).strong().size(14.0).color(TEXT));
        });
        if !info.release_name.is_empty() {
            ui.label(RichText::new(&info.release_name).size(13.0).color(TEXT));
        }
        if !info.notes.is_empty() {
            ui.add_space(4.0);
            Frame::new().fill(SURFACE_SOFT).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(10)).show(ui, |ui| {
                ScrollArea::vertical().max_height(150.0).auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(RichText::new(&info.notes).size(12.5).color(MUTED));
                });
            });
        }
        ui.add_space(8.0);
        if let Some(prog) = self.update.progress.clone() {
            if self.update.downloading {
                let ratio = if prog.total > 0 { (prog.downloaded as f32 / prog.total as f32).clamp(0.0, 1.0) } else { 0.0 };
                ui.add(egui::ProgressBar::new(ratio).animate(true).text(format!("{}  {:.1} MB / {:.1} MB", prog.phase, prog.downloaded as f64 / 1048576.0, prog.total as f64 / 1048576.0)));
                ui.add_space(4.0);
                if !prog.source_label.is_empty() {
                    ui.label(RichText::new(format!("线路：{} · {:.1} MB/s", prog.source_label, prog.speed_bps as f64 / 1048576.0)).size(12.0).color(MUTED));
                }
            }
        }
        ui.horizontal(|ui| {
            if let Some(path) = info.downloaded_path.clone() {
                if theme::primary_button(ui, "安装更新").clicked() {
                    self.pending_install = Some(path);
                }
                if theme::soft_button(ui, "重新下载").clicked() {
                    self.start_update_download(&info, ctx);
                }
            } else if self.update.downloading {
                if theme::secondary_button(ui, "取消下载").clicked() {
                    if let Some(c) = self.update.cancel.as_ref() {
                        c.store(true, Ordering::SeqCst);
                    }
                }
            } else {
                if info.asset.is_some() {
                    if theme::primary_button(ui, "下载更新").clicked() {
                        self.start_update_download(&info, ctx);
                    }
                } else {
                    ui.label(RichText::new("该版本没有匹配的 Windows 安装包，请前往发布页下载。").size(12.5).color(WARN));
                }
            }
            if !info.release_url.is_empty() {
                ui.label(RichText::new("发布页：" ).size(12.0).color(FAINT));
                ui.hyperlink_to(RichText::new("查看说明").size(12.0).color(PRIMARY), &info.release_url);
            }
        });
    }

    pub(crate) fn start_update_download(&mut self, info: &UpdateInfo, ctx: &egui::Context) {
        let Some(asset) = info.asset.clone() else { return };
        self.update.download_token += 1;
        let token = self.update.download_token;
        self.update.downloading = true;
        self.update.error = None;
        self.update.progress = None;
        let cancel = Arc::new(AtomicBool::new(false));
        self.update.cancel = Some(cancel.clone());
        let paths = self.paths.clone();
        let bus = self.bus.clone();
        let ctx2 = ctx.clone();
        let sources = if info.sources.is_empty() {
            updater::build_sources(&asset.url).unwrap_or_default()
        } else {
            info.sources.clone()
        };
        let req = DownloadRequest {
            version: info.latest_version.clone(),
            asset_name: asset.name.clone(),
            size: asset.size,
            sha256: asset.sha256.clone(),
            sources,
        };
        std::thread::spawn(move || {
            let bus_p = bus.clone();
            let ctx_p = ctx2.clone();
            let sink: updater::UpdateProgressSink = Arc::new(move |p| {
                bus_p.push(AppEvent::UpdateProgress { token, progress: p });
                ctx_p.request_repaint();
            });
            let res = updater::download_update(&paths, &req, &cancel, sink);
            bus.push(AppEvent::UpdateDownloaded { token, result: res });
            ctx2.request_repaint();
        });
    }

    pub fn show_modals(&mut self, ctx: &egui::Context) {
        // 删除工程确认
        if let Some(id) = self.pending_delete.clone() {
            let name = self.projects.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_else(|| "该工程".into());
            let screen = ctx.content_rect();
            egui::Area::new(egui::Id::new("delete_backdrop")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(86));
                if resp.clicked() {
                    self.pending_delete = None;
                }
            });
            egui::Area::new(egui::Id::new("delete_modal"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(22)).stroke(Stroke::new(1.0, BORDER)).show(ui, |ui| {
                        ui.set_width(420.0);
                        ui.label(theme::bold("删除工程", 18.0, TEXT));
                        ui.add_space(6.0);
                        ui.label(RichText::new(format!("确定删除「{}」吗？工程里的素材、配乐与已导出文件都会一并移除，无法恢复。", name)).size(13.0).color(MUTED));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::danger_button(ui, "删除").clicked() {
                                    match crate::services::delete_project(&self.paths, &id) {
                                        Ok(_) => {
                                            self.toast("工程已删除", true);
                                            self.reload_projects();
                                        }
                                        Err(e) => self.toast(format!("删除失败：{e}"), false),
                                    }
                                    self.pending_delete = None;
                                }
                                if theme::secondary_button(ui, "取消").clicked() {
                                    self.pending_delete = None;
                                }
                            });
                        });
                    });
                });
        }
        // 安装更新确认
        if let Some(path) = self.pending_install.clone() {
            let screen = ctx.content_rect();
            egui::Area::new(egui::Id::new("install_backdrop")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(86));
                if resp.clicked() {
                    self.pending_install = None;
                }
            });
            egui::Area::new(egui::Id::new("install_modal"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(22)).stroke(Stroke::new(1.0, BORDER)).show(ui, |ui| {
                        ui.set_width(420.0);
                        ui.label(theme::bold("安装更新", 18.0, TEXT));
                        ui.add_space(6.0);
                        ui.label(RichText::new("星幕会退出并启动安装程序。安装完成后重新打开即可使用新版本。").size(13.0).color(MUTED));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::primary_button(ui, "退出并安装").clicked() {
                                    match updater::install_update(&self.paths, &path) {
                                        Ok(_) => std::process::exit(0),
                                        Err(e) => {
                                            self.toast(format!("启动安装失败：{e}"), false);
                                            self.pending_install = None;
                                        }
                                    }
                                }
                                if theme::secondary_button(ui, "取消").clicked() {
                                    self.pending_install = None;
                                }
                            });
                        });
                    });
                });
        }
        self.show_announcement_modal(ctx);
    }

    fn show_announcement_modal(&mut self, ctx: &egui::Context) {
        if !self.announcement_open {
            return;
        }
        let Some(note) = crate::announcements::current_release() else {
            self.announcement_open = false;
            self.settings.last_seen_version = APP_VERSION.to_string();
            self.settings.save(&self.paths);
            return;
        };
        let mut close = false;
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::new("announcement_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
                ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(110));
            });
        egui::Area::new(egui::Id::new("announcement_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                Frame::new()
                    .fill(SURFACE)
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(Margin::same(24))
                    .stroke(Stroke::new(1.0, BORDER))
                    .show(ui, |ui| {
                        ui.set_width(600.0);
                        ui.horizontal(|ui| {
                            theme::chip(ui, "版本更新公告", PRIMARY, PRIMARY_SOFT);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(format!("当前版本 v{}", APP_VERSION)).size(12.0).color(FAINT));
                            });
                        });
                        ui.add_space(10.0);
                        ui.label(theme::bold(&format!("v{} · {}", note.version, note.title), 20.0, TEXT));
                        ui.add_space(4.0);
                        ui.label(RichText::new("这一版带来以下变化，感谢继续使用星幕。").size(12.5).color(MUTED));
                        ui.add_space(12.0);
                        Frame::new()
                            .fill(SURFACE_SOFT)
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ScrollArea::vertical()
                                    .max_height(420.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        for sec in &note.sections {
                                            ui.label(RichText::new(&sec.heading).strong().size(13.5).color(PRIMARY));
                                            ui.add_space(4.0);
                                            for item in &sec.items {
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(RichText::new("•").size(12.5).color(FAINT));
                                                    ui.add(egui::Label::new(RichText::new(item).size(12.8).color(TEXT)).wrap());
                                                });
                                                ui.add_space(3.0);
                                            }
                                            ui.add_space(8.0);
                                        }
                                    });
                            });
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::primary_button(ui, "知道了").clicked() {
                                    close = true;
                                }
                            });
                        });
                    });
            });
        if close {
            self.announcement_open = false;
            self.settings.last_seen_version = APP_VERSION.to_string();
            self.settings.save(&self.paths);
        }
    }

    pub fn show_toast(&mut self, ctx: &egui::Context) {
        let Some(t) = self.toast.clone() else { return };
        if t.born.elapsed() > Duration::from_millis(3200) {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(200));
        egui::Area::new(egui::Id::new("toast"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_BOTTOM, [0.0, -36.0])
            .show(ctx, |ui| {
                Frame::new()
                    .fill(if t.ok { Color32::from_rgb(24, 30, 42) } else { Color32::from_rgb(120, 32, 38) })
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&t.text).size(13.0).color(Color32::WHITE));
                    });
            });
    }
}

fn ctx_of(ui: &Ui) -> &egui::Context {
    ui.ctx()
}

fn fmt_size(bytes: u64) -> String {
    if bytes == 0 {
        "—".into()
    } else if bytes < 1024 * 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    } else {
        format!("{:.2} GB", bytes as f64 / 1073741824.0)
    }
}

#[allow(dead_code)]
fn _unused(_: &Toast, _: &Instant, _: &PathBuf, _: &LibraryItem) {}
