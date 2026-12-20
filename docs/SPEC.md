# Projekt: LoL Clip Recorder (Własny odpowiednik Outplayed)

> **Dokument historyczny.** Aktualne działanie aplikacji opisuje [SPECYFIKACJA.md](SPECYFIKACJA.md). Gdy dokumenty się różnią, obowiązuje ona.

> Zmiany z etapów 7–13 opisuje `SPEC-v2.md`, a z etapów 14–16 `SPEC-v3.md`. Tam, gdzie dokumenty się różnią, obowiązuje nowszy.

## 1. Cel projektu (Co chcemy osiągnąć)
Tworzymy ultralekką, prywatną aplikację desktopową na system Windows, która działa jak **Outplayed (Overwolf)** dla **League of Legends**, ale:
- nie wymaga Overwolfa ani OBS Studio (zero zbędnego obciążenia RAM/CPU i brak spadków FPS w grze),
- jest w **100% bezpieczna dla Riot Vanguard** (korzysta wyłącznie z oficjalnego lokalnego API gry `127.0.0.1:2999`, zero ingerencji w pamięć RAM czy pliki gry, brak klucza API z Riotu),
- nagrywa obraz w wybranej rozdzielczości (sprzętowe kodowanie GPU), **dźwięk systemowy oraz mikrofon** (jako 2 osobne ścieżki audio),
- automatycznie wykrywa akcje w trakcie meczu:
  - zabójstwa (`ChampionKill`) i asysty (`Assist`),
  - śmierci (`Death`),
  - zniszczone wieże (`TurretKilled`),
  - smoki (`DragonKill`), Eldera (`ElderKill`), Barona (`BaronKill`),
  - kradzieże objective'ów (**Steal Barona / Smoka / Eldera** na podstawie pola `Stolen: "True"` z Riot API),
  - użycie ulta (`UltimateUsed` — opcjonalnie, wykrywane przez skok cooldownu `activePlayer.abilities.R` z `0` na `> 0`),
- **łączy bliskie zdarzenia w ciągłe okna akcji (`ClipWindow`):** startuje domyślnie **15 s przed** pierwszą akcją i kończy **10 s po** ostatniej (jeśli w trakcie okna lub w ciągu `merge_window` wpadnie kolejna akcja, okno jest wydłużane),
- posiada prosty, nowoczesny **interfejs w dark mode**: historia nagranych meczów → odtwarzacz z osią czasu i kolorowymi markerami akcji → ręczne wycinanie klipów za pomocą przeciąganych uchwytów `Start / Koniec` oraz błyskawiczny eksport bez utraty jakości.

## 2. Stos technologiczny i architektura
- **Framework:** Tauri v2 (lekki WebView2 zamiast ciężkiego Electrona)
- **Backend (Rust):** `tokio` (async), `reqwest` (z `danger_accept_invalid_certs(true)` dla lokalnego HTTPS Riotu), `serde` / `serde_json`
- **Frontend:** React + TypeScript + Tailwind CSS
  - Paleta Dark Mode: tło `#0f1117`, karty/panele `#181b24`, obramowania `#262b38`, akcenty:
    - `#3b82f6` (niebieski — UI / Asysta),
    - `#eab308` (złoty — Kill / Steal),
    - `#ef4444` (czerwony — Śmierć),
    - `#a855f7` (fioletowy — Baron / Smok / Elder / Wieża),
    - `#06b6d4` (cyjan — Ult).
- **Wideo / Audio:** Zewnętrzny proces `ffmpeg` uruchamiany z Rusta:
  - Enkodery sprzętowe: `h264_nvenc` (Nvidia), `h264_amf` (AMD), `h264_qsv` (Intel)
  - Format nagrania meczu: `.mkv` (odporny na uszkodzenia przy nagłym zamknięciu)
  - Eksport klipów: `.mp4` z użyciem `-c copy` (błyskawiczne cięcie bez ponownego kodowania)
  - Audio: dźwięk systemowy (loopback) + mikrofon jako 2 osobne ścieżki w jednym pliku
- **Dane na dysku:** Lokalny folder (konfigurowalny, np. `Videos/LoLClips/`) przechowujący:
  - `match_<id>.mkv` (pełne nagranie meczu)
  - `match_<id>.json` (metadane meczu + lista zdarzeń `GameEvent` + wyliczone okna `ClipWindow`)
  - `match_<id>.jpg` (miniaturka)
