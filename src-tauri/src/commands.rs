//! Komendy wywoływane z frontendu. Błędy są kodami, które tłumaczy interfejs.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager, State};

use crate::config;
use crate::error::ErrorInfo;
use crate::ffmpeg;
use crate::hotkey;
use crate::library;
use crate::models::{AppConfig, ClipInfo, MatchMetadata};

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
        if config.output_dir.trim().is_empty() {
            config.output_dir = library::path_text(&self.default_output_dir);
        }
        let output_dir = Path::new(&config.output_dir);
        if !output_dir.is_absolute() {
            return Err(ErrorInfo::new("folder_not_absolute").with("path", config.output_dir));
        }
        ffmpeg::build_record_args(&config, output_dir).map_err(ErrorInfo::from)?;
        if hotkey::parse_key(&config.replay_hotkey).is_none() {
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
fn reveal(root: &Path, path: &Path) -> Result<(), ErrorInfo> {
    let argument = explorer_argument(root, path)?;
    // Eksplorator zwraca błędny kod wyjścia także po udanym otwarciu, więc nie jest sprawdzany.
    Command::new("explorer.exe")
        .raw_arg(argument)
        .spawn()
        .map(drop)
        .map_err(|e| folder_error("explorer.exe", e))
}

/// Cudzysłów obejmuje samą ścieżkę: `/select,"C:\a, b.mp4"`. Zwykłe cytowanie argumentów
/// objęłoby całość, a wtedy Eksplorator otwiera folder domyślny.
fn explorer_argument(root: &Path, path: &Path) -> Result<String, ErrorInfo> {
    let full = |path: &Path| {
        path.canonicalize()
            .map_err(|e| folder_error(&library::path_text(path), e))
    };
    let (root, path) = (full(root)?, full(path)?);
    if !path.starts_with(&root) {
        return Err(ErrorInfo::new("file_not_found").with("file", path.display()));
    }
    let text = library::path_text(&path);
    // Eksplorator nie obsługuje ścieżek w postaci `\\\\?\`.
    let text = match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => text.trim_start_matches(r"\\?\").to_string(),
    };
    Ok(format!("/select,\"{text}\""))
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
    fn explorer_gets_quoted_path_inside_recordings_only() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("Żółte nagrania, 2026");
        fs::create_dir(&root).unwrap();
        let file = root.join("01 00m31s Smierc, Asysta.mp4");
        fs::write(&file, "").unwrap();
        fs::write(dir.path().join("inny.mp4"), "").unwrap();

        let argument = explorer_argument(&root, &file).unwrap();
        assert!(argument.starts_with("/select,\""), "{argument}");
        assert!(!argument.contains(r"\\?\"), "{argument}");
        assert!(
            argument.ends_with("\\Żółte nagrania, 2026\\01 00m31s Smierc, Asysta.mp4\""),
            "{argument}"
        );
        for outside in ["../inny.mp4", "brak.mp4"] {
            assert!(explorer_argument(&root, &root.join(outside)).is_err());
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
