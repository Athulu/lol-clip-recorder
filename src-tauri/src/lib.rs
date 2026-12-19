pub mod commands;
pub mod config;
pub mod ffmpeg;
mod job;
pub mod library;
pub mod migration;
pub mod models;
pub mod riot_api;
pub mod session;
mod system_audio;

use std::path::Path;
use std::sync::Mutex;
use std::thread::{self, JoinHandle};

use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tokio::sync::{mpsc, oneshot};

use commands::ConfigStore;
use ffmpeg::Recorder;
use session::SessionEvent;

/// Zdarzenie dla frontendu: w historii pojawił się nowy mecz.
const MATCH_SAVED: &str = "match-saved";
/// Zdarzenie dla frontendu z komunikatem o problemie z nagrywaniem.
const RECORDING_ERROR: &str = "recording-error";

/// Wykrywanie meczów i nagrywanie działające w tle.
struct Background {
    shutdown: oneshot::Sender<()>,
    session: JoinHandle<()>,
}

impl Background {
    fn start(app: &AppHandle) -> std::io::Result<Self> {
        // Zapas, aby sygnał nie czekał, gdy poprzedni mecz jest jeszcze zapisywany.
        let (signals_tx, signals_rx) = mpsc::channel(16);
        let session_app = app.clone();
        let session = thread::Builder::new()
            .name("match-session".to_string())
            .spawn(move || {
                session::run(
                    signals_rx,
                    || session_app.state::<ConfigStore>().load(),
                    Recorder::start,
                    |event| match event {
                        SessionEvent::Saved => {
                            let _ = session_app.emit(MATCH_SAVED, ());
                        }
                        SessionEvent::Failed(err) => report_error(&session_app, &err.to_string()),
                    },
                );
            })?;

        let (shutdown, shutdown_rx) = oneshot::channel::<()>();
        let watcher_app = app.clone();
        tauri::async_runtime::spawn(async move {
            let shutdown = async { drop(shutdown_rx.await) };
            // Ulty są śledzone zawsze, a ustawienie `track_ultimates` stosuje `session`,
            // dzięki czemu jego zmiana działa od kolejnego meczu bez restartu.
            if let Err(err) = riot_api::watch_matches_until(true, signals_tx, shutdown).await {
                report_error(&watcher_app, &err.to_string());
            }
        });
        Ok(Self { shutdown, session })
    }

    /// Czeka, aż trwające nagranie zostanie domknięte i zapisane w historii.
    fn stop(self) {
        let _ = self.shutdown.send(());
        let _ = self.session.join();
    }
}

fn report_error(app: &AppHandle, message: &str) {
    eprintln!("{message}");
    let _ = app.emit(RECORDING_ERROR, message);
}

pub fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::list_audio_devices,
            commands::list_matches,
            commands::delete_match,
            commands::export_clip,
        ])
        .setup(|app| {
            let handle = app.handle();
            let store = ConfigStore::new(
                app.path().app_config_dir()?.join("config.json"),
                app.path().video_dir()?.join("LoLClips"),
            );
            // Uszkodzona konfiguracja nie blokuje startu: błąd pokaże `get_config`.
            let allowed = store.load().and_then(|config| {
                // Przed wykrywaniem meczów, aby nie ruszyć pliku, który jest właśnie nagrywany.
                let report = migration::migrate(Path::new(&config.output_dir));
                for (file, reason) in &report.failed {
                    eprintln!("Nie przeniesiono {file}: {reason}");
                }
                commands::allow_recordings(handle, &config.output_dir)
            });
            if let Err(message) = allowed {
                eprintln!("{message}");
            }
            app.manage(store);
            let background = Background::start(handle)?;
            app.manage(Mutex::new(Some(background)));
            Ok(())
        })
        .build(tauri::generate_context!())?;

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            let background = app
                .try_state::<Mutex<Option<Background>>>()
                .and_then(|state| state.lock().ok()?.take());
            if let Some(background) = background {
                background.stop();
            }
        }
    });
    Ok(())
}
