//! Cykl życia nagrania: początek meczu → nagrywanie → koniec meczu → zapis do historii.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use crate::error::ErrorInfo;
use crate::ffmpeg::{self, FfmpegError, Recorder};
use crate::library::{self, Library, LibraryError, MatchFiles};
use crate::models::{
    AppConfig, ClipWindow, EventType, GameEvent, MatchMetadata, RecordingMode, WindowKind,
};
use crate::riot_api::{merge_events, MatchSignal, MatchSummary, TimedEvent};

/// Trwające nagranie; w testach zastępuje je gotowy plik.
pub trait Recording {
    /// Chwile, w których gracz poprosił o powtórkę.
    fn replay_marks(&self) -> Vec<Instant> {
        Vec::new()
    }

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
            MatchSignal::Started { champion } => {
                match begin(&champion, &load_config, &start_recorder) {
                    Ok(recording) => active = Some(recording),
                    Err(err) => notify(SessionEvent::Failed(err)),
                }
            }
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
        signalled,
        confirmed,
    } = recording;

    // Plik po przerwanym nagraniu (np. z braku miejsca) zwykle da się odtworzyć,
    // więc błąd jest zgłaszany, ale mecz i tak trafia do historii.
    let marks = recorder.replay_marks();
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
            let (events, mut clip_windows) =
                recorded_events(&config, summary.events, started, duration_sec);
            let marks = marks
                .iter()
                .filter_map(|mark| mark.checked_duration_since(started))
                .map(|time| time.as_secs_f64());
            clip_windows.extend(manual_windows(
                marks,
                &events,
                config.replay_seconds,
                duration_sec,
            ));
            clip_windows.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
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
    // Przerwane nagranie zostaje w całości, bo powtórki z niego mogą być niepełne.
    if let (Ok(metadata), true) = (&saved, completed_at.is_some()) {
        let cut = match config.recording_mode {
            RecordingMode::Full => save_manual_replays(&files, metadata),
            RecordingMode::Actions => {
                let windows = replay_windows(&config, metadata);
                keep_only_actions(&files, metadata, windows, &config.keep_events)
            }
        };
        if let Err(err) = cut {
            notify(SessionEvent::Failed(err.into()));
        }
        let starred = config.starred_dir();
        let library = Library::with_starred(Path::new(&config.output_dir), &starred);
        if let Err(err) = library::collect_match(library, &files) {
            notify(SessionEvent::Failed(err.into()));
        }
    }
    notify(match saved {
        Ok(_) => SessionEvent::Saved,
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

/// Zamienia czas gry na czas nagrania i wylicza okna akcji. Odrzuca zdarzenia, których
/// nagranie nie obejmuje, np. sprzed włączenia aplikacji w trakcie meczu.
fn recorded_events(
    config: &AppConfig,
    events: Vec<TimedEvent>,
    started: Instant,
    duration_sec: f64,
) -> (Vec<GameEvent>, Vec<ClipWindow>) {
    let events: Vec<GameEvent> = events
        .into_iter()
        .filter(|TimedEvent { event, .. }| {
            config.track_ultimates || event.event_type != EventType::UltimateUsed
        })
        .filter_map(|TimedEvent { happened, event }| {
            let time_sec = happened.checked_duration_since(started)?.as_secs_f64();
            (time_sec <= duration_sec).then_some(GameEvent { time_sec, ..event })
        })
        .collect();
    let windows = action_windows(config, &events, duration_sec);
    (events, windows)
}

/// Okna akcji według ustawień, przycięte do końca nagrania.
fn action_windows(config: &AppConfig, events: &[GameEvent], duration_sec: f64) -> Vec<ClipWindow> {
    let mut windows = merge_events(
        events,
        config.seconds_before,
        config.seconds_after,
        config.merge_window,
    );
    for window in &mut windows {
        window.end_sec = window.end_sec.min(duration_sec);
    }
    windows
}

/// Początki i końce powtórek z klawisza, w sekundach nagrania. Naciśnięcie, którego powtórka
/// styka się z poprzednim naciśnięciem, wydłuża tamtą powtórkę zamiast tworzyć nową.
/// Naciśnięcie w pierwszej sekundzie nagrania nie ma czego zapisać.
fn manual_spans(marks: impl Iterator<Item = f64>, seconds: u64) -> Vec<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = Vec::new();
    for end in marks.filter(|mark| *mark >= 1.0) {
        let start = (end - seconds as f64).max(0.0);
        match spans.last_mut() {
            Some((_, last_end)) if start <= *last_end => *last_end = last_end.max(end),
            _ => spans.push((start, end)),
        }
    }
    spans
}

/// Długość powtórki, którą kończy ostatnie z naciśnięć. `None`, gdy to naciśnięcie jest
/// pomijane.
pub(crate) fn replay_length(presses: &[Instant], started: Instant, seconds: u64) -> Option<f64> {
    let time = |press: &Instant| press.saturating_duration_since(started).as_secs_f64();
    let last = time(presses.last()?);
    let (start, end) = manual_spans(presses.iter().map(time), seconds).pop()?;
    (last >= 1.0).then_some(end - start)
}

/// Okna kończące się w chwilach naciśnięcia klawisza.
fn manual_windows(
    marks: impl Iterator<Item = f64>,
    events: &[GameEvent],
    seconds: u64,
    duration_sec: f64,
) -> Vec<ClipWindow> {
    manual_spans(marks.map(|mark| mark.min(duration_sec)), seconds)
        .into_iter()
        .map(|(start_sec, end_sec)| ClipWindow {
            start_sec,
            end_sec,
            events: events_between(events, start_sec, end_sec),
            kind: WindowKind::Manual,
            ..ClipWindow::default()
        })
        .collect()
}

/// Zapisuje powtórki z klawisza, gdy zostaje pełne nagranie.
fn save_manual_replays(files: &MatchFiles, metadata: &MatchMetadata) -> Result<(), LibraryError> {
    let is_manual = |window: &ClipWindow| window.kind == WindowKind::Manual;
    if !metadata.clip_windows.iter().any(is_manual) {
        return Ok(());
    }
    let mut metadata = metadata.clone();
    library::cut_replays(files, &mut metadata.clip_windows, is_manual)?;
    library::save_metadata(&files.metadata, &metadata)
}

/// Wycina powtórki i dopiero potem usuwa pełne nagranie. Po każdym błędzie zostaje ono
/// w historii razem z niezmienionymi oknami akcji.
fn keep_only_actions(
    files: &MatchFiles,
    full: &MatchMetadata,
    mut windows: Vec<ClipWindow>,
    keep: &[EventType],
) -> Result<(), LibraryError> {
    if let Some(event) = missing_action(&full.events, &windows, keep) {
        return Err(LibraryError::ActionOutsideReplays(event.time_sec));
    }
    library::cut_replays(files, &mut windows, |_| true)?;
    let actions = MatchMetadata {
        clip_windows: windows,
        recording_mode: RecordingMode::Actions,
        ..full.clone()
    };
    let replaced = library::save_metadata(&files.metadata, &actions).and_then(|()| {
        fs::remove_file(&files.video).map_err(|source| LibraryError::Io {
            path: files.video.clone(),
            source,
        })
    });
    if replaced.is_err() {
        library::save_metadata(&files.metadata, full)?;
        let _ = fs::remove_dir_all(&files.replays);
    }
    replaced
}

fn is_kept(event: &GameEvent, keep: &[EventType]) -> bool {
    event.stolen || keep.contains(&event.event_type)
}

/// Okna do wycięcia w trybie „Tylko akcje”. Powstają tylko z zachowywanych akcji, aby
/// pozostałe ich nie wydłużały. Powtórki z klawisza zawsze zostają osobno.
fn replay_windows(config: &AppConfig, full: &MatchMetadata) -> Vec<ClipWindow> {
    let kept: Vec<GameEvent> = full
        .events
        .iter()
        .filter(|event| is_kept(event, &config.keep_events))
        .cloned()
        .collect();
    let mut windows = action_windows(config, &kept, full.duration_sec);
    for window in &mut windows {
        // Na filmie widać też niezachowywane akcje, które wypadły w jego trakcie.
        window.events = events_between(&full.events, window.start_sec, window.end_sec);
    }
    let is_manual = |window: &&ClipWindow| window.kind == WindowKind::Manual;
    windows.extend(full.clip_windows.iter().filter(is_manual).cloned());
    for window in &mut windows {
        // Plik zaczyna się na pełnej sekundzie, więc okno też.
        window.start_sec = window.start_sec.floor();
    }
    windows.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
    windows
}

/// Pierwsza zachowywana akcja, której nie obejmuje żadna powtórka akcji.
fn missing_action<'a>(
    events: &'a [GameEvent],
    windows: &[ClipWindow],
    keep: &[EventType],
) -> Option<&'a GameEvent> {
    let covered = |event: &GameEvent| {
        windows.iter().any(|window| {
            window.kind == WindowKind::Auto
                && (window.start_sec..=window.end_sec).contains(&event.time_sec)
        })
    };
    events
        .iter()
        .find(|event| is_kept(event, keep) && !covered(event))
}

