use super::*;
use tempfile::tempdir;

fn config() -> AppConfig {
    AppConfig {
        mic_device: "Mikrofon (USB)".to_string(),
        ..AppConfig::default()
    }
}

fn record_args(config: &AppConfig) -> Vec<String> {
    build_record_args(config, Path::new("match_1.mkv"))
        .unwrap()
        .into_iter()
        .map(|arg| arg.into_string().unwrap())
        .collect()
}

fn has(args: &[String], expected: &[&str]) -> bool {
    args.windows(expected.len())
        .any(|window| window == expected)
}

fn run(program: &str, args: &[&str], path: &Path) -> String {
    let output = Command::new(program).args(args).arg(path).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{stderr}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn prefers_ffmpeg_installed_with_app() {
    let dir = tempdir().unwrap();
    assert_eq!(ffmpeg_program(None), Path::new("ffmpeg"));
    assert_eq!(ffmpeg_program(Some(dir.path())), Path::new("ffmpeg"));

    let bundled = dir.path().join("ffmpeg").join("ffmpeg.exe");
    fs::create_dir_all(bundled.parent().unwrap()).unwrap();
    fs::write(&bundled, "").unwrap();
    assert_eq!(ffmpeg_program(Some(dir.path())), bundled);
}

/// Nagranie 5 s z obrazem i dwiema ścieżkami dźwięku.
fn synthetic_match(path: &Path) {
    #[rustfmt::skip]
    run("ffmpeg", &[
        "-loglevel", "error",
        "-f", "lavfi", "-i", "testsrc=size=320x240:rate=30",
        "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo",
        "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo",
        "-map", "0:v", "-map", "1:a", "-map", "2:a", "-t", "5",
        "-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "30", "-c:a", "aac",
    ], path);
}

fn probe(entries: &str, path: &Path) -> Vec<String> {
    let args = ["-v", "error", "-show_entries", entries, "-of", "csv=p=0"];
    run("ffprobe", &args, path)
        .lines()
        .map(|line| line.trim().trim_matches(',').to_string())
        .collect()
}

fn duration(path: &Path) -> f64 {
    probe("format=duration", path)[0].parse().unwrap()
}

fn stream_types(path: &Path) -> Vec<String> {
    probe("stream=codec_type", path)
}

#[test]
fn record_args_for_default_config() {
    let args = record_args(&config());

    assert!(has(&args, &["-c:v", "h264_nvenc"]));
    assert!(has(&args, &["-r", "60"]));
    assert!(has(&args, &["-g", "60"]));
    assert!(has(&args, &["-b:v", "7999k"]));
    assert!(args.iter().any(|arg| arg.contains("framerate=60,")));
    assert!(args.iter().any(|arg| arg.starts_with("scale=1920:1080:")));
    assert!(has(&args, &["-f", "matroska", "match_1.mkv"]));
}

#[test]
fn record_args_follow_resolution_fps_and_encoder() {
    for (resolution, scale, fps, encoder) in [
        ("1280x720", "scale=1280:720:", 30, "h264_amf"),
        ("2560x1440", "scale=2560:1440:", 60, "h264_qsv"),
        ("3840x2160", "scale=3840:2160:", 120, "h264_nvenc"),
        ("1920x1080", "scale=1920:1080:", 60, "hevc_nvenc"),
        ("1920x1080", "scale=1920:1080:", 60, "hevc_amf"),
        ("1920x1080", "scale=1920:1080:", 60, "hevc_qsv"),
    ] {
        let args = record_args(&AppConfig {
            resolution: resolution.to_string(),
            fps,
            encoder: encoder.to_string(),
            ..config()
        });
        let framerate = format!("framerate={fps},");
        assert!(has(&args, &["-c:v", encoder]));
        assert!(has(&args, &["-r", &fps.to_string()]));
        assert!(args.iter().any(|arg| arg.starts_with(scale)), "{args:?}");
        assert!(args.iter().any(|arg| arg.contains(&framerate)), "{args:?}");
    }
}

#[test]
fn direct_capture_skips_ram() {
    let direct_args = |encoder: &str, capture: Capture| -> Vec<String> {
        build_capture_args(&config(), encoder, capture, None, Path::new("match_1.mkv"))
            .unwrap()
            .into_iter()
            .map(|arg| arg.into_string().unwrap())
            .collect()
    };
    for (encoder, capture) in [
        ("h264_amf", Capture::Amf),
        ("h264_qsv", Capture::Qsv),
        ("hevc_nvenc", Capture::Nvenc),
        ("h264_nvenc", Capture::NvencOtherScreen),
    ] {
        assert!(Capture::direct_for(encoder).contains(&capture));
        let args = direct_args(encoder, capture);
        assert!(has(&args, &["-c:v", encoder]));
        assert!(!args.iter().any(|arg| arg.contains("hwdownload")));
        assert!(!args.iter().any(|arg| arg == "-vf"));
    }
    let other_screen = direct_args("h264_nvenc", Capture::NvencOtherScreen);
    assert!(has(&other_screen, &["-map", "[v]"]));
    assert!(has(&other_screen, &["-map", "1:a"]));
}

#[test]
fn direct_capture_needs_native_resolution() {
    let config = config();
    assert!(Capture::Amf.supports(&config, Some((1920, 1080))));
    assert!(!Capture::Amf.supports(&config, Some((2560, 1440))));
    assert!(!Capture::Amf.supports(&config, None));
    assert!(Capture::Ram.supports(&config, None));
}

#[test]
fn slow_capture_is_recognized() {
    let mut progress = Progress::default();
    for line in ["frame=240", "fps=60.0", "drop_frames=3", "progress=end"] {
        progress.read_line(line);
    }
    progress.elapsed = Duration::from_secs(4);
    assert!(progress.keeps_up(240));
    assert!(!Progress {
        dropped: 60,
        ..progress
    }
    .keeps_up(240));
    assert!(!Progress {
        frames: 100,
        ..progress
    }
    .keeps_up(240));
    let slow = Duration::from_secs(7);
    assert!(!Progress {
        elapsed: slow,
        ..progress
    }
    .keeps_up(240));
}

#[test]
fn unknown_encoder_fails_the_trial() {
    assert_eq!(try_encoder("h264_brak", || false), Trial::Fails);
    assert_eq!(try_encoder("libx264", || false), Trial::Works);
}

#[test]
fn quality_sets_bitrate_for_any_resolution() {
    for (quality, resolution, bitrate) in [
        (Quality::High, "1920x1080", "12441k"),
        (Quality::Balanced, "1920x1080", "7999k"),
        (Quality::Small, "1920x1080", "5996k"),
        (Quality::Balanced, "1280x720", "3555k"),
    ] {
        let args = record_args(&AppConfig {
            quality,
            resolution: resolution.to_string(),
            ..config()
        });
        assert!(has(&args, &["-b:v", bitrate]), "{args:?}");
    }
}

#[test]
fn hevc_clip_gets_compatible_tag() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("mecz.mkv");
    let clip = dir.path().join("klip.mp4");
    #[rustfmt::skip]
    run("ffmpeg", &[
        "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=30:duration=3",
        "-c:v", "libx265", "-x265-params", "log-level=error:keyint=30", "-pix_fmt", "yuv420p",
    ], &source);
    export_clip(&source, 1.0, 2.0, &clip).unwrap();
    assert_eq!(
        probe("stream=codec_name,codec_tag_string", &clip),
        ["hevc,hvc1"]
    );
}

