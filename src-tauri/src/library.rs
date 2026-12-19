//! Folder z nagraniami: lista meczów, zapis metadanych, usuwanie i ścieżki klipów.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use crate::config::write_atomically;
use crate::ffmpeg::{self, FfmpegError};
use crate::models::MatchMetadata;

/// Podfolder na klipy, aby nie mieszały się z pełnymi nagraniami.
const CLIPS_DIR: &str = "clips";

#[derive(Debug)]
pub enum LibraryError {
    /// Identyfikator zawiera znaki, które mogłyby wskazać plik spoza folderu nagrań.
    InvalidId(String),
    MatchNotFound(String),
    Io {
        path: PathBuf,
        source: io::Error,
    },
    Serialize(serde_json::Error),
    Ffmpeg(FfmpegError),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId(id) => write!(f, "Niepoprawny identyfikator meczu: \"{id}\""),
            Self::MatchNotFound(id) => write!(f, "Nie znaleziono nagrania meczu {id}"),
            Self::Io { path, source } => {
                write!(f, "Błąd dostępu do {}: {source}", path.display())
            }
            Self::Serialize(source) => {
                write!(f, "Nie można przygotować danych meczu do zapisu: {source}")
            }
            Self::Ffmpeg(source) => source.fmt(f),
        }
    }
}

impl std::error::Error for LibraryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Serialize(source) => Some(source),
            Self::Ffmpeg(source) => Some(source),
            Self::InvalidId(_) | Self::MatchNotFound(_) => None,
        }
    }
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> LibraryError + '_ {
    move |source| LibraryError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Ścieżki plików jednego meczu.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchFiles {
    pub video: PathBuf,
    pub metadata: PathBuf,
    pub thumbnail: PathBuf,
}

impl MatchFiles {
    pub fn new(dir: &Path, id: &str) -> Result<Self, LibraryError> {
        let valid = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if id.is_empty() || !id.chars().all(valid) {
            return Err(LibraryError::InvalidId(id.to_string()));
        }
        let file = |extension| dir.join(format!("match_{id}.{extension}"));
        Ok(Self {
            video: file("mkv"),
            metadata: file("json"),
            thumbnail: file("jpg"),
        })
    }
}

/// Mecze z folderu, od najnowszego. Pomija `.json` bez nagrania oraz uszkodzone.
///
/// Ścieżki i `id` wynikają z położenia plików, a nie z treści `.json`, więc lista
/// działa także po przeniesieniu folderu.
pub fn list_matches(dir: &Path) -> Result<Vec<MatchMetadata>, LibraryError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        // Folder powstaje dopiero przy pierwszym nagraniu.
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(io_error(dir)(source)),
    };
    let mut matches: Vec<MatchMetadata> = entries
        .filter_map(|entry| read_match(dir, entry.ok()?.file_name().to_str()?))
        .collect();
    matches.sort_by(|a, b| (&b.created_at, &b.id).cmp(&(&a.created_at, &a.id)));
    Ok(matches)
}

fn read_match(dir: &Path, file_name: &str) -> Option<MatchMetadata> {
    let id = file_name.strip_prefix("match_")?.strip_suffix(".json")?;
    let files = MatchFiles::new(dir, id).ok()?;
    if !files.video.is_file() {
        return None;
    }
    let text = fs::read_to_string(&files.metadata).ok()?;
    let mut metadata: MatchMetadata = serde_json::from_str(&text).ok()?;
    metadata.id = id.to_string();
    metadata.video_path = path_text(&files.video);
    metadata.thumbnail_path = files
        .thumbnail
        .is_file()
        .then(|| path_text(&files.thumbnail));
    Some(metadata)
}

pub fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn save_metadata(path: &Path, metadata: &MatchMetadata) -> Result<(), LibraryError> {
    let json = serde_json::to_string_pretty(metadata).map_err(LibraryError::Serialize)?;
    write_atomically(path, &json).map_err(io_error(path))
}

/// Trwale usuwa nagranie, metadane i miniaturkę. Wycięte klipy zostają.
pub fn delete_match(dir: &Path, id: &str) -> Result<(), LibraryError> {
    let files = MatchFiles::new(dir, id)?;
    let mut found = false;
    // Nagranie jest pierwsze: gdy blokuje je inny program, mecz zostaje cały na liście.
    for path in [&files.video, &files.metadata, &files.thumbnail] {
        match fs::remove_file(path) {
            Ok(()) => found = true,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(source) => return Err(io_error(path)(source)),
        }
    }
    if found {
        Ok(())
    } else {
        Err(LibraryError::MatchNotFound(id.to_string()))
    }
}

