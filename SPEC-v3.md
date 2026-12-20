# LoL Clip Recorder: specyfikacja zmian v3

Status: **do akceptacji, nic nie jest jeszcze zakodowane**. Data: 2026-12-20.

Dokument uzupełnia `SPEC.md` i `SPEC-v2.md`. Zmiany dotyczą tylko wyglądu aplikacji: nagrywanie, pliki i ustawienia zostają bez zmian.

## 1. Co się zmieni

| Prośba | Rozwiązanie | Sekcja |
| --- | --- | --- |
| Własny wygląd odtwarzacza bez przeszkadzających kontrolek | Wbudowane kontrolki znikają, zastępują je dwie ikony i krótko migająca ikona start/stop | 2 |
| Czas widoczny w dwóch miejscach | Zostaje tylko czas pod filmem | 2.1 |
| Pasek przewijania wchodzi na kafelki | Stały odstęp między kafelkami a paskiem | 3 |
| Nowa ikona | Ikona z załączonego wycinka, odtworzona ostro we wszystkich rozmiarach | 4 |

## 2. Odtwarzacz

Ten sam odtwarzacz działa w widoku meczu i w widoku „Moich klipów”.

### 2.1. Co widać na filmie

| Stan | Kursor poza filmem | Kursor na filmie |
| --- | --- | --- |
| Film zatrzymany | nic | głośność i pełny ekran w prawym dolnym rogu |
| Film odtwarzany | nic | nic |

- **Start i stop:** kliknięcie w dowolne miejsce filmu. Na środku miga wtedy ikona: trójkąt po starcie, dwie kreski po zatrzymaniu. Cały błysk trwa około 0,4 s, a ikona nie blokuje kliknięć.
- Ikona miga tylko po Twoim kliknięciu lub naciśnięciu spacji. Nie miga, gdy aplikacja sama zatrzymuje film, np. przy przeciąganiu uchwytu na osi czasu.
- **Znikanie:** ikony głośności i pełnego ekranu znikają natychmiast, bez animacji, gdy kursor zjedzie z filmu albo film ruszy. Gdy zatrzymasz film z kursorem nad nim, pojawiają się od razu.
- **Znika na stałe:** przycisk start w rogu, czas na filmie, ciemny gradient i menu z trzema kropkami. Razem z menu znikają zmiana prędkości i obraz w obrazie.
- Czas zostaje w jednym miejscu: pod filmem, po lewej.

### 2.2. Głośność

- Kliknięcie ikony wycisza i przywraca dźwięk. Po najechaniu na ikonę obok niej wysuwa się suwak głośności.
- Aplikacja pamięta głośność i wyciszenie między filmami i po ponownym uruchomieniu.
- Podczas odtwarzania ikon nie widać, więc głośność można wtedy zmienić klawiszami z sekcji 2.5.

### 2.3. Pełny ekran

- Włącza go ikona w rogu albo klawisz `F`. Wyłącza go ta sama ikona, `F` albo `Esc`.
- Na pełnym ekranie nie da się zjechać kursorem z filmu, więc ikony i kursor znikają po 2 sekundach bez ruchu myszą. Przy odtwarzaniu ikony nie pojawiają się wcale.
- Pod filmem nie ma wtedy osi czasu. **Propozycja:** gdy film jest zatrzymany i ruszysz myszą, na dole pojawia się też cienki pasek przewijania z czasem. Znika na tych samych zasadach co ikony.

### 2.4. Widok klipu

W „Moich klipach” przewijanie działa dziś tylko na wbudowanym pasku, który znika. Pod filmem pojawi się więc cienki pasek przewijania i czas, w tym samym miejscu co w widoku meczu. Nie zasłania obrazu i jest widoczny zawsze.

### 2.5. Klawiatura

Wbudowany odtwarzacz obsługiwał klawiaturę, więc własny też musi.

| Klawisz | Działanie |
| --- | --- |
| Spacja | start i stop |
| ← i → | 5 sekund wstecz i naprzód |
| ↑ i ↓ | głośność co 5% |
| `M` | wyciszenie |
| `F` | pełny ekran |

