import { useEffect, useState } from "react";
import { appVersion, checkUpdate, installUpdate, onUpdateProgress } from "../backend";
import { errorText } from "../format";
import { t } from "../i18n";
import Icon from "./Icon";

type State =
  | { kind: "idle" | "checking" | "latest" }
  | { kind: "available"; version: string }
  | { kind: "downloading"; percent: number }
  | { kind: "failed"; text: string };

/** Numer wersji, sprawdzanie aktualizacji na GitHubie i jej instalacja. */
export default function UpdateField({ id }: { id: string }) {
  const [version, setVersion] = useState("");
  const [state, setState] = useState<State>({ kind: "idle" });

  useEffect(() => {
    appVersion().then(setVersion, (err) => console.error(err));
    // Pobieranie trwa dalej po wyjściu z ustawień, więc postęp wraca razem z tym widokiem.
    return onUpdateProgress((percent) => setState({ kind: "downloading", percent }));
  }, []);

  const fail = (err: unknown) => setState({ kind: "failed", text: errorText(err) });

  const check = async () => {
    setState({ kind: "checking" });
    try {
      const { available } = await checkUpdate();
      setState(available ? { kind: "available", version: available } : { kind: "latest" });
    } catch (err) {
      fail(err);
    }
  };

  const install = async () => {
    setState({ kind: "downloading", percent: 0 });
    try {
      if (!(await installUpdate())) setState({ kind: "latest" });
    } catch (err) {
      fail(err);
    }
  };

  const busy = state.kind === "checking" || state.kind === "downloading";
  return (
    <div className="flex min-h-9 flex-wrap items-center gap-x-4 gap-y-2">
      <span className="text-sm tabular-nums">{version}</span>
      {state.kind === "available" ? (
        <button id={id} type="button" className="button" onClick={() => void install()}>
          <Icon name="download" />
          {t("update.install")}
        </button>
      ) : (
        <button
          id={id}
          type="button"
          className="button"
          disabled={busy}
          onClick={() => void check()}
        >
          <Icon name="refresh" />
          {t("update.check")}
        </button>
      )}
      <p
        role="status"
        className={`min-w-0 text-sm break-words ${state.kind === "failed" ? "text-red-300" : "text-slate-400"}`}
      >
        {state.kind === "checking" && t("update.checking")}
        {state.kind === "latest" && t("update.latest")}
        {state.kind === "available" && t("update.available", { version: state.version })}
        {state.kind === "downloading" && t("update.downloading", { percent: state.percent })}
        {state.kind === "failed" && state.text}
      </p>
    </div>
  );
}
