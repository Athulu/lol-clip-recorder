import { formatDate } from "../format";
import type { MatchMetadata } from "../types";

interface PlayerViewProps {
  match: MatchMetadata;
  onBack: () => void;
}

/** Miejsce na odtwarzacz z Etapu 6. */
export default function PlayerView({ match, onBack }: PlayerViewProps) {
  return (
    <section>
      <button type="button" className="button mb-4" onClick={onBack}>
        Wróć do historii
      </button>
      <h2 className="text-xl font-semibold">
        {match.champion} <span className="tabular-nums">{match.kda}</span>
      </h2>
      <p className="mb-4 text-sm text-slate-400">{formatDate(match.created_at)}</p>
      <div className="flex aspect-video max-h-[60vh] w-full items-center justify-center rounded-lg border border-dashed border-edge bg-panel text-slate-400">
        Odtwarzacz pojawi się w kolejnym etapie.
      </div>
    </section>
  );
}
