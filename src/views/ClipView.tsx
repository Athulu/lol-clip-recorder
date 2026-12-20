import { useState } from "react";
import { revealClip } from "../backend";
import { errorText, formatDate, formatDuration } from "../format";
import { t } from "../i18n";
import type { ClipInfo } from "../types";
import Icon from "./Icon";
import type { ToastMessage } from "./Toast";
import VideoPlayer from "./VideoPlayer";

interface ClipViewProps {
  clip: ClipInfo;
  onBack: () => void;
  onToast: (toast: ToastMessage) => void;
}

export default function ClipView({ clip, onBack, onToast }: ClipViewProps) {
  const [failed, setFailed] = useState(false);
  const reveal = () =>
    revealClip(clip.id, clip.file).catch((err) =>
      onToast({ kind: "error", text: errorText(err) }),
    );

  return (
    <section>
      <div className="mb-4 flex items-center gap-4">
        <button
          type="button"
          title={t("player.back")}
          aria-label={t("player.back")}
          className="button px-2"
          onClick={onBack}
        >
          <Icon name="back" />
        </button>
        <h2 className="text-xl font-semibold">{clip.champion || t("match.unknownChampion")}</h2>
        <span className="rounded bg-kill px-1.5 py-0.5 text-xs font-semibold text-black">
          {t(clip.hotkey ? "clip.badgeHotkey" : "clip.badge")}
        </span>
        <p className="min-w-0 flex-1 truncate text-sm text-slate-400 tabular-nums">
          {formatDate(clip.created_at)}
          {" · "}
          {clip.start_sec !== null && clip.end_sec !== null
            ? `${formatDuration(clip.start_sec)} – ${formatDuration(clip.end_sec)}`
            : clip.file}
        </p>
        <button type="button" className="button shrink-0" onClick={() => void reveal()}>
          <Icon name="folder" />
          {t("reveal")}
        </button>
      </div>
      {failed && (
        <p
          role="alert"
          className="mb-2 rounded-lg border border-death/50 bg-panel px-4 py-3 text-sm break-words"
        >
          {t("player.failed", { path: clip.path })}
        </p>
      )}
      <VideoPlayer
        path={clip.path}
        autoPlay
        className="max-h-[calc(100vh-10rem)]"
        onError={() => setFailed(true)}
      />
    </section>
  );
}
