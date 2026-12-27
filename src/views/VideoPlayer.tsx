import {
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent,
  type ReactNode,
  type Ref,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { fileUrl, onWindowHidden } from "../backend";
import { formatDuration } from "../format";
import { t } from "../i18n";
import {
  SEEK_STEP_SEC,
  VOLUME_STEP,
  type Volume,
  changeLevel,
  controlsVisible,
  isSilent,
  parseVolume,
  shortcutFor,
  toggleMute,
} from "../player";
import { timeAt, toPercent } from "../timeline";

const VOLUME_KEY = "player.volume";
const IDLE_MS = 2000;

export interface VideoPlayerHandle {
  pause: () => void;
  seek: (time: number) => void;
}

interface VideoPlayerProps {
  ref?: Ref<VideoPlayerHandle>;
  path: string;
  autoPlay?: boolean;
  /** Ogranicza wysokość filmu poza pełnym ekranem. */
  className: string;
  /** Także od razu po przewinięciu, zanim film pokaże nową klatkę. */
  onTime?: (time: number) => void;
  onError: () => void;
}

/** Film z własnymi kontrolkami, które widać tylko z kursorem na filmie. */
export default function VideoPlayer({
  ref,
  path,
  autoPlay,
  className,
  onTime,
  onError,
}: VideoPlayerProps) {
  const frame = useRef<HTMLDivElement>(null);
  const video = useRef<HTMLVideoElement>(null);
  const pendingSeek = useRef<number | null>(null);
  const cursor = useRef({ x: 0, y: 0 });
  const usesKeyboard = useRef(false);

  const [time, setTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [volume, setVolume] = useState(() => parseVolume(localStorage.getItem(VOLUME_KEY)));
  const [flash, setFlash] = useState<{ id: number; playing: boolean } | null>(null);
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [fullscreen, setFullscreen] = useState(false);
  const [idle, setIdle] = useState(false);
  const [moves, setMoves] = useState(0);

  const visible = controlsVisible({ hovered, focused, dragging, fullscreen, idle });

  const showTime = (value: number) => {
    setTime(value);
    onTime?.(value);
  };

  /** W trakcie przewijania zapamiętuje tylko ostatni cel, aby przeciąganie się nie zacinało. */
  const seek = (target: number) => {
    const element = video.current;
    if (!element) return;
    const limited = Math.min(Math.max(target, 0), duration || Infinity);
    showTime(limited);
    if (element.seeking) {
      pendingSeek.current = limited;
    } else {
      element.currentTime = limited;
    }
  };

  const finishSeek = () => {
    const target = pendingSeek.current;
    pendingSeek.current = null;
    if (target !== null && video.current) video.current.currentTime = target;
  };

  useImperativeHandle(ref, () => ({ seek, pause: () => video.current?.pause() }));

  const togglePlay = () => {
    const element = video.current;
    if (!element) return;
    const playing = element.paused;
    if (playing) {
      // Odrzucenie oznacza błąd pliku, który zgłasza `onError`, albo szybkie zatrzymanie.
      element.play().catch(() => {});
    } else {
      element.pause();
    }
    setFlash((previous) => ({ id: (previous?.id ?? 0) + 1, playing }));
  };

  const toggleFullscreen = () => {
    const change = document.fullscreenElement
      ? document.exitFullscreen()
      : frame.current?.requestFullscreen();
    change?.catch(() => {});
  };

  useLayoutEffect(() => {
    if (video.current) {
      video.current.volume = volume.level;
      video.current.muted = volume.muted;
    }
    localStorage.setItem(VOLUME_KEY, JSON.stringify(volume));
  }, [volume]);

  // Bez tego dźwięk filmu grałby dalej po schowaniu okna.
  useEffect(() => onWindowHidden(() => video.current?.pause()), []);

  useEffect(() => {
    const update = () => setFullscreen(document.fullscreenElement === frame.current);
    document.addEventListener("fullscreenchange", update);
    return () => document.removeEventListener("fullscreenchange", update);
  }, []);

  useEffect(() => {
    setIdle(false);
    if (!fullscreen) return;
    const timer = setTimeout(() => setIdle(true), IDLE_MS);
    return () => clearTimeout(timer);
  }, [fullscreen, moves]);

  // Sprawdzane w chwili zaznaczenia, bo samo naciśnięcie klawisza włącza `:focus-visible`
  // także na przycisku klikniętym myszą.
  useEffect(() => {
    const onFocus = (event: FocusEvent) => {
      usesKeyboard.current = event.target instanceof Element && event.target.matches(":focus-visible");
    };
    const onBlur = () => {
      usesKeyboard.current = false;
    };
    document.addEventListener("focusin", onFocus);
    document.addEventListener("focusout", onBlur);
    return () => {
      document.removeEventListener("focusin", onFocus);
      document.removeEventListener("focusout", onBlur);
    };
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      // Elementy wybrane klawiaturą same używają spacji i strzałek.
      if (event.defaultPrevented || usesKeyboard.current) return;
      const shortcut = shortcutFor(event);
      if (!shortcut) return;
      event.preventDefault();
      const now = pendingSeek.current ?? video.current?.currentTime ?? 0;
      const actions = {
        toggle: togglePlay,
        back: () => seek(now - SEEK_STEP_SEC),
        forward: () => seek(now + SEEK_STEP_SEC),
        louder: () => setVolume((old) => changeLevel(old.level + VOLUME_STEP)),
        quieter: () => setVolume((old) => changeLevel(old.level - VOLUME_STEP)),
        mute: () => setVolume(toggleMute),
        fullscreen: toggleFullscreen,
      };
      actions[shortcut]();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  /** Przeglądarka zgłasza ruch także bez zmiany położenia, np. po ukryciu kursora. */
  const noticeMove = ({ clientX: x, clientY: y }: PointerEvent) => {
    setHovered(true);
    if (x === cursor.current.x && y === cursor.current.y) return;
    cursor.current = { x, y };
    if (fullscreen) setMoves((count) => count + 1);
  };

  /** Po przeciąganiu zakończonym poza filmem przeglądarka zgłasza zjechanie dopiero przy ruchu. */
  const finishPress = ({ clientX: x, clientY: y }: PointerEvent) => {
    const box = frame.current?.getBoundingClientRect();
    if (box) setHovered(x >= box.left && x < box.right && y >= box.top && y < box.bottom);
  };

  return (
    <div
      ref={frame}
      data-testid="player"
      className={`relative overflow-hidden bg-black select-none ${fullscreen ? "size-full" : `aspect-video w-full rounded-lg ${className}`} ${fullscreen && !visible ? "cursor-none" : ""}`}
      onPointerEnter={noticeMove}
      onPointerMove={noticeMove}
      onPointerLeave={() => setHovered(false)}
      onPointerUp={finishPress}
      onFocus={(event) => setFocused(event.target.matches(":focus-visible"))}
      onBlur={() => setFocused(false)}
    >
      <video
        ref={video}
        src={fileUrl(path)}
        autoPlay={autoPlay}
        preload="auto"
        className="size-full"
        onClick={togglePlay}
        onTimeUpdate={(event) => {
          if (!event.currentTarget.seeking) showTime(event.currentTarget.currentTime);
        }}
        onDurationChange={(event) => {
          const length = event.currentTarget.duration;
          if (!Number.isFinite(length)) return;
          setDuration(length);
        }}
        onSeeked={finishSeek}
        onError={onError}
      />
      {flash && (
        <span
          key={flash.id}
          data-testid="player-flash"
          className="player-flash pointer-events-none absolute inset-0 m-auto flex size-20 items-center justify-center rounded-full bg-black/50 text-white"
          onAnimationEnd={() => setFlash(null)}
        >
          <svg viewBox="0 0 24 24" className="size-10" fill="currentColor">
            <path d={flash.playing ? "M8 5v14l11-7z" : "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z"} />
          </svg>
        </span>
      )}
      <div
        data-testid="player-controls"
        className={`player-controls absolute inset-x-0 bottom-0 flex items-center px-2 text-white ${visible ? "" : "opacity-0"} ${fullscreen && !visible ? "pointer-events-none" : ""}`}
        // Kliknięcie nie przenosi zaznaczenia, więc spacja nadal steruje filmem.
        onMouseDown={(event) => event.preventDefault()}
      >
        {fullscreen && (
          <span className="px-2 text-sm tabular-nums">
            {formatDuration(time)} / {formatDuration(duration)}
          </span>
        )}
        <ControlSlider
          label={t("timeline.position")}
          value={time}
          max={duration}
          step={SEEK_STEP_SEC}
          valueText={formatDuration}
          tooltip
          className="mx-2 flex-1"
          onChange={seek}
          onDragging={setDragging}
        />
        <div className="group/volume flex items-center">
          <div className="w-0 overflow-hidden group-hover/volume:w-20 group-has-focus-visible/volume:w-20 has-active:w-20">
            <ControlSlider
              label={t("player.volume")}
              value={volume.muted ? 0 : volume.level}
              max={1}
              step={VOLUME_STEP}
              valueText={(level) => `${Math.round(level * 100)}%`}
              className="mx-2"
              onChange={(level) => setVolume(changeLevel(level))}
              onDragging={setDragging}
            />
          </div>
          <ControlButton
            label={t(isSilent(volume) ? "player.unmute" : "player.mute")}
            onClick={() => setVolume(toggleMute)}
          >
            <VolumeIcon volume={volume} />
          </ControlButton>
        </div>
        <ControlButton
          label={t(fullscreen ? "player.exitFullscreen" : "player.fullscreen")}
          onClick={toggleFullscreen}
        >
          <path
            d={
              fullscreen
                ? "M8 3v5H3M12 3v5h5M8 17v-5H3M12 17v-5h5"
                : "M3 8V3h5M17 8V3h-5M3 12v5h5M17 12v5h-5"
            }
          />
        </ControlButton>
      </div>
    </div>
  );
}

function VolumeIcon({ volume }: { volume: Volume }) {
  return (
    <>
      <path fill="currentColor" d="M3 8v4h3l4 3.5v-11L6 8Z" />
      <path d={isSilent(volume) ? "m13 8 4 4m0-4-4 4" : "M13 7.5a3.5 3.5 0 0 1 0 5M15 5a7 7 0 0 1 0 10"} />
    </>
  );
}

interface ControlButtonProps {
  label: string;
  onClick: () => void;
  children: ReactNode;
}

function ControlButton({ label, onClick, children }: ControlButtonProps) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      className="flex size-9 shrink-0 cursor-pointer items-center justify-center rounded"
      onClick={onClick}
    >
      <svg
        viewBox="0 0 20 20"
        className="size-5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {children}
      </svg>
    </button>
  );
}

interface ControlSliderProps {
  label: string;
  value: number;
  max: number;
  step: number;
  valueText: (value: number) => string;
  /** Pokazuje nad kursorem wskazywaną wartość. */
  tooltip?: boolean;
  className: string;
  onChange: (value: number) => void;
  onDragging: (dragging: boolean) => void;
}

/** Cienka linia, która reaguje w obszarze wysokim na 20 pikseli. */
function ControlSlider({
  label,
  value,
  max,
  step,
  valueText,
  tooltip,
  className,
  onChange,
  onDragging,
}: ControlSliderProps) {
  const [pointed, setPointed] = useState<number | null>(null);
  const valueAt = (event: PointerEvent) =>
    timeAt(event.clientX, event.currentTarget.getBoundingClientRect(), max);
  const percent = `${toPercent(value, max)}%`;

  const onKeyDown = (event: ReactKeyboardEvent) => {
    const change = { ArrowLeft: -step, ArrowRight: step }[event.key];
    if (change === undefined) return;
    event.preventDefault();
    onChange(Math.min(Math.max(value + change, 0), max));
  };

  return (
    <div
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={max}
      aria-valuenow={value}
      aria-valuetext={valueText(value)}
      className={`group/slider relative flex h-5 cursor-pointer touch-none items-center ${className}`}
      onKeyDown={onKeyDown}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        onDragging(true);
        onChange(valueAt(event));
      }}
      onPointerMove={(event) => {
        setPointed(valueAt(event));
        if (event.currentTarget.hasPointerCapture(event.pointerId)) onChange(valueAt(event));
      }}
      onPointerLeave={() => setPointed(null)}
      onLostPointerCapture={() => onDragging(false)}
    >
      <div className="relative h-[3px] w-full rounded-full bg-white/40 group-hover/slider:h-1.5">
        <div className="h-full rounded-full bg-accent" style={{ width: percent }} />
      </div>
      <span
        className="absolute hidden size-3 -translate-x-1/2 rounded-full bg-white group-hover/slider:block"
        style={{ left: percent }}
      />
      {tooltip && pointed !== null && (
        <span
          className="pointer-events-none absolute bottom-full -translate-x-1/2 rounded bg-black/80 px-1.5 py-0.5 text-xs tabular-nums"
          style={{ left: `${toPercent(pointed, max)}%` }}
        >
          {valueText(pointed)}
        </span>
      )}
    </div>
  );
}
