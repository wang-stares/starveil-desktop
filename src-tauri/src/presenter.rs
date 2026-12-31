//! 录制悬浮岛：开始录制时隐藏主窗口，在所选显示器的指定位置显示一个无边框、置顶的小窗；
//! 结束或放弃录制时隐藏悬浮岛并唤回主窗口。

use tauri::{AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize};

/// 悬浮岛 CSS 逻辑宽高（与前端 RecordingIsland 保持一致）。
pub const ISLAND_LOGICAL_WIDTH: f64 = 420.0;
pub const ISLAND_LOGICAL_HEIGHT: f64 = 56.0;

/// 计算悬浮岛的物理尺寸与位置。`position` 取值：top-center / top-left / left-center / top-right。
pub fn island_geometry(
    position: &str,
    monitor_x: i32,
    monitor_y: i32,
    monitor_w: u32,
    monitor_h: u32,
    scale: f64,
) -> (i32, i32, u32, u32) {
    let scale = if scale.is_finite() && scale > 0.1 { scale } else { 1.0 };
    let w = (ISLAND_LOGICAL_WIDTH * scale).round().max(1.0) as u32;
    let h = (ISLAND_LOGICAL_HEIGHT * scale).round().max(1.0) as u32;
    let margin = (14.0 * scale).round() as i32;
    let mw = monitor_w as i32;
    let mh = monitor_h as i32;
    let (x, y) = match position {
        "top-left" => (monitor_x + margin, monitor_y + margin),
        "left-center" => (monitor_x + margin, monitor_y + (mh - h as i32).max(0) / 2),
        "top-right" => (monitor_x + mw - w as i32 - margin, monitor_y + margin),
        _ => (monitor_x + (mw - w as i32) / 2, monitor_y + margin),
    };
    (x, y, w, h)
}

fn monitor_scale(monitors: Vec<Monitor>, x: i32, y: i32) -> Option<f64> {
    monitors
        .into_iter()
        .find(|m| m.position().x == x && m.position().y == y)
        .map(|m| m.scale_factor())
}

#[tauri::command]
pub fn begin_recording_presentation(
    app: AppHandle,
    monitor_x: i32,
    monitor_y: i32,
    monitor_width: u32,
    monitor_height: u32,
    position: String,
) -> Result<(), String> {
    let island = app
        .get_webview_window("island")
        .ok_or_else(|| "录制悬浮岛窗口未就绪".to_string())?;
    let main = app.get_webview_window("main");
    let scale = monitor_scale(island.available_monitors().unwrap_or_default(), monitor_x, monitor_y)
        .or_else(|| main.as_ref().and_then(|m| m.scale_factor().ok()))
        .unwrap_or(1.0);
    let (x, y, w, h) = island_geometry(
        &position,
        monitor_x,
        monitor_y,
        monitor_width.max(1),
        monitor_height.max(1),
        scale,
    );
    island
        .set_size(PhysicalSize::new(w, h))
        .map_err(|e| format!("调整悬浮岛大小失败: {e}"))?;
    island
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|e| format!("放置悬浮岛失败: {e}"))?;
    let _ = island.set_always_on_top(true);
    let _ = island.set_skip_taskbar(true);
    island.show().map_err(|e| format!("显示悬浮岛失败: {e}"))?;
    if let Some(main) = main {
        let _ = main.hide();
    }
    // 通知悬浮岛：新一轮录制开始了，重置收起状态并拉取最新录制快照。
    let _ = app.emit("recording:island-shown", ());
    Ok(())
}

#[tauri::command]
pub fn exit_recording_presentation(app: AppHandle) {
    restore_main_window(&app);
}

/// 隐藏悬浮岛并恢复主窗口（结束录制、放弃录制、录制失败时调用）。幂等。
pub fn restore_main_window(app: &AppHandle) {
    if let Some(island) = app.get_webview_window("island") {
        let _ = island.hide();
    }
    let _ = app.emit("recording:island-hidden", ());
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::island_geometry;

    #[test]
    fn top_center_keeps_island_horizontally_centered() {
        let (x, y, w, h) = island_geometry("top-center", 0, 0, 1920, 1080, 1.0);
        assert_eq!((w, h), (420, 56));
        assert_eq!(x, 750);
        assert_eq!(y, 14);
    }

    #[test]
    fn positions_respect_monitor_origin_and_scale() {
        let (x, y, w, h) = island_geometry("top-left", 1920, 0, 2560, 1440, 1.25);
        assert_eq!((w, h), (525, 70));
        assert_eq!(x, 1920 + 18);
        assert_eq!(y, 18);

        let (x2, y2, w2, _) = island_geometry("top-right", 0, 0, 1920, 1080, 1.0);
        assert_eq!(x2, 1920 - 420 - 14);
        assert_eq!(y2, 14);
        assert_eq!(w2, 420);

        let (xl, yl, _, hl) = island_geometry("left-center", 0, 0, 1920, 1080, 1.0);
        assert_eq!(xl, 14);
        assert_eq!(yl, (1080 - hl as i32) / 2);
    }
}
