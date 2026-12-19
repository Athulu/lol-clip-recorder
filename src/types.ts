// Odpowiedniki struktur z src-tauri/src/models.rs. Zmiany wprowadzaj w obu plikach.

export interface AppConfig {
  resolution: string;
  fps: number;
  encoder: string;
  audio_system: boolean;
  audio_mic: boolean;
  mic_device: string;
  output_dir: string;
  seconds_before: number;
  seconds_after: number;
  merge_window: number;
  track_ultimates: boolean;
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
}

export interface MatchMetadata {
  id: string;
  video_path: string;
  thumbnail_path: string | null;
  champion: string;
  kda: string;
  duration_sec: number;
  created_at: string;
  events: GameEvent[];
  clip_windows: ClipWindow[];
}
