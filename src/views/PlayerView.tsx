import { useRef, useState } from "react";
import { exportClip, fileUrl } from "../backend";
import { errorText, formatDate, formatDuration } from "../format";
import { eventLabel, t } from "../i18n";
import {
  type RangeEdge,
  dragEdge,
  eventColor,
  initialRange,
  isValidRange,
  placeEdge,
  windowRange,
} from "../timeline";
import type { MatchMetadata } from "../types";
import Timeline from "./Timeline";
import type { ToastMessage } from "./Toast";

interface PlayerViewProps {
  match: MatchMetadata;
  onBack: () => void;
  onToast: (toast: ToastMessage) => void;
}

export default function PlayerView({ match, onBack, onToast }: PlayerViewProps) {
  const { clip_windows: windows, duration_sec: duration } = match;
  const video = useRef<HTMLVideoElement>(null);
  const pendingSeek = useRef<number | null>(null);
  const [range, setRange] = useState(() => initialRange(windows, duration));
  const [currentTime, setCurrentTime] = useState(0);
  const [videoFailed, setVideoFailed] = useState(false);
  const [exporting, setExporting] = useState(false);

  /** W trakcie przewijania zapamiętuje tylko ostatni cel, aby przeciąganie się nie zacinało. */
  const seek = (time: number) => {
    const target = Math.min(Math.max(time, 0), duration);
    setCurrentTime(target);
    if (!video.current) return;
    if (video.current.seeking) {
      pendingSeek.current = target;
    } else {
      video.current.currentTime = target;
    }
  };

  const finishSeek = () => {
    const target = pendingSeek.current;
    pendingSeek.current = null;
    if (target !== null && video.current) video.current.currentTime = target;
  };

  const moveEdge = (edge: RangeEdge, time: number) => {
    const moved = dragEdge(range, edge, time, duration);
    setRange(moved);
    video.current?.pause();
    seek(moved[edge]);
  };

  const exportSelection = async () => {
    setExporting(true);
    try {
      const path = await exportClip(match.id, range.start, range.end);
      onToast({ kind: "ok", text: t("player.exported", { path }) });
    } catch (err) {
      onToast({ kind: "error", text: t("player.exportFailed", { error: errorText(err) }) });
    } finally {
      setExporting(false);
    }
  };

  return (
    <section>
      <div className="mb-4 flex items-center gap-4">
        <button type="button" className="button" onClick={onBack}>
          {t("player.back")}
        </button>
        <h2 className="text-xl font-semibold">
          {match.champion || t("match.unknownChampion")} <span className="tabular-nums">{match.kda}</span>
        </h2>
        <p className="text-sm text-slate-400">{formatDate(match.created_at)}</p>
      </div>
      <div className="grid grid-cols-[minmax(0,1fr)_17rem] items-start gap-4">
        <div>
          {videoFailed && (
            <p role="alert" className="mb-2 rounded-lg border border-death/50 bg-panel px-4 py-3 text-sm">
              {t("player.failed", { path: match.video_path })}
            </p>
          )}
          <video
            ref={video}
            src={fileUrl(match.video_path)}
            controls
            preload="auto"
            className="aspect-video max-h-[60vh] w-full rounded-lg bg-black"
            onTimeUpdate={(event) => {
              if (!event.currentTarget.seeking) setCurrentTime(event.currentTarget.currentTime);
            }}
            onSeeked={finishSeek}
            onError={() => setVideoFailed(true)}
          />
          <Timeline
            duration={duration}
            currentTime={currentTime}
            events={match.events}
            windows={windows}
            range={range}
            onSeek={seek}
            onEdge={moveEdge}
          />
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <span className="mr-auto text-sm tabular-nums">
              {formatDuration(currentTime)} / {formatDuration(duration)}
            </span>
            <button
              type="button"
              className="button"
              onClick={() => setRange(placeEdge(range, "start", currentTime, duration))}
            >
              {t("player.setStart")}
            </button>
            <button
              type="button"
              className="button"
              onClick={() => setRange(placeEdge(range, "end", currentTime, duration))}
            >
              {t("player.setEnd")}
            </button>
            <button
              type="button"
              disabled={exporting || !isValidRange(range, duration)}
              className="button border-blue-600 bg-blue-600 text-white hover:bg-blue-700"
              onClick={() => void exportSelection()}
            >
              {exporting
                ? t("player.exporting")
                : t("player.export", { duration: formatDuration(range.end - range.start) })}
            </button>
          </div>
        </div>
        <aside className="rounded-lg border border-edge bg-panel p-3">
          <h3 className="mb-2 font-medium">{t("player.actions")}</h3>
          {windows.length === 0 && (
            <p className="text-sm text-slate-400">
              {t("player.noActions")} {t("player.noActionsHint")}
            </p>
          )}
          <ul className="max-h-[70vh] space-y-2 overflow-y-auto">
            {windows.map((window) => {
              const target = windowRange(window, duration);
              const selected = target.start === range.start && target.end === range.end;
              return (
                <li key={window.start_sec}>
                  <button
                    type="button"
                    aria-pressed={selected}
                    className="w-full cursor-pointer rounded-md border border-edge bg-background p-2 text-left text-sm hover:border-accent aria-pressed:border-accent"
                    onClick={() => {
                      setRange(target);
                      seek(target.start);
                    }}
                  >
                    <span className="font-medium tabular-nums">
                      {formatDuration(window.start_sec)} – {formatDuration(window.end_sec)}
                    </span>
                    {window.events.map((event) => (
                      <span key={event.id} className="mt-1 flex items-center gap-2 text-slate-300">
                        <span className={`size-2 shrink-0 rounded-full ${eventColor(event)}`} />
                        <span className="min-w-0 flex-1 truncate">{eventLabel(event)}</span>
                        <span className="text-slate-400 tabular-nums">
                          {formatDuration(event.time_sec)}
                        </span>
                      </span>
                    ))}
                  </button>
                </li>
              );
            })}
          </ul>
        </aside>
      </div>
    </section>
  );
}
