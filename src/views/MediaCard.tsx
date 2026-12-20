import { type ReactNode, useState } from "react";
import { fileUrl } from "../backend";
import { t } from "../i18n";
import Icon from "./Icon";
import RevealButton from "./RevealButton";

interface MediaCardProps {
  /** Złote wyróżnienie klipów użytkownika. */
  gold?: boolean;
  thumbnail: string | null;
  duration: string | null;
  badge: string | null;
  badgeTitle?: string;
  icon: string | null;
  champion: string;
  side?: string;
  details: string;
  footer: string;
  openLabel: string;
  deleteLabel: string;
  confirmTitle: string;
  confirmText: string;
  onOpen: () => void;
  onReveal: (() => void) | null;
  onDelete: () => Promise<void>;
}

/** Kafelek meczu lub klipu w historii. */
export default function MediaCard(props: MediaCardProps) {
  const { gold, thumbnail, duration, badge, champion, onDelete } = props;
  const [confirming, setConfirming] = useState(false);
  const [deleting, setDeleting] = useState(false);

  const confirmDelete = async () => {
    setDeleting(true);
    await onDelete();
    // Po udanym usunięciu kafelka już nie ma; po błędzie wraca do zwykłego stanu.
    setDeleting(false);
    setConfirming(false);
  };

  return (
    <li
      className={`relative overflow-hidden rounded-lg border bg-panel transition-colors ${gold ? "border-kill/70 hover:border-kill" : "border-edge hover:border-accent"}`}
    >
      <button
        type="button"
        onClick={props.onOpen}
        inert={confirming}
        aria-label={props.openLabel}
        className="block w-full cursor-pointer text-left"
      >
        <div className="relative aspect-video bg-background">
          <ImageOrFallback
            src={thumbnail && fileUrl(thumbnail)}
            className="size-full object-cover"
            fallback={
              <span className="flex size-full items-center justify-center text-sm text-slate-400">
                {t("match.noThumbnail")}
              </span>
            }
          />
          {badge && (
            <span
              title={props.badgeTitle}
              className="absolute top-2 left-2 rounded bg-kill px-1.5 py-0.5 text-xs font-semibold text-black"
            >
              {badge}
            </span>
          )}
          {duration && (
            <span className="absolute right-2 bottom-2 rounded bg-black/75 px-1.5 py-0.5 text-xs tabular-nums">
              {duration}
            </span>
          )}
        </div>
        <div className="flex items-center gap-3 p-3 pr-12">
          <ImageOrFallback
            src={props.icon}
            className="size-11 shrink-0 rounded-md"
            fallback={
              <span className="flex size-11 shrink-0 items-center justify-center rounded-md bg-edge text-lg font-semibold">
                {champion.charAt(0).toUpperCase() || "?"}
              </span>
            }
          />
          <div className="min-w-0 flex-1">
            <div className="flex justify-between gap-2">
              <span className="truncate font-medium">
                {champion || t("match.unknownChampion")}
              </span>
              <span className="shrink-0 tabular-nums">{props.side}</span>
            </div>
            <p className="truncate text-sm text-slate-400">{props.details}</p>
            <p className="truncate text-sm text-kill tabular-nums">{props.footer}</p>
          </div>
        </div>
      </button>
      {confirming ? (
        <div
          role="alertdialog"
          aria-label={props.confirmTitle}
          className="absolute inset-0 flex flex-col items-center justify-center gap-4 bg-background/95 p-4 text-center"
          onKeyDown={(event) => {
            if (event.key === "Escape" && !deleting) setConfirming(false);
          }}
        >
          <p className="text-sm">{props.confirmText}</p>
          <div className="flex gap-2">
            <button
              type="button"
              autoFocus
              disabled={deleting}
              className="button"
              onClick={() => setConfirming(false)}
            >
              <Icon name="close" />
              {t("cancel")}
            </button>
            <button
              type="button"
              disabled={deleting}
              className="button border-death text-red-300"
              onClick={() => void confirmDelete()}
            >
              <Icon name="trash" />
              {deleting ? t("deleting") : t("delete")}
            </button>
          </div>
        </div>
      ) : (
        <>
          {props.onReveal && (
            <RevealButton
              label={t("reveal")}
              className="absolute right-2 bottom-3"
              onClick={props.onReveal}
            />
          )}
          <button
            type="button"
            onClick={() => setConfirming(true)}
            title={t("delete")}
            aria-label={props.deleteLabel}
            className="absolute top-2 right-2 flex size-8 cursor-pointer items-center justify-center rounded bg-black/75 hover:bg-red-700"
          >
            <Icon name="trash" />
          </button>
        </>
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
