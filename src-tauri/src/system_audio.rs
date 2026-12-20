//! Dźwięk systemowy (WASAPI loopback) podawany do ffmpeg przez nazwany potok.
//!
//! ffmpeg na Windows nie ma wejścia WASAPI, a urządzenia typu „Stereo Mix” zwykle nie istnieją.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tokio::io::AsyncWriteExt;
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use wasapi::{
    AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode,
    WasapiError, WaveFormat,
};

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u16 = 2;
const BYTES_PER_FRAME: usize = 2 * CHANNELS as usize;

const POLL_INTERVAL: Duration = Duration::from_millis(10);
const DEVICE_CHECK_INTERVAL: Duration = Duration::from_secs(1);
/// Bufor WASAPI (1 s w jednostkach 100 ns).
const CAPTURE_BUFFER_HNS: i64 = 10_000_000;
/// Około 5 s dźwięku, aby zapis nie czekał, zanim ffmpeg zacznie czytać.
const PIPE_BUFFER_BYTES: u32 = 1 << 20;
/// Dopuszczalna różnica między liczbą próbek a zegarem (50 ms).
const MAX_DRIFT_FRAMES: i64 = SAMPLE_RATE as i64 / 20;

/// Potok jest jeden na proces, bo aplikacja nagrywa najwyżej jeden mecz naraz.
pub fn pipe_path() -> String {
    format!(r"\\.\pipe\lol-clip-recorder-{}", std::process::id())
}

/// Wątek wysyłający dźwięk; kończy się po `drop` albo gdy ffmpeg zamknie potok.
pub struct SystemAudio {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SystemAudio {
    /// Wraca, gdy potok istnieje i ffmpeg może się z nim połączyć. Pierwsza próbka odpowiada
    /// chwili `started`, a czas do otwarcia urządzenia wypełnia cisza.
    pub fn start(started: Instant) -> io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_in_thread = Arc::clone(&stop);
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("system-audio".to_string())
            .spawn(move || run(started, &stop_in_thread, &ready_tx))?;
        let audio = Self {
            stop,
            thread: Some(thread),
        };
        ready_rx
            .recv()
            .unwrap_or_else(|_| Err(io::Error::other("wątek dźwięku zakończył się")))?;
        Ok(audio)
    }
}

impl Drop for SystemAudio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(started: Instant, stop: &AtomicBool, ready: &mpsc::Sender<io::Result<()>>) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            let _ = ready.send(Err(err));
            return;
        }
    };
    runtime.block_on(async {
        let pipe = ServerOptions::new()
            .access_inbound(false)
            .first_pipe_instance(true)
            .out_buffer_size(PIPE_BUFFER_BYTES)
            .create(pipe_path());
        let pipe = match pipe {
            Ok(pipe) => pipe,
            Err(err) => {
                let _ = ready.send(Err(err));
                return;
            }
        };
        let _ = ready.send(Ok(()));
        tokio::select! {
            // Błąd zapisu oznacza, że ffmpeg zamknął potok, czyli nagranie się skończyło.
            _ = stream(pipe, started) => {}
            _ = wait_for_stop(stop) => {}
        }
    });
}

