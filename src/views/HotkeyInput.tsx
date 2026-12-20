import { useRef, useState } from "react";
import { hotkeyFrom, hotkeyLabel, isModifier, modifierNames } from "../hotkey";
import { t } from "../i18n";
import Icon from "./Icon";

interface HotkeyInputProps {
  id: string;
  value: string;
  onChange: (hotkey: string) => void;
}

/** Po kliknięciu czeka na skrót i zapisuje pierwszą poprawną kombinację. Esc anuluje. */
export default function HotkeyInput({ id, value, onChange }: HotkeyInputProps) {
  const [listening, setListening] = useState(false);
  const [held, setHeld] = useState<string[]>([]);
  const [rejected, setRejected] = useState(false);
  const captured = useRef(false);

  const stop = () => {
    setListening(false);
    setHeld([]);
    setRejected(false);
  };

  const prompt = rejected
    ? t("settings.hotkeyRejected")
    : held.length > 0
      ? `${held.join(" + ")} + …`
      : t("settings.hotkeyPress");

  return (
    <button
      id={id}
      type="button"
      aria-describedby={`${id}-value`}
      className={`input flex cursor-pointer items-center justify-between gap-3 text-left ${listening ? "border-accent" : "hover:border-scroll"}`}
      onClick={() => setListening(true)}
      onBlur={stop}
      onKeyDown={(event) => {
        if (!listening) return;
        event.preventDefault();
        captured.current = true;
        if (event.repeat) return;
        if (event.key === "Escape") return stop();
        if (isModifier(event)) {
          setRejected(false);
          return setHeld(modifierNames(event));
        }
        const hotkey = hotkeyFrom(event);
        if (!hotkey) return setRejected(true);
        stop();
        if (hotkey !== value) onChange(hotkey);
      }}
      onKeyUp={(event) => {
        // Puszczenie spacji klika przycisk, więc ustawiona jako skrót otworzyłaby pole ponownie.
        if (captured.current) event.preventDefault();
        captured.current = false;
        if (listening) setHeld(modifierNames(event));
      }}
    >
      <span id={`${id}-value`} aria-live="polite" className={listening ? "text-accent" : ""}>
        {listening ? prompt : hotkeyLabel(value)}
      </span>
      <Icon name="keyboard" className="size-4.5 text-slate-400" />
    </button>
  );
}