#[test]
fn mixed_audio_comes_before_separate_tracks() {
    let args = record_args(&config());

    assert!(has(
        &args,
        &["-map", "[mix]", "-metadata:s:a:0", "title=Razem"]
    ));
    assert!(has(&args, &["-i", "audio=Mikrofon (USB)"]));
    assert!(has(&args, &["-i", &system_audio::pipe_path()]));
    assert!(has(&args, &["-map", "2:v"]));
    assert!(has(
        &args,
        &["-map", "1:a", "-metadata:s:a:1", "title=System"]
    ));
    assert!(has(
        &args,
        &["-map", "0:a", "-metadata:s:a:2", "title=Mikrofon"]
    ));
}

#[test]
fn mix_contains_both_sources_at_full_volume() {
    let dir = tempdir().unwrap();
    let output = dir.path().join("mix.wav");
    #[rustfmt::skip]
    run("ffmpeg", &[
        "-loglevel", "error",
        "-f", "lavfi", "-i", "sine=frequency=3000:sample_rate=44100:duration=2",
        "-f", "lavfi", "-i", "sine=frequency=300:sample_rate=48000:duration=2",
        "-filter_complex", &mix_graph(1, 0, None), "-map", "[mix]",
    ], &output);

    let level = |filter: &str| {
        let result = Command::new("ffmpeg")
            .args(["-hide_banner", "-i"])
            .arg(&output)
            .args(["-af", &format!("{filter},volumedetect"), "-f", "null", "-"])
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&result.stderr).into_owned();
        let (_, value) = log.split_once("mean_volume: ").unwrap();
        value
            .split_whitespace()
            .next()
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    // Sam `sine` ma średnio -21 dB, a zamiana mono na stereo odejmuje 3 dB.
    for filter in [
        "lowpass=f=900:p=2,lowpass=f=900",
        "highpass=f=1000:p=2,highpass=f=1000",
    ] {
        let volume = level(filter);
        assert!((-25.5..=-22.5).contains(&volume), "{filter}: {volume}");
    }
}

