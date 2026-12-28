# Karte M3: Bauprotokoll

Stand: 29.11.2026

Nachweis für NAV-008 (Luftfahrtlayer), NAV-009 (Basiskarte), NAV-010 (Geländehöhe) und NAV-011 (Pakete für Karte und Gelände) in [parity.md](parity.md). Gebaut auf einem Mac mit 10 Kernen und 24 GB Arbeitsspeicher. Alle Dateien liegen außerhalb des Repositorys.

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
| Werkzeug | tippecanoe 2.79.0. Die Fassung ist nicht gleichgültig: 2.49.0 schrieb am 28.12.2026 mit demselben Aufruf ohne Meldung nur 5666 der 32 389 Objekte; seitdem zählt `ofd-pipeline layer-check` nach (NAV-019) |
| Eingabe | 764 Lufträume, 1369 Flugplätze, 86 Navaids, 29 834 Hindernisse, 336 Meldepunkte |
| Ergebnis | `luftfahrt.pmtiles`, 12,5 MB, Zoom 3 bis 12, 16 051 Kacheln |
| Vollständigkeit bei Zoom 12 | alle 32 389 Objekte vorhanden, je Layer gezählt über die Kennung |
| Zoom 5 | 576 Lufträume (ohne Segelflugsektoren und Luftsportgebiete), 64 Flugplätze |

Diese Datei enthält Daten von openAIP. Die Nutzung ist seit dem 29.11.2026 geklärt (CC BY-NC 4.0 mit sichtbarer Namensnennung, siehe [decisions/0003](decisions/0003-openaip-nutzung.md)).

## Gelände

Geladen mit `pipeline/karte/hoehenmodell.sh`, umgerechnet mit `ofd-pipeline terrain`, geprüft mit `cargo run --release -p ofd-pipeline --example terrain_check`.

| Punkt | Wert |
| --- | --- |
| Quelle | Copernicus DEM GLO-30 (Oberflächenmodell, Höhen über dem Geoid EGM2008), öffentlicher Speicher bei AWS |
| Geladen | 94 Kacheln von 47° bis 56° Nord und 5° bis 16° Ost, 2,97 GB; jede Datei gegen die Größe beim Anbieter geprüft |
| Nur Meer, ohne Kachel | 5 Gradfelder in der Nordsee |
| Umrechnung | 61 Sekunden |
| Ergebnis | `gelaende.ofdterr`, 95 MB, Zellen von 3 Bogensekunden, je Zelle die höchste Höhe der Quelle |
| Höhenbereich | −286 m (vermutlich ein Tagebau, nicht nachgesehen) bis 3675 m (in den Alpen südöstlich von Deutschland) |
| Abfrage | 1369 verstreute Punkte in 0,46 s, im Mittel 0,33 ms je Punkt |

### Vergleich mit bekannten Höhen

| Gipfel | Geländedatei | veröffentlicht | Unterschied |
| --- | --- | --- | --- |
| Brocken | 1142 m | 1141 m | +1 m |
| Feldberg im Schwarzwald | 1495 m | 1493 m | +2 m |
| Kahler Asten | 846 m | 842 m | +4 m |
| Wasserkuppe | 955 m | 950 m | +5 m |
| Großer Arber | 1451 m | 1456 m | −5 m |
| Fichtelberg | 1221 m | 1215 m | +6 m |
| Zugspitze | 2950 m | 2962 m | −12 m |
| Watzmann | 2659 m | 2713 m | −54 m |
| Großglockner (Österreich) | 3658 m | 3798 m | −140 m |

Verglichen ist jeweils die höchste Zelle im Umkreis von rund 500 m um die ungefähre Lage des Gipfels.

**Schroffe Gipfel sind in der Quelle zu niedrig.** Die Rohwerte von Copernicus zeigen am Großglockner höchstens 3657 m; die Umrechnung hat daran nichts geändert. Runde Mittelgebirgsgipfel stimmen auf wenige Meter, scharfe Grate und Spitzen in den Alpen nicht. Die Zusage „eher zu hoch als zu niedrig“ gilt für die Umrechnung auf das gröbere Raster, nicht für Fehler der Quelle. Für Warnungen vor Gelände (M7) heißt das: Im Hochgebirge braucht es einen Sicherheitszuschlag oder eine zweite Quelle.

Gegen die Platzhöhen der 1369 Flugplätze aus dem openAIP-Export liegt die Geländedatei in der Mitte 3 m höher; neun von zehn Plätzen liegen zwischen −6 m und +15 m. Das passt zu einem Oberflächenmodell, das je Zelle den höchsten Wert nimmt. Die großen Ausreißer sind keine Fehler des Geländes:

- Hubschrauberlandeplätze auf Plattformen in der Nordsee (bis −62 m): Das Deck liegt über dem Meer.
- Mehrere Hubschrauberlandeplätze stehen bei openAIP mit einer Platzhöhe von 35 m, die offensichtlich ein Platzhalter ist, z.B. Saarbrücken (Gelände 302 m).

Ein Abgleich von Platzhöhe und Gelände wäre eine sinnvolle weitere Datenprüfung.

### Lizenz

GLO-30 Public, frei nutzbar mit dem Pflichtvermerk: „© DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved“. Der Vermerk gehört in den Credits-Bildschirm (APP-001).

## Pakete

Karte und Gelände lokal mit `ofd-pipeline seal` und einem Wegwerfschlüssel signiert und wieder geöffnet: die Basiskarte (3,1 GB) in 2,4 Sekunden einschließlich Gegenprüfung. Navigationsdaten, Karte und Gelände sind getrennte Pakete.

Am 29.11.2026 mit dem echten Schlüssel gebaut und auf GitHub veröffentlicht (Festlegungen in [decisions/0004](decisions/0004-pakete-schluessel-und-ablage.md)):

| Release | Inhalt | Größe |
| --- | --- | --- |
| `navdata-de-2026-11-28.1` | `navdata.sqlite` aus dem openAIP-Export vom 28.11.2026 | 4,4 MB |
| `luftfahrtlayer-de-2026-11-28.1` | `luftfahrt.pmtiles`, gebaut aus diesem Navigationsdatenpaket | 12,5 MB |
| `gelaende-de-2026-11-29.1` | `gelaende.ofdterr` | 95 MB |
| `karte-de-2026-11-28.1` | `germany.pmtiles` in drei Teilen mit Teileliste | 3,1 GB |

Teilen der Basiskarte in drei Teile: 2,2 Sekunden. Navigationsdaten, Luftfahrtlayer und Gelände wurden nach dem Hochladen in einen leeren Ordner geladen und mit `verify_package` gegen den Schlüssel der App geprüft: alle drei angenommen. Ein Paket mit dem früheren Wegwerfschlüssel lehnt dieselbe Prüfung ab.

## Offen

Nichts mehr für M3. Mit der Karte in der App (M5, MAP-006) kommen:

- Geländeschummerung als Kacheln; das Höhenmodell dafür liegt vor.
- Schriften für Beschriftungen und das Style-JSON; ohne beides zeigt MapLibre die Kacheln nicht als fertige Karte.
- Sichtprüfung auf dem iPad.