fn events_between(events: &[GameEvent], start_sec: f64, end_sec: f64) -> Vec<GameEvent> {
    let inside = |event: &&GameEvent| (start_sec..=end_sec).contains(&event.time_sec);
    events.iter().filter(inside).cloned().collect()
}

/// Zapisuje metadane przed miniaturką, aby jej błąd nie ukrył nagrania w historii.
fn save(files: &MatchFiles, mut metadata: MatchMetadata) -> Result<MatchMetadata, LibraryError> {
    library::save_metadata(&files.metadata, &metadata)?;

    let middle = metadata.duration_sec / 2.0;
    let time = metadata.events.first().map_or(middle, |e| e.time_sec);
    // W ostatniej sekundzie może nie być już klatki do pobrania.
    let time = time.min((metadata.duration_sec - 1.0).max(0.0));
    if ffmpeg::generate_thumbnail(&files.video, time, &files.thumbnail).is_ok() {
        metadata.thumbnail_path = Some(library::path_text(&files.thumbnail));
        library::save_metadata(&files.metadata, &metadata)?;
    }
    Ok(metadata)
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
        marks: Vec<Instant>,
    }

    impl Recording for FakeRecording {
        fn replay_marks(&self) -> Vec<Instant> {
            self.marks.clone()
        }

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
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "10"])
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
        Ok(FakeRecording {
            path: path.to_path_buf(),
            fails,
            marks: Vec::new(),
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

    fn started() -> MatchSignal {
        MatchSignal::Started {
            champion: "Ahri".to_string(),
        }
    }

    /// Zdarzenia, które zaszły `time_sec` po chwili `start`. Czas gry jest celowo inny.
    fn timed(start: Instant, events: Vec<GameEvent>) -> Vec<TimedEvent> {
        let timed = |event: GameEvent| TimedEvent {
            happened: start + Duration::from_secs_f64(event.time_sec),
            event: GameEvent {
                time_sec: event.time_sec + 600.0,
                ..event
            },
        };
        events.into_iter().map(timed).collect()
    }

    /// Czasy zdarzeń liczą się od teraz, czyli niemal od początku nagrania.
    fn ended(events: Vec<GameEvent>) -> MatchSignal {
        MatchSignal::Ended(MatchSummary {
            player_name: "Królik".to_string(),
            champion: "Ahri".to_string(),
            kda: "7/2/9".to_string(),
            game_time: 620.0,
            events: timed(Instant::now(), events),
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
            recording_mode: RecordingMode::Full,
            ..AppConfig::default()
        }
    }

    #[test]
    fn finished_match_lands_in_history() {
        let dir = tempdir().unwrap();
        let events = vec![
            event(1, 25.0, EventType::ChampionKill),
            event(2, 15.2, EventType::ChampionKill),
        ];

        let notices = run_with(
            &config(dir.path()),
            vec![started(), ended(events)],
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
        // Kill spoza nagrania odpada.
        assert_eq!(saved.events.len(), 1);
        let time = saved.events[0].time_sec;
        assert!((15.0..=15.2).contains(&time), "{time}");
        assert_eq!(saved.clip_windows.len(), 1);
        assert_eq!(saved.clip_windows[0].start_sec, time - 3.0);
        assert!(saved.clip_windows[0].end_sec <= saved.duration_sec);
    }

    #[test]
    fn interrupted_recording_is_reported_and_kept() {
        let dir = tempdir().unwrap();
        let notices = run_with(
            &config(dir.path()),
            vec![started(), ended(Vec::new())],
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
            vec![started(), ended(Vec::new()), started(), ended(Vec::new())],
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
        let origin = Instant::now();
        let started = origin + Duration::from_secs(10);
        let events = timed(
            origin,
            vec![
                event(1, 9.0, EventType::ChampionKill),
                event(2, 10.0, EventType::Death),
                event(3, 40.0, EventType::UltimateUsed),
                event(4, 108.0, EventType::Assist),
                event(5, 111.0, EventType::Assist),
            ],
        );
        let recorded = |track_ultimates| {
            let config = AppConfig {
                track_ultimates,
                ..AppConfig::default()
            };
            let (events, windows) = recorded_events(&config, events.clone(), started, 100.0);
            let events: Vec<_> = events.iter().map(|e| (e.id, e.time_sec)).collect();
            let windows: Vec<_> = windows.iter().map(|w| (w.start_sec, w.end_sec)).collect();
            (events, windows)
        };
        let (events, windows) = recorded(true);
        assert_eq!(events, [(2, 0.0), (3, 30.0), (4, 98.0)]);
        assert_eq!(windows, [(0.0, 40.0), (83.0, 100.0)]);
        assert_eq!(recorded(false).0, [(2, 0.0), (4, 98.0)]);
    }

    fn window(start_sec: f64, end_sec: f64, events: &[EventType]) -> ClipWindow {
        let events = events.iter().map(|t| event(1, start_sec, *t)).collect();
        ClipWindow {
            start_sec,
            end_sec,
            events,
            ..ClipWindow::default()
        }
    }

    #[test]
    fn replays_are_built_only_from_kept_actions() {
        use EventType::{Assist, BaronKill, ChampionKill, Death};
        let steal = GameEvent {
            stolen: true,
            ..event(5, 200.4, BaronKill)
        };
        let full = MatchMetadata {
            duration_sec: 205.0,
            events: vec![
                event(1, 30.6, ChampionKill),
                event(2, 38.0, Assist),
                event(3, 62.0, Assist),
                event(4, 120.0, Death),
                steal,
            ],
            clip_windows: vec![
                window(15.6, 72.0, &[ChampionKill, Assist, Assist]),
                ClipWindow {
                    kind: WindowKind::Manual,
                    ..window(22.5, 37.5, &[])
                },
            ],
            ..MatchMetadata::default()
        };
        let spans = |keep: &[EventType]| -> Vec<(f64, f64, usize)> {
            let config = AppConfig {
                keep_events: keep.to_vec(),
                ..AppConfig::default()
            };
            let windows = replay_windows(&config, &full);
            assert_eq!(missing_action(&full.events, &windows, keep), None);
            let span = |w: &ClipWindow| (w.start_sec, w.end_sec, w.events.len());
            windows.iter().map(span).collect()
        };
        let (manual, steal) = ((22.0, 37.5, 0), (185.0, 205.0, 1));
        assert_eq!(
            spans(&EventType::ALL),
            [(15.0, 72.0, 3), manual, (105.0, 130.0, 1), steal]
        );
        // Asysty nie wydłużają klipu, ale pierwsza jest na nim widoczna.
        assert_eq!(spans(&[ChampionKill]), [(15.0, 40.6, 2), manual, steal]);
        assert_eq!(spans(&[]), [manual, steal]);
    }

    #[test]
    fn action_outside_replays_keeps_full_recording() {
        let dir = tempdir().unwrap();
        let files = MatchFiles::create(dir.path(), "2026-12-19T12:00:00Z", "Vi").unwrap();
        fake_recording(&files.video, false).unwrap();
        let full = MatchMetadata {
            id: "1".to_string(),
            events: vec![
                event(1, 3.0, EventType::Death),
                event(2, 12.0, EventType::Assist),
            ],
            clip_windows: vec![window(1.0, 5.0, &[EventType::Death])],
            ..MatchMetadata::default()
        };
        library::save_metadata(&files.metadata, &full).unwrap();
        let cut =
            |keep: &[EventType]| keep_only_actions(&files, &full, full.clip_windows.clone(), keep);

        let result = cut(&EventType::ALL);
        assert!(
            matches!(result, Err(LibraryError::ActionOutsideReplays(time)) if time == 12.0),
            "{result:?}"
        );
        assert!(files.video.is_file());
        assert!(!files.replays.exists());

        cut(&[EventType::Death]).unwrap();
        assert!(!files.video.exists());
    }

    fn actions_config(dir: &Path) -> AppConfig {
        AppConfig {
            recording_mode: RecordingMode::Actions,
            seconds_after: 3,
            merge_window: 1,
            ..config(dir)
        }
    }

    #[test]
    fn actions_mode_leaves_only_replays() {
        let dir = tempdir().unwrap();
        let events = vec![
            event(1, 5.2, EventType::ChampionKill),
            event(2, 14.2, EventType::Death),
        ];
        let notices = run_with(
            &actions_config(dir.path()),
            vec![started(), ended(events)],
            |_, path| fake_recording(path, false),
        );

        assert!(matches!(notices[..], [SessionEvent::Saved]), "{notices:?}");
        let saved = library::list_matches(dir.path()).unwrap().remove(0);
        assert_eq!(saved.recording_mode, RecordingMode::Actions);
        assert!(saved.thumbnail_path.is_some());
        let spans: Vec<_> = saved
            .clip_windows
            .iter()
            .map(|w| (w.start_sec, w.end_sec.round()))
            .collect();
        assert_eq!(spans, [(2.0, 8.0), (11.0, 17.0)]);
        for window in &saved.clip_windows {
            let path = Path::new(window.path.as_ref().unwrap());
            let length = ffmpeg::media_duration(path).unwrap();
            let expected = window.end_sec - window.start_sec;
            assert!((length - expected).abs() < 0.6, "{length}");
            let folder = path.parent().unwrap().parent().unwrap();
            assert!(!folder.join("mecz.mkv").exists());
        }
    }

    #[test]
    fn actions_mode_without_actions_keeps_only_match_data() {
        let dir = tempdir().unwrap();
        run_with(
            &actions_config(dir.path()),
            vec![started(), ended(Vec::new())],
            |_, path| fake_recording(path, false),
        );
        let saved = library::list_matches(dir.path()).unwrap().remove(0);
        assert!(saved.clip_windows.is_empty());
        assert!(library::match_file(dir.path(), &saved.id).is_err());
    }

    #[test]
    fn interrupted_recording_is_never_reduced_to_actions() {
        let dir = tempdir().unwrap();
        let notices = run_with(
            &actions_config(dir.path()),
            vec![
                started(),
                ended(vec![event(1, 5.2, EventType::ChampionKill)]),
            ],
            |_, path| fake_recording(path, true),
        );
        assert_eq!(notices.len(), 2);
        let saved = library::list_matches(dir.path()).unwrap().remove(0);
        assert_eq!(saved.recording_mode, RecordingMode::Full);
        assert!(Path::new(&saved.video_path).is_file());
    }

    #[test]
    fn failed_cut_keeps_full_recording() {
        let dir = tempdir().unwrap();
        let files = MatchFiles::create(dir.path(), "2026-12-19T12:00:00Z", "Vi").unwrap();
        fake_recording(&files.video, false).unwrap();
        let full = MatchMetadata {
            id: "1".to_string(),
            clip_windows: vec![
                window(1.0, 5.0, &[EventType::Death]),
                window(60.0, 70.0, &[EventType::Death]),
            ],
            ..MatchMetadata::default()
        };
        library::save_metadata(&files.metadata, &full).unwrap();

        let windows = full.clip_windows.clone();
        assert!(keep_only_actions(&files, &full, windows, &EventType::ALL).is_err());

        assert!(files.video.is_file());
        assert!(!files.replays.exists());
        let saved = library::list_matches(dir.path()).unwrap().remove(0);
        assert_eq!(saved.recording_mode, RecordingMode::Full);
        assert_eq!(saved.clip_windows, full.clip_windows);
    }

    #[test]
    fn locked_recording_stays_in_full_mode() {
        let dir = tempdir().unwrap();
        let files = MatchFiles::create(dir.path(), "2026-12-19T12:00:00Z", "Vi").unwrap();
        fake_recording(&files.video, false).unwrap();
        let full = MatchMetadata {
            id: "1".to_string(),
            clip_windows: vec![window(1.0, 5.0, &[EventType::Death])],
            ..MatchMetadata::default()
        };
        // Otwarty bez FILE_SHARE_DELETE: ffmpeg może czytać, ale pliku nie da się usunąć.
        use std::os::windows::fs::OpenOptionsExt;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&files.video)
            .unwrap();
        let windows = full.clip_windows.clone();
        assert!(keep_only_actions(&files, &full, windows, &EventType::ALL).is_err());
        drop(lock);
        let saved = library::list_matches(dir.path()).unwrap().remove(0);
        assert_eq!(saved.recording_mode, RecordingMode::Full);
        assert!(!files.replays.exists());
    }

    #[test]
    fn key_presses_become_windows_of_last_seconds() {
        let events = [
            event(1, 4.0, EventType::Death),
            event(2, 30.0, EventType::Assist),
        ];
        let windows = manual_windows([0.5, 8.0, 40.0, 130.0].into_iter(), &events, 15, 100.0);
        let spans: Vec<_> = windows
            .iter()
            .map(|w| (w.start_sec, w.end_sec, w.events.len()))
            .collect();
        assert_eq!(spans, [(0.0, 8.0, 1), (25.0, 40.0, 1), (85.0, 100.0, 0)]);
        assert!(windows.iter().all(|w| w.kind == WindowKind::Manual));
    }

    #[test]
    fn close_key_presses_extend_one_replay() {
        let spans = |marks: &[f64]| manual_spans(marks.iter().copied(), 15);
        assert_eq!(spans(&[100.0, 105.0]), [(85.0, 105.0)]);
        // Liczy się czas od ostatniego naciśnięcia, a nie od pierwszego.
        assert_eq!(spans(&[100.0, 110.0, 124.0]), [(85.0, 124.0)]);
        assert_eq!(spans(&[100.0, 115.0]), [(85.0, 115.0)]);
        assert_eq!(spans(&[100.0, 116.0]), [(85.0, 100.0), (101.0, 116.0)]);
        assert_eq!(spans(&[4.0, 9.0]), [(0.0, 9.0)]);
    }

    #[test]
    fn replay_length_describes_the_last_press() {
        let start = Instant::now();
        let length = |times: &[f64]| {
            let presses: Vec<_> = times
                .iter()
                .map(|time| start + Duration::from_secs_f64(*time))
                .collect();
            replay_length(&presses, start, 15).map(f64::round)
        };
        assert_eq!(length(&[]), None);
        assert_eq!(length(&[0.5]), None);
        assert_eq!(length(&[8.0]), Some(8.0));
        assert_eq!(length(&[60.0]), Some(15.0));
        assert_eq!(length(&[60.0, 65.0]), Some(20.0));
        assert_eq!(length(&[60.0, 76.0]), Some(15.0));
    }

    #[test]
    fn replay_on_demand_is_saved_in_both_modes() {
        for recording_mode in [RecordingMode::Full, RecordingMode::Actions] {
            let dir = tempdir().unwrap();
            let starred = tempdir().unwrap();
            let config = AppConfig {
                recording_mode,
                replay_seconds: 5,
                clips_dir: library::path_text(starred.path()),
                ..config(dir.path())
            };
            let notices = run_with(&config, vec![started(), ended(Vec::new())], |_, path| {
                let mut recording = fake_recording(path, false)?;
                // Nagranie w teście „zaczyna się” przed chwilą, a trwa 20 s.
                recording.marks = vec![Instant::now() + Duration::from_secs(12)];
                Ok(recording)
            });
            assert!(matches!(notices[..], [SessionEvent::Saved]), "{notices:?}");
            let library = Library::with_starred(dir.path(), starred.path());
            let clips = library::list_clips(library).unwrap();
            let [clip] = &clips[..] else {
                panic!("{clips:?}");
            };
            assert!(clip.hotkey);
            assert!(Path::new(&clip.path).starts_with(starred.path()));
            let length = ffmpeg::media_duration(Path::new(&clip.path)).unwrap();
            assert!((4.5..=6.6).contains(&length), "{length}");
            let saved = library::list_matches(library).unwrap().remove(0);
            assert_eq!(saved.recording_mode, recording_mode);
            assert_eq!(saved.clip_windows[0].path.as_ref(), Some(&clip.path));
        }
    }
}
