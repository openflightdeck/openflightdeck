# Testdaten von openAIP

**Für die Dateien in diesem Ordner gilt nicht die Lizenz des Codes, sondern CC BY-NC 4.0** (Namensnennung, nicht kommerziell): <https://creativecommons.org/licenses/by-nc/4.0/>

Daten: openAIP (<https://www.openaip.net>), CC BY-NC 4.0.

Die Nutzung ist mit openAIP geklärt, siehe `docs/decisions/0003-openaip-nutzung.md`.

## de-2026-11-28

Der öffentliche Export für Deutschland, geholt am 28.11.2026 von <https://www.openaip.net/data/exports?country=DE>.

| Datei | Inhalt | Datensätze |
| --- | --- | --- |
| `de_asp.json.gz` | Lufträume | 764 |
| `de_apt.json.gz` | Flugplätze | 1369 |
| `de_nav.json.gz` | Funknavigationsanlagen | 86 |
| `de_obs.json.gz` | Hindernisse | 29 834 |
| `de_rpp.json.gz` | Meldepunkte | 336 |

**Verändert gegenüber dem Export:** Die Dateien sind mit gzip gepackt. Entfernt sind die Felder `createdBy` und `updatedBy` (Kennungen der Bearbeiter bei openAIP) sowie `contact`, `telephoneServices` und `images`, weil der Import sie nicht braucht. Alles andere ist unverändert.

Diese Dateien sind ein fester Stand für Tests. Sie werden nicht laufend aktualisiert und sind **nicht für die Navigation** gedacht. Kein Mensch hat sie gegen die ICAO-Karte geprüft.
