pub mod config;
pub mod models;
pub mod riot_api;

pub fn run() -> tauri::Result<()> {
    tauri::Builder::default().run(tauri::generate_context!())
}
