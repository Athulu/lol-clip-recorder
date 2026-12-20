/** Zasady odtwarzacza niezależne od Reacta. */

export const SEEK_STEP_SEC = 5;
export const VOLUME_STEP = 0.05;
/** Głośność po włączeniu dźwięku, gdy suwak stał na zerze. */
const AUDIBLE_VOLUME = 0.5;

export interface Volume {
  level: number;
  muted: boolean;
}

export const DEFAULT_VOLUME: Volume = { level: 1, muted: false };

/** Odczytuje zapisaną głośność; uszkodzony zapis daje wartość domyślną. */
export function parseVolume(text: string | null): Volume {
  try {
    const { level, muted } = JSON.parse(text ?? "") as Partial<Volume>;
    if (typeof level === "number" && level >= 0 && level <= 1) {
      return { level, muted: muted === true };
    }
  } catch {
    // Brak zapisu albo zapis z innej wersji.
  }
  return DEFAULT_VOLUME;
}

export const isSilent = ({ level, muted }: Volume) => muted || level === 0;

export function toggleMute(volume: Volume): Volume {
  if (!isSilent(volume)) return { ...volume, muted: true };
  return { level: volume.level || AUDIBLE_VOLUME, muted: false };
}

/** Zmiana głośności suwakiem lub klawiszem zawsze włącza dźwięk. */
export function changeLevel(level: number): Volume {
  const rounded = Math.round(Math.min(Math.max(level, 0), 1) * 100) / 100;
  return { level: rounded, muted: false };
}

export interface ControlsState {
  hovered: boolean;
  /** Kontrolka wybrana klawiszem Tab. */
  focused: boolean;
  dragging: boolean;
  fullscreen: boolean;
  /** Kursor od dłuższej chwili stoi w miejscu. */
  idle: boolean;
}

/** Z pełnego ekranu nie da się zjechać kursorem, więc tam decyduje bezruch. */
export const controlsVisible = (state: ControlsState) =>
  state.focused || state.dragging || (state.fullscreen ? !state.idle : state.hovered);

export type Shortcut = "toggle" | "back" | "forward" | "louder" | "quieter" | "mute" | "fullscreen";

const SHORTCUTS: Record<string, Shortcut> = {
  Space: "toggle",
  ArrowLeft: "back",
  ArrowRight: "forward",
  ArrowUp: "louder",
  ArrowDown: "quieter",
  KeyM: "mute",
  KeyF: "fullscreen",
};
const REPEATABLE: Shortcut[] = ["back", "forward", "louder", "quieter"];

type ShortcutKey = Pick<KeyboardEvent, "code" | "repeat" | "ctrlKey" | "altKey" | "metaKey">;

export function shortcutFor(key: ShortcutKey): Shortcut | null {
  if (key.ctrlKey || key.altKey || key.metaKey) return null;
  const shortcut = SHORTCUTS[key.code] ?? null;
  return key.repeat && shortcut && !REPEATABLE.includes(shortcut) ? null : shortcut;
}
