import { useCallback, useEffect, useRef, useState } from "react";
import { getConfig, onRecordingError, takeStartupNotices } from "./backend";
import { errorText } from "./format";
import { setLanguage, t } from "./i18n";
import type { ClipInfo, ErrorInfo, Language, MatchMetadata } from "./types";
import ClipView from "./views/ClipView";
import HistoryView, { type HistoryTab } from "./views/HistoryView";
import PlayerView from "./views/PlayerView";
import Icon, { type IconName } from "./views/Icon";
import SettingsView from "./views/SettingsView";
import TitleBar from "./views/TitleBar";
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
  const main = useRef<HTMLElement>(null);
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

  const showHistory = (tab: HistoryTab) => {
    setHistoryTab(tab);
    setView({ name: "history" });
    // Obie listy dzielą jeden przewijany panel.
    main.current?.scrollTo(0, 0);
  };
  // Klip otwarty z meczu należy do meczów, a z listy klipów do klipów.
  const inMatches = view.name === "player" || (view.name === "clip" && view.match !== undefined);
  const section = view.name === "settings" ? "settings" : inMatches ? "matches" : historyTab;
  const navButton = (
    name: typeof section,
    icon: IconName,
    label: string,
    onClick: () => void,
    className = "",
  ) => (
    <button
      type="button"
      aria-label={label}
      aria-current={section === name ? "page" : undefined}
      onClick={onClick}
      className={`group relative flex size-11 cursor-pointer items-center justify-center rounded-xl text-slate-400 hover:bg-edge hover:text-white aria-[current]:bg-accent aria-[current]:text-white ${className}`}
    >
      <Icon name={icon} className="size-5.5" />
      <span className="pointer-events-none absolute left-full z-20 ml-3 hidden rounded-md border border-edge bg-panel px-2.5 py-1.5 text-xs font-medium whitespace-nowrap text-slate-200 shadow-lg shadow-black/50 group-hover:block group-focus-visible:block">
        {label}
      </span>
    </button>
  );

  return (
    <div className="flex h-screen flex-col bg-panel">
      <TitleBar />
      <div className="flex min-h-0 flex-1">
        <nav aria-label={t("nav.label")} className="flex w-16 shrink-0 flex-col items-center gap-2 py-3">
          {navButton("matches", "match", t("nav.matches"), () => showHistory("matches"))}
          {navButton("clips", "star", t("nav.clips"), () => showHistory("clips"))}
          {navButton(
            "settings",
            "settings",
            t("nav.settings"),
            () => setView({ name: "settings" }),
            "mt-auto",
          )}
        </nav>
        <div className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-tl-2xl border-t border-l border-edge bg-background">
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
          <main ref={main} key={view.name} className="min-h-0 flex-1 overflow-y-auto p-5">
            {view.name === "history" && (
              <HistoryView
                tab={historyTab}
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
        </div>
      </div>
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
