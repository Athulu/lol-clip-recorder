import assert from "node:assert/strict";
import { test } from "node:test";
import { buildIndex, iconUrl } from "../src/championIcons.ts";
import { errorText, formatDate, formatDuration, formatWindowCount } from "../src/format.ts";
import { DEFAULT_CONFIG, isValidConfig, withCurrent } from "../src/settings.ts";

test("czas trwania", () => {
  assert.equal(formatDuration(0), "00:00");
  assert.equal(formatDuration(1834.9), "30:34");
  assert.equal(formatDuration(3725), "1:02:05");
});

test("odmiana liczby okien akcji", () => {
  const forms = [0, 1, 2, 5, 12, 22].map(formatWindowCount);
  assert.deepEqual(forms, [
    "0 okien akcji",
    "1 okno akcji",
    "2 okna akcji",
    "5 okien akcji",
    "12 okien akcji",
    "22 okna akcji",
  ]);
});

test("niepoprawna data i błąd są pokazywane bez wyjątku", () => {
  assert.equal(formatDate("wczoraj"), "wczoraj");
  assert.match(formatDate("2026-12-19T12:00:00Z"), /2026/);
  assert.equal(errorText("Błąd z backendu"), "Błąd z backendu");
  assert.equal(errorText(new Error("x")), "x");
});

test("ikona postaci dla nazw różnych od identyfikatora", () => {
  const file = (names: Record<string, string>) => ({
    data: Object.fromEntries(Object.entries(names).map(([id, name]) => [id, { id, name }])),
  });
  const index = buildIndex("1.2.3", [
    file({ MonkeyKing: "Wukong", Kaisa: "Kai'Sa", Nunu: "Nunu & Willump" }),
    file({ Nunu: "Nunu i Willump" }),
  ]);
  const icon = (id: string) =>
    `https://ddragon.leagueoflegends.com/cdn/1.2.3/img/champion/${id}.png`;
  assert.equal(iconUrl(index, "Wukong"), icon("MonkeyKing"));
  assert.equal(iconUrl(index, "Kai'Sa"), icon("Kaisa"));
  assert.equal(iconUrl(index, "Nunu i Willump"), icon("Nunu"));
  assert.equal(iconUrl(index, "Nowa Postać"), null);
  assert.equal(iconUrl(index, ""), null);
  assert.equal(iconUrl(null, "Wukong"), null);
});

test("ustawienia z błędnymi sekundami nie przechodzą", () => {
  assert.ok(isValidConfig(DEFAULT_CONFIG));
  for (const merge_window of [Number.NaN, -1, 1.5, 301]) {
    assert.ok(!isValidConfig({ ...DEFAULT_CONFIG, merge_window }));
  }
});

test("bieżąca wartość spoza listy pozostaje do wyboru", () => {
  assert.deepEqual(withCurrent([30, 60], 60), [30, 60]);
  assert.deepEqual(withCurrent([30, 60], 144), [30, 60, 144]);
});
