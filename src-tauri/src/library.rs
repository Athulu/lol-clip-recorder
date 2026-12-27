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
use crate::models::{
    ClipInfo, ClipWindow, EventType, GameEvent, MatchMetadata, RecordingMode, WindowKind,
};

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
    FileNotFound(String),
    /// Wycięta powtórka ma inną długość, niż powinna.
    IncompleteReplay(String),
    /// Zachowywana akcja z tej sekundy nagrania nie trafiłaby do żadnej powtórki.
    ActionOutsideReplays(f64),
    Io {
        path: PathBuf,
        source: io::Error,
    },
    Serialize(serde_json::Error),
    Ffmpeg(FfmpegError),
    /// Klip z gwiazdką został w folderze meczu.
    StarredNotMoved(Box<LibraryError>),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId(id) => write!(f, "Niepoprawny identyfikator meczu: \"{id}\""),
            Self::MatchNotFound(id) => write!(f, "Nie znaleziono nagrania meczu {id}"),
            Self::FileNotFound(file) => write!(f, "Nie ma pliku {file}"),
            Self::IncompleteReplay(file) => write!(f, "Powtórka {file} jest niepełna"),
            Self::ActionOutsideReplays(time_sec) => {
                write!(f, "Akcja z {time_sec:.0} s nie trafiła do żadnej powtórki")
            }
            Self::Io { path, source } => {
                write!(f, "Błąd dostępu do {}: {source}", path.display())
            }
            Self::Serialize(source) => {
                write!(f, "Nie można przygotować danych meczu do zapisu: {source}")
            }
            Self::Ffmpeg(source) => source.fmt(f),
            Self::StarredNotMoved(source) => {
                write!(f, "Klip z gwiazdką został w folderze meczu: {source}")
            }
        }
    }
}

impl std::error::Error for LibraryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Serialize(source) => Some(source),
            Self::Ffmpeg(source) => Some(source),
            Self::StarredNotMoved(source) => Some(source.as_ref()),
            Self::InvalidId(_)
            | Self::MatchNotFound(_)
            | Self::FileNotFound(_)
            | Self::IncompleteReplay(_)
            | Self::ActionOutsideReplays(_) => None,
        }
    }
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> LibraryError + '_ {
    move |source| LibraryError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Folder nagrań i osobny folder na klipy z gwiazdką, czyli klipy wycięte ręcznie i powtórki
/// ze skrótu. Bez osobnego folderu klipy zostają w folderach meczów.
#[derive(Debug, Clone, Copy)]
pub struct Library<'a> {
    root: &'a Path,
    starred: Option<&'a Path>,
}

impl<'a> Library<'a> {
    pub fn with_starred(root: &'a Path, starred: &'a Path) -> Self {
        Self {
            root,
            starred: Some(starred),
        }
    }
}

impl<'a, P: AsRef<Path> + ?Sized> From<&'a P> for Library<'a> {
    fn from(root: &'a P) -> Self {
        Self {
            root: root.as_ref(),
            starred: None,
        }
    }
}

