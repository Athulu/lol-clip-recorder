//! Komendy wywoływane z frontendu. Błędy są kodami, które tłumaczy interfejs.

use std::io;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Emitter, Manager, State};
use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};

use crate::config;
use crate::encoders::{EncoderInfo, Encoders};
use crate::error::ErrorInfo;
use crate::ffmpeg;
use crate::hotkey;
use crate::library::{self, Library};
use crate::models::{AppConfig, ClipInfo, MatchMetadata, CONFIG_VERSION};
use crate::tray;
use crate::update::{self, UpdateInfo, Updater};

/// Zdarzenie dla frontendu z procentem pobranej aktualizacji.
const UPDATE_PROGRESS: &str = "update-progress";

/// Dostęp do `config.json`. Plik jest czytany za każdym razem, więc uszkodzony
/// zgłasza błąd w interfejsie, zamiast blokować start aplikacji.
pub struct ConfigStore {
    path: PathBuf,
    default_output_dir: PathBuf,
    lock: Mutex<()>,
}

impl ConfigStore {
    pub fn new(path: PathBuf, default_output_dir: PathBuf) -> Self {
        Self {
            path,
            default_output_dir,
            lock: Mutex::new(()),
        }
    }

    pub fn load(&self) -> Result<AppConfig, ErrorInfo> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        config::load_or_create(&self.path, &self.default_output_dir).map_err(ErrorInfo::from)
    }

    /// Odrzuca ustawienia, z którymi nagrywanie by nie ruszyło, i tworzy folder nagrań.
    /// Pusty `output_dir` oznacza folder domyślny.
    pub fn save(&self, mut config: AppConfig) -> Result<AppConfig, ErrorInfo> {
        // Interfejs nie zna tego pola.
        config.version = CONFIG_VERSION;
        if config.output_dir.trim().is_empty() {
            config.output_dir = library::path_text(&self.default_output_dir);
        }
        config.clips_dir = config.clips_dir.trim().to_string();
        let output_dir = Path::new(&config.output_dir);
        if !output_dir.is_absolute() {
            return Err(ErrorInfo::new("folder_not_absolute").with("path", config.output_dir));
        }
        ffmpeg::build_record_args(&config, output_dir).map_err(ErrorInfo::from)?;
        if hotkey::parse(&config.replay_hotkey).is_none() {
            return Err(ErrorInfo::new("invalid_hotkey").with("key", config.replay_hotkey));
        }
        if !(5..=120).contains(&config.replay_seconds) {
            return Err(
                ErrorInfo::new("invalid_replay_seconds").with("value", config.replay_seconds)
            );
        }
        let clips_dir = Path::new(&config.clips_dir);
        if !config.clips_dir.is_empty() {
            if !clips_dir.is_absolute() {
                return Err(ErrorInfo::new("folder_not_absolute").with("path", config.clips_dir));
            }
            if are_nested(output_dir, clips_dir) {
                return Err(ErrorInfo::new("folders_nested").with("path", config.clips_dir));
            }
        }
        std::fs::create_dir_all(output_dir).map_err(|e| folder_error(&config.output_dir, e))?;
        if !config.clips_dir.is_empty() {
            std::fs::create_dir_all(clips_dir).map_err(|e| folder_error(&config.clips_dir, e))?;
        }

        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        config::save(&self.path, &config).map_err(ErrorInfo::from)?;
        Ok(config)
    }

    fn folders(&self) -> Result<Folders, ErrorInfo> {
        Ok(Folders::new(&self.load()?))
    }
}

/// Folder nagrań i folder na klipy z gwiazdką.
#[derive(Debug, Clone, PartialEq)]
pub struct Folders {
    recordings: PathBuf,
    starred: PathBuf,
}

impl Folders {
    pub fn new(config: &AppConfig) -> Self {
        Self {
            recordings: PathBuf::from(&config.output_dir),
            starred: config.starred_dir(),
        }
    }

