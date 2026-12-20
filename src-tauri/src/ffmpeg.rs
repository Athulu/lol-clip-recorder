//! Nagrywanie, wycinanie klipów i miniaturki przez zewnętrzny proces `ffmpeg`.
//!
//! Funkcje blokują wątek do zakończenia pracy ffmpeg.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::job;
use crate::models::{AppConfig, Quality};
use crate::system_audio::{self, SystemAudio};

pub const SUPPORTED_ENCODERS: [&str; 6] = [
    "h264_nvenc",
    "h264_amf",
    "h264_qsv",
    "hevc_nvenc",
    "hevc_amf",
    "hevc_qsv",
];
/// Wartość `encoder`, przy której metodę nagrywania dobiera moduł `encoders`.
pub const AUTO_ENCODER: &str = "auto";
/// Wartość `mic_device` oznaczająca domyślny mikrofon Windows.
pub const DEFAULT_MIC: &str = "default";

const START_TIMEOUT: Duration = Duration::from_secs(15);
/// Krócej niż zwykle, bo po nieudanym starcie czeka jeszcze metoda zapasowa.
const DIRECT_START_TIMEOUT: Duration = Duration::from_secs(8);
const STOP_TIMEOUT: Duration = Duration::from_secs(15);
const WAIT_INTERVAL: Duration = Duration::from_millis(50);
/// Tyle ostatnich linii stderr trafia do komunikatu o błędzie.
const STDERR_TAIL_LINES: usize = 10;
/// Bez tego ffmpeg otwierałby okno konsoli nad grą.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug)]
pub enum FfmpegError {
    /// Nie ma programu `ffmpeg` obok aplikacji ani w `PATH`.
    NotInstalled,
    Io(io::Error),
    InvalidConfig(InvalidSetting),
    InvalidRange {
        start_sec: f64,
        end_sec: f64,
    },
    /// ffmpeg zakończył się błędem; zawiera końcówkę jego komunikatów.
    Failed(String),
    /// Nie można otworzyć nagrania, z którego ma powstać nowy plik.
    SourceUnreadable {
        path: PathBuf,
        source: io::Error,
    },
    OutputIsSource,
    /// Nagranie nie zawiera wskazanego fragmentu.
    EmptyResult,
    /// ffmpeg nie odpowiedział w wyznaczonym czasie i został zamknięty.
    StartTimeout,
    StopTimeout,
}

/// Droga klatek z ekranu do enkodera. Wszystkie poza `Ram` omijają pamięć RAM, ale działają
/// tylko na części komputerów, co sprawdza moduł `encoders`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capture {
    /// Działa z każdym enkoderem, także gdy ekran obsługuje inna karta niż ta, która koduje.
    Ram,
    /// Ekran na karcie AMD.
    Amf,
    /// Ekran na karcie Intel.
    Qsv,
    /// Ekran na karcie NVIDIA.
    Nvenc,
    /// Ekran na innej karcie niż NVIDIA, która koduje.
    NvencOtherScreen,
}

impl Capture {
    /// Sposoby bez RAM dla enkodera, od najlżejszego.
    pub fn direct_for(encoder: &str) -> &'static [Self] {
        match encoder.rsplit_once('_') {
            Some((_, "amf")) => &[Self::Amf],
            Some((_, "qsv")) => &[Self::Qsv],
            Some((_, "nvenc")) => &[Self::Nvenc, Self::NvencOtherScreen],
            _ => &[],
        }
    }

    /// Bez RAM obraz nie jest skalowany, więc ekran musi mieć rozdzielczość nagrania.
    pub fn supports(self, config: &AppConfig, screen: Option<(u32, u32)>) -> bool {
        self == Self::Ram || (screen.is_some() && parse_resolution(&config.resolution) == screen)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Method {
    pub encoder: String,
    pub capture: Capture,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InvalidSetting {
    Resolution(String),
    Fps(u32),
    Encoder(String),
}

impl fmt::Display for InvalidSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Resolution(value) => write!(f, "rozdzielczość \"{value}\""),
            Self::Fps(value) => write!(f, "{value} FPS"),
            Self::Encoder(value) => write!(f, "enkoder \"{value}\""),
        }
    }
}

