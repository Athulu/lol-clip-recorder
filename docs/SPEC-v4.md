# SPEC v4: powtórki zawsze z całą akcją

| | |
| --- | --- |
| Stan | wdrożone w 1.2.1, z łączeniem przy przerwie do 10 s |
| Data | 2026-12-20 |
| Dotyczy punktów | AKC-3, AKC-4, ZAP-4, ZAP-5 w [SPECYFIKACJA.md](SPECYFIKACJA.md) |

To zapis analizy i decyzji. Obowiązujące zasady są w `SPECYFIKACJA.md`, a „dziś” oznacza tu wersję 1.2.0.

## 1. Zgłoszone problemy

1. W trybie „Tylko akcje”, gdy dużo dzieje się w krótkim czasie, powtórka czasem nie pokazuje akcji, choć oś czasu zaznacza tam np. 3 zabójstwa.
2. Gdy akcje są blisko siebie, następna powtórka zaczyna się za szybko. Brakuje czasu przed akcją. Takie akcje powinny być w jednym klipie.

## 2. Przyczyny

### Problem 1: czasy akcji były przesunięte (naprawione w 1.2.0)

Do wersji 1.1.2 aplikacja zaczynała nagrywać na ekranie ładowania, a czas akcji liczyła tak, jakby go nie było. Każda akcja była więc zapisana za wcześnie o długość ładowania. Z tych samych czasów powstawały cięcia **i** znaczniki, dlatego oś wyglądała dobrze, a film pokazywał coś innego.

| Mecz z 20 grudnia | Przesunięcie | Akcje poza powtórkami |
| --- | --- | --- |
| Kai'Sa | 16 s | 13 z 36 |
| Gwen | 76 s | 25 z 48 |
| Tahm Kench (wersja 1.2.0) | brak | 0 z 21 |

- Powtórka kończy się 10 s po ostatniej akcji. Przesunięcie większe niż 10 s wypycha więc tę akcję poza film.
- Akcja z początku serii zostaje w filmie, ale później, niż mówi znacznik. Dlatego najbardziej cierpiały serie i końcówki walk.
- W meczu Tahm Kenchem porównałem licznik KDA na filmie ze wszystkimi 18 zabójstwami, śmierciami i asystami. Każda zmiana wyniku jest w powtórce, co najmniej 15 s od początku pliku. Smoka i dwóch wież licznik KDA nie pokazuje, więc ich obrazu nie sprawdzałem.

Łączenie wielu akcji w jedno okno działa poprawnie. W kodzie ani w zapisanych meczach nie znalazłem drugiej przyczyny gubienia akcji.

### Problem 2: dwie przyczyny

1. **To samo przesunięcie.** W meczu Kai'Są powtórka śmierci pokazywała po 3 s asystę z poprzedniej akcji, a samej śmierci już nie. Wersja 1.2.0 to usuwa.
2. **Zasada łączenia, która nadal obowiązuje.** Aplikacja patrzy, ile czasu minęło od końca poprzedniego okna do **akcji**, a nie do początku następnego klipu. Akcje odległe o 20–35 s dają więc dwa klipy, które nachodzą na siebie albo dzieli je najwyżej 10 s.

| Tryb | Co się dzieje |
| --- | --- |
| Tylko akcje | Nachodzące okna są łączone przed wycięciem. Zostają klipy z krótką przerwą, np. Lillia: koniec 13:04, następny od 13:07 |
| Cały mecz | Nachodzące okna zostają osobno. W 14 sprawdzonych meczach byłoby 31 takich par |

## 3. Propozycja

