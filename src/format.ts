const dateFormat = new Intl.DateTimeFormat("pl-PL", { dateStyle: "medium", timeStyle: "short" });
const plural = new Intl.PluralRules("pl-PL");

/** Data ISO 8601 (UTC) w strefie czasowej komputera. */
export function formatDate(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? iso : dateFormat.format(date);
}

/** `MM:SS`, a od godziny `H:MM:SS`. */
export function formatDuration(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const two = (value: number) => String(value).padStart(2, "0");
  const hours = Math.floor(total / 3600);
  const rest = `${two(Math.floor(total / 60) % 60)}:${two(total % 60)}`;
  return hours > 0 ? `${hours}:${rest}` : rest;
}

export function formatWindowCount(count: number): string {
  const forms: Partial<Record<Intl.LDMLPluralRule, string>> = {
    one: "okno akcji",
    few: "okna akcji",
  };
  return `${count} ${forms[plural.select(count)] ?? "okien akcji"}`;
}

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
