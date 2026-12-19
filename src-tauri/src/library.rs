//! Folder z nagraniami: lista meczów, zapis metadanych, usuwanie i ścieżki klipów.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{Duration, UNIX_EPOCH};

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTimeEx;

use crate::config::write_atomically;
use crate::ffmpeg::{self, FfmpegError};
use crate::models::MatchMetadata;

/// Podfolder na klipy w starym układzie folderu nagrań.
pub(crate) const LEGACY_CLIPS_DIR: &str = "clips";
const CLIPS_DIR: &str = "klipy";
const REPLAYS_DIR: &str = "powtorki";
const DATA_DIR: &str = "dane";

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
///
/// Układ: `<dzień>\<godzina> <postać>\` z plikiem `mecz.mkv` i folderami `powtorki`, `klipy`
/// i `dane`. Nagrania, których nie udało się przenieść, mają nadal pliki `match_<id>.*`.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchFiles {
    pub video: PathBuf,
    pub metadata: PathBuf,
    pub thumbnail: PathBuf,
    pub replays: PathBuf,
    pub clips: PathBuf,
    /// W starym układzie klipy wszystkich meczów leżą razem, więc nazwa zawiera `id`.
    clip_prefix: String,
}

impl MatchFiles {
    /// Pliki w starym układzie, leżące bezpośrednio w folderze nagrań.
    pub fn new(dir: &Path, id: &str) -> Result<Self, LibraryError> {
        check_id(id)?;
        let file = |extension| dir.join(format!("match_{id}.{extension}"));
        Ok(Self {
            video: file("mkv"),
            metadata: file("json"),
            thumbnail: file("jpg"),
            replays: dir.join(REPLAYS_DIR).join(id),
            clips: dir.join(LEGACY_CLIPS_DIR),
            clip_prefix: format!("clip_{id}_"),
        })
    }

    /// Pliki w folderze jednego meczu.
    pub(crate) fn in_folder(folder: &Path) -> Self {
        let data = folder.join(DATA_DIR);
        Self {
            video: folder.join("mecz.mkv"),
            metadata: data.join("mecz.json"),
            thumbnail: data.join("miniatura.jpg"),
            replays: folder.join(REPLAYS_DIR),
            clips: folder.join(CLIPS_DIR),
            clip_prefix: String::new(),
        }
    }

    /// Tworzy folder dla meczu, który właśnie się zaczął.
    pub fn create(root: &Path, created_at: &str, champion: &str) -> Result<Self, LibraryError> {
        let (day, name) = folder_names(created_at, champion);
        let day = root.join(day);
        fs::create_dir_all(&day).map_err(io_error(&day))?;
        for folder in folder_candidates(&day, &name) {
            match fs::create_dir(&folder) {
                Ok(()) => {
                    let files = Self::in_folder(&folder);
                    let data = files.data_dir();
                    fs::create_dir(&data).map_err(io_error(&data))?;
                    return Ok(files);
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
                Err(source) => return Err(io_error(&folder)(source)),
            }
        }
        unreachable!("lista nazw folderu jest nieskończona")
    }

    pub(crate) fn data_dir(&self) -> PathBuf {
        self.metadata.with_file_name("")
    }

    fn is_legacy(&self) -> bool {
        !self.clip_prefix.is_empty()
    }

    /// Usuwa puste foldery meczu i dnia. Folder z jakimkolwiek plikiem zostaje.
    pub(crate) fn remove_empty_folders(&self) {
        if self.is_legacy() {
            return;
        }
        let data = self.data_dir();
        let folder = self.video.parent();
        let day = folder.and_then(Path::parent);
        for path in [
            Some(&*self.replays),
            Some(&*self.clips),
            Some(&*data),
            folder,
            day,
        ]
        .into_iter()
        .flatten()
        {
            let _ = fs::remove_dir(path);
        }
    }
}

fn check_id(id: &str) -> Result<(), LibraryError> {
    let valid = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if id.is_empty() || !id.chars().all(valid) {
        return Err(LibraryError::InvalidId(id.to_string()));
    }
    Ok(())
}

/// Kolejne nazwy folderu meczu: `nazwa`, `nazwa (2)`, `nazwa (3)`…
pub(crate) fn folder_candidates<'a>(
    day: &'a Path,
    name: &'a str,
) -> impl Iterator<Item = PathBuf> + 'a {
    (1_u64..).map(move |number| match number {
        1 => day.join(name),
        _ => day.join(format!("{name} ({number})")),
    })
}

/// Folder dnia i folder meczu, np. `2026-12-19` i `15-13 Lissandra`, w czasie lokalnym.
pub(crate) fn folder_names(created_at: &str, champion: &str) -> (String, String) {
    let champion: String = champion
        .chars()
        .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c))
        .collect();
    let champion = match champion.trim().trim_end_matches(['.', ' ']) {
        "" => "Mecz",
        name => name,
    };
    match parse_utc(created_at).map(to_local) {
        Some(t) => (
            format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay),
            format!("{:02}-{:02} {champion}", t.wHour, t.wMinute),
        ),
        None => ("Bez daty".to_string(), champion.to_string()),
    }
}

