import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppConfig, ErrorInfo, MatchMetadata } from "./types";

// Komendy z src-tauri/src/commands.rs. Odrzucają obietnicę błędem `ErrorInfo`.

/** Komunikaty ze startu aplikacji, np. z przenoszenia nagrań. Każdy jest zwracany raz. */
export const takeStartupNotices = () => invoke<ErrorInfo[]>("take_startup_notices");
export const getConfig = () => invoke<AppConfig>("get_config");
export const saveConfig = (config: AppConfig) => invoke<void>("save_config", { config });
export const listAudioDevices = () => invoke<string[]>("list_audio_devices");
export const listMatches = () => invoke<MatchMetadata[]>("list_matches");
export const deleteMatch = (id: string) => invoke<void>("delete_match", { id });
/** Zwraca ścieżkę zapisanego klipu. */
export const exportClip = (id: string, startSec: number, endSec: number) =>
  invoke<string>("export_clip", { id, startSec, endSec });

export const fileUrl = (path: string) => convertFileSrc(path);

/** Nasłuchuje zdarzenia z backendu i zwraca funkcję kończącą nasłuch. */
function subscribe<T>(name: string, handler: (payload: T) => void): () => void {
  const unlisten = listen<T>(name, (event) => handler(event.payload));
  unlisten.catch((error) => console.error(error));
  return () => {
    unlisten.then((stop) => stop()).catch(() => {});
  };
}

export const onMatchSaved = (handler: () => void) => subscribe<null>("match-saved", handler);
export const onRecordingError = (handler: (error: ErrorInfo) => void) =>
  subscribe<ErrorInfo>("recording-error", handler);
