import { type KeyboardEvent, type PointerEvent, type ReactNode, useRef } from "react";
import { formatDuration } from "../format";
import { eventLabel, t } from "../i18n";
import {
  type ClipRange,
  type RangeEdge,
  dragEdge,
  eventColor,
  timeAt,
  toPercent,
} from "../timeline";
import type { ClipWindow, GameEvent } from "../types";

const KEY_STEP_SEC = 1;

interface TimelineProps {
  duration: number;
  currentTime: number;
  events: GameEvent[];
  windows: ClipWindow[];
  /** Chwile naciśnięcia klawisza powtórki. */
  marks: number[];
  range: ClipRange;
  onSeek: (time: number) => void;
  onEdge: (edge: RangeEdge, time: number) => void;
}

export default function Timeline({
  duration,
  currentTime,
  events,
  windows,
  marks,
  range,
  onSeek,
  onEdge,
}: TimelineProps) {
  const axis = useRef<HTMLDivElement>(null);
  const grabOffset = useRef(0);
  const percent = (time: number) => `${toPercent(time, duration)}%`;
  const span = (start: number, end: number) => ({
    left: percent(start),
    width: `${toPercent(end, duration) - toPercent(start, duration)}%`,
  });

  /**
   * Przeciąganie działa także po zjechaniu wskaźnikiem z elementu. Uchwyt leży obok swojej
   * krawędzi (`edgeTime`), więc zachowuje odstęp od wskaźnika, aby nie przeskoczyć na starcie.
   */
  const dragging = (move: (time: number) => void, edgeTime?: number) => {
    const moveTo = (event: PointerEvent) => {
      if (axis.current) {
        const box = axis.current.getBoundingClientRect();
        move(timeAt(event.clientX - grabOffset.current, box, duration));
      }
    };
    return {
      onPointerDown: (event: PointerEvent) => {
        if (event.button !== 0 || !axis.current) return;
        event.stopPropagation();
        event.currentTarget.setPointerCapture(event.pointerId);
        if (edgeTime === undefined) {
          grabOffset.current = 0;
          moveTo(event);
        } else {
          const { left, width } = axis.current.getBoundingClientRect();
          grabOffset.current = event.clientX - left - (toPercent(edgeTime, duration) / 100) * width;
        }
      },
      onPointerMove: (event: PointerEvent) => {
        if (event.currentTarget.hasPointerCapture(event.pointerId)) {
          event.stopPropagation();
          moveTo(event);
        }
      },
    };
  };

  const edgeHandle = (edge: RangeEdge, label: string) => {
    // Zakres dozwolony dla uchwytu wynika z tej samej walidacji co przeciąganie.
    const limit = (time: number) => dragEdge(range, edge, time, duration)[edge];
    return (
      <Slider
        label={label}
        value={range[edge]}
        min={limit(0)}
        max={limit(duration)}
        left={percent(range[edge])}
        className={`z-20 h-full w-3 cursor-ew-resize bg-white ${edge === "start" ? "-translate-x-full rounded-l" : "rounded-r"}`}
        onStep={(time) => onEdge(edge, time)}
        {...dragging((time) => onEdge(edge, time), range[edge])}
      >
        <span
          className={`pointer-events-none absolute -top-6 hidden rounded bg-black/80 px-1.5 py-0.5 text-xs whitespace-nowrap tabular-nums group-hover/timeline:block group-has-focus-visible/timeline:block ${edge === "start" ? "right-0" : "left-0"}`}
        >
          {formatDuration(range[edge])}
        </span>
      </Slider>
    );
  };

  return (
    <div className="px-14 pt-3 pb-4">
      <div
        ref={axis}
        data-testid="timeline"
        className="group/timeline relative h-12 cursor-pointer touch-none rounded border border-edge bg-panel select-none"
        // Gdy w oknie jest zaznaczony tekst, przeglądarka zaczęłaby przeciągać tekst zamiast uchwytu.
        onDragStart={(event) => event.preventDefault()}
        {...dragging(onSeek)}
      >
        {windows.map((window, index) => (
          <div
            key={index}
            className={`absolute inset-y-0 ${window.kind === "manual" ? "bg-manual/30" : "bg-accent/30"}`}
            style={span(window.start_sec, window.end_sec)}
          />
        ))}
        <div
          className="absolute inset-y-0 border-y-2 border-white bg-white/15"
          style={span(range.start, range.end)}
        />
        {events.map((event) => (
          <span
            key={event.id}
            title={`${formatDuration(event.time_sec)} ${eventLabel(event)}`}
            className={`absolute inset-y-2 w-1 -translate-x-1/2 rounded-full ${eventColor(event)}`}
            style={{ left: percent(event.time_sec) }}
          />
        ))}
        {marks.map((time, index) => (
          <span
            key={index}
            title={`${formatDuration(time)} ${t("event.manual")}`}
            className="absolute inset-y-2 w-1 -translate-x-1/2 rounded-full bg-manual"
            style={{ left: percent(time) }}
          />
        ))}
        <Slider
          label={t("timeline.position")}
          value={currentTime}
          min={0}
          max={duration}
          left={percent(currentTime)}
          className="z-10 h-full w-0.5 -translate-x-1/2 bg-red-300"
          onStep={onSeek}
        >
          <span
            data-testid="timeline-time"
            className="pointer-events-none absolute top-full left-1/2 mt-1 -translate-x-1/2 rounded bg-red-300 px-1.5 py-0.5 text-xs font-medium whitespace-nowrap text-black tabular-nums"
          >
            {formatDuration(currentTime)}
          </span>
        </Slider>
        {edgeHandle("start", t("timeline.start"))}
        {edgeHandle("end", t("timeline.end"))}
      </div>
    </div>
  );
}

interface SliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  left: string;
  className: string;
  onStep: (time: number) => void;
  onPointerDown?: (event: PointerEvent) => void;
  onPointerMove?: (event: PointerEvent) => void;
  children?: ReactNode;
}

function Slider({ label, value, min, max, left, className, onStep, children, ...drag }: SliderProps) {
  const onKeyDown = (event: KeyboardEvent) => {
    const step = { ArrowLeft: -KEY_STEP_SEC, ArrowRight: KEY_STEP_SEC }[event.key];
    if (step === undefined) return;
    event.preventDefault();
    onStep(value + step);
  };
  return (
    <div
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      aria-valuetext={formatDuration(value)}
      className={`absolute top-0 ${className}`}
      style={{ left }}
      onKeyDown={onKeyDown}
      {...drag}
    >
      {children}
    </div>
  );
}
