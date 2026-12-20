# LoL Clip Recorder: specyfikacja zmian v3

> **Dokument historyczny.** Aktualne działanie aplikacji opisuje [SPECYFIKACJA.md](SPECYFIKACJA.md). Gdy dokumenty się różnią, obowiązuje ona.

Status: **zaakceptowana 2026-12-20, etapy 14–16 wdrożone**.

Dokument uzupełnia `SPEC.md` i `SPEC-v2.md`. Zmiany dotyczą tylko wyglądu aplikacji: nagrywanie, pliki i ustawienia zostają bez zmian.

## 1. Co się zmieni

| Prośba | Rozwiązanie | Sekcja |
| --- | --- | --- |
| Własny wygląd odtwarzacza bez przeszkadzających kontrolek | Wbudowane kontrolki zastępują cienki pasek przewijania i dwie ikony, widoczne tylko z kursorem na filmie, oraz krótko migająca ikona start/stop | 2 |
| Czas widoczny w dwóch miejscach | Zostaje tylko czas pod filmem | 2.1 |
| Pasek przewijania wchodzi na kafelki | Stały odstęp między kafelkami a paskiem | 3 |
| Nowa ikona | Ikona z załączonego wycinka, odtworzona ostro we wszystkich rozmiarach | 4 |

## 2. Odtwarzacz

Ten sam odtwarzacz działa w widoku meczu i w widoku „Moich klipów”.

### 2.1. Co widać na filmie

| Kursor | Co widać |
| --- | --- |
| Poza filmem | sam film |
| Na filmie | pasek przewijania, głośność i pełny ekran |

- Zasada jest taka sama przy odtwarzaniu i przy zatrzymanym filmie.
- **Znikanie:** gdy kursor zjedzie z filmu, wszystko znika natychmiast, bez animacji. Wyjątkiem jest trwające przeciąganie paska lub suwaka głośności: wtedy kontrolki zostają do puszczenia przycisku myszy.
- **Start i stop:** kliknięcie w dowolne miejsce filmu poza kontrolkami. Na środku miga wtedy ikona: trójkąt po starcie, dwie kreski po zatrzymaniu. Cały błysk trwa około 0,4 s, a ikona nie blokuje kliknięć.
- Ikona miga tylko po Twoim kliknięciu lub naciśnięciu spacji. Nie miga, gdy aplikacja sama zatrzymuje film, np. przy przeciąganiu uchwytu na osi czasu.
- **Znika na stałe:** przycisk start w rogu, czas na filmie, ciemny gradient i menu z trzema kropkami. Razem z menu znikają zmiana prędkości i obraz w obrazie.
- Czas zostaje w jednym miejscu: pod filmem, po lewej.

### 2.2. Wygląd kontrolek

Mają jak najmniej zasłaniać, ale być łatwe do trafienia, więc obszar klikalny jest większy niż to, co widać.

- Wszystko mieści się w jednym rzędzie przy dolnej krawędzi: pasek od lewej, a w prawym rogu głośność i pełny ekran.
- **Pasek:** widoczna linia ma 3 piksele, a reaguje obszar o wysokości 20 pikseli. Po najechaniu na ten obszar linia rośnie do 6 pikseli, pojawia się uchwyt, a nad kursorem wskazywany czas. Można kliknąć dowolne miejsce albo przeciągać.
- **Ikony:** białe, 20 pikseli, z cienkim cieniem zamiast tła, żeby były czytelne na jasnym obrazie. Każda reaguje w polu 36 × 36 pikseli.
- Kliknięcie w kontrolki nigdy nie zatrzymuje ani nie uruchamia filmu.
- W widoku meczu oś czasu z akcjami pod filmem zostaje bez zmian. Pasek na filmie służy tylko do przewijania.

### 2.3. Głośność

- Kliknięcie ikony wycisza i przywraca dźwięk. Po najechaniu na ikonę obok niej wysuwa się suwak głośności.
- Aplikacja pamięta głośność i wyciszenie między filmami i po ponownym uruchomieniu.

### 2.4. Pełny ekran i widok klipu

- Pełny ekran włącza ikona w rogu albo klawisz `F`. Wyłącza go ta sama ikona, `F` albo `Esc`.
- Na pełnym ekranie nie da się zjechać kursorem z filmu, więc kontrolki i kursor znikają po 2 sekundach bez ruchu myszą i wracają po jej poruszeniu. Obok paska widać wtedy czas, bo tego spod filmu nie ma na ekranie.
- W „Moich klipach” działają te same kontrolki, a czas jest pod filmem, tak jak w widoku meczu.

### 2.5. Klawiatura

Wbudowany odtwarzacz obsługiwał klawiaturę, więc własny też musi.

| Klawisz | Działanie |
| --- | --- |
| Spacja | start i stop |
| ← i → | 5 sekund wstecz i naprzód |
| ↑ i ↓ | głośność co 5% |
| `M` | wyciszenie |
| `F` | pełny ekran |

