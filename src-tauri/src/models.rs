//! Modele danych wspólne dla backendu i frontendu (odpowiedniki w `src/types.ts`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Od wersji 1 domyślnym skrótem powtórki jest `Ctrl+F3` zamiast `F3`, a od wersji 2
/// domyślnym enkoderem `auto` zamiast `h264_nvenc`.
pub const CONFIG_VERSION: u32 = 2;

/// Ustawienia aplikacji. Pola nieobecne w pliku przyjmują wartości domyślne.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Wersja układu pliku; `0` oznacza plik sprzed tego pola.
    #[serde(default = "u32::default")]
    pub version: u32,
    pub resolution: String,
    pub fps: u32,
    /// `auto` albo jeden z `ffmpeg::SUPPORTED_ENCODERS`.
    pub encoder: String,
    pub audio_system: bool,
    pub audio_mic: bool,
    pub mic_device: String,
    /// Puste w `Default`; właściwy folder uzupełnia `config::load_or_create`.
    pub output_dir: String,
    /// Folder na klipy z gwiazdką. Pusty oznacza folder obok `output_dir`.
    pub clips_dir: String,
    pub seconds_before: u64,
    pub seconds_after: u64,
    pub merge_window: u64,
    pub track_ultimates: bool,
    /// Pliki sprzed tego pola zostają przy polskim, choć nowa instalacja zaczyna od angielskiego.
    #[serde(default = "Language::default")]
    pub language: Language,
    /// W plikach sprzed tego pola zostaje pełne nagranie, aby nic nie zaczęło znikać samo.
    #[serde(default = "RecordingMode::default")]
    pub recording_mode: RecordingMode,
    /// Akcje, dla których tryb „Tylko akcje” zostawia powtórkę.
    pub keep_events: Vec<EventType>,
    /// Skrót, np. `Ctrl+F3` lub `F8`, zapisujący ostatnie `replay_seconds` sekund.
    pub replay_hotkey: String,
    pub replay_seconds: u64,
    pub quality: Quality,
}

/// Docelowy rozmiar nagrania; bitrate wylicza `ffmpeg::build_record_args`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    High,
    #[default]
    Balanced,
    Small,
}

/// Język interfejsu. Nazwy plików i folderów od niego nie zależą.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "pl")]
    Polish,
    #[serde(rename = "en")]
    English,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            resolution: "1920x1080".to_string(),
            fps: 60,
            encoder: "auto".to_string(),
            audio_system: true,
            audio_mic: true,
            mic_device: "default".to_string(),
            output_dir: String::new(),
            clips_dir: String::new(),
            seconds_before: 15,
            seconds_after: 10,
            merge_window: 10,
            track_ultimates: true,
            language: Language::English,
            recording_mode: RecordingMode::Actions,
            keep_events: EventType::ALL.to_vec(),
            replay_hotkey: "Ctrl+F3".to_string(),
            replay_seconds: 15,
            quality: Quality::Balanced,
        }
    }
}

