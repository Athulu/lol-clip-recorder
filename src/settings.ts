import type { AppConfig } from "./types";

/** Wartości domyślne ze SPEC.md. Pusty folder backend zamienia na domyślny. */
export const DEFAULT_CONFIG: AppConfig = {
  resolution: "1920x1080",
  fps: 60,
  encoder: "h264_nvenc",
  audio_system: true,
  audio_mic: true,
  mic_device: "default",
  output_dir: "",
  seconds_before: 15,
  seconds_after: 10,
  merge_window: 10,
  track_ultimates: true,
  language: "pl",
};

export const MAX_SECONDS = 300;

export type SecondsField = "seconds_before" | "seconds_after" | "merge_window";

/** Backend przyjmuje tylko liczby całkowite, a puste pole formularza to `NaN`. */
export const isValidSeconds = (value: number) =>
  Number.isInteger(value) && value >= 0 && value <= MAX_SECONDS;

export const isValidConfig = (config: AppConfig) =>
  [config.seconds_before, config.seconds_after, config.merge_window].every(isValidSeconds);

/** Dokłada bieżącą wartość, gdy nie ma jej na liście, np. po ręcznej edycji `config.json`. */
export const withCurrent = <T>(options: T[], current: T): T[] =>
  options.includes(current) ? options : [...options, current];
