import { useCallback, useEffect, useRef, useState } from "react";
import {
  exportClip,
  fileUrl,
  listClips,
  revealClip,
  revealReplay,
  saveReplay,
} from "../backend";
import { errorText, formatDate, formatDuration } from "../format";
import { t } from "../i18n";
import {
  type RangeEdge,
  dragEdge,
  initialRange,
  isValidRange,
  placeEdge,
  replaySource,
  windowRange,
} from "../timeline";
import type { ClipInfo, MatchMetadata } from "../types";
import ActionTile from "./ActionTile";
import RevealButton from "./RevealButton";
import Timeline from "./Timeline";
import type { ToastMessage } from "./Toast";

interface PlayerViewProps {
  match: MatchMetadata;
  onBack: () => void;
  onOpenClip: (clip: ClipInfo) => void;
  onToast: (toast: ToastMessage) => void;
}

export default function PlayerView({
  match: opened,
  onBack,
  onOpenClip,
  onToast,
}: PlayerViewProps) {
  const [match, setMatch] = useState(opened);
  const [clips, setClips] = useState<ClipInfo[]>([]);
  const windows = match.clip_windows;
  const actionsOnly = match.recording_mode === "actions";
  /** Odtwarzana powtórka; w trybie „Cały mecz” bez znaczenia. */
  const [active, setActive] = useState(() => Math.max(0, windows.findIndex((w) => w.path)));
  const source = replaySource(match, active);
  const { duration, offset } = source;

  const video = useRef<HTMLVideoElement>(null);
  const pendingSeek = useRef<number | null>(null);
  const [range, setRange] = useState(() =>
    actionsOnly ? { start: 0, end: duration } : initialRange(windows, duration),
  );
  const [currentTime, setCurrentTime] = useState(0);
  const [failedPath, setFailedPath] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [savingIndex, setSavingIndex] = useState<number | null>(null);

  const loadClips = useCallback(async () => {
    try {
      const all = await listClips();
      setClips(all.filter((clip) => clip.id === opened.id && !clip.hotkey));
    } catch (err) {
      onToast({ kind: "error", text: errorText(err) });
    }
  }, [opened.id, onToast]);

  useEffect(() => void loadClips(), [loadClips]);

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

  const openWindow = (index: number) => {
    if (actionsOnly) {
      if (index === active) {
        seek(0);
        return;
      }
      pendingSeek.current = null;
      setActive(index);
      setCurrentTime(0);
      setRange({ start: 0, end: replaySource(match, index).duration });
    } else {
      const target = windowRange(windows[index], duration);
      setRange(target);
      seek(target.start);
    }
  };

  const showError = (err: unknown) => onToast({ kind: "error", text: errorText(err) });

  const revealWindow = async (index: number) => {
    setSavingIndex(index);
    try {
      if (!windows[index].path) setMatch(await saveReplay(match.id, index));
      await revealReplay(match.id, index);
    } catch (err) {
      showError(err);
    } finally {
      setSavingIndex(null);
    }
  };

  const exportSelection = async () => {
    setExporting(true);
    try {
      const path = await exportClip(match.id, offset + range.start, offset + range.end);
      const file = path.split(/[\\/]/).pop() ?? "";
      onToast({
        kind: "ok",
        text: t("player.exported", { path }),
        action: { label: t("reveal"), run: () => revealClip(match.id, file).catch(showError) },
      });
      void loadClips();
    } catch (err) {
      onToast({ kind: "error", text: t("player.exportFailed", { error: errorText(err) }) });
    } finally {
      setExporting(false);
    }
  };

  const isSelected = (index: number) => {
    if (actionsOnly) return index === active;
    const target = windowRange(windows[index], duration);
    return target.start === range.start && target.end === range.end;
  };

  return (
    <section>
      <div className="mb-4 flex items-center gap-4">
        <button type="button" className="button" onClick={onBack}>
          {t("player.back")}
        </button>
        <h2 className="text-xl font-semibold">
          {match.champion || t("match.unknownChampion")}{" "}
          <span className="tabular-nums">{match.kda}</span>
        </h2>
        <p className="text-sm text-slate-400">{formatDate(match.created_at)}</p>
      </div>
      <div className="grid grid-cols-[minmax(0,1fr)_19rem] items-start gap-5">
        {source.path ? (
          <div>
            {failedPath === source.path && (
              <p
                role="alert"
                className="mb-2 rounded-lg border border-death/50 bg-panel px-4 py-3 text-sm break-words"
              >
                {t("player.failed", { path: source.path })}
              </p>
            )}
            <video
              key={source.path}
              ref={video}
              src={fileUrl(source.path)}
              controls
              preload="auto"
              className="aspect-video max-h-[60vh] w-full rounded-lg bg-black"
              onTimeUpdate={(event) => {
                if (!event.currentTarget.seeking) setCurrentTime(event.currentTarget.currentTime);
              }}
              onSeeked={finishSeek}
              onError={() => setFailedPath(source.path)}
            />
            <Timeline
              duration={duration}
              currentTime={currentTime}
              events={source.events}
              windows={source.windows}
              marks={source.marks}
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
        ) : (
          <p className="flex aspect-video max-h-[60vh] items-center justify-center rounded-lg bg-panel p-6 text-center text-sm text-slate-400">
            {windows.length === 0 ? t("player.noVideo") : t("player.missingReplay")}
          </p>
        )}
        <aside className="max-h-[calc(100vh-9rem)] space-y-5 overflow-y-auto [scrollbar-gutter:stable]">
          {clips.length > 0 && (
            <div>
              <PanelTitle text={t("player.myClips")} count={clips.length} className="text-kill" />
              <ul className="space-y-2">
                {clips.map((clip) => (
                  <li
                    key={clip.file}
                    className="flex items-center rounded-md border border-kill/60 bg-kill/10 pr-1 hover:border-kill"
                  >
                    <button
                      type="button"
                      className="min-w-0 flex-1 cursor-pointer truncate px-3 py-2 text-left text-sm tabular-nums"
                      onClick={() => onOpenClip(clip)}
                    >
                      {clip.start_sec !== null && clip.end_sec !== null
                        ? `${formatDuration(clip.start_sec)} – ${formatDuration(clip.end_sec)}`
                        : clip.file}
                    </button>
                    <RevealButton
                      label={t("reveal")}
                      onClick={() => void revealClip(clip.id, clip.file).catch(showError)}
                    />
                  </li>
                ))}
              </ul>
            </div>
          )}
          <div>
            <PanelTitle text={t("player.actions")} count={windows.length} />
            {windows.length === 0 && (
              <p className="text-sm text-slate-400">
                {t("player.noActions")} {!actionsOnly && t("player.noActionsHint")}
              </p>
            )}
            <ul className="space-y-2">
              {windows.map((window, index) => (
                <ActionTile
                  key={`${window.kind}-${window.start_sec}-${window.end_sec}-${index}`}
                  window={window}
                  selected={isSelected(index)}
                  missing={actionsOnly && !window.path}
                  busy={savingIndex !== null}
                  onOpen={() => openWindow(index)}
                  onReveal={() => void revealWindow(index)}
                />
              ))}
            </ul>
          </div>
        </aside>
      </div>
    </section>
  );
}

interface PanelTitleProps {
  text: string;
  count: number;
  className?: string;
}

function PanelTitle({ text, count, className = "" }: PanelTitleProps) {
  return (
    <h3 className={`mb-2 flex justify-between font-medium ${className}`}>
      {text}
      <span className="text-sm font-normal text-slate-400 tabular-nums">{count}</span>
    </h3>
  );
}
