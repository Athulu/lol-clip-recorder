//! Komendy wywoływane z frontendu. Błędy są gotowymi komunikatami dla użytkownika.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager, State};

use crate::config;
use crate::ffmpeg;
use crate::library;
use crate::models::{AppConfig, MatchMetadata};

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

    pub fn load(&self) -> Result<AppConfig, String> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        config::load_or_create(&self.path, &self.default_output_dir).map_err(|e| e.to_string())
    }

    /// Odrzuca ustawienia, z którymi nagrywanie by nie ruszyło, i tworzy folder nagrań.
    /// Pusty `output_dir` oznacza folder domyślny.
    pub fn save(&self, mut config: AppConfig) -> Result<AppConfig, String> {
        if config.output_dir.trim().is_empty() {
            config.output_dir = library::path_text(&self.default_output_dir);
        }
        let output_dir = Path::new(&config.output_dir);
        if !output_dir.is_absolute() {
            return Err(format!(
                "Folder nagrań musi być pełną ścieżką: {}",
                config.output_dir
            ));
        }
        ffmpeg::build_record_args(&config, output_dir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(output_dir)
            .map_err(|e| format!("Nie można utworzyć folderu {}: {e}", config.output_dir))?;

        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        config::save(&self.path, &config).map_err(|e| e.to_string())?;
        Ok(config)
    }

    fn output_dir(&self) -> Result<PathBuf, String> {
        Ok(PathBuf::from(self.load()?.output_dir))
    }
}

/// Pozwala frontendowi odtwarzać pliki z folderu nagrań przez `convertFileSrc`.
/// Podfoldery, w tym klipy, pozostają niedostępne.
pub fn allow_recordings(app: &AppHandle, output_dir: &str) -> Result<(), String> {
    app.asset_protocol_scope()
        .allow_directory(output_dir, false)
        .map_err(|e| format!("Nie można udostępnić folderu {output_dir}: {e}"))
}

#[tauri::command(async)]
pub fn get_config(store: State<'_, ConfigStore>) -> Result<AppConfig, String> {
    store.load()
}

#[tauri::command(async)]
pub fn save_config(
    app: AppHandle,
    store: State<'_, ConfigStore>,
    config: AppConfig,
) -> Result<(), String> {
    let saved = store.save(config)?;
    allow_recordings(&app, &saved.output_dir)
}

#[tauri::command(async)]
pub fn list_audio_devices() -> Result<Vec<String>, String> {
    ffmpeg::list_audio_devices().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn list_matches(store: State<'_, ConfigStore>) -> Result<Vec<MatchMetadata>, String> {
    library::list_matches(&store.output_dir()?).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn delete_match(store: State<'_, ConfigStore>, id: String) -> Result<(), String> {
    library::delete_match(&store.output_dir()?, &id).map_err(|e| e.to_string())
}

/// Zwraca ścieżkę zapisanego klipu.
#[tauri::command(async)]
pub fn export_clip(
    store: State<'_, ConfigStore>,
    id: String,
    start_sec: f64,
    end_sec: f64,
) -> Result<String, String> {
    library::export_clip(&store.output_dir()?, &id, start_sec, end_sec)
        .map(|path| library::path_text(&path))
        .map_err(|e| e.to_string())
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
        let mut bad = [good.clone(), good.clone(), good.clone()];
        bad[0].fps = 0;
        bad[1].resolution = "duża".to_string();
        bad[2].output_dir = "wzgledny".to_string();
        for config in bad {
            assert!(store.save(config).is_err());
        }
        assert_eq!(store.load().unwrap(), good);
    }

    #[test]
    fn damaged_config_is_reported_and_can_be_replaced() {
        let dir = tempdir().unwrap();
        let store = store(&dir);
        fs::write(dir.path().join("config.json"), "{").unwrap();
        assert!(store.load().unwrap_err().contains("uszkodzony"));

        store.save(AppConfig::default()).unwrap();
        assert!(store.load().is_ok());
    }
}
