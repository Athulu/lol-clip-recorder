import { useEffect } from "react";
import { t } from "../i18n";
import Icon, { type IconName } from "./Icon";

const VISIBLE_MS = 6000;

export interface ToastMessage {
  kind: "ok" | "error";
  text: string;
  action?: { label: string; icon: IconName; run: () => void };
}

interface ToastProps {
  toast: ToastMessage | null;
  onClose: () => void;
}

/** Potwierdzenie znika samo, a błąd czeka na zamknięcie. */
export default function Toast({ toast, onClose }: ToastProps) {
  useEffect(() => {
    if (toast?.kind !== "ok") return;
    const timer = setTimeout(onClose, VISIBLE_MS);
    return () => clearTimeout(timer);
  }, [toast, onClose]);

  return (
    <div role="status" className="fixed right-6 bottom-6 z-30 max-w-lg">
      {toast && (
        <div
          className={`flex items-center gap-4 rounded-lg border bg-panel px-4 py-3 text-sm shadow-lg ${toast.kind === "ok" ? "border-accent" : "border-death"}`}
        >
          <span className="min-w-0 wrap-anywhere">{toast.text}</span>
          {toast.action && (
            <button type="button" className="button shrink-0" onClick={toast.action.run}>
              <Icon name={toast.action.icon} />
              {toast.action.label}
            </button>
          )}
          <button type="button" className="button shrink-0" onClick={onClose}>
            <Icon name="close" />
            {t("close")}
          </button>
        </div>
      )}
    </div>
  );
}