async fn wait_for_stop(stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

/// Wysyła dźwięk w tempie zegara. Loopback milczy, gdy nic nie gra, a ffmpeg liczy czas
/// z liczby próbek, więc luki wypełnia cisza.
async fn stream(mut pipe: NamedPipeServer, started: Instant) -> io::Result<()> {
    pipe.connect().await?;

    // Wynik nie ma znaczenia: przy braku COM przechwytywanie się nie otworzy i popłynie cisza.
    let _ = wasapi::initialize_mta();
    let mut sent_frames: i64 = 0;
    let mut capture: Option<LoopbackCapture> = None;
    let mut last_device_check: Option<Instant> = None;
    let mut samples = VecDeque::new();

    loop {
        // Podłączenie słuchawek w trakcie meczu zmienia domyślne urządzenie.
        if last_device_check.is_none_or(|at| at.elapsed() >= DEVICE_CHECK_INTERVAL) {
            last_device_check = Some(Instant::now());
            if !capture.as_ref().is_some_and(LoopbackCapture::is_current) {
                capture = LoopbackCapture::open().ok();
            }
        }
        if capture
            .as_ref()
            .is_some_and(|capture| capture.read(&mut samples).is_err())
        {
            capture = None;
        }

        let captured = (samples.len() / BYTES_PER_FRAME) as i64;
        let expected = (started.elapsed().as_secs_f64() * f64::from(SAMPLE_RATE)) as i64;
        let frames = frames_to_send(expected, sent_frames, captured);
        samples.resize(frames as usize * BYTES_PER_FRAME, 0);
        pipe.write_all(samples.make_contiguous()).await?;
        samples.clear();
        sent_frames += frames;

        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

/// Ile ramek wysłać: zwykle tyle, ile przechwycono. Przy opóźnieniu większym niż
/// `MAX_DRIFT_FRAMES` uzupełnia do zegara, a przy wyprzedzeniu ucina nadmiar.
fn frames_to_send(expected: i64, sent: i64, captured: i64) -> i64 {
    let missing = (expected - sent).max(0);
    if missing > captured + MAX_DRIFT_FRAMES {
        missing
    } else {
        captured.min(missing + MAX_DRIFT_FRAMES)
    }
}

struct LoopbackCapture {
    device_id: String,
    client: AudioClient,
    capture: AudioCaptureClient,
}

impl LoopbackCapture {
    fn open() -> Result<Self, WasapiError> {
        let device = DeviceEnumerator::new()?.get_default_device(Direction::Render)?;
        let mut client = device.get_iaudioclient()?;
        let format = WaveFormat::new(
            16,
            16,
            SampleType::Int,
            SAMPLE_RATE as usize,
            CHANNELS as usize,
            None,
        );
        // Urządzenie wyjściowe otwarte w kierunku `Capture` oznacza loopback.
        client.initialize_client(
            &format,
            Direction::Capture,
            StreamMode::PollingShared {
                autoconvert: true,
                buffer_duration_hns: CAPTURE_BUFFER_HNS,
            },
            None,
        )?;
        let capture = client.get_audiocaptureclient()?;
        client.start_stream()?;
        Ok(Self {
            device_id: device.get_id()?,
            client,
            capture,
        })
    }

    fn is_current(&self) -> bool {
        DeviceEnumerator::new()
            .and_then(|devices| devices.get_default_device(Direction::Render))
            .and_then(|device| device.get_id())
            .is_ok_and(|id| id == self.device_id)
    }

    fn read(&self, samples: &mut VecDeque<u8>) -> Result<(), WasapiError> {
        while self
            .capture
            .get_next_packet_size()?
            .is_some_and(|frames| frames > 0)
        {
            self.capture.read_from_device_to_deque(samples)?;
        }
        Ok(())
    }
}

impl Drop for LoopbackCapture {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}

/// Nazwa domyślnego mikrofonu Windows; ta sama, którą pokazuje dshow.
pub fn default_microphone() -> Option<String> {
    // Osobny wątek, aby nie zmieniać trybu COM wątku wywołującego.
    thread::spawn(|| {
        wasapi::initialize_mta().ok().ok()?;
        DeviceEnumerator::new()
            .and_then(|devices| devices.get_default_device(Direction::Capture))
            .and_then(|device| device.get_friendlyname())
            .ok()
    })
    .join()
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_audio_passes_through_while_in_sync() {
        assert_eq!(frames_to_send(48_000, 47_520, 480), 480);
        assert_eq!(frames_to_send(48_000, 48_000, 480), 480);
    }

    #[test]
    fn silence_fills_gaps_only_after_the_drift_limit() {
        assert_eq!(frames_to_send(2_400, 0, 0), 0);
        assert_eq!(frames_to_send(2_401, 0, 0), 2_401);
        assert_eq!(frames_to_send(48_000, 0, 480), 48_000);
    }

    #[test]
    fn audio_ahead_of_the_clock_is_trimmed() {
        assert_eq!(frames_to_send(48_000, 48_000, 10_000), 2_400);
        assert_eq!(frames_to_send(48_000, 60_000, 480), 480);
    }
}
