import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import { buildIndex, iconUrl } from "../src/championIcons.ts";
import { errorText, formatDate, formatDuration, formatWindowCount } from "../src/format.ts";
import { hotkeyFrom, hotkeyLabel } from "../src/hotkey.ts";
import { eventLabel, isTextKey, setLanguage, t } from "../src/i18n.ts";
import {
  defaultClipsDir,
  AUTO_ENCODER,
  DEFAULT_CONFIG,
  KEEP_GROUPS,
  hourSize,
  keepsGroup,
  toggleGroup,
  validChange,
  withCurrent,
  encoderOptions,
} from "../src/settings.ts";
import {
  DEFAULT_VOLUME,
  changeLevel,
  controlsVisible,
  parseVolume,
  shortcutFor,
  toggleMute,
} from "../src/player.ts";
import {
  dragEdge,
  eventColor,
  groupEvents,
  initialRange,
  isValidRange,
  placeEdge,
  replaySource,
  timeAt,
  toPercent,
  windowRange,
} from "../src/timeline.ts";
import type { ClipWindow, GameEvent, MatchMetadata } from "../src/types.ts";

test("kontrolki odtwarzacza widać tylko z kursorem na filmie", () => {
  const away = { hovered: false, focused: false, dragging: false, fullscreen: false, idle: false };
  assert.equal(controlsVisible(away), false);
  assert.equal(controlsVisible({ ...away, hovered: true }), true);
  assert.equal(controlsVisible({ ...away, dragging: true }), true);
  assert.equal(controlsVisible({ ...away, focused: true }), true);
  assert.equal(controlsVisible({ ...away, fullscreen: true }), true);
  assert.equal(controlsVisible({ ...away, fullscreen: true, hovered: true, idle: true }), false);
});

test("głośność: zapis, wyciszenie i zakres", () => {
  assert.deepEqual(parseVolume('{"level":0.3,"muted":true}'), { level: 0.3, muted: true });
  for (const broken of [null, "", "{", "null", "5", '{"level":7}', '{"level":"1"}']) {
    assert.deepEqual(parseVolume(broken), DEFAULT_VOLUME);
  }
  assert.deepEqual(toggleMute({ level: 0.3, muted: false }), { level: 0.3, muted: true });
  assert.deepEqual(toggleMute({ level: 0.3, muted: true }), { level: 0.3, muted: false });
  assert.deepEqual(toggleMute({ level: 0, muted: false }), { level: 0.5, muted: false });
  assert.deepEqual(changeLevel(1.05), { level: 1, muted: false });
  assert.deepEqual(changeLevel(-0.02), { level: 0, muted: false });
});

test("skróty odtwarzacza", () => {
  const key = { code: "Space", repeat: false, ctrlKey: false, altKey: false, metaKey: false };
  assert.equal(shortcutFor(key), "toggle");
  assert.equal(shortcutFor({ ...key, repeat: true }), null);
  assert.equal(shortcutFor({ ...key, code: "ArrowLeft", repeat: true }), "back");
  assert.equal(shortcutFor({ ...key, code: "KeyF" }), "fullscreen");
  assert.equal(shortcutFor({ ...key, code: "KeyF", ctrlKey: true }), null);
  assert.equal(shortcutFor({ ...key, code: "KeyA" }), null);
});

test("czas trwania", () => {
  assert.equal(formatDuration(0), "00:00");
  assert.equal(formatDuration(1834.9), "30:34");
  assert.equal(formatDuration(3725), "1:02:05");
});

test("odmiana liczby okien akcji", () => {
  const forms = [0, 1, 2, 5, 12, 22].map(formatWindowCount);
  assert.deepEqual(forms, [
    "0 okien akcji",
    "1 okno akcji",
    "2 okna akcji",
    "5 okien akcji",
    "12 okien akcji",
    "22 okna akcji",
  ]);
});

