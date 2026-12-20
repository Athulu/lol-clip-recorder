import Icon from "./Icon";

interface RevealButtonProps {
  label: string;
  disabled?: boolean;
  className?: string;
  onClick: () => void;
}

/** Przycisk z ikoną folderu, który pokazuje plik w Eksploratorze. */
export default function RevealButton({
  label,
  disabled,
  className = "",
  onClick,
}: RevealButtonProps) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      disabled={disabled}
      onClick={onClick}
      className={`flex size-8 shrink-0 cursor-pointer items-center justify-center rounded text-slate-400 hover:bg-edge hover:text-white disabled:cursor-default disabled:opacity-50 ${className}`}
    >
      <Icon name="folder" />
    </button>
  );
}
