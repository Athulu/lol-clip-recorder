//! Cykl życia nagrania: początek meczu → nagrywanie → koniec meczu → zapis do historii.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use crate::error::ErrorInfo;
use crate::ffmpeg::{self, FfmpegError, Recorder};
use crate::library::{self, LibraryError, MatchFiles};
use crate::models::{AppConfig, ClipWindow, EventType, GameEvent, MatchMetadata};
use crate::riot_api::{merge_events, MatchSignal, MatchSummary};

/// Trwające nagranie; w testach zastępuje je gotowy plik.
pub trait Recording {
    fn stop(self) -> Result<PathBuf, FfmpegError>;
}

impl Recording for Recorder {
    fn stop(self) -> Result<PathBuf, FfmpegError> {
        Recorder::stop(self)
    }
}

#[derive(Debug)]
pub enum SessionError {
    Config(ErrorInfo),
    Ffmpeg(FfmpegError),
    Library(LibraryError),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(info) => info.fmt(f),
            Self::Ffmpeg(source) => source.fmt(f),
            Self::Library(source) => source.fmt(f),
        }
    }
}

impl std::error::Error for SessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Config(_) => None,
            Self::Ffmpeg(source) => Some(source),
            Self::Library(source) => Some(source),
        }
    }
}

impl From<FfmpegError> for SessionError {
    fn from(source: FfmpegError) -> Self {
        Self::Ffmpeg(source)
    }
}

impl From<LibraryError> for SessionError {
    fn from(source: LibraryError) -> Self {
        Self::Library(source)
    }
}

#[derive(Debug)]
pub enum SessionEvent {
    /// Mecz jest już w historii.
    Saved,
    /// Nagranie nie ruszyło albo zostało przerwane; przerwane może mimo to trafić do historii.
    Failed(SessionError),
}

struct ActiveRecording<R> {
    recorder: R,
    /// Ustawienia z początku meczu; późniejsze zmiany dotyczą kolejnego nagrania.
    config: AppConfig,
    id: String,
    created_at: String,
    files: MatchFiles,
    /// Czas gry w chwili `signalled`.
    game_time: f64,
    signalled: Instant,
    /// Chwila, w której rejestrator potwierdził pracę; pierwsza klatka jest wcześniejsza.
    confirmed: Instant,
}

/// Obsługuje mecze, dopóki istnieje nadawca `signals`. Blokuje wątek.
pub fn run<R: Recording>(
    mut signals: mpsc::Receiver<MatchSignal>,
    load_config: impl Fn() -> Result<AppConfig, ErrorInfo>,
    start_recorder: impl Fn(&AppConfig, &Path) -> Result<R, FfmpegError>,
    notify: impl Fn(SessionEvent),
) {
    let mut active = None;
    while let Some(signal) = signals.blocking_recv() {
        match signal {
            MatchSignal::Started {
                champion,
                game_time,
            } => match begin(&champion, game_time, &load_config, &start_recorder) {
                Ok(recording) => active = Some(recording),
                Err(err) => notify(SessionEvent::Failed(err)),
            },
            MatchSignal::Ended(summary) => {
                // Brak nagrania oznacza, że nie udało się go rozpocząć, co już zgłoszono.
                if let Some(recording) = active.take() {
                    finish(recording, summary, &notify);
                }
            }
        }
    }
}

fn begin<R: Recording>(
    champion: &str,
    game_time: f64,
    load_config: impl Fn() -> Result<AppConfig, ErrorInfo>,
    start_recorder: impl Fn(&AppConfig, &Path) -> Result<R, FfmpegError>,
) -> Result<ActiveRecording<R>, SessionError> {
    let signalled = Instant::now();
    let config = load_config().map_err(SessionError::Config)?;
    let (id, created_at) = library::current_timestamp();
    let files = MatchFiles::create(Path::new(&config.output_dir), &created_at, champion)?;
    let recorder = start_recorder(&config, &files.video).inspect_err(|_| {
        // Nieudany start mógł zostawić pusty plik.
        let _ = fs::remove_file(&files.video);
        files.remove_empty_folders();
    })?;
    Ok(ActiveRecording {
        recorder,
        config,
        id,
        created_at,
        files,
        game_time,
        signalled,
        confirmed: Instant::now(),
    })
}

fn finish<R: Recording>(
    recording: ActiveRecording<R>,
    summary: MatchSummary,
    notify: impl Fn(SessionEvent),
) {
    let ActiveRecording {
        recorder,
        config,
        id,
        created_at,
        files,
        game_time,
        signalled,
        confirmed,
    } = recording;

    // Plik po przerwanym nagraniu (np. z braku miejsca) zwykle da się odtworzyć,
    // więc błąd jest zgłaszany, ale mecz i tak trafia do historii.
    let stop_requested = Instant::now();
    let stopped = recorder.stop();
    let completed_at = stopped.is_ok().then_some(stop_requested);
    if let Err(err) = stopped {
        notify(SessionEvent::Failed(err.into()));
    }
    let saved = ffmpeg::media_duration(&files.video)
        .map_err(SessionError::from)
        .and_then(|duration_sec| {
            let started = recording_start(signalled, confirmed, completed_at, duration_sec);
            let game_time_at_start = game_time + (started - signalled).as_secs_f64();
            let (events, clip_windows) =
                recorded_events(&config, summary.events, game_time_at_start, duration_sec);
            let metadata = MatchMetadata {
                id,
                video_path: library::path_text(&files.video),
                thumbnail_path: None,
                champion: summary.champion,
                kda: summary.kda,
                duration_sec,
                created_at,
                events,
                clip_windows,
                ..MatchMetadata::default()
            };
            save(&files, metadata).map_err(SessionError::from)
        });
    notify(match saved {
        Ok(()) => SessionEvent::Saved,
        Err(err) => SessionEvent::Failed(err),
    });
}

