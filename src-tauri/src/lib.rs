pub mod announcements;
pub mod app;
pub mod app_pages;
pub mod audio;
pub mod autostart;
pub mod bus;
pub mod editor;
pub mod exporter;
pub mod ffmpeg;
pub mod icons;
pub mod import_ui;
pub mod input_hook;
pub mod library;
pub mod model;
pub mod paths;
pub mod preview;
pub mod record_ui;
pub mod recorder;
pub mod services;
pub mod settings;
pub mod sources;
pub mod theme;
pub mod timeline;
pub mod tray_native;
pub mod updater;
#[cfg(windows)]
pub mod winhttp;

pub fn run() {
    app::run();
}