/// Ścieżki plików jednego meczu.
///
/// W folderze na klipy z gwiazdką folder meczu zawiera same klipy i folder `dane`, więc
/// działa także po usunięciu całego folderu nagrań.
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

    /// Klipy jednego meczu w folderze na klipy z gwiazdką.
    fn in_starred_folder(folder: &Path) -> Self {
        Self {
            replays: folder.to_path_buf(),
            clips: folder.to_path_buf(),
            ..Self::in_folder(folder)
        }
    }

    /// Tworzy folder dla meczu, który właśnie się zaczął.
    pub fn create(root: &Path, created_at: &str, champion: &str) -> Result<Self, LibraryError> {
        Self::create_as(Self::in_folder, root, created_at, champion)
    }

    fn create_as(
        layout: fn(&Path) -> Self,
        root: &Path,
        created_at: &str,
        champion: &str,
    ) -> Result<Self, LibraryError> {
        let (day, name) = folder_names(created_at, champion);
        let day = root.join(day);
        fs::create_dir_all(&day).map_err(io_error(&day))?;
        for folder in folder_candidates(&day, &name) {
            match fs::create_dir(&folder) {
                Ok(()) => {
                    let files = layout(&folder);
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

    /// Miniaturka klipu lub powtórki o podanej nazwie.
    fn clip_thumbnail(&self, file: &str) -> PathBuf {
        self.data_dir()
            .join(CLIPS_DIR)
            .join(file)
            .with_extension("jpg")
    }

    pub(crate) fn data_dir(&self) -> PathBuf {
        self.metadata.with_file_name("")
    }

    fn is_legacy(&self) -> bool {
        !self.clip_prefix.is_empty()
    }

    /// Czy w folderze klipów jest coś oprócz folderu `dane`.
    fn has_clips(&self) -> bool {
        let data = self.data_dir();
        fs::read_dir(&self.clips)
            .is_ok_and(|entries| entries.flatten().any(|entry| entry.path() != data))
    }

    /// Usuwa dane meczu, z którego nie zostało nic innego.
    fn remove_data(&self) -> Result<(), LibraryError> {
        let data = self.data_dir();
        fs::remove_dir_all(&data).map_err(io_error(&data))?;
        self.remove_empty_folders();
        Ok(())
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

/// Mecze z folderu, od najnowszego. Pomija dane uszkodzone oraz bez nagrania, chyba że
/// zostały z niego same powtórki.
///
/// Ścieżki wynikają z położenia plików, a nie z treści `.json`, więc lista działa także
/// po przeniesieniu folderu lub zmianie jego nazwy.
pub fn list_matches<'a>(
    library: impl Into<Library<'a>>,
) -> Result<Vec<MatchMetadata>, LibraryError> {
    let mut matches: Vec<MatchMetadata> = scan(library.into())?
        .into_iter()
        .filter(|(files, metadata)| {
            let actions = metadata.recording_mode == RecordingMode::Actions;
            !metadata.deleted && (actions || files.video.is_file())
        })
        .map(|(_, metadata)| metadata)
        .collect();
    matches.sort_by(|a, b| (&b.created_at, &b.id).cmp(&(&a.created_at, &a.id)));
    Ok(matches)
}

/// Mecze z folderu nagrań. Powtórki ze skrótu mają ścieżki także wtedy, gdy leżą już
/// w folderze na klipy z gwiazdką.
fn scan(library: Library) -> Result<Vec<(MatchFiles, MatchMetadata)>, LibraryError> {
    let mut matches = scan_recordings(library.root)?;
    let starred = scan_starred(library)?;
    for (_, metadata) in &mut matches {
        let Some((files, _)) = starred.iter().find(|(_, other)| other.id == metadata.id) else {
            continue;
        };
        for window in &mut metadata.clip_windows {
            if window.kind == WindowKind::Manual && window.path.is_none() {
                window.path = existing_file(&files.clips, window.file.as_deref());
            }
        }
    }
    Ok(matches)
}

fn scan_recordings(root: &Path) -> Result<Vec<(MatchFiles, MatchMetadata)>, LibraryError> {
    scan_as(MatchFiles::in_folder, root)
}

fn scan_starred(library: Library) -> Result<Vec<(MatchFiles, MatchMetadata)>, LibraryError> {
    library.starred.map_or(Ok(Vec::new()), |root| {
        scan_as(MatchFiles::in_starred_folder, root)
    })
}

/// Wszystkie mecze z czytelnymi danymi, w nowym i starym układzie, także te bez nagrania.
fn scan_as(
    layout: fn(&Path) -> MatchFiles,
    root: &Path,
) -> Result<Vec<(MatchFiles, MatchMetadata)>, LibraryError> {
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
            found.extend(folders.filter_map(|f| read_match(layout(&f), None)));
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
    metadata.video_path = match metadata.recording_mode {
        RecordingMode::Full => path_text(&files.video),
        RecordingMode::Actions => String::new(),
    };
    for window in &mut metadata.clip_windows {
        window.path = existing_file(&files.replays, window.file.as_deref());
    }
    metadata.thumbnail_path = files
        .thumbnail
        .is_file()
        .then(|| path_text(&files.thumbnail));
    Some((files, metadata))
}

fn existing_file(dir: &Path, file: Option<&str>) -> Option<String> {
    let path = dir.join(file?);
    path.is_file().then(|| path_text(&path))
}

pub(crate) fn read_metadata(path: &Path) -> Option<MatchMetadata> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// Mecz o podanym `id`, w nowym lub starym układzie.
fn find(library: Library, id: &str) -> Result<(MatchFiles, MatchMetadata), LibraryError> {
    check_id(id)?;
    let mut matches = scan(library)?.into_iter();
    matches
        .find(|(_, metadata)| metadata.id == id)
        .ok_or_else(|| LibraryError::MatchNotFound(id.to_string()))
}

pub fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn save_metadata(path: &Path, metadata: &MatchMetadata) -> Result<(), LibraryError> {
    let mut metadata = metadata.clone();
    for window in &mut metadata.clip_windows {
        window.path = None;
    }
    let json = serde_json::to_string_pretty(&metadata).map_err(LibraryError::Serialize)?;
    write_atomically(path, &json).map_err(io_error(path))
}

/// Trwale usuwa nagranie, powtórki, metadane i miniaturkę. Ręcznie wycięte klipy zostają,
/// a z nimi dane meczu, aby klip nadal pokazywał postać i datę. W osobnym folderze zostają
/// też powtórki ze skrótu.
pub fn delete_match<'a>(library: impl Into<Library<'a>>, id: &str) -> Result<(), LibraryError> {
    let library = library.into();
    let dir = library.root;
    check_id(id)?;
    let in_folder =
        |(files, metadata): &(MatchFiles, MatchMetadata)| !files.is_legacy() && metadata.id == id;
    if let Some((files, _)) = scan_recordings(dir)?.into_iter().find(in_folder) {
        // Klip, który nie trafił jeszcze do osobnego folderu, zniknąłby razem z meczem.
        collect_match(library, &files)?;
    }
    let found = scan_recordings(dir)?.into_iter().find(in_folder);
    if let Some((files, mut metadata)) = found {
        // Nagranie jest pierwsze: gdy blokuje je inny program, mecz zostaje cały na liście.
        remove_if_exists(&files.video)?;
        match fs::remove_dir_all(&files.replays) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => {
                return Err(io_error(&files.replays)(err))
            }
            _ => {}
        }
        if files.has_clips() {
            metadata.deleted = true;
            return save_metadata(&files.metadata, &metadata);
        }
        return files.remove_data();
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

/// Przenosi klipy z gwiazdką ze wszystkich meczów do osobnego folderu. Klip, którego nie
/// udało się przenieść, zostaje w folderze meczu i nadal jest na liście.
pub fn collect_starred(library: Library) -> Vec<LibraryError> {
    let Some(root) = library.starred else {
        return Vec::new();
    };
    match scan_recordings(library.root) {
        Ok(matches) => matches
            .into_iter()
            .filter_map(|(files, metadata)| move_starred(root, &files, metadata).err())
            .collect(),
        Err(err) => vec![err],
    }
}

/// To samo co [`collect_starred`], ale dla jednego meczu w nowym układzie.
pub fn collect_match(library: Library, files: &MatchFiles) -> Result<(), LibraryError> {
    match (library.starred, read_match(files.clone(), None)) {
        (Some(root), Some((files, metadata))) => move_starred(root, &files, metadata),
        _ => Ok(()),
    }
}

fn move_starred(
    root: &Path,
    files: &MatchFiles,
    metadata: MatchMetadata,
) -> Result<(), LibraryError> {
    let clips = clip_files(files);
    let is_starred = |w: &ClipWindow| w.kind == WindowKind::Manual && w.path.is_some();
    if clips.is_empty() && !metadata.clip_windows.iter().any(is_starred) {
        return Ok(());
    }
    let failed = |err| LibraryError::StarredNotMoved(Box::new(err));
    let target = starred_folder(root, &metadata).map_err(failed)?;
    let deleted = metadata.deleted;
    let moved = move_clips(files, &target, &clips)
        .and_then(|()| move_manual_replays(files, &target, metadata));
    remove_unused(&target);
    moved.map_err(failed)?;

    if deleted && !files.is_legacy() && !files.has_clips() {
        return files.remove_data();
    }
    // Udaje się tylko wtedy, gdy foldery są puste.
    for folder in [
        &files.clips,
        &files.replays,
        &files.data_dir().join(CLIPS_DIR),
    ] {
        let _ = fs::remove_dir(folder);
    }
    Ok(())
}

fn move_clips(
    files: &MatchFiles,
    target: &MatchFiles,
    clips: &[(PathBuf, String)],
) -> Result<(), LibraryError> {
    for (path, stem) in clips {
        let moved = unused_path(&target.clips, stem);
        move_file(path, &moved)?;
        move_thumbnail(files, target, path, &moved);
    }
    Ok(())
}

fn move_manual_replays(
    files: &MatchFiles,
    target: &MatchFiles,
    mut metadata: MatchMetadata,
) -> Result<(), LibraryError> {
    for index in 0..metadata.clip_windows.len() {
        let window = &metadata.clip_windows[index];
        let (WindowKind::Manual, Some(path)) = (window.kind, &window.path) else {
            continue;
        };
        let path = PathBuf::from(path);
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let moved = unused_path(&target.clips, &stem);
        let name = moved.file_name().unwrap_or_default().to_string_lossy();
        let renamed = window.file.as_deref() != Some(&*name);

        // Najpierw dane, aby po przerwaniu powtórka nie wyglądała na klip wycięty ręcznie.
        let moved_window = ClipWindow {
            file: Some(name.to_string()),
            ..window.clone()
        };
        let mut starred = read_metadata(&target.metadata).unwrap_or_default();
        let others = |w: &ClipWindow| w.file.as_deref() != Some(&*name);
        starred.clip_windows.retain(others);
        starred.clip_windows.push(moved_window.clone());
        save_metadata(&target.metadata, &starred)?;
        move_file(&path, &moved)?;
        move_thumbnail(files, target, &path, &moved);

        metadata.clip_windows[index] = moved_window;
        if renamed {
            save_metadata(&files.metadata, &metadata)?;
        }
    }
    Ok(())
}

/// Folder meczu na klipy z gwiazdką. Powstaje przy pierwszym klipie.
fn starred_folder(root: &Path, metadata: &MatchMetadata) -> Result<MatchFiles, LibraryError> {
    let mut existing = scan_as(MatchFiles::in_starred_folder, root)?.into_iter();
    if let Some((files, _)) = existing.find(|(_, other)| other.id == metadata.id) {
        return Ok(files);
    }
    let files = MatchFiles::create_as(
        MatchFiles::in_starred_folder,
        root,
        &metadata.created_at,
        &metadata.champion,
    )?;
    let starred = MatchMetadata {
        video_path: String::new(),
        thumbnail_path: None,
        clip_windows: Vec::new(),
        deleted: true,
        ..metadata.clone()
    };
    if let Err(err) = save_metadata(&files.metadata, &starred) {
        remove_unused(&files);
        return Err(err);
    }
    Ok(files)
}

/// Usuwa folder na klipy z gwiazdką, do którego żaden klip nie trafił.
fn remove_unused(files: &MatchFiles) {
    if !files.has_clips() {
        let _ = files.remove_data();
    }
}

/// Bez miniaturki lista klipów utworzy ją ponownie, więc błąd nie ma znaczenia.
fn move_thumbnail(files: &MatchFiles, target: &MatchFiles, from: &Path, to: &Path) {
    let thumbnail = |files: &MatchFiles, clip: &Path| {
        files.clip_thumbnail(&clip.file_name().unwrap_or_default().to_string_lossy())
    };
    let (from, to) = (thumbnail(files, from), thumbnail(target, to));
    let _ = fs::create_dir_all(to.with_file_name(""));
    if fs::rename(&from, &to).is_err() {
        let _ = fs::remove_file(&from);
    }
}

fn move_file(from: &Path, to: &Path) -> Result<(), LibraryError> {
    match fs::rename(from, to) {
        Err(err) if err.kind() == io::ErrorKind::CrossesDevices => copy_and_remove(from, to),
        result => result,
    }
    .map_err(io_error(from))
}

/// Przeniesienie na inny dysk. Oryginał znika dopiero wtedy, gdy kopia jest cała.
fn copy_and_remove(from: &Path, to: &Path) -> io::Result<()> {
    let partial = to.with_extension("tmp");
    fs::copy(from, &partial)
        .and_then(|_| fs::rename(&partial, to))
        .inspect_err(|_| {
            let _ = fs::remove_file(&partial);
        })?;
    fs::remove_file(from).inspect_err(|_| {
        // Zostaje oryginał, aby ten sam klip nie był na liście dwa razy.
        let _ = fs::remove_file(to);
    })
}

/// Klipy wycięte ręcznie: ścieżka i nazwa bez rozszerzenia oraz przedrostka starego układu.
fn clip_files(files: &MatchFiles) -> Vec<(PathBuf, String)> {
    let entries = fs::read_dir(&files.clips).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?.strip_prefix(&files.clip_prefix)?;
            Some((entry.path(), name.strip_suffix(".mp4")?.to_string()))
        })
        .collect()
}

/// Wycina klip do osobnego folderu albo do folderu `klipy` meczu i zwraca jego ścieżkę.
/// Nie nadpisuje wcześniejszych klipów.
pub fn export_clip<'a>(
    library: impl Into<Library<'a>>,
    id: &str,
    start_sec: f64,
    end_sec: f64,
) -> Result<PathBuf, LibraryError> {
    let library = library.into();
    let (files, metadata) = find(library, id)?;
    // W trybie „Tylko akcje” źródłem jest powtórka, która zawiera cały fragment.
    let (source, offset) = match metadata.recording_mode {
        RecordingMode::Full if files.video.is_file() => (files.video.clone(), 0.0),
        RecordingMode::Full => return Err(LibraryError::MatchNotFound(id.to_string())),
        RecordingMode::Actions => metadata
            .clip_windows
            .iter()
            .filter(|window| {
                window.start_sec.floor() <= start_sec && end_sec <= window.end_sec.ceil()
            })
            .find_map(|window| {
                Some((
                    PathBuf::from(window.path.as_ref()?),
                    window.start_sec.floor(),
                ))
            })
            .ok_or(LibraryError::Ffmpeg(FfmpegError::EmptyResult))?,
    };
    let files = match library.starred {
        Some(root) => starred_folder(root, &metadata)?,
        None => files,
    };
    fs::create_dir_all(&files.clips).map_err(io_error(&files.clips))?;

    let name = format!(
        "{}{}-{}",
        files.clip_prefix,
        clock_label(start_sec),
        clock_label(end_sec)
    );
    let output = unused_path(&files.clips, &name);
    ffmpeg::export_clip(&source, start_sec - offset, end_sec - offset, &output).map_err(|err| {
        // Przerwany eksport mógł zostawić niepełny plik.
        let _ = fs::remove_file(&output);
        if library.starred.is_some() {
            remove_unused(&files);
        }
        LibraryError::Ffmpeg(err)
    })?;
    Ok(output)
}

/// Największa różnica między długością powtórki a oknem akcji.
const REPLAY_TOLERANCE_SEC: f64 = 1.5;

/// Wycina okna z pełnego nagrania do folderu `powtorki` i uzupełnia ich `file`.
/// Pomija okna z plikiem i te, których nie wybiera `wanted`. Po błędzie usuwa pliki z tego
/// wywołania.
pub fn cut_replays(
    files: &MatchFiles,
    windows: &mut [ClipWindow],
    wanted: impl Fn(&ClipWindow) -> bool,
) -> Result<(), LibraryError> {
    let mut created: Vec<PathBuf> = Vec::new();
    let mut number = 0;
    for window in windows.iter_mut() {
        if window.kind == WindowKind::Auto {
            number += 1;
        }
        if window.path.is_some() || !wanted(window) {
            continue;
        }
        match cut_replay(files, window, number) {
            Ok(path) => {
                window.file = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string);
                window.path = Some(path_text(&path));
                created.push(path);
            }
            Err(err) => {
                for path in created {
                    let _ = fs::remove_file(path);
                }
                let _ = fs::remove_dir(&files.replays);
                return Err(err);
            }
        }
    }
    Ok(())
}

