# Do sprawdzenia na koniec

Rzeczy, których testy automatyczne nie potwierdzą, bo wymagają prawdziwej gry.

- [ ] **Wykrywanie ulta (`UltimateUsed`)**
  - **Ryzyko:** SPEC zakłada odczyt cooldownu `activePlayer.abilities.R`, ale oficjalna próbka danych Riotu nie zawiera takiego pola. Bez niego aplikacja pomija ulta, a pozostałe akcje działają niezależnie.
  - **Jak sprawdzić:** w trakcie meczu (może być Practice Tool), po odblokowaniu i użyciu ulta, otwórz `https://127.0.0.1:2999/liveclientdata/allgamedata` w przeglądarce, zaakceptuj ostrzeżenie o certyfikacie i poszukaj `cooldown` w `activePlayer` → `abilities` → `R`.
  - **Jeśli pole jest:** porównaj jego nazwę z `cooldown` w `src-tauri/src/riot_api.rs` i sprawdź, czy użycie ulta trafia na listę zdarzeń.
  - **Jeśli pola nie ma:** zdecyduj, czy usunąć przełącznik `track_ultimates`. Najlepiej ustalić to przed Etapem 5.