- **Zasoby zewnętrzne:** Brak klucza Riot API.
  - Zdarzenia na żywo: `https://127.0.0.1:2999/liveclientdata/allgamedata`
  - Ikony postaci (opcjonalnie): publiczne Riot Data Dragon (z fallbackiem offline)

## 3. Modele danych (wspólne dla backendu i frontendu)
- `AppConfig`:
  - `resolution`: `String` (domyślnie `"1920x1080"`)
  - `fps`: `u32` (domyślnie `60`)
  - `encoder`: `String` (domyślnie `"h264_nvenc"`)
  - `audio_system`: `bool` (domyślnie `true`)
  - `audio_mic`: `bool` (domyślnie `true`)
  - `mic_device`: `String` (domyślnie `"default"`)
  - `output_dir`: `String`
  - `seconds_before`: `u64` (domyślnie `15`)
  - `seconds_after`: `u64` (domyślnie `10`)
  - `merge_window`: `u64` (domyślnie `10`)
  - `track_ultimates`: `bool` (domyślnie `true`)
- `GameEvent`:
  - `id`: `u64`
  - `time_sec`: `f64`
  - `event_type`: `"ChampionKill" | "Assist" | "Death" | "DragonKill" | "ElderKill" | "BaronKill" | "TurretKilled" | "UltimateUsed"`
  - `stolen`: `bool` (domyślnie `false`)
  - `label`: `String` (np. `"Kill"`, `"Steal Barona!"`, `"Asysta"`, `"Elder Dragon"`)
- `ClipWindow`:
  - `start_sec`: `f64`
  - `end_sec`: `f64`
  - `events`: `Vec<GameEvent>`
- `MatchMetadata`:
  - `id`: `String`
  - `video_path`: `String`
  - `thumbnail_path`: `Option<String>`
  - `champion`: `String`
  - `kda`: `String`
  - `duration_sec`: `f64`
  - `created_at`: `String`
  - `events`: `Vec<GameEvent>`
  - `clip_windows`: `Vec<ClipWindow>`

## 4. Zasady pracy dla AI (ważne w każdym etapie)
1. **Nie modyfikuj istniejącego API ani zachowania z poprzednich etapów**, jeśli zadanie tego nie wymaga.
2. **Testy regresyjne:** Każdy etap musi kończyć się uruchomieniem `cargo test` (oraz `npm run build`, jeśli dotykasz frontendu). Nowe funkcje muszą mieć testy jednostkowe/integracyjne oparte na mockach lub plikach tymczasowych (`tempdir`), bez wymogu uruchamiania prawdziwej gry.
3. **Minimalizm i wydajność:** Nie dodawaj zbędnych zależności. Obsługuj błędy czysto (bez `panic!`/`unwrap()` w logice produkcyjnej).

---

## 5. Plan realizacji (Etapy)

### Etap 1 — Projekt bazowy, konfiguracja i modele danych
- **Zakres:** Szkielet Tauri v2 (Rust + React + TypeScript + Tailwind dark mode). Moduły `models.rs` (`AppConfig`, `GameEvent`, `ClipWindow`, `MatchMetadata`) oraz `config.rs` (odczyt/zapis `config.json`, tworzenie domyślnego przy braku pliku z wartościami `seconds_before: 15`, `seconds_after: 10`, `merge_window: 10`, `track_ultimates: true`, czytelny błąd przy uszkodzonym JSON).
- **Testy regresyjne:** `cargo test` (round-trip serializacji/deserializacji wszystkich struktur, brak pliku w `tempdir`, uszkodzony JSON) + `npm run build`.

### Etap 2 — Klient Riot Live Client Data API i łączenie akcji
- **Zakres:** Moduł `riot_api.rs`:
  - Czysta funkcja `parse_game_data(json_str, my_name, prev_ult_cd)` wyciągająca nick, postać, K/D/A oraz zdarzenia z moim udziałem: `ChampionKill`, `Assist`, `Death`, `DragonKill`, `ElderKill` (gdy `DragonType == "Elder"`), `BaronKill`, `TurretKilled`, pole `stolen` (`Stolen == "True"`) oraz opcjonalnie `UltimateUsed` (gdy `abilities.R` cooldown skacze z `0` na `> 0`).
  - Czysta funkcja `merge_events(events, before_s, after_s, merge_window_s) -> Vec<ClipWindow>` startująca okno na `max(0, time_sec - before_s)`, kończąca na `time_sec + after_s` i przedłużająca je, dopóki kolejne akcje wpadają przed `current_end + merge_window_s`.
  - Asynchroniczna pętla `tokio` (co 500 ms na `127.0.0.1:2999`, z `danger_accept_invalid_certs(true)`), wykrywająca start i koniec meczu.