Skróty nie działają, gdy przycisk, suwak lub uchwyt osi czasu został wybrany klawiszem Tab, bo te elementy same używają spacji i strzałek. Po kliknięciu myszą, np. w kafelek akcji, spacja steruje filmem. Ikony mają opisy po polsku i angielsku, a po dojściu do nich klawiszem Tab są widoczne.

## 3. Pasek przewijania obok „Moich klipów” i „Akcji”

- **Przyczyna:** pasek zaczyna się dokładnie tam, gdzie kończą się kafelki, więc styka się z ich ramką i z licznikiem.
- Między kafelkami a paskiem będzie 10 pikseli odstępu. Kafelki zachowują szerokość, a panel staje się szerszy o ten odstęp. Film zwęża się o tyle samo.
- Wygląd paska się nie zmienia. Gdy lista się mieści, paska nie ma, ale odstęp zostaje, żeby kafelki nie przeskakiwały.
- **Drugi pasek:** na Twoim zrzucie widać też pasek przy prawej krawędzi okna. Panel jest o kilkanaście pikseli za wysoki i cała strona daje się przewinąć. Wysokość zostanie poprawiona, żeby w oknie 1280 × 800 i większym przewijała się tylko lista.

## 4. Ikona

![Podgląd ikony](ikona-podglad.png)

- **Przycięcie:** z wycinka zostaje sam zaokrąglony kwadrat. Ciemne tło zrzutu znika, a rogi są przezroczyste.
- **Ostrość:** kwadrat na wycinku ma tylko 105 × 105 pikseli, a Windows używa ikon do 256 × 256. Samo powiększenie byłoby rozmyte, co widać na podglądzie po lewej. Ikona jest więc odtworzona jako grafika wektorowa: `src-tauri/icons/ikona.svg`.
- **Gdzie się pojawi:** pasek tytułu okna, pasek zadań, skróty, menu Start i instalator.
- W rozmiarze 16 pikseli miecz jest ledwo czytelny. **Propozycja:** w rozmiarach 16 i 24 ikona zostaje uproszczona do samego klapsa.
- Windows przechowuje stare ikony w pamięci podręcznej, więc po instalacji skrót może przez jakiś czas pokazywać poprzednią.

## 5. Zmiany w kodzie

- Nowy komponent odtwarzacza z filmem, paskiem przewijania, ikonami i obsługą klawiatury, używany w `PlayerView` i `ClipView`. Oś czasu, uchwyty i eksport działają jak dotąd.
- Głośność jest zapisywana w pamięci interfejsu (`localStorage`). `config.json`, modele danych i komendy backendu się nie zmieniają.
- Z `src/index.css` znikają reguły ukrywające wbudowaną oś czasu.
- Nowe pliki w `src-tauri/icons` powstają z `ikona.svg`.

## 6. Etapy

Każdy etap kończy się testami (`cargo test`, `npm test`, `npm run build`) i commitem.

| Etap | Zakres | Sprawdzenie |
| --- | --- | --- |
| 14 | Własny odtwarzacz w widoku meczu i klipu | Testy widoczności kontrolek i skrótów, próba w oknie aplikacji: start, stop, najechanie, zjechanie, przewijanie, pełny ekran |
| 15 | Pasek przewijania i wysokość panelu | Zrzuty okna 960 × 600, 1280 × 800 i zmaksymalizowanego, z krótką i długą listą |
| 16 | Ikona i instalator 0.3.0 | Ikona w oknie, na pasku zadań i w instalatorze |

## 7. Decyzje do zatwierdzenia

Propozycje są już wpisane w specyfikację. Wystarczy wskazać te, które mają być inne.

1. **Pełny ekran.** Propozycja: kontrolki znikają po 2 sekundach bez ruchu myszą, bo nie da się z niego zjechać kursorem.
2. **Zmiana prędkości i obraz w obrazie.** Propozycja: znikają razem z menu.
3. **Najmniejsza ikona.** Propozycja: w rozmiarach 16 i 24 pikseli bez miecza.

## 8. Zmiany po etapie 16 (wersje 0.4.0–1.0.0)

Zgłoszone przez użytkownika po próbie wersji 0.3.0. W razie różnic ta sekcja jest ważniejsza niż wcześniejsze opisy, także w `SPEC.md` i `SPEC-v2.md`.

