pub mod commands;
pub mod config;
pub mod encoders;
pub mod error;
pub mod ffmpeg;
mod hotkey;
mod job;
pub mod library;
pub mod migration;
pub mod models;
mod overlay;
pub mod riot_api;
pub mod session;
mod system_audio;
mod tray;
pub mod update;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tokio::sync::{mpsc, oneshot};

use commands::{ConfigStore, Folders, StartupNotices};
use encoders::{Encoders, RecordingGuard};
use error::ErrorInfo;
use ffmpeg::{Capture, FfmpegError, Recorder};
use hotkey::ReplayHotkey;
use models::{AppConfig, Language};
use session::{Recording, SessionEvent};
use update::Updater;

/// Zdarzenie dla frontendu: w historii pojawił się nowy mecz.
const MATCH_SAVED: &str = "match-saved";
/// Zdarzenie dla frontendu z błędem (`ErrorInfo`) dotyczącym z nagrywaniem.
const RECORDING_ERROR: &str = "recording-error";

/// Zdarzenie dla frontendu: zmienił się wynik prób enkoderów.
const ENCODERS_CHANGED: &str = "encoders-changed";

/// Nagranie meczu z klawiszem powtórki, który działa tylko w jego trakcie.
struct MatchRecorder {
    recorder: Recorder,
    hotkey: Option<ReplayHotkey>,
    encoders: Encoders,
    _guard: RecordingGuard,
}

impl MatchRecorder {
    /// Brak skrótu nie przerywa nagrania, tylko zgłasza błąd.
    fn start(app: &AppHandle, config: &AppConfig, path: &Path) -> Result<Self, FfmpegError> {
        let encoders = app.state::<Encoders>().inner().clone();
        let guard = encoders.recording();
        let recorder = Recorder::start_with(config, &encoders.methods(config), path)?;
        let (started, seconds, language) = (Instant::now(), config.replay_seconds, config.language);
        let hotkey = ReplayHotkey::register(&config.replay_hotkey)
            .or_else(|| ReplayHotkey::watch(&config.replay_hotkey))
            .map(|hotkey| {
                hotkey.on_press(move |presses| {
                    if let Some(length) = session::replay_length(presses, started, seconds) {
                        overlay::show(replay_text(language, length));
                    }
                })
            });
        if hotkey.is_none() {
            let error = ErrorInfo::new("hotkey_taken").with("key", &config.replay_hotkey);
            report_error(app, error);
        }
        Ok(Self {
            recorder,
            hotkey,
            encoders,
            _guard: guard,
        })
    }
}

impl Recording for MatchRecorder {
    fn replay_marks(&self) -> Vec<Instant> {
        self.hotkey
            .as_ref()
            .map_or_else(Vec::new, ReplayHotkey::presses)
    }

    fn stop(mut self) -> Result<PathBuf, FfmpegError> {
        drop(self.hotkey);
        // Następny mecz lepiej nagrać pewniejszą metodą, niż znów stracić część nagrania.
        let method = self.recorder.method().clone();
        if method.capture != Capture::Ram && !self.recorder.is_running() {
            self.encoders.disable(&method);
        }
        self.recorder.stop()
    }
}

fn replay_text(language: Language, seconds: f64) -> String {
    match language {
        Language::Polish => format!("Zapisano ostatnie {seconds:.0} s"),
        Language::English => format!("Saved the last {seconds:.0} s"),
    }
}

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
                    |config, path| MatchRecorder::start(&session_app, config, path),
                    |event| match event {
                        SessionEvent::Saved => {
                            let _ = session_app.emit(MATCH_SAVED, ());
                        }
                        SessionEvent::Failed(err) => report_error(&session_app, err.into()),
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
                report_error(&watcher_app, err.into());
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

pub(crate) fn report_error(app: &AppHandle, error: ErrorInfo) {
    eprintln!("{error}");
    let _ = app.emit(RECORDING_ERROR, error);
}

/// O plikach bez danych meczu informuje tylko raz, po przeniesieniu pozostałych.
fn migration_notices(report: migration::Report) -> Vec<ErrorInfo> {
    let mut notices = Vec::new();
    for (file, detail) in report.failed {
        notices.push(
            ErrorInfo::new("migration_failed")
                .with("file", file)
                .with("detail", detail),
        );
    }
    if report.moved > 0 && !report.left.is_empty() {
        notices.push(ErrorInfo::new("migration_left").with("files", report.left.join(", ")));
    }
    notices
}

pub fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default()
        // Pierwsza wtyczka, aby druga kopia zakończyła się, zanim zacznie cokolwiek robić.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            tray::show_window(app);
        }))
        .on_window_event(tray::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::take_startup_notices,
            commands::get_config,
            commands::save_config,
            commands::list_audio_devices,
            commands::get_encoders,
            commands::check_update,
            commands::install_update,
            commands::list_matches,
            commands::delete_match,
            commands::export_clip,
            commands::save_replay,
            commands::list_clips,
            commands::delete_clip,
            commands::reveal_match,
            commands::reveal_replay,
            commands::reveal_clip,
        ])
        .setup(|app| {
            let handle = app.handle();
            // Pasek tytułu pokazuje ikonę w około 16 pikselach, w których miecza nie widać.
            for window in app.webview_windows().values() {
                window.set_icon(tauri::include_image!("icons/32x32-mala.png"))?;
            }
            let store = ConfigStore::new(
                app.path().app_config_dir()?.join("config.json"),
                app.path().video_dir()?.join("LoLClips"),
            );
            // Uszkodzona konfiguracja nie blokuje startu: błąd pokaże `get_config`.
            let mut notices = Vec::new();
            let mut language = Language::default();
            let allowed = store.load().and_then(|config| {
                language = config.language;
                // Przed wykrywaniem meczów, aby nie ruszyć pliku, który jest właśnie nagrywany.
                let report = migration::migrate(Path::new(&config.output_dir));
                notices = migration_notices(report);
                let folders = Folders::new(&config);
                let failed = library::collect_starred(folders.library());
                notices.extend(failed.into_iter().map(ErrorInfo::from));
                folders.allow(handle)
            });
            if let Err(error) = allowed {
                eprintln!("{error}");
            }
            if let Err(err) = tray::create(handle, language) {
                eprintln!("{err}");
            }
            app.manage(StartupNotices(Mutex::new(notices)));
            app.manage(store);
            app.manage(Updater::default());
            let encoders = Encoders::new(app.path().app_config_dir()?.join("encoders.json"));
            app.manage(encoders.clone());
            let background = Background::start(handle)?;
            app.manage(Mutex::new(Some(background)));
            let (config_app, changed_app) = (handle.clone(), handle.clone());
            encoders.check_in_background(
                move || config_app.state::<ConfigStore>().load().ok(),
                move || {
                    let _ = changed_app.emit(ENCODERS_CHANGED, ());
                },
            );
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
            if let Some(updater) = app.try_state::<Updater>() {
                updater.launch_installer();
            }
        }
    });
    Ok(())
}