- **Testy regresyjne:** `cargo test` (test parsera na mocku JSON obejmującym kill, asystę, steal barona, eldera i skok cooldownu R; łączenie bliskich akcji w 1 ciągłe okno z poprawnym `-15s`/`+10s`; rozdzielanie odległych akcji; deduplikacja po `EventID`) + testy z Etapu 1.

### Etap 3 — Silnik nagrywania i cięcia (FFmpeg Wrapper)
- **Zakres:** Moduł `ffmpeg.rs`:
  - `list_audio_devices()` (`ffmpeg -list_devices true -f dshow -i dummy`)
  - `build_record_args(config, output_path)` (rozdzielczość, FPS, enkoder sprzętowy, 2 osobne ścieżki audio: system + mikrofon, format `.mkv`)
  - Struktura `Recorder` (`start()` i bezpieczne `stop()` przez wysłanie `'q'` na `stdin`)
  - `export_clip(source, start_sec, end_sec, output)` (`-ss`, `-to`, `-c copy`)
  - `generate_thumbnail(source, time_sec, output)`
- **Testy regresyjne:** `cargo test` (testy `build_record_args` dla różnych rozdzielczości/FPS/enkoderów; test integracyjny na 5-sekundowym wideo syntetycznym `testsrc`/`anullsrc` z wycięciem `1s -> 3s` i sprawdzeniem, że plik wynikowy istnieje i ma rozmiar > 0) + testy z Etapów 1–2.

### Etap 4 — Integracja Backendu z Tauri (Komendy i Historia)
- **Zakres:** Podłączenie `#[tauri::command]`: `get_config`, `save_config`, `list_audio_devices`, `list_matches` (skanowanie folderu, ignorowanie osieroconych `.json`), `delete_match(id)` (usuwa `.mkv`, `.json`, `.jpg`), `export_clip`. Automatyczny cykl życia w tle: start meczu → `recorder.start()` → zbieranie eventów → koniec meczu → `recorder.stop()` → wyliczenie `clip_windows` przez `merge_events` → zapis `match_<id>.json` → generowanie miniaturki. Konfiguracja protokołu `asset:` (`convertFileSrc`) w `tauri.conf.json`.
- **Testy regresyjne:** `cargo test` (`list_matches` i `delete_match` w `tempdir`) + testy z Etapów 1–3.

### Etap 5 — Frontend: Historia Gier i Ustawienia (Dark Mode)
- **Zakres:**
  - `HistoryView.tsx`: siatka kafelków meczów w dark mode (miniaturka, ikona postaci z Data Dragon + fallback, KDA, data, czas, liczba wykrytych okien akcji, usuwanie, Empty State).
  - `SettingsView.tsx`: formularz dla `AppConfig` (rozdzielczość, FPS, enkoder, lista mikrofonów z backendu, ścieżka zapisu, marginesy `-15s`/`+10s`, `merge_window`, przełącznik śledzenia ulta `track_ultimates`).
  - Nawigacja między `HistoryView`, `SettingsView` oraz placeholderem `PlayerView`.
- **Testy regresyjne:** `npm run build` (brak błędów TS/Vite) + `cargo test` (wszystkie testy backendu na zielono).

### Etap 6 — Frontend: Odtwarzacz, Oś czasu i Wycinanie (Trimming)
- **Zakres:** `PlayerView.tsx`:
  - Odtwarzacz HTML5 `<video>` (`convertFileSrc`).
  - Własna oś czasu pod wideo z kolorowymi markerami akcji (`time_sec / duration_sec * 100%`) i wyróżnieniem wyliczonych okien `clip_windows` (np. półprzezroczysty pas na osi czasu).
  - Lista boczna okien akcji / zdarzeń: kliknięcie przewija do `start_sec` danego okna i ustawia na osi uchwyty wycinania dokładnie na `[start_sec, end_sec]`.
  - Dwa przeciągane uchwyty `Start / Koniec` z podglądem `MM:SS` i walidacją (`0 <= start < end <= duration`).
  - Przycisk „Eksportuj klip” wywołujący `export_clip` z powiadomieniem toast.
- **Testy regresyjne:** `npm run build` + `cargo test` + krótka checklista ręczna (płynne przewijanie, walidacja uchwytów, eksport `.mp4` z obrazem i dźwiękiem).