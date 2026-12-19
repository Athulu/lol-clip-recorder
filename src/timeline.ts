import type { ClipWindow, GameEvent } from "./types";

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
export function windowRange(window: ClipWindow, duration: number): ClipRange {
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
  return windowRange({ start_sec: start, end_sec: start + length, events: [] }, duration);
}

/** Położenie na osi czasu w procentach. */
export const toPercent = (time: number, duration: number) =>
  duration > 0 ? clamp((time / duration) * 100, 0, 100) : 0;

/** Czas odpowiadający położeniu wskaźnika nad osią. */
export const timeAt = (clientX: number, axis: { left: number; width: number }, duration: number) =>
  axis.width > 0 ? clamp((clientX - axis.left) / axis.width, 0, 1) * duration : 0;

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