/// Czyta czas w postaci zapisywanej przez [`match_timestamp`].
fn parse_utc(text: &str) -> Option<SYSTEMTIME> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let numbers = |text: &str, separator| -> Option<[u16; 3]> {
        let parts: Option<Vec<u16>> = text.split(separator).map(|n| n.parse().ok()).collect();
        parts?.try_into().ok()
    };
    let [year, month, day] = numbers(date, '-')?;
    let [hour, minute, second] = numbers(time, ':')?;
    let valid = (1601..=9999).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    valid.then_some(SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDayOfWeek: 0,
        wDay: day,
        wHour: hour,
        wMinute: minute,
        wSecond: second,
        wMilliseconds: 0,
    })
}

/// Gdy system nie poda strefy, zostaje UTC.
fn to_local(utc: SYSTEMTIME) -> SYSTEMTIME {
    let mut local = utc;
    // SAFETY: pusty wskaźnik oznacza bieżącą strefę, a obie struktury są zainicjowane.
    match unsafe { SystemTimeToTzSpecificLocalTimeEx(ptr::null(), &utc, &mut local) } {
        0 => utc,
        _ => local,
    }
}

/// Mecze z folderu, od najnowszego. Pomija dane bez nagrania oraz uszkodzone.
///
/// Ścieżki wynikają z położenia plików, a nie z treści `.json`, więc lista działa także
/// po przeniesieniu folderu lub zmianie jego nazwy.
pub fn list_matches(dir: &Path) -> Result<Vec<MatchMetadata>, LibraryError> {
    let mut matches: Vec<MatchMetadata> = scan(dir)?
        .into_iter()
        .filter(|(files, metadata)| !metadata.deleted && files.video.is_file())
        .map(|(_, metadata)| metadata)
        .collect();
    matches.sort_by(|a, b| (&b.created_at, &b.id).cmp(&(&a.created_at, &a.id)));
    Ok(matches)
}

/// Wszystkie mecze z czytelnymi danymi, w nowym i starym układzie, także te bez nagrania.
fn scan(root: &Path) -> Result<Vec<(MatchFiles, MatchMetadata)>, LibraryError> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        // Folder powstaje dopiero przy pierwszym nagraniu.
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(io_error(root)(source)),
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        if let Some(id) = entry.file_name().to_str().and_then(legacy_id) {
            if let Ok(files) = MatchFiles::new(root, id) {
                found.extend(read_match(files, Some(id)));
            }
        } else if let Ok(folders) = fs::read_dir(entry.path()) {
            let folders = folders.flatten().map(|folder| folder.path());
            found.extend(folders.filter_map(|f| read_match(MatchFiles::in_folder(&f), None)));
        }
    }
    Ok(found)
}

pub(crate) fn legacy_id(file_name: &str) -> Option<&str> {
    file_name.strip_prefix("match_")?.strip_suffix(".json")
}

fn read_match(files: MatchFiles, id: Option<&str>) -> Option<(MatchFiles, MatchMetadata)> {
    let mut metadata = read_metadata(&files.metadata)?;
    if let Some(id) = id {
        metadata.id = id.to_string();
    }
    check_id(&metadata.id).ok()?;
    metadata.video_path = path_text(&files.video);
    metadata.thumbnail_path = files
        .thumbnail
        .is_file()
        .then(|| path_text(&files.thumbnail));
    Some((files, metadata))
}

pub(crate) fn read_metadata(path: &Path) -> Option<MatchMetadata> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// Mecz w nowym układzie o podanym `id`.
fn find(root: &Path, id: &str) -> Result<Option<(MatchFiles, MatchMetadata)>, LibraryError> {
    check_id(id)?;
    let mut matches = scan(root)?.into_iter();
    Ok(matches.find(|(files, metadata)| !files.is_legacy() && metadata.id == id))
}

pub fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn save_metadata(path: &Path, metadata: &MatchMetadata) -> Result<(), LibraryError> {
    let json = serde_json::to_string_pretty(metadata).map_err(LibraryError::Serialize)?;
    write_atomically(path, &json).map_err(io_error(path))
}

/// Trwale usuwa nagranie, powtórki, metadane i miniaturkę. Ręcznie wycięte klipy zostają,
/// a z nimi dane meczu, aby klip nadal pokazywał postać i datę.
pub fn delete_match(dir: &Path, id: &str) -> Result<(), LibraryError> {
    if let Some((files, mut metadata)) = find(dir, id)? {
        // Nagranie jest pierwsze: gdy blokuje je inny program, mecz zostaje cały na liście.
        remove_if_exists(&files.video)?;
        match fs::remove_dir_all(&files.replays) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => {
                return Err(io_error(&files.replays)(err))
            }
            _ => {}
        }
        if has_files(&files.clips) {
            metadata.deleted = true;
            return save_metadata(&files.metadata, &metadata);
        }
        let data = files.data_dir();
        fs::remove_dir_all(&data).map_err(io_error(&data))?;
        files.remove_empty_folders();
        return Ok(());
    }

    let files = MatchFiles::new(dir, id)?;
    let mut found = false;
    for path in [&files.video, &files.metadata, &files.thumbnail] {
        found |= remove_if_exists(path)?;
    }
    if found {
        Ok(())
    } else {
        Err(LibraryError::MatchNotFound(id.to_string()))
    }
}

