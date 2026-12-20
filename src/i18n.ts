import type { EventType, GameEvent, Language } from "./types";

// Brak tłumaczenia w `en` jest błędem typów, więc przerywa `npm run build`.
// Klucze `error.*` odpowiadają kodom `ErrorInfo` z src-tauri.

const pl = {
  "nav.label": "Widoki",
  "nav.history": "Historia",
  "nav.settings": "Ustawienia",
  close: "Zamknij",
  cancel: "Anuluj",
  undo: "Cofnij",
  delete: "Usuń",
  deleting: "Usuwanie…",
  loading: "Wczytywanie…",
  retry: "Spróbuj ponownie",
  refresh: "Odśwież",
  reveal: "Pokaż w folderze",
  saveAndReveal: "Zapisz i pokaż w folderze",
  "recording.problem": "Problem z nagrywaniem: {error}",

  "event.ChampionKill": "Kill",
  "event.Assist": "Asysta",
  "event.Death": "Śmierć",
  "event.DragonKill": "Smok",
  "event.ElderKill": "Elder Dragon",
  "event.BaronKill": "Baron",
  "event.TurretKilled": "Wieża",
  "event.UltimateUsed": "Ult",
  "steal.DragonKill": "Steal Smoka!",
  "steal.ElderKill": "Steal Eldera!",
  "steal.BaronKill": "Steal Barona!",
  "event.manual": "Zapis skrótem",

  "windows.one": "{count} okno akcji",
  "windows.few": "{count} okna akcji",
  "windows.other": "{count} okien akcji",
  "windows.none": "Brak akcji",

  "history.title": "Historia meczów",
  "history.matches": "Mecze ({count})",
  "history.clips": "Moje klipy ({count})",
  "history.empty": "Brak nagranych meczów",
  "history.emptyHint":
    "Zostaw aplikację włączoną i zagraj w League of Legends. Nagranie ruszy samo, a mecz pojawi się tutaj po zakończeniu.",
  "match.unknownChampion": "Nieznana postać",
  "match.open": "Otwórz mecz: {name}",
  "match.delete": "Usuń mecz: {name}",
  "match.noThumbnail": "Brak miniaturki",
  "match.confirmTitle": "Potwierdzenie usunięcia meczu",
  "match.confirm":
    "Usunąć na zawsze nagranie i powtórki z tego meczu, także te zapisane skrótem? Wycięte ręcznie klipy zostaną.",
  "match.clipCount": "Moje klipy z tego meczu: {count}",

  "clips.empty": "Nie masz jeszcze klipów",
  "clips.emptyHint":
    "Otwórz mecz, zaznacz fragment na osi czasu i wybierz „Eksportuj” albo użyj skrótu powtórki w trakcie gry.",
  "clip.badge": "★ Klip",
  "clip.badgeHotkey": "★ Skrót",
  "clip.open": "Odtwórz klip: {name}",
  "clip.delete": "Usuń klip: {name}",
  "clip.confirmTitle": "Potwierdzenie usunięcia klipu",
  "clip.confirm": "Usunąć ten klip na zawsze?",

  "player.back": "Wróć",
  "player.failed": "Nie można odtworzyć nagrania: {path}",
  "player.noVideo": "Ten mecz nie ma zapisanego filmu, bo nie wykryto w nim akcji.",
  "player.setStart": "Ustaw start",
  "player.setEnd": "Ustaw koniec",
  "player.export": "Eksportuj",
  "player.exporting": "Eksportowanie…",
  "player.exported": "Zapisano klip: {path}",
  "player.exportFailed": "Nie udało się zapisać klipu: {error}",
  "player.actions": "Akcje",
  "player.myClips": "★ Moje klipy",
  "player.noActions": "Nie wykryto akcji w tym meczu.",
  "player.noActionsHint": "Fragment możesz zaznaczyć uchwytami na osi czasu.",
  "player.missingReplay": "Brak pliku",
  "player.volume": "Głośność",
  "player.mute": "Wycisz",
  "player.unmute": "Włącz dźwięk",
  "player.fullscreen": "Pełny ekran",
  "player.exitFullscreen": "Wyłącz pełny ekran",
  "timeline.position": "Pozycja odtwarzania",
  "timeline.start": "Start klipu",
  "timeline.end": "Koniec klipu",

  "settings.title": "Ustawienia",
  "settings.loadFailedHint":
    "Możesz zacząć od ustawień domyślnych. Zastąpią one uszkodzony plik.",
  "settings.useDefaults": "Użyj domyślnych",
  "settings.autosave": "Zmiany zapisują się od razu. Nagrywanie uwzględni je od następnego meczu.",
  "settings.restore": "Przywróć domyślne",
  "settings.restored": "Przywrócono ustawienia domyślne. Folder nagrań się nie zmienił.",
  "settings.app": "Aplikacja",
  "settings.video": "Obraz",
  "settings.resolution": "Rozdzielczość",
  "settings.fps": "Klatki na sekundę",
  "settings.encoder": "Enkoder",
  "settings.encoderHint":
    "Wybierz producenta karty graficznej, która ma kodować obraz. HEVC daje nieco lepszy obraz przy tym samym rozmiarze, ale nie wszędzie się odtworzy.",
  "settings.quality": "Jakość nagrania",
  "settings.qualityHint": "Rozmiary dotyczą godziny nagrania z wybraną rozdzielczością.",
  "settings.quality.high": "Wysoka (około {size} GB)",
  "settings.quality.balanced": "Zrównoważona (około {size} GB)",
  "settings.quality.small": "Mały plik (około {size} GB)",
  "settings.audio": "Dźwięk",
  "settings.audioSystem": "Nagrywaj dźwięk systemowy",
  "settings.audioMic": "Nagrywaj mikrofon",
  "settings.audioMicHint": "Trafia na osobną ścieżkę dźwiękową.",
  "settings.mic": "Mikrofon",
  "settings.micDefault": "Domyślny mikrofon Windows",
  "settings.micUnavailable": "{name} (niedostępny)",
  "settings.micListFailed": "Nie udało się pobrać listy: {error}",
  "settings.detection": "Wykrywanie akcji",
  "settings.before": "Sekundy przed akcją",
  "settings.beforeHint": "Tyle przed pierwszą akcją zaczyna się okno.",
  "settings.after": "Sekundy po akcji",
  "settings.afterHint": "Tyle po ostatniej akcji kończy się okno.",
  "settings.merge": "Łączenie akcji (sekundy)",
  "settings.mergeHint": "Akcja w tym czasie po końcu okna wydłuża je, zamiast tworzyć nowe.",
  "settings.range": "Podaj liczbę całkowitą od {min} do {max}.",
  "settings.ultimates": "Śledź użycie ulta",
  "settings.ultimatesHint": "Działa tylko wtedy, gdy gra udostępnia czas odnowienia ulta.",
  "settings.replay": "Powtórka na żądanie",
  "settings.hotkey": "Skrót powtórki",
  "settings.hotkeyHint":
    "Kliknij i naciśnij kombinację albo pojedynczy klawisz. Esc anuluje. W trakcie nagrywania skrót może nie docierać do gry, więc nie wybieraj klawisza, którego w niej używasz.",
  "settings.hotkeyPress": "Naciśnij skrót…",
  "settings.hotkeyRejected": "Tego klawisza nie można użyć. Naciśnij inny.",
  "settings.replaySeconds": "Długość powtórki (sekundy)",
  "settings.replaySecondsHint": "Tyle ostatnich sekund zapisuje skrót.",
  "settings.storage": "Zapis",
  "settings.mode": "Co zachować po meczu",
  "settings.mode.full": "Cały mecz",
  "settings.mode.actions": "Tylko akcje",
  "settings.modeHint":
    "„Tylko akcje” po meczu wycina powtórki i usuwa pełne nagranie. Na czas gry nadal potrzebne jest na nie miejsce.",
  "settings.keep": "Zachowuj akcje",
  "settings.keepHint":
    "Powtórka zostaje w całości, gdy zawiera choć jedną zaznaczoną akcję. Kradzieże i powtórki zapisane skrótem zostają zawsze.",
  "settings.keep.kills": "Zabójstwa",
  "settings.keep.assists": "Asysty",
  "settings.keep.deaths": "Śmierci",
  "settings.keep.turrets": "Wieże",
  "settings.keep.objectives": "Smoki i Baron",
  "settings.keep.ultimates": "Ulty",
  "settings.folder": "Folder nagrań",
  "settings.folderHint":
    "Pełna ścieżka. Puste pole oznacza folder domyślny. Po zmianie historia pokazuje mecze z nowego folderu, a stare nagrania zostają na miejscu.",

  "error.config_read": "Nie można odczytać konfiguracji {path}: {detail}",
  "error.config_write": "Nie można zapisać konfiguracji {path}: {detail}",
  "error.config_damaged": "Plik konfiguracji {path} jest uszkodzony: {detail}",
  "error.serialize": "Nie można przygotować danych do zapisu: {detail}",
  "error.folder_not_absolute": "Folder nagrań musi być pełną ścieżką: {path}",
  "error.file_access": "Błąd dostępu do {path}: {detail}",
  "error.ffmpeg_missing": "Nie znaleziono programu ffmpeg. Zainstaluj go i dodaj do PATH",
  "error.ffmpeg_io": "Błąd uruchamiania ffmpeg: {detail}",
  "error.ffmpeg_failed": "ffmpeg zakończył się błędem: {detail}",
  "error.ffmpeg_start_timeout": "ffmpeg nie odpowiada (start nagrywania)",
  "error.ffmpeg_stop_timeout": "ffmpeg nie odpowiada (zatrzymanie nagrywania)",
  "error.invalid_resolution": "Niepoprawna rozdzielczość: {value}",
  "error.invalid_fps": "Niepoprawna liczba klatek na sekundę: {value}",
  "error.invalid_encoder": "Nieobsługiwany enkoder: {value}",
  "error.invalid_range": "Niepoprawny zakres czasu: {start} s – {end} s",
  "error.source_unreadable": "Nie można otworzyć {path}: {detail}",
  "error.output_is_source": "Plik wynikowy nie może zastąpić nagrania",
  "error.empty_result": "Nagranie nie zawiera wskazanego fragmentu",
  "error.invalid_id": "Niepoprawny identyfikator meczu: {id}",
  "error.match_not_found": "Nie znaleziono nagrania meczu {id}",
  "error.file_not_found": "Nie ma już tego pliku: {file}",
  "error.incomplete_replay":
    "Powtórka {file} jest niepełna, więc pełne nagranie meczu zostało zachowane",
  "error.invalid_hotkey": "Niepoprawny skrót powtórki: {key}",
  "error.hotkey_taken":
    "Skrót {key} zajmuje inny program, więc powtórki na żądanie nie działają w tym meczu. Samo nagrywanie trwa. Inny skrót wybierzesz w Ustawieniach.",
  "error.invalid_replay_seconds": "Niepoprawna długość powtórki: {value} s",
  "error.game_api": "Błąd połączenia z API gry: {detail}",
  "error.migration_failed":
    "Nie przeniesiono {file} do nowego układu folderów: {detail}. Aplikacja spróbuje ponownie przy następnym starcie.",
  "error.migration_left":
    "Nagrania są już w nowych folderach. Te pliki nie mają danych meczu i zostały na miejscu: {files}",
};

