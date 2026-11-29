# Karte M5: Protokoll

Stand: 29.11.2026

Nachweis für das, was sich bei M5 nur am Bildschirm zeigt: MAP-001 bis MAP-007 in [parity.md](parity.md). Geprüft im Simulator (iPad Pro 11 Zoll, iOS 27.0) auf einem Mac mit Apple Silicon, Debug-Build, mit den veröffentlichten Paketen für DE. Die ersten Ergebnisse vom iPad stehen weiter unten.

## Pakete laden (MAP-007)

Die App wurde frisch installiert, ohne Daten. Sie hat die Liste der Releases von GitHub geholt und alle fünf veröffentlichten Pakete geladen, geprüft und eingerichtet. Geprüft wird mit dem echten Schlüssel der Pipeline, dessen öffentlicher Teil in der App steht.

| Paket | Größe | Ergebnis |
| --- | --- | --- |
| `navdata-de-2026-11-28.1` | 4,4 MB | geladen, geprüft, eingerichtet; „Was ist hier“ antwortet danach |
| `luftfahrtlayer-de-2026-11-28.1` | 12,5 MB | geladen, geprüft, eingerichtet; die Karte zeigt sofort Lufträume und Flugplätze |
| `gelaende-de-2026-11-29.1` | 95 MB | geladen, geprüft, eingerichtet |
| `karte-de-2026-11-28.1` | 3,14 GB in drei Teilen | Teile geladen, zusammengesetzt, geprüft, eingerichtet; rund zweieinhalb Minuten |
| `schummerung-de-2026-11-29.1` | 107 MB | am 29.11.2026 veröffentlicht, wieder geladen und mit `verify_package` geprüft; danach von der App geladen und eingerichtet |

Nach dem Einrichten lag im Arbeitsordner nichts mehr, und in der Ablage der App lagen je Paket nur Manifest, Signatur und die Datendatei. Die Fälle, die sich im Simulator nicht ohne Weiteres herbeiführen lassen (abgebrochener Download, beschädigtes Teil, fremde Signatur, falsches Paket), decken die Tests in `crates/ofd-core/tests/install.rs` ab.

![Bildschirm „Daten“ mit den Paketen auf der Ablage](img/m5-daten.jpg)

## Karte (MAP-001, MAP-006)

Die Karte entsteht aus drei PMTiles-Dateien aus den Paketen und dem Stil aus `ofd_core::mapstyle`. Der Stil enthält keine Adresse im Netz.

![Tagkarte bei Schönhagen mit simuliertem Flug](img/m5-tag.jpg)

![Nachtkarte, dieselbe Stelle](img/m5-nacht.jpg)

![Geländeschummerung bei Garmisch, Norden oben](img/m5-gelaende.jpg)

Zu sehen ist:

- Basiskarte: Wald, bebaute Flächen, Gewässer, Autobahnen, Straßen, Bahn, Grenzen, aus der Nähe Pisten und Rollwege; Ortsnamen, Gewässernamen und je Kachel der markanteste Gipfel mit Höhe in Fuß.
- Luftfahrtlayer: Kontrollzonen rot gestrichelt mit Fläche, Klasse C grün, Klasse D blau, RMZ blau gestrichelt, TMZ dunkel gestrichelt-gepunktet, Beschränkungsgebiete gedämpft rot, FIR-Grenzen lang gestrichelt, jeweils mit Name, Ober- und Untergrenze entlang der Grenze; Flugplätze mit der Richtung der längsten Piste, Name, Kennung und Platzhöhe; Hubschrauberlandeplätze, Funkfeuer mit Kennung und Frequenz, Meldepunkte, Hindernisse.
- Geländeschummerung aus Copernicus DEM, im Flachland kaum sichtbar, im Gebirge deutlich.
- Beschriftung in Noto Sans aus dem Bündel der App. Bei gedrehter Karte stehen die Namen an Punkten waagerecht.

Was auffällt:

- An den Rändern mancher Höhenkacheln zeigt die Schummerung im Gebirge eine feine Linie. Das ist ein Schönheitsfehler, kein falsches Gelände.
- Namen und Höhen von Hubschrauberlandeplätzen an Krankenhäusern nehmen in Städten viel Platz ein.
- Farben, Strichstärken, Schriftgrößen und Zoomstufen sind eine erste Setzung. Kein Mensch hat die Darstellung gegen die ICAO-Karte gehalten.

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