/// Zwraca `false`, gdy pliku już nie było.
fn remove_if_exists(path: &Path) -> Result<bool, LibraryError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(io_error(path)(source)),
    }
}

fn has_files(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some())
}

/// Wycina klip do folderu `klipy` meczu i zwraca jego ścieżkę. Nie nadpisuje wcześniejszych klipów.
pub fn export_clip(
    dir: &Path,
    id: &str,
    start_sec: f64,
    end_sec: f64,
) -> Result<PathBuf, LibraryError> {
    let files = match find(dir, id)? {
        Some((files, _)) => files,
        None => MatchFiles::new(dir, id)?,
    };
    if !files.video.is_file() {
        return Err(LibraryError::MatchNotFound(id.to_string()));
    }
    fs::create_dir_all(&files.clips).map_err(io_error(&files.clips))?;

    let name = format!(
        "{}{}-{}",
        files.clip_prefix,
        clock_label(start_sec),
        clock_label(end_sec)
    );
    let output = unused_path(&files.clips, &name);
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
            ..MatchMetadata::default()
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
        let clips = dir.path().join(LEGACY_CLIPS_DIR);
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

    /// Mecz w nowym układzie.
    fn add_folder(root: &Path, id: &str, champion: &str) -> MatchFiles {
        let created_at = "2026-12-19T12:00:00Z";
        let files = MatchFiles::create(root, created_at, champion).unwrap();
        let metadata = MatchMetadata {
            id: id.to_string(),
            champion: champion.to_string(),
            created_at: created_at.to_string(),
            ..MatchMetadata::default()
        };
        fs::write(&files.video, "wideo").unwrap();
        save_metadata(&files.metadata, &metadata).unwrap();
        files
    }

    #[test]
    fn folder_name_is_safe_and_readable() {
        let name = |champion| folder_names("2026-06-19T12:13:33Z", champion);
        let (day, lissandra) = name("Lissandra");
        assert_eq!(day.len(), 10);
        assert!(lissandra.ends_with("-13 Lissandra"), "{lissandra}");
        assert!(name("Bel'Veth").1.ends_with(" Bel'Veth"));
        assert!(name(r"a<>:/\|?*b. ").1.ends_with(" ab"));
        for unknown in ["", " ", "..."] {
            assert!(name(unknown).1.ends_with(" Mecz"));
        }
        for date in ["wczoraj", "2026-13-01T00:00:00Z", ""] {
            assert_eq!(folder_names(date, "Vi").0, "Bez daty");
        }
    }

    #[test]
    fn matches_started_in_the_same_minute_get_separate_folders() {
        let dir = tempdir().unwrap();
        let first = add_folder(dir.path(), "1", "Vi");
        let second = add_folder(dir.path(), "2", "Vi");
        assert_ne!(first.video, second.video);
        assert!(path_text(&second.video).contains("Vi (2)"));
        assert_eq!(ids(dir.path()), ["2", "1"]);
    }

    #[test]
    fn renamed_folder_stays_in_history() {
        let dir = tempdir().unwrap();
        let files = add_folder(dir.path(), "1", "Vi");
        let folder = files.video.parent().unwrap();
        let renamed = folder.with_file_name("najlepszy mecz");
        fs::rename(folder, &renamed).unwrap();

        let matches = list_matches(dir.path()).unwrap();
        assert_eq!(matches[0].id, "1");
        assert_eq!(matches[0].video_path, path_text(&renamed.join("mecz.mkv")));
    }

    #[test]
    fn deleting_match_leaves_no_folders() {
        let dir = tempdir().unwrap();
        let files = add_folder(dir.path(), "1", "Vi");
        fs::create_dir(&files.replays).unwrap();
        fs::write(files.replays.join("01.mp4"), "").unwrap();

        delete_match(dir.path(), "1").unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn deleting_match_keeps_manual_clips_and_their_data() {
        let dir = tempdir().unwrap();
        let files = add_folder(dir.path(), "1", "Vi");
        fs::create_dir(&files.clips).unwrap();
        fs::write(files.clips.join("klip.mp4"), "").unwrap();

        delete_match(dir.path(), "1").unwrap();
        assert!(ids(dir.path()).is_empty());
        assert!(!files.video.exists());
        assert!(files.clips.join("klip.mp4").exists());
        assert!(read_metadata(&files.metadata).unwrap().deleted);
    }
}