fn cut_replay(
    files: &MatchFiles,
    window: &ClipWindow,
    number: usize,
) -> Result<PathBuf, LibraryError> {
    fs::create_dir_all(&files.replays).map_err(io_error(&files.replays))?;
    let output = unused_path(&files.replays, &replay_name(window, number));
    // Nagranie ma klatkę kluczową w każdej pełnej sekundzie, więc plik zaczyna się dokładnie
    // tam i można przeliczać czas powtórki na czas meczu.
    let start = window.start_sec.floor();
    let cut = ffmpeg::export_clip(&files.video, start, window.end_sec, &output)
        .and_then(|()| ffmpeg::media_duration(&output))
        .map_err(LibraryError::Ffmpeg)
        .and_then(|length| {
            if (length - (window.end_sec - start)).abs() <= REPLAY_TOLERANCE_SEC {
                Ok(())
            } else {
                Err(LibraryError::IncompleteReplay(path_text(&output)))
            }
        });
    match cut {
        Ok(()) => Ok(output),
        Err(err) => {
            let _ = fs::remove_file(&output);
            Err(err)
        }
    }
}

/// Nazwa bez polskich znaków, np. `02 01m03s Smierc, Asysta` albo `Powtorka 12m40s`.
fn replay_name(window: &ClipWindow, number: usize) -> String {
    if window.kind == WindowKind::Manual {
        return format!("Powtorka {}", clock_label(window.end_sec));
    }
    let mut labels: Vec<&str> = Vec::new();
    for label in window.events.iter().map(file_label) {
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    let name = format!(
        "{number:02} {} {}",
        clock_label(window.start_sec),
        labels.join(", ")
    );
    name.trim_end().to_string()
}

fn file_label(event: &GameEvent) -> &'static str {
    match (event.event_type, event.stolen) {
        (EventType::ChampionKill, _) => "Kill",
        (EventType::Assist, _) => "Asysta",
        (EventType::Death, _) => "Smierc",
        (EventType::DragonKill, true) => "Steal Smoka",
        (EventType::DragonKill, false) => "Smok",
        (EventType::ElderKill, true) => "Steal Eldera",
        (EventType::ElderKill, false) => "Elder",
        (EventType::BaronKill, true) => "Steal Barona",
        (EventType::BaronKill, false) => "Baron",
        (EventType::TurretKilled, _) => "Wieza",
        (EventType::UltimateUsed, _) => "Ult",
    }
}

