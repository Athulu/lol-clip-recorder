import type { AppConfig, EventType, Quality } from "./types";

/** Enkoder wybierany przez aplikację na podstawie prób. */
export const AUTO_ENCODER = "auto";

const ENCODER_NAMES: Record<string, string> = {
  h264_nvenc: "NVIDIA (NVENC)",
  h264_amf: "AMD (AMF)",
  h264_qsv: "Intel (Quick Sync)",
  hevc_nvenc: "NVIDIA (NVENC), HEVC",
  hevc_amf: "AMD (AMF), HEVC",
  hevc_qsv: "Intel (Quick Sync), HEVC",
};

export const encoderName = (encoder: string) => ENCODER_NAMES[encoder] ?? encoder;

/** Dopóki próby trwają, backend nie zna działających enkoderów, więc widać wszystkie. */
export const encoderOptions = (available: string[], current: string) =>
  withCurrent(
    [AUTO_ENCODER, ...(available.length > 0 ? available : Object.keys(ENCODER_NAMES))],
    current,
  );

/** Wartości domyślne ze SPEC.md. Pusty folder backend zamienia na domyślny. */
export const DEFAULT_CONFIG: AppConfig = {
  resolution: "1920x1080",
  fps: 60,
  encoder: AUTO_ENCODER,
  audio_system: true,
  audio_mic: true,
  mic_device: "default",
  output_dir: "",
  clips_dir: "",
  seconds_before: 15,
  seconds_after: 10,
  merge_window: 10,
  track_ultimates: true,
  language: "en",
  recording_mode: "actions",
  keep_events: [
    "ChampionKill",
    "Assist",
    "Death",
    "DragonKill",
    "ElderKill",
    "BaronKill",
    "TurretKilled",
    "UltimateUsed",
  ],
  replay_hotkey: "Ctrl+F3",
  replay_seconds: 15,
  quality: "balanced",
};

/** Ten sam folder co w `AppConfig::starred_dir` w src-tauri/src/models.rs. */
export function defaultClipsDir(outputDir: string): string {
  const folder = outputDir.replace(/[\\/]+$/, "");
  return /^[a-z]:$/i.test(folder) ? `${folder}\\Moje klipy` : `${folder} - moje klipy`;
}

/** Akcje wybierane razem w ustawieniu „Zachowuj akcje”. */
export const KEEP_GROUPS = {
  kills: ["ChampionKill"],
  assists: ["Assist"],
  deaths: ["Death"],
  turrets: ["TurretKilled"],
  objectives: ["DragonKill", "ElderKill", "BaronKill"],
  ultimates: ["UltimateUsed"],
} satisfies Record<string, EventType[]>;

export type KeepGroup = keyof typeof KEEP_GROUPS;

export const keepsGroup = (kept: EventType[], group: KeepGroup) =>
  KEEP_GROUPS[group].every((type) => kept.includes(type));

export function toggleGroup(kept: EventType[], group: KeepGroup, checked: boolean): EventType[] {
  const types: EventType[] = KEEP_GROUPS[group];
  const others = kept.filter((type) => !types.includes(type));
  return checked ? [...others, ...types] : others;
}

/** Bity na piksel, takie same jak w `build_record_args` w src-tauri/src/ffmpeg.rs. */
const BITS_PER_PIXEL: Record<Quality, number> = { high: 0.1, balanced: 0.0643, small: 0.0482 };
const AUDIO_TRACK_BPS = 160_000;

export const QUALITIES = Object.keys(BITS_PER_PIXEL) as Quality[];

/** Przybliżony rozmiar godziny nagrania w GB. */
export function hourSize(config: AppConfig, quality: Quality): number {
  const [width, height] = config.resolution.split("x").map(Number);
  // Przy obu źródłach dochodzi trzecia ścieżka, na której słychać je razem.
  const tracks = [0, 1, 3][Number(config.audio_system) + Number(config.audio_mic)];
  const video = width * height * config.fps * BITS_PER_PIXEL[quality];
  return ((video + tracks * AUDIO_TRACK_BPS) * 3600) / 8 / 1e9;
}

export const MAX_SECONDS = 300;

export type SecondsField = "seconds_before" | "seconds_after" | "merge_window";

/** Backend przyjmuje tylko liczby całkowite, a puste pole formularza to `NaN`. */
export const isValidSeconds = (value: number) =>
  Number.isInteger(value) && value >= 0 && value <= MAX_SECONDS;

export const MIN_REPLAY_SECONDS = 5;
export const MAX_REPLAY_SECONDS = 120;

export const isValidReplaySeconds = (value: number) =>
  Number.isInteger(value) && value >= MIN_REPLAY_SECONDS && value <= MAX_REPLAY_SECONDS;

/** Pomija niedokończone liczby, np. puste pole, więc w pliku zostaje poprzednia wartość. */
export function validChange(change: Partial<AppConfig>): Partial<AppConfig> {
  const result = { ...change };
  for (const field of ["seconds_before", "seconds_after", "merge_window"] as const) {
    if (!isValidSeconds(result[field] ?? 0)) delete result[field];
  }
  if (!isValidReplaySeconds(result.replay_seconds ?? MIN_REPLAY_SECONDS)) delete result.replay_seconds;
  return result;
}

/** Dokłada bieżącą wartość, gdy nie ma jej na liście, np. po ręcznej edycji `config.json`. */
export const withCurrent = <T>(options: T[], current: T): T[] =>
  options.includes(current) ? options : [...options, current];