impl fmt::Display for FfmpegError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled => {
                write!(
                    f,
                    "Nie znaleziono programu ffmpeg. Zainstaluj go i dodaj do PATH"
                )
            }
            Self::Io(source) => write!(f, "Błąd uruchamiania ffmpeg: {source}"),
            Self::InvalidConfig(setting) => write!(f, "Niepoprawne ustawienia: {setting}"),
            Self::InvalidRange { start_sec, end_sec } => {
                write!(f, "Niepoprawny zakres czasu: {start_sec} s – {end_sec} s")
            }
            Self::Failed(message) => write!(f, "ffmpeg zakończył się błędem: {message}"),
            Self::SourceUnreadable { path, source } => {
                write!(f, "Nie można otworzyć {}: {source}", path.display())
            }
            Self::OutputIsSource => write!(f, "Plik wynikowy nie może zastąpić nagrania"),
            Self::EmptyResult => write!(f, "Nagranie nie zawiera wskazanego fragmentu"),
            Self::StartTimeout => write!(f, "ffmpeg nie odpowiada (start nagrywania)"),
            Self::StopTimeout => write!(f, "ffmpeg nie odpowiada (zatrzymanie nagrywania)"),
        }
    }
}

impl std::error::Error for FfmpegError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(source) | Self::SourceUnreadable { source, .. } => Some(source),
            _ => None,
        }
    }
}

fn spawn_error(err: io::Error) -> FfmpegError {
    match err.kind() {
        io::ErrorKind::NotFound => FfmpegError::NotInstalled,
        _ => FfmpegError::Io(err),
    }
}

