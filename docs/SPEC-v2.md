# LoL Clip Recorder: specyfikacja zmian v2

> **Dokument historyczny.** Aktualne działanie aplikacji opisuje [SPECYFIKACJA.md](SPECYFIKACJA.md). Gdy dokumenty się różnią, obowiązuje ona.

Status: **zaakceptowana 2026-12-19, etapy 7–13 wdrożone**. To, co wymaga prawdziwej gry, jest na liście w `TEST.md`.

Dokument uzupełnia `SPEC.md`. Tam, gdzie się różnią (układ folderu nagrań, lista enkoderów, pola modeli), obowiązuje ta wersja.

## 1. Co się zmieni

| Prośba | Rozwiązanie | Sekcja |
| --- | --- | --- |
| Uporządkowany folder nagrań | Folder na dzień, w nim folder na mecz, a w nim osobno filmy, powtórki i dane | 2 |
| Przeniesienie istniejących filmów | Jednorazowa migracja przy pierwszym starcie nowej wersji | 3 |
| Zapisywanie tylko scen z akcji | Ustawienie „Co zachować po meczu” | 4 |
| F3 zapisuje ostatnie 15 sekund | Globalny skrót działający w trakcie meczu | 5 |
| Otwieranie folderu z zaznaczonym plikiem | Przycisk przy każdym meczu i każdej powtórce | 6 |
| Ładniejsze okno akcji | Jednakowe kafelki, grupowanie „Asysta ×3”, cienki pasek przewijania | 7 |
| Widoczne ręcznie wycięte klipy | Osobna sekcja „Moje klipy” w Historii i w widoku meczu | 7.1 |
| Wybór języka | Polski lub angielski w Ustawieniach | 7.2 |
| Mniejsze pliki w 1080p60 | Niższy bitrate, HEVC do wyboru | 8 |

O zapisywaniu samych akcji były w wiadomości dwa zdania. Opisują to samo, więc powstaje jedno ustawienie.

## 2. Układ folderu nagrań

```text
LoLClips\
  2026-12-19\
    15-13 Lissandra\
      mecz.mkv                              pełne nagranie (tylko w trybie „Cały mecz”)
      powtorki\
        01 00m31s Smierc, Asysta.mp4        zapisane automatycznie
        02 01m03s Smierc, Asysta.mp4
        F3 12m40s.mp4                       zapisane klawiszem
      klipy\
        00m31s-01m17s.mp4                   wycięte ręcznie na osi czasu
      dane\
        mecz.json
        miniatura.jpg
        klipy\                              miniaturki klipów
    20-02 Dr Mundo\
      ...
```

- Data i godzina w nazwach to lokalny czas rozpoczęcia meczu, taki sam jak w Historii. Mecz rozpoczęty przed północą zostaje w dniu rozpoczęcia.
- Znaki niedozwolone w nazwach plików Windows są usuwane. Nieznana postać daje nazwę `15-13 Mecz`. Gdy folder już istnieje, nowy dostaje dopisek ` (2)`.
- Stałym identyfikatorem meczu pozostaje `id` zapisane w `dane\mecz.json`. Nazwę folderu można więc zmienić ręcznie i mecz nie zniknie z Historii.
- Ścieżki nadal wynikają z położenia plików, a nie z treści JSON, dzięki czemu cały folder `LoLClips` można przenieść.
- Usunięcie meczu w aplikacji kasuje `mecz.mkv` i `powtorki` (także te z F3). Ręcznie wycięte klipy zostają, tak jak dziś. Jeśli mecz je ma, zostają też `dane`, żeby klip nadal pokazywał postać i datę, a mecz znika z listy dzięki polu `deleted`. Bez klipów znika cały folder. Komunikat potwierdzenia wymienia, co zniknie.

**Zmiany w kodzie:** `library.rs` (`MatchFiles`, `list_matches`, `delete_match`, `export_clip`), `session.rs` oraz `commands.rs`. Dostęp odtwarzacza do plików (`allow_recordings`) musi objąć podfoldery.

## 3. Migracja istniejących nagrań

Na 2026-12-19, godz. 23:00, w folderze jest 9 meczów (16,4 GB, 2 godz. 50 min) i 4 ręcznie wycięte klipy.