/// Nagrywa przez 5 s ekran, dźwięk systemowy i domyślny mikrofon do folderu tymczasowego.
#[test]
#[ignore = "wymaga pulpitu, GPU i mikrofonu: cargo test -- --ignored"]
fn records_real_microphone_into_the_mix() {
    let dir = tempdir().unwrap();
    let output = dir.path().join("match.mkv");
    let recorder = Recorder::start(&AppConfig::default(), &output).unwrap();
    assert!(recorder.microphone().is_some());
    thread::sleep(Duration::from_secs(5));
    recorder.stop().unwrap();

    assert_eq!(stream_types(&output), ["video", "audio", "audio", "audio"]);
    let mut ends = [0.0_f64; 4];
    for packet in probe("packet=stream_index,pts_time", &output) {
        let (stream, time) = packet.split_once(',').unwrap();
        let end = &mut ends[stream.parse::<usize>().unwrap()];
        *end = end.max(time.parse().unwrap());
    }
    for end in ends {
        assert!((end - ends[0]).abs() < 0.5, "{ends:?}");
    }
    for track in 0..3 {
        let result = Command::new("ffmpeg")
            .args(["-hide_banner", "-i"])
            .arg(&output)
            .args(["-map", &format!("0:a:{track}"), "-af", "volumedetect"])
            .args(["-f", "null", "-"])
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&result.stderr).into_owned();
        let volume = log.lines().filter(|line| line.contains("_volume:"));
        eprintln!("{track}: {}", volume.collect::<Vec<_>>().join(" "));
    }
}

#[test]
fn disabled_audio_is_left_out() {
    let mic_only = record_args(&AppConfig {
        audio_system: false,
        ..config()
    });
    assert!(has(&mic_only, &["-map", "1:v"]));
    assert!(has(
        &mic_only,
        &["-map", "0:a", "-metadata:s:a:0", "title=Mikrofon"]
    ));
    assert!(!mic_only.contains(&system_audio::pipe_path()));

    let silent = record_args(&AppConfig {
        audio_system: false,
        audio_mic: false,
        ..config()
    });
    assert!(has(&silent, &["-map", "0:v"]));
    assert!(!silent.iter().any(|arg| arg == "dshow" || arg == "-c:a"));
}

#[test]
fn invalid_config_is_rejected() {
    let bad_resolution = |resolution: &str| AppConfig {
        resolution: resolution.to_string(),
        ..config()
    };
    for config in [
        bad_resolution("1920"),
        bad_resolution("0x1080"),
        bad_resolution("1921x1080"),
        bad_resolution("1920x1080,crop=1"),
        AppConfig { fps: 0, ..config() },
        AppConfig {
            encoder: "mpeg2".to_string(),
            ..config()
        },
    ] {
        let result = build_record_args(&config, Path::new("out.mkv"));
        assert!(matches!(result, Err(FfmpegError::InvalidConfig(_))));
    }
}

