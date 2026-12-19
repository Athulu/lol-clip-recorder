import { useCallback, useEffect, useState } from "react";
import { onRecordingError } from "./backend";
import type { MatchMetadata } from "./types";
import HistoryView from "./views/HistoryView";
import PlayerView from "./views/PlayerView";
import SettingsView from "./views/SettingsView";
import Toast, { type ToastMessage } from "./views/Toast";

type View = { name: "history" | "settings" } | { name: "player"; match: MatchMetadata };

export default function App() {
  const [view, setView] = useState<View>({ name: "history" });
  const [recordingError, setRecordingError] = useState<string | null>(null);
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const closeToast = useCallback(() => setToast(null), []);

  useEffect(() => onRecordingError(setRecordingError), []);

  const navButton = (name: "history" | "settings", label: string) => (
    <button
      type="button"
      aria-current={view.name === name ? "page" : undefined}
      onClick={() => setView({ name })}
      className="cursor-pointer rounded-md px-3 py-1.5 text-sm text-slate-300 hover:bg-edge aria-[current]:bg-edge aria-[current]:text-white"
    >
      {label}
    </button>
  );

  return (
    <div className="flex min-h-screen flex-col">
      <header className="sticky top-0 z-10 flex items-center gap-6 border-b border-edge bg-panel px-6 py-3">
        <h1 className="text-lg font-semibold">LoL Clip Recorder</h1>
        <nav aria-label="Widoki" className="flex gap-1">
          {navButton("history", "Historia")}
          {navButton("settings", "Ustawienia")}
        </nav>
      </header>
      {recordingError && (
        <div
          role="alert"
          className="flex items-center justify-between gap-4 border-b border-death/50 bg-death/10 px-6 py-3 text-sm"
        >
          <span className="min-w-0 break-words">Problem z nagrywaniem: {recordingError}</span>
          <button type="button" className="button shrink-0" onClick={() => setRecordingError(null)}>
            Zamknij
          </button>
        </div>
      )}
      <main className="flex-1 p-6">
        {view.name === "history" && (
          <HistoryView onOpen={(match) => setView({ name: "player", match })} />
        )}
        {view.name === "settings" && <SettingsView />}
        {view.name === "player" && (
          <PlayerView
            match={view.match}
            onBack={() => setView({ name: "history" })}
            onToast={setToast}
          />
        )}
      </main>
      <Toast toast={toast} onClose={closeToast} />
    </div>
  );
}
