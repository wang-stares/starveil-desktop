//! 原生预览控制器：Windows 上挂载 D3D11 + Media Foundation 子窗口；
//! 其他平台只绘制占位说明（发布目标为 Windows）。

use crate::model::Project;
use eframe::egui;
use std::path::PathBuf;

#[cfg(windows)]
mod win;

pub struct PreviewController {
    #[cfg(windows)]
    engine: Option<win::Engine>,
    last_rect: (i32, i32, i32, i32),
    hidden: bool,
    pub error: Option<String>,
}

impl PreviewController {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            engine: None,
            last_rect: (0, 0, 0, 0),
            hidden: true,
            error: None,
        }
    }

    /// 在给定矩形内显示并渲染当前播放头；进入剪辑台时每帧调用。
    #[allow(unused_variables)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        frame: &eframe::Frame,
        rect: egui::Rect,
        project: &Project,
        asset_paths: &[PathBuf],
        time: f64,
        playing: bool,
    ) {
        #[cfg(not(windows))]
        {
            let painter = ui.painter_at(rect);
            let r = rect.shrink(1.0);
            painter.rect_filled(r, egui::CornerRadius::same(14), egui::Color32::from_rgb(14, 15, 19));
            let center = r.center();
            painter.text(
                center - egui::vec2(0.0, 16.0),
                egui::Align2::CENTER_CENTER,
                "原生 D3D11 预览引擎",
                egui::FontId::proportional(22.0),
                egui::Color32::from_rgb(232, 236, 245),
            );
            painter.text(
                center + egui::vec2(0.0, 16.0),
                egui::Align2::CENTER_CENTER,
                "画布与时间线为原生界面；视频解码在 Windows 上运行",
                egui::FontId::proportional(13.0),
                egui::Color32::from_rgb(140, 149, 168),
            );
            let _ = (playing, time, asset_paths, project);
        }
        #[cfg(windows)]
        {
            let ppp = ui.ctx().pixels_per_point();
            let x = (rect.min.x * ppp).round() as i32;
            let y = (rect.min.y * ppp).round() as i32;
            let w = (rect.width() * ppp).round().max(1.0) as i32;
            let h = (rect.height() * ppp).round().max(1.0) as i32;
            let parent = parent_hwnd(frame);
            if parent.is_none() {
                return;
            }
            if self.engine.is_none() {
                match win::Engine::new(parent.unwrap()) {
                    Ok(e) => self.engine = Some(e),
                    Err(e) => {
                        self.error = Some(e);
                        return;
                    }
                }
            }
            let engine = self.engine.as_mut().unwrap();
            if let Err(e) = engine.set_project(project, asset_paths) {
                self.error = Some(e);
            }
            if let Err(e) = engine.show_rect(x, y, w, h) {
                self.error = Some(e);
            }
            if let Err(e) = engine.render(project, time, playing) {
                self.error = Some(e);
            }
            self.last_rect = (x, y, w, h);
            self.hidden = false;
        }
    }

    pub fn hide(&mut self, _frame: &eframe::Frame) {
        self.hide_now();
    }

    /// 不依赖 eframe::Frame 的隐藏入口（关闭编辑器 / 弹窗结束时调用）。
    pub fn hide_now(&mut self) {
        if self.hidden {
            return;
        }
        #[cfg(windows)]
        if let Some(e) = self.engine.as_mut() {
            e.hide();
        }
        self.hidden = true;
    }
}

#[cfg(windows)]
fn parent_hwnd(frame: &eframe::Frame) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = frame.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as isize),
        _ => None,
    }
}