#[test]
fn audio_devices_are_parsed_from_listing() {
    let listing = r#"
[in#0 @ 01] "Integrated Camera" (video)
[in#0 @ 01]   Alternative name "@device_pnp_\\?\usb#vid_13d3"
[in#0 @ 01] "Mikrofon zestawu słuchawkowego (Razer Kraken 7.1 V2)" (audio)
[in#0 @ 01]   Alternative name "@device_cm_{33D9A762}\wave_{0A801ECE}"
[in#0 @ 01] "Zestaw mikrofonów (Realtek(R) Audio)" (audio)
Error opening input file dummy.
"#;
    assert_eq!(
        parse_audio_devices(listing),
        [
            "Mikrofon zestawu słuchawkowego (Razer Kraken 7.1 V2)",
            "Zestaw mikrofonów (Realtek(R) Audio)"
        ]
    );
}

#[test]
fn microphone_choice() {
    let available = ["A".to_string(), "B".to_string()];
    let choose = |wanted: &str, default: Option<&str>| {
        choose_microphone(wanted, &available, || default.map(str::to_string))
    };
    assert_eq!(choose("default", Some("B")).as_deref(), Some("B"));
    assert_eq!(choose("default", Some("X")).as_deref(), Some("A"));
    assert_eq!(choose("", None).as_deref(), Some("A"));
    assert_eq!(choose("B", Some("A")).as_deref(), Some("B"));
    assert_eq!(choose("Odłączony", Some("A")), None);
    assert_eq!(choose_microphone("default", &[], || None), None);
}

#[test]
fn clip_is_cut_from_synthetic_match() {
    let dir = tempdir().unwrap();
    // Polskie znaki i spacja sprawdzają przekazywanie ścieżek.
    let source = dir.path().join("mecz żółw.mkv");
    let clip = dir.path().join("klip żółw.mp4");
    synthetic_match(&source);

    export_clip(&source, 1.0, 3.0, &clip).unwrap();

    assert!(fs::metadata(&clip).unwrap().len() > 0);
    let length = duration(&clip);
    assert!((1.8..=2.2).contains(&length), "{length}");
    assert_eq!(stream_types(&clip), ["video", "audio", "audio"]);
}

#[test]
fn invalid_clip_requests_are_rejected() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("match.mkv");
    let clip = dir.path().join("clip.mp4");
    fs::write(&source, "to nie jest wideo").unwrap();

    for (start, end) in [(3.0, 1.0), (1.0, 1.0), (-1.0, 2.0), (0.0, f64::NAN)] {
        assert!(matches!(
            export_clip(&source, start, end, &clip),
            Err(FfmpegError::InvalidRange { .. })
        ));
    }
    for (input, output) in [
        (&dir.path().join("brak.mkv"), &clip),
        (&source, &source),
        (&source, &clip),
    ] {
        assert!(matches!(
            export_clip(input, 0.0, 1.0, output),
            Err(FfmpegError::Failed(_)
                | FfmpegError::SourceUnreadable { .. }
                | FfmpegError::OutputIsSource)
        ));
    }
    assert_eq!(fs::read_to_string(&source).unwrap(), "to nie jest wideo");
}

#[test]
fn thumbnail_is_created_within_the_recording_only() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("match.mkv");
    let thumbnail = dir.path().join("match.jpg");
    synthetic_match(&source);

    generate_thumbnail(&source, 2.0, &thumbnail).unwrap();
    assert!(fs::read(&thumbnail).unwrap().starts_with(&[0xFF, 0xD8]));

    let missing = dir.path().join("missing.jpg");
    assert!(generate_thumbnail(&source, 60.0, &missing).is_err());
}

/// Argumenty nagrania ze źródła syntetycznego w tempie rzeczywistym.
fn synthetic_record_args(output: &Path) -> Vec<OsString> {
    #[rustfmt::skip]
    let args = [
        "-re", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=30",
        "-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency",
        "-f", "matroska",
    ];
    let mut args: Vec<OsString> = args.iter().map(OsString::from).collect();
    args.push(output.into());
    args
}

#[test]
fn recorder_stops_cleanly_on_q() {
    let dir = tempdir().unwrap();
    let output = dir.path().join("match.mkv");

    let mut recorder =
        Recorder::spawn(&synthetic_record_args(&output), &output, None, None).unwrap();
    assert!(recorder.is_running());
    thread::sleep(Duration::from_secs(1));

    assert_eq!(recorder.stop().unwrap(), output);
    // Czas trwania trafia do nagłówka dopiero przy poprawnym domknięciu pliku.
    assert!(duration(&output) >= 0.9);
}

#[test]
fn dropped_recorder_closes_the_file() {
    let dir = tempdir().unwrap();
    let output = dir.path().join("match.mkv");
    drop(Recorder::spawn(&synthetic_record_args(&output), &output, None, None).unwrap());
    assert!(duration(&output) > 0.0);
}

#[test]
fn recorder_reports_why_ffmpeg_failed_and_keeps_existing_file() {
    let dir = tempdir().unwrap();
    let output = dir.path().join("match.mkv");
    fs::write(&output, "poprzednie nagranie").unwrap();

    let result = Recorder::spawn(&synthetic_record_args(&output), &output, None, None);

    match result.err() {
        Some(FfmpegError::Failed(message)) => {
            assert!(message.contains("already exists"), "{message}")
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::read_to_string(&output).unwrap(), "poprzednie nagranie");
}

/// Nagrywa przez 4 s prawdziwy ekran i dźwięk systemowy (bez mikrofonu) do folderu
/// tymczasowego, odtwarzając prawie niesłyszalny ton. `LOL_CLIP_ENCODER` wybiera enkoder inny
/// niż domyślny, a `LOL_CLIP_CAPTURE` (np. `nvenc_other_screen`) drogę klatek inną niż przez RAM.
#[test]
#[ignore = "wymaga pulpitu i GPU: cargo test -- --ignored"]
fn records_real_desktop_with_system_audio() {
    let dir = tempdir().unwrap();
    let output = dir.path().join("match.mkv");
    let mut config = AppConfig {
        audio_mic: false,
        ..AppConfig::default()
    };
    if let Ok(encoder) = std::env::var("LOL_CLIP_ENCODER") {
        config.encoder = encoder;
    }

    let recorder = match std::env::var("LOL_CLIP_CAPTURE") {
        Ok(capture) => {
            let method = Method {
                encoder: config.encoder.replace(AUTO_ENCODER, SUPPORTED_ENCODERS[0]),
                capture: serde_json::from_value(capture.into()).unwrap(),
            };
            Recorder::start_with(&config, &[method], &output).unwrap()
        }
        Err(_) => Recorder::start(&config, &output).unwrap(),
    };
    assert_eq!(recorder.microphone(), None);
    #[rustfmt::skip]
    let tone = Command::new("ffplay").args([
        "-loglevel", "error", "-nodisp", "-autoexit",
        "-f", "lavfi", "-i", "sine=frequency=440:duration=2,volume=0.02",
    ]).status().unwrap();
    assert!(tone.success());
    thread::sleep(Duration::from_secs(2));
    recorder.stop().unwrap();

    let length = duration(&output);
    assert!((3.5..=9.0).contains(&length), "{length}");
    assert_eq!(stream_types(&output), ["video", "audio"]);

    let samples = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-i"])
        .arg(&output)
        .args(["-map", "0:a", "-f", "s16le", "-"])
        .output()
        .unwrap()
        .stdout;
    let peak = samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|sample| i16::from_le_bytes(*sample).unsigned_abs())
        .max();
    assert!(peak > Some(5), "nagrała się cisza: {peak:?}");

    // Obie ścieżki muszą kończyć się niemal równocześnie, także gdy nic nie gra.
    let mut ends = [0.0_f64; 2];
    for packet in probe("packet=stream_index,pts_time", &output) {
        let (stream, time) = packet.split_once(',').unwrap();
        let end = &mut ends[stream.parse::<usize>().unwrap()];
        *end = end.max(time.parse().unwrap());
    }
    assert!((ends[0] - ends[1]).abs() < 0.5, "{ends:?}");
}

#[test]
fn duration_is_read_also_from_interrupted_recording() {
    let dir = tempdir().unwrap();
    let complete = dir.path().join("match.mkv");
    synthetic_match(&complete);
    assert!((media_duration(&complete).unwrap() - 5.0).abs() < 0.2);

    // Nagranie zabite w trakcie nie ma długości w nagłówku.
    let interrupted = dir.path().join("przerwane.mkv");
    let mut args = synthetic_record_args(&interrupted);
    // Mały obraz testowy długo czekałby w buforach, inaczej niż prawdziwe nagranie.
    let flush = ["-g", "15", "-flush_packets", "1"].map(OsString::from);
    args.splice(args.len() - 1..args.len() - 1, flush);
    let mut recorder = Recorder::spawn(&args, &interrupted, None, None).unwrap();
    thread::sleep(Duration::from_secs(2));
    recorder.kill();
    let length = media_duration(&interrupted).unwrap();
    assert!((0.5..=4.0).contains(&length), "{length}");

    let invalid = dir.path().join("match.txt");
    fs::write(&invalid, "to nie jest wideo").unwrap();
    assert!(media_duration(&invalid).is_err());
}

const CRASH_OUTPUT: &str = "LOL_CLIP_CRASH_OUTPUT";

/// Udaje aplikację zabitą w trakcie nagrywania; bez zmiennej środowiskowej nic nie robi.
#[test]
#[ignore = "proces pomocniczy testu killed_app_takes_ffmpeg_with_it"]
fn crashing_app() {
    let Some(output) = std::env::var_os(CRASH_OUTPUT).map(PathBuf::from) else {
        return;
    };
    let _recorder = Recorder::spawn(&synthetic_record_args(&output), &output, None, None).unwrap();
    fs::write(output.with_extension("ready"), "").unwrap();
    thread::sleep(Duration::from_secs(60));
}

#[test]
fn killed_app_takes_ffmpeg_with_it() {
    let dir = tempdir().unwrap();
    let output = dir.path().join("match.mkv");
    let mut app = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "ffmpeg::tests::crashing_app", "--ignored"])
        .env(CRASH_OUTPUT, &output)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !output.with_extension("ready").exists() {
        assert!(Instant::now() < deadline, "nagrywanie nie ruszyło");
        thread::sleep(WAIT_INTERVAL);
    }
    // Windows nie pozwala usunąć pliku, dopóki ffmpeg go zapisuje.
    assert!(fs::remove_file(&output).is_err());

    app.kill().unwrap();
    app.wait().unwrap();

    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::remove_file(&output).is_err() {
        assert!(Instant::now() < deadline, "ffmpeg nadal nagrywa");
        thread::sleep(WAIT_INTERVAL);
    }
}

#[test]
fn late_input_keeps_its_place_on_the_common_clock() {
    let dir = tempdir().unwrap();
    let output = dir.path().join("late.wav");
    // Wejście rusza 2 s po chwili, która ma być początkiem pliku.
    let epoch = UNIX_EPOCH.elapsed().unwrap() - Duration::from_secs(2);
    #[rustfmt::skip]
    run("ffmpeg", &[
        "-loglevel", "error", "-re",
        "-f", "lavfi", "-i", "sine=frequency=300:sample_rate=44100:duration=1",
        "-af", &audio_filter(Some(epoch)),
    ], &output);

    let length = duration(&output);
    assert!((2.5..=4.0).contains(&length), "{length}");
}

#[test]
fn video_and_microphone_share_the_clock() {
    let epoch = Some(Duration::from_secs(1_000));
    for capture in [
        Capture::Ram,
        Capture::Amf,
        Capture::Nvenc,
        Capture::NvencOtherScreen,
    ] {
        let args = build_capture_args(&config(), "h264_nvenc", capture, epoch, Path::new("m.mkv"));
        let args: Vec<_> = args
            .unwrap()
            .into_iter()
            .map(|arg| arg.into_string().unwrap())
            .collect();
        let count = |text: &str| args.iter().filter(|arg| arg.contains(text)).count();
        assert_eq!(count("T+ld(0)-1000.000000)/TB',aresample"), 2, "{args:?}");
        assert_eq!(count("setpts='st(0"), 3, "{args:?}");
    }
}