1. Migracja rusza przy starcie aplikacji, przed włączeniem wykrywania meczów. Dzięki temu nie dotknie trwającego nagrania.
2. Dla każdego `match_<id>.json` wyznaczany jest folder docelowy na podstawie `created_at` i `champion`.
3. Pliki są przenoszone przez zmianę nazwy na tym samym dysku. Nie wymaga to dodatkowego miejsca i nie przepisuje filmów.

| Teraz | Po migracji |
| --- | --- |
| `match_<id>.mkv` | `<dzień>\<godzina> <postać>\mecz.mkv` |
| `match_<id>.jpg` | `...\dane\miniatura.jpg` |
| `match_<id>.json` | `...\dane\mecz.json` |
| `clips\clip_<id>_<od>-<do>.mp4` | `...\klipy\<od>-<do>.mp4` |

Zasady bezpieczeństwa:

- Migracja niczego nie kasuje, nie nadpisuje i nie koduje ponownie. Usuwa tylko folder `clips`, jeśli po przeniesieniu jest pusty.
- JSON jest przenoszony jako ostatni. Po przerwaniu kolejny start dokończy pracę od miejsca, w którym stanęła.
- Zablokowany plik nie zatrzymuje pozostałych. Aplikacja pokaże komunikat i spróbuje przy następnym starcie. Do tego czasu mecz w starym układzie jest nadal widoczny w Historii.
- Nagrania bez JSON (po awarii aplikacji) i klipy bez pasującego meczu zostają na miejscu, a komunikat je wymienia.
- Lista „skąd → dokąd” trafia do `LoLClips\migracja.txt`, co pozwala cofnąć zmiany.

Pełne nagrania starych meczów zostają, nawet gdy włączony jest tryb „Tylko akcje”. Tryb dotyczy wyłącznie nowych meczów.

## 4. Tryb „Tylko akcje”

W Ustawieniach, w panelu „Zapis”, pojawia się pole **Co zachować po meczu**:

- **Cały mecz** (domyślne, działa jak dziś),
- **Tylko akcje**.

### Działanie

1. W trakcie meczu nagrywany jest cały mecz, tak jak teraz.
2. Po meczu okna akcji są wycinane bez ponownego kodowania, czyli bez utraty jakości, do folderu `powtorki`.
3. Okna, które się nakładają, są łączone w jeden plik. W obecnych nagraniach nakłada się 20 ze 158 okien, więc bez tego część obrazu byłaby zapisana podwójnie.
4. Aplikacja sprawdza, czy każdy plik istnieje i ma oczekiwaną długość. Dopiero wtedy usuwa `mecz.mkv`.
5. Gdy cokolwiek się nie uda, pełne nagranie zostaje, a aplikacja pokazuje komunikat.
6. Mecz bez żadnej akcji i bez F3 nie zostawia filmu. W Historii zostaje kafelek z KDA i informacją „Brak akcji”.

Na czas meczu nadal potrzebne jest miejsce na pełne nagranie (dziś do 2,7 GB). Można by nagrywać do krótkich, kasowanych na bieżąco fragmentów, ale błąd oznaczałby utratę akcji nie do odzyskania, więc wybrany jest prostszy wariant.

### Ile miejsca to oszczędza

Policzone na 9 nagranych meczach. Wbrew założeniu akcje zajmują ponad połowę czasu, bo mecze są gęste od zabójstw, a każda śmierć i asysta tworzy okno.

| Które akcje zachować | Margines 15 s przed, 10 s po | Margines 10 s przed, 5 s po |
| --- | --- | --- |
| Wszystkie | zostaje 55% (oszczędność 45%) | zostaje 39% (oszczędność 61%) |
| Bez śmierci | zostaje 42% (oszczędność 58%) | zostaje 30% (oszczędność 70%) |
| Tylko zabójstwa, smoki i baron | zostaje 20% (oszczędność 80%) | zostaje 13% (oszczędność 87%) |

Dlatego pod wyborem trybu pojawia się lista **Zachowuj akcje**: Zabójstwa, Asysty, Śmierci, Wieże, Smoki i Baron, Ulty. Domyślnie wszystkie są zaznaczone, żeby nic nie zniknęło bez Twojej decyzji. Odznaczenie działa tylko w trybie „Tylko akcje”. Okno zostaje w całości, jeśli zawiera choć jedną zaznaczoną akcję, więc rzeczywista oszczędność będzie nieco mniejsza niż w dwóch dolnych wierszach. Kradzież smoka lub barona jest zachowywana zawsze.

