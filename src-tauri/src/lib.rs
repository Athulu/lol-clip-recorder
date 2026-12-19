pub mod config;
pub mod ffmpeg;
pub mod models;
pub mod riot_api;
mod system_audio;

pub fn run() -> tauri::Result<()> {
    tauri::Builder::default().run(tauri::generate_context!())
}