    pub fn library(&self) -> Library<'_> {
        Library::with_starred(&self.recordings, &self.starred)
    }

    /// Pozwala frontendowi odtwarzać pliki z obu folderów przez `convertFileSrc`.
    pub fn allow(&self, app: &AppHandle) -> Result<(), ErrorInfo> {
        for folder in [&self.recordings, &self.starred] {
            app.asset_protocol_scope()
                .allow_directory(folder, true)
                .map_err(|e| folder_error(&library::path_text(folder), e))?;
        }
        Ok(())
    }

    fn reveal(&self, path: &Path) -> Result<(), ErrorInfo> {
        let root = if path.starts_with(&self.starred) {
            &self.starred
        } else {
            &self.recordings
        };
        reveal(root, path)
    }
}

/// Czy jeden z folderów leży w drugim albo są tym samym folderem.
fn are_nested(a: &Path, b: &Path) -> bool {
    let normal = |path: &Path| {
        let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        PathBuf::from(library::path_text(&full).to_lowercase())
    };
    let (a, b) = (normal(a), normal(b));
    a.starts_with(&b) || b.starts_with(&a)
}

fn folder_error(path: &str, detail: impl std::fmt::Display) -> ErrorInfo {
    ErrorInfo::new("file_access")
        .with("path", path)
        .with("detail", detail)
}

/// Komunikaty zebrane przy starcie, zanim interfejs zaczął nasłuchiwać zdarzeń.
#[derive(Default)]
pub struct StartupNotices(pub Mutex<Vec<ErrorInfo>>);

/// Każdy komunikat jest zwracany tylko raz.
#[tauri::command]
pub fn take_startup_notices(notices: State<'_, StartupNotices>) -> Vec<ErrorInfo> {
    std::mem::take(&mut *notices.0.lock().unwrap_or_else(PoisonError::into_inner))
}

#[tauri::command(async)]
pub fn get_config(store: State<'_, ConfigStore>) -> Result<AppConfig, ErrorInfo> {
    store.load()
}

#[tauri::command(async)]
pub fn save_config(
    app: AppHandle,
    store: State<'_, ConfigStore>,
    config: AppConfig,
) -> Result<(), ErrorInfo> {
    let previous = store.folders().ok();
    let saved = store.save(config)?;
    tray::set_language(&app, saved.language);
    let folders = Folders::new(&saved);
    if previous.as_ref() != Some(&folders) {
        // Ustawienia są już zapisane, więc nieprzeniesiony klip nie może ich odrzucić.
        for err in library::collect_starred(folders.library()) {
            crate::report_error(&app, err.into());
        }
    }
    folders.allow(&app)
}

#[tauri::command(async)]
pub fn list_audio_devices() -> Result<Vec<String>, ErrorInfo> {
    ffmpeg::list_audio_devices().map_err(ErrorInfo::from)
}

/// Działające enkodery i ten, którego użyje `auto`.
#[tauri::command(async)]
pub fn get_encoders(
    store: State<'_, ConfigStore>,
    encoders: State<'_, Encoders>,
) -> Result<EncoderInfo, ErrorInfo> {
    Ok(encoders.info(&store.load()?))
}

#[tauri::command]
pub async fn check_update() -> Result<UpdateInfo, ErrorInfo> {
    let available = update::find().await?.map(|update| update.version);
    Ok(UpdateInfo { available })
}

/// Pobiera nowszą wersję i zamyka aplikację; instalator uruchomi ją ponownie.
/// Zwraca `false`, gdy nowszej wersji nie ma.
#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    updater: State<'_, Updater>,
    encoders: State<'_, Encoders>,
) -> Result<bool, ErrorInfo> {
    let _busy = updater.begin()?;
    let not_recording = || {
        if encoders.is_recording() {
            Err(ErrorInfo::new("update_recording"))
        } else {
            Ok(())
        }
    };
    not_recording()?;
    let Some(update) = update::find().await? else {
        return Ok(false);
    };
    let dir = std::env::temp_dir().join("lol-clip-recorder-update");
    let installer = update::download(&update, &dir, |percent| {
        let _ = app.emit(UPDATE_PROGRESS, percent);
    })
    .await?;
    // Mecz mógł zacząć się w trakcie pobierania.
    not_recording()?;
    updater.install_on_exit(installer);
    app.exit(0);
    Ok(true)
}

