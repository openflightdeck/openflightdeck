# Fixtures

Testdaten, gegen die der Kern rechnet. Jede Datei nennt im Kopf ihre Quelle, das Erzeugungsdatum und ob ein Mensch sie geprüft hat (`human_verified`).

**Regel aus AGENTS.md:** Fixtures sind Wahrheit nur nach menschlicher Prüfung. Agenten dürfen Fixtures vorschlagen, aber `human_verified` nie selbst auf `true` setzen. Geprüft wird gegen die ICAO-Karte, mit Angabe von Stand und Quelle.

## geo/

| Datei | Test-ID | Inhalt | Quelle | Mensch |
| --- | --- | --- | --- | --- |
| `geodesic-geographiclib.json` | GEO-001 | 238 Strecken mit Distanz und Kursen | GeographicLib (Karney), Python-Paket 2.1 | nicht nötig, Rechenwerte |
| `wmm2025-testvalues.txt` | GEO-002 | 100 amtliche Prüfwerte zum WMM2025 | NOAA/NCEI, unverändert aus `WMM2025COF.zip`, gemeinfrei | nicht nötig, amtliche Werte |
| `magvar-noaa-de.json` | GEO-002 | Missweisung für 12 Orte in Deutschland an 4 Tagen | NOAA/NCEI Magnetic Field Calculator, abgerufen am 28.11.2026, gemeinfrei | nicht nötig, amtliche Werte |
| `route-airspace.json` | GEO-004 | 20 erfundene Lufträume mit Route und erwarteten Ein- und Austrittspunkten | unabhängig vom Kern gerechnet, siehe unten | **nein** |

### route-airspace.json

Die 20 Fälle sind frei erfunden. Sie haben die Formen echter Lufträume (Rechteck, Kreis, runde Enden, Sektor, Ausschnitt, L-Form, große Fläche mit langen Kanten), sind aber keine veröffentlichten Lufträume. Sie weisen nach, dass der Kern richtig rechnet. Sie weisen nicht nach, dass echte Lufträume stimmen.

Die erwarteten Punkte stammen aus `tools/geo-fixtures/route_airspace_reference.py`. Das Skript rechnet bewusst auf einem anderen Weg als der Kern (Abtasten und Eingrenzen auf dem Ellipsoid mit GeographicLib statt Vektoren auf der Kugel), damit ein Denkfehler nicht auf beiden Seiten gleich ausfällt. Die größte Abweichung zwischen beiden Wegen beträgt 2,1 m; gefordert sind 50 m.

**Offen:** Fälle mit echten Lufträumen, die ein Mensch gegen die ICAO-Karte geprüft hat. Sie kommen dazu, sobald Luftraumdaten mit geklärter Lizenz vorliegen (M3), im selben Format und mit `source`, `as_of` und `verified_by` je Fall.

### Neu erzeugen

```
python3 -m venv .venv && .venv/bin/pip install geographiclib
.venv/bin/python tools/geo-fixtures/geodesic_reference.py > fixtures/geo/geodesic-geographiclib.json
.venv/bin/python tools/geo-fixtures/magvar_noaa.py > fixtures/geo/magvar-noaa-de.json
.venv/bin/python tools/geo-fixtures/route_airspace_reference.py > fixtures/geo/route-airspace.json
```

Das letzte Skript läuft rund drei Minuten.