/// Wycina klip do podfolderu `clips` i zwraca jego ścieżkę. Nie nadpisuje wcześniejszych klipów.
pub fn export_clip(
    dir: &Path,
    id: &str,
    start_sec: f64,
    end_sec: f64,
) -> Result<PathBuf, LibraryError> {
    let files = MatchFiles::new(dir, id)?;
    if !files.video.is_file() {
        return Err(LibraryError::MatchNotFound(id.to_string()));
    }
    let clips = dir.join(CLIPS_DIR);
    fs::create_dir_all(&clips).map_err(io_error(&clips))?;

    let name = format!(
        "clip_{id}_{}-{}",
        clock_label(start_sec),
        clock_label(end_sec)
    );
    let output = unused_path(&clips, &name);
    ffmpeg::export_clip(&files.video, start_sec, end_sec, &output).map_err(|err| {
        // Przerwany eksport mógł zostawić niepełny plik.
        let _ = fs::remove_file(&output);
        LibraryError::Ffmpeg(err)
    })?;
    Ok(output)
}

/// Czas w postaci nadającej się do nazwy pliku, np. `12m05s`.
fn clock_label(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{:02}m{:02}s", seconds / 60, seconds % 60)
}

fn unused_path(dir: &Path, name: &str) -> PathBuf {
    let mut path = dir.join(format!("{name}.mp4"));
    let mut number = 2;
    while path.exists() {
        path = dir.join(format!("{name}_{number}.mp4"));
        number += 1;
    }
    path
}

/// Identyfikator (`20261219-124641`) i `created_at` (ISO 8601) dla chwili podanej jako
/// czas od epoki Unix. Oba są w UTC, więc zmiana czasu nie zaburza kolejności.
fn match_timestamp(since_epoch: Duration) -> (String, String) {
    let total = since_epoch.as_secs();
    let (hour, minute, second) = (total / 3600 % 24, total / 60 % 60, total % 60);

    // Zamiana liczby dni na datę; rok liczony od marca, aby 29 lutego wypadał na końcu.
    let days = total / 86_400 + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = era * 400 + year_of_era + u64::from(month <= 2);

    (
        format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}"),
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"),
    )
}