/// Zapisuje okno akcji jako plik, jeśli jeszcze go nie ma, i zwraca aktualne dane meczu.
pub fn save_replay<'a>(
    library: impl Into<Library<'a>>,
    id: &str,
    index: usize,
) -> Result<MatchMetadata, LibraryError> {
    let library = library.into();
    let (files, mut metadata) = find(library, id)?;
    let missing = || LibraryError::FileNotFound(format!("{id} / {}", index + 1));
    let window = metadata.clip_windows.get(index).ok_or_else(missing)?;
    if window.path.is_some() {
        return Ok(metadata);
    }
    if !files.video.is_file() {
        return Err(missing());
    }
    let autos = metadata.clip_windows[..=index].iter();
    let number = autos.filter(|w| w.kind == WindowKind::Auto).count();
    let path = cut_replay(&files, window, number)?;
    let window = &mut metadata.clip_windows[index];
    window.file = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string);
    window.path = Some(path_text(&path));
    let is_manual = window.kind == WindowKind::Manual;
    save_metadata(&files.metadata, &metadata)?;
    if is_manual && library.starred.is_some() {
        collect_match(library, &files)?;
        return Ok(find(library, id)?.1);
    }
    Ok(metadata)
}

/// Pełne nagranie, a bez niego pierwsza powtórka.
pub fn match_file<'a>(library: impl Into<Library<'a>>, id: &str) -> Result<PathBuf, LibraryError> {
    let (files, metadata) = find(library.into(), id)?;
    if files.video.is_file() {
        return Ok(files.video);
    }
    let mut replays = metadata.clip_windows.into_iter().filter_map(|w| w.path);
    let replay = replays.next().map(PathBuf::from);
    replay.ok_or_else(|| LibraryError::FileNotFound(path_text(&files.video)))
}