export type TextKey = keyof typeof pl;

const en: Record<TextKey, string> = {
  "nav.label": "Views",
  "nav.history": "History",
  "nav.settings": "Settings",
  close: "Close",
  cancel: "Cancel",
  undo: "Undo",
  delete: "Delete",
  deleting: "Deleting…",
  loading: "Loading…",
  retry: "Try again",
  refresh: "Refresh",
  reveal: "Show in folder",
  saveAndReveal: "Save and show in folder",
  "recording.problem": "Recording problem: {error}",

  "event.ChampionKill": "Kill",
  "event.Assist": "Assist",
  "event.Death": "Death",
  "event.DragonKill": "Dragon",
  "event.ElderKill": "Elder Dragon",
  "event.BaronKill": "Baron",
  "event.TurretKilled": "Turret",
  "event.UltimateUsed": "Ult",
  "steal.DragonKill": "Dragon steal!",
  "steal.ElderKill": "Elder steal!",
  "steal.BaronKill": "Baron steal!",
  "event.manual": "Shortcut replay",

  "windows.one": "{count} action window",
  "windows.few": "{count} action windows",
  "windows.other": "{count} action windows",
  "windows.none": "No actions",

  "history.title": "Match history",
  "history.matches": "Matches ({count})",
  "history.clips": "My clips ({count})",
  "history.empty": "No recorded matches",
  "history.emptyHint":
    "Keep the app running and play League of Legends. Recording starts on its own, and the match appears here once it ends.",
  "match.unknownChampion": "Unknown champion",
  "match.open": "Open match: {name}",
  "match.delete": "Delete match: {name}",
  "match.noThumbnail": "No thumbnail",
  "match.confirmTitle": "Confirm match deletion",
  "match.confirm":
    "Permanently delete this match's recording and replays, including those saved with the shortcut? Clips you cut yourself will stay.",
  "match.clipCount": "My clips from this match: {count}",

  "clips.empty": "You have no clips yet",
  "clips.emptyHint":
    "Open a match, select a fragment on the timeline and choose “Export”, or use the replay shortcut during a game.",
  "clip.badge": "★ Clip",
  "clip.badgeHotkey": "★ Shortcut",
  "clip.open": "Play clip: {name}",
  "clip.delete": "Delete clip: {name}",
  "clip.confirmTitle": "Confirm clip deletion",
  "clip.confirm": "Permanently delete this clip?",

  "player.back": "Back",
  "player.failed": "Cannot play the recording: {path}",
  "player.noVideo": "This match has no saved video because no actions were detected.",
  "player.setStart": "Set start",
  "player.setEnd": "Set end",
  "player.export": "Export",
  "player.exporting": "Exporting…",
  "player.exported": "Clip saved: {path}",
  "player.exportFailed": "Could not save the clip: {error}",
  "player.actions": "Actions",
  "player.myClips": "★ My clips",
  "player.noActions": "No actions were detected in this match.",
  "player.noActionsHint": "You can select a fragment with the handles on the timeline.",
  "player.missingReplay": "File missing",
  "player.volume": "Volume",
  "player.mute": "Mute",
  "player.unmute": "Unmute",
  "player.fullscreen": "Full screen",
  "player.exitFullscreen": "Exit full screen",
  "timeline.position": "Playback position",
  "timeline.start": "Clip start",
  "timeline.end": "Clip end",

  "settings.title": "Settings",
  "settings.loadFailedHint":
    "You can start from the default settings. They will replace the damaged file.",
  "settings.useDefaults": "Use defaults",
  "settings.autosave": "Changes are saved right away. Recording uses them from the next match.",
  "settings.restore": "Restore defaults",
  "settings.restored": "Default settings restored. The recordings folder did not change.",
  "settings.app": "Application",
  "settings.video": "Video",
  "settings.resolution": "Resolution",
  "settings.fps": "Frames per second",
  "settings.encoder": "Encoder",
  "settings.encoderHint":
    "Choose the maker of the graphics card that should encode the video. HEVC looks slightly better at the same size, but does not play everywhere.",
  "settings.quality": "Recording quality",
  "settings.qualityHint": "Sizes are for one hour of recording at the selected resolution.",
  "settings.quality.high": "High (about {size} GB)",
  "settings.quality.balanced": "Balanced (about {size} GB)",
  "settings.quality.small": "Small file (about {size} GB)",
  "settings.audio": "Audio",
  "settings.audioSystem": "Record system audio",
  "settings.audioMic": "Record microphone",
  "settings.audioMicHint": "Saved as a separate audio track.",
  "settings.mic": "Microphone",
  "settings.micDefault": "Default Windows microphone",
  "settings.micUnavailable": "{name} (unavailable)",
  "settings.micListFailed": "Could not load the list: {error}",
  "settings.detection": "Action detection",
  "settings.before": "Seconds before an action",
  "settings.beforeHint": "The window starts this long before the first action.",
  "settings.after": "Seconds after an action",
  "settings.afterHint": "The window ends this long after the last action.",
  "settings.merge": "Merge actions (seconds)",
  "settings.mergeHint":
    "An action within this time after a window ends extends it instead of starting a new one.",
  "settings.range": "Enter a whole number from {min} to {max}.",
  "settings.ultimates": "Track ultimate use",
  "settings.ultimatesHint": "Works only if the game exposes the ultimate's cooldown.",
  "settings.replay": "Replay on demand",
  "settings.hotkey": "Replay shortcut",
  "settings.hotkeyHint":
    "Click and press a combination or a single key. Esc cancels. While recording, the shortcut may not reach the game, so avoid keys you use in it.",
  "settings.hotkeyPress": "Press a shortcut…",
  "settings.hotkeyRejected": "This key cannot be used. Press another one.",
  "settings.replaySeconds": "Replay length (seconds)",
  "settings.replaySecondsHint": "The shortcut saves this many of the last seconds.",
  "settings.storage": "Storage",
  "settings.mode": "What to keep after a match",
  "settings.mode.full": "Whole match",
  "settings.mode.actions": "Actions only",
  "settings.modeHint":
    "“Actions only” cuts replays after the match and deletes the full recording. Space for it is still needed during the game.",
  "settings.keep": "Keep actions",
  "settings.keepHint":
    "A replay is kept whole if it contains at least one selected action. Steals and replays saved with the shortcut are always kept.",
  "settings.keep.kills": "Kills",
  "settings.keep.assists": "Assists",
  "settings.keep.deaths": "Deaths",
  "settings.keep.turrets": "Turrets",
  "settings.keep.objectives": "Dragons and Baron",
  "settings.keep.ultimates": "Ultimates",
  "settings.folder": "Recordings folder",
  "settings.folderHint":
    "Full path. Leave empty for the default folder. After a change, history shows matches from the new folder, and old recordings stay where they are.",

  "error.config_read": "Cannot read the configuration {path}: {detail}",
  "error.config_write": "Cannot save the configuration {path}: {detail}",
  "error.config_damaged": "The configuration file {path} is damaged: {detail}",
  "error.serialize": "Cannot prepare the data for saving: {detail}",
  "error.folder_not_absolute": "The recordings folder must be a full path: {path}",
  "error.file_access": "Cannot access {path}: {detail}",
  "error.ffmpeg_missing": "ffmpeg was not found. Install it and add it to PATH",
  "error.ffmpeg_io": "Could not run ffmpeg: {detail}",
  "error.ffmpeg_failed": "ffmpeg failed: {detail}",
  "error.ffmpeg_start_timeout": "ffmpeg is not responding (starting the recording)",
  "error.ffmpeg_stop_timeout": "ffmpeg is not responding (stopping the recording)",
  "error.invalid_resolution": "Invalid resolution: {value}",
  "error.invalid_fps": "Invalid frame rate: {value}",
  "error.invalid_encoder": "Unsupported encoder: {value}",
  "error.invalid_range": "Invalid time range: {start} s – {end} s",
  "error.source_unreadable": "Cannot open {path}: {detail}",
  "error.output_is_source": "The output file cannot replace the recording",
  "error.empty_result": "The recording does not contain this fragment",
  "error.invalid_id": "Invalid match identifier: {id}",
  "error.match_not_found": "The recording of match {id} was not found",
  "error.file_not_found": "This file no longer exists: {file}",
  "error.incomplete_replay":
    "The replay {file} is incomplete, so the full match recording was kept",
  "error.invalid_hotkey": "Invalid replay shortcut: {key}",
  "error.hotkey_taken":
    "Another program uses the {key} shortcut, so replays on demand do not work in this match. The recording itself continues. You can choose another shortcut in Settings.",
  "error.invalid_replay_seconds": "Invalid replay length: {value} s",
  "error.game_api": "Game API connection error: {detail}",
  "error.migration_failed":
    "{file} was not moved to the new folder layout: {detail}. The app will try again the next time it starts.",
  "error.migration_left":
    "Your recordings are now in the new folders. These files have no match data and stayed in place: {files}",
};

const dictionaries: Record<Language, Record<TextKey, string>> = { pl, en };
const locales: Record<Language, string> = { pl: "pl-PL", en: "en-GB" };

let language: Language = "pl";

/** Komponenty czytają język przy renderowaniu, więc po zmianie trzeba odświeżyć `App`. */
export function setLanguage(next: Language) {
  language = next;
}

export const locale = () => locales[language];

export function t(key: TextKey, params: Record<string, string | number> = {}): string {
  return dictionaries[language][key].replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}

export const isTextKey = (key: string): key is TextKey => Object.hasOwn(pl, key);

/** Etykieta wynika z typu, a nie z tekstu w pliku meczu, dzięki czemu zmienia język. */
export function eventLabel({ event_type, stolen }: Pick<GameEvent, "event_type" | "stolen">) {
  const steal = `steal.${event_type}`;
  return t(stolen && isTextKey(steal) ? steal : (`event.${event_type}` as `event.${EventType}`));
}
