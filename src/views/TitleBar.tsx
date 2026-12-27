import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import logo from "../../src-tauri/icons/ikona.svg?no-inline";
import { t } from "../i18n";

const appWindow = getCurrentWindow();

/** Zastępuje pasek tytułu Windows: przeciąga okno, a dwuklik je powiększa. */
export default function TitleBar() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const update = () => void appWindow.isMaximized().then(setMaximized, console.error);
    update();
    const unlisten = appWindow.onResized(update);
    return () => void unlisten.then((stop) => stop());
  }, []);

  const windowButton = (label: string, path: string, action: () => Promise<void>, hover: string) => (
    <button
      type="button"
      title={label}
      aria-label={label}
      onClick={() => void action().catch(console.error)}
      className={`grid w-11.5 cursor-default place-items-center text-slate-300 hover:text-white ${hover}`}
    >
      <svg aria-hidden viewBox="0 0 11 11" className="size-2.75" fill="none" stroke="currentColor">
        <path d={path} />
      </svg>
    </button>
  );

  return (
    <header data-tauri-drag-region className="flex h-11.5 shrink-0 select-none">
      {/* Bez zdarzeń myszy, aby za logo i nazwę też dało się przeciągać okno. */}
      <div className="pointer-events-none flex flex-1 items-center gap-2.5 pl-3">
        <img src={logo} alt="" className="size-8.5" />
        <h1 className="text-sm font-semibold">LoL Clip Recorder</h1>
      </div>
      {windowButton(t("window.minimize"), "M1 5.5h9", () => appWindow.minimize(), "hover:bg-edge")}
      {windowButton(
        t(maximized ? "window.restore" : "window.maximize"),
        maximized ? "M1.5 3.5h6v6h-6zM3.5 3.5v-2h6v6h-2" : "M1.5 1.5h8v8h-8z",
        () => appWindow.toggleMaximize(),
        "hover:bg-edge",
      )}
      {windowButton(t("window.hide"), "M1 1l9 9M10 1l-9 9", () => appWindow.close(), "hover:bg-red-600")}
    </header>
  );
}
