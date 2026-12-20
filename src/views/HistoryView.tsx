import { useCallback, useEffect, useState } from "react";
import {
  deleteClip,
  deleteMatch,
  listClips,
  listMatches,
  onMatchSaved,
  revealClip,
  revealMatch,
} from "../backend";
import { iconUrl, useChampionIndex } from "../championIcons";
import { errorText, formatDate, formatDuration, formatWindowCount } from "../format";
import { t } from "../i18n";
import type { ClipInfo, MatchMetadata } from "../types";
import Icon, { type IconName } from "./Icon";
import MediaCard from "./MediaCard";
import type { ToastMessage } from "./Toast";

export type HistoryTab = "matches" | "clips";

interface HistoryViewProps {
  tab: HistoryTab;
  onTab: (tab: HistoryTab) => void;
  onOpen: (match: MatchMetadata) => void;
  onOpenClip: (clip: ClipInfo) => void;
  onToast: (toast: ToastMessage) => void;
}

export default function HistoryView({ tab, onTab, onOpen, onOpenClip, onToast }: HistoryViewProps) {
  const [matches, setMatches] = useState<MatchMetadata[] | null>(null);
  const [clips, setClips] = useState<ClipInfo[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const championIndex = useChampionIndex();

  const load = useCallback(async () => {
    try {
      setMatches(await listMatches());
      // Osobno, bo przy pierwszym wyświetleniu powstają miniaturki klipów.
      setClips(await listClips());
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
    return onMatchSaved(() => void load());
  }, [load]);

  const remove = async (action: Promise<void>) => {
    try {
      await action;
    } catch (err) {
      setError(errorText(err));
      return;
    }
    await load();
  };

  const reveal = (action: Promise<void>) =>
    void action.catch((err) => onToast({ kind: "error", text: errorText(err) }));

  const tabButton = (name: HistoryTab, icon: IconName, label: string) => (
    <button
      type="button"
      role="tab"
      aria-selected={tab === name}
      onClick={() => onTab(name)}
      className={`-mb-px flex cursor-pointer items-center gap-2 border-b-2 border-transparent px-3 py-2 text-sm text-slate-400 hover:text-white aria-selected:text-white ${name === "clips" ? "aria-selected:border-kill" : "aria-selected:border-accent"}`}
    >
      <Icon name={icon} className={`size-4 ${name === "clips" ? "text-kill" : ""}`} />
      {label}
    </button>
  );

  const matchCard = (match: MatchMetadata) => {
    const date = formatDate(match.created_at);
    const name = `${match.champion}, ${date}`;
    const clipCount = clips?.filter((clip) => clip.id === match.id).length ?? 0;
    const hasFile = match.video_path !== "" || match.clip_windows.some((window) => window.path);
    return (
      <MediaCard
        key={match.id}
        thumbnail={match.thumbnail_path}
        duration={formatDuration(match.duration_sec)}
        badge={clipCount > 0 ? `★ ${clipCount}` : null}
        badgeTitle={t("match.clipCount", { count: clipCount })}
        icon={iconUrl(championIndex, match.champion)}
        champion={match.champion}
        side={match.kda}
        details={date}
        footer={
          match.clip_windows.length === 0 && match.recording_mode === "actions"
            ? t("windows.none")
            : formatWindowCount(match.clip_windows.length)
        }
        openLabel={t("match.open", { name })}
        deleteLabel={t("match.delete", { name })}
        confirmTitle={t("match.confirmTitle")}
        confirmText={t("match.confirm")}
        onOpen={() => onOpen(match)}
        onReveal={hasFile ? () => reveal(revealMatch(match.id)) : null}
        onDelete={() => remove(deleteMatch(match.id))}
      />
    );
  };

  const clipCard = (clip: ClipInfo) => {
    const known = clip.start_sec !== null && clip.end_sec !== null;
    const part = known
      ? `${formatDuration(clip.start_sec ?? 0)} – ${formatDuration(clip.end_sec ?? 0)}`
      : clip.file;
    const name = `${clip.champion}, ${part}`;
    return (
      <MediaCard
        key={`${clip.id}/${clip.file}`}
        gold
        thumbnail={clip.thumbnail_path}
        duration={known ? formatDuration((clip.end_sec ?? 0) - (clip.start_sec ?? 0)) : null}
        badge={t(clip.hotkey ? "clip.badgeHotkey" : "clip.badge")}
        icon={iconUrl(championIndex, clip.champion)}
        champion={clip.champion}
        details={formatDate(clip.created_at)}
        footer={part}
        openLabel={t("clip.open", { name })}
        deleteLabel={t("clip.delete", { name })}
        confirmTitle={t("clip.confirmTitle")}
        confirmText={t("clip.confirm")}
        onOpen={() => onOpenClip(clip)}
        onReveal={() => reveal(revealClip(clip.id, clip.file))}
        onDelete={() => remove(deleteClip(clip.id, clip.file))}
      />
    );
  };

  const cards = tab === "matches" ? matches?.map(matchCard) : clips?.map(clipCard);
  return (
    <section>
      <h2 className="sr-only">{t("history.title")}</h2>
      <div role="tablist" className="mb-4 flex gap-2 border-b border-edge">
        {tabButton("matches", "match", t("history.matches", { count: matches?.length ?? "…" }))}
        {tabButton("clips", "star", t("history.clips", { count: clips?.length ?? "…" }))}
      </div>
      {error && (
        <div
          role="alert"
          className="mb-4 flex items-center justify-between gap-4 rounded-lg border border-death/50 bg-panel px-4 py-3 text-sm"
        >
          <span className="min-w-0 break-words">{error}</span>
          <button type="button" className="button shrink-0" onClick={() => void load()}>
            <Icon name="refresh" />
            {t("refresh")}
          </button>
        </div>
      )}
      {!cards && !error && <p className="text-slate-400">{t("loading")}</p>}
      {cards?.length === 0 && (
        <div className="rounded-lg border border-dashed border-edge bg-panel px-6 py-16 text-center">
          <p className="font-medium">{t(tab === "matches" ? "history.empty" : "clips.empty")}</p>
          <p className="mx-auto mt-2 max-w-xl text-sm text-slate-400">
            {t(tab === "matches" ? "history.emptyHint" : "clips.emptyHint")}
          </p>
        </div>
      )}
      {cards && cards.length > 0 && (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-4">{cards}</ul>
      )}
    </section>
  );
}
