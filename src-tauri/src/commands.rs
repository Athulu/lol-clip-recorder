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
use crate::library;
use crate::models::{AppConfig, ClipInfo, MatchMetadata, CONFIG_VERSION};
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
        std::fs::create_dir_all(output_dir).map_err(|e| folder_error(&config.output_dir, e))?;

        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        config::save(&self.path, &config).map_err(ErrorInfo::from)?;
        Ok(config)
    }

    fn output_dir(&self) -> Result<PathBuf, ErrorInfo> {
        Ok(PathBuf::from(self.load()?.output_dir))
    }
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

/// Pozwala frontendowi odtwarzać pliki z folderu nagrań przez `convertFileSrc`.
pub fn allow_recordings(app: &AppHandle, output_dir: &str) -> Result<(), ErrorInfo> {
    app.asset_protocol_scope()
        .allow_directory(output_dir, true)
        .map_err(|e| folder_error(output_dir, e))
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
    let saved = store.save(config)?;
    allow_recordings(&app, &saved.output_dir)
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
    library::list_matches(&store.output_dir()?).map_err(ErrorInfo::from)
}

#[tauri::command(async)]
pub fn delete_match(store: State<'_, ConfigStore>, id: String) -> Result<(), ErrorInfo> {
    library::delete_match(&store.output_dir()?, &id).map_err(ErrorInfo::from)
}

/// Zwraca ścieżkę zapisanego klipu.
#[tauri::command(async)]
pub fn export_clip(
    store: State<'_, ConfigStore>,
    id: String,
    start_sec: f64,
    end_sec: f64,
) -> Result<String, ErrorInfo> {
    library::export_clip(&store.output_dir()?, &id, start_sec, end_sec)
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
    library::save_replay(&store.output_dir()?, &id, index).map_err(ErrorInfo::from)
}

#[tauri::command(async)]
pub fn list_clips(store: State<'_, ConfigStore>) -> Result<Vec<ClipInfo>, ErrorInfo> {
    library::list_clips(&store.output_dir()?).map_err(ErrorInfo::from)
}

#[tauri::command(async)]
pub fn delete_clip(
    store: State<'_, ConfigStore>,
    id: String,
    file: String,
) -> Result<(), ErrorInfo> {
    library::delete_clip(&store.output_dir()?, &id, &file).map_err(ErrorInfo::from)
}

#[tauri::command(async)]
pub fn reveal_match(store: State<'_, ConfigStore>, id: String) -> Result<(), ErrorInfo> {
    let root = store.output_dir()?;
    reveal(&root, &library::match_file(&root, &id)?)
}

#[tauri::command(async)]
pub fn reveal_replay(
    store: State<'_, ConfigStore>,
    id: String,
    index: usize,
) -> Result<(), ErrorInfo> {
    let root = store.output_dir()?;
    reveal(&root, &library::replay_file(&root, &id, index)?)
}

#[tauri::command(async)]
pub fn reveal_clip(
    store: State<'_, ConfigStore>,
    id: String,
    file: String,
) -> Result<(), ErrorInfo> {
    let root = store.output_dir()?;
    reveal(&root, &library::clip_file(&root, &id, &file)?)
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
