// Bez dodatkowego okna konsoli w wersji release na Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(err) = lol_clip_recorder_lib::run() {
        eprintln!("Nie udało się uruchomić aplikacji: {err}");
        std::process::exit(1);
    }
}
