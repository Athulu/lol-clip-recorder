// Odpowiedniki struktur z src-tauri/src/models.rs. Zmiany wprowadzaj w obu plikach.

export interface AppConfig {
  resolution: string;
  fps: number;
  encoder: string;
  audio_system: boolean;
  audio_mic: boolean;
  mic_device: string;
  output_dir: string;
  /** Pusty oznacza folder obok `output_dir`, patrz `defaultClipsDir`. */
  clips_dir: string;
  seconds_before: number;
  seconds_after: number;
  merge_window: number;
  track_ultimates: boolean;
  language: Language;
  recording_mode: RecordingMode;
  /** Akcje, dla których tryb „Tylko akcje” zostawia powtórkę. */
  keep_events: EventType[];
  replay_hotkey: string;
  replay_seconds: number;
  quality: Quality;
}

export interface EncoderInfo {
  /** Puste, dopóki trwa sprawdzanie. */
  available: string[];
  /** Enkoder, którego użyje `auto`. */
  automatic: string | null;
}

export interface UpdateInfo {
  /** Numer nowszej wersji albo `null`, gdy zainstalowana jest najnowsza. */
  available: string | null;
}

export type Quality = "high" | "balanced" | "small";

export type Language = "pl" | "en";

/** Błąd z backendu; tekst daje `errorText`. */
export interface ErrorInfo {
  code: string;
  params: Record<string, string>;
}

export type EventType =
  | "ChampionKill"
  | "Assist"
  | "Death"
  | "DragonKill"
  | "ElderKill"
  | "BaronKill"
  | "TurretKilled"
  | "UltimateUsed";

export interface GameEvent {
  id: number;
  time_sec: number;
  event_type: EventType;
  stolen: boolean;
  label: string;
}

export interface ClipWindow {
  start_sec: number;
  end_sec: number;
  events: GameEvent[];
  /** `manual` to powtórka zapisana klawiszem. */
  kind: "auto" | "manual";
  file: string | null;
  /** Pełna ścieżka pliku powtórki, jeśli istnieje. */
  path?: string;
}

export type RecordingMode = "full" | "actions";

/** Klip wycięty ręcznie albo powtórka zapisana klawiszem. */
export interface ClipInfo {
  id: string;
  file: string;
  path: string;
  thumbnail_path: string | null;
  champion: string;
  created_at: string;
  hotkey: boolean;
  /** Fragment meczu; brak, gdy nazwa pliku została zmieniona ręcznie. */
  start_sec: number | null;
  end_sec: number | null;
}

export interface MatchMetadata {
  id: string;
  /** Puste, gdy z meczu zostały same powtórki. */
  video_path: string;
  thumbnail_path: string | null;
  champion: string;
  kda: string;
  duration_sec: number;
  created_at: string;
  events: GameEvent[];
  clip_windows: ClipWindow[];
  recording_mode: RecordingMode;
}
