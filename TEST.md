# Do sprawdzenia na koniec

Rzeczy, których testy automatyczne nie potwierdzą, bo wymagają prawdziwej gry.

- [ ] **Wykrywanie ulta (`UltimateUsed`)**
  - **Ryzyko:** SPEC zakłada odczyt cooldownu `activePlayer.abilities.R`, ale oficjalna próbka danych Riotu nie zawiera takiego pola. Bez niego aplikacja pomija ulta, a pozostałe akcje działają niezależnie.
  - **Jak sprawdzić:** w trakcie meczu (może być Practice Tool), po odblokowaniu i użyciu ulta, otwórz `https://127.0.0.1:2999/liveclientdata/allgamedata` w przeglądarce, zaakceptuj ostrzeżenie o certyfikacie i poszukaj `cooldown` w `activePlayer` → `abilities` → `R`.
  - **Jeśli pole jest:** porównaj jego nazwę z `cooldown` w `src-tauri/src/riot_api.rs` i sprawdź, czy użycie ulta trafia na listę zdarzeń.
  - **Jeśli pola nie ma:** zdecyduj, czy usunąć przełącznik „Śledź użycie ulta” z ustawień.

- [ ] **Nagranie prawdziwego meczu**
  - **Ryzyko:** nagrywany jest cały główny monitor, a klatki przechodzą przez RAM, aby działało to także w laptopach z dwoma GPU. Testy nie mierzą wpływu na FPS ani obrazu z gry na pełnym ekranie.
  - **Jak sprawdzić:** nagraj mecz w trybie bez ramek i na pełnym ekranie. Porównaj FPS z nagrywaniem i bez, a potem obejrzyj plik `.mkv`.
- [ ] **Mikrofon**
  - **Ryzyko:** testy sprawdzają tylko argumenty i wybór urządzenia, bo nie nagrywają mikrofonu.
  - **Jak sprawdzić:** nagraj kilka minut z `audio_mic: true` i posłuchaj ścieżki 2 (w VLC: Dźwięk → Ścieżka dźwiękowa → „Mikrofon”). Jeśli start zgłasza błąd, sprawdź dostęp aplikacji do mikrofonu w ustawieniach prywatności Windows.
- [ ] **Synchronizacja obrazu i dźwięku**
  - **Ryzyko:** obraz, dźwięk systemowy i mikrofon startują osobno, więc mogą być przesunięte względem siebie.
  - **Jak sprawdzić:** w nagraniu meczu porównaj dźwięk z obrazem na początku i po około 30 minutach, na obu ścieżkach.
- [ ] **Zmiana słuchawek w trakcie nagrania**
  - **Jak sprawdzić:** podczas nagrywania przełącz domyślne urządzenie wyjściowe Windows. Dźwięk systemowy powinien wrócić w ciągu około sekundy.
- [ ] **Mikrofon w wyeksportowanym klipie**
  - **Ryzyko:** klip ma dwie osobne ścieżki, a większość odtwarzaczy i serwisów odtwarza tylko pierwszą, czyli dźwięk systemowy.
  - **Jak sprawdzić:** wyślij klip tam, gdzie zwykle je udostępniasz. Jeśli brakuje głosu, trzeba dodać miksowanie ścieżek przy eksporcie.
- [ ] **Automatyczne nagranie od początku do końca meczu**
  - **Ryzyko:** cały cykl sprawdzono tylko z udawanym API gry.
  - **Jak sprawdzić:** włącz aplikację przed meczem, zagraj i poczekaj kilka sekund po jego zakończeniu. W folderze nagrań powinny pojawić się pliki `match_<id>` z rozszerzeniami `.mkv`, `.json` i `.jpg`.
- [ ] **Czas akcji w nagraniu**
  - **Ryzyko:** czas akcji jest przeliczany z czasu gry. W próbie różnica wyniosła 0,02 s, ale pauza w grze własnej zatrzymuje czas gry, a nagranie trwa dalej, więc akcje po pauzie wypadną za wcześnie.
  - **Jak sprawdzić:** porównaj `time_sec` pierwszego i ostatniego zabójstwa z `match_<id>.json` z nagraniem.
- [ ] **Zamknięcie okna w trakcie meczu**
  - **Ryzyko:** podczas prób aplikacja raz nie zakończyła się po zamknięciu poleceniem `taskkill` i nagrywała dalej. W 66 kolejnych próbach to się nie powtórzyło, a przyczyna jest nieznana.
  - **Jak sprawdzić:** zamknij okno podczas nagrywania. Po kilku sekundach w Menedżerze zadań nie powinno być `lol-clip-recorder.exe` ani `ffmpeg.exe`, a po ponownym uruchomieniu mecz powinien być w historii.
- [x] **Nagłe zamknięcie aplikacji**
  - Po zabiciu aplikacji w trakcie nagrywania system zamyka też `ffmpeg.exe` (Job Object). Sprawdza to test `killed_app_takes_ffmpeg_with_it`.
  - Plik `.mkv` zostaje na dysku, ale bez `.json`, więc nie widać go w historii i trzeba go usunąć ręcznie.
- [ ] **ffmpeg na innym komputerze**
  - **Ryzyko:** aplikacja używa `ffmpeg` z `PATH` i nie ma go w instalatorze.
  - **Jak sprawdzić:** uruchom aplikację na komputerze bez ffmpeg i zdecyduj, czy dołączyć go do instalatora.
- [ ] **Historia po prawdziwym meczu**
  - **Ryzyko:** ikony i kafelki sprawdzono na przykładowych meczach, z nazwami postaci po polsku i angielsku. Przy innym języku gry zamiast ikony może pojawić się pierwsza litera nazwy.
  - **Jak sprawdzić:** po meczu zostaw otwartą Historię. Mecz powinien pojawić się sam, z właściwą ikoną, KDA, datą i liczbą okien akcji.
- [ ] **Wybór mikrofonu w ustawieniach**
  - **Ryzyko:** nagrania z mikrofonem wybranym z listy nie sprawdzono.
  - **Jak sprawdzić:** wybierz mikrofon z listy zamiast domyślnego, zapisz ustawienia, nagraj mecz i posłuchaj ścieżki 2.
