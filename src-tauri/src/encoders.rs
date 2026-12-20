//! Dobór metody nagrywania do komputera: krótkie próby w tle i zapamiętany wynik.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

use crate::config;
use crate::ffmpeg::{self, Capture, Method, Trial, AUTO_ENCODER, SUPPORTED_ENCODERS};
use crate::models::AppConfig;

/// Ponowna próba po przerwaniu przez mecz albo przy wyłączonym ekranie.
const FIRST_RETRY: Duration = Duration::from_secs(60);
const LONGEST_RETRY: Duration = Duration::from_secs(30 * 60);

/// Wybór automatyczny przy nagrywaniu bez RAM. Układy zintegrowane są pierwsze, aby karta
/// NVIDIA została dla gry. Tylko H.264, bo odtworzy go każdy program.
const DIRECT_ORDER: [&str; 3] = ["h264_amf", "h264_qsv", "h264_nvenc"];
/// Wybór automatyczny przez RAM, od najlepszego obrazu.
const RAM_ORDER: [&str; 3] = ["h264_nvenc", "h264_qsv", "h264_amf"];

/// Co działa na tym komputerze.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Report {
    /// Karty, sterowniki i wersja aplikacji, których dotyczy wynik.
    computer: BTreeMap<String, String>,
    encoders: Vec<String>,
    direct: Vec<Capture>,
    /// `false`, dopóki nie udało się sprawdzić nagrywania bez RAM.
    complete: bool,
}

impl Report {
    /// Metody od najlepszej. Kolejne są zapasowe na wypadek, gdyby poprzednia nie ruszyła.
    fn methods(&self, config: &AppConfig, screen: Option<(u32, u32)>) -> Vec<Method> {
        let direct = |encoder: &str| {
            let capture = Capture::direct_for(encoder).iter().find(|capture| {
                self.direct.contains(capture) && capture.supports(config, screen)
            })?;
            Some(method(encoder, *capture))
        };
        if config.encoder != AUTO_ENCODER {
            let ram = method(&config.encoder, Capture::Ram);
            return direct(&config.encoder).into_iter().chain([ram]).collect();
        }
        // Bez wyniku prób trzeba spróbować wszystkich.
        let known = |encoder: &&str| -> bool {
            self.encoders.is_empty() || self.encoders.iter().any(|name| name == encoder)
        };
        DIRECT_ORDER
            .into_iter()
            .filter(known)
            .find_map(direct)
            .into_iter()
            .chain(
                RAM_ORDER
                    .into_iter()
                    .filter(known)
                    .map(|encoder| method(encoder, Capture::Ram)),
            )
            .collect()
    }
}

fn method(encoder: &str, capture: Capture) -> Method {
    Method {
        encoder: encoder.to_string(),
        capture,
    }
}

/// Wynik prób dla ustawień.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct EncoderInfo {
    /// Działające enkodery; puste, dopóki trwa sprawdzanie.
    pub available: Vec<String>,
    /// Enkoder, którego użyje `auto`.
    pub automatic: Option<String>,
}

/// Wspólny stan prób i nagrywania.
#[derive(Clone)]
pub struct Encoders(Arc<Shared>);

struct Shared {
    path: PathBuf,
    report: Mutex<Report>,
    recordings: AtomicUsize,
}

/// Wstrzymuje próby, dopóki istnieje.
pub struct RecordingGuard(Arc<Shared>);

impl Drop for RecordingGuard {
    fn drop(&mut self) {
        self.0.recordings.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Encoders {
    /// Wczytuje poprzedni wynik, jeśli dotyczy tych samych kart i sterowników.
    pub fn new(path: PathBuf) -> Self {
        let computer = describe_computer();
        let report = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Report>(&text).ok())
            .filter(|report| report.computer == computer)
            .unwrap_or_else(|| Report {
                computer,
                ..Report::default()
            });
        Self(Arc::new(Shared {
            path,
            report: Mutex::new(report),
            recordings: AtomicUsize::new(0),
        }))
    }

    pub fn recording(&self) -> RecordingGuard {
        self.0.recordings.fetch_add(1, Ordering::SeqCst);
        RecordingGuard(Arc::clone(&self.0))
    }

    pub fn is_recording(&self) -> bool {
        self.0.recordings.load(Ordering::SeqCst) > 0
    }

    pub fn methods(&self, config: &AppConfig) -> Vec<Method> {
        self.report().methods(config, screen_size())
    }

    pub fn info(&self, config: &AppConfig) -> EncoderInfo {
        let report = self.report().clone();
        if report.encoders.is_empty() {
            return EncoderInfo::default();
        }
        let automatic = AppConfig {
            encoder: AUTO_ENCODER.to_string(),
            ..config.clone()
        };
        EncoderInfo {
            automatic: report
                .methods(&automatic, screen_size())
                .into_iter()
                .next()
                .map(|method| method.encoder),
            available: report.encoders,
        }
    }

    /// Wyłącza metodę, która przerwała nagranie. Wróci po zmianie karty lub sterownika.
    pub fn disable(&self, method: &Method) {
        let mut report = self.report();
        report.direct.retain(|capture| *capture != method.capture);
        self.store(&report);
    }

    /// Wykonuje w tle brakujące próby i po każdym nowym wyniku wywołuje `changed`.
    pub fn check_in_background(
        &self,
        load_config: impl Fn() -> Option<AppConfig> + Send + 'static,
        changed: impl Fn() + Send + 'static,
    ) {
        let encoders = self.clone();
        let check = move || {
            let mut retry = FIRST_RETRY;
            while !encoders.report().complete {
                let config = load_config().unwrap_or_default();
                if encoders.check(&config, &changed).is_none() {
                    thread::sleep(retry);
                    retry = (retry * 2).min(LONGEST_RETRY);
                }
            }
        };
        // Bez wątku zostaje nagrywanie przez RAM na pierwszym działającym enkoderze.
        let _ = thread::Builder::new()
            .name("encoder-check".to_string())
            .spawn(check);
    }

    /// `None`, gdy prób nie dało się dokończyć.
    fn check(&self, config: &AppConfig, changed: &impl Fn()) -> Option<()> {
        let cancelled = || self.0.recordings.load(Ordering::SeqCst) > 0;
        if self.report().encoders.is_empty() {
            let encoders = working(SUPPORTED_ENCODERS, |encoder| {
                ffmpeg::try_encoder(encoder, cancelled)
            })?;
            let mut report = self.report();
            report.encoders = encoders.into_iter().map(str::to_string).collect();
            self.store(&report);
            drop(report);
            changed();
        }

        let encoders = self.report().encoders.clone();
        // Próbuje w rozdzielczości ekranu, bo tylko w niej działa nagrywanie bez RAM.
        let (width, height) = screen_size()?;
        let config = AppConfig {
            resolution: format!("{width}x{height}"),
            ..config.clone()
        };
        let attempt = |method| ffmpeg::try_capture(&config, &method, cancelled);
        // Wyłączony ekran nie daje klatek żadną metodą, więc nic nie mówi o pozostałych.
        let has_picture = encoders.iter().any(|encoder| {
            let trial = attempt(method(encoder, Capture::Ram));
            matches!(trial, Trial::Works | Trial::TooSlow)
        });
        if !has_picture {
            return None;
        }
        let candidates = DIRECT_ORDER
            .into_iter()
            .filter(|encoder| encoders.iter().any(|name| name == encoder))
            .flat_map(|encoder| {
                Capture::direct_for(encoder)
                    .iter()
                    .map(move |capture| method(encoder, *capture))
            });
        let direct = working(candidates, |method| attempt(method.clone()))?;

        let mut report = self.report();
        report.direct = direct.into_iter().map(|method| method.capture).collect();
        report.complete = true;
        self.store(&report);
        drop(report);
        changed();
        Some(())
    }

    fn report(&self) -> MutexGuard<'_, Report> {
        self.0.report.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Nieudany zapis oznacza tylko powtórzenie prób po następnym uruchomieniu.
    fn store(&self, report: &Report) {
        if let Ok(json) = serde_json::to_string_pretty(report) {
            let _ = config::write_atomically(&self.0.path, &json);
        }
    }
}

/// Zostawia to, co przeszło próbę; `None`, gdy próby przerwano.
fn working<T>(
    candidates: impl IntoIterator<Item = T>,
    attempt: impl Fn(&T) -> Trial,
) -> Option<Vec<T>> {
    let mut result = Vec::new();
    for candidate in candidates {
        match attempt(&candidate) {
            Trial::Works => result.push(candidate),
            Trial::Fails | Trial::TooSlow => {}
            Trial::Cancelled => return None,
        }
    }
    Some(result)
}

/// Rozdzielczość głównego ekranu w pikselach, niezależna od skalowania Windows.
fn screen_size() -> Option<(u32, u32)> {
    // SAFETY: `DEVMODEW` to zwykła struktura C, dla której same zera są poprawne.
    let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
    mode.dmSize = size_of::<DEVMODEW>() as u16;
    // SAFETY: pusta nazwa oznacza główny ekran, a `mode` ma ustawiony rozmiar.
    let found = unsafe { EnumDisplaySettingsW(ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
    (found != 0).then_some((mode.dmPelsWidth, mode.dmPelsHeight))
}

/// Zmiana któregokolwiek wpisu oznacza, że próby trzeba powtórzyć.
fn describe_computer() -> BTreeMap<String, String> {
    const DISPLAY_CLASS: &str =
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let app = ("app".to_string(), env!("CARGO_PKG_VERSION").to_string());
    (0..16)
        .filter_map(|index| {
            let key = format!(r"{DISPLAY_CLASS}\{index:04}");
            let name = registry_text(&key, "DriverDesc")?;
            let driver = registry_text(&key, "DriverVersion").unwrap_or_default();
            Some((format!("{index} {name}"), driver))
        })
        .chain([app])
        .collect()
}

fn registry_text(key: &str, name: &str) -> Option<String> {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(key), wide(name));
    let mut buffer = [0u16; 256];
    let mut bytes = size_of_val(&buffer) as u32;
    // SAFETY: teksty kończą się zerem, a `bytes` podaje prawdziwy rozmiar bufora.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    let text = buffer.split(|unit| *unit == 0).next()?;
    (status == 0).then(|| String::from_utf16_lossy(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const FULL_HD: Option<(u32, u32)> = Some((1920, 1080));

    fn report(encoders: &[&str], direct: &[Capture]) -> Report {
        Report {
            encoders: encoders.iter().map(|name| name.to_string()).collect(),
            direct: direct.to_vec(),
            ..Report::default()
        }
    }

    fn config(encoder: &str) -> AppConfig {
        AppConfig {
            encoder: encoder.to_string(),
            ..AppConfig::default()
        }
    }

    #[test]
    fn automatic_choice_prefers_integrated_gpu_without_ram() {
        let laptop = report(
            &["h264_nvenc", "h264_amf", "hevc_nvenc", "hevc_amf"],
            &[Capture::Amf, Capture::NvencOtherScreen],
        );
        assert_eq!(
            laptop.methods(&config("auto"), FULL_HD),
            [
                method("h264_amf", Capture::Amf),
                method("h264_nvenc", Capture::Ram),
                method("h264_amf", Capture::Ram),
            ]
        );
        // Inna rozdzielczość niż ekranu wymaga skalowania, czyli drogi przez RAM.
        assert_eq!(
            laptop.methods(&config("auto"), Some((2560, 1440)))[0],
            method("h264_nvenc", Capture::Ram)
        );
    }

    #[test]
    fn without_results_every_encoder_is_tried_through_ram() {
        assert_eq!(
            Report::default().methods(&config("auto"), FULL_HD),
            RAM_ORDER.map(|encoder| method(encoder, Capture::Ram))
        );
    }

    #[test]
    fn manual_choice_is_never_replaced() {
        let computer = report(&["h264_nvenc", "h264_amf"], &[Capture::Amf]);
        assert_eq!(
            computer.methods(&config("hevc_amf"), FULL_HD),
            [
                method("hevc_amf", Capture::Amf),
                method("hevc_amf", Capture::Ram)
            ]
        );
        assert_eq!(
            computer.methods(&config("h264_nvenc"), FULL_HD),
            [method("h264_nvenc", Capture::Ram)]
        );
    }

    #[test]
    fn result_is_remembered_until_the_computer_changes() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("encoders.json");
        let first = Encoders::new(path.clone());
        assert_eq!(first.info(&config("auto")), EncoderInfo::default());
        {
            let mut current = first.report();
            current.encoders = vec!["h264_amf".to_string()];
            current.direct = vec![Capture::Amf];
            current.complete = true;
            first.store(&current);
        }

        let second = Encoders::new(path.clone());
        assert!(second.report().complete);
        assert_eq!(
            second.info(&config("h264_qsv")).automatic.as_deref(),
            Some("h264_amf")
        );
        second.disable(&method("h264_amf", Capture::Amf));
        assert!(Encoders::new(path.clone()).report().direct.is_empty());

        let text = fs::read_to_string(&path).unwrap();
        let older = text.replace(env!("CARGO_PKG_VERSION"), "0.0.1");
        fs::write(&path, older).unwrap();
        assert!(!Encoders::new(path).report().complete);
    }

    #[test]
    fn interrupted_checks_give_no_result() {
        let attempt = |encoder: &&str| match *encoder {
            "a" => Trial::Works,
            "b" => Trial::Fails,
            _ => Trial::Cancelled,
        };
        assert_eq!(working(["a", "b"], attempt), Some(vec!["a"]));
        assert_eq!(working(["a", "c"], attempt), None);
    }

    /// Wypisuje, co działa na tym komputerze; nagrywa ekran, ale niczego nie zapisuje.
    #[test]
    #[ignore = "wymaga włączonego ekranu i GPU: cargo test -- --ignored"]
    fn checks_this_computer() {
        let dir = tempdir().unwrap();
        let encoders = Encoders::new(dir.path().join("encoders.json"));
        let finished = encoders.check(&AppConfig::default(), &|| {});
        println!("{:#?}", encoders.report());
        finished.expect("ekran jest wyłączony");
    }
}