- Przycisk usuwania na kafelku i powrót to same ikony. Każdy przycisk z napisem ma też ikonę (`src/views/Icon.tsx`).
- Okno nie ma paska Windows. Własny pasek (`src/views/TitleBar.tsx`) ma logo z nazwą i kwadratowe przyciski okna (46 × 46 pikseli), a pod nim po lewej jest pasek ikon: Mecze, Moje klipy i na dole Ustawienia. Nazwy ikon widać po najechaniu. Przewija się sama treść.
- Czasy zaznaczenia widać po najechaniu na oś czasu (albo przy fokusie z klawiatury). Licznik czasu pod filmem zniknął.
- Ustawienia zapisują się przy każdej zmianie, a folder nagrań po wyjściu z pola. Błędne wartości nie trafiają do pliku.
- „Przywróć domyślne” zostawia folder nagrań i pozwala cofnąć operację.
- Skrót powtórki to domyślnie `Ctrl+F3`. W Ustawieniach można wcisnąć własną kombinację albo pojedynczy klawisz (bez F12, Enter, Tab i klawisza Windows). Przy pierwszym odczycie starego `config.json` dawne domyślne `F3` zmienia się na `Ctrl+F3`; pole `version` pilnuje, że dzieje się to raz.
- Nowe powtórki ze skrótu nazywają się `Powtorka 12m40s.mp4`. Wcześniejsze pliki `F3 …` zostają bez zmian.
- Listy wyboru mają wygląd aplikacji.
- Ustawienia nie mają opisów pod polami, zostają tylko komunikaty o błędach. Rozmiar przy jakości jest podany w GB/h.
- Nowa instalacja zaczyna od trybu „Tylko akcje” i języka angielskiego. Istniejący `config.json` bez tych pól zostaje przy pełnym nagraniu i polskim.

## 9. Automatyczny wybór enkodera (wersja 1.1.0)

W razie różnic ta sekcja jest ważniejsza niż `SPEC.md` i `SPEC-v2.md`.

- **Ustawienie:** `encoder` ma domyślnie wartość `auto`. `CONFIG_VERSION = 2` zamienia raz dawne domyślne `h264_nvenc` na `auto`; inne wybory zostają.
- **Próby** (`src-tauri/src/encoders.rs`) idą w tle przy pierwszym uruchomieniu i po zmianie karty, sterownika lub wersji aplikacji. Najpierw każdy enkoder koduje obraz testowy, potem przez 4 s nagrywany jest ekran, bez zapisu na dysk. Mecz przerywa próby, a przy wyłączonym ekranie są one odkładane.
- **Wynik** trafia do `encoders.json` obok `config.json`.
- **Nagrywanie bez RAM** działa tylko w rozdzielczości ekranu. W innych przypadkach, i gdy metoda nie ruszy, nagrywa dotychczasowa droga przez RAM. Metoda, która przerwie nagranie w trakcie meczu, jest wyłączana na następne.
- **Kolejność wyboru:** bez RAM na AMD, Intelu, NVIDII, a potem przez RAM na NVIDII, Intelu, AMD. Układ zintegrowany jest pierwszy, aby karta NVIDIA została dla gry. Automat używa tylko H.264.
- **Sposoby bez RAM:** gdy ekran obsługuje ta sama karta, która koduje, klatki przekazuje `ddagrab`. NVIDIA w laptopie z ekranem na innej karcie używa `gfxcapture`. Przechwytywanie AMF (`vsrc_amf`) jest najlżejsze, ale pomija kursor myszy i zmienia kolory, więc nie jest używane.
- **Lista w ustawieniach** zawiera „Automatycznie” z nazwą wybranego enkodera, działające enkodery i obecnie wybrany.
- **Wydawanie:** wypchnięcie znacznika `v*` uruchamia `.github/workflows/release.yml`, który buduje instalator i publikuje release z opisem z `docs/release-notes.md`.

## 10. Głos razem z grą (wersja 1.1.1)

Odtwarzacze, także ten w aplikacji, grają tylko pierwszą ścieżkę dźwiękową, więc głosu z mikrofonu nie było słychać. Gdy włączone są dźwięk systemowy i mikrofon, plik ma trzy ścieżki: razem, sam dźwięk systemowy, sam mikrofon. Przy jednym źródle zostaje jedna ścieżka. Wcześniejsze nagrania zostają bez zmian.

## 11. Zgodność dźwięku z obrazem (wersja 1.1.2)

Wejścia ffmpeg ruszają w różnych momentach, a każda ścieżka liczyła czas od swojej pierwszej próbki. Przy nagrywaniu bez RAM dźwięk spóźniał się przez to o około 0,4 s, a przez RAM o około 0,1 s. Teraz obraz, mikrofon i dźwięk systemowy liczą czas od jednej chwili, zapamiętanej tuż przed uruchomieniem ffmpeg (`clock_expr` w `ffmpeg.rs`, `SystemAudio::start`). Początek pliku może więc mieć nieruchomy obraz i ciszę, zwykle krócej niż 2 s.

## 12. Aktualizacja z ustawień (wersja 1.2.0)

- W panelu „Aplikacja” widać numer wersji i przycisk „Sprawdź aktualizacje”. Aplikacja łączy się z GitHubem tylko po jego naciśnięciu.
- Gdy ostatni release ma wyższy numer, pojawia się „Zaktualizuj”. Instalator jest pobierany do folderu tymczasowego i sprawdzany sumą SHA-256 podaną przez GitHuba. Adres spoza release'ów tego repozytorium jest odrzucany (`src-tauri/src/update.rs`).
- Po pobraniu aplikacja zamyka się i uruchamia instalator, który po instalacji włącza ją ponownie. W trakcie nagrywania aktualizacja jest odrzucana.
- Release musi mieć znacznik `vX.Y.Z` i plik kończący się na `_x64-setup.exe`, co zapewnia `release.yml`.
