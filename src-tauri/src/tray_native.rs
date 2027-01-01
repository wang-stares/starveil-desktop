//! 原生系统托盘：Windows 使用 tray-icon，其他平台为占位。

use std::sync::atomic::{AtomicBool, Ordering};

static PENDING_SHOW: AtomicBool = AtomicBool::new(false);
static PENDING_QUIT: AtomicBool = AtomicBool::new(false);
static PENDING_HIDE: AtomicBool = AtomicBool::new(false);

pub fn take_show() -> bool {
    PENDING_SHOW.swap(false, Ordering::SeqCst)
}

pub fn take_quit() -> bool {
    PENDING_QUIT.swap(false, Ordering::SeqCst)
}

pub fn take_hide() -> bool {
    PENDING_HIDE.swap(false, Ordering::SeqCst)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use eframe::egui;
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIconBuilder};

    pub fn init(ctx: egui::Context, rgba: Vec<u8>, w: u32, h: u32) -> Option<tray_icon::TrayIcon> {
        let icon = Icon::from_rgba(rgba, w, h).ok()?;
        let menu = Menu::new();
        let show = MenuItem::with_id("show", "显示星幕", true, None);
        let hide = MenuItem::with_id("hide", "隐藏到托盘", true, None);
        let quit = MenuItem::with_id("quit", "退出星幕", true, None);
        let _ = menu.append_items(&[&show, &hide, &PredefinedMenuItem::separator(), &quit]);
        let tray = TrayIconBuilder::new()
            .with_tooltip("星幕 StarVeil")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .build()
            .ok()?;
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            loop {
                let mut touched = false;
                while let Ok(ev) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                    match ev.id().0.as_str() {
                        "show" => {
                            PENDING_SHOW.store(true, Ordering::SeqCst);
                            touched = true;
                        }
                        "hide" => {
                            PENDING_HIDE.store(true, Ordering::SeqCst);
                            touched = true;
                        }
                        "quit" => {
                            PENDING_QUIT.store(true, Ordering::SeqCst);
                            touched = true;
                        }
                        _ => {}
                    }
                }
                while let Ok(ev) = tray_icon::TrayIconEvent::receiver().try_recv() {
                    if let tray_icon::TrayIconEvent::DoubleClick { .. } = ev {
                        PENDING_SHOW.store(true, Ordering::SeqCst);
                        touched = true;
                    }
                }
                if touched {
                    ctx2.request_repaint();
                }
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
        });
        Some(tray)
    }
}

pub struct TrayHandle {
    #[cfg(windows)]
    _tray: tray_icon::TrayIcon,
}

#[cfg(windows)]
pub fn init(ctx: eframe::egui::Context, rgba: Vec<u8>, w: u32, h: u32) -> Option<TrayHandle> {
    imp::init(ctx, rgba, w, h).map(|t| TrayHandle { _tray: t })
}

#[cfg(not(windows))]
pub fn init(_ctx: eframe::egui::Context, _rgba: Vec<u8>, _w: u32, _h: u32) -> Option<TrayHandle> {
    None
}