test("angielski zmienia teksty, liczbę mnogą, daty i błędy", () => {
  setLanguage("en");
  try {
    assert.deepEqual([0, 1, 2].map(formatWindowCount), [
      "0 action windows",
      "1 action window",
      "2 action windows",
    ]);
    assert.match(formatDate("2026-12-19T12:00:00Z"), /Dec/);
    assert.equal(eventLabel({ event_type: "Assist", stolen: false }), "Assist");
    assert.equal(eventLabel({ event_type: "BaronKill", stolen: true }), "Baron steal!");
    const error = { code: "match_not_found", params: { id: "7" } };
    assert.equal(errorText(error), "The recording of match 7 was not found");
  } finally {
    setLanguage("pl");
  }
  assert.equal(eventLabel({ event_type: "Assist", stolen: false }), "Asysta");
  assert.equal(t("error.invalid_id"), "Niepoprawny identyfikator meczu: {id}");
});

test("każdy kod błędu z backendu ma tłumaczenie", () => {
  const backend = new URL("../src-tauri/src/", import.meta.url);
  const codes = readdirSync(backend)
    .filter((file) => file.endsWith(".rs"))
    .flatMap((file) => {
      const source = readFileSync(new URL(file, backend), "utf8");
      return [...source.matchAll(/(?:ErrorInfo|Self)::new\(\s*"([a-z_]+)"/g)];
    })
    .map((match) => match[1]);
  assert.ok(codes.length > 20);
  assert.deepEqual(codes.filter((code) => !isTextKey(`error.${code}`)), []);
  assert.equal(errorText({ code: "nowy_kod", params: {} }), "nowy_kod");
});

test("niepoprawna data i błąd są pokazywane bez wyjątku", () => {
  assert.equal(formatDate("wczoraj"), "wczoraj");
  assert.match(formatDate("2026-12-19T12:00:00Z"), /2026/);
  assert.equal(errorText("Błąd z backendu"), "Błąd z backendu");
  assert.equal(errorText(new Error("x")), "x");
});

test("ikona postaci dla nazw różnych od identyfikatora", () => {
  const file = (names: Record<string, string>) => ({
    data: Object.fromEntries(Object.entries(names).map(([id, name]) => [id, { id, name }])),
  });
  const index = buildIndex("1.2.3", [
    file({ MonkeyKing: "Wukong", Kaisa: "Kai'Sa", Nunu: "Nunu & Willump" }),
    file({ Nunu: "Nunu i Willump" }),
  ]);
  const icon = (id: string) =>
    `https://ddragon.leagueoflegends.com/cdn/1.2.3/img/champion/${id}.png`;
  assert.equal(iconUrl(index, "Wukong"), icon("MonkeyKing"));
  assert.equal(iconUrl(index, "Kai'Sa"), icon("Kaisa"));
  assert.equal(iconUrl(index, "Nunu i Willump"), icon("Nunu"));
  assert.equal(iconUrl(index, "Nowa Postać"), null);
  assert.equal(iconUrl(index, ""), null);
  assert.equal(iconUrl(null, "Wukong"), null);
});

test("błędne sekundy nie trafiają do zapisu", () => {
  assert.deepEqual(validChange(DEFAULT_CONFIG), DEFAULT_CONFIG);
  for (const merge_window of [Number.NaN, -1, 1.5, 301]) {
    assert.deepEqual(validChange({ merge_window }), {});
    assert.deepEqual(validChange({ merge_window, fps: 30 }), { fps: 30 });
  }
  for (const replay_seconds of [Number.NaN, 4, 15.5, 121]) {
    assert.deepEqual(validChange({ replay_seconds }), {});
  }
  assert.deepEqual(validChange({ seconds_before: 0 }), { seconds_before: 0 });
});

test("ustawienia domyślne: tylko akcje i język angielski", () => {
  assert.equal(DEFAULT_CONFIG.recording_mode, "actions");
  assert.equal(DEFAULT_CONFIG.language, "en");
});

test("wybór zachowywanych akcji obejmuje całe grupy", () => {
  const all = DEFAULT_CONFIG.keep_events;
  assert.deepEqual(Object.values(KEEP_GROUPS).flat().sort(), [...all].sort());
  const noObjectives = toggleGroup(all, "objectives", false);
  assert.equal(noObjectives.length, all.length - 3);
  assert.ok(!keepsGroup(noObjectives, "objectives"));
  assert.ok(keepsGroup(noObjectives, "deaths"));
  assert.deepEqual([...toggleGroup(noObjectives, "objectives", true)].sort(), [...all].sort());
});

test("rozmiar godziny nagrania zgadza się z pomiarem", () => {
  const sizes = (["high", "balanced", "small"] as const).map((quality) =>
    hourSize(DEFAULT_CONFIG, quality).toFixed(1),
  );
  assert.deepEqual(sizes, ["5.8", "3.8", "2.9"]);
});

test("bieżąca wartość spoza listy pozostaje do wyboru", () => {
  assert.deepEqual(withCurrent([30, 60], 60), [30, 60]);
  assert.deepEqual(withCurrent([30, 60], 144), [30, 60, 144]);
});

test("naciśnięcie zamienia się w zapis skrótu", () => {
  const press = (keyCode: number, held = "") =>
    hotkeyFrom({
      keyCode,
      ctrlKey: held.includes("c"),
      altKey: held.includes("a"),
      shiftKey: held.includes("s"),
      metaKey: held.includes("w"),
    });
  assert.equal(press(114, "c"), DEFAULT_CONFIG.replay_hotkey);
  assert.equal(press(119), "F8");
  assert.equal(press(75, "sac"), "Ctrl+Alt+Shift+K");
  assert.equal(press(103), "Num7");
  assert.equal(press(220, "c"), "Ctrl+\\");
  for (const rejected of [press(123), press(13), press(75, "w")]) assert.equal(rejected, null);
  assert.equal(hotkeyLabel("Ctrl+F3"), "Ctrl + F3");
});

const actionWindow = (start_sec: number, end_sec: number): ClipWindow => ({
  start_sec,
  end_sec,
  events: [],
  kind: "auto",
  file: null,
});

const gameEvent = (event_type: GameEvent["event_type"], time_sec: number, stolen = false) => ({
  id: time_sec,
  time_sec,
  event_type,
  stolen,
  label: "",
});

test("okno akcji ustawia uchwyty dokładnie na swoich granicach", () => {
  assert.deepEqual(windowRange(actionWindow(85.25, 110.5), 600), { start: 85.25, end: 110.5 });
  assert.deepEqual(windowRange(actionWindow(590, 615), 600), { start: 590, end: 600 });
});

test("początkowe zaznaczenie", () => {
  const windows = [actionWindow(10, 35), actionWindow(100, 125)];
  assert.deepEqual(initialRange(windows, 600), { start: 10, end: 35 });
  assert.deepEqual(initialRange([], 600), { start: 0, end: 30 });
  assert.deepEqual(initialRange([], 12), { start: 0, end: 12 });
});

test("przeciągany uchwyt nie mija drugiego ani końców nagrania", () => {
  const range = { start: 20, end: 40 };
  assert.deepEqual(dragEdge(range, "start", 25.5, 600), { start: 25.5, end: 40 });
  assert.deepEqual(dragEdge(range, "start", 90, 600), { start: 39, end: 40 });
  assert.deepEqual(dragEdge(range, "start", -5, 600), { start: 0, end: 40 });
  assert.deepEqual(dragEdge(range, "end", 3, 600), { start: 20, end: 21 });
  assert.deepEqual(dragEdge(range, "end", 900, 600), { start: 20, end: 600 });
});

test("krawędź ustawiona za drugą przesuwa całe zaznaczenie", () => {
  const range = { start: 20, end: 40 };
  assert.deepEqual(placeEdge(range, "start", 30, 600), { start: 30, end: 40 });
  assert.deepEqual(placeEdge(range, "start", 100, 600), { start: 100, end: 120 });
  assert.deepEqual(placeEdge(range, "start", 590, 600), { start: 590, end: 600 });
  assert.deepEqual(placeEdge(range, "start", 600, 600), { start: 599, end: 600 });
  assert.deepEqual(placeEdge({ start: 100, end: 120 }, "end", 50, 600), { start: 30, end: 50 });
  assert.deepEqual(placeEdge({ start: 100, end: 120 }, "end", 0, 600), { start: 0, end: 1 });
});

test("zaznaczenie jest zawsze poprawne, także w bardzo krótkim nagraniu", () => {
  for (const duration of [0.4, 1, 5, 600]) {
    for (const time of [-10, 0, 0.2, 0.9, 3, 599.5, 1000]) {
      const start = windowRange(actionWindow(time, time + 5), duration);
      const ranges = [start, initialRange([], duration)];
      for (const edge of ["start", "end"] as const) {
        ranges.push(dragEdge(start, edge, time, duration), placeEdge(start, edge, time, duration));
      }
      for (const range of ranges) {
        assert.ok(isValidRange(range, duration), JSON.stringify({ range, duration, time }));
      }
    }
  }
  // Nagranie bez długości blokuje eksport.
  assert.ok(!isValidRange(initialRange([], 0), 0));
});

test("położenie na osi czasu", () => {
  assert.equal(toPercent(150, 600), 25);
  assert.equal(toPercent(700, 600), 100);
  assert.equal(toPercent(5, 0), 0);
  const axis = { left: 100, width: 800 };
  assert.equal(timeAt(300, axis, 600), 150);
  assert.equal(timeAt(50, axis, 600), 0);
  assert.equal(timeAt(2000, axis, 600), 600);
});

test("te same zdarzenia są łączone, a kradzież pozostaje osobno", () => {
  const groups = groupEvents([
    gameEvent("Death", 1),
    gameEvent("Assist", 2),
    gameEvent("Assist", 3),
    gameEvent("DragonKill", 4),
    gameEvent("DragonKill", 5, true),
    gameEvent("Assist", 6),
  ]);
  assert.deepEqual(
    groups.map(({ event, times }) => [event.event_type, event.stolen, times]),
    [
      ["Death", false, [1]],
      ["Assist", false, [2, 3, 6]],
      ["DragonKill", false, [4]],
      ["DragonKill", true, [5]],
    ],
  );
});

test("powtórka liczy czas od początku swojego pliku", () => {
  const match: MatchMetadata = {
    id: "1",
    video_path: "mecz.mkv",
    thumbnail_path: null,
    champion: "Vi",
    kda: "1/0/0",
    duration_sec: 600,
    created_at: "",
    events: [gameEvent("Assist", 20), gameEvent("Death", 105.5)],
    clip_windows: [
      actionWindow(5, 30),
      { ...actionWindow(95.5, 110.5), kind: "manual", path: "F3.mp4" },
    ],
    recording_mode: "full",
  };
  const full = replaySource(match, 1);
  assert.deepEqual([full.path, full.duration, full.offset], ["mecz.mkv", 600, 0]);
  assert.deepEqual(full.marks, [110.5]);

  const actions: MatchMetadata = { ...match, recording_mode: "actions", video_path: "" };
  const replay = replaySource(actions, 1);
  assert.deepEqual([replay.path, replay.duration, replay.offset], ["F3.mp4", 15.5, 95]);
  assert.deepEqual(replay.events.map((event) => event.time_sec), [10.5]);
  assert.deepEqual(replay.marks, [15.5]);
  assert.equal(replaySource(actions, 0).path, null);
  assert.equal(replaySource({ ...actions, clip_windows: [] }, 0).path, null);
});

test("kolory markerów zgodne ze SPEC", () => {
  const color = (event_type: Parameters<typeof eventColor>[0]["event_type"], stolen = false) =>
    eventColor({ event_type, stolen });
  assert.equal(color("ChampionKill"), "bg-kill");
  assert.equal(color("Assist"), "bg-assist");
  assert.equal(color("Death"), "bg-death");
  assert.equal(color("UltimateUsed"), "bg-ultimate");
  for (const type of ["DragonKill", "ElderKill", "BaronKill", "TurretKilled"] as const) {
    assert.equal(color(type), "bg-objective");
    assert.equal(color(type, true), "bg-kill");
  }
});

test("lista enkoderów zawiera tylko działające i obecnie wybrany", () => {
  assert.deepEqual(encoderOptions(["h264_amf"], AUTO_ENCODER), [AUTO_ENCODER, "h264_amf"]);
  assert.deepEqual(encoderOptions(["h264_amf"], "h264_qsv"), [AUTO_ENCODER, "h264_amf", "h264_qsv"]);
  assert.equal(encoderOptions([], AUTO_ENCODER).length, 7);
});

test("folder klipów z gwiazdką jest domyślnie obok folderu nagrań", () => {
  assert.equal(defaultClipsDir("D:\\Filmy\\LoLClips"), "D:\\Filmy\\LoLClips - moje klipy");
  assert.equal(defaultClipsDir("D:\\Filmy\\LoLClips\\"), "D:\\Filmy\\LoLClips - moje klipy");
  assert.equal(defaultClipsDir("D:\\"), "D:\\Moje klipy");
});
