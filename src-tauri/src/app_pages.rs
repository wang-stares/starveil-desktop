//! 设置弹窗、更新、公告与全局弹层。

use crate::app::{StarVeilApp, APP_VERSION};
use crate::bus::AppEvent;
use crate::icons;
use crate::library::{self, LibraryItem};
use crate::theme::{self, *};
use crate::updater::{self, DownloadRequest, UpdateInfo, UpdateProgress};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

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

const TABS: [&str; 5] = ["通用", "素材库", "场景模板", "快捷键", "关于与更新"];

fn divider(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(24, 24, 22, 14));
}

fn group_label(ui: &mut Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(theme::bold(text, 11.5, Color32::from_rgb(107, 112, 128)));
    ui.add_space(5.0);
}

fn group_card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn setting_row(ui: &mut Ui, title: &str, desc: &str, add_right: impl FnOnce(&mut Ui)) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(theme::bold(title, 12.5, TEXT));
            if !desc.is_empty() {
                ui.add_space(1.0);
                ui.label(RichText::new(desc).size(11.0).color(Color32::from_rgb(138, 141, 153)));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            add_right(ui);
        });
    });
    ui.add_space(4.0);
}

fn choice_seg(ui: &mut Ui, value: &mut String, options: &[(&str, &str)], item_w: f32) -> bool {
    let mut changed = false;
    let n = options.len();
    let w = item_w * n as f32 + 4.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(14), Color32::from_rgb(237, 240, 245));
    for (i, (id, label)) in options.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + Vec2::new(2.0 + i as f32 * item_w, 2.0), Vec2::new(item_w - 2.0, 24.0));
        let resp = ui.interact(r, ui.id().with(("cseg", rect.min.x as i32, rect.min.y as i32, i)), Sense::click());
        let sel = value.as_str() == *id;
        if sel {
            ui.painter().rect_filled(r, CornerRadius::same(11), SURFACE);
            ui.painter().rect_stroke(r, CornerRadius::same(11), Stroke::new(1.0, Color32::from_rgba_unmultiplied(20, 28, 46, 20)), egui::StrokeKind::Inside);
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, if sel { theme::bold_font(11.0) } else { FontId::proportional(11.0) }, if sel { TEXT } else { TEXT2 });
        if resp.clicked() && !sel {
            *value = (*id).to_string();
            changed = true;
        }
    }
    changed
}

fn keycap(ui: &mut Ui, label: &str) {
    Frame::new()
        .fill(Color32::from_rgb(247, 248, 251))
        .stroke(Stroke::new(1.0, BORDER_STRONG))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(theme::bold(label, 11.0, TEXT));
        });
}

impl StarVeilApp {
    pub fn show_settings_modal(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let Some(mut tab) = self.settings_modal else { return };
        let screen = ctx.content_rect();
        let w = 860.0_f32.min(screen.width() - 80.0);
        let h = 680.0_f32.min(screen.height() - 80.0);
        let mut close = false;
        let mut changed = false;

        egui::Area::new(egui::Id::new("settings_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(120));
                if resp.clicked() {
                    close = true;
                }
            });

        egui::Area::new(egui::Id::new("settings_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                let bg = Color32::from_rgb(247, 248, 250);
                theme::soft_shadow(ui.painter(), rect, 24, 68);
                ui.painter().rect(rect, CornerRadius::same(24), bg, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 180)), egui::StrokeKind::Inside);
                ui.painter().rect_stroke(rect, CornerRadius::same(24), Stroke::new(1.0, BORDER_STRONG), egui::StrokeKind::Inside);

                // 头部
                let p = ui.painter();
                p.text(rect.min + Vec2::new(26.0, 16.0), Align2::LEFT_TOP, "设置", theme::bold_font(24.0), Color32::from_rgb(20, 22, 28));
                p.text(rect.min + Vec2::new(26.0, 53.0), Align2::LEFT_TOP, "录制与导出、素材库、场景模板、快捷键与关于 · 改动即时保存在本机", FontId::proportional(11.5), Color32::from_rgb(138, 141, 153));

                let close_rect = Rect::from_min_size(egui::pos2(rect.right() - 26.0 - 32.0, rect.top() + 16.0), Vec2::splat(32.0));
                let close_resp = ui.allocate_rect(close_rect, Sense::click());
                let ch = close_resp.hovered();
                ui.painter().circle_filled(close_rect.center(), 16.0, if ch { Color32::from_rgb(222, 226, 234) } else { Color32::from_rgb(233, 236, 241) });
                icons::close(ui.painter(), Rect::from_center_size(close_rect.center(), Vec2::splat(14.0)), if ch { TEXT } else { TEXT2 });
                if close_resp.clicked() {
                    close = true;
                }

                // 顶部胶囊 tab
                let tab_rect = Rect::from_min_size(egui::pos2(rect.left() + 26.0, rect.top() + 82.0), Vec2::new(w - 52.0, 34.0));
                ui.painter().rect_filled(tab_rect, CornerRadius::same(17), Color32::from_rgb(233, 236, 241));
                let item_w = (tab_rect.width() - 8.0) / TABS.len() as f32;
                let tab_icons: [theme::IconFn; 5] = [icons::sliders, icons::video, icons::layers, icons::flag, icons::shield];
                for (i, label) in TABS.iter().enumerate() {
                    let r = Rect::from_min_size(tab_rect.min + Vec2::new(4.0 + i as f32 * item_w, 4.0), Vec2::new(item_w - 2.0, 26.0));
                    let resp = ui.interact(r, ui.id().with(("settings_tab", i)), Sense::click());
                    let sel = tab == i;
                    if sel {
                        ui.painter().rect_filled(r, CornerRadius::same(13), SURFACE);
                        ui.painter().rect_stroke(r, CornerRadius::same(13), Stroke::new(1.0, Color32::from_rgba_unmultiplied(20, 28, 46, 18)), egui::StrokeKind::Inside);
                    }
                    let color = if sel { Color32::from_rgb(36, 84, 199) } else { Color32::from_rgb(102, 107, 123) };
                    let g = ui.painter().layout_no_wrap((*label).to_string(), if sel { theme::bold_font(11.5) } else { FontId::proportional(11.5) }, color);
                    let content_w = 14.0 + 5.0 + g.size().x;
                    let x0 = r.center().x - content_w * 0.5;
                    tab_icons[i](ui.painter(), Rect::from_center_size(egui::pos2(x0 + 7.0, r.center().y), Vec2::splat(14.0)), color);
                    ui.painter().galley(egui::pos2(x0 + 19.0, r.center().y - g.size().y * 0.5), g, color);
                    if resp.clicked() {
                        tab = i;
                    }
                }

                // 内容区
                let body_rect = Rect::from_min_max(
                    egui::pos2(rect.left() + 26.0, tab_rect.bottom() + 12.0),
                    egui::pos2(rect.right() - 26.0, rect.bottom() - 50.0),
                );
                let ctx_clone = ui.ctx().clone();
                ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect).layout(Layout::top_down(Align::Min)), |ui| {
                    ui.set_clip_rect(body_rect);
                    ScrollArea::vertical().id_salt(("settings_body", tab)).auto_shrink([false, false]).max_height(body_rect.height()).show(ui, |ui| {
                        ui.set_width(body_rect.width() - 6.0);
                        match tab {
                            0 => changed |= self.settings_general_tab(ui),
                            1 => self.settings_library_tab(ui),
                            2 => self.settings_scenes_tab(ui),
                            3 => self.settings_shortcuts_tab(ui),
                            _ => changed |= self.settings_about_tab(ui, &ctx_clone),
                        }
                        ui.add_space(14.0);
                    });
                });

                // 底部状态栏
                let foot_y = rect.bottom() - 25.0;
                ui.painter().line_segment([egui::pos2(rect.left(), rect.bottom() - 50.0), egui::pos2(rect.right(), rect.bottom() - 50.0)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 16)));
                icons::shield(ui.painter(), Rect::from_center_size(egui::pos2(rect.left() + 32.0, foot_y), Vec2::splat(13.0)), Color32::from_rgb(12, 140, 86));
                ui.painter().text(egui::pos2(rect.left() + 44.0, foot_y), Align2::LEFT_CENTER, "数据仅保存在本机 · 无联网遥测", FontId::proportional(11.0), Color32::from_rgb(138, 141, 153));
                let ver = format!("StarVeil Desktop v{}", APP_VERSION);
                let vg = ui.painter().layout_no_wrap(ver, FontId::monospace(11.0), Color32::from_rgb(138, 141, 153));
                ui.painter().galley(egui::pos2(rect.right() - 26.0 - vg.size().x, foot_y - vg.size().y * 0.5), vg, Color32::from_rgb(138, 141, 153));
            });

        if close {
            self.settings_modal = None;
        } else if self.settings_modal.is_some() {
            self.settings_modal = Some(tab);
        }
        if changed {
            self.settings.save(&self.paths);
        }
    }

    fn settings_general_tab(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;

        // v0.18.8 通用设置：录制与导出 / 启动 / 更新 三组
        group_label(ui, "录制与导出");
        group_card(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(theme::bold("FFmpeg 编码器", 12.5, TEXT));
                    ui.add_space(1.0);
                    ui.label(RichText::new("负责把录制的画面与声音压制成 MP4，并在导出时生成成片。").size(11.0).color(Color32::from_rgb(120, 124, 138)));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (txt, fg, bg) = if self.ffmpeg_ok { ("就绪", SUCCESS, SUCCESS_SOFT) } else { ("未找到", WARN, Color32::from_rgb(255, 244, 224)) };
                    let (r, _) = ui.allocate_exact_size(Vec2::new(48.0, 24.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(255), bg);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, txt, theme::bold_font(10.5), fg);
                });
            });
            ui.add_space(6.0);
            let ver = if self.ffmpeg_version.trim().is_empty() { "未检测到 FFmpeg。请重新安装星幕，或设置 STARVEIL_FFMPEG 指向 ffmpeg.exe。".to_string() } else { self.ffmpeg_version.clone() };
            Frame::new().fill(Color32::from_rgb(242, 245, 250)).stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 28))).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(10, 7)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(&ver).size(10.5).color(PRIMARY_DARK).monospace()).truncate().selectable(true));
            });
            ui.add_space(2.0);
            divider(ui);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(theme::bold("工程与素材保存位置", 12.5, TEXT));
                ui.add_space(1.0);
                ui.label(RichText::new("每个工程单独存放在应用数据目录的 projects 下，包含原片、project.json 与预览缓存；素材库独立保存在同一数据目录中。").size(11.0).color(Color32::from_rgb(120, 124, 138)));
            });
            ui.add_space(6.0);
        });

        group_label(ui, "启动");
        group_card(ui, |ui| {
            let mut auto = self.settings.autostart;
            if theme::switch_row(ui, "开机自启动", "登录 Windows 后自动在系统托盘启动星幕，不弹出主窗口。默认开启，可随时在这里关闭。", &mut auto) {
                match crate::autostart::set_autostart(auto) {
                    Ok(_) => { self.settings.autostart = auto; changed = true; }
                    Err(e) => self.toast(format!("设置开机自启动失败：{e}"), false),
                }
            }
        });

        group_label(ui, "更新");
        group_card(ui, |ui| {
            let mut ac = self.settings.auto_check;
            if theme::switch_row(ui, "启动时自动检查更新", "启动星幕时自动识别新版本，不打断当前工作。", &mut ac) {
                self.settings.auto_check = ac; changed = true;
            }
            divider(ui);
            let mut ad = self.settings.auto_download;
            if theme::switch_row(ui, "发现新版本后自动下载", "后台分块下载安装包，支持断点续传与线路切换。", &mut ad) {
                self.settings.auto_download = ad; changed = true;
            }
        });
        ui.add_space(8.0);
        changed
    }

    fn settings_library_tab(&mut self, ui: &mut Ui) {
        ui.add_space(2.0);
        ui.label(theme::bold("素材库", 12.5, Color32::from_rgb(72, 78, 94)));
        ui.add_space(4.0);
        ui.label(RichText::new("音乐和视频一次导入，之后每个工程都能直接复用；剪辑时也可以在「素材库」标签里直接选用。").size(11.0).color(MUTED));
        ui.add_space(8.0);
        let mut filter = if self.library_filter == "audio" { "audio".to_string() } else { "video".to_string() };
        group_card(ui, |ui| {
            ui.add_space(2.0);
            // 旧 07：灰底分段轨 + 白色选中胶囊（蓝字）
            {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::hover());
                ui.painter().rect(rect, CornerRadius::same(12), Color32::from_rgb(238, 240, 244), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 13)), egui::StrokeKind::Inside);
                let half = (rect.width() - 6.0) * 0.5;
                for (i, (id, label, ic)) in [("video", "视频素材", icons::video as theme::IconFn), ("audio", "音乐素材", icons::music as theme::IconFn)].iter().enumerate() {
                    let r = Rect::from_min_size(egui::pos2(rect.left() + 3.0 + i as f32 * half, rect.top() + 3.0), Vec2::new(half, rect.height() - 6.0));
                    let resp = ui.interact(r, ui.id().with(("lib_filter_tab", i)), Sense::click());
                    let sel = filter == *id;
                    if sel {
                        ui.painter().rect_filled(r, CornerRadius::same(9), SURFACE);
                        ui.painter().rect_stroke(r, CornerRadius::same(9), Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 18)), egui::StrokeKind::Inside);
                    }
                    let tw = ui.painter().layout_no_wrap(label.to_string(), if sel { theme::bold_font(11.5) } else { FontId::proportional(11.5) }, TEXT).size().x;
                    let cx = r.center().x;
                    ic(ui.painter(), Rect::from_center_size(egui::pos2(cx - tw * 0.5 - 11.0, r.center().y), Vec2::splat(14.0)), if sel { Color32::from_rgb(46, 107, 255) } else { TEXT2 });
                    ui.painter().text(egui::pos2(cx + 6.0, r.center().y), Align2::CENTER_CENTER, *label, if sel { theme::bold_font(11.5) } else { FontId::proportional(11.5) }, if sel { Color32::from_rgb(46, 107, 255) } else { TEXT2 });
                    if resp.clicked() && !sel {
                        filter = (*id).to_string();
                    }
                }
            }
            ui.add_space(10.0);
            let cw = (ui.available_width() - 10.0) * 0.5;
            ui.horizontal(|ui| {
                if theme::action_pill(ui, "一键扫描本地视频", Some(icons::refresh), Some(cw), 36.0, PillKind::Primary).clicked() {
                    self.scan_local();
                }
                ui.add_space(10.0);
                if theme::action_pill(ui, "导入本地视频", Some(icons::upload), Some(cw), 36.0, PillKind::Ghost).clicked() {
                    self.import_library_files();
                }
            });
            ui.add_space(2.0);
            if let Some(list) = self.scan_candidates.clone() {
                ui.label(RichText::new(format!("扫描到 {} 个本地视频，可在弹窗中挑选加入素材库。", list.len())).size(11.0).color(MUTED));
            } else {
                ui.label(RichText::new("扫描会检查系统视频、下载、桌面等常用目录；也可以手动选择任意本地视频（mp4 / mov / mkv / webm）。").size(11.0).color(MUTED));
            }
            ui.add_space(4.0);
        });
        ui.add_space(10.0);
        if filter != self.library_filter {
            self.library_filter = filter.clone();
        }
        ui.horizontal(|ui| {
            let count = self.library_items.iter().filter(|it| it.kind == filter).count();
            ui.label(theme::bold(&format!("素材库 · {}", count), 12.5, TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                egui::ComboBox::from_id_salt("library_sort_modal")
                    .selected_text(match self.library_sort.as_str() {
                        "name" => "名称 A→Z",
                        "name_desc" => "名称 Z→A",
                        "dur_long" => "时长最长",
                        "dur_short" => "时长最短",
                        "size_big" => "文件最大",
                        "size_small" => "文件最小",
                        _ => "最近添加",
                    })
                    .width(118.0)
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
        });
        ui.add_space(6.0);
        let mut items: Vec<LibraryItem> = self.library_items.iter().filter(|it| it.kind == filter).cloned().collect();
        match self.library_sort.as_str() {
            "name" => items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            "name_desc" => items.sort_by(|a, b| b.name.to_lowercase().cmp(&a.name.to_lowercase())),
            "dur_long" => items.sort_by(|a, b| b.duration.partial_cmp(&a.duration).unwrap_or(std::cmp::Ordering::Equal)),
            "dur_short" => items.sort_by(|a, b| a.duration.partial_cmp(&b.duration).unwrap_or(std::cmp::Ordering::Equal)),
            "size_big" => items.sort_by(|a, b| b.size.cmp(&a.size)),
            "size_small" => items.sort_by(|a, b| a.size.cmp(&b.size)),
            _ => items.sort_by(|a, b| b.added_at.cmp(&a.added_at)),
        }
        if self.library_loading {
            ui.horizontal(|ui| { ui.spinner(); ui.label(RichText::new("正在读取素材库…").size(12.0).color(MUTED)); });
        }
        if items.is_empty() && !self.library_loading {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 120.0), Sense::hover());
            theme::soft_shadow(ui.painter(), r, 16, 12);
            ui.painter().rect(r, CornerRadius::same(16), SURFACE, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
            ui.painter().text(r.center() - Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, "素材库还是空的。", theme::bold_font(13.5), TEXT);
            ui.painter().text(r.center() + Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, "导入一段视频或一首配乐，之后开新工程时就不必反复找文件。", FontId::proportional(11.5), MUTED);
            return;
        }
        let mut to_remove: Option<String> = None;
        let mut to_open: Option<String> = None;
        let mut to_attach: Option<String> = None;
        Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(16)).inner_margin(Margin::symmetric(14, 6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let total = items.len();
            for (idx, it) in items.iter().enumerate() {
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    let is_video = it.kind == "video";
                    let (thumb, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                    ui.painter().rect_filled(thumb, CornerRadius::same(10), if is_video { Color32::from_rgb(232, 239, 255) } else { Color32::from_rgb(232, 244, 238) });
                    if is_video { icons::video(ui.painter(), Rect::from_center_size(thumb.center(), Vec2::splat(18.0)), PRIMARY_DARK); } else { icons::music(ui.painter(), Rect::from_center_size(thumb.center(), Vec2::splat(18.0)), SUCCESS); }
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(theme::bold(&theme::truncate(&it.name, 34), 12.5, TEXT));
                        let meta = if is_video {
                            format!("{}×{} · {} · {}", it.width, it.height, theme::format_duration_short(it.duration), fmt_size(it.size))
                        } else {
                            format!("{} · {}", theme::format_duration_short(it.duration), fmt_size(it.size))
                        };
                        ui.label(RichText::new(meta).size(11.0).color(MUTED));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("移除").size(11.0).color(MUTED)).frame(false)).clicked() {
                            to_remove = Some(it.id.clone());
                        }
                        if is_video {
                            if theme::soft_button(ui, "开新工程").clicked() { to_open = Some(it.id.clone()); }
                        } else {
                            let in_editor = self.editor.is_some();
                            ui.add_enabled_ui(in_editor, |ui| {
                                if theme::soft_button(ui, "加入当前工程").clicked() { to_attach = Some(it.id.clone()); }
                            });
                        }
                    });
                });
                ui.add_space(5.0);
                if idx + 1 < total { divider(ui); }
            }
        });
        if let Some(id) = to_remove {
            match library::remove_library_item(&self.paths, &id) {
                Ok(_) => { self.toast("已从素材库移除", true); self.refresh_library(); }
                Err(e) => self.toast(format!("移除失败：{e}"), false),
            }
        }
        if let Some(id) = to_open {
            match library::create_project_from_library(&self.paths, &id) {
                Ok(p) => {
                    self.settings_modal = None;
                    self.screen = crate::app::Screen::Home;
                    self.open_editor(p);
                    self.reload_projects();
                }
                Err(e) => self.toast(format!("创建工程失败：{e}"), false),
            }
        }
        if let Some(id) = to_attach {
            if let Some(ed) = self.editor.as_mut() {
                match library::attach_library_music(&self.paths, &ed.project.id, &id) {
                    Ok(track) => { ed.apply_music(track); self.toast("已设为当前工程配乐", true); }
                    Err(e) => self.toast(format!("设置配乐失败：{e}"), false),
                }
            }
        }
    }

    fn settings_scenes_tab(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.label(theme::bold("内置场景模板", 13.0, TEXT));
        ui.add_space(3.0);
        ui.label(RichText::new("剪辑时可在右上角「场景预设」一键套用，也可以把当前外观另存为你的专属预设。").size(11.0).color(MUTED));
        ui.add_space(12.0);
        let presets: [(&str, &str); 6] = [
            ("default", "星幕默认"),
            ("midnight", "极夜影院"),
            ("moon", "月白卡片"),
            ("vertical", "竖屏星语"),
            ("square", "方寸星河"),
            ("clean", "素净教程"),
        ];
        let gap = 10.0_f32;
        let cw = (ui.available_width() - gap * 2.0) / 3.0;
        let ch = 208.0_f32;
        for chunk in presets.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (id, name) in chunk {
                    let mut scene = crate::model::Scene::default();
                    crate::editor::apply_scene_preset(&mut scene, id);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(cw, ch), Sense::hover());
                    theme::soft_shadow(ui.painter(), r, 16, 14);
                    ui.painter().rect(r, CornerRadius::same(15), SURFACE, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
                    let prev = Rect::from_min_size(r.min, Vec2::new(cw, ch - 46.0));
                    let inner_r = Rect::from_min_size(prev.min + Vec2::new(3.0, 3.0), prev.size() - Vec2::new(6.0, 4.0));
                    let c1 = parse_hex(&scene.bg_from).unwrap_or(Color32::from_rgb(24, 40, 90));
                    let c2 = parse_hex(&scene.bg_to).unwrap_or(Color32::from_rgb(8, 12, 30));
                    let pref = ui.painter().with_clip_rect(prev);
                    paint_gradient(&pref, inner_r, c1, c2, scene.bg_angle);
                    // 居中样机占位：按比例画内层画布并叠星幕标记
                    let ratio = scene.ratio.split_once(':').and_then(|(a, b)| Some(a.parse::<f32>().ok()? / b.parse::<f32>().ok()?)).unwrap_or(16.0 / 9.0);
                    let max_w = prev.width() * 0.52;
                    let max_h = prev.height() * 0.64;
                    let (iw, ih) = if max_w / max_h > ratio { (max_h * ratio, max_h) } else { (max_w, max_w / ratio) };
                    let inner = Rect::from_center_size(prev.center() + Vec2::new(0.0, 2.0), Vec2::new(iw, ih));
                    let light_bg = luminance(c1) + luminance(c2) > 330.0;
                    let fill = if light_bg { Color32::from_rgba_unmultiplied(255, 255, 255, 150) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 22) };
                    let border = if light_bg { Color32::from_rgba_unmultiplied(70, 90, 130, 40) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 40) };
                    ui.painter().rect(inner, CornerRadius::same((scene.radius * 2.2).clamp(2.0, 12.0) as u8), fill, Stroke::new(1.0, border), egui::StrokeKind::Inside);
                    theme::draw_logo_at(ui.painter(), Rect::from_center_size(inner.center(), Vec2::splat(24.0)));
                    ui.painter().text(egui::pos2(r.left() + 12.0, r.bottom() - 28.0), Align2::LEFT_CENTER, *name, theme::bold_font(12.5), TEXT);
                    ui.painter().text(egui::pos2(r.left() + 12.0, r.bottom() - 12.0), Align2::LEFT_CENTER, format!("{} · 圆角 {} · 边距 {}", scene.ratio, scene.radius, scene.padding), FontId::proportional(9.8), MUTED);
                }
            });
            ui.add_space(gap);
        }
        ui.add_space(2.0);
        ui.label(RichText::new("模板只是起点：在剪辑台右侧「画布」里可以继续调整背景、外框、留白与镜头质感。").size(10.5).color(FAINT));
    }

    fn apply_scene_preset(&mut self, name: &str, from: &str, to: &str, angle: f64) {
        let paths = self.paths.clone();
        if let Some(ed) = self.editor.as_mut() {
            ed.project.scene.bg_name = name.to_string();
            ed.project.scene.bg_from = from.to_string();
            ed.project.scene.bg_to = to.to_string();
            ed.project.scene.bg_angle = angle;
            ed.project.scene.bg_image.clear();
            if let Ok(saved) = crate::services::save_project(&paths, ed.project.clone()) {
                ed.project = saved;
                self.toast(format!("已应用场景模板「{name}」"), true);
            } else {
                self.toast("保存场景模板失败", false);
            }
        }
    }

    fn settings_shortcuts_tab(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.label(theme::bold("快捷键", 16.0, TEXT));
        ui.add_space(2.0);
        ui.label(RichText::new("剪辑台常用操作；在输入框打字时不会触发单键快捷键。").size(11.5).color(MUTED));
        ui.add_space(10.0);
        group_card(ui, |ui| {
            let rows: [(&[&str], &str); 10] = [
                (&["空格"], "播放 / 暂停预览"),
                (&["S"], "在播放头处分割所选片段"),
                (&["D", "Delete"], "删除所选片段、字幕或标题"),
                (&["Ctrl", "D"], "复制所选片段、字幕或标题"),
                (&["M"], "在播放头处添加标记"),
                (&["Ctrl", "Z"], "撤销上一步操作"),
                (&["Ctrl", "Shift", "Z"], "重做"),
                (&["Ctrl", "S"], "保存当前工程"),
                (&["Ctrl", "E"], "打开导出面板"),
                (&["Esc"], "取消选择 / 关闭当前弹窗"),
            ];
            for (i, (keys, desc)) in rows.iter().enumerate() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(*desc).size(12.0).color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for k in keys.iter().rev() {
                            keycap(ui, k);
                        }
                    });
                });
                ui.add_space(6.0);
                if i + 1 < rows.len() { divider(ui); }
            }
        });
    }

    fn settings_about_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) -> bool {
        ui.add_space(4.0);
        ui.label(theme::bold("关于星幕", 12.5, Color32::from_rgb(72, 78, 94)));
        ui.add_space(7.0);
        group_card(ui, |ui| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let (logo, _) = ui.allocate_exact_size(Vec2::splat(50.0), Sense::hover());
                theme::draw_logo_at(ui.painter(), logo);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::bold("StarVeil", 21.0, Color32::from_rgb(36, 84, 199)));
                        ui.label(theme::bold("星幕", 15.0, Color32::from_rgb(64, 78, 106)));
                    });
                    ui.label(RichText::new(format!("Desktop v{} · 启明星 · MIT-0", APP_VERSION)).size(10.5).color(FAINT));
                });
            });
            ui.add_space(9.0);
            ui.label(RichText::new("星幕是一款 Windows 端的自动运镜录屏与剪辑工作室：录下屏幕操作，点击自动生成推近与运镜，在时间线上精剪、加字幕与场景，再导出成片。").size(11.5).color(Color32::from_rgb(80, 86, 102)));
            ui.add_space(10.0);
        });
        ui.add_space(14.0);
        ui.label(theme::bold("版本更新", 12.5, Color32::from_rgb(72, 78, 94)));
        ui.add_space(7.0);
        group_card(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(theme::bold(&format!("当前版本 v{}", APP_VERSION), 13.0, TEXT));
                    ui.add_space(2.0);
                    ui.label(RichText::new("开发阶段 0.x，只接收低于 1.0.0 的版本。").size(10.5).color(MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.update.checking {
                        ui.spinner();
                        ui.label(RichText::new("正在检查…").size(11.5).color(MUTED));
                    } else if theme::action_pill(ui, "检查更新", Some(icons::refresh), None, 30.0, theme::PillKind::Primary).clicked() {
                        self.check_update_now();
                    }
                    if theme::soft_button(ui, "本次更新").clicked() {
                        self.announcement_open = true;
                    }
                });
            });
            ui.add_space(6.0);
            divider(ui);
            ui.add_space(6.0);
            self.show_update_block(ui, ctx);
            ui.add_space(8.0);
        });
        ui.add_space(14.0);
        ui.label(theme::bold("使用指南", 12.5, Color32::from_rgb(72, 78, 94)));
        ui.add_space(7.0);
        group_card(ui, |ui| {
            let steps: [(&str, &str, &str); 5] = [
                ("01", "录一段操作", "在「新建录制」里选显示器或窗口，设置帧率与麦克风。开始后每次点击都会记录为运镜依据。"),
                ("02", "让镜头自己动", "点击会生成推近与回落，连续的点击合并为一次运镜，焦点平滑移动。右栏可调倍率、停留与缓动。"),
                ("03", "剪掉口误", "把播放头移到口误开头按 S 切开，移到结尾再按 S，选中中间片段按 D 删除，后面的画面自动接上。"),
                ("04", "字幕与场景", "在字幕页添加并校对台词，在画布页调比例、背景与圆角；需要配乐时点左侧「音乐」直接添加本地音乐或从素材库选曲。"),
                ("05", "导出成片", "按 Ctrl + E 打开导出，选择 1080p / 720p、帧率与画质，导出为 MP4 或仅音频 M4A。"),
            ];
            for (i, (num, title, desc)) in steps.iter().enumerate() {
                ui.add_space(9.0);
                ui.horizontal(|ui| {
                    ui.label(theme::bold(*num, 10.5, PRIMARY_DARK));
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(theme::bold(*title, 12.0, TEXT));
                        ui.add_space(2.0);
                        ui.label(RichText::new(*desc).size(10.3).color(MUTED));
                    });
                });
                ui.add_space(9.0);
                if i + 1 < steps.len() { divider(ui); }
            }
        });
        ui.add_space(14.0);
        ui.label(theme::bold("链接与致谢", 12.5, Color32::from_rgb(72, 78, 94)));
        ui.add_space(7.0);
        group_card(ui, |ui| {
            ui.add_space(4.0);
            ui.hyperlink_to(RichText::new("星幕 GitHub 仓库 ↗").size(12.0).color(TEXT), "https://github.com/wang-stares/starveil-desktop");
            ui.add_space(6.0);
            divider(ui);
            ui.add_space(6.0);
            ui.hyperlink_to(RichText::new("作者 wang-stares ↗").size(12.0).color(TEXT), "https://github.com/wang-stares");
            ui.add_space(6.0);
        });
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("数据仅保存在本机 · 无联网遥测").size(10.5).color(FAINT));
        });
        false
    }

    fn import_library_files(&mut self) {
        let files = crate::import_ui::pick_video_audio_files();
        if files.is_empty() {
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

    pub fn show_scan_modal(&mut self, ctx: &egui::Context) {
        let Some(list) = self.scan_candidates.clone() else { return };
        let screen = ctx.content_rect();
        let mut close = false;
        let mut add: Vec<String> = Vec::new();
        egui::Area::new(egui::Id::new("scan_modal_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(86));
                if resp.clicked() {
                    close = true;
                }
            });
        egui::Area::new(egui::Id::new("scan_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(20)).inner_margin(Margin::same(22)).stroke(Stroke::new(1.0, BORDER)).show(ui, |ui| {
                    ui.set_width(600.0);
                    ui.horizontal(|ui| {
                        ui.label(theme::bold("本地视频", 17.0, TEXT));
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
            ui.label(theme::bold(&format!("v{} → v{}", info.current_version, info.latest_version), 14.0, TEXT));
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
                let ratio = if prog.total > 0 { (prog.downloaded as f32 / prog.total as f32).clamp(0.0, 1.5) } else { 0.0 };
                ui.add(egui::ProgressBar::new(ratio.min(1.0)).animate(true).text(format!("{}  {:.1} MB / {:.1} MB", prog.phase, prog.downloaded as f64 / 1048576.0, prog.total as f64 / 1048576.0)));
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
            } else if info.asset.is_some() {
                if theme::primary_button(ui, "下载更新").clicked() {
                    self.start_update_download(&info, ctx);
                }
            } else {
                ui.label(RichText::new("该版本没有匹配的 Windows 安装包，请前往发布页下载。").size(12.5).color(WARN));
            }
            if !info.release_url.is_empty() {
                ui.label(RichText::new("发布页：").size(12.0).color(FAINT));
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
            let mut confirm = false;
            modal_shell(ctx, "delete_modal", 420.0, 190.0, |ui, rect| {
                ui.painter().text(rect.min + Vec2::new(24.0, 22.0), Align2::LEFT_TOP, "删除工程", theme::bold_font(18.0), TEXT);
                ui.painter().text(rect.min + Vec2::new(24.0, 58.0), Align2::LEFT_TOP, format!("确定删除「{}」吗？", theme::truncate(&name, 24)), FontId::proportional(13.0), TEXT);
                ui.painter().text(rect.min + Vec2::new(24.0, 82.0), Align2::LEFT_TOP, "工程里的素材、配乐与已导出文件都会一并移除，无法恢复。", FontId::proportional(11.5), MUTED);
                let cancel_rect = Rect::from_min_size(egui::pos2(rect.right() - 24.0 - 152.0, rect.bottom() - 54.0), Vec2::new(74.0, 32.0));
                let del_rect = Rect::from_min_size(egui::pos2(rect.right() - 24.0 - 72.0, rect.bottom() - 54.0), Vec2::new(72.0, 32.0));
                let cr = ui.interact(cancel_rect, ui.id().with("del_cancel"), Sense::click());
                let dr = ui.interact(del_rect, ui.id().with("del_ok"), Sense::click());
                paint_btn(ui.painter(), cancel_rect, "取消", false, cr.hovered());
                paint_btn(ui.painter(), del_rect, "删除", true, dr.hovered());
                if cr.clicked() { self.pending_delete = None; }
                if dr.clicked() { confirm = true; }
            });
            if confirm {
                match crate::services::delete_project(&self.paths, &id) {
                    Ok(_) => { self.toast("工程已删除", true); self.reload_projects(); }
                    Err(e) => self.toast(format!("删除失败：{e}"), false),
                }
                self.pending_delete = None;
            }
        }
        // 重命名项目
        if let Some((id, mut name)) = self.pending_rename.clone() {
            let mut save = false;
            modal_shell(ctx, "rename_modal", 440.0, 210.0, |ui, rect| {
                ui.painter().text(rect.min + Vec2::new(24.0, 22.0), Align2::LEFT_TOP, "重命名项目", theme::bold_font(18.0), TEXT);
                ui.painter().text(rect.min + Vec2::new(24.0, 54.0), Align2::LEFT_TOP, "给工程起一个更容易认出来的名字。", FontId::proportional(11.5), MUTED);
                let input_rect = Rect::from_min_size(rect.min + Vec2::new(24.0, 88.0), Vec2::new(rect.width() - 48.0, 40.0));
                ui.painter().rect(input_rect, CornerRadius::same(11), Color32::from_rgb(247, 248, 250), Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 107, 255, 110)), egui::StrokeKind::Inside);
                ui.scope_builder(egui::UiBuilder::new().max_rect(input_rect.shrink2(Vec2::new(10.0, 6.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
                    let te = egui::TextEdit::singleline(&mut name).frame(egui::Frame::new().fill(Color32::TRANSPARENT)).desired_width(f32::INFINITY).font(theme::bold_font(13.0)).text_color(TEXT);
                    let resp = ui.add(te);
                    if self.rename_focus {
                        resp.request_focus();
                        self.rename_focus = false;
                    }
                });
                let cancel_rect = Rect::from_min_size(egui::pos2(rect.right() - 24.0 - 152.0, rect.bottom() - 54.0), Vec2::new(74.0, 32.0));
                let ok_rect = Rect::from_min_size(egui::pos2(rect.right() - 24.0 - 72.0, rect.bottom() - 54.0), Vec2::new(72.0, 32.0));
                let cr = ui.interact(cancel_rect, ui.id().with("ren_cancel"), Sense::click());
                let okr = ui.interact(ok_rect, ui.id().with("ren_ok"), Sense::click());
                paint_btn(ui.painter(), cancel_rect, "取消", false, cr.hovered());
                paint_btn(ui.painter(), ok_rect, "保存", true, okr.hovered());
                if cr.clicked() { self.pending_rename = None; }
                if okr.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) { save = true; }
            });
            if save {
                let trimmed = name.trim().to_string();
                if !trimmed.is_empty() {
                    if let Some(p) = self.projects.iter_mut().find(|p| p.id == id) {
                        p.name = trimmed;
                        match crate::services::save_project(&self.paths, p.clone()) {
                            Ok(_) => { self.toast("项目已重命名", true); }
                            Err(e) => self.toast(format!("重命名失败：{e}"), false),
                        }
                    }
                    self.pending_rename = None;
                    self.reload_projects();
                }
            } else if self.pending_rename.is_some() {
                self.pending_rename = Some((id, name));
            }
        }
        // 安装更新确认
        if let Some(path) = self.pending_install.clone() {
            let mut confirm = false;
            let mut cancel = false;
            modal_shell(ctx, "install_modal", 420.0, 190.0, |ui, rect| {
                ui.painter().text(rect.min + Vec2::new(24.0, 22.0), Align2::LEFT_TOP, "安装更新", theme::bold_font(18.0), TEXT);
                ui.painter().text(rect.min + Vec2::new(24.0, 58.0), Align2::LEFT_TOP, "星幕会退出并启动安装程序。", FontId::proportional(13.0), TEXT);
                ui.painter().text(rect.min + Vec2::new(24.0, 82.0), Align2::LEFT_TOP, "安装完成后重新打开即可使用新版本。", FontId::proportional(11.5), MUTED);
                let cancel_rect = Rect::from_min_size(egui::pos2(rect.right() - 24.0 - 176.0, rect.bottom() - 54.0), Vec2::new(74.0, 32.0));
                let ok_rect = Rect::from_min_size(egui::pos2(rect.right() - 24.0 - 96.0, rect.bottom() - 54.0), Vec2::new(96.0, 32.0));
                let cr = ui.interact(cancel_rect, ui.id().with("inst_cancel"), Sense::click());
                let oke = ui.interact(ok_rect, ui.id().with("inst_ok"), Sense::click());
                paint_btn(ui.painter(), cancel_rect, "取消", false, cr.hovered());
                paint_btn(ui.painter(), ok_rect, "退出并安装", true, oke.hovered());
                if cr.clicked() { cancel = true; }
                if oke.clicked() { confirm = true; }
            });
            if cancel { self.pending_install = None; }
            if confirm {
                match updater::install_update(&self.paths, &path) {
                    Ok(_) => std::process::exit(0),
                    Err(e) => { self.toast(format!("启动安装失败：{e}"), false); self.pending_install = None; }
                }
            }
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
                ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(120));
            });
        egui::Area::new(egui::Id::new("announcement_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                Frame::new()
                    .fill(SURFACE)
                    .corner_radius(CornerRadius::same(22))
                    .inner_margin(Margin::same(24))
                    .stroke(Stroke::new(1.0, BORDER))
                    .show(ui, |ui| {
                        ui.set_width(620.0);
                        ui.horizontal(|ui| {
                            theme::chip(ui, "版本更新公告", PRIMARY_DARK, PRIMARY_SOFT);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(format!("当前版本 v{}", APP_VERSION)).size(12.0).color(FAINT));
                            });
                        });
                        ui.add_space(10.0);
                        ui.label(theme::bold(&format!("v{} · {}", note.version, note.title), 21.0, TEXT));
                        ui.add_space(4.0);
                        ui.label(RichText::new("这一版带来以下变化，感谢继续使用星幕。").size(12.5).color(MUTED));
                        ui.add_space(12.0);
                        Frame::new()
                            .fill(SURFACE_SOFT)
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ScrollArea::vertical()
                                    .max_height(420.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        for sec in &note.sections {
                                            ui.label(theme::bold(&sec.heading, 13.0, PRIMARY_DARK));
                                            ui.add_space(4.0);
                                            for item in &sec.items {
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(RichText::new("•").size(12.5).color(FAINT));
                                                    ui.add(egui::Label::new(RichText::new(item).size(12.5).color(TEXT)).wrap());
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
        let top_y = if self.editor.is_some() { 104.0 } else { 62.0 };
        let mut close = false;
        egui::Area::new(egui::Id::new("toast"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_TOP, [0.0, top_y])
            .show(ctx, |ui| {
                // 旧 .toast：白底蓝字胶囊 + 绿勾/警示图标 + 关闭
                Frame::new()
                    .fill(Color32::from_rgb(249, 250, 251))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(24, 24, 22, 27)))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(13, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(17.0), Sense::hover());
                            if t.ok {
                                let c = ir.center();
                                ui.painter().circle_stroke(c, 7.5, Stroke::new(1.4, Color32::from_rgb(30, 160, 90)));
                                icons::check(ui.painter(), Rect::from_center_size(c, Vec2::splat(10.0)), Color32::from_rgb(30, 160, 90));
                            } else {
                                let c = ir.center();
                                ui.painter().circle_stroke(c, 7.5, Stroke::new(1.4, Color32::from_rgb(214, 130, 30)));
                                icons::close(ui.painter(), Rect::from_center_size(c, Vec2::splat(8.0)), Color32::from_rgb(214, 130, 30));
                            }
                            ui.label(RichText::new(&t.text).size(12.5).color(Color32::from_rgb(36, 84, 199)));
                            let (xr, xresp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                            icons::close(ui.painter(), Rect::from_center_size(xr.center(), Vec2::splat(10.0)), if xresp.hovered() { TEXT } else { MUTED });
                            if xresp.clicked() { close = true; }
                        });
                    });
            });
        if close {
            self.toast = None;
        }
    }
}

fn setting_row_changed(ui: &mut Ui, title: &str, desc: &str, _unused: impl FnOnce(), value: &mut String, opts: &[(&str, &str)], item_w: f32) -> bool {
    let mut changed = false;
    let mut v = value.clone();
    setting_row(ui, title, desc, |ui| {
        if choice_seg(ui, &mut v, opts, item_w) {
            changed = true;
        }
    });
    if changed { *value = v; }
    changed
}

fn modal_shell(ctx: &egui::Context, id: &str, w: f32, h: f32, add_contents: impl FnOnce(&mut Ui, Rect)) {
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new((id, "backdrop")))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
            ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(120));
        });
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
            theme::soft_shadow(ui.painter(), rect, 22, 64);
            ui.painter().rect(rect, CornerRadius::same(22), Color32::from_rgb(250, 251, 253), Stroke::new(1.0, BORDER_STRONG), egui::StrokeKind::Inside);
            add_contents(ui, rect);
        });
}

fn paint_btn(painter: &egui::Painter, rect: Rect, label: &str, primary: bool, hovered: bool) {
    let (bg, fg, stroke) = if primary {
        (if hovered { Color32::from_rgb(37, 94, 235) } else { PRIMARY }, Color32::WHITE, Stroke::NONE)
    } else {
        (if hovered { Color32::from_rgb(241, 244, 250) } else { SURFACE }, TEXT, Stroke::new(1.0, BORDER_STRONG))
    };
    painter.rect(rect, CornerRadius::same(10), bg, stroke, egui::StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, label, theme::bold_font(12.0), fg);
}

fn parse_hex(hex: &str) -> Option<Color32> {
    let h = hex.trim_start_matches('#');
    if h.len() != 6 { return None; }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

fn paint_gradient(painter: &egui::Painter, rect: Rect, c1: Color32, c2: Color32, angle_deg: f64) {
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

fn luminance(c: egui::Color32) -> f32 {
    0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32
}