/// Chwila pierwszej klatki nagrania.
///
/// ffmpeg potwierdza pracę nawet 1,6 s po pierwszej klatce, więc dokładniej jest odjąć
/// długość nagrania od chwili jego zakończenia. Dla przerwanego nagrania ta chwila jest
/// nieznana i pozostaje `confirmed`.
fn recording_start(
    signalled: Instant,
    confirmed: Instant,
    completed_at: Option<Instant>,
    duration_sec: f64,
) -> Instant {
    let duration = Duration::try_from_secs_f64(duration_sec).unwrap_or_default();
    match completed_at {
        Some(end) => end
            .checked_sub(duration)
            .unwrap_or(signalled)
            .clamp(signalled, confirmed),
        None => confirmed,
    }
}

/// Przelicza czas gry na czas nagrania i wylicza okna akcji. Odrzuca zdarzenia, których
/// nagranie nie obejmuje, np. sprzed włączenia aplikacji w trakcie meczu.
fn recorded_events(
    config: &AppConfig,
    events: Vec<GameEvent>,
    game_time_at_start: f64,
    duration_sec: f64,
) -> (Vec<GameEvent>, Vec<ClipWindow>) {
    let events: Vec<GameEvent> = events
        .into_iter()
        .filter(|event| config.track_ultimates || event.event_type != EventType::UltimateUsed)
        .map(|event| GameEvent {
            time_sec: event.time_sec - game_time_at_start,
            ..event
        })
        .filter(|event| (0.0..=duration_sec).contains(&event.time_sec))
        .collect();
    let mut windows = merge_events(
        &events,
        config.seconds_before,
        config.seconds_after,
        config.merge_window,
    );
    for window in &mut windows {
        window.end_sec = window.end_sec.min(duration_sec);
    }
    (events, windows)
}

