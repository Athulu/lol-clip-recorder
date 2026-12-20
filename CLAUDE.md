# Instrukcje dla projektu
- Aktualna specyfikacja to `docs/SPECYFIKACJA.md` — opisuje, jak aplikacja ma działać teraz. Zawsze się do niej stosuj. `docs/SPEC.md`, `docs/SPEC-v2.md` i `docs/SPEC-v3.md` to historia decyzji.
- Każda zmiana działania aplikacji wymaga w tym samym commicie aktualizacji `docs/SPECYFIKACJA.md`: popraw właściwy punkt, znane ograniczenia i tabelę w nagłówku oraz dopisz wiersz w historii zmian. Numerów punktów nie zmieniaj ani nie używaj ponownie.
- Przy zgłoszeniu błędu najpierw porównaj je ze specyfikacją i powiedz, którego punktu dotyczy.
- Realizujemy projekt etapami. W danej sesji rób wyłącznie wskazany etap.
- Po zmianach zawsze uruchamiaj `cargo test` (i `npm run build`, jeśli zmieniałeś frontend).
- Nie modyfikuj istniejącego API ani działających testów z poprzednich etapów.
- Po każdym ukończonym etapie, gdy testy przechodzą, zacommituj zmiany w git (jeden etap = co najmniej jeden commit).