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
      <svg viewBox="0 0 20 20" className="size-4.5" fill="none" stroke="currentColor" strokeWidth="1.5">
        <path
          strokeLinejoin="round"
          d="M2.5 15.5v-11a1 1 0 0 1 1-1h4l2 2.5h7a1 1 0 0 1 1 1v8.5a1 1 0 0 1-1 1h-13a1 1 0 0 1-1-1Z"
        />
      </svg>
    </button>
  );
}