/// ffmpeg z podfolderu `ffmpeg` w folderze aplikacji (dodaje go instalator), a bez niego z `PATH`.
fn ffmpeg_program(app_dir: Option<&Path>) -> PathBuf {
    app_dir
        .map(|dir| dir.join("ffmpeg").join("ffmpeg.exe"))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

fn ffmpeg_command() -> Command {
    let app = std::env::current_exe().ok();
    let mut command = Command::new(ffmpeg_program(app.as_deref().and_then(Path::parent)));
    command.arg("-hide_banner").creation_flags(CREATE_NO_WINDOW);
    command
}

/// Nazwy urządzeń nagrywających dźwięk, czyli mikrofonów widocznych dla DirectShow.
pub fn list_audio_devices() -> Result<Vec<String>, FfmpegError> {
    // ffmpeg zawsze kończy tę komendę błędem, bo `dummy` nie jest urządzeniem.
    let output = ffmpeg_command()
        .args(["-list_devices", "true", "-f", "dshow", "-i", "dummy"])
        .stdin(Stdio::null())
        .output()
        .map_err(spawn_error)?;
    Ok(parse_audio_devices(&String::from_utf8_lossy(
        &output.stderr,
    )))
}

/// Wybiera linie w postaci `[in#0 @ …] "Nazwa" (audio)`.
fn parse_audio_devices(listing: &str) -> Vec<String> {
    listing
        .lines()
        .filter_map(|line| {
            let (name, kind) = line.split_once('"')?.1.rsplit_once('"')?;
            kind.contains("audio").then(|| name.to_string())
        })
        .collect()
}

fn parse_resolution(resolution: &str) -> Option<(u32, u32)> {
    let (width, height) = resolution.split_once('x')?;
    let (width, height) = (width.trim().parse().ok()?, height.trim().parse().ok()?);
    // H.264 w formacie 4:2:0 wymaga parzystych wymiarów.
    let valid = |size: u32| (2..=8192).contains(&size) && size.is_multiple_of(2);
    (valid(width) && valid(height)).then_some((width, height))
}

/// Argumenty ffmpeg nagrywające główny monitor do pliku `.mkv`.
///
/// Ścieżka 1 to dźwięk systemowy razem z mikrofonem, bo odtwarzacze grają tylko pierwszą.
/// Za nią są osobno dźwięk systemowy i mikrofon. Gdy jedno z nich jest wyłączone, zostaje
/// sama ścieżka drugiego. Dźwięk systemowy jest czytany z potoku, który obsługuje [`Recorder`]. `mic_device` musi być nazwą z
/// [`list_audio_devices`]; wartość `default` zamienia na nią [`Recorder::start`].
/// Enkoder `auto` oznacza tu pierwszy z [`SUPPORTED_ENCODERS`].
pub fn build_record_args(
    config: &AppConfig,
    output_path: &Path,
) -> Result<Vec<OsString>, FfmpegError> {
    let encoder = match config.encoder.as_str() {
        AUTO_ENCODER => SUPPORTED_ENCODERS[0],
        encoder => encoder,
    };
    build_capture_args(config, encoder, Capture::Ram, None, output_path)
}

/// Jak [`build_record_args`], ale ze wskazanym enkoderem i drogą klatek.
///
/// `epoch` to chwila, która ma wypaść na początku pliku. Bez niej każda ścieżka liczy czas od
/// swojej pierwszej próbki, a wejścia ruszają w różnych momentach, więc dźwięk się rozjeżdża.
fn build_capture_args(
    config: &AppConfig,
    encoder: &str,
    capture: Capture,
    epoch: Option<Duration>,
    output_path: &Path,
) -> Result<Vec<OsString>, FfmpegError> {
    let (width, height) = parse_resolution(&config.resolution).ok_or_else(|| {
        FfmpegError::InvalidConfig(InvalidSetting::Resolution(config.resolution.clone()))
    })?;
    let fps = config.fps;
    if !(1..=240).contains(&fps) {
        return Err(FfmpegError::InvalidConfig(InvalidSetting::Fps(fps)));
    }
    if !SUPPORTED_ENCODERS.contains(&encoder) {
        return Err(FfmpegError::InvalidConfig(InvalidSetting::Encoder(
            encoder.to_string(),
        )));
    }

    let mut args: Vec<OsString> = Vec::new();
    let mut push = |items: &[&str]| args.extend(items.iter().map(OsString::from));

    // Mikrofon otwiera się najdłużej, a obraz najkrócej, więc ta kolejność zmniejsza
    // przesunięcie między ścieżkami.
    let mut inputs = 0;
    let mut mic_input = None;
    if config.audio_mic {
        push(&["-thread_queue_size", "1024", "-f", "dshow"]);
        push(&["-audio_buffer_size", "50"]);
        push(&["-i", &format!("audio={}", config.mic_device)]);
        mic_input = Some(inputs);
        inputs += 1;
    }
    let mut system_input = None;
    if config.audio_system {
        push(&["-thread_queue_size", "1024", "-f", "s16le"]);
        push(&["-ar", &system_audio::SAMPLE_RATE.to_string()]);
        push(&["-ch_layout", "stereo"]);
        push(&["-probesize", "32", "-analyzeduration", "0"]);
        push(&["-i", &system_audio::pipe_path()]);
        system_input = Some(inputs);
        inputs += 1;
    }
    let video = video_source(capture, (width, height), fps);
    match &video.device {
        // Źródło w grafie filtrów, bo tylko jemu ffmpeg przekazuje wskazaną kartę.
        Some(device) => {
            let clock = epoch
                .map(|epoch| format!(",setpts='{}'", clock_expr(epoch, "T")))
                .unwrap_or_default();
            push(&["-init_hw_device", device, "-filter_hw_device", "gpu"]);
            push(&["-filter_complex", &format!("{}{clock}[v]", video.graph)]);
            push(&["-map", "[v]"]);
        }
        None => {
            push(&["-f", "lavfi", "-i", &video.graph]);
            push(&["-map", &format!("{inputs}:v")]);
        }
    }
    let mut track = 0;
    if let (Some(system), Some(mic)) = (system_input, mic_input) {
        push(&["-filter_complex", &mix_graph(system, mic, epoch)]);
        push(&["-map", "[mix]", "-metadata:s:a:0", "title=Razem"]);
        track += 1;
    }
    for (input, title) in [(system_input, "System"), (mic_input, "Mikrofon")] {
        let Some(input) = input else { continue };
        push(&["-map", &format!("{input}:a")]);
        push(&[&format!("-metadata:s:a:{track}"), &format!("title={title}")]);
        // Dźwięk systemowy liczy czas od `epoch` już w [`SystemAudio`].
        let clock = epoch.filter(|_| Some(input) == mic_input);
        push(&[&format!("-filter:a:{track}"), &audio_filter(clock)]);
        track += 1;
    }

    let clock = epoch.map(|epoch| format!("setpts='{}'", clock_expr(epoch, "T")));
    let filters: Vec<&str> = [clock.as_deref(), video.filters.as_deref()]
        .into_iter()
        .flatten()
        .collect();
    if video.device.is_none() && !filters.is_empty() {
        push(&["-vf", &filters.join(",")]);
    }
    // Dziesięciotysięczne części bita na piksel. Dla 1080p60 to około 12, 8 i 6 Mb/s.
    let density = match config.quality {
        Quality::High => 1000,
        Quality::Balanced => 643,
        Quality::Small => 482,
    };
    let pixels_per_second = u64::from(width) * u64::from(height) * u64::from(fps);
    let bitrate_k = pixels_per_second * density / 10_000_000;
    push(&["-c:v", encoder]);
    if encoder == "hevc_nvenc" {
        // W pomiarze na nagraniach z gry dawał wyraźnie lepszy obraz niż preset domyślny.
        push(&["-preset", "p6"]);
    }
    push(&["-b:v", &format!("{bitrate_k}k")]);
    push(&["-maxrate", &format!("{}k", bitrate_k * 3 / 2)]);
    push(&["-bufsize", &format!("{}k", bitrate_k * 2)]);
    // Klatka kluczowa co sekundę, bo `-c copy` tnie tylko na klatkach kluczowych.
    push(&["-g", &fps.to_string()]);
    push(&["-fps_mode", "cfr", "-r", &fps.to_string()]);
    if track > 0 {
        push(&["-c:a", "aac", "-b:a", "160k", "-ar", "48000", "-ac", "2"]);
    }
    push(&["-f", "matroska"]);
    args.push(output_path.into());
    Ok(args)
}

/// Wyrażenie dla `setpts`: czas ramki liczony od `epoch`, a nie od początku jej wejścia.
///
/// Ramka nie może dotrzeć przed swoim powstaniem, więc najmniejsze opóźnienie z pierwszych
/// ramek wyznacza początek wejścia. `end` to koniec ramki na jej własnej osi czasu.
fn clock_expr(epoch: Duration, end: &str) -> String {
    let start = format!("RTCTIME/1000000-({end})");
    format!(
        "st(0,if(eq(N,0),{start},if(lt(ld(1),{CLOCK_FRAMES}),min(ld(0),{start}),ld(0))));\
         st(1,ld(1)+1);(T+ld(0)-{:.6})/TB",
        epoch.as_secs_f64()
    )
}

/// Wyrównuje tempo dźwięku do zegara, a z `epoch` także jego początek.
fn audio_filter(epoch: Option<Duration>) -> String {
    match epoch {
        Some(epoch) => format!(
            "asetpts='{}',aresample=async=1000:first_pts=0",
            clock_expr(epoch, "T+NB_SAMPLES/SR")
        ),
        None => "aresample=async=1000".to_string(),
    }
}

/// Suma dwóch wejść dźwiękowych bez ściszania; ogranicznik chroni przed przesterowaniem.
fn mix_graph(system: usize, mic: usize, epoch: Option<Duration>) -> String {
    let format = "aformat=sample_rates=48000:channel_layouts=stereo";
    let (system_filter, mic_filter) = (audio_filter(None), audio_filter(epoch));
    format!(
        "[{system}:a]{system_filter},{format}[system];[{mic}:a]{mic_filter},{format}[mic];\
         [system][mic]amix=inputs=2:duration=longest:normalize=0,\
         alimiter=limit=0.95:level=disabled[mix]"
    )
}

/// NVENC sam zamienia RGB na YUV według BT.601, ale plik bez tego opisu podaje barwy RGB.
const NVENC_COLORS: &str = "setparams=colorspace=smpte170m:range=tv";

/// Z ilu pierwszych ramek wyznaczać początek wejścia.
const CLOCK_FRAMES: u32 = 60;

struct VideoSource {
    graph: String,
    /// Karta, na której ma powstać obraz; `None` oznacza tę, która obsługuje ekran.
    device: Option<&'static str>,
    filters: Option<String>,
}

fn video_source(capture: Capture, (width, height): (u32, u32), fps: u32) -> VideoSource {
    let source = |graph: String| VideoSource {
        graph,
        device: None,
        filters: None,
    };
    match capture {
        Capture::Ram => VideoSource {
            filters: Some(format!(
                "scale={width}:{height}:force_original_aspect_ratio=decrease,\
                 pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=nv12"
            )),
            ..source(format!(
                "ddagrab=output_idx=0:framerate={fps},hwdownload,format=bgra"
            ))
        },
        // Nie `vsrc_amf`: pomija kursor myszy i zmienia kolory.
        Capture::Amf => source(format!("ddagrab=output_idx=0:framerate={fps}")),
        Capture::Qsv => source(format!(
            "ddagrab=output_idx=0:framerate={fps},hwmap=derive_device=qsv,vpp_qsv=format=nv12"
        )),
        Capture::Nvenc => source(format!(
            "ddagrab=output_idx=0:framerate={fps},{NVENC_COLORS}"
        )),
        Capture::NvencOtherScreen => VideoSource {
            device: Some("d3d11va=gpu,vendor_id=0x10de"),
            ..source(format!(
                "gfxcapture=monitor_idx=0:max_framerate={fps},{NVENC_COLORS}"
            ))
        },
    }
}

/// Trwające nagranie. Porzucenie bez [`Recorder::stop`] też bezpiecznie je kończy.
pub struct Recorder {
    child: Child,
    stdin: ChildStdin,
    stderr: Option<JoinHandle<String>>,
    /// Musi żyć do końca procesu ffmpeg, bo zasila jego wejście.
    _system_audio: Option<SystemAudio>,
    microphone: Option<String>,
    output_path: PathBuf,
    method: Method,
}

impl Recorder {
    /// Rozpoczyna nagrywanie i wraca, gdy ffmpeg koduje już obraz.
    ///
    /// Brak wybranego mikrofonu nie przerywa nagrania: powstaje bez tej ścieżki, co pokazuje
    /// [`Recorder::microphone`]. Istniejący plik nie zostanie nadpisany.
    pub fn start(config: &AppConfig, output_path: &Path) -> Result<Self, FfmpegError> {
        let encoder = match config.encoder.as_str() {
            AUTO_ENCODER => SUPPORTED_ENCODERS[0],
            encoder => encoder,
        };
        let method = Method {
            encoder: encoder.to_string(),
            capture: Capture::Ram,
        };
        Self::start_with(config, &[method], output_path)
    }

    /// Jak [`Recorder::start`], ale próbuje kolejnych metod, aż któraś ruszy.
    pub fn start_with(
        config: &AppConfig,
        methods: &[Method],
        output_path: &Path,
    ) -> Result<Self, FfmpegError> {
        let mut config = config.clone();
        let microphone = if config.audio_mic {
            choose_microphone(
                &config.mic_device,
                &list_audio_devices()?,
                system_audio::default_microphone,
            )
        } else {
            None
        };
        config.audio_mic = microphone.is_some();
        config.mic_device = microphone.clone().unwrap_or_default();

        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent).map_err(FfmpegError::Io)?;
        }
        let existed = output_path.exists();
        let mut result = Err(FfmpegError::NotInstalled);
        for method in methods {
            if !existed {
                // Pozostałość po poprzedniej próbie; ffmpeg nie nadpisuje plików.
                let _ = fs::remove_file(output_path);
            }
            result = Self::try_method(&config, method, output_path, microphone.clone());
            match &result {
                Err(FfmpegError::Failed(_)) => {}
                // Bez klatek przez RAM ekran jest wyłączony, więc inny enkoder nie pomoże.
                Err(FfmpegError::StartTimeout) if method.capture != Capture::Ram => {}
                _ => break,
            }
        }
        result
    }

    fn try_method(
        config: &AppConfig,
        method: &Method,
        output_path: &Path,
        microphone: Option<String>,
    ) -> Result<Self, FfmpegError> {
        let started = Instant::now();
        let epoch = UNIX_EPOCH.elapsed().ok();
        let args = build_capture_args(config, &method.encoder, method.capture, epoch, output_path)?;
        let system_audio = if config.audio_system {
            Some(SystemAudio::start(started).map_err(FfmpegError::Io)?)
        } else {
            None
        };
        let timeout = match method.capture {
            Capture::Ram => START_TIMEOUT,
            _ => DIRECT_START_TIMEOUT,
        };
        let mut recorder =
            Self::spawn_within(timeout, &args, output_path, system_audio, microphone)?;
        recorder.method = method.clone();
        Ok(recorder)
    }

    /// Z limitem czasu na start jak dla [`Capture::Ram`].
    #[cfg(test)]
    fn spawn(
        args: &[OsString],
        output_path: &Path,
        system_audio: Option<SystemAudio>,
        microphone: Option<String>,
    ) -> Result<Self, FfmpegError> {
        Self::spawn_within(START_TIMEOUT, args, output_path, system_audio, microphone)
    }

    fn spawn_within(
        timeout: Duration,
        args: &[OsString],
        output_path: &Path,
        system_audio: Option<SystemAudio>,
        microphone: Option<String>,
    ) -> Result<Self, FfmpegError> {
        let mut child = ffmpeg_command()
            .args(["-n", "-loglevel", "warning", "-nostats"])
            .args(["-progress", "pipe:1", "-stats_period", "0.1"])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(spawn_error)?;
        // Po nieudanym przypisaniu nagranie nadal działa, tylko awaria aplikacji go nie przerwie.
        let _ = job::kill_with_this_process(&child);
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            return Err(FfmpegError::Io(io::Error::other("brak potoków procesu")));
        };

        // Oba strumienie trzeba czytać do końca, inaczej pełny bufor zatrzymałby ffmpeg.
        let (started_tx, started_rx) = mpsc::channel();
        thread::spawn(move || {
            let mut started_tx = Some(started_tx);
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if is_frame_progress(&line) {
                    if let Some(started) = started_tx.take() {
                        let _ = started.send(());
                    }
                }
            }
        });
        let mut recorder = Self {
            child,
            stdin,
            stderr: Some(thread::spawn(move || read_tail(stderr))),
            _system_audio: system_audio,
            microphone,
            output_path: output_path.to_path_buf(),
            method: Method {
                encoder: String::new(),
                capture: Capture::Ram,
            },
        };

        match started_rx.recv_timeout(timeout) {
            Ok(()) => Ok(recorder),
            Err(RecvTimeoutError::Timeout) => {
                recorder.kill();
                Err(FfmpegError::StartTimeout)
            }
            // Zamknięte stdout bez żadnej klatki oznacza, że ffmpeg się zakończył.
            Err(RecvTimeoutError::Disconnected) => {
                recorder.kill();
                Err(FfmpegError::Failed(recorder.take_stderr()))
            }
        }
    }

    /// Kończy nagranie klawiszem `q`, dzięki czemu ffmpeg domyka plik.
    ///
    /// Po błędzie plik `.mkv` może istnieć i zwykle da się go odtworzyć do miejsca przerwania.
    pub fn stop(mut self) -> Result<PathBuf, FfmpegError> {
        self.request_quit();
        match self.wait(STOP_TIMEOUT)? {
            Some(status) if status.success() => Ok(self.output_path.clone()),
            Some(_) => Err(FfmpegError::Failed(self.take_stderr())),
            None => {
                self.kill();
                Err(FfmpegError::StopTimeout)
            }
        }
    }

    /// Nazwa nagrywanego mikrofonu albo `None`, gdy nagranie go nie zawiera.
    pub fn microphone(&self) -> Option<&str> {
        self.microphone.as_deref()
    }

    /// Metoda, którą udało się rozpocząć nagranie.
    pub fn method(&self) -> &Method {
        &self.method
    }

    /// `false`, gdy ffmpeg przerwał nagranie, np. z braku miejsca na dysku.
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Błąd zapisu jest pomijany: oznacza, że proces już nie działa, a powód poda kod wyjścia.
    fn request_quit(&mut self) {
        let _ = self.stdin.write_all(b"q");
        let _ = self.stdin.flush();
    }

    fn wait(&mut self, timeout: Duration) -> Result<Option<ExitStatus>, FfmpegError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait().map_err(FfmpegError::Io)? {
                return Ok(Some(status));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            thread::sleep(WAIT_INTERVAL);
        }
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn take_stderr(&mut self) -> String {
        self.stderr
            .take()
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if self.is_running() {
            self.request_quit();
            if !matches!(self.wait(STOP_TIMEOUT), Ok(Some(_))) {
                self.kill();
            }
        }
    }
}