/// Identyfikator i `created_at` meczu rozpoczętego w tej chwili.
pub fn current_timestamp() -> (String, String) {
    match_timestamp(UNIX_EPOCH.elapsed().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn add_match(dir: &Path, id: &str, created_at: &str) -> MatchFiles {
        let files = MatchFiles::new(dir, id).unwrap();
        let metadata = MatchMetadata {
            id: "stare-id".to_string(),
            video_path: r"X:\stary\folder\match.mkv".to_string(),
            thumbnail_path: None,
            champion: "Ahri".to_string(),
            kda: "7/2/9".to_string(),
            duration_sec: 1800.0,
            created_at: created_at.to_string(),
            events: Vec::new(),
            clip_windows: Vec::new(),
        };
        fs::write(&files.video, "wideo").unwrap();
        fs::write(&files.thumbnail, "obraz").unwrap();
        save_metadata(&files.metadata, &metadata).unwrap();
        files
    }

    fn ids(dir: &Path) -> Vec<String> {
        let matches = list_matches(dir).unwrap();
        matches.into_iter().map(|m| m.id).collect()
    }

    #[test]
    fn matches_are_listed_from_newest_with_current_paths() {
        let dir = tempdir().unwrap();
        add_match(dir.path(), "a", "2026-12-18T20:00:00Z");
        let newest = add_match(dir.path(), "b", "2026-12-19T20:00:00Z");
        let oldest = add_match(dir.path(), "c", "2026-12-17T20:00:00Z");
        fs::remove_file(&oldest.thumbnail).unwrap();

        assert_eq!(ids(dir.path()), ["b", "a", "c"]);
        let matches = list_matches(dir.path()).unwrap();
        assert_eq!(matches[0].video_path, path_text(&newest.video));
        assert_eq!(
            matches[0].thumbnail_path,
            Some(path_text(&newest.thumbnail))
        );
        assert_eq!(matches[2].thumbnail_path, None);
    }

    #[test]
    fn orphaned_damaged_and_foreign_files_are_ignored() {
        let dir = tempdir().unwrap();
        let orphan = add_match(dir.path(), "osierocony-1", "2026-12-19T20:00:00Z");
        fs::remove_file(&orphan.video).unwrap();
        let damaged = add_match(dir.path(), "uszkodzony", "2026-12-19T20:00:00Z");
        fs::write(&damaged.metadata, "{").unwrap();
        fs::write(dir.path().join("match_bez-json.mkv"), "wideo").unwrap();
        fs::write(dir.path().join("config.json"), "{}").unwrap();
        add_match(dir.path(), "dobry", "2026-12-19T20:00:00Z");

        assert_eq!(ids(dir.path()), ["dobry"]);
    }

    #[test]
    fn missing_folder_means_no_matches() {
        let dir = tempdir().unwrap();
        assert!(ids(&dir.path().join("brak")).is_empty());
    }

    #[test]
    fn delete_removes_all_files_of_one_match_only() {
        let dir = tempdir().unwrap();
        let deleted = add_match(dir.path(), "1", "2026-12-18T20:00:00Z");
        add_match(dir.path(), "10", "2026-12-19T20:00:00Z");

        delete_match(dir.path(), "1").unwrap();

        for path in [&deleted.video, &deleted.metadata, &deleted.thumbnail] {
            assert!(!path.exists());
        }
        assert_eq!(ids(dir.path()), ["10"]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[test]
    fn delete_accepts_incomplete_match_but_not_missing_one() {
        let dir = tempdir().unwrap();
        let files = add_match(dir.path(), "1", "2026-12-18T20:00:00Z");
        fs::remove_file(&files.video).unwrap();
        fs::remove_file(&files.thumbnail).unwrap();

        delete_match(dir.path(), "1").unwrap();
        assert!(matches!(
            delete_match(dir.path(), "1"),
            Err(LibraryError::MatchNotFound(_))
        ));
    }

    #[test]
    fn ids_cannot_leave_the_folder() {
        let dir = tempdir().unwrap();
        let recordings = dir.path().join("nagrania");
        fs::create_dir(&recordings).unwrap();
        fs::write(dir.path().join("match_1.mkv"), "wideo").unwrap();

        for id in ["", "../match_1", r"x\..\..\match_1", "C:1", "a.b", "a/b"] {
            assert!(matches!(
                delete_match(&recordings, id),
                Err(LibraryError::InvalidId(_))
            ));
            assert!(matches!(
                export_clip(&recordings, id, 0.0, 1.0),
                Err(LibraryError::InvalidId(_))
            ));
        }
        assert!(dir.path().join("match_1.mkv").exists());
    }

    #[test]
    fn failed_export_leaves_no_clip() {
        let dir = tempdir().unwrap();
        add_match(dir.path(), "1", "2026-12-18T20:00:00Z");

        assert!(matches!(
            export_clip(dir.path(), "1", 0.0, 1.0),
            Err(LibraryError::Ffmpeg(_))
        ));
        assert!(matches!(
            export_clip(dir.path(), "2", 0.0, 1.0),
            Err(LibraryError::MatchNotFound(_))
        ));
        let clips = dir.path().join(CLIPS_DIR);
        assert_eq!(fs::read_dir(clips).unwrap().count(), 0);
    }

    #[test]
    fn clip_names_do_not_repeat() {
        let dir = tempdir().unwrap();
        assert_eq!(clock_label(725.9), "12m05s");
        let first = unused_path(dir.path(), "clip");
        fs::write(&first, "").unwrap();
        assert!(first.ends_with("clip.mp4"));
        assert!(unused_path(dir.path(), "clip").ends_with("clip_2.mp4"));
    }

    #[test]
    fn timestamps_are_calendar_dates() {
        let at = |seconds| match_timestamp(Duration::from_secs(seconds));
        assert_eq!(at(0).1, "1970-01-01T00:00:00Z");
        assert_eq!(at(951_782_400).1, "2000-02-29T00:00:00Z");
        assert_eq!(at(1_709_251_199).1, "2024-02-29T23:59:59Z");
        assert_eq!(at(1_735_689_599).1, "2024-12-31T23:59:59Z");
        assert_eq!(at(1_735_689_600).0, "20250101-000000");
    }
}
