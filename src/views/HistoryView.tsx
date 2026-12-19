import { type ReactNode, useCallback, useEffect, useState } from "react";
import { deleteMatch, fileUrl, listMatches, onMatchSaved } from "../backend";
import { iconUrl, useChampionIndex } from "../championIcons";
import { errorText, formatDate, formatDuration, formatWindowCount } from "../format";
import { t } from "../i18n";
import type { MatchMetadata } from "../types";

interface HistoryViewProps {
  onOpen: (match: MatchMetadata) => void;
}

export default function HistoryView({ onOpen }: HistoryViewProps) {
  const [matches, setMatches] = useState<MatchMetadata[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const championIndex = useChampionIndex();

  const load = useCallback(async () => {
    try {
      setMatches(await listMatches());
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
    return onMatchSaved(() => void load());
  }, [load]);

  const remove = async (id: string) => {
    try {
      await deleteMatch(id);
      setError(null);
    } catch (err) {
      setError(errorText(err));
      return;
    }
    setMatches((current) => current?.filter((match) => match.id !== id) ?? null);
  };

  return (
    <section>
      <h2 className="mb-4 text-xl font-semibold">{t("history.title")}</h2>
      {error && (
        <div
          role="alert"
          className="mb-4 flex items-center justify-between gap-4 rounded-lg border border-death/50 bg-panel px-4 py-3 text-sm"
        >
          <span className="min-w-0 break-words">{error}</span>
          <button type="button" className="button shrink-0" onClick={() => void load()}>
            {t("refresh")}
          </button>
        </div>
      )}
      {matches === null && !error && <p className="text-slate-400">{t("loading")}</p>}
      {matches?.length === 0 && <EmptyState />}
      {matches && matches.length > 0 && (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-4">
          {matches.map((match) => (
            <MatchCard
              key={match.id}
              match={match}
              icon={iconUrl(championIndex, match.champion)}
              onOpen={() => onOpen(match)}
              onDelete={() => remove(match.id)}
            />
          ))}
        </ul>
      )}
    </section>
  );
}

function EmptyState() {
  return (
    <div className="rounded-lg border border-dashed border-edge bg-panel px-6 py-16 text-center">
      <p className="font-medium">{t("history.empty")}</p>
      <p className="mt-2 text-sm text-slate-400">
        {t("history.emptyHint")}
      </p>
    </div>
  );
}

interface MatchCardProps {
  match: MatchMetadata;
  icon: string | null;
  onOpen: () => void;
  onDelete: () => Promise<void>;
}

function MatchCard({ match, icon, onOpen, onDelete }: MatchCardProps) {
  const [confirming, setConfirming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const date = formatDate(match.created_at);

  const confirmDelete = async () => {
    setDeleting(true);
    await onDelete();
    // Po udanym usunięciu kafelka już nie ma; po błędzie wraca do zwykłego stanu.
    setDeleting(false);
    setConfirming(false);
  };

  return (
    <li className="relative overflow-hidden rounded-lg border border-edge bg-panel transition-colors hover:border-accent">
      <button
        type="button"
        onClick={onOpen}
        inert={confirming}
        aria-label={t("match.open", { name: `${match.champion}, ${date}` })}
        className="block w-full cursor-pointer text-left"
      >
        <div className="relative aspect-video bg-background">
          <ImageOrFallback
            src={match.thumbnail_path && fileUrl(match.thumbnail_path)}
            className="size-full object-cover"
            fallback={
              <span className="flex size-full items-center justify-center text-sm text-slate-400">
                {t("match.noThumbnail")}
              </span>
            }
          />
          <span className="absolute right-2 bottom-2 rounded bg-black/75 px-1.5 py-0.5 text-xs tabular-nums">
            {formatDuration(match.duration_sec)}
          </span>
        </div>
        <div className="flex items-center gap-3 p-3">
          <ImageOrFallback
            src={icon}
            className="size-11 shrink-0 rounded-md"
            fallback={
              <span className="flex size-11 shrink-0 items-center justify-center rounded-md bg-edge text-lg font-semibold">
                {match.champion.charAt(0).toUpperCase() || "?"}
              </span>
            }
          />
          <div className="min-w-0 flex-1">
            <div className="flex justify-between gap-2">
              <span className="truncate font-medium">{match.champion || t("match.unknownChampion")}</span>
              <span className="shrink-0 tabular-nums">{match.kda}</span>
            </div>
            <p className="truncate text-sm text-slate-400">{date}</p>
            <p className="text-sm text-kill">{formatWindowCount(match.clip_windows.length)}</p>
          </div>
        </div>
      </button>
      {confirming ? (
        <div
          role="alertdialog"
          aria-label={t("match.confirmTitle")}
          className="absolute inset-0 flex flex-col items-center justify-center gap-4 bg-background/95 p-4 text-center"
          onKeyDown={(event) => {
            if (event.key === "Escape" && !deleting) setConfirming(false);
          }}
        >
          <p className="text-sm">
            {t("match.confirm")}
          </p>
          <div className="flex gap-2">
            <button
              type="button"
              autoFocus
              disabled={deleting}
              className="button"
              onClick={() => setConfirming(false)}
            >
              {t("cancel")}
            </button>
            <button
              type="button"
              disabled={deleting}
              className="button border-death text-red-300"
              onClick={() => void confirmDelete()}
            >
              {deleting ? t("deleting") : t("delete")}
            </button>
          </div>
        </div>
      ) : (
        <button
          type="button"
          onClick={() => setConfirming(true)}
          aria-label={t("match.delete", { name: `${match.champion}, ${date}` })}
          className="absolute top-2 right-2 cursor-pointer rounded bg-black/75 px-2 py-1 text-xs hover:bg-red-700"
        >
          {t("delete")}
        </button>
      )}
    </li>
  );
}

interface ImageOrFallbackProps {
  src: string | null;
  className: string;
  fallback: ReactNode;
}

/** Pokazuje `fallback` także wtedy, gdy obrazu nie da się wczytać, np. bez internetu. */
function ImageOrFallback({ src, className, fallback }: ImageOrFallbackProps) {
  const [failedSrc, setFailedSrc] = useState<string | null>(null);
  if (!src || src === failedSrc) {
    return fallback;
  }
  return <img src={src} alt="" className={className} onError={() => setFailedSrc(src)} />;
}
