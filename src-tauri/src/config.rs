//! Odczyt i zapis pliku `config.json`.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::models::{AppConfig, CONFIG_VERSION};

#[derive(Debug)]
pub enum ConfigError {
    Read {
        path: PathBuf,
        source: io::Error,
    },
    Write {
        path: PathBuf,
        source: io::Error,
    },
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    Serialize(serde_json::Error),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => {
                write!(
                    f,
                    "Nie można odczytać konfiguracji {}: {source}",
                    path.display()
                )
            }
            Self::Write { path, source } => {
                write!(
                    f,
                    "Nie można zapisać konfiguracji {}: {source}",
                    path.display()
                )
            }
            Self::Parse { path, source } => write!(
                f,
                "Plik konfiguracji {} jest uszkodzony (niepoprawny JSON): {source}",
                path.display()
            ),
            Self::Serialize(source) => {
                write!(f, "Nie można przygotować konfiguracji do zapisu: {source}")
            }
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read { source, .. } | Self::Write { source, .. } => Some(source),
            Self::Parse { source, .. } | Self::Serialize(source) => Some(source),
        }
    }
}

/// Wczytuje konfigurację, a gdy pliku nie ma, tworzy go z wartościami domyślnymi.
///
/// `default_output_dir` trafia do `output_dir`, gdy plik go nie określa.
/// Uszkodzony plik zwraca błąd i pozostaje nietknięty.
pub fn load_or_create(path: &Path, default_output_dir: &Path) -> Result<AppConfig, ConfigError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(source) => {
            return Err(ConfigError::Read {
                path: path.to_path_buf(),
                source,
            })
        }
    };

    let mut config = match &text {
        Some(text) => serde_json::from_str(text).map_err(|source| ConfigError::Parse {
            path: path.to_path_buf(),
            source,
        })?,
        None => AppConfig::default(),
    };
    if config.output_dir.is_empty() {
        config.output_dir = default_output_dir.to_string_lossy().into_owned();
    }
    let outdated = config.version < CONFIG_VERSION;
    if outdated {
        // Dawny domyślny klawisz. Wybrany ponownie po tej zmianie już zostaje.
        if config.version < 1 && config.replay_hotkey == "F3" {
            config.replay_hotkey = AppConfig::default().replay_hotkey;
        }
        // Dawny domyślny enkoder, który bez karty NVIDIA nie działał.
        if config.version < 2 && config.encoder == "h264_nvenc" {
            config.encoder = AppConfig::default().encoder;
        }
        config.version = CONFIG_VERSION;
    }
    if text.is_none() || outdated {
        save(path, &config)?;
    }
    Ok(config)
}

/// Zapisuje konfigurację przez plik tymczasowy, aby przerwany zapis nie uszkodził poprzedniej.
pub fn save(path: &Path, config: &AppConfig) -> Result<(), ConfigError> {
    let json = serde_json::to_string_pretty(config).map_err(ConfigError::Serialize)?;
    write_atomically(path, &json).map_err(|source| ConfigError::Write {
        path: path.to_path_buf(),
        source,
    })
}

pub(crate) fn write_atomically(path: &Path, contents: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp_path = path.with_extension("json.tmp");
    fs::write(&temp_path, contents)?;
    fs::rename(&temp_path, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Language, RecordingMode};
    use tempfile::tempdir;

    const OUTPUT_DIR: &str = "Videos/LoLClips";

    fn load(path: &Path) -> Result<AppConfig, ConfigError> {
        load_or_create(path, Path::new(OUTPUT_DIR))
    }

    #[test]
    fn missing_file_is_created_with_defaults() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("nested").join("config.json");

        let config = load(&path).unwrap();

        assert_eq!(config.seconds_before, 15);
        assert_eq!(config.seconds_after, 10);
        assert_eq!(config.merge_window, 10);
        assert!(config.track_ultimates);
        assert_eq!(config.output_dir, OUTPUT_DIR);

        let on_disk: AppConfig = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(on_disk, config);
    }

    #[test]
    fn save_overwrites_and_loads_back() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut config = load(&path).unwrap();
        config.fps = 30;
        config.output_dir = "D:/Klipy".to_string();

        save(&path, &config).unwrap();

        assert_eq!(load(&path).unwrap(), config);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn corrupted_json_returns_readable_error_and_keeps_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, "{ \"fps\": 60, ").unwrap();

        let err = load(&path).unwrap_err();

        assert!(matches!(err, ConfigError::Parse { .. }));
        let message = err.to_string();
        assert!(message.contains("uszkodzony"), "{message}");
        assert!(message.contains("config.json"), "{message}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ \"fps\": 60, ");
    }

    #[test]
    fn missing_fields_use_defaults_but_keep_old_language_and_mode() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{ "fps": 30 }"#).unwrap();

        let config = load(&path).unwrap();

        let expected = AppConfig {
            fps: 30,
            output_dir: OUTPUT_DIR.to_string(),
            language: Language::Polish,
            recording_mode: RecordingMode::Full,
            ..AppConfig::default()
        };
        assert_eq!(config, expected);
    }

    #[test]
    fn old_default_hotkey_is_replaced_once() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.json");
        for (text, expected) in [
            (r#"{ "replay_hotkey": "F3" }"#, "Ctrl+F3"),
            (r#"{ "replay_hotkey": "F8" }"#, "F8"),
            (r#"{ "version": 1, "replay_hotkey": "F3" }"#, "F3"),
        ] {
            fs::write(&path, text).unwrap();
            assert_eq!(load(&path).unwrap().replay_hotkey, expected);
            assert_eq!(load(&path).unwrap().replay_hotkey, expected);
        }
    }

    #[test]
    fn old_default_encoder_becomes_automatic_once() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.json");
        for (text, expected) in [
            (r#"{ "version": 1, "encoder": "h264_nvenc" }"#, "auto"),
            (r#"{ "version": 1, "encoder": "h264_amf" }"#, "h264_amf"),
            (r#"{ "version": 2, "encoder": "h264_nvenc" }"#, "h264_nvenc"),
        ] {
            fs::write(&path, text).unwrap();
            assert_eq!(load(&path).unwrap().encoder, expected);
            assert_eq!(load(&path).unwrap().encoder, expected);
        }
    }

    #[test]
    fn unreadable_path_returns_read_error() {
        let dir = tempdir().unwrap();
        assert!(matches!(
            load(dir.path()).unwrap_err(),
            ConfigError::Read { .. }
        ));
    }
}