impl AppConfig {
    /// Folder na klipy z gwiazdką. Domyślny leży obok folderu nagrań, a nie w nim, aby
    /// usunięcie całej zawartości folderu nagrań go nie objęło.
    pub fn starred_dir(&self) -> PathBuf {
        if !self.clips_dir.trim().is_empty() {
            return PathBuf::from(&self.clips_dir);
        }
        let recordings = Path::new(&self.output_dir);
        match (recordings.parent(), recordings.file_name()) {
            (Some(parent), Some(name)) => {
                parent.join(format!("{} - moje klipy", name.to_string_lossy()))
            }
            // Cały dysk nie ma folderu obok.
            _ => recordings.join("Moje klipy"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventType {
    ChampionKill,
    Assist,
    Death,
    DragonKill,
    ElderKill,
    BaronKill,
    TurretKilled,
    UltimateUsed,
}

impl EventType {
    pub const ALL: [Self; 8] = [
        Self::ChampionKill,
        Self::Assist,
        Self::Death,
        Self::DragonKill,
        Self::ElderKill,
        Self::BaronKill,
        Self::TurretKilled,
        Self::UltimateUsed,
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameEvent {
    pub id: u64,
    pub time_sec: f64,
    pub event_type: EventType,
    #[serde(default)]
    pub stolen: bool,
    pub label: String,
}

/// Co zostaje na dysku po meczu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordingMode {
    #[default]
    Full,
    /// Tylko powtórki wycięte z okien akcji, bez pełnego nagrania.
    Actions,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowKind {
    #[default]
    Auto,
    /// Powtórka zapisana klawiszem w trakcie meczu.
    Manual,
}

/// Ciągłe okno akcji obejmujące jedno lub więcej bliskich zdarzeń.
///
/// Czasy liczą się od początku nagrania meczu, także w trybie „Tylko akcje”. Plik powtórki
/// zaczyna się na pełnej sekundzie, czyli `start_sec` zaokrąglonym w dół.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClipWindow {
    pub start_sec: f64,
    pub end_sec: f64,
    pub events: Vec<GameEvent>,
    #[serde(default)]
    pub kind: WindowKind,
    /// Nazwa pliku w folderze `powtorki`.
    #[serde(default)]
    pub file: Option<String>,
    /// Pełna ścieżka istniejącego pliku, wyliczana przy odczycie i niezapisywana.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Klip wycięty ręcznie albo powtórka zapisana klawiszem.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClipInfo {
    /// Mecz, z którego pochodzi klip.
    pub id: String,
    pub file: String,
    pub path: String,
    pub thumbnail_path: Option<String>,
    pub champion: String,
    pub created_at: String,
    pub hotkey: bool,
    /// Fragment meczu; brak, gdy nazwa pliku została zmieniona ręcznie.
    pub start_sec: Option<f64>,
    pub end_sec: Option<f64>,
}

/// Zawartość pliku `dane\mecz.json`, a w starym układzie `match_<id>.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MatchMetadata {
    pub id: String,
    pub video_path: String,
    pub thumbnail_path: Option<String>,
    pub champion: String,
    pub kda: String,
    pub duration_sec: f64,
    pub created_at: String,
    pub events: Vec<GameEvent>,
    pub clip_windows: Vec<ClipWindow>,
    /// Mecz usunięty z historii; dane zostały dla ręcznie wyciętych klipów.
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub recording_mode: RecordingMode,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;
    use serde_json::json;
    use std::fmt::Debug;

    fn assert_round_trip<T>(value: &T)
    where
        T: Serialize + DeserializeOwned + PartialEq + Debug,
    {
        let text = serde_json::to_string(value).unwrap();
        assert_eq!(&serde_json::from_str::<T>(&text).unwrap(), value);
    }

    fn baron_steal() -> GameEvent {
        GameEvent {
            id: 7,
            time_sec: 1520.25,
            event_type: EventType::BaronKill,
            stolen: true,
            label: "Steal Barona!".to_string(),
        }
    }

    fn window() -> ClipWindow {
        ClipWindow {
            start_sec: 1505.25,
            end_sec: 1530.25,
            events: vec![baron_steal()],
            kind: WindowKind::Manual,
            file: Some("F3 25m30s.mp4".to_string()),
            path: None,
        }
    }

    #[test]
    fn app_config_round_trip() {
        assert_round_trip(&AppConfig {
            version: 1,
            resolution: "2560x1440".to_string(),
            fps: 30,
            encoder: "h264_amf".to_string(),
            audio_system: false,
            audio_mic: false,
            mic_device: "Mikrofon (USB)".to_string(),
            output_dir: r"D:\Klipy\Żółć".to_string(),
            clips_dir: r"E:\Najlepsze".to_string(),
            seconds_before: 20,
            seconds_after: 5,
            merge_window: 3,
            track_ultimates: false,
            language: Language::English,
            recording_mode: RecordingMode::Actions,
            keep_events: vec![EventType::BaronKill],
            replay_hotkey: "F8".to_string(),
            replay_seconds: 30,
            quality: Quality::Small,
        });
    }

    #[test]
    fn app_config_defaults_match_spec() {
        assert_eq!(
            serde_json::to_value(AppConfig::default()).unwrap(),
            json!({
                "version": 2,
                "resolution": "1920x1080",
                "fps": 60,
                "encoder": "auto",
                "audio_system": true,
                "audio_mic": true,
                "mic_device": "default",
                "output_dir": "",
                "clips_dir": "",
                "seconds_before": 15,
                "seconds_after": 10,
                "merge_window": 10,
                "track_ultimates": true,
                "language": "en",
                "recording_mode": "actions",
                "keep_events": [
                    "ChampionKill", "Assist", "Death", "DragonKill",
                    "ElderKill", "BaronKill", "TurretKilled", "UltimateUsed"
                ],
                "replay_hotkey": "Ctrl+F3",
                "replay_seconds": 15,
                "quality": "balanced"
            })
        );
    }

    #[test]
    fn starred_clips_go_next_to_recordings_by_default() {
        let starred = |output_dir: &str, clips_dir: &str| {
            let config = AppConfig {
                output_dir: output_dir.to_string(),
                clips_dir: clips_dir.to_string(),
                ..AppConfig::default()
            };
            config.starred_dir()
        };
        for folder in [r"D:\Filmy\LoLClips", r"D:\Filmy\LoLClips\"] {
            let expected = Path::new(r"D:\Filmy\LoLClips - moje klipy");
            assert_eq!(starred(folder, " "), expected);
        }
        assert_eq!(starred(r"D:\", ""), Path::new(r"D:\Moje klipy"));
        assert_eq!(starred(r"D:\Filmy", r"E:\Klipy"), Path::new(r"E:\Klipy"));
    }

    #[test]
    fn game_event_round_trip() {
        assert_round_trip(&baron_steal());
    }

    #[test]
    fn game_event_stolen_defaults_to_false() {
        let event: GameEvent = serde_json::from_value(json!({
            "id": 1, "time_sec": 12.5, "event_type": "ChampionKill", "label": "Kill"
        }))
        .unwrap();
        assert!(!event.stolen);
    }

    #[test]
    fn event_types_use_names_from_spec() {
        let cases = [
            (EventType::ChampionKill, "ChampionKill"),
            (EventType::Assist, "Assist"),
            (EventType::Death, "Death"),
            (EventType::DragonKill, "DragonKill"),
            (EventType::ElderKill, "ElderKill"),
            (EventType::BaronKill, "BaronKill"),
            (EventType::TurretKilled, "TurretKilled"),
            (EventType::UltimateUsed, "UltimateUsed"),
        ];
        for (event_type, name) in cases {
            assert_eq!(serde_json::to_value(event_type).unwrap(), json!(name));
            assert_round_trip(&event_type);
        }
    }

    #[test]
    fn unknown_event_type_is_rejected() {
        assert!(serde_json::from_value::<EventType>(json!("MinionKill")).is_err());
    }

    #[test]
    fn clip_window_round_trip() {
        assert_round_trip(&window());
    }

    #[test]
    fn match_metadata_round_trip() {
        let mut metadata = MatchMetadata {
            id: "1734600000".to_string(),
            video_path: r"C:\Videos\LoLClips\match_1734600000.mkv".to_string(),
            thumbnail_path: Some(r"C:\Videos\LoLClips\match_1734600000.jpg".to_string()),
            champion: "Ahri".to_string(),
            kda: "7/2/9".to_string(),
            duration_sec: 1834.5,
            created_at: "2026-12-19T12:00:00Z".to_string(),
            events: vec![baron_steal()],
            clip_windows: vec![window()],
            deleted: false,
            recording_mode: RecordingMode::Actions,
        };
        assert_round_trip(&metadata);

        metadata.thumbnail_path = None;
        assert_round_trip(&metadata);
    }
}