### Odtwarzanie

- Kliknięcie kafelka akcji wczytuje plik tej powtórki, a oś czasu pokazuje jej długość i znaczniki.
- Na początku otwiera się pierwsza powtórka.
- Wycinanie uchwytami działa w obrębie powtórki.

## 5. Klawisz F3: ostatnie 15 sekund

- Naciśnięcie F3 w trakcie nagrywanego meczu zapisuje powtórkę z ostatnich 15 sekund, także gdy nic się nie wydarzyło. Działa w obu trybach.
- Aplikacja zapamiętuje chwilę naciśnięcia, a plik wycina zaraz po meczu z pełnego nagrania. W trakcie gry nie ma więc dodatkowego obciążenia.
- F3 w pierwszych 15 sekundach nagrania zapisuje wszystko od początku. Każde naciśnięcie daje osobny plik, a przytrzymanie klawisza liczy się raz.
- Powtórka z F3 nie jest łączona z automatycznymi. Na liście ma etykietę „Zapis F3” i własny kolor znacznika.
- Cięcie wypada na klatce kluczowej, więc powtórka może zacząć się do sekundy wcześniej.
- W Ustawieniach można zmienić klawisz (F1–F11) i długość (5–120 sekund). Domyślnie F3 i 15 sekund.

**Konflikt z grą:** w League of Legends F2–F5 domyślnie wybierają sojuszników i przenoszą na nich kamerę ([wiki](https://wiki.leagueoflegends.com/en-us/Controls_and_Hotkeys)), a F3 to drugi z nich. Skrót systemowy zwykle przechwytuje klawisz, więc ta funkcja gry może przestać działać podczas nagrywania. Jeśli jej używasz, wybierz inny klawisz w Ustawieniach.

**Technicznie:** funkcja Windows `RegisterHotKey` z flagą `MOD_NOREPEAT`, przez używaną już bibliotekę `windows-sys`. Nie wstrzykuje niczego do gry i nie czyta jej pamięci. Skrót jest zarejestrowany tylko podczas nagrywania, więc poza meczem F3 działa normalnie. Gdy klawisz zajmuje inny program, aplikacja pokazuje komunikat, a nagrywanie trwa. Działanie w pełnym ekranie i przy włączonym Vanguard trzeba sprawdzić w prawdziwym meczu.

## 6. Przycisk „Pokaż w folderze”

Otwiera Eksplorator z zaznaczonym plikiem.

| Miejsce | Zaznaczany plik |
| --- | --- |
| Kafelek meczu w Historii | `mecz.mkv`, a w trybie „Tylko akcje” pierwsza powtórka |
| Kafelek powtórki zapisanej jako plik | ten plik `.mp4` |
| Kafelek akcji w trybie „Cały mecz” | przycisk „Zapisz i pokaż” najpierw wycina powtórkę, a kolejne kliknięcia tylko ją pokazują |
| Powiadomienie po eksporcie klipu | wyeksportowany klip |

Frontend przekazuje `id` meczu i numer powtórki, a nie dowolną ścieżkę. Backend sam ustala plik i sprawdza, czy leży w folderze nagrań. Używa funkcji systemu `SHOpenFolderAndSelectItems` (`explorer /select` czasem nie zaznaczał pliku), która musi działać dla ścieżek ze spacjami, przecinkami i polskimi znakami. Gdy pliku już nie ma, pojawia się komunikat.

## 7. Okno akcji

```text
 Akcje                                  21
 ┌──────────────────────────────────────┐
 │ 04:03 – 05:18                  1:15  │
 │ ● Kill   ● Śmierć   ● Asysta ×4   [↗]│
 └──────────────────────────────────────┘
 ┌──────────────────────────────────────┐
 │ 05:26 – 05:51                  0:25  │
 │ ● Asysta                          [↗]│
 └──────────────────────────────────────┘
```

- **Ramka:** znika podwójna ramka (panel i kafelki w środku). Panel nie ma obramowania ani wewnętrznego marginesu, a kafelki mają jedną linię 1 px. Wybrany kafelek wyróżnia niebieska linia po lewej i jaśniejsze tło.
- **Pasek przewijania:** 6 px, zaokrąglony, w kolorze `#262b38`, jaśniejszy po najechaniu, bez strzałek i z przezroczystym tłem. Ma stałe miejsce obok kafelków, więc ich nie zasłania. Ten sam styl dostaje cała aplikacja.
- **Kafelki:** wszystkie mają tę samą wysokość i szerokość, niezależnie od liczby zdarzeń. Na górze jest czas i długość, niżej etykiety w najwyżej dwóch liniach, a przycisk folderu zawsze w tym samym miejscu.
- **Grupowanie:** zdarzenia o tej samej etykiecie są łączone, np. „Asysta ×3”. Pojedyncze nie mają liczby. Kolejność wynika z pierwszego wystąpienia. Kradzież ma osobną etykietę. W obecnych nagraniach okno ma najwyżej 4 różne etykiety. Gdyby się nie zmieściły, ostatnia pokazuje „+2”.
- **Dokładne czasy:** pojedyncze zdarzenia znikają z kafelka, ale ich czasy zostają na znacznikach osi czasu i w podpowiedzi po najechaniu na etykietę.
- **Klawiatura:** kafelek i przycisk folderu to osobne elementy z widocznym fokusem.

### 7.1. Moje klipy

Dziś ręcznie wyciętych klipów nie widać w aplikacji. Leżą tylko w podfolderze `clips`, a po eksporcie pojawia się powiadomienie ze ścieżką.

**W Historii** nad listą są dwie zakładki:

```text
 [ Mecze (9) ]  [ ★ Moje klipy (4) ]
```

- „Moje klipy” zbiera klipy ze wszystkich meczów, od najnowszego.
- Kafelek ma miniaturkę, złotą ramkę i znaczek „★ Klip”, dzięki czemu nie da się go pomylić z meczem. Pokazuje postać, datę meczu, fragment (np. 02:12 – 02:57) i długość.
- Kliknięcie odtwarza klip w aplikacji. Na kafelku są też „Pokaż w folderze” i „Usuń” z potwierdzeniem.
- Trafiają tu również powtórki z F3, ze znaczkiem „F3”, bo to także momenty wybrane przez Ciebie.
- Kafelek meczu, z którego wycięto klipy, ma znaczek „★ 2”.

**W widoku meczu** nad automatycznymi akcjami jest grupa „Moje klipy” z tym samym złotym wyróżnieniem. Nowy klip pojawia się w niej od razu po eksporcie. Bez klipów grupa jest ukryta.

**Technicznie:** lista powstaje z plików w folderach `klipy`, a fragment jest odczytywany z nazwy. Po ręcznej zmianie nazwy klip nadal jest widoczny, tylko z nazwą pliku zamiast fragmentu. Miniaturka powstaje przy eksporcie, a dla przeniesionych klipów przy pierwszym wyświetleniu. Cztery obecne klipy pojawią się w sekcji po migracji.

### 7.2. Język aplikacji

W Ustawieniach, na samej górze, pojawia się pole **Język / Language**: Polski (domyślny) albo English.

- Zmiana działa po zapisaniu ustawień, od razu i bez ponownego uruchamiania.
- Tłumaczony jest cały interfejs: przyciski, ustawienia z podpowiedziami, powiadomienia, komunikaty o błędach, opisy dla czytników ekranu, a także format dat i liczba mnoga („2 okna akcji”, „2 action windows”).
- Nazwy akcji też zmieniają język, również w starych meczach, np. „Asysta ×3” i „Assist ×3”. Wynikają z typu zdarzenia, a nie z tekstu zapisanego w pliku meczu.
- Nazwy folderów i plików na dysku pozostają takie same w obu językach, żeby zmiana ustawienia nie tworzyła drugiego układu.
- Nazwy postaci pochodzą z gry, więc mają język klienta League of Legends.
- Szczegóły błędów zgłaszane przez ffmpeg i Windows są pokazywane bez tłumaczenia.

**Technicznie:** teksty trafiają do dwóch słowników we frontendzie, bez dodatkowej biblioteki. Backend zwraca dziś gotowe komunikaty po polsku, a po zmianie zwróci kod błędu z parametrami, które tłumaczy frontend. Brak tłumaczenia w jednym ze słowników przerywa `npm run build`. Gdy pliku ustawień nie da się odczytać, aplikacja używa polskiego.

## 8. Mniejsze pliki przy 1920×1080 i 60 klatkach

**Tak: o około jedną trzecią przy niewielkiej stracie jakości, a o połowę przy stracie, którą można już zauważyć.** Rozdzielczość i liczba klatek się nie zmieniają. Razem z trybem „Tylko akcje” daje to około 64–72% mniej niż dziś.

### Wyniki pomiaru

Próbki pochodzą z trzech Twoich meczów (110 sekund równomiernie wybranych fragmentów), a kodowała je karta RTX 3050 z tego laptopa. VMAF to ocena podobieństwa do oryginału w skali 0–100. „Najsłabsze klatki” to wynik, poniżej którego jest 5% klatek.

| Wariant | Obraz | VMAF średnio | Najsłabsze klatki | Godzina nagrania | Zmiana |
| --- | --- | --- | --- | --- | --- |
| H.264, jak dziś | 12,5 Mb/s | 95,7 | 92,8 | 5,8 GB | – |
| HEVC | 10,2 Mb/s | 94,0 | 90,7 | 4,7 GB | −18% |
| H.264 | 8,1 Mb/s | 92,7 | 87,4 | 3,8 GB | −35% |
| HEVC, dokładniejszy preset (p6) | 8,2 Mb/s | 93,3 | 89,3 | 3,8 GB | −33% |
| HEVC | 6,2 Mb/s | 90,1 | 84,5 | 2,9 GB | −49% |

Godzina nagrania obejmuje obie ścieżki dźwiękowe i jest wyliczona z bitrate'u.

**Ograniczenie pomiaru:** źródłem były gotowe nagrania H.264, a nie surowy obraz z gry. To faworyzuje H.264, więc przewaga HEVC może być w praktyce większa niż tutaj. Uczciwe porównanie wymaga krótkiego, bezstratnego nagrania z gry i jest pierwszym krokiem etapu 12.

### Razem z trybem „Tylko akcje”

Godzina gry przy marginesach 15 s i 10 s:

| Co zostaje | Dzisiejsza jakość | 8 Mb/s | 6 Mb/s |
| --- | --- | --- | --- |
| Cały mecz | 5,8 GB | 3,8 GB | 2,9 GB |
| Wszystkie akcje (55%) | 3,2 GB | 2,1 GB | 1,6 GB |
| Akcje bez śmierci (42%) | 2,4 GB | 1,6 GB | 1,2 GB |

### Rozwiązanie

- Nowe pole **Jakość nagrania**: Wysoka (jak dziś), Zrównoważona (około 8 Mb/s, domyślna) i Mały plik (około 6 Mb/s). Wartości dotyczą 1080p60 i skalują się z rozdzielczością i liczbą klatek.
- Lista enkoderów zyskuje HEVC dla NVIDIA, AMD i Intela (`hevc_nvenc`, `hevc_amf`, `hevc_qsv`). HEVC na obu kartach tego laptopa zadziałał w próbie.
- Domyślnie zostaje **H.264**, bo w tym pomiarze HEVC przy tym samym rozmiarze był tylko nieznacznie lepszy, a H.264 otwiera się praktycznie wszędzie. Jeśli bezstratna próba pokaże wyraźną przewagę HEVC, można zmienić wartość domyślną.
- HEVC może nie odtwarzać się w części przeglądarek i serwisów. Na tym komputerze rozszerzenie HEVC dla Windows jest zainstalowane, ale odtwarzanie w aplikacji trzeba sprawdzić.
- **AV1 odpada:** próba kodowania na obu kartach tego laptopa zakończyła się błędem, bo nie mają takiego enkodera.
- Stała jakość (CQ) zamiast docelowego bitrate'u nie jest proponowana: przy szybkich scenach rozmiar pliku jest trudny do przewidzenia (od 6 do 15 Mb/s w próbach).
- Istniejące nagrania nie są kodowane ponownie, bo to zawsze pogarsza obraz.

## 9. Modele danych

Nowe pola mają wartości domyślne, więc obecne `config.json` i pliki meczów wczytają się bez zmian.

| Struktura | Nowe pole | Domyślnie |
| --- | --- | --- |
| `AppConfig` | `recording_mode`: `"full"` lub `"actions"` | `"full"` |
| `AppConfig` | `keep_events`: lista zachowywanych typów zdarzeń | wszystkie |
| `AppConfig` | `replay_hotkey` | `"F3"` |
| `AppConfig` | `replay_seconds` | `15` |
| `AppConfig` | `quality`: `"high"`, `"balanced"` lub `"small"` | `"balanced"` |
| `AppConfig` | `language`: `"pl"` lub `"en"` | `"pl"` |
| `ClipWindow` | `kind`: `"auto"` lub `"manual"` (F3) | `"auto"` |
| `ClipWindow` | `file`: nazwa pliku w `powtorki` albo brak | brak |
| `MatchMetadata` | `recording_mode` | `"full"` |
| `MatchMetadata` | `deleted`: mecz usunięty, zostały tylko klipy | `false` |

- W trybie „Tylko akcje” `video_path` jest pusty, a czasy okien i zdarzeń nadal liczą się od początku meczu.
- Nowe komendy: `reveal_match(id)`, `reveal_replay(id, index)`, `save_replay(id, index)`, `list_clips()`, `reveal_clip(id, file)` i `delete_clip(id, file)`. Istniejące zachowują nazwy i parametry, ale błędy wszystkich komend mają postać kodu z parametrami (sekcja 7.2).
- Testy z poprzednich etapów, które sprawdzają nazwy `match_<id>.*`, trzeba dostosować do nowego układu. To samo dotyczy testów sprawdzających polską treść błędów. To jedyne zamierzone wyjątki od zasady niezmieniania działających testów. Testy odczytu starego układu zostają.

## 10. Etapy

Każdy etap kończy się testami (`cargo test`, a przy zmianach interfejsu także `npm test` i `npm run build`) oraz commitem.

| Etap | Zakres | Najważniejsze testy |
| --- | --- | --- |
| 7 | Nowy układ folderów i migracja | Migracja w folderze tymczasowym: komplet, przerwanie i wznowienie, kolizja nazw, brak JSON, zablokowany plik |
| 8 | Język polski i angielski (przed nowymi ekranami, żeby ich teksty od razu powstały w obu) | Komplet tłumaczeń, liczba mnoga, kody błędów, `config.json` bez pola `language` |
| 9 | Okno akcji, „Moje klipy” i „Pokaż w folderze” | Grupowanie etykiet, lista klipów, klip po usunięciu meczu, ścieżki ze spacją i polskimi znakami, odrzucenie pliku spoza folderu |
| 10 | Tryb „Tylko akcje” | Łączenie okien, pełne nagranie zostaje po błędzie, odtwarzanie powtórek |
| 11 | F3 | Przeliczenie czasu, początek meczu, kilka naciśnięć, zajęty klawisz |
| 12 | Jakość nagrania i HEVC | Porównanie na bezstratnej próbce z gry, argumenty ffmpeg, odtwarzanie w aplikacji |
| 13 | Nowy instalator | Instalacja nad obecną wersją i migracja prawdziwego folderu |

Do `TEST.md` dojdą próby w prawdziwym meczu: F3 w pełnym ekranie, wpływ HEVC na FPS i zgodność powtórek z akcją.

## 11. Decyzje do zatwierdzenia

Propozycje są już wpisane w specyfikację. Wystarczy wskazać te, które mają być inne.

1. **Klawisz F3** mimo konfliktu z kamerą sojusznika w grze. Propozycja: zostaje F3 z możliwością zmiany.
2. **Śmierci w trybie „Tylko akcje”.** Propozycja: domyślnie zachowywane, z możliwością odznaczenia.
3. **Układ dzień → mecz.** Propozycja: tak, bo jednego dnia powstaje nawet 9 nagrań.
4. **Tryb domyślny.** Propozycja: „Cały mecz”, a „Tylko akcje” włączasz w Ustawieniach.
5. **Jakość domyślna.** Propozycja: Zrównoważona w H.264, czyli pliki mniejsze o około jedną trzecią.
