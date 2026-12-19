# Do sprawdzenia na koniec

Rzeczy, których testy automatyczne nie potwierdzą, bo wymagają prawdziwej gry.

- [ ] **Wykrywanie ulta (`UltimateUsed`)**
  - **Ryzyko:** SPEC zakłada odczyt cooldownu `activePlayer.abilities.R`, ale oficjalna próbka danych Riotu nie zawiera takiego pola. Bez niego aplikacja pomija ulta, a pozostałe akcje działają niezależnie.
  - **Jak sprawdzić:** w trakcie meczu (może być Practice Tool), po odblokowaniu i użyciu ulta, otwórz `https://127.0.0.1:2999/liveclientdata/allgamedata` w przeglądarce, zaakceptuj ostrzeżenie o certyfikacie i poszukaj `cooldown` w `activePlayer` → `abilities` → `R`.
  - **Jeśli pole jest:** porównaj jego nazwę z `cooldown` w `src-tauri/src/riot_api.rs` i sprawdź, czy użycie ulta trafia na listę zdarzeń.
  - **Jeśli pola nie ma:** zdecyduj, czy usunąć przełącznik `track_ultimates`. Najlepiej ustalić to przed Etapem 5.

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
- [ ] **Nagłe zamknięcie aplikacji**
  - **Ryzyko:** po awarii lub zamknięciu w Menedżerze zadań `ffmpeg.exe` może dalej nagrywać ekran.
  - **Jak sprawdzić:** zakończ aplikację w Menedżerze zadań podczas nagrywania i zobacz, czy `ffmpeg.exe` zniknął. Jeśli nie, trzeba powiązać oba procesy (Job Object).
- [ ] **ffmpeg na innym komputerze**
  - **Ryzyko:** aplikacja używa `ffmpeg` z `PATH` i nie ma go w instalatorze.
  - **Jak sprawdzić:** uruchom aplikację na komputerze bez ffmpeg i zdecyduj, czy dołączyć go do instalatora.