pub fn replay_file<'a>(
    library: impl Into<Library<'a>>,
    id: &str,
    index: usize,
) -> Result<PathBuf, LibraryError> {
    let (_, metadata) = find(library.into(), id)?;
    let window = metadata.clip_windows.into_iter().nth(index);
    let path = window.and_then(|w| w.path).map(PathBuf::from);
    path.ok_or_else(|| LibraryError::FileNotFound(format!("{id} / {}", index + 1)))
}

/// Ręcznie wycięte klipy i powtórki z klawisza ze wszystkich meczów, od najnowszego.
/// Brakujące miniaturki powstają przy okazji. Nie wymaga, aby istniał folder nagrań.
pub fn list_clips<'a>(library: impl Into<Library<'a>>) -> Result<Vec<ClipInfo>, LibraryError> {
    let mut clips = Vec::new();
    for (files, metadata) in clip_places(library.into())? {
        let info = |path: PathBuf, hotkey, range: Option<(f64, f64)>| {
            let file = path.file_name()?.to_str()?.to_string();
            let thumbnail = files.clip_thumbnail(&file);
            let middle = range.map_or(0.0, |(start, end)| (end - start) / 2.0);
            let has_thumbnail = thumbnail.is_file()
                || fs::create_dir_all(thumbnail.with_file_name("")).is_ok()
                    && ffmpeg::generate_thumbnail(&path, middle, &thumbnail).is_ok();
            Some(ClipInfo {
                id: metadata.id.clone(),
                file,
                path: path_text(&path),
                thumbnail_path: has_thumbnail.then(|| path_text(&thumbnail)),
                champion: metadata.champion.clone(),
                created_at: metadata.created_at.clone(),
                hotkey,
                start_sec: range.map(|(start, _)| start),
                end_sec: range.map(|(_, end)| end),
            })
        };
        // W osobnym folderze powtórki ze skrótu leżą razem z wyciętymi klipami.
        let is_replay = |path: &Path| {
            let mut windows = metadata.clip_windows.iter();
            windows.any(|w| w.path.as_deref().is_some_and(|p| Path::new(p) == path))
        };
        for (path, stem) in clip_files(&files) {
            if !is_replay(&path) {
                clips.extend(info(path, false, clip_range(&stem)));
            }
        }
        for window in &metadata.clip_windows {
            if let (WindowKind::Manual, Some(path)) = (window.kind, &window.path) {
                let range = (window.start_sec.floor(), window.end_sec);
                clips.extend(info(PathBuf::from(path), true, Some(range)));
            }
        }
    }
    let order = |clip: &ClipInfo| (clip.created_at.clone(), clip.start_sec.unwrap_or(-1.0));
    clips.sort_by(|a, b| {
        let ((date_a, start_a), (date_b, start_b)) = (order(a), order(b));
        date_b.cmp(&date_a).then(start_b.total_cmp(&start_a))
    });
    Ok(clips)
}