/// Wynik krótkiego kodowania bez zapisu na dysk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trial {
    Works,
    Fails,
    /// Daje obraz, ale gubi klatki.
    TooSlow,
    /// Przerwane przez `cancelled`.
    Cancelled,
}

const TRIAL_SECONDS: u32 = 4;
const TRIAL_TIMEOUT: Duration = Duration::from_secs(12);

/// Sprawdza sam enkoder na obrazie testowym, więc działa też przy wyłączonym ekranie.
pub fn try_encoder(encoder: &str, cancelled: impl Fn() -> bool) -> Trial {
    let source = "testsrc2=size=1280x720:rate=60:duration=0.5,format=nv12";
    let args = ["-f", "lavfi", "-i", source, "-c:v", encoder];
    run_trial(args.map(OsString::from).into(), cancelled).0
}

/// Nagrywa ekran przez kilka sekund z ustawieniami `config` i sprawdza, czy metoda nadąża.
pub fn try_capture(config: &AppConfig, method: &Method, cancelled: impl Fn() -> bool) -> Trial {
    let silent = AppConfig {
        audio_system: false,
        audio_mic: false,
        ..config.clone()
    };
    let Ok(mut args) = build_capture_args(
        &silent,
        &method.encoder,
        method.capture,
        UNIX_EPOCH.elapsed().ok(),
        Path::new("-"),
    ) else {
        return Trial::Fails;
    };
    // Zamiast `-f matroska -`.
    args.truncate(args.len() - 3);
    args.extend(["-t", &TRIAL_SECONDS.to_string()].map(OsString::from));
    let (trial, progress) = run_trial(args, cancelled);
    if trial == Trial::Works && !progress.keeps_up(TRIAL_SECONDS * config.fps) {
        return Trial::TooSlow;
    }
    trial
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Progress {
    frames: u32,
    dropped: u32,
    /// Czas od pierwszej klatki do końca pracy.
    elapsed: Duration,
}

impl Progress {
    fn read_line(&mut self, line: &str) {
        let value = |name: &str| line.strip_prefix(name)?.trim().parse().ok();
        if let Some(frames) = value("frame=") {
            self.frames = frames;
        } else if let Some(dropped) = value("drop_frames=") {
            self.dropped = dropped;
        }
    }

    /// Dopuszcza 10% strat, bo początek nagrania bywa nierówny.
    fn keeps_up(&self, expected_frames: u32) -> bool {
        let expected = Duration::from_secs(TRIAL_SECONDS.into());
        self.frames * 10 >= expected_frames * 9
            && self.dropped * 10 <= expected_frames
            && self.elapsed <= expected + expected / 4
    }
}

fn run_trial(args: Vec<OsString>, cancelled: impl Fn() -> bool) -> (Trial, Progress) {
    let fails = (Trial::Fails, Progress::default());
    let child = ffmpeg_command()
        .args(["-nostdin", "-loglevel", "error", "-nostats"])
        .args(["-progress", "pipe:1", "-stats_period", "0.1"])
        .args(args)
        .args(["-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return fails };
    let _ = job::kill_with_this_process(&child);
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        return fails;
    };
    let reader = thread::spawn(move || {
        let mut progress = Progress::default();
        let mut first_frame = None;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            progress.read_line(&line);
            if is_frame_progress(&line) {
                let first = *first_frame.get_or_insert_with(Instant::now);
                progress.elapsed = first.elapsed();
            }
        }
        progress
    });

    let deadline = Instant::now() + TRIAL_TIMEOUT;
    let trial = loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break Trial::Works,
            Ok(None) if cancelled() => break Trial::Cancelled,
            Ok(None) if Instant::now() < deadline => thread::sleep(WAIT_INTERVAL),
            _ => break Trial::Fails,
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    (trial, reader.join().unwrap_or_default())
}

fn is_frame_progress(line: &str) -> bool {
    line.strip_prefix("frame=")
        .and_then(|frames| frames.trim().parse::<u64>().ok())
        .is_some_and(|frames| frames > 0)
}

fn read_tail(stream: impl Read) -> String {
    let mut reader = BufReader::new(stream);
    let mut tail: VecDeque<String> = VecDeque::new();
    let mut line = Vec::new();
    while matches!(reader.read_until(b'\n', &mut line), Ok(read) if read > 0) {
        if tail.len() == STDERR_TAIL_LINES {
            tail.pop_front();
        }
        tail.push_back(String::from_utf8_lossy(&line).trim_end().to_string());
        line.clear();
    }
    Vec::from(tail).join("\n")
}

/// Wybiera mikrofon z listy dshow. Wskazany z nazwy, ale odłączony, daje `None`,
/// aby nie nagrywać po cichu z innego urządzenia.
fn choose_microphone(
    wanted: &str,
    available: &[String],
    system_default: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let wanted = wanted.trim();
    if !wanted.is_empty() && wanted != DEFAULT_MIC {
        return available.iter().find(|name| *name == wanted).cloned();
    }
    system_default()
        .filter(|name| available.contains(name))
        .or_else(|| available.first().cloned())
}

/// Wycina fragment bez ponownego kodowania, zachowując wszystkie ścieżki.
///
/// Cięcie wypada na klatce kluczowej, więc klip może zacząć się do 1 s wcześniej.
/// Istniejący plik `output` zostanie nadpisany.
pub fn export_clip(
    source: &Path,
    start_sec: f64,
    end_sec: f64,
    output: &Path,
) -> Result<(), FfmpegError> {
    if !(start_sec.is_finite() && end_sec.is_finite() && 0.0 <= start_sec && start_sec < end_sec) {
        return Err(FfmpegError::InvalidRange { start_sec, end_sec });
    }
    let (start, end) = (format!("{start_sec:.3}"), format!("{end_sec:.3}"));
    let hevc = is_hevc(&read_header(source)?);
    run_to_file(source, output, |command| {
        command
            .args(["-ss", &start, "-to", &end, "-i"])
            .arg(source)
            .args(["-map", "0", "-c", "copy", "-movflags", "+faststart"]);
        if hevc {
            // Bez tego oznaczenia część odtwarzaczy nie rozpoznaje HEVC w pliku mp4.
            command.args(["-tag:v", "hvc1"]);
        }
    })
}

/// Zapisuje klatkę z `time_sec` jako obraz o szerokości 640 px.
pub fn generate_thumbnail(source: &Path, time_sec: f64, output: &Path) -> Result<(), FfmpegError> {
    if !(time_sec.is_finite() && time_sec >= 0.0) {
        return Err(FfmpegError::InvalidRange {
            start_sec: time_sec,
            end_sec: time_sec,
        });
    }
    let time = format!("{time_sec:.3}");
    run_to_file(source, output, |command| {
        command
            .args(["-ss", &time, "-i"])
            .arg(source)
            .args(["-frames:v", "1", "-vf", "scale=640:-2", "-q:v", "3"])
            .args(["-update", "1"]);
    })
}

/// Opis pliku i jego ścieżek; dla niepoprawnego pliku zawiera komunikat o błędzie.
fn read_header(source: &Path) -> Result<String, FfmpegError> {
    // ffmpeg kończy tę komendę błędem, bo nie ma pliku wynikowego, ale wypisuje nagłówek.
    let output = ffmpeg_command()
        .arg("-i")
        .arg(source)
        .stdin(Stdio::null())
        .output()
        .map_err(spawn_error)?;
    Ok(String::from_utf8_lossy(&output.stderr).into_owned())
}

/// Szuka linii `  Stream #0:0: Video: hevc (Main), …`.
fn is_hevc(header: &str) -> bool {
    header
        .lines()
        .any(|line| line.trim_start().starts_with("Stream #") && line.contains(": Video: hevc"))
}

/// Długość nagrania w sekundach. Plik bez niej w nagłówku (przerwane nagranie) jest
/// odczytywany do końca, co dla długiego meczu trwa dłużej.
pub fn media_duration(source: &Path) -> Result<f64, FfmpegError> {
    if let Some(seconds) = header_duration(&read_header(source)?) {
        return Ok(seconds);
    }

    let scan = ffmpeg_command()
        .args(["-loglevel", "error", "-nostats"])
        .args(["-progress", "pipe:1", "-i"])
        .arg(source)
        .args(["-map", "0:v:0", "-c", "copy", "-f", "null", "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(spawn_error)?;
    String::from_utf8_lossy(&scan.stdout)
        .lines()
        .rev()
        .find_map(|line| parse_timestamp(line.strip_prefix("out_time=")?))
        .filter(|seconds| *seconds > 0.0)
        .ok_or_else(|| FfmpegError::Failed(read_tail(scan.stderr.as_slice())))
}

/// Wybiera czas z linii `  Duration: 00:31:05.20, start: …`.
fn header_duration(header: &str) -> Option<f64> {
    header.lines().find_map(|line| {
        let (time, _) = line.trim().strip_prefix("Duration: ")?.split_once(',')?;
        parse_timestamp(time)
    })
}

/// Zamienia `HH:MM:SS.ułamek` na sekundy; `N/A` daje `None`.
fn parse_timestamp(text: &str) -> Option<f64> {
    let (hours, rest) = text.trim().split_once(':')?;
    let (minutes, seconds) = rest.split_once(':')?;
    let (hours, minutes): (f64, f64) = (hours.parse().ok()?, minutes.parse().ok()?);
    let seconds: f64 = seconds.parse().ok()?;
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

fn run_to_file(
    source: &Path,
    output: &Path,
    add_args: impl FnOnce(&mut Command),
) -> Result<(), FfmpegError> {
    let source_path = fs::canonicalize(source).map_err(|err| FfmpegError::SourceUnreadable {
        path: source.to_path_buf(),
        source: err,
    })?;
    if fs::canonicalize(output).is_ok_and(|output_path| output_path == source_path) {
        return Err(FfmpegError::OutputIsSource);
    }

    let mut command = ffmpeg_command();
    command.args(["-y", "-loglevel", "error"]);
    add_args(&mut command);
    let result = command
        .arg(output)
        .stdin(Stdio::null())
        .output()
        .map_err(spawn_error)?;
    if !result.status.success() {
        return Err(FfmpegError::Failed(read_tail(result.stderr.as_slice())));
    }
    // Dla czasu za końcem nagrania ffmpeg może zgłosić sukces, choć nic nie zapisał.
    match fs::metadata(output) {
        Ok(metadata) if metadata.len() > 0 => Ok(()),
        _ => Err(FfmpegError::EmptyResult),
    }
}

#[cfg(test)]
mod tests;