#[tauri::command(async)]
pub fn list_matches(store: State<'_, ConfigStore>) -> Result<Vec<MatchMetadata>, ErrorInfo> {
    library::list_matches(store.folders()?.library()).map_err(ErrorInfo::from)
}

#[tauri::command(async)]
pub fn delete_match(store: State<'_, ConfigStore>, id: String) -> Result<(), ErrorInfo> {
    library::delete_match(store.folders()?.library(), &id).map_err(ErrorInfo::from)
}

/// Zwraca ścieżkę zapisanego klipu.
#[tauri::command(async)]
pub fn export_clip(
    store: State<'_, ConfigStore>,
    id: String,
    start_sec: f64,
    end_sec: f64,
) -> Result<String, ErrorInfo> {
    library::export_clip(store.folders()?.library(), &id, start_sec, end_sec)
        .map(|path| library::path_text(&path))
        .map_err(ErrorInfo::from)
}

/// Zapisuje okno akcji jako plik i zwraca aktualne dane meczu.
#[tauri::command(async)]
pub fn save_replay(
    store: State<'_, ConfigStore>,
    id: String,
    index: usize,
) -> Result<MatchMetadata, ErrorInfo> {
    library::save_replay(store.folders()?.library(), &id, index).map_err(ErrorInfo::from)
}

#[tauri::command(async)]
pub fn list_clips(store: State<'_, ConfigStore>) -> Result<Vec<ClipInfo>, ErrorInfo> {
    library::list_clips(store.folders()?.library()).map_err(ErrorInfo::from)
}

#[tauri::command(async)]
pub fn delete_clip(
    store: State<'_, ConfigStore>,
    id: String,
    file: String,
) -> Result<(), ErrorInfo> {
    library::delete_clip(store.folders()?.library(), &id, &file).map_err(ErrorInfo::from)
}

#[tauri::command(async)]
pub fn reveal_match(store: State<'_, ConfigStore>, id: String) -> Result<(), ErrorInfo> {
    let folders = store.folders()?;
    folders.reveal(&library::match_file(folders.library(), &id)?)
}

#[tauri::command(async)]
pub fn reveal_replay(
    store: State<'_, ConfigStore>,
    id: String,
    index: usize,
) -> Result<(), ErrorInfo> {
    let folders = store.folders()?;
    folders.reveal(&library::replay_file(folders.library(), &id, index)?)
}

#[tauri::command(async)]
pub fn reveal_clip(
    store: State<'_, ConfigStore>,
    id: String,
    file: String,
) -> Result<(), ErrorInfo> {
    let folders = store.folders()?;
    folders.reveal(&library::clip_file(folders.library(), &id, &file)?)
}

