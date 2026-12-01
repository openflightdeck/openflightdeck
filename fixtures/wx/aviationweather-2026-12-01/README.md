# METAR und TAF vom 1.12.2026

Die Antwort des Datendienstes von aviationweather.gov (Aviation Weather Center, NOAA/NWS) für das Rechteck um Deutschland, abgerufen am 1.12.2026 gegen 07:05 UTC.

| Datei | Inhalt | Abfrage |
| --- | --- | --- |
| `metar.txt` | 68 METAR, eine Meldung je Zeile | `https://aviationweather.gov/api/data/metar?bbox=47,5,55.5,15.5&format=raw` |
| `taf.txt` | 55 TAF, Änderungsgruppen auf eingerückten Folgezeilen | `https://aviationweather.gov/api/data/taf?bbox=47,5,55.5,15.5&format=raw` |

Die Meldungen stehen im Wortlaut da. In `taf.txt` sind Leerzeichen am Zeilenende entfernt, sonst ist nichts geändert. Das Rechteck schließt Plätze der Nachbarländer ein, darunter militärische Plätze mit Farbcodes und einen amerikanischen Platz in amerikanischer Schreibweise.

**Lizenz:** Daten des amerikanischen Wetterdienstes sind gemeinfrei.

**Wofür:** WX-001 (alle Meldungen werden gelesen, keine Gruppe bleibt unbekannt; Ausgangsmaterial für die verstümmelten Meldungen) und WX-002 (Flugkategorien, von Hand nach der Tabelle der FAA bestimmt). Die Meldungen sind Wetter von einem Tag und kein Maßstab für etwas anderes. `human_verified` gibt es hier nicht: Die Dateien sind die Quelle selbst, und die erwarteten Kategorien stehen mit Begründung im Test.
