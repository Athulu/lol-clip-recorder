import { formatDuration } from "../format";
import { eventLabel, t } from "../i18n";
import { eventColor, groupEvents } from "../timeline";
import type { ClipWindow } from "../types";
import RevealButton from "./RevealButton";

/** Tyle etykiet mieści się w dwóch liniach kafelka. */
const MAX_LABELS = 4;

interface ActionTileProps {
  window: ClipWindow;
  selected: boolean;
  /** Powtórka zniknęła z dysku, a pełnego nagrania nie ma. */
  missing: boolean;
  busy: boolean;
  onOpen: () => void;
  onReveal: () => void;
}

/** Kafelek o stałej wysokości, niezależnej od liczby zdarzeń. */
export default function ActionTile({
  window,
  selected,
  missing,
  busy,
  onOpen,
  onReveal,
}: ActionTileProps) {
  const labels = groupEvents(window.events).map(({ event, times }) => ({
    text: times.length > 1 ? `${eventLabel(event)} ×${times.length}` : eventLabel(event),
    title: times.map(formatDuration).join(", "),
    color: eventColor(event),
  }));
  if (window.kind === "manual") {
    labels.unshift({
      text: t("event.manual"),
      title: formatDuration(window.end_sec),
      color: "bg-manual",
    });
  }
  const shown = labels.length > MAX_LABELS ? labels.slice(0, MAX_LABELS - 1) : labels;
  const hidden = labels.slice(shown.length);

  return (
    <li
      className={`relative h-22 overflow-hidden rounded-md border transition-colors ${selected ? "border-accent/60 bg-edge/70" : "border-edge bg-panel hover:bg-edge/40"}`}
    >
      {selected && <span className="absolute inset-y-0 left-0 w-1 bg-accent" />}
      <button
        type="button"
        aria-pressed={selected}
        disabled={missing}
        className="flex size-full cursor-pointer flex-col gap-1.5 rounded-md py-2 pr-11 pl-3.5 text-left text-sm -outline-offset-2 disabled:cursor-default disabled:opacity-50"
        onClick={onOpen}
      >
        <span className="flex w-full justify-between gap-2 tabular-nums">
          <span className="font-medium">
            {formatDuration(window.start_sec)} – {formatDuration(window.end_sec)}
          </span>
          <span className="text-slate-400">
            {missing
              ? t("player.missingReplay")
              : formatDuration(window.end_sec - window.start_sec)}
          </span>
        </span>
        <span className="flex flex-wrap gap-x-3 gap-y-0.5 text-slate-300">
          {shown.map(({ text, title, color }) => (
            <span key={text} title={title} className="flex items-center gap-1.5 whitespace-nowrap">
              <span className={`size-2 rounded-full ${color}`} />
              {text}
            </span>
          ))}
          {hidden.length > 0 && (
            <span title={hidden.map(({ text }) => text).join(", ")} className="text-slate-400">
              +{hidden.length}
            </span>
          )}
        </span>
      </button>
      {!missing && (
        <RevealButton
          label={window.path ? t("reveal") : t("saveAndReveal")}
          disabled={busy}
          className="absolute right-1.5 bottom-1.5"
          onClick={onReveal}
        />
      )}
    </li>
  );
}
