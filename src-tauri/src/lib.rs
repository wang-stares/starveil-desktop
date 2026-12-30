pub mod audio;
pub mod commands;
pub mod exporter;
mod library;
pub mod ffmpeg;
pub mod input_hook;
pub mod model;
pub mod recorder;
pub mod sources;
pub mod updater;
#[cfg(windows)]
pub mod winhttp;

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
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
            commands::import_video,
            commands::import_background_image,
            library::list_library,
            library::scan_local_media,
            library::add_library_item,
            library::remove_library_item,
            library::create_project_from_library,
            library::attach_library_music,
            commands::start_recording,
            commands::pause_recording,
            commands::add_recording_marker,
            commands::stop_recording,
            commands::cancel_recording,
            commands::export_project,
            commands::cancel_export,
            commands::read_text_file,
            commands::write_text_file,
            updater::check_update,
            updater::probe_update_sources,
            updater::download_update,
            updater::cancel_update_download,
            updater::install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running StarVeil");
}