Skróty nie działają, gdy zaznaczony jest przycisk, suwak lub uchwyt osi czasu, bo te elementy same używają spacji i strzałek. Ikony mają opisy po polsku i angielsku, a po dojściu do nich klawiszem Tab są widoczne.

## 3. Pasek przewijania obok „Moich klipów” i „Akcji”

- **Przyczyna:** pasek zaczyna się dokładnie tam, gdzie kończą się kafelki, więc styka się z ich ramką i z licznikiem.
- Między kafelkami a paskiem będzie 10 pikseli odstępu. Kafelki zachowują szerokość, a panel staje się szerszy o ten odstęp. Film zwęża się o tyle samo.
- Wygląd paska się nie zmienia. Gdy lista się mieści, paska nie ma, ale odstęp zostaje, żeby kafelki nie przeskakiwały.
- **Drugi pasek:** na Twoim zrzucie widać też pasek przy prawej krawędzi okna. Panel jest o kilkanaście pikseli za wysoki i cała strona daje się przewinąć. Wysokość zostanie poprawiona, żeby w oknie 1280 × 800 i większym przewijała się tylko lista.

## 4. Ikona

![Podgląd ikony](docs/spec-v3/ikona-podglad.png)

- **Przycięcie:** z wycinka zostaje sam zaokrąglony kwadrat. Ciemne tło zrzutu znika, a rogi są przezroczyste.
- **Ostrość:** kwadrat na wycinku ma tylko 105 × 105 pikseli, a Windows używa ikon do 256 × 256. Samo powiększenie byłoby rozmyte, co widać na podglądzie po lewej. Ikona jest więc odtworzona jako grafika wektorowa: `docs/spec-v3/ikona.svg`.
- **Gdzie się pojawi:** pasek tytułu okna, pasek zadań, skróty, menu Start i instalator.
- W rozmiarze 16 pikseli miecz jest ledwo czytelny. **Propozycja:** w rozmiarach 16 i 24 ikona zostaje uproszczona do samego klapsa.
- Windows przechowuje stare ikony w pamięci podręcznej, więc po instalacji skrót może przez jakiś czas pokazywać poprzednią.

## 5. Zmiany w kodzie

- Nowy komponent odtwarzacza z filmem, ikonami i obsługą klawiatury, używany w `PlayerView` i `ClipView`. Oś czasu, uchwyty i eksport działają jak dotąd.
- Głośność jest zapisywana w pamięci interfejsu (`localStorage`). `config.json`, modele danych i komendy backendu się nie zmieniają.
- Z `src/index.css` znikają reguły ukrywające wbudowaną oś czasu.
- Nowe pliki w `src-tauri/icons` powstają z `ikona.svg`.

## 6. Etapy

Każdy etap kończy się testami (`cargo test`, `npm test`, `npm run build`) i commitem.

| Etap | Zakres | Sprawdzenie |
| --- | --- | --- |
| 14 | Własny odtwarzacz w widoku meczu i klipu | Testy widoczności ikon i skrótów, próba w oknie aplikacji: start, stop, najechanie, zjechanie, pełny ekran |
| 15 | Pasek przewijania i wysokość panelu | Zrzuty okna 960 × 600, 1280 × 800 i zmaksymalizowanego, z krótką i długą listą |
| 16 | Ikona i instalator 0.3.0 | Ikona w oknie, na pasku zadań i w instalatorze |

## 7. Decyzje do zatwierdzenia

Propozycje są już wpisane w specyfikację. Wystarczy wskazać te, które mają być inne.

1. **Przewijanie na pełnym ekranie.** Propozycja: cienki pasek z czasem, tylko przy zatrzymanym filmie. Bez niego zostają same strzałki.
2. **Zmiana prędkości i obraz w obrazie.** Propozycja: znikają razem z menu.
3. **Najmniejsza ikona.** Propozycja: w rozmiarach 16 i 24 pikseli bez miecza.
