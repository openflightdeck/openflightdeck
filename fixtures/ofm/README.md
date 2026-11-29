# Testdaten von open flightmaps

**Für die Dateien in diesem Ordner gilt nicht die Lizenz des Codes, sondern die „OFMA General Users' License“ von open flightmaps.**

Enthält Daten aus der Datenbank von open flightmaps, siehe <https://www.openflightmaps.org>. © open flightmaps und Mitwirkende.

Die Nutzung beruht auf einer Annahme, solange open flightmaps auf die Anfrage nicht geantwortet hat; siehe `docs/decisions/0005-open-flightmaps.md`.

## ed-2612

Aus dem OFMX-Export für Deutschland, AIRAC 2612, erzeugt von open flightmaps am 22.11.2026, geholt am 29.11.2026 von <https://snapshots.openflightmaps.org/live/2612/ofmx/ed/latest/ofmx_ed.zip> (Datei `isolated/ofmx_ed.ofmx`, SHA-256 `2dab0ec97cdb57cbf4c9ba9495478ee1f4121e522c035bffecd5ad115ebac829`).

| Datei | Inhalt | Datensätze |
| --- | --- | --- |
| `ofmx_ed_dpn.ofmx` | Meldepunkte (`Dpn`) | 376 |

**Verändert gegenüber dem Export:** Die Datei enthält nur das Wurzelelement und die `Dpn`-Elemente, Zeichen für Zeichen wie in der Quelle. Lufträume, Flugplätze und alles andere fehlen. Erzeugt mit `tools/ofm-fixtures/extract_dpn.py`.

Diese Datei ist ein fester Stand für Tests. Sie wird nicht laufend aktualisiert und ist **nicht für die Navigation** gedacht. Kein Mensch hat sie gegen die ICAO-Karte oder das Luftfahrthandbuch geprüft.
