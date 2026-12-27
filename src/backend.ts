import { getVersion } from "@tauri-apps/api/app";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppConfig,
  ClipInfo,
  EncoderInfo,
  ErrorInfo,
  MatchMetadata,
  UpdateInfo,
} from "./types";

// Komendy z src-tauri/src/commands.rs. Odrzucają obietnicę błędem `ErrorInfo`.

/** Komunikaty ze startu aplikacji, np. z przenoszenia nagrań. Każdy jest zwracany raz. */
export const takeStartupNotices = () => invoke<ErrorInfo[]>("take_startup_notices");
export const getConfig = () => invoke<AppConfig>("get_config");
export const saveConfig = (config: AppConfig) => invoke<void>("save_config", { config });
export const listAudioDevices = () => invoke<string[]>("list_audio_devices");
export const getEncoders = () => invoke<EncoderInfo>("get_encoders");
export const appVersion = () => getVersion();
export const checkUpdate = () => invoke<UpdateInfo>("check_update");
/** Po pobraniu zamyka aplikację. Zwraca `false`, gdy nowszej wersji nie ma. */
export const installUpdate = () => invoke<boolean>("install_update");
export const listMatches = () => invoke<MatchMetadata[]>("list_matches");
export const deleteMatch = (id: string) => invoke<void>("delete_match", { id });
/** Zwraca ścieżkę zapisanego klipu. */
export const exportClip = (id: string, startSec: number, endSec: number) =>
  invoke<string>("export_clip", { id, startSec, endSec });

/** Zapisuje okno akcji jako plik i zwraca aktualne dane meczu. */
export const saveReplay = (id: string, index: number) =>
  invoke<MatchMetadata>("save_replay", { id, index });
export const listClips = () => invoke<ClipInfo[]>("list_clips");
export const deleteClip = (id: string, file: string) => invoke<void>("delete_clip", { id, file });

// Otwierają Eksplorator z zaznaczonym plikiem.
export const revealMatch = (id: string) => invoke<void>("reveal_match", { id });
export const revealReplay = (id: string, index: number) =>
  invoke<void>("reveal_replay", { id, index });
export const revealClip = (id: string, file: string) => invoke<void>("reveal_clip", { id, file });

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
/** Okno schowało się do zasobnika. */
export const onWindowHidden = (handler: () => void) => subscribe<null>("window-hidden", handler);
export const onEncodersChanged = (handler: () => void) =>
  subscribe<null>("encoders-changed", handler);
export const onUpdateProgress = (handler: (percent: number) => void) =>
  subscribe<number>("update-progress", handler);
export const onRecordingError = (handler: (error: ErrorInfo) => void) =>
  subscribe<ErrorInfo>("recording-error", handler);