/// Fragment meczu z nazwy nadanej przez [`export_clip`], np. `00m31s-01m17s_2`.
fn clip_range(stem: &str) -> Option<(f64, f64)> {
    let clock = |text: &str| -> Option<f64> {
        let (minutes, seconds) = text.strip_suffix('s')?.split_once('m')?;
        let (minutes, seconds): (u32, u32) = (minutes.parse().ok()?, seconds.parse().ok()?);
        Some(f64::from(minutes) * 60.0 + f64::from(seconds))
    };
    let (start, end) = stem.split('_').next()?.split_once('-')?;
    Some((clock(start)?, clock(end)?)).filter(|(start, end)| start <= end)
}

/// Miejsca z klipami, najpierw osobny folder. Ten sam mecz może być w obu.
fn clip_places(library: Library) -> Result<Vec<(MatchFiles, MatchMetadata)>, LibraryError> {
    let mut places = scan_starred(library)?;
    places.extend(scan_recordings(library.root)?);
    Ok(places)
}

/// Plik klipu lub powtórki z klawisza. Nazwa nie może wskazywać innego folderu.
pub fn clip_file<'a>(
    library: impl Into<Library<'a>>,
    id: &str,
    file: &str,
) -> Result<PathBuf, LibraryError> {
    check_id(id)?;
    let mut places = clip_places(library.into())?;
    places.retain(|(_, metadata)| metadata.id == id);
    if places.is_empty() {
        return Err(LibraryError::MatchNotFound(id.to_string()));
    }
    let mut paths = places.iter().filter_map(|(f, m)| find_clip(f, m, file));
    paths
        .next()
        .ok_or_else(|| LibraryError::FileNotFound(file.to_string()))
}

fn find_clip(files: &MatchFiles, metadata: &MatchMetadata, file: &str) -> Option<PathBuf> {
    let plain = !file.contains(['/', '\\', ':']) && file != "..";
    let clip = files.clips.join(file);
    if plain && clip.is_file() {
        return Some(clip);
    }
    let mut windows = metadata.clip_windows.iter();
    windows
        .find(|w| w.kind == WindowKind::Manual && w.file.as_deref() == Some(file))
        .and_then(|w| w.path.as_ref().map(PathBuf::from))
}

/// Trwale usuwa klip lub powtórkę z klawisza. Po usuniętym meczu bez klipów nic nie zostaje.
pub fn delete_clip<'a>(
    library: impl Into<Library<'a>>,
    id: &str,
    file: &str,
) -> Result<(), LibraryError> {
    let library = library.into();
    let path = clip_file(library, id, file)?;
    remove_if_exists(&path)?;
    for (files, mut metadata) in clip_places(library)? {
        if metadata.id != id {
            continue;
        }
        if path.starts_with(&files.clips) || path.starts_with(&files.replays) {
            let _ = fs::remove_file(files.clip_thumbnail(file));
        }
        // Powtórka z osobnego folderu jest też w danych meczu w folderze nagrań.
        let is_deleted = |w: &ClipWindow| {
            w.kind == WindowKind::Manual && w.file.as_deref() == Some(file) && w.path.is_none()
        };
        if metadata.clip_windows.iter().any(is_deleted) {
            metadata.clip_windows.retain(|window| !is_deleted(window));
            save_metadata(&files.metadata, &metadata)?;
        }
        if metadata.deleted && !files.has_clips() {
            files.remove_data()?;
        }
    }
    Ok(())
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

    fn window(start_sec: f64, end_sec: f64, kind: WindowKind) -> ClipWindow {
        ClipWindow {
            start_sec,
            end_sec,
            kind,
            ..ClipWindow::default()
        }
    }

    fn event(event_type: EventType, stolen: bool) -> GameEvent {
        GameEvent {
            id: 1,
            time_sec: 1.0,
            event_type,
            stolen,
            label: String::new(),
        }
    }

    /// 10 s obrazu z klatką kluczową co sekundę, jak w prawdziwym nagraniu.
    fn record(path: &Path) {
        let status = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .args(["testsrc=size=320x240:rate=10:duration=10", "-g", "10"])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn set_windows(files: &MatchFiles, windows: Vec<ClipWindow>, mode: RecordingMode) {
        let mut metadata = read_metadata(&files.metadata).unwrap();
        metadata.clip_windows = windows;
        metadata.recording_mode = mode;
        save_metadata(&files.metadata, &metadata).unwrap();
    }

    #[test]
    fn replay_names_list_each_action_once() {
        let mut auto = window(63.0, 90.0, WindowKind::Auto);
        auto.events = vec![
            event(EventType::Death, false),
            event(EventType::Assist, false),
            event(EventType::Assist, false),
            event(EventType::BaronKill, true),
        ];
        assert_eq!(
            replay_name(&auto, 2),
            "02 01m03s Smierc, Asysta, Steal Barona"
        );
        let manual = window(745.0, 760.0, WindowKind::Manual);
        assert_eq!(replay_name(&manual, 2), "Powtorka 12m40s");
    }

    #[test]
    fn replay_is_saved_once_and_can_be_found() {
        let dir = tempdir().unwrap();
        let files = add_folder(dir.path(), "1", "Vi");
        record(&files.video);
        let windows = vec![
            window(0.0, 2.0, WindowKind::Auto),
            window(3.4, 6.0, WindowKind::Auto),
        ];
        set_windows(&files, windows, RecordingMode::Full);
        assert!(replay_file(dir.path(), "1", 1).is_err());

        let saved = save_replay(dir.path(), "1", 1).unwrap();
        assert_eq!(saved, save_replay(dir.path(), "1", 1).unwrap());

        let path = replay_file(dir.path(), "1", 1).unwrap();
        assert_eq!(path, files.replays.join("02 00m03s.mp4"));
        assert_eq!(fs::read_dir(&files.replays).unwrap().count(), 1);
        let length = ffmpeg::media_duration(&path).unwrap();
        assert!((length - 3.0).abs() < 0.6, "{length}");
        assert_eq!(match_file(dir.path(), "1").unwrap(), files.video);
        assert!(save_replay(dir.path(), "1", 2).is_err());
        // Ścieżka zależy od położenia folderu, więc nie trafia do pliku.
        let on_disk = read_metadata(&files.metadata).unwrap();
        assert_eq!(on_disk.clip_windows[1].path, None);

        fs::remove_file(&path).unwrap();
        assert!(replay_file(dir.path(), "1", 1).is_err());
    }

    #[test]
    fn failed_cut_leaves_no_replays() {
        let dir = tempdir().unwrap();
        let files = add_folder(dir.path(), "1", "Vi");
        record(&files.video);
        // Drugie okno leży poza nagraniem.
        let mut windows = [
            window(0.0, 2.0, WindowKind::Auto),
            window(50.0, 60.0, WindowKind::Auto),
        ];
        assert!(cut_replays(&files, &mut windows, |_| true).is_err());
        assert!(!files.replays.exists());
        assert!(files.video.exists());
    }

    #[test]
    fn clip_is_exported_from_replay_without_full_recording() {
        let dir = tempdir().unwrap();
        let files = add_folder(dir.path(), "1", "Vi");
        record(&files.video);
        let mut windows = vec![window(2.0, 8.0, WindowKind::Auto)];
        cut_replays(&files, &mut windows, |_| true).unwrap();
        set_windows(&files, windows, RecordingMode::Actions);
        fs::remove_file(&files.video).unwrap();

        let listed = list_matches(dir.path()).unwrap();
        assert_eq!(listed[0].video_path, "");
        assert_eq!(
            Some(path_text(&match_file(dir.path(), "1").unwrap())),
            listed[0].clip_windows[0].path
        );
        let clip = export_clip(dir.path(), "1", 4.0, 7.0).unwrap();
        assert!(clip.ends_with("00m04s-00m07s.mp4"));
        let length = ffmpeg::media_duration(&clip).unwrap();
        assert!((length - 3.0).abs() < 0.6, "{length}");
        assert!(export_clip(dir.path(), "1", 0.0, 3.0).is_err());
    }

    #[test]
    fn clips_are_listed_with_thumbnails_and_deleted() {
        let dir = tempdir().unwrap();
        let files = add_folder(dir.path(), "1", "Vi");
        record(&files.video);
        let mut windows = vec![window(1.0, 4.0, WindowKind::Manual)];
        cut_replays(&files, &mut windows, |_| true).unwrap();
        set_windows(&files, windows, RecordingMode::Full);
        export_clip(dir.path(), "1", 5.0, 7.0).unwrap();
        export_clip(dir.path(), "1", 5.0, 7.0).unwrap();
        let renamed = files.clips.join("mój najlepszy.mp4");
        fs::rename(files.clips.join("00m05s-00m07s_2.mp4"), renamed).unwrap();

        let clips = list_clips(dir.path()).unwrap();
        let summary: Vec<_> = clips
            .iter()
            .map(|c| (c.file.as_str(), c.hotkey, c.start_sec, c.end_sec))
            .collect();
        assert_eq!(
            summary,
            [
                ("00m05s-00m07s.mp4", false, Some(5.0), Some(7.0)),
                ("Powtorka 00m04s.mp4", true, Some(1.0), Some(4.0)),
                ("mój najlepszy.mp4", false, None, None),
            ]
        );
        assert!(clips.iter().all(|c| c.thumbnail_path.is_some()));
        assert!(clip_file(dir.path(), "1", "Powtorka 00m04s.mp4").is_ok());
        for outside in [r"..\mecz.mkv", "../mecz.mkv", "..", "", "brak.mp4"] {
            assert!(clip_file(dir.path(), "1", outside).is_err(), "{outside}");
        }

        delete_clip(dir.path(), "1", "Powtorka 00m04s.mp4").unwrap();
        assert!(read_metadata(&files.metadata)
            .unwrap()
            .clip_windows
            .is_empty());
        delete_match(dir.path(), "1").unwrap();
        assert_eq!(list_clips(dir.path()).unwrap().len(), 2);
        delete_clip(dir.path(), "1", "00m05s-00m07s.mp4").unwrap();
        delete_clip(dir.path(), "1", "mój najlepszy.mp4").unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// Mecz z klipem i powtórką ze skrótu w starym miejscu, czyli w folderze meczu.
    fn add_starred(root: &Path, id: &str) -> MatchFiles {
        let files = add_folder(root, id, "Vi");
        record(&files.video);
        let mut windows = vec![
            window(1.0, 4.0, WindowKind::Manual),
            window(5.0, 9.0, WindowKind::Auto),
        ];
        cut_replays(&files, &mut windows, |_| true).unwrap();
        set_windows(&files, windows, RecordingMode::Full);
        export_clip(root, id, 5.0, 7.0).unwrap();
        files
    }

    fn clip_names(library: Library) -> Vec<(String, bool)> {
        let clips = list_clips(library).unwrap();
        clips.into_iter().map(|c| (c.file, c.hotkey)).collect()
    }

    #[test]
    fn starred_clips_survive_deletion_of_all_recordings() {
        let (dir, starred) = (tempdir().unwrap(), tempdir().unwrap());
        let library = Library::with_starred(dir.path(), starred.path());
        let files = add_starred(dir.path(), "1");
        let before = clip_names(library);
        assert_eq!(before.len(), 2);

        assert!(collect_starred(library).is_empty());
        assert!(collect_starred(library).is_empty());

        assert_eq!(clip_names(library), before);
        assert!(!files.clips.exists());
        // Zostaje powtórka akcji, a powtórka ze skrótu nadal otwiera się z widoku meczu.
        assert_eq!(fs::read_dir(&files.replays).unwrap().count(), 1);
        let listed = list_matches(library).unwrap().remove(0);
        let manual = PathBuf::from(listed.clip_windows[0].path.as_ref().unwrap());
        assert!(manual.starts_with(starred.path()) && manual.is_file());
        assert_eq!(replay_file(library, "1", 0).unwrap(), manual);

        fs::remove_dir_all(dir.path()).unwrap();
        let clips = list_clips(library).unwrap();
        assert_eq!(clip_names(library), before);
        assert!(clips.iter().all(|c| c.champion == "Vi"
            && c.thumbnail_path.is_some()
            && Path::new(&c.path).starts_with(starred.path())));
        for (file, _) in &before {
            delete_clip(library, "1", file).unwrap();
        }
        assert_eq!(fs::read_dir(starred.path()).unwrap().count(), 0);
    }

    #[test]
    fn deleting_match_keeps_starred_clips() {
        let (dir, starred) = (tempdir().unwrap(), tempdir().unwrap());
        let library = Library::with_starred(dir.path(), starred.path());
        // Klipy nie są jeszcze przeniesione.
        add_starred(dir.path(), "1");

        delete_match(library, "1").unwrap();
        assert_eq!(clip_names(library).len(), 2);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn clips_left_after_deleted_match_are_moved_too() {
        let (dir, starred) = (tempdir().unwrap(), tempdir().unwrap());
        add_starred(dir.path(), "1");
        delete_match(dir.path(), "1").unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);

        let library = Library::with_starred(dir.path(), starred.path());
        assert!(collect_starred(library).is_empty());
        assert_eq!(clip_names(library).len(), 1);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn new_clips_go_straight_to_starred_folder() {
        let (dir, starred) = (tempdir().unwrap(), tempdir().unwrap());
        let library = Library::with_starred(dir.path(), starred.path());
        let files = add_starred(dir.path(), "1");
        assert!(collect_starred(library).is_empty());

        let clip = export_clip(library, "1", 5.0, 7.0).unwrap();
        assert!(clip.starts_with(starred.path()));
        assert!(clip.ends_with("00m05s-00m07s_2.mp4"));
        assert_eq!(
            clip_file(library, "1", "00m05s-00m07s_2.mp4").unwrap(),
            clip
        );
        // Usunięta powtórka ze skrótu znika też z danych meczu.
        delete_clip(library, "1", "Powtorka 00m04s.mp4").unwrap();
        let windows = read_metadata(&files.metadata).unwrap().clip_windows;
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].kind, WindowKind::Auto);
    }

    #[test]
    fn failed_export_leaves_no_starred_folder() {
        let (dir, starred) = (tempdir().unwrap(), tempdir().unwrap());
        let library = Library::with_starred(dir.path(), starred.path());
        add_folder(dir.path(), "1", "Vi");
        assert!(export_clip(library, "1", 0.0, 1.0).is_err());
        assert_eq!(fs::read_dir(starred.path()).unwrap().count(), 0);
    }

    #[test]
    fn locked_clip_stays_in_match_folder_and_on_the_list() {
        use std::os::windows::fs::OpenOptionsExt;
        let (dir, starred) = (tempdir().unwrap(), tempdir().unwrap());
        let library = Library::with_starred(dir.path(), starred.path());
        let files = add_starred(dir.path(), "1");
        let before = clip_names(library);
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(files.replays.join("Powtorka 00m04s.mp4"))
            .unwrap();

        let errors = collect_starred(library);
        assert!(
            matches!(errors[..], [LibraryError::StarredNotMoved(_)]),
            "{errors:?}"
        );
        assert_eq!(clip_names(library), before);
        // Usunięcie meczu skasowałoby tę powtórkę, więc jest odrzucane.
        assert!(delete_match(library, "1").is_err());
        assert!(files.video.exists());

        drop(lock);
        assert!(collect_starred(library).is_empty());
        assert_eq!(clip_names(library), before);
        assert!(!files.replays.join("Powtorka 00m04s.mp4").exists());
    }

    #[test]
    fn moving_to_another_disk_never_loses_the_clip() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempdir().unwrap();
        let (from, to) = (dir.path().join("a.mp4"), dir.path().join("b.mp4"));
        fs::write(&from, "klip").unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&from)
            .unwrap();
        assert!(copy_and_remove(&from, &to).is_err());
        assert!(from.exists() && !to.exists());
        drop(lock);

        copy_and_remove(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "klip");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn clip_range_comes_from_generated_names_only() {
        assert_eq!(clip_range("00m31s-01m17s"), Some((31.0, 77.0)));
        assert_eq!(clip_range("100m00s-100m05s_3"), Some((6000.0, 6005.0)));
        for other in ["penta", "01m00s-00m10s", "a-b", "00m31s", ""] {
            assert_eq!(clip_range(other), None);
        }
    }
}