/// Otwiera Eksplorator z zaznaczonym plikiem.
///
/// Używa funkcji systemu, bo `explorer.exe /select` czasem otwierał folder bez zaznaczenia.
fn reveal(root: &Path, path: &Path) -> Result<(), ErrorInfo> {
    let path = path_for_explorer(root, path)?;
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` kończy się zerem, a lista zwrócona przez system jest zwalniana raz.
    // COM jest zamykany tylko po udanym otwarciu w tym samym wątku.
    let result = unsafe {
        let com = CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let item = ILCreateFromPathW(wide.as_ptr());
        let result = if item.is_null() {
            ERROR_FILE_NOT_FOUND as i32
        } else {
            let result = SHOpenFolderAndSelectItems(item, 0, ptr::null(), 0);
            ILFree(item);
            result
        };
        if com >= 0 {
            CoUninitialize();
        }
        result
    };
    if result == 0 {
        Ok(())
    } else {
        Err(folder_error(&path, io::Error::from_raw_os_error(result)))
    }
}

/// Pełna ścieżka bez przedrostka `\\?\`. Plik musi istnieć i leżeć w folderze nagrań.
fn path_for_explorer(root: &Path, path: &Path) -> Result<String, ErrorInfo> {
    let full = |path: &Path| {
        path.canonicalize()
            .map_err(|e| folder_error(&library::path_text(path), e))
    };
    let (root, path) = (full(root)?, full(path)?);
    if !path.starts_with(&root) {
        return Err(ErrorInfo::new("file_not_found").with("file", path.display()));
    }
    let text = library::path_text(&path);
    Ok(match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => text.trim_start_matches(r"\\?\").to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::{tempdir, TempDir};

    fn store(dir: &TempDir) -> ConfigStore {
        ConfigStore::new(dir.path().join("config.json"), dir.path().join("LoLClips"))
    }

    #[test]
    fn saved_config_is_loaded_back() {
        let dir = tempdir().unwrap();
        let store = store(&dir);
        let mut config = store.load().unwrap();
        config.fps = 30;
        config.output_dir = library::path_text(&dir.path().join("inny folder"));

        store.save(config.clone()).unwrap();

        assert_eq!(store.load().unwrap(), config);
        assert!(Path::new(&config.output_dir).is_dir());
    }

    #[test]
    fn empty_folder_means_default_one() {
        let dir = tempdir().unwrap();
        let saved = store(&dir).save(AppConfig::default()).unwrap();
        assert_eq!(Path::new(&saved.output_dir), dir.path().join("LoLClips"));
    }

    #[test]
    fn clips_folder_must_be_separate_from_recordings() {
        let dir = tempdir().unwrap();
        let store = store(&dir);
        let mut config = store.load().unwrap();
        let recordings = dir.path().join("LoLClips");
        let upper = library::path_text(&recordings).to_uppercase();
        for (clips_dir, code) in [
            (upper, "folders_nested"),
            (
                library::path_text(&recordings.join(r"a\..\klipy")),
                "folders_nested",
            ),
            (library::path_text(dir.path()), "folders_nested"),
            ("klipy".to_string(), "folder_not_absolute"),
        ] {
            config.clips_dir = clips_dir;
            assert_eq!(store.save(config.clone()).unwrap_err().code, code);
        }

        let separate = dir.path().join("LoLClips 2");
        config.clips_dir = library::path_text(&separate);
        store.save(config).unwrap();
        assert!(separate.is_dir());
        assert_eq!(store.folders().unwrap().starred, separate);
    }

    #[test]
    fn unusable_settings_do_not_replace_the_file() {
        let dir = tempdir().unwrap();
        let store = store(&dir);
        let good = store.load().unwrap();
        let mut bad = [(); 5].map(|()| good.clone());
        bad[0].fps = 0;
        bad[1].resolution = "duża".to_string();
        bad[2].output_dir = "wzgledny".to_string();
        bad[3].replay_hotkey = "Enter".to_string();
        bad[4].replay_seconds = 600;
        for config in bad {
            assert!(store.save(config).is_err());
        }
        assert_eq!(store.load().unwrap(), good);
    }

    #[test]
    fn explorer_gets_plain_path_inside_recordings_only() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("Żółte nagrania, 2026");
        fs::create_dir(&root).unwrap();
        let file = root.join("01 00m31s Smierc, Asysta.mp4");
        fs::write(&file, "").unwrap();
        fs::write(dir.path().join("inny.mp4"), "").unwrap();

        let shown = path_for_explorer(&root, &file).unwrap();
        assert!(!shown.contains(r"\\?\"), "{shown}");
        assert!(
            shown.ends_with("\\Żółte nagrania, 2026\\01 00m31s Smierc, Asysta.mp4"),
            "{shown}"
        );
        for outside in ["../inny.mp4", "brak.mp4"] {
            assert!(path_for_explorer(&root, &root.join(outside)).is_err());
        }
    }

    #[test]
    fn damaged_config_is_reported_and_can_be_replaced() {
        let dir = tempdir().unwrap();
        let store = store(&dir);
        fs::write(dir.path().join("config.json"), "{").unwrap();
        assert_eq!(store.load().unwrap_err().code, "config_damaged");

        store.save(AppConfig::default()).unwrap();
        assert!(store.load().is_ok());
    }
}
