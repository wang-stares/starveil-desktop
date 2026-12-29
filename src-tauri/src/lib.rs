pub mod audio;
pub mod commands;
pub mod exporter;
pub mod ffmpeg;
pub mod input_hook;
pub mod model;
pub mod recorder;
pub mod sources;

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::list_sources,
            commands::get_ffmpeg,
            commands::list_projects,
            commands::save_project,
            commands::delete_project,
            commands::import_video,
            commands::start_recording,
            commands::pause_recording,
            commands::add_recording_marker,
            commands::stop_recording,
            commands::cancel_recording,
            commands::export_project,
            commands::cancel_export,
            commands::read_text_file,
            commands::write_text_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running StarVeil");
}
