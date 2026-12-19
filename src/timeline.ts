import type { ClipWindow, GameEvent, MatchMetadata } from "./types";

/** Zaznaczony fragment nagrania w sekundach: `0 <= start < end <= duration`. */
export interface ClipRange {
  start: number;
  end: number;
}

export type RangeEdge = keyof ClipRange;

/** Najkrótszy klip, jaki można zaznaczyć. Nagrania mają klatkę kluczową co sekundę. */
export const MIN_CLIP_SEC = 1;
const DEFAULT_CLIP_SEC = 30;

const clamp = (value: number, min: number, max: number) => Math.min(Math.max(value, min), max);

const minLength = (duration: number) => Math.min(MIN_CLIP_SEC, duration);

export const isValidRange = ({ start, end }: ClipRange, duration: number) =>
  0 <= start && start < end && end <= duration;

/** Zaznaczenie równe oknu akcji, przycięte do nagrania. */
export function windowRange(
  window: Pick<ClipWindow, "start_sec" | "end_sec">,
  duration: number,
): ClipRange {
  const start = clamp(window.start_sec, 0, duration - minLength(duration));
  return { start, end: clamp(window.end_sec, start + minLength(duration), duration) };
}

/** Początkowe zaznaczenie: pierwsze okno akcji, a bez niego początek nagrania. */
export function initialRange(windows: ClipWindow[], duration: number): ClipRange {
  const [first] = windows;
  return first
    ? windowRange(first, duration)
    : { start: 0, end: Math.min(DEFAULT_CLIP_SEC, duration) };
}

/** Przeciąganie uchwytu: zatrzymuje się przed drugim uchwytem i na krańcach nagrania. */
export function dragEdge(
  { start, end }: ClipRange,
  edge: RangeEdge,
  time: number,
  duration: number,
): ClipRange {
  return edge === "start"
    ? { start: clamp(time, 0, Math.max(0, end - minLength(duration))), end }
    : { start, end: clamp(time, Math.min(duration, start + minLength(duration)), duration) };
}

/**
 * Ustawia krawędź na wskazany czas. Gdy minęłaby drugą krawędź, przesuwa całe zaznaczenie,
 * aby dało się przejść do innego miejsca meczu bez poprawiania obu uchwytów.
 */
export function placeEdge(
  range: ClipRange,
  edge: RangeEdge,
  time: number,
  duration: number,
): ClipRange {
  const moved = { ...range, [edge]: clamp(time, 0, duration) };
  if (moved.end - moved.start >= minLength(duration)) {
    return moved;
  }
  const length = range.end - range.start;
  const start = edge === "start" ? moved.start : moved.end - length;
  return windowRange({ start_sec: start, end_sec: start + length }, duration);
}

/** Położenie na osi czasu w procentach. */
export const toPercent = (time: number, duration: number) =>
  duration > 0 ? clamp((time / duration) * 100, 0, 100) : 0;

/** Czas odpowiadający położeniu wskaźnika nad osią. */
export const timeAt = (clientX: number, axis: { left: number; width: number }, duration: number) =>
  axis.width > 0 ? clamp((clientX - axis.left) / axis.width, 0, 1) * duration : 0;

export interface EventGroup {
  event: GameEvent;
  /** Czasy wszystkich zdarzeń w grupie. */
  times: number[];
}

/** Łączy zdarzenia o tej samej etykiecie w kolejności pierwszego wystąpienia. */
export function groupEvents(events: GameEvent[]): EventGroup[] {
  const groups = new Map<string, EventGroup>();
  for (const event of events) {
    const key = `${event.event_type}/${event.stolen}`;
    const group = groups.get(key);
    if (group) group.times.push(event.time_sec);
    else groups.set(key, { event, times: [event.time_sec] });
  }
  return [...groups.values()];
}

export interface PlayerSource {
  /** `null`, gdy nie ma czego odtworzyć. */
  path: string | null;
  duration: number;
  /** Czas meczu, w którym zaczyna się plik. */
  offset: number;
  events: GameEvent[];
  windows: ClipWindow[];
  /** Chwile naciśnięcia klawisza powtórki. */
  marks: number[];
}

/**
 * Plik do odtworzenia z czasami liczonymi od jego początku: pełne nagranie albo, w trybie
 * „Tylko akcje”, powtórka o podanym numerze.
 */
export function replaySource(match: MatchMetadata, index: number): PlayerSource {
  const { clip_windows: windows, events } = match;
  const manualEnds = windows.filter((w) => w.kind === "manual").map((w) => w.end_sec);
  if (match.recording_mode === "full") {
    const { video_path: path, duration_sec: duration } = match;
    return { path, duration, offset: 0, events, windows, marks: manualEnds };
  }
  const window = windows[index];
  if (!window?.path) {
    return { path: null, duration: 0, offset: 0, events: [], windows: [], marks: [] };
  }
  // Plik powtórki zaczyna się na pełnej sekundzie.
  const offset = Math.floor(window.start_sec);
  const inside = (time: number) => time >= offset && time <= window.end_sec;
  return {
    path: window.path,
    duration: window.end_sec - offset,
    offset,
    events: events
      .filter((event) => inside(event.time_sec))
      .map((event) => ({ ...event, time_sec: event.time_sec - offset })),
    windows: [],
    marks: manualEnds.filter(inside).map((time) => time - offset),
  };
}

/** Kolor markera według palety ze SPEC.md. */
export function eventColor({ event_type, stolen }: Pick<GameEvent, "event_type" | "stolen">): string {
  if (stolen) return "bg-kill";
  switch (event_type) {
    case "ChampionKill":
      return "bg-kill";
    case "Assist":
      return "bg-assist";
    case "Death":
      return "bg-death";
    case "UltimateUsed":
      return "bg-ultimate";
    default:
      return "bg-objective";
  }
}
