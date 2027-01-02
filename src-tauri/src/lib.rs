pub mod audio;
pub mod autostart;
pub mod commands;
pub mod exporter;
mod library;
pub mod ffmpeg;
pub mod input_hook;
pub mod media_server;
pub mod model;
pub mod presenter;
pub mod recorder;
pub mod sources;
mod tray;
pub mod updater;
#[cfg(windows)]
pub mod winhttp;

use commands::AppState;
use tauri::Manager;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let quitting = Arc::new(AtomicBool::new(false));
    let quitting_for_tray = quitting.clone();
    let quitting_for_window = quitting.clone();
    let launched_hidden = autostart::launched_by_autostart();
    tauri::Builder::default()
        .setup(move |app| {
            if let Err(err) = tray::setup(app, quitting_for_tray) {
                eprintln!("创建系统托盘失败：{err}");
            }
            if launched_hidden {
                if let Some(window) = app.get_webview_window("main") {
                    if let Err(err) = window.hide() {
                        eprintln!("开机自启动隐藏主窗口失败：{err}");
                    }
                }
            }
            Ok(())
        })
        .on_window_event(move |window, event| {
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if !quitting_for_window.load(Ordering::SeqCst) {
                    api.prevent_close();
                    if let Err(err) = window.hide() {
                        eprintln!("隐藏到系统托盘失败：{err}");
                    }
                }
            }
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::default())
        .manage(updater::UpdateState::default())
        .invoke_handler(tauri::generate_handler![
            commands::list_sources,
            commands::get_ffmpeg,
            commands::list_projects,
            commands::save_project,
            commands::delete_project,
            commands::duplicate_project,
            commands::preview_file,
            commands::ensure_project_preview,
            commands::ensure_asset_preview,
            commands::project_media_url,
            commands::import_video,
            commands::add_video_asset,
            commands::inspect_import_videos,
            commands::asset_poster,
            commands::asset_thumbs,
            commands::asset_waveform,
            commands::cancel_asset_thumbs,
            commands::import_background_image,
            library::list_library,
            library::scan_local_media,
            library::scan_media_folder,
            library::add_library_item,
            library::remove_library_item,
            library::create_project_from_library,
            library::attach_library_music,
            commands::start_recording,
            presenter::begin_recording_presentation,
            presenter::exit_recording_presentation,
            commands::recording_status,
            commands::pause_recording,
            commands::add_recording_marker,
            commands::stop_recording,
            commands::cancel_recording,
            commands::export_project,
            commands::cancel_export,
            commands::read_text_file,
            commands::write_text_file,
            updater::check_update,
            updater::download_update,
            updater::cancel_update_download,
            updater::install_update,
            autostart::get_autostart,
            autostart::set_autostart,
        ])
        .run(tauri::generate_context!())
        .expect("error while running StarVeil");
}
