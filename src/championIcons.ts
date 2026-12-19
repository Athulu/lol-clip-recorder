import { useEffect, useState } from "react";

const DATA_DRAGON = "https://ddragon.leagueoflegends.com";
const CACHE_KEY = "champion-icons";
/** API gry podaje nazwę postaci, a nie identyfikator, np. „Wukong” zamiast `MonkeyKing`. */
const LOCALES = ["en_US", "pl_PL"];

interface ChampionFile {
  data: Record<string, { id: string; name: string }>;
}

export interface ChampionIndex {
  version: string;
  /** Uproszczona nazwa postaci → identyfikator w Data Dragon. */
  ids: Record<string, string>;
}

const simplify = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

export function buildIndex(version: string, files: ChampionFile[]): ChampionIndex {
  const ids: Record<string, string> = {};
  for (const { data } of files) {
    for (const { id, name } of Object.values(data)) {
      ids[simplify(id)] = id;
      ids[simplify(name)] = id;
    }
  }
  return { version, ids };
}

export function iconUrl(index: ChampionIndex | null, champion: string): string | null {
  const id = index?.ids[simplify(champion)];
  return index && id ? `${DATA_DRAGON}/cdn/${index.version}/img/champion/${id}.png` : null;
}

function readCache(): ChampionIndex | null {
  try {
    const cached = JSON.parse(localStorage.getItem(CACHE_KEY) ?? "null");
    return typeof cached?.version === "string" && cached.ids ? cached : null;
  } catch {
    return null;
  }
}

async function fetchJson<T>(path: string): Promise<T> {
  const response = await fetch(`${DATA_DRAGON}${path}`);
  if (!response.ok) {
    throw new Error(`Data Dragon: ${response.status}`);
  }
  return response.json();
}

async function fetchIndex(cached: ChampionIndex | null): Promise<ChampionIndex> {
  const [version] = await fetchJson<string[]>("/api/versions.json");
  if (!version) {
    throw new Error("Data Dragon: brak wersji");
  }
  if (cached?.version === version) {
    return cached;
  }
  const files = LOCALES.map((locale) =>
    fetchJson<ChampionFile>(`/cdn/${version}/data/${locale}/champion.json`),
  );
  const index = buildIndex(version, await Promise.all(files));
  localStorage.setItem(CACHE_KEY, JSON.stringify(index));
  return index;
}

/** Bez internetu zwraca ostatnio pobrany spis albo `null`; ikonę zastępuje wtedy inicjał. */
export function useChampionIndex(): ChampionIndex | null {
  const [index, setIndex] = useState(readCache);
  useEffect(() => {
    let active = true;
    fetchIndex(readCache()).then(
      (fresh) => active && setIndex(fresh),
      () => {},
    );
    return () => {
      active = false;
    };
  }, []);
  return index;
}
