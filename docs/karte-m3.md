# Karte M3: Bauprotokoll

Stand: 29.11.2026

Nachweis für NAV-008 (Luftfahrtlayer) und NAV-009 (Basiskarte) in [parity.md](parity.md). Gebaut auf einem Mac mit 10 Kernen und 24 GB Arbeitsspeicher. Alle Dateien liegen außerhalb des Repositorys.

## Basiskarte

Gebaut mit `pipeline/karte/basiskarte.sh`.

| Punkt | Wert |
| --- | --- |
| Werkzeug | Planetiler 0.10.2, Profil OpenMapTiles, Java 21.0.13 |
| OpenStreetMap-Auszug | Geofabrik, Deutschland, Stand 28.11.2026, 4,89 GB |
| Hilfsdaten | Küstenlinien 935 MB, Natural Earth 434 MB, Seeachsen 81 MB |
| Bauzeit | 17 min 42 s, davon Herunterladen rund 2 min |
| Ergebnis | `germany.pmtiles`, 3,14 GB, Vektorkacheln, Zoom 0 bis 14 |
| Grenzen | 5,86° bis 15,05° Ost, 47,27° bis 55,15° Nord |
| Kacheln | 256 715, davon 228 708 verschiedene |
| Platz | mitten im Bau gemessen 16 GB (der Höchstwert kann darüber gelegen haben), danach 8,9 GB einschließlich der Quelldateien |

Stichprobe: Die Kachel 10/550/335 über Berlin enthält die Layer `landcover`, `landuse`, `water`, `waterway`, `transportation`, `place`, `park`, `boundary`, `aeroway` und weitere, mit Ortsnamen wie Berlin und Altlandsberg.

### Lizenzen

| Bestandteil | Lizenz | Namensnennung |
| --- | --- | --- |
| Daten | OpenStreetMap, ODbL 1.0 | © OpenStreetMap-Mitwirkende |
| Schema der Kacheln | OpenMapTiles, CC BY 4.0 | © OpenMapTiles |
| Küstenlinien | aus OpenStreetMap, ODbL 1.0 | wie oben |
| Natural Earth | gemeinfrei | keine Pflicht |

Die Karte muss sichtbar „© OpenMapTiles © OpenStreetMap-Mitwirkende“ zeigen; beides gehört in den Credits-Bildschirm (APP-001).

## Luftfahrtlayer

Gebaut mit `ofd-pipeline layers` und `pipeline/karte/luftfahrtlayer.sh` aus einer Datenbank, die lokal aus dem öffentlichen openAIP-Export für Deutschland vom 28.11.2026 entstand.

| Punkt | Wert |
| --- | --- |
| Werkzeug | tippecanoe 2.79.0 |
| Eingabe | 764 Lufträume, 1369 Flugplätze, 86 Navaids, 29 834 Hindernisse, 336 Meldepunkte |
| Ergebnis | `luftfahrt.pmtiles`, 12,5 MB, Zoom 3 bis 12, 16 051 Kacheln |
| Vollständigkeit bei Zoom 12 | alle 32 389 Objekte vorhanden, je Layer gezählt über die Kennung |
| Zoom 5 | 576 Lufträume (ohne Segelflugsektoren und Luftsportgebiete), 64 Flugplätze |

Diese Datei enthält Daten von openAIP und wird nicht verteilt, bevor die Nutzung geklärt ist.

## Offen

- Geländeschummerung aus einem Höhenmodell.
- Schriften für Beschriftungen und das Style-JSON; ohne beides zeigt MapLibre die Kacheln nicht als fertige Karte.
- Sichtprüfung auf dem iPad.
