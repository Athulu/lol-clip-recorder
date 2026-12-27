# LoL Clip Recorder: specyfikacja aplikacji

| | |
| --- | --- |
| Opisuje wersję | 1.4.0 |
| Ostatnia zmiana | 2026-12-27 |

Ten dokument mówi, **jak aplikacja ma działać teraz**. Gdy działa inaczej, niż tu opisano, jest to błąd w aplikacji albo w tym dokumencie.

- **Zgłaszanie błędu:** wystarczy podać numer punktu, np. „NAG-4 nie działa”. Najpierw warto zajrzeć do [znanych ograniczeń](#14-znane-ograniczenia).
- **Aktualizowanie:** każda zmiana działania aplikacji zmienia też ten plik, w tym samym commicie. Poprawia się właściwy punkt i dopisuje wiersz w [historii zmian](#16-historia-zmian). Numerów usuniętych punktów nie używa się ponownie.
- **Starsze dokumenty:** `SPEC.md`, `SPEC-v2.md`, `SPEC-v3.md` i `SPEC-v4.md` to historia decyzji. Gdy mówią co innego, obowiązuje ten plik.

## Spis treści

1. [Cel i zasady](#1-cel-i-zasady)
2. [Wykrywanie meczu (MECZ)](#2-wykrywanie-meczu)
3. [Wykrywanie akcji (AKC)](#3-wykrywanie-akcji)
4. [Nagrywanie obrazu (NAG)](#4-nagrywanie-obrazu)
5. [Dźwięk (DZW)](#5-dźwięk)
6. [Co zostaje po meczu (ZAP)](#6-co-zostaje-po-meczu)
7. [Skrót powtórki (SKR)](#7-skrót-powtórki)
8. [Pliki na dysku (PLI)](#8-pliki-na-dysku)
9. [Okno, mecze i klipy (OKN)](#9-okno-mecze-i-klipy)
10. [Widok meczu i wycinanie (WID)](#10-widok-meczu-i-wycinanie)
11. [Odtwarzacz (ODT)](#11-odtwarzacz)
12. [Ustawienia (UST)](#12-ustawienia)
13. [Uruchamianie, zamykanie i aktualizacja (APL)](#13-uruchamianie-zamykanie-i-aktualizacja)
14. [Znane ograniczenia (OGR)](#14-znane-ograniczenia)
15. [Budowa aplikacji](#15-budowa-aplikacji)
16. [Historia zmian](#16-historia-zmian)

## 1. Cel i zasady

Aplikacja dla Windows sama nagrywa mecze League of Legends, znajduje w nich akcje i pozwala wycinać klipy. Nie potrzebuje Overwolfa, OBS ani konta.

- **CEL-1.** Dane o meczu pochodzą wyłącznie z oficjalnego lokalnego API gry (`127.0.0.1:2999`). Aplikacja nie czyta pamięci gry, nie zmienia jej plików i niczego do niej nie wstrzykuje.
- **CEL-2.** Nagrania zostają na komputerze. Aplikacja łączy się z internetem tylko po ikony postaci (Data Dragon Riotu) oraz, po naciśnięciu przycisku, po aktualizację z GitHuba.
- **CEL-3.** Nagrywanie ma jak najmniej obciążać grę. Obraz koduje karta graficzna.
- **CEL-4.** Błąd nie może po cichu skasować nagrania. W razie wątpliwości pełne nagranie zostaje.

## 2. Wykrywanie meczu

- **MECZ-1.** Gdy aplikacja jest włączona, co 0,5 s pyta API gry o stan meczu. Nie trzeba niczego klikać.
- **MECZ-2.** Nagrywanie rusza, gdy API wskazuje grającego gracza, a zegar meczu zaczyna iść. Ekran ładowania nie jest nagrywany.
- **MECZ-3.** Oglądanie meczu jako widz i powtórki z klienta gry nie są nagrywane.
- **MECZ-4.** Mecz kończy się, gdy gra zgłosi koniec albo API nie odpowie 10 razy z rzędu (np. po wyjściu z gry). Krótsza przerwa w odpowiedziach nie dzieli nagrania.
- **MECZ-5.** Aplikacja włączona w trakcie meczu nagrywa od tej chwili. Akcje sprzed włączenia są pomijane.
- **MECZ-6.** Ustawienia są odczytywane na początku meczu. Zmiana w trakcie działa od następnego.
- **MECZ-7.** Po zakończeniu i zapisaniu mecz sam pojawia się na liście, bez odświeżania.

## 3. Wykrywanie akcji

- **AKC-1.** Liczą się tylko akcje z udziałem gracza:

| Akcja | Kiedy | Kolor znacznika |
| --- | --- | --- |
| Kill | gracz zabił przeciwnika | złoty |
| Asysta | gracz asystował przy zabójstwie | niebieski |
| Śmierć | gracz zginął | czerwony |
| Smok, Elder Dragon, Baron, Wieża | gracz zadał ostatni cios albo asystował | fioletowy |
| Steal Smoka, Eldera, Barona | jak wyżej, gdy gra oznaczy kradzież | złoty |
| Ult | gracz użył ulta (patrz OGR-1) | cyjan |

- **AKC-2.** Cele zdobyte przez drużynę bez udziału gracza nie są akcją.
- **AKC-3.** Każda akcja tworzy okno od 15 s przed nią do 10 s po niej. Obie wartości można zmienić.
- **AKC-4.** Kolejna akcja dołącza do okna, gdy jej własny klip zacząłby się przed końcem tego okna albo najwyżej 10 s po nim („Łączenie akcji”). W innym przypadku otwiera nowe okno. Nachodzące na siebie klipy łączą się zawsze, także przy wartości 0. Zasada jest taka sama w obu trybach.
- **AKC-5.** Okno nie wychodzi poza początek ani koniec nagrania.
- **AKC-6.** Wyłączenie „Śledź użycie ulta” całkiem pomija ulty.
- **AKC-7.** Okno trafia w prawdziwą chwilę akcji także wtedy, gdy zegar gry stał, np. na ekranie ładowania albo w trakcie pauzy.

## 4. Nagrywanie obrazu

- **NAG-1.** Nagrywany jest cały główny ekran razem z kursorem myszy. Okno zasłaniające grę też będzie na nagraniu.
- **NAG-2.** Domyślnie powstaje obraz 1920 × 1080, 60 klatek na sekundę, w jakości „Zrównoważona”.
- **NAG-3.** Wielkość pliku zależy od jakości. Przybliżone wartości dla 1080p60, z dźwiękiem gry i mikrofonem:

| Jakość | Obraz | Godzina nagrania |
| --- | --- | --- |
| Wysoka | 12 Mb/s | 5,8 GB |
| Zrównoważona | 8 Mb/s | 3,8 GB |
| Mały plik | 6 Mb/s | 2,9 GB |

- **NAG-4.** Enkoder „Automatycznie” wybiera najlżejszy sposób, który na tym komputerze działa. Używa tylko H.264. Kolejność:
  1. bez przenoszenia obrazu przez RAM: AMD, Intel, NVIDIA (układ zintegrowany jest pierwszy, aby karta NVIDIA została dla gry),
  2. przez RAM: NVIDIA, Intel, AMD.
- **NAG-5.** Nagrywanie bez RAM działa tylko wtedy, gdy rozdzielczość nagrania jest taka sama jak rozdzielczość głównego ekranu. W innym przypadku obraz idzie przez RAM i jest skalowany.
- **NAG-6.** Przy „Automatycznie”, gdy wybrany sposób nie ruszy, aplikacja próbuje następnego. Enkoder wybrany ręcznie (H.264 lub HEVC) ma zapas tylko w postaci nagrywania przez RAM na tym samym enkoderze.
- **NAG-7.** Sposób bez RAM, który przerwie nagranie w trakcie meczu, nie jest używany w następnych. Wraca po zmianie karty, sterownika lub wersji aplikacji.
- **NAG-8.** Próby enkoderów idą w tle przy pierwszym uruchomieniu i po zmianie karty, sterownika lub wersji aplikacji. Rozpoczęty mecz je przerywa. Przy wyłączonym ekranie są ponawiane później.
- **NAG-9.** Gdy nagrywanie nie ruszy, pojawia się komunikat, a pusty folder meczu znika.
- **NAG-10.** Nagranie przerwane w trakcie (np. przez brak miejsca) jest zgłaszane. Zachowana część w całości trafia na listę, także w trybie „Tylko akcje”. Powtórki nie są z niej wycinane.

## 5. Dźwięk

- **DZW-1.** Domyślnie nagrywany jest dźwięk systemowy i mikrofon. Każde źródło można wyłączyć.
- **DZW-2.** Gdy włączone są oba, plik ma trzy ścieżki: 1. „Razem”, 2. „System”, 3. „Mikrofon”. Odtwarzacze zwykle grają pierwszą, więc słychać grę i głos. Przy jednym źródle jest jedna ścieżka.
- **DZW-3.** Dźwięk systemowy to wszystko, co słychać z komputera, także Discord i muzyka.
- **DZW-4.** Po zmianie domyślnego urządzenia wyjściowego, np. słuchawek, dźwięk systemowy wraca do nagrania w ciągu około sekundy. Cisza nie przesuwa dźwięku.
- **DZW-5.** „Domyślny mikrofon Windows” to urządzenie ustawione jako domyślne w systemie w chwili rozpoczęcia meczu.
- **DZW-6.** Gdy mikrofon wybrany z nazwy jest odłączony, nagranie powstaje bez mikrofonu. Aplikacja nie przełącza się na inny.
- **DZW-7.** Dźwięk zgadza się z obrazem i nie rozjeżdża się z czasem. Zmierzona różnica dla dźwięku systemowego to 0,02–0,05 s.
- **DZW-8.** Na samym początku pełnego nagrania obraz może być nieruchomy, a dźwięku może nie być, zwykle krócej niż 2 s.

## 6. Co zostaje po meczu

- **ZAP-1.** W trakcie gry zawsze nagrywany jest cały mecz. Ustawienie „Co zachować po meczu” decyduje, co zostaje.
- **ZAP-2.** **Tylko akcje** (domyślnie): z nagrania wycinane są powtórki, a pełne nagranie jest usuwane.
- **ZAP-3.** **Cały mecz:** zostaje pełne nagranie. Jako osobne pliki zapisują się tylko powtórki ze skrótu. Powtórkę akcji można zapisać później przyciskiem (WID-6).
- **ZAP-4.** W trybie „Tylko akcje” powtórki powstają tylko z akcji zaznaczonych w „Zachowuj akcje” i z każdej kradzieży smoka, Eldera lub Barona. Odznaczone akcje nie tworzą powtórek ani ich nie wydłużają.
- **ZAP-5.** Okna akcji nie nakładają się na siebie (AKC-4). Powtórki ze skrótu zawsze są osobno od nich, a między sobą łączą się według SKR-4.
- **ZAP-6.** Pełne nagranie znika dopiero wtedy, gdy każda zachowywana akcja mieści się w którejś powtórce, a wszystkie powtórki istnieją i mają właściwą długość (z dokładnością do 1,5 s). Gdy coś się nie uda, zostaje w całości, a aplikacja pokazuje komunikat.
- **ZAP-7.** Mecz bez zachowanych akcji i bez użycia skrótu zostaje na liście bez filmu, z napisem „Brak akcji”.
- **ZAP-8.** Wycinanie nie koduje filmu ponownie, więc nie pogarsza jakości.

## 7. Skrót powtórki

- **SKR-1.** Domyślny skrót `Ctrl + F3` zapisuje ostatnie 15 s, do chwili naciśnięcia, także gdy nic się nie wydarzyło. Działa w obu trybach.
- **SKR-2.** Skrót działa tylko w trakcie nagrywania, również gdy aplikacja jest w tle, a gra przejmuje klawiaturę na wyłączność. Aplikacja sprawdza wtedy tylko stan klawiszy skrótu. Poza meczem niczego nie przechwytuje.
- **SKR-3.** Po naciśnięciu w prawym górnym rogu głównego ekranu pojawia się na 2 s kafelek „Zapisano ostatnie 15 s”, z rzeczywistą długością powtórki. Nie zabiera grze fokusu ani kliknięć i nie widać go na nagraniu. Sam plik powstaje po meczu.
- **SKR-4.** Naciśnięcie, od którego do poprzedniego minęło najwyżej tyle, ile wynosi długość powtórki, wydłuża poprzednią powtórkę: przy 15 s drugie naciśnięcie po 5 s daje jedno nagranie 20 s, a po 16 s osobne. Przytrzymanie liczy się raz. Naciśnięcie w pierwszej sekundzie nagrania jest pomijane i nie pokazuje kafelka, a trochę później zapisuje wszystko od początku.
- **SKR-5.** Długość można ustawić od 5 do 120 s.
- **SKR-6.** Skrótem może być jeden klawisz albo kombinacja z Ctrl, Alt i Shift. Nie można użyć F12, Enter, Tab, Esc ani klawisza Windows.
- **SKR-7.** Skrót zajęty przez inny program też działa, ale reagują na niego oba programy. Gdy śledzenie skrótu nie ruszy, pojawia się komunikat, a nagrywanie trwa bez niego.

## 8. Pliki na dysku

- **PLI-1.** Domyślny folder nagrań to `Videos\LoLClips`. Układ:

```text
LoLClips\
  2026-12-19\                          dzień rozpoczęcia meczu
    15-13 Lissandra\                   godzina i postać
      mecz.mkv                         pełne nagranie (tryb „Cały mecz”)
      powtorki\
        01 00m31s Smierc, Asysta.mp4   powtórka akcji
      dane\
        mecz.json                      dane meczu
        miniatura.jpg
LoLClips - moje klipy\                 klipy z gwiazdką (PLI-8)
  2026-12-19\
    15-13 Lissandra\
      00m31s-01m17s.mp4                klip wycięty ręcznie
      Powtorka 12m40s.mp4              powtórka ze skrótu
      dane\                            dane meczu i miniaturki klipów
```

- **PLI-2.** Data i godzina to czas lokalny rozpoczęcia nagrania. Drugi folder o tej samej nazwie dostaje dopisek ` (2)`.
- **PLI-3.** Nazwy folderów i plików są takie same w obu językach aplikacji.
- **PLI-4.** Folder meczu można przenieść w obrębie folderu dnia lub zmienić mu nazwę, a cały folder nagrań lub klipów przenieść w inne miejsce i wskazać w ustawieniach. Mecze i klipy nie znikną z listy.
- **PLI-5.** Nic nie jest nadpisywane. Kolejny klip z tego samego fragmentu dostaje dopisek `_2`.
- **PLI-6.** Nagrania ze starego układu (`match_<id>.*`) są przenoszone przy starcie. Lista przeniesionych plików trafia do `migracja.txt`. Plików bez danych meczu aplikacja nie rusza, tylko o nich informuje.
- **PLI-7.** Ustawienia (`config.json`) i wynik prób enkoderów (`encoders.json`) leżą w `%APPDATA%\com.lolcliprecorder.desktop`.
- **PLI-8.** Klipy z gwiazdką, czyli wszystko z „Moich klipów” (wycięte ręcznie i powtórki ze skrótu), leżą w osobnym folderze. Domyślnie jest on obok folderu nagrań i ma dopisek ` - moje klipy`. Usunięcie całej zawartości folderu nagrań w Eksploratorze ich nie rusza: zostają w „Moich klipach” z postacią, datą i miniaturką.
- **PLI-9.** Klipy z gwiazdką, które leżą jeszcze w folderach meczów, np. z wersji 1.3.0 i starszych, aplikacja przenosi przy starcie, po meczu i po zmianie folderu w ustawieniach. Klip, którego nie da się przenieść, zostaje na miejscu i na liście, a aplikacja pokazuje komunikat.

## 9. Okno, mecze i klipy

- **OKN-1.** Okno ma własny pasek z logo, nazwą i przyciskami minimalizacji, powiększenia i schowania do zasobnika (krzyżyk, patrz APL-2). Za pasek można je przeciągać, a dwuklik je powiększa. Najmniejszy rozmiar to 960 × 600.
- **OKN-2.** Po lewej są ikony: Mecze, Moje klipy i na dole Ustawienia. Nazwy widać po najechaniu. Przewija się tylko treść obok.
- **OKN-3.** **Mecze** są ułożone od najnowszego. Kafelek pokazuje miniaturkę, długość meczu, ikonę i nazwę postaci, KDA, datę, liczbę okien akcji oraz „★ 2”, gdy mecz ma dwa klipy.
- **OKN-4.** **Moje klipy** to klipy wycięte ręcznie („★ Klip”) i powtórki ze skrótu („★ Skrót”) ze wszystkich meczów. Mają złotą ramkę.
- **OKN-5.** Miniaturka meczu pokazuje pierwszą akcję, a bez akcji środek nagrania. Miniaturka klipu pokazuje jego środek.
- **OKN-6.** Bez internetu ikony postaci zastępuje pierwsza litera nazwy. Reszta aplikacji działa normalnie.
- **OKN-7.** Ikona folderu otwiera Eksplorator z zaznaczonym plikiem. Dla meczu jest to pełne nagranie, a bez niego pierwsza powtórka.
- **OKN-8.** Usuwanie wymaga potwierdzenia i jest trwałe, z pominięciem Kosza.
- **OKN-9.** Usunięcie meczu kasuje pełne nagranie i powtórki akcji. Klipy z gwiazdką, czyli wycięte ręcznie i ze skrótu, zostają w „Moich klipach”.
- **OKN-10.** Potwierdzenia znikają same po 6 s. Błędy czekają na zamknięcie.

## 10. Widok meczu i wycinanie

- **WID-1.** W trybie „Cały mecz” odtwarza się pełne nagranie, a kliknięcie akcji przewija do jej początku i ustawia na niej uchwyty.
- **WID-2.** W trybie „Tylko akcje” każda akcja to osobny film. Na początku otwiera się pierwsza powtórka, kliknięcie innej ją wczytuje, a oś czasu obejmuje tylko tę powtórkę.
- **WID-3.** Lista „Akcje” ma kafelki jednakowej wysokości: czas, długość i etykiety. Takie same akcje są łączone, np. „Asysta ×3”. Gdy etykiet jest więcej niż 4, widać 3 i liczbę pozostałych. Czasy pojawiają się po najechaniu na etykietę.
- **WID-4.** Nad akcjami są „Moje klipy” z tego meczu, czyli klipy wycięte ręcznie. Nowy klip pojawia się tam od razu po eksporcie. Bez klipów tej grupy nie ma.
- **WID-5.** Oś czasu pokazuje kolorowe znaczniki akcji, zielony znacznik naciśnięcia skrótu, pozycję filmu i zaznaczenie z uchwytami. W trybie „Cały mecz” także pasy okien. Pod pozycją filmu zawsze widać aktualną sekundę odtwarzanego pliku, a czasy zaznaczenia widać po najechaniu.
- **WID-6.** Ikona folderu przy akcji pokazuje jej plik. W trybie „Cały mecz” pierwsze kliknięcie najpierw zapisuje powtórkę.
- **WID-7.** Przeciągany uchwyt zatrzymuje film, pokazuje wybraną klatkę i nie minie drugiego uchwytu. Działa też wtedy, gdy w oknie jest zaznaczony tekst. Najkrótsze zaznaczenie to 1 s.
- **WID-8.** „Ustaw start” i „Ustaw koniec” przenoszą uchwyt do bieżącej chwili filmu. Gdy minąłby drugi uchwyt, przesuwa się całe zaznaczenie.
- **WID-9.** „Eksportuj” zapisuje zaznaczenie jako MP4 ze wszystkimi ścieżkami dźwięku, bez ponownego kodowania. Powiadomienie podaje nazwę pliku, ma przycisk „Pokaż w folderze” i nie zasłania osi czasu.
- **WID-10.** Gdy pliku powtórki już nie ma na dysku, jej kafelek jest nieaktywny i mówi o tym.

## 11. Odtwarzacz

- **ODT-1.** Kontrolki widać tylko z kursorem na filmie. Znikają od razu po zjechaniu. Na pełnym ekranie znikają razem z kursorem po 2 s bez ruchu.
- **ODT-2.** Kliknięcie filmu uruchamia lub zatrzymuje odtwarzanie, a na środku miga ikona.
- **ODT-3.** Na dole są: pasek przewijania z podpowiedzią czasu, głośność z wysuwanym suwakiem i pełny ekran. Na pełnym ekranie widać też czas.
- **ODT-4.** Głośność i wyciszenie są pamiętane między filmami i po ponownym uruchomieniu.
- **ODT-5.** Skróty: spacja (start i stop), ← i → (5 s), ↑ i ↓ (głośność co 5%), `M` (wyciszenie), `F` (pełny ekran), `Esc` (wyjście z pełnego ekranu). Nie działają, gdy element wybrano klawiszem Tab.
- **ODT-6.** Klip otwarty z „Moich klipów” albo z meczu odtwarza się sam. „Wróć” prowadzi tam, skąd został otwarty.
- **ODT-7.** Gdy filmu nie da się odtworzyć, pojawia się komunikat ze ścieżką pliku.

## 12. Ustawienia

- **UST-1.** Każda zmiana zapisuje się od razu. Folder nagrań zapisuje się po wyjściu z pola lub klawiszu Enter.
- **UST-2.** Niepoprawna liczba pokazuje błąd przy polu i nie trafia do pliku. Zostaje poprzednia wartość.

| Ustawienie | Domyślnie | Możliwe wartości |
| --- | --- | --- |
| Język / Language | English | Polski, English |
| Rozdzielczość | 1920 × 1080 | 720p, 1080p, 1440p, 4K |
| Klatki na sekundę | 60 | 30, 60, 120 |
| Jakość nagrania | Zrównoważona | Wysoka, Zrównoważona, Mały plik |
| Enkoder | Automatycznie | działające na tym komputerze H.264 i HEVC |
| Nagrywaj dźwięk systemowy | tak | tak, nie |
| Nagrywaj mikrofon | tak | tak, nie |
| Mikrofon | domyślny Windows | lista urządzeń |
| Sekundy przed akcją | 15 | 0–300 |
| Sekundy po akcji | 10 | 0–300 |
| Łączenie akcji | 10 | 0–300 |
| Śledź użycie ulta | tak | tak, nie |
| Skrót powtórki | Ctrl + F3 | patrz SKR-6 |
| Długość powtórki | 15 | 5–120 |
| Co zachować po meczu | Tylko akcje | Tylko akcje, Cały mecz |
| Zachowuj akcje | wszystkie | Zabójstwa, Asysty, Śmierci, Wieże, Smoki i Baron, Ulty |
| Folder nagrań | `Videos\LoLClips` | pełna ścieżka; puste pole przywraca domyślny |
| Folder klipów z gwiazdką | obok folderu nagrań (PLI-8) | pełna ścieżka; żaden z tych folderów nie może leżeć w drugim; puste pole przywraca domyślny |

- **UST-3.** Język zmienia się od razu, bez ponownego uruchamiania, także w nazwach akcji ze starych meczów.
- **UST-4.** Przy enkoderze „Automatycznie” widać, który został wybrany. Dopóki trwają próby, lista zawiera wszystkie enkodery.
- **UST-5.** „Przywróć domyślne” nie zmienia folderu nagrań ani folderu klipów i można je cofnąć.
- **UST-6.** Zmiana folderu nagrań lub klipów nie przenosi tego, co już w nim jest. Lista pokazuje zawartość nowego folderu, a stare mecze i klipy wracają po przywróceniu poprzedniego. Domyślny folder klipów zmienia się razem z folderem nagrań.
- **UST-7.** Uszkodzony plik ustawień nie jest nadpisywany sam. Ustawienia pokazują błąd i przycisk „Użyj domyślnych”.
- **UST-8.** Ustawienia ze starszych wersji zostają. Wyjątkiem są dwie jednorazowe zmiany dawnych wartości domyślnych: `F3` na `Ctrl + F3` i `h264_nvenc` na „Automatycznie”.

## 13. Uruchamianie, zamykanie i aktualizacja

- **APL-1.** Aplikacja musi być włączona, aby nagrywać. Może być zminimalizowana lub schowana w zasobniku. Nie uruchamia się razem z Windows.
- **APL-2.** Zamknięcie okna (krzyżyk, Alt + F4) tylko chowa je do zasobnika, czyli do ikon przy zegarze. Wykrywanie i nagrywanie działają dalej, a odtwarzany film się zatrzymuje.
- **APL-9.** Lewy przycisk na ikonie w zasobniku otwiera okno. Prawy pokazuje menu „Otwórz” i „Zakończ”, w języku aplikacji.
- **APL-10.** Aplikację kończy dopiero „Zakończ”. W trakcie meczu najpierw kończy nagranie i zapisuje mecz, co trwa zwykle kilka sekund. Okno i ikona znikają od razu.
- **APL-11.** Działa tylko jedna kopia aplikacji. Uruchomienie jej drugi raz, np. skrótem z pulpitu, pokazuje okno tej, która już działa.
- **APL-3.** Po nagłym zabiciu aplikacji ffmpeg też się zamyka. Plik `mecz.mkv` zostaje na dysku, ale nie ma go na liście.
- **APL-4.** W ustawieniach widać numer wersji i „Sprawdź aktualizacje”. Aplikacja nie sprawdza ich sama.
- **APL-5.** Gdy jest nowsza wersja, „Zaktualizuj” pobiera instalator, sprawdza jego sumę kontrolną, zamyka aplikację, instaluje i uruchamia ją ponownie. Nagrania i ustawienia zostają.
- **APL-6.** W trakcie nagrywania aktualizacja jest odrzucana z komunikatem.
- **APL-7.** Aktualizacja z niezgodną sumą albo spoza repozytorium `Athulu/lol-clip-recorder` nie zostanie zainstalowana.
- **APL-8.** Instalator zawiera ffmpeg, więc niczego więcej nie trzeba instalować.

## 14. Znane ograniczenia

To nie są nowe błędy. Każde można zmienić, jeśli będzie przeszkadzać.

- **OGR-1.** **Ult prawdopodobnie nigdy nie zostanie wykryty.** Oficjalne API gry nie podaje czasu odnowienia, na którym opiera się wykrywanie.
- **OGR-2.** Powtórka lub klip może zacząć się do 1 s wcześniej, niż zaznaczono, bo cięcie bez kodowania wypada na pełnych sekundach nagrania.
- **OGR-11.** W nagraniach z wersji 1.1.2 i starszych czasy akcji mogą być za wczesne o długość ekranu ładowania (zmierzono od 4 do 154 s). Część akcji mogła przez to nie trafić do powtórek. Aplikacja nie poprawia starych nagrań.
- **OGR-4.** Przy wyłączonym lub zablokowanym ekranie nagrywanie nie ruszy.
- **OGR-5.** W trybie „Tylko akcje” na czas meczu i tak potrzebne jest miejsce na pełne nagranie.
- **OGR-6.** Nagranie jest bez mikrofonu, gdy wybrane urządzenie odłączono, a aplikacja o tym nie informuje.
- **OGR-7.** Pliki HEVC mogą nie działać w części przeglądarek i serwisów.
- **OGR-8.** Instalator nie jest podpisany, więc Windows może pokazać ostrzeżenie SmartScreen.
- **OGR-13.** Windows 11 domyślnie ukrywa ikonę pod strzałką w zasobniku. Można ją stamtąd przeciągnąć na pasek zadań.
- **OGR-12.** Kafelka potwierdzenia może nie być widać, gdy gra działa w trybie „Pełny ekran”. Jest przeznaczony dla trybu „Bez ramek”. Zapis powtórki działa tak samo.
- **OGR-10.** Nagrania z wersji 1.1.1 i starszych mogą mieć dźwięk spóźniony o 0,1–0,4 s. Aplikacja nie poprawia starych plików.

### Czego jeszcze nie sprawdzono w praktyce

Pełna lista prób ręcznych jest w [TEST.md](TEST.md). Najważniejsze:

- skrót powtórki i kafelek w prawdziwym meczu (SKR-1, SKR-3); sprawdzono je na oknie, które przejmuje klawiaturę tak jak gra,
- łączenie bliskich akcji w prawdziwym meczu (AKC-4); sprawdzono je testami i policzono na akcjach z 14 meczów,
- uruchomienie instalatora z przycisku „Zaktualizuj” (APL-5); pierwsza okazja to aktualizacja z 1.2.0 do 1.2.1,
- zgodność mikrofonu z obrazem (DZW-7) i zgodność dźwięku na innych komputerach,
- nagrywanie na komputerach z kartą Intel lub z jedną kartą graficzną (NAG-4).

## 15. Budowa aplikacji

Tauri 2: backend w Rust (`src-tauri/src`), interfejs w React i TypeScript (`src`). Obraz i dźwięk zapisuje osobny proces ffmpeg.

| Plik | Za co odpowiada | Punkty |
| --- | --- | --- |
| `riot_api.rs` | API gry, początek i koniec meczu, akcje i ich łączenie | MECZ, AKC |
| `session.rs` | przebieg nagrania i to, co po nim zostaje | MECZ, ZAP, SKR |
| `ffmpeg.rs` | nagrywanie, wycinanie, miniaturki | NAG, DZW |
| `encoders.rs` | próby i wybór enkodera | NAG |
| `system_audio.rs` | dźwięk systemowy | DZW |
| `hotkey.rs`, `src/hotkey.ts` | skrót powtórki | SKR |
| `overlay.rs` | kafelek potwierdzenia nad grą | SKR |
| `library.rs`, `migration.rs` | pliki, lista meczów i klipów, stary układ | PLI, OKN |
| `config.rs`, `models.rs`, `src/settings.ts` | ustawienia i modele danych | UST |
| `tray.rs` | ikona w zasobniku i chowanie okna | APL |
| `update.rs` | aktualizacja | APL |
| `lib.rs`, `commands.rs`, `job.rs` | start, zamykanie, polecenia dla interfejsu | APL |
| `src/views/*`, `src/player.ts`, `src/timeline.ts` | ekrany, odtwarzacz i oś czasu | OKN, WID, ODT |
| `src/i18n.ts` | teksty po polsku i angielsku | UST |

- **Sprawdzanie zmian:** `cargo test` i `cargo clippy` w `src-tauri`, `npm test` i `npm run build` w głównym folderze.
- **Wydanie wersji:** wypchnięcie znacznika `vX.Y.Z`, zgodnego z `package.json`, uruchamia GitHub Actions. Powstaje instalator i release z opisem z `docs/release-notes.md`.

## 16. Historia zmian

Najnowsze na górze. Kolumna „Punkty” mówi, które opisy się zmieniły.

| Wersja | Data | Co się zmieniło | Punkty |
| --- | --- | --- | --- |
| 1.4.0 | 2026-12-27 | Krzyżyk chowa aplikację do zasobnika, a kończy ją „Zakończ” z menu ikony. Działa tylko jedna kopia aplikacji | OKN-1, APL-1, APL-2, APL-9 do APL-11, OGR-9 (usunięte), OGR-13 |
| 1.4.0 | 2026-12-27 | Klipy z gwiazdką mają osobny folder i zostają po usunięciu nagrań lub meczu | PLI-1, PLI-4, PLI-8, PLI-9, OKN-9, UST-5, UST-6 |
| 1.3.0 | 2026-12-22 | Skrót powtórki działa w trakcie gry, bliskie naciśnięcia dają jedno nagranie, a kafelek potwierdza zapis | SKR-1 do SKR-4, SKR-7, ZAP-5, OGR-12 |
| 1.2.1 | 2026-12-20 | Bliskie akcje tworzą jeden klip. Pełne nagranie nie znika, gdy jakaś akcja nie trafiła do powtórek | AKC-4, ZAP-4, ZAP-5, ZAP-6 |
| 1.2.1 | 2026-12-20 | Aktualna sekunda na osi czasu. Uchwytów nie blokuje już powiadomienie ani zaznaczony tekst | WID-5, WID-7, WID-9 |
| 1.2.0 | 2026-12-20 | Powtórki trafiają w akcje także po długim ładowaniu i pauzie | MECZ-2, AKC-7, OGR-3 (usunięte), OGR-11 |
| 1.2.0 | 2026-12-20 | Aktualizacja z ustawień. Powstała ta specyfikacja | APL-4 do APL-7 |
| 1.1.2 | 2026-12-20 | Dźwięk zgodny z obrazem | DZW-7, DZW-8 |
| 1.1.1 | 2026-12-20 | Głos z mikrofonu słychać razem z grą | DZW-2 |
| 1.1.0 | 2026-12-20 | Automatyczny enkoder i nagrywanie bez RAM | NAG-4 do NAG-8 |
| 1.0.0 | 2026-12-20 | Pierwsze publiczne wydanie | wszystkie |