## Auf dem iPad Air 4 (29.11.2026)

Release-Build, persönliches Signier-Team, installiert mit `devicectl`. Rene hat die App geöffnet, die Ortung erlaubt und „Alle fehlenden laden“ angetippt.

![Die Karte auf dem iPad Air 4, drinnen ohne Satellitenempfang](img/m5-ipad-air4.jpg)

- **Pakete:** Alle fünf Pakete kamen über das WLAN vom iPad selbst von GitHub, die Basiskarte in drei Teilen. Zusammensetzen und Prüfen liefen auf dem Gerät durch; danach lagen in der Ablage der App fünf Ordner mit je Manifest, Signatur und Datendatei, der Arbeitsordner war leer.
- **Fehler in der Anzeige, gefunden von Rene:** Der Fortschrittsbalken war sofort voll, und die Zahl lief bei der Basiskarte über die Paketgröße hinaus („4,28 GB von 3,14 GB“). Geladen wurde richtig, gezählt falsch. Behoben: Der Kern zählt jetzt, was vollständig im Arbeitsordner liegt (`install::staged_bytes`, mit Test), und „Alle fehlenden laden“ ist gesperrt, solange etwas lädt.
- **Karte:** Tagkarte mit Beschriftung, Lufträumen, Flugplätzen und Schummerung steht, Schieben und Zoomen gehen.
- **Position drinnen und auf dem überdachten Balkon:** Mitgelesen mit `-ofdLogFixes YES`: Der Empfänger lieferte genau alle 15 Sekunden einen Fix, auf 7 bis 10 m genau, ohne Geschwindigkeit und ohne Kurs. Das ist Ortung über WLAN, kein Satellitenfix. Weil die App einen Fix 1,8 Sekunden gelten lässt, blitzte die Position kurz auf und war wieder weg. Ein Fehler im Code ist das nicht, aber so ist die Karte am Boden kaum zu gebrauchen. Deshalb neu: Solange die Position verloren ist, steht fünf Minuten lang ein grauer Ring an der letzten bekannten Stelle, und der Hinweis nennt das Alter des letzten Fixes („Keine Position · letzter Fix vor 11 s“). Das Flugzeugsymbol bleibt weg.
- **Bildschirm:** Das iPad sperrte sich auf dem Balkon von selbst. Die App hält den Bildschirm jetzt wach.
- **Blauer Punkt statt Flugzeug:** Ohne verlässlichen Kurs (im Stand, unter 5 kt) zeigt die Karte einen Punkt; die Pfeilspitze erscheint erst in Bewegung.
- **Mit Satellitenempfang (Meldung von Rene, 29.11.2026):** Mit ausgeschaltetem WLAN stand das iPad auf dem überdachten Balkon, und die Karte zeigte die Position dauerhaft und an der richtigen Stelle. Die Karte selbst war dabei ohne WLAN vollständig. Mitgelesen habe ich das nicht, weil das iPad ohne WLAN nicht mit dem Mac verbunden war.
- **Nicht geklärt:** Mit WLAN lieferte das iPad an derselben Stelle nur die Ortung über WLAN, alle 15 Sekunden. Ein Vergleich mit der Ortungsart „Navigation“ statt „Luftfahrt“ (`-ofdActivity navigation`) brachte in der Wohnung dasselbe Bild (Fixe alle 5 bis 15 Sekunden, ohne Geschwindigkeit); an der Einstellung der App liegt es also nicht. Im Flug gibt es kein bekanntes WLAN. Mit einem Verkehrsempfänger, der ein eigenes WLAN aufspannt (Stratux, M8), ist das Verhalten neu zu prüfen; der liefert die Position dann allerdings selbst.

## Offen für die Abnahme von M5

1. Ausdrücklich im Flugmodus prüfen, dass die Karte vollständig bleibt (MAP-001); mit ausgeschaltetem WLAN ist das schon gesehen.
2. Die Pfeilspitze in Bewegung mit dem echten Empfänger sehen (im Auto oder im Flug); bisher nur in der Simulation.
3. Renes Wort zum grauen Ring an der letzten bekannten Position: Er ist eingebaut, weil die Karte ohne Satellitenempfang sonst leer bleibt; Rene kann ihn noch ablehnen.
4. Blick eines Menschen auf die Darstellung der Lufträume gegen die ICAO-Karte.