- **Z1. Łączenie według przerwy między klipami.** Następna akcja dołącza do okna, gdy jej klip zacząłby się przed końcem poprzedniego albo najwyżej „Łączenie akcji” sekund po nim. Klipy nachodzące lub stykające się łączą się zawsze, także przy wartości 0.
- **Z2. Ta sama zasada w obu trybach.** Lista akcji w trybie „Cały mecz” nie będzie miała nachodzących na siebie pozycji.
- **Z3. Pełny zapas.** Każda powtórka zaczyna się 15 s przed pierwszą akcją i kończy 10 s po ostatniej, według ustawień. Wyjątkiem jest tylko początek i koniec nagrania.
- **Z4. Odznaczone akcje nie wydłużają powtórek.** W trybie „Tylko akcje” okna powstają wyłącznie z akcji zaznaczonych w „Zachowuj akcje” i z kradzieży. Dziś odznaczona asysta może przedłużyć klip z zabójstwem.
- **Z5. Kontrola przed usunięciem nagrania.** Pełne nagranie znika dopiero wtedy, gdy każda zachowywana akcja mieści się w którejś powtórce. W innym przypadku zostaje, a aplikacja pokazuje komunikat.
- **Z6. Opis ustawienia.** „Łączenie akcji” dostaje opis „Najdłuższa przerwa między klipami, które mają być jednym filmem”.

Powtórki ze skrótu nadal są osobnymi plikami. Stare mecze się nie zmieniają.

### Do decyzji: jak długą przerwę łączyć

Policzone na akcjach z 14 Twoich meczów, dla 15 s przed i 10 s po:

| Wartość | Klipów na mecz | Łączna długość | Najdłuższy klip |
| --- | --- | --- | --- |
| dziś, „Tylko akcje” | 16,1 | 153 min | 2:29 |
| 0 s (tylko nachodzące) | 16,1 | 153 min | 2:29 |
| 5 s | 14,3 | 154 min | 2:43 |
| **10 s (zalecane)** | 12,9 | 157 min | 3:17 |

Zalecam 10 s, czyli obecną wartość domyślną. Znikają wtedy wszystkie przerwy do 10 s, a nagrań przybywa o około 2%. Kosztem są dłuższe klipy z długich walk, które można przyciąć.

## 4. Przycinanie w interfejsie

Sprawdziłem prawdziwą aplikację na kopiach dwóch meczów, po jednym w każdym trybie. Symulowałem mysz i klawiaturę.

| Sposób | Wynik |
| --- | --- |
| Kliknięcie akcji na liście, osi czasu i znacznika | działa |
| Przeciąganie pozycji i obu uchwytów, także poza oś i do samego brzegu | działa po poprawce |
| Strzałki na uchwytach i na pozycji | działa |
| „Ustaw start” i „Ustaw koniec”, także za drugim uchwytem i w trakcie odtwarzania | działa |
| Eksport fragmentu, całości, najkrótszego klipu (1 s) i w trakcie odtwarzania | działa, długość zgodna do 0,1 s, 3 ścieżki dźwięku |

Znalezione błędy, poprawione od razu:

- **Powiadomienie po eksporcie zasłaniało oś czasu i uchwyty przez 6 s.** Teraz pokazuje samą nazwę pliku i mieści się pod osią. W najmniejszym oknie (960 × 600) może jeszcze częściowo zasłonić „Eksportuj”.
- **Uchwyt puszczał po chwili, gdy w oknie był zaznaczony tekst**, np. po próbie przeciągania przez powiadomienie.

Dodana jest też aktualna sekunda nagrania, widoczna cały czas pod znacznikiem pozycji.

## 5. Etapy

| Etap | Zakres | Gotowe, gdy |
| --- | --- | --- |
| 17 | Z1–Z4 i Z6: łączenie, filtr akcji, opis po polsku i angielsku | testy obejmują przerwę równą progowi i tuż ponad nim, wartość 0, nachodzenie, długą serię, początek i koniec nagrania oraz oba tryby |
| 18 | Z5: kontrola przed usunięciem nagrania | test z akcją poza powtórkami zostawia pełne nagranie i pokazuje komunikat |

Po etapach: porównanie KDA na nagraniu ze wszystkimi powtórkami jednego nowego meczu i wydanie 1.2.1.