/// Zapisuje metadane przed miniaturką, aby jej błąd nie ukrył nagrania w historii.
fn save(files: &MatchFiles, mut metadata: MatchMetadata) -> Result<(), LibraryError> {
    library::save_metadata(&files.metadata, &metadata)?;

    let middle = metadata.duration_sec / 2.0;
    let time = metadata.events.first().map_or(middle, |e| e.time_sec);
    // W ostatniej sekundzie może nie być już klatki do pobrania.
    let time = time.min((metadata.duration_sec - 1.0).max(0.0));
    if ffmpeg::generate_thumbnail(&files.video, time, &files.thumbnail).is_ok() {
        metadata.thumbnail_path = Some(library::path_text(&files.thumbnail));
        library::save_metadata(&files.metadata, &metadata)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::process::Command;
    use tempfile::tempdir;

    struct FakeRecording {
        path: PathBuf,
        fails: bool,
    }

    impl Recording for FakeRecording {
        fn stop(self) -> Result<PathBuf, FfmpegError> {
            if self.fails {
                return Err(FfmpegError::Failed("brak miejsca".to_string()));
            }
            Ok(self.path)
        }
    }

    /// Zamiast ekranu „nagrywa” 20 s obrazu testowego.
    fn fake_recording(path: &Path, fails: bool) -> Result<FakeRecording, FfmpegError> {
        let status = Command::new("ffmpeg")
            .args(["-loglevel", "error", "-f", "lavfi", "-i"])
            .args(["testsrc=size=320x240:rate=10:duration=20"])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
        Ok(FakeRecording {
            path: path.to_path_buf(),
            fails,
        })
    }

    fn event(id: u64, time_sec: f64, event_type: EventType) -> GameEvent {
        GameEvent {
            id,
            time_sec,
            event_type,
            stolen: false,
            label: "Akcja".to_string(),
        }
    }

    fn started(game_time: f64) -> MatchSignal {
        MatchSignal::Started {
            champion: "Ahri".to_string(),
            game_time,
        }
    }

    fn ended(events: Vec<GameEvent>) -> MatchSignal {
        MatchSignal::Ended(MatchSummary {
            player_name: "Królik".to_string(),
            champion: "Ahri".to_string(),
            kda: "7/2/9".to_string(),
            game_time: 620.0,
            events,
        })
    }

    /// Uruchamia `run` na gotowej liście sygnałów i zwraca zgłoszone zdarzenia.
    fn run_with<R: Recording>(
        config: &AppConfig,
        signals: Vec<MatchSignal>,
        start: impl Fn(&AppConfig, &Path) -> Result<R, FfmpegError>,
    ) -> Vec<SessionEvent> {
        let (tx, rx) = mpsc::channel(8);
        for signal in signals {
            tx.try_send(signal).unwrap();
        }
        drop(tx);
        let notices = RefCell::new(Vec::new());
        run(
            rx,
            || Ok(config.clone()),
            start,
            |notice| notices.borrow_mut().push(notice),
        );
        notices.into_inner()
    }

    fn config(dir: &Path) -> AppConfig {
        AppConfig {
            output_dir: library::path_text(dir),
            seconds_before: 3,
            ..AppConfig::default()
        }
    }

    #[test]
    fn finished_match_lands_in_history() {
        let dir = tempdir().unwrap();
        let events = vec![
            event(1, 100.0, EventType::ChampionKill),
            event(2, 615.0, EventType::ChampionKill),
        ];

        let notices = run_with(
            &config(dir.path()),
            vec![started(600.0), ended(events)],
            |_, path| fake_recording(path, false),
        );

        assert!(matches!(notices[..], [SessionEvent::Saved]), "{notices:?}");
        let matches = library::list_matches(dir.path()).unwrap();
        let [saved] = &matches[..] else {
            panic!("{matches:?}");
        };
        assert_eq!(
            (saved.champion.as_str(), saved.kda.as_str()),
            ("Ahri", "7/2/9")
        );
        assert!((saved.duration_sec - 20.0).abs() < 0.2, "{saved:?}");
        assert!(saved.thumbnail_path.is_some());
        // Kill sprzed nagrania odpada.
        assert_eq!(saved.events.len(), 1);
        let time = saved.events[0].time_sec;
        assert_eq!(time, 15.0);
        assert_eq!(saved.clip_windows.len(), 1);
        assert_eq!(saved.clip_windows[0].start_sec, time - 3.0);
        assert!(saved.clip_windows[0].end_sec <= saved.duration_sec);
    }

    #[test]
    fn interrupted_recording_is_reported_and_kept() {
        let dir = tempdir().unwrap();
        let notices = run_with(
            &config(dir.path()),
            vec![started(1.0), ended(Vec::new())],
            |_, path| fake_recording(path, true),
        );
        assert!(
            matches!(notices[..], [SessionEvent::Failed(_), SessionEvent::Saved]),
            "{notices:?}"
        );
        assert_eq!(library::list_matches(dir.path()).unwrap().len(), 1);
    }

    #[test]
    fn failed_start_leaves_no_files_and_does_not_block_next_match() {
        let dir = tempdir().unwrap();
        let attempts = Cell::new(0);
        let notices = run_with(
            &config(dir.path()),
            vec![
                started(1.0),
                ended(Vec::new()),
                started(1.0),
                ended(Vec::new()),
            ],
            |_, path| {
                attempts.set(attempts.get() + 1);
                fs::write(path, "").unwrap();
                Err::<FakeRecording, _>(FfmpegError::NotInstalled)
            },
        );
        assert_eq!(attempts.get(), 2);
        assert!(
            matches!(
                notices[..],
                [SessionEvent::Failed(_), SessionEvent::Failed(_)]
            ),
            "{notices:?}"
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn recording_start_is_counted_back_from_its_end() {
        let signalled = Instant::now();
        let after = |seconds| signalled + Duration::from_secs(seconds);
        let start = |completed_at, duration| {
            recording_start(signalled, after(5), completed_at, duration) - signalled
        };
        assert_eq!(start(Some(after(103)), 100.0), Duration::from_secs(3));
        // Wynik zawsze mieści się między sygnałem a potwierdzeniem startu.
        assert_eq!(start(Some(after(103)), 110.0), Duration::ZERO);
        assert_eq!(start(Some(after(103)), 60.0), Duration::from_secs(5));
        assert_eq!(start(None, 60.0), Duration::from_secs(5));
    }

    #[test]
    fn events_are_moved_to_recording_time() {
        let events = vec![
            event(1, 9.0, EventType::ChampionKill),
            event(2, 10.0, EventType::Death),
            event(3, 40.0, EventType::UltimateUsed),
            event(4, 108.0, EventType::Assist),
            event(5, 111.0, EventType::Assist),
        ];
        let recorded = |track_ultimates| {
            let config = AppConfig {
                track_ultimates,
                ..AppConfig::default()
            };
            let (events, windows) = recorded_events(&config, events.clone(), 10.0, 100.0);
            let events: Vec<_> = events.iter().map(|e| (e.id, e.time_sec)).collect();
            let windows: Vec<_> = windows.iter().map(|w| (w.start_sec, w.end_sec)).collect();
            (events, windows)
        };
        let (events, windows) = recorded(true);
        assert_eq!(events, [(2, 0.0), (3, 30.0), (4, 98.0)]);
        assert_eq!(windows, [(0.0, 10.0), (15.0, 40.0), (83.0, 100.0)]);
        assert_eq!(recorded(false).0, [(2, 0.0), (4, 98.0)]);
    }
}
