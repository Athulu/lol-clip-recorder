# Instrukcje dla projektu
- Pełna specyfikacja znajduje się w pliku `docs/SPEC.md` (nowsze zmiany: `docs/SPEC-v2.md` i `docs/SPEC-v3.md`) — zawsze stosuj się do jej architektury, modeli danych i zasad.
- Realizujemy projekt etapami. W danej sesji rób wyłącznie wskazany etap.
- Po zmianach zawsze uruchamiaj `cargo test` (i `npm run build`, jeśli zmieniałeś frontend).
- Nie modyfikuj istniejącego API ani działających testów z poprzednich etapów.
- Po każdym ukończonym etapie, gdy testy przechodzą, zacommituj zmiany w git (jeden etap = co najmniej jeden commit).