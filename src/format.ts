import { isTextKey, locale, t } from "./i18n.ts";

/** Data ISO 8601 (UTC) w strefie czasowej komputera. */
export function formatDate(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return new Intl.DateTimeFormat(locale(), { dateStyle: "medium", timeStyle: "short" }).format(
    date,
  );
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
  const form = new Intl.PluralRules(locale()).select(count);
  return t(`windows.${form === "one" || form === "few" ? form : "other"}`, { count });
}

/** Tłumaczy `ErrorInfo` z backendu; inne błędy pokazuje bez zmian. */
export function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "object" && error !== null && "code" in error) {
    const { code, params } = error as { code: string; params?: Record<string, string> };
    const key = `error.${code}`;
    return isTextKey(key) ? t(key, params) : code;
  }
  return String(error);
}
