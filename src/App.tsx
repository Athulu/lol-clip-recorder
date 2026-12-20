import { useCallback, useEffect, useState } from "react";
import { getConfig, onRecordingError, takeStartupNotices } from "./backend";
import { errorText } from "./format";
import { setLanguage, t } from "./i18n";
import type { ClipInfo, ErrorInfo, Language, MatchMetadata } from "./types";
import ClipView from "./views/ClipView";
import HistoryView, { type HistoryTab } from "./views/HistoryView";
import PlayerView from "./views/PlayerView";
import Icon, { type IconName } from "./views/Icon";
import SettingsView from "./views/SettingsView";
import Toast, { type ToastMessage } from "./views/Toast";

type View =
  | { name: "history" | "settings" }
  | { name: "player"; match: MatchMetadata }
  /** `match` to widok, do którego wraca klip otwarty z meczu. */
  | { name: "clip"; clip: ClipInfo; match?: MatchMetadata };

export default function App() {
  const [view, setView] = useState<View>({ name: "history" });
  const [historyTab, setHistoryTab] = useState<HistoryTab>("matches");
  const [language, showLanguage] = useState<Language | null>(null);
  const [recordingError, setRecordingError] = useState<ErrorInfo | null>(null);
  const [notices, setNotices] = useState<ErrorInfo[]>([]);
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const closeToast = useCallback(() => setToast(null), []);

  const changeLanguage = useCallback((next: Language) => {
    setLanguage(next);
    document.documentElement.lang = next;
    showLanguage(next);
  }, []);

  useEffect(() => onRecordingError(setRecordingError), []);

  useEffect(() => {
    // Uszkodzony plik ustawień zgłasza widok ustawień; tutaj zostaje polski.
    getConfig().then(
      (config) => changeLanguage(config.language),
      () => changeLanguage("pl"),
    );
    takeStartupNotices().then(
      (fresh) => setNotices((current) => [...current, ...fresh]),
      (error) => console.error(error),
    );
  }, [changeLanguage]);

  // Czeka na ustawienia, aby interfejs nie mignął w innym języku.
  if (language === null) return null;

  // Odtwarzacz i klip należą do historii.
  const section = view.name === "settings" ? "settings" : "history";
  const navButton = (name: "history" | "settings", icon: IconName, label: string) => (
    <button
      type="button"
      aria-current={section === name ? "page" : undefined}
      onClick={() => setView({ name })}
      className="flex min-w-40 cursor-pointer items-center justify-center gap-2 rounded-lg px-5 py-2 text-sm font-medium text-slate-400 hover:text-white aria-[current]:bg-accent aria-[current]:text-white"
    >
      <Icon name={icon} />
      {label}
    </button>
  );

  return (
    <div className="flex h-screen flex-col">
      <header className="flex shrink-0 justify-center border-b border-edge bg-panel px-6 py-2">
        <h1 className="sr-only">LoL Clip Recorder</h1>
        <nav aria-label={t("nav.label")} className="flex gap-1 rounded-xl bg-background p-1">
          {navButton("history", "history", t("nav.history"))}
          {navButton("settings", "settings", t("nav.settings"))}
        </nav>
      </header>
      {recordingError && (
        <Banner
          text={t("recording.problem", { error: errorText(recordingError) })}
          onClose={() => setRecordingError(null)}
        />
      )}
      {notices.map((notice) => (
        <Banner
          key={JSON.stringify(notice)}
          text={errorText(notice)}
          onClose={() => setNotices(notices.filter((other) => other !== notice))}
        />
      ))}
      {/* Przewija się sama treść, więc pasek przewijania zaczyna się pod nagłówkiem. */}
      <main key={view.name} className="min-h-0 flex-1 overflow-y-auto p-6">
        {view.name === "history" && (
          <HistoryView
            tab={historyTab}
            onTab={setHistoryTab}
            onOpen={(match) => setView({ name: "player", match })}
            onOpenClip={(clip) => setView({ name: "clip", clip })}
            onToast={setToast}
          />
        )}
        {view.name === "settings" && (
          <SettingsView onLanguage={changeLanguage} onToast={setToast} />
        )}
        {view.name === "player" && (
          <PlayerView
            match={view.match}
            onBack={() => setView({ name: "history" })}
            onOpenClip={(clip) => setView({ name: "clip", clip, match: view.match })}
            onToast={setToast}
          />
        )}
        {view.name === "clip" && (
          <ClipView
            clip={view.clip}
            onBack={() =>
              setView(view.match ? { name: "player", match: view.match } : { name: "history" })
            }
            onToast={setToast}
          />
        )}
      </main>
      <Toast toast={toast} onClose={closeToast} />
    </div>
  );
}

function Banner({ text, onClose }: { text: string; onClose: () => void }) {
  return (
    <div
      role="alert"
      className="flex shrink-0 items-center justify-between gap-4 border-b border-death/50 bg-death/10 px-6 py-3 text-sm"
    >
      <span className="min-w-0 break-words">{text}</span>
      <button type="button" className="button shrink-0" onClick={onClose}>
        <Icon name="close" />
        {t("close")}
      </button>
    </div>
  );
}
