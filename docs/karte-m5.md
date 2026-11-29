# Karte M5: Protokoll

Stand: 29.11.2026

Nachweis für das, was sich bei M5 nur am Bildschirm zeigt: MAP-001 bis MAP-007 in [parity.md](parity.md). Geprüft im Simulator (iPad Pro 11 Zoll, iOS 27.0) auf einem Mac mit Apple Silicon, Debug-Build, mit den veröffentlichten Paketen für DE. **Die Probe auf dem iPad steht noch aus.**

## Pakete laden (MAP-007)

Die App wurde frisch installiert, ohne Daten. Sie hat die Liste der Releases von GitHub geholt und alle vier veröffentlichten Pakete geladen, geprüft und eingerichtet. Geprüft wird mit dem echten Schlüssel der Pipeline, dessen öffentlicher Teil in der App steht.

| Paket | Größe | Ergebnis |
| --- | --- | --- |
| `navdata-de-2026-11-28.1` | 4,4 MB | geladen, geprüft, eingerichtet; „Was ist hier“ antwortet danach |
| `luftfahrtlayer-de-2026-11-28.1` | 12,5 MB | geladen, geprüft, eingerichtet; die Karte zeigt sofort Lufträume und Flugplätze |
| `gelaende-de-2026-11-29.1` | 95 MB | geladen, geprüft, eingerichtet |
| `karte-de-2026-11-28.1` | 3,14 GB in drei Teilen | Teile geladen, zusammengesetzt, geprüft, eingerichtet; rund zweieinhalb Minuten |

Nach dem Einrichten lag im Arbeitsordner nichts mehr, und in der Ablage der App lagen je Paket nur Manifest, Signatur und die Datendatei. Die Fälle, die sich im Simulator nicht ohne Weiteres herbeiführen lassen (abgebrochener Download, beschädigtes Teil, fremde Signatur, falsches Paket), decken die Tests in `crates/ofd-core/tests/install.rs` ab.

## Karte (MAP-001, MAP-006)

Die Karte entsteht aus drei PMTiles-Dateien aus den Paketen und dem Stil aus `ofd_core::mapstyle`. Der Stil enthält keine Adresse im Netz.

![Tagkarte bei Schönhagen mit simuliertem Flug](img/m5-tag.jpg)

![Nachtkarte, dieselbe Stelle](img/m5-nacht.jpg)

![Geländeschummerung bei Garmisch, Norden oben](img/m5-gelaende.jpg)

Zu sehen ist:

- Basiskarte: Wald, bebaute Flächen, Gewässer, Autobahnen, Straßen, Bahn, Grenzen, aus der Nähe Pisten und Rollwege.
- Luftfahrtlayer: Kontrollzonen rot gestrichelt mit Fläche, Klasse C grün, Klasse D blau, RMZ blau gestrichelt, TMZ dunkel gestrichelt-gepunktet, Beschränkungsgebiete gedämpft rot, FIR-Grenzen lang gestrichelt; Flugplätze mit der Richtung der längsten Piste, Hubschrauberlandeplätze, Funkfeuer, Meldepunkte, Hindernisse.
- Geländeschummerung aus Copernicus DEM, im Flachland kaum sichtbar, im Gebirge deutlich.

Was fehlt oder auffällt:

- **Beschriftung:** Die Karte hat noch keine Namen, Kennungen und Höhen. Dafür fehlen die Schriften in der App.
- An den Rändern mancher Höhenkacheln zeigt die Schummerung im Gebirge eine feine Linie. Das ist ein Schönheitsfehler, kein falsches Gelände.
- Das Paket mit den Höhenkacheln (`schummerung-de-2026-11-29.1`, 107 MB) ist gebaut und signiert, aber noch nicht veröffentlicht. Für die Bilder lag es von Hand im Simulator.
- Farben, Strichstärken und Zoomstufen sind eine erste Setzung. Kein Mensch hat die Darstellung gegen die ICAO-Karte gehalten.

## Eigene Position (MAP-002, MAP-004)

- **Simulation:** Kreisflug um Schönhagen mit 100 kt. Die Datenleiste zeigt Geschwindigkeit, missweisenden Kurs und Höhe und die Marke „SIMULATION“. Bei „Kurs oben“ dreht sich die Karte mit, das Flugzeug sitzt im unteren Drittel und zeigt nach oben; bei „Nord oben“ bleibt die Karte stehen, und das Flugzeug zeigt in Flugrichtung. Umgeschaltet wird mit einem Tipp.
- **Empfänger:** Mit einer Strecke, die der Simulator dem Empfänger vorgibt (`simctl location start`, ein Fix je Sekunde), folgt die Karte der Position; die Höhe bleibt leer, weil der Simulator keine nennt.
- **Verlust:** 2,2 Sekunden nach dem Abschalten der Position (`simctl location clear`) war das Flugzeugsymbol weg, die Datenleiste leer und der Hinweis „Keine Position“ da. Die Karte blieb ausgerichtet stehen.
- Eine feste Position liefert der Simulator nur einmal; danach meldet die App nach 1,8 Sekunden „Keine Position“. Auf dem iPad liefert der Empfänger auch im Stand einen Fix je Sekunde. Das ist dort zu prüfen.

## Was ist hier (MAP-003)

![Auskunft zum Flugplatz Schönhagen](img/m5-was-ist-hier.jpg)

Ein Tipp auf den Flugplatz Schönhagen nennt Entfernung, Peilung (missweisend und rechtweisend) und Flugzeit von der eigenen Position, den Flugplatz mit Kennung und Platzhöhe und sechs Lufträume mit Grenzen: RMZ EDAZ, zweimal Klasse E, die TMA Berlin der Klasse C und, als großräumig abgesetzt, FIS Langen und die FIR. Das sind dieselben sechs, die eine eigene Rechnung über die rohen Ecken des openAIP-Exports für diesen Ort findet. Jeder Eintrag nennt Quelle und Datenstand.

## Datenstand (MAP-005)

Unten links steht dauerhaft: „Luftfahrtdaten: openAIP, Stand 28.11.2026 (1 Tag alt)“, darunter die Namensnennungen „openAIP · © OpenStreetMap-Mitwirkende · © OpenMapTiles · Copernicus DEM GLO-30“ und „Entwicklungsstand. Nicht für die Navigation.“ Ohne Pakete steht dort „Keine Luftfahrtdaten geladen“, und jedes fehlende Paket erscheint als Hinweis oben auf der Karte. Der Bildschirm „Daten“ nennt je Paket Quelle, Datenstand, Lizenz und den vollen Wortlaut der Namensnennung.

## Offen für die Abnahme von M5

1. Schriften in die App legen; danach Bilder und MAP-002 und MAP-006 neu ansehen.
2. Paket der Geländeschummerung veröffentlichen.
3. App aufs iPad bringen: Probe im Flugmodus (MAP-001), Empfänger im Stand und in Bewegung (MAP-004), Bedienung mit dem Daumen.
4. Blick eines Menschen auf die Darstellung der Lufträume gegen die ICAO-Karte.
