# Funktionsparität und Nachweise

Jede Funktion des MVP steht hier mit einem prüfbaren Akzeptanzkriterium und einer Test-ID. Eine Zeile ist erst **erledigt**, wenn ein Test mit genau dieser ID existiert und in `cargo xtask ci` grün ist; der grüne Test ist der Nachweis, nicht die Behauptung.

## Regeln

- **Test-ID:** `BEREICH-NNN`, z.B. `UNITS-001`. Die ID steht im Namen oder im Doku-Kommentar des Tests, damit `grep -r UNITS-001` ihn findet.
- **Status:** `offen`, `in Arbeit`, `erledigt`. Eine Zeile wird nie ohne grünen Test auf `erledigt` gesetzt.
- **Fixture-geprüft** (Spalte „Mensch“): `ja` heißt, die zugrunde liegenden Fixtures hat ein Mensch gegen die ICAO-Karte geprüft. Agenten setzen diese Spalte nie selbst.
- Neue Funktion: zuerst Zeile anlegen, dann Test schreiben, dann implementieren.
- Tests auf dem iPad (UI, Golden-Screenshots, Testflüge) bekommen ebenfalls eine ID; der Nachweis ist dann ein Testprotokoll oder ein XCTest.

## M0 Fundament

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| INFRA-001 | Schichtenprüfung | `cargo xtask layers` schlägt fehl, wenn eine Crate eine nicht erlaubte interne Crate nutzt oder nicht in `LAYERS` steht | erledigt | – |
| INFRA-002 | Lizenztrennung | Bibliotheks-Crates (MIT/Apache-2.0) dürfen keine MPL-Crate nutzen; das `license`-Feld jeder Crate passt zu `LAYERS` | erledigt | – |
| INFRA-003 | CI-Gate | `cargo xtask ci` läuft in GitHub Actions bei jedem Push auf `main` und jedem Pull Request | erledigt | – |

## M1 Spike

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| SPIKE-001 | Overlay aus Rust | `frameAt` plus Overlay-Update p95 unter 8 ms bei 20 Hz auf dem iPad, Tick-Rate innerhalb 5 % | erledigt (Nachweis: Messprotokoll iPad Air 4 in spike-m1.md) | – |
| SPIKE-002 | Lokale PMTiles | MapLibre Native zeigt `spike.pmtiles` aus dem App-Bundle ohne Netz | erledigt (Nachweis: Messprotokoll iPad Air 4 in spike-m1.md) | – |

## M2 Einheiten und Geometrie

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| UNITS-001 | Höhe mit Bezug | AMSL, AGL und FL sind getrennte Typen; Addition verschiedener Bezüge kompiliert nicht | erledigt | – |
| UNITS-002 | Flugfläche umrechnen | FL ↔ AMSL nur mit explizitem QNH; FL065 bei QNH 1013,25 hPa ergibt 6500 ft AMSL | erledigt | – |
| UNITS-003 | Kurs mit Bezug | Rechtweisend und missweisend sind getrennte Typen; Umrechnung nur mit Missweisung | erledigt | – |
| UNITS-004 | Distanz und Geschwindigkeit | NM, km, kt, km/h mit verlustfreier Umrechnung innerhalb 1e-9 relativ | erledigt | – |
| GEO-001 | Großkreisdistanz und Peilung | Ergebnis stimmt mit GeographicLib auf 1 m bzw. 0,01° überein | erledigt | – |
| GEO-002 | Missweisung | WMM-Wert für Deutschland weicht höchstens 0,1° vom NOAA-Rechner ab | erledigt | – |
| GEO-003 | Punkt in Luftraum | Lateral und vertikal korrekt, inklusive Kreisbögen und Grenzen „GND“ und „FL“ | erledigt | – |
| GEO-004 | Schnitt Route–Luftraum | 20 geprüfte Fixture-Fälle liefern Eintritts- und Austrittspunkte auf 50 m genau | in Arbeit: Test grün mit 20 Fällen aus echten Lufträumen und Flugplätzen in DE (größte Abweichung unter 0,5 m) und 20 erfundenen Fällen mit Kreisbögen (2,1 m). Offen ist nur die Prüfung der 20 echten Fälle gegen die ICAO-Karte durch einen Menschen | nein |
| GEO-005 | Vertikalprofil entlang Track | Lufträume und Gelände entlang einer Route mit korrekten Unter- und Obergrenzen | erledigt (erfundene Lufträume und erfundenes Gelände) | nein |

Wo die Nachweise stehen: `crates/ofd-units/tests/units.rs`, `crates/ofd-geo/tests/` und `fixtures/geo/` (Herkunft jeder Datei in `fixtures/README.md`). Die Festlegungen hinter GEO-003 bis GEO-005 stehen in [decisions/0002-luftraumgeometrie.md](decisions/0002-luftraumgeometrie.md).

## M3 Datenpipeline Deutschland

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| NAV-001 | openAIP-Import | Lufträume, Flugplätze, Navaids und Hindernisse für DE ins gemeinsame Modell, mit Quelle und Gültigkeit | erledigt (Test mit dem echten Export für DE vom 28.11.2026: 764 Lufträume, 1369 Flugplätze, 86 Navaids, 29 834 Hindernisse, 336 Meldepunkte, kein Mangel) | – |
| NAV-002 | open-flightmaps-Import | Meldepunkte aus dem OFMX-Export ins gemeinsame Modell, mit Quelle, Kennung und Datenstand; was sich nicht sicher abbilden lässt, steht im Bericht | erledigt (Test mit den 376 echten Meldepunkten für DE, AIRAC 2612, kein Mangel). Platzrunden enthält der Export für DE nicht; das Kriterium nannte sie bis zum 29.11.2026 mit, die Frage nach ihrer Quelle steht jetzt bei APT-001 | – |
| NAV-003 | Quellenkonflikte | Widersprüche zwischen Quellen landen im Protokoll und werden nicht stillschweigend aufgelöst | erledigt (mit erfundenen Beständen und mit den echten Meldepunkten von openAIP und open flightmaps: 246 Einträge; `ofd-pipeline compare` schreibt das Protokoll) | – |
| NAV-004 | Datenprüfungen | Offene Polygone, unplausible Höhen und Duplikate stoppen die Veröffentlichung | erledigt | – |
| NAV-005 | Räumliche Abfrage | „Was ist hier“ über R*Tree liefert alle Lufträume an einem Punkt in unter 5 ms | erledigt (Tests mit 1000 erfundenen und mit den 764 echten Lufträumen für DE; gemessen im Mittel 0,07 ms) | – |
| NAV-006 | Signiertes Paket | Manifest mit Version, Quellen, Datenstand und Prüfsummen; ungültige Signatur wird abgelehnt | erledigt (der öffentliche Schlüssel der Pipeline steht in `ofd_core::packages`; ein fremd signiertes Paket lehnt die App ab) | – |
| NAV-007 | Paketbau | Aus Exportdateien entsteht ein signiertes Paket nur, wenn kein Mangel blockiert; der Mängelbericht liegt in jedem Fall vor; ein vorhandenes Paket wird nie überschrieben | erledigt (Test mit erfundenen Exportdateien; lokal auch mit dem echten Export für DE gebaut und geöffnet) | – |
| NAV-008 | Luftfahrtlayer | Jedes Objekt einer Datenbank steht mit Kennung, Quelle und Datenstand in den Layer-Dateien für den Kachelbau; Luftraumflächen sind geschlossen und folgen der gerechneten Grenze | erledigt (lokal aus den echten Daten für DE Kacheln gebaut: alle 32 389 Objekte bei Zoom 12 vorhanden) | – |
| NAV-009 | Basiskarte | Ein Skript baut aus dem OpenStreetMap-Auszug für DE eine PMTiles-Datei mit Zoom 0 bis 14; Quellen und Pflicht zur Namensnennung sind festgehalten | erledigt (Nachweis: Bauprotokoll vom 29.11.2026 in karte-m3.md) | – |
| NAV-010 | Geländehöhe | Die Geländedatei liefert an jedem Punkt ihrer Abdeckung die höchste Höhe der Quelle in der Rasterzelle, außerhalb keine Angabe; Quelle und Datenstand sind abrufbar; das Vertikalprofil rechnet damit | erledigt (lokal für DE aus Copernicus DEM gerechnet und gegen Gipfel und Platzhöhen verglichen, siehe karte-m3.md) | – |
| NAV-011 | Pakete für Karte und Gelände | Beliebige Dateien werden mit mehreren Quellen zu einem signierten Paket; Karte, Gelände und Navigationsdaten sind getrennte Pakete | erledigt (die vier Pakete für DE vom 29.11.2026 sind mit dem echten Schlüssel signiert, auf GitHub veröffentlicht, wieder geladen und geprüft) | – |
| NAV-012 | Große Dateien in Teilen | Eine Datei über der Grenze der Ablage wird in Teile mit Liste geschnitten und Byte für Byte wieder zusammengesetzt; ein beschädigtes, fehlendes oder vertauschtes Teil wird benannt und es bleibt keine falsche Datei liegen; die zusammengesetzte Datei besteht die Paketprüfung | erledigt (Basiskarte für DE, 3,1 GB, in drei Teilen veröffentlicht) | – |

Wo die Nachweise stehen: `crates/ofd-navdata/tests/` und `pipeline/tests/`. Die Meldepunkte von open flightmaps für DE liegen als Testdaten in `fixtures/ofm/` (Nutzung unter einer Annahme, siehe [decisions/0005-open-flightmaps.md](decisions/0005-open-flightmaps.md)). Die Beispieldaten in `crates/ofd-navdata/tests/data/` sind erfunden und haben nur die Form der openAIP-Schnittstelle; sie enthalten absichtlich kaputte Datensätze. Der echte Export für DE vom 28.11.2026 liegt als Testdaten in `fixtures/openaip/` (CC BY-NC 4.0, Nutzung geklärt in [decisions/0003-openaip-nutzung.md](decisions/0003-openaip-nutzung.md)). Einen neueren Export prüft `cargo run --release -p ofd-navdata --example openaip_check`.

## M4 Headless-Planer

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| CLI-001 | Route planen | `ofd` plant eine Route durch DE und listet alle durchflogenen Lufträume mit Grenzen | erledigt: Für sieben Routen durch DE nennt der Planer genau die 249 Lufträume, die eine unabhängige Rechnung über alle 764 Lufträume findet, mit Klasse, Unter- und Obergrenze; Ein- und Austritt stimmen auf 0,12 m (gefordert 50 m). Aufgeführt wird jeder Luftraum, dessen seitliche Grenze die Route kreuzt, unabhängig von der Flughöhe. Die Prüfung durch einen Menschen läuft über die 20 Fälle von GEO-004, die der Planer ebenfalls findet | nein |
| CLI-002 | Commands | Jede Aktion des CLI läuft über einen Command in `ofd-core`, nicht über eigene Logik | erledigt: `plan` und `data` bauen nur die Commands `route.plan` und `data.describe` und geben deren Ergebnis aus. Ausnahme ist `spike-bench`, das Messwerkzeug aus M1 | – |
| CLI-003 | Wegpunkte angeben | Ein Wegpunkt ist eine ICAO-Ortskennung oder Breite,Länge; unbekannte, mehrdeutige oder unlesbare Angaben und unbrauchbare Routen sind Fehler in Klartext, geraten wird nicht | erledigt | – |
| CLI-004 | Datenstand in jedem Ergebnis | Jedes Ergebnis nennt Paket, Quellen, Datenstand, Lizenz und Namensnennung; jeder Luftraum und Flugplatz darin trägt seine Herkunft | erledigt | – |
| CLI-005 | Bezeichnungen | Jede Art und jede Klasse von Luftraum hat eine eigene Kurzbezeichnung, die CLI und App gemeinsam benutzen | erledigt | – |
| FLT-004 | Route und Legs | Eine Route aus Wegpunkten liefert je Leg Länge und rechtweisenden Anfangskurs, gegen GeographicLib auf 1 mm und 0,0001°; weniger als zwei Wegpunkte oder zwei gleiche hintereinander werden abgelehnt | erledigt | – |
| NAV-013 | Lufträume entlang der Route | Die Abfrage über den Index liefert genau die Lufträume, die der direkte Schnitt der Route mit jedem einzelnen Luftraum findet, auch bei langen Legs | erledigt (acht Routen gegen alle 764 echten Lufträume für DE) | – |
| NAV-014 | Flugplatz nach Kennung | Ein Flugplatz wird über seine ICAO-Ortskennung gefunden, unabhängig von Groß- und Kleinschreibung; mehrere Treffer werden alle geliefert | erledigt (im Export für DE ist keine Kennung doppelt) | – |

Wo die Nachweise stehen: `crates/ofd-core/tests/plan.rs`, `crates/ofd-cli/tests/cli.rs`, `crates/ofd-flight/src/route.rs` und `crates/ofd-navdata/tests/openaip_real.rs`. Die Erwartungen für CLI-001 liegen in `fixtures/cli/route-plan-de.json` und stammen aus `tools/geo-fixtures/route_plan_de.py`, das auf dem Ellipsoid mit GeographicLib rechnet und jeden Luftraum einzeln prüft.

## M5 bis M6 Moving Map, Planen und Navlog

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| MAP-001 | Offline-Karte | Karte aus lokalen PMTiles ohne Netzverbindung | erledigt: Der Kartenstil liest nur lokale Dateien (Test grün). Auf dem iPad Air 4 blieb die Karte im Flugmodus vollständig (Rene, 29.11.2026) | – |
| MAP-002 | Track-up und North-up | Umschalten mit einem Tipp, Beschriftungen bleiben lesbar | erledigt: Umschalten als Command mit Tests; kein Text des Stils dreht sich mit der Karte (Test grün). Im Simulator geprüft: Ein Tipp schaltet um, und bei Kurs oben stehen Ortsnamen, Flugplatznamen und Höhen waagerecht (Bild in karte-m5.md) | – |
| MAP-003 | Was ist hier | Tipp auf die Karte zeigt Lufträume mit Grenzen, Flugplatz, Distanz, Peilung, Zeit | erledigt: Am Flughafen Berlin Brandenburg nennt die Auskunft genau die sechs Lufträume, die eine eigene Rechnung über die rohen Daten findet, mit Art, Klasse und Grenzen; Entfernung und Peilung von Schönhagen stimmen mit GeographicLib auf 1 m und 0,001°. Dazu Geländehöhe und zu jedem Eintrag die Herkunft. Im Simulator geprüft | nein |
| MAP-004 | Positionsverlust | Flugzeugsymbol verschwindet und Banner erscheint innerhalb von 2 s | erledigt: Der Kern lässt einen Fix 1,8 s gelten, die App fragt zehnmal je Sekunde; der Hinweis steht damit spätestens 1,9 s nach dem letzten Fix. Tests im Kern und durch die Brücke; im Simulator stand der Hinweis 2,2 s nach dem Abschalten der Position. Seit dem 29.11.2026 bleibt dabei fünf Minuten lang ein grauer Ring an der letzten bekannten Stelle, und der Hinweis nennt das Alter des letzten Fixes. Auf dem iPad Air 4 gesehen: ohne Satellitenempfang (ein Fix über WLAN alle 15 s) Hinweis und Ring, mit Satellitenempfang bei ausgeschaltetem WLAN dauerhaft die richtige Position (Rene, 29.11.2026) | – |
| MAP-005 | Datenalter sichtbar | Datenstand und Quelle sind auf der Karte immer sichtbar | erledigt: Jeder Stand der Anzeige trägt Quelle, Datenstand und Alter der Luftfahrtdaten und die Namensnennungen aller Pakete; fehlende, veraltete, abgelehnte und nicht zueinander passende Pakete stehen als Hinweis auf der Karte | – |
| MAP-006 | Kartenstil | Basiskarte, Luftfahrtlayer und Geländeschummerung erscheinen mit lokalen Schriften und einem Style-JSON als fertige, beschriftete Karte ohne Netzverbindung | erledigt im Simulator: Stil für Tag und Nacht mit Tests, Schriften (Noto Sans) im Bündel der App, Höhenkacheln der Schummerung als fünftes Paket veröffentlicht und von der App geladen; Bilder in karte-m5.md. Offen bleibt die Probe ohne Netz auf dem iPad (MAP-001), und kein Mensch hat die Darstellung gegen die ICAO-Karte gehalten | nein |
| MAP-007 | Pakete laden | Die App lädt ein Paket von der Ablage, setzt geteilte Dateien zusammen, prüft Signatur und Prüfsummen und benutzt es erst danach; ein abgebrochener Download hinterlässt kein halbes Paket | erledigt: Tests für jeden Schritt samt Abbruch, beschädigtem Teil, fremder Signatur und falschem Paket. Im Simulator hat die App die fünf veröffentlichten Pakete von GitHub geladen (3,36 GB), die Basiskarte aus drei Teilen zusammengesetzt und alle mit dem echten Schlüssel geprüft (Protokoll in karte-m5.md) | – |
| MAP-008 | iOS-Build in der CI | Ein Job auf macOS baut die App für den Simulator, aber nur, wenn sich App, `ofd-ffi` oder `ofd-core` ändern, damit andere Durchläufe schnell bleiben | erledigt: Der Job in `.github/workflows/ios.yml` ist am 29.11.2026 mit Pull Request 11 auf GitHub grün gelaufen, in dreieinhalb Minuten. Er startet nur über GitHubs Pfadfilter für `apps/ios`, `crates/ofd-ffi`, `crates/ofd-core` und `xtask/src/ios.rs`; der erste Pull Request danach, der davon nichts berührt (nur Doku), hat ihn nicht ausgelöst | – |
| FLT-001 | Navlog | Kurs, Zeit und Kraftstoff je Leg mit Wind, gegen Handrechnung auf 1° und 1 min | erledigt: Sieben Routen zwischen Flugplätzen in DE mit zehn Legs stimmen mit der unabhängigen Rechnung in `fixtures/flight/navlog-de.json` auf unter 0,01° und 0,1 s überein; dazu Fälle, die sich im Kopf nachrechnen lassen. Wind, gegen den sich der Kurs nicht halten lässt, ergibt den Grund statt Zahlen. Ein Wind und eine Geschwindigkeit für die ganze Route; Steig- und Sinkflug kommen mit M9 | – |
| FLT-002 | Direct-To und Nearest | Großer Button, Direct-To zum nächsten Flugplatz in höchstens zwei Tipps | erledigt: `airports.nearest` nennt genau die Plätze, die eine einfache Rechnung über alle Plätze findet; `route.direct-to` führt von der eigenen Position zum Ziel, und die geplante Route bleibt dahinter erhalten. Im Simulator geprüft: Schaltfläche „Nearest“ mit 22 mm, dann eine Zeile, zwei Tipps (Bild in planen-m6.md). Auf dem iPad Air 4 geprüft (Rene, 29.11.2026) | – |
| FLT-005 | Führung zum nächsten Wegpunkt | Im Flug nennt die Anzeige den nächsten Wegpunkt mit Entfernung, Peilung und Flugzeit bei der aktuellen Geschwindigkeit; ist ein Wegpunkt querab passiert, gilt der nächste; ohne gültige Position gibt es keine Führung | erledigt: Tests im Kern und durch die Brücke; im Simulator steht der nächste Wegpunkt mit Entfernung, missweisender Peilung und Zeit in der Datenleiste | – |
| APT-001 | Flugplatzinfos | Pisten, Frequenzen, Höhe und Platzrunde, wo vorhanden | erledigt für Pisten, Frequenzen und Höhe: Für alle 501 Flugplätze mit Ortskennung liefert die Auskunft so viele Pisten und Frequenzen wie der rohe Export von openAIP und dieselbe Platzhöhe. Für Platzrunden gibt es weiter keine Quelle: Weder openAIP noch der Export von open flightmaps für DE enthält sie; die Auskunft sagt das ausdrücklich. Gegen das Luftfahrthandbuch hat die Angaben noch niemand gehalten | nein |
| PLN-001 | Suche | Flugplätze, Funkfeuer und Meldepunkte werden über Kennung oder Namen gefunden, ohne Rücksicht auf Groß- und Kleinschreibung und Umlaute; genaue Kennung zuerst, bei Gleichstand das Nähere; jeder Treffer trägt seine Herkunft, ein Meldepunkt seinen Flugplatz | erledigt (mit den 1369 Flugplätzen, 86 Funkfeuern und 336 Meldepunkten für DE) | – |
| PLN-002 | Route bearbeiten | Wegpunkte anhängen, einfügen, ersetzen, verschieben, entfernen, Route umkehren und leeren sind Commands; nach jedem Schritt stehen Legs, Lufträume und Navlog neu da; ein Ort auf der Karte wird zum benannten Punkt, wenn einer unter dem Finger liegt, sonst zur Koordinate | erledigt | – |
| PLN-003 | Route auf der Karte | Die Linie der Route folgt der gerechneten Verbindung auf 50 m, die Wegpunkte sind beschriftet; ein Tipp nahe der Linie oder eines Wegpunkts wird dem richtigen Leg oder Wegpunkt zugeordnet (Gummiband) | erledigt: Auf Sylt–Friedrichshafen–München weicht die Linie höchstens wenige Meter von der gerechneten Verbindung ab. Im Simulator geprüft: Ein Leg lange gedrückt und auf das Funkfeuer Klasdorf gezogen, KLF steht als Wegpunkt in der Route | – |
| PLN-004 | Route bleibt erhalten | Die Route lässt sich sichern und nach einem Neustart wiederherstellen; fehlt ein Punkt in neuen Daten oder liegt er woanders, wird das gemeldet und nicht stillschweigend ersetzt | erledigt: Tests mit geänderten Daten und über einen Wechsel des Navigationsdatenpakets; im Simulator steht die Route nach dem Neustart der App wieder da | – |
| NAV-015 | Meldepunkt mit Flugplatz | Ein Meldepunkt trägt die Flugplätze, zu denen die Quelle ihn zählt, durch Import, Datenbank und Paket; eine Datenbank im alten Schema bleibt lesbar | erledigt (alle 336 Meldepunkte für DE nennen einen Flugplatz, der im Bestand steht). Seit dem 29.11.2026 als Paket `navdata-de-2026-11-28.2` veröffentlicht | – |

Wo die Nachweise für M6 stehen: `crates/ofd-flight/src/navlog.rs` und `guidance.rs`, `crates/ofd-core/tests/planning.rs`, `crates/ofd-core/src/points.rs`, `crates/ofd-ffi/src/lib.rs`, `crates/ofd-cli/tests/cli.rs` und `crates/ofd-navdata/tests/store.rs`. Die Erwartungen für FLT-001 liegen in `fixtures/flight/navlog-de.json` und stammen aus `tools/flight-fixtures/navlog_reference.py`. Was sich nur am Bildschirm zeigt, steht mit Bildern in [planen-m6.md](planen-m6.md).

Wo die Nachweise für M5 stehen: `crates/ofd-flight/src/position.rs`, `crates/ofd-core/tests/moving_map.rs`, `mapstyle.rs` und `install.rs`, `crates/ofd-ffi/src/lib.rs`, `crates/ofd-navdata/tests/package.rs` und `parts.rs`, `pipeline/tests/relief.rs`. Was sich nur am Bildschirm zeigt, steht mit Bildern in [karte-m5.md](karte-m5.md). Die erwarteten Lufträume für MAP-003 stammen aus einer eigenen Rechnung über die rohen Ecken des openAIP-Exports; gegen die ICAO-Karte hat sie noch niemand gehalten.

## M7 Warnungen und Profil

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| ALR-001 | Luftraum-Vorausschau | Zeit bis Eintritt aus Track und Groundspeed, auf 5 s genau gegenüber Simulation | erledigt: Fünf simulierte Anflüge auf erfundene Lufträume (frontal, schräg, streifend, 60 bis 180 kt) weichen um unter 0,5 s ab; zwölf Flüge durch echte Lufträume gegenüber der unabhängigen Rechnung um unter 1,5 s. Zwischen zwei Fixen zählt die Zeit weiter herunter | – |
| ALR-002 | Drei Stufen | Hinweis, Vorsicht, Warnung mit konfigurierbaren Schwellen; Warnung mit Ton | erledigt im Kern und im Simulator: Stufen nach 3, 2 und 1 Minute, einstellbar zwischen 15 s und 10 min; nur die Warnung zählt einen Ton, und nur einmal. In der App Banner in drei Farben, Schwellen im Bildschirm „Daten“. Den Ton selbst hat am Gerät noch niemand gehört | – |
| ALR-003 | Entprellung | Kein Flackern zwischen Stufen bei Flug entlang einer Grenze | erledigt: Pendelt der Kurs neben einer Grenze in jeder Sekunde zwischen „führt hinein“ und „führt vorbei“, wechselt die Anzeige ein einziges Mal; bei langsamem Pendeln liegen zwischen zwei Wechseln mindestens zehn Sekunden; an einer Schwelle springt die Stufe nicht | – |
| ALR-004 | Kein Fehlalarm | Simulierte Flüge aus `fixtures/` lösen keine falsche Warnung aus | erledigt: Zwölf Flüge durch echte Lufträume in DE (`fixtures/alerts/flights-de.json`), 9042 Sekunden. In jeder Sekunde zeigt der Kern nur Warnungen, die die unabhängige Rechnung in dieser Stufe kennt, und keine fehlt; sechs Warnungen mit Ton, zwei Flüge dicht an der Kontrollzone Leipzig vorbei bleiben still. Die Flüge sind erfunden, die Lufträume ungeprüft | nein |
| ALR-005 | Quittieren | Eine Warnung wird mit einem Tipp quittiert und kommt erst bei neuem Luftraum wieder | erledigt: Eine quittierte Warnung bleibt sichtbar und still, auch nach Abdrehen und Wiederkommen; ein anderer Luftraum warnt mit Ton; nach fünf Minuten ohne Anlass ist es eine neue Warnung. Quittiert wird die gezeigte Stufe: Wer einen Hinweis quittiert, bekommt Vorsicht und Warnung trotzdem. Im Simulator geprüft | – |
| ALR-006 | Welche Lufträume warnen | Jede Art und Klasse von Luftraum hat eine festgelegte höchste Stufe; großräumige Gebiete und Lufträume der Klassen E bis G ohne besondere Art warnen nicht; ein Luftraum außerhalb seiner Befristung warnt nicht | erledigt: Von den 764 Lufträumen für DE kommen 343 bis zur Warnung, 146 bis Vorsicht, 96 bis zum Hinweis, 179 warnen nie. Was die Quelle als „aktiv nach NOTAM“, „auf Anfrage“ oder „bei Bedarf“ kennzeichnet, kommt höchstens bis Vorsicht. Betriebszeiten je Wochentag kennt das Modell noch nicht | – |
| ALR-007 | Höhe in der Warnung | Rot wird eine Warnung nur, wenn die Höhe nach allen Angaben im Luftraum liegt; knapp darüber oder darunter, ohne Höhe, ohne QNH bei Flugflächen und ohne Gelände bei Grenzen über Grund bleibt es bei Vorsicht, und die Warnung nennt, was fehlt. Weit darüber oder darunter gibt es keine Warnung | erledigt: Tests für feste Grenzen, GND und UNL, Flugflächen mit und ohne QNH, Grenzen über Grund mit und ohne Gelände, Steig- und Sinkflug. Verglichen wird die Höhe aus dem Satellitenempfänger; eine barometrische Quelle gibt es noch nicht | – |
| ALR-008 | Überwachung sichtbar | Ohne gültige Position, im Stand und ohne Navigationsdaten gibt es keine Warnungen, und die Anzeige sagt, dass nicht überwacht wird; Lufträume, in denen das Flugzeug beim Losrollen steht, gelten als bekannt | erledigt: Tests im Monitor, im Kern und durch die Brücke. Im Stand wartet die Überwachung ohne Meldung | – |
| ALR-009 | Warnungen bei gesperrtem Bildschirm | Ortung und Warnton laufen weiter, wenn der Bildschirm gesperrt ist oder eine andere App vorn liegt | erledigt: Im Kern laufen die Warnungen mit jedem Fix, auch wenn niemand die Anzeige abfragt (Test). Die App meldet Hintergrundortung und Ton an und sieht bei jedem Fix im Hintergrund nach, ob ein Ton fällig ist. Im Simulator kam die Warnung bei App im Hintergrund als Mitteilung an (Bild in warnungen-m7.md). Probe von Rene am 30.11.2026 auf dem iPad Air 4 mit dem simulierten Flug: Der Ton kam bei der roten Warnung, die Mitteilung bei gesperrtem Bildschirm („Ja, Ton kam, hat alles funktioniert“). In Bewegung mit dem echten Empfänger hat es noch niemand gesehen | – |
| ALR-010 | Wen rufen | Die Warnung nennt, wen der Pilot rufen kann: die Frequenz, die die Quelle am Luftraum führt, sonst vor einer Kontrollzone oder RMZ die des Flugplatzes darin, mit Herkunft | erledigt: 349 Lufträume in DE tragen ihre Frequenz selbst (PHASE-007); für 54 weitere Kontrollzonen und Flugplatzverkehrszonen kommt der Turm vom Flugplatz darin, nach einer festen Regel. Von den 97 Kontrollzonen, RMZ und ATZ haben damit 92 eine Angabe; wo es mehrdeutig bleibt, steht nichts da. Jede genannte Frequenz steht im Export dort, woher sie laut Angabe stammt. Gegen das Luftfahrthandbuch hat sie noch niemand gehalten | nein |
| PRF-001 | Vertikalprofil mit echtem Gelände | Entlang der Route zeigt das Profil das höchste Gelände in einem Streifen um die Linie aus der Geländedatei, die Lufträume mit ihren Grenzen auf AMSL und die geplante Flughöhe; Quelle und Datenstand des Geländes stehen dabei | erledigt: Test mit den echten Lufträumen und einem erfundenen Geländepaket; im Simulator mit dem veröffentlichten Geländepaket gezeichnet (Bilder in warnungen-m7.md). Grenzen über Grund folgen dem Gelände; Flugflächen ohne QNH sind mit 1013 hPa gezeichnet, und das Profil sagt das. Hindernisse fehlen | nein |
| PRF-002 | Profil im Flug | Im Flug beginnt das Profil an der eigenen Position mit der eigenen Höhe und führt entlang der Route, ohne Route entlang des Kurses über Grund | erledigt: Tests im Kern und durch die Brücke; im Simulator wandert das Profil im Sekundentakt mit | – |
| PRF-003 | Abstand zum Gelände | Der geringste Abstand der geplanten Flughöhe zum Gelände wird mit Ort genannt; ein Zuschlag für zu niedrige Gipfel im Höhenmodell geht ein; unter dem Mindestabstand gibt es einen Hinweis | erledigt: Gelände in einem Streifen von 500 m beiderseits, Zuschlag 30 % des Höhenunterschieds im Umkreis, höchstens 200 m, Hinweis unter 500 ft. Mit der echten Geländedatei nachgerechnet: Gelände samt Zuschlag liegt an Großglockner, Watzmann und Zugspitze über dem wahren Gipfel (warnungen-m7.md). Drei Gipfel sind wenig; Hindernisse fehlen | nein |
| PLN-005 | Planer filtert nach Flughöhe | Mit geplanter Flughöhe (und QNH für Flugflächen) trennt der Planer Lufträume, die in dieser Höhe durchflogen werden, von denen darüber und darunter; im Steig- und Sinkflug und wo sich die Höhe nicht vergleichen lässt, bleibt ein Luftraum als möglich stehen | erledigt: Tests mit erfundenen Lufträumen und mit Schönhagen–Dresden; `ofd plan --altitude` und die Spalte „Planen“ ordnen danach. Steig- und Sinkflug sind nicht geplant; bis M9 gilt um Start und Ziel jeder Luftraum als möglich, den ein Flug mit mindestens 200 ft je NM treffen kann | nein |
| SIM-001 | Simulation fliegt die Route | Mit eingeschalteter Simulation fliegt die App die geplante Route in der geplanten Höhe ab; ohne Route bleibt es beim Kreis um Schönhagen | erledigt: Tests im Kern; im Simulator damit die Warnungen ausgelöst | – |
| CLI-006 | Flüge nachspielen | `ofd replay` spielt einen simulierten Flug aus `fixtures/` durch die Commands des Kerns und gibt jede Warnung mit Zeitpunkt aus | erledigt | – |

Wo die Nachweise für PHASE-007 stehen: `crates/ofd-navdata/tests/navdata.rs`, `store.rs` und `openaip_real.rs`.

Wo die Nachweise für M7 stehen: `crates/ofd-alerts/src/` und `crates/ofd-alerts/tests/` (Warnlogik, Flughöhe, Gelände, mit erfundenen Lufträumen), `crates/ofd-core/tests/alerts.rs` (mit den echten Lufträumen für DE), `crates/ofd-core/src/sim.rs`, `crates/ofd-ffi/src/lib.rs` und `crates/ofd-cli/tests/cli.rs`. Die Erwartungen für ALR-004 liegen in `fixtures/alerts/flights-de.json` und stammen aus `tools/alert-fixtures/flights_reference.py`. Die Festlegungen stehen in [decisions/0006-luftraumwarnungen.md](decisions/0006-luftraumwarnungen.md), was sich nur am Bildschirm zeigt, mit Bildern in [warnungen-m7.md](warnungen-m7.md).

## M7b Bereiche nach Flugphase

Entschieden am 29.11.2026: Die App bekommt drei Bereiche (Planen, Fliegen, Nach dem Flug), gebaut direkt nach M7. Die Regeln stehen im Implementierungsplan unter „iPad-App“. Die Schwellen (10 kt für 5 Sekunden, 2 Minuten Stillstand) sind Startwerte und werden im Simulator und in den ersten Flügen eingestellt.

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| PHASE-001 | Bereich als Zustand | Der Bereich (Planen, Fliegen, Nach dem Flug) ist Zustand im Kern und wird nur über Commands gewechselt; er übersteht einen Neustart der App | erledigt: Der Bereich liegt in `ofd_core::phase` und wechselt über `phase.set`, von selbst nur beim Losrollen. Die App legt Bereich und Flug ab und gibt sie nach einem Neustart mit `phase.restore` zurück; im Flug zählen die Zeiten über die Lücke weiter. Ein Stand, der älter ist als sechs Stunden, beginnt mit Planen | – |
| PHASE-002 | Rollen erkennen | Aus der Folge der Positionen erkennt der Kern das Losrollen (Startwert: über 10 kt für 5 s) und wechselt nach Fliegen; Gehen mit dem Gerät und Sprünge der Ortung im Stand lösen keinen Wechsel aus | erledigt im Kern (`ofd_flight::flightstate`): Verlangt ist zusätzlich, dass das Flugzeug in den 5 s vom Fleck kommt; Gehen bis 10 kt, einzelne schnelle Fixe, Geschwindigkeit ohne Weg und Fixe mit mehr als 100 m Unsicherheit wechseln nichts. Ein Auto zählt als rollendes Flugzeug. Die Probe in Bewegung mit dem echten Empfänger steht aus | – |
| PHASE-003 | Nie von selbst aus Fliegen | In simulierten Flügen mit Platzrunde, Touch-and-go, Zwischenstopp und Positionsverlust verlässt die App den Bereich Fliegen nie ohne Command des Piloten; nach 2 min Stillstand nach einem Flug bietet sie „Flug beenden“ an | erledigt: zwei simulierte Platzrunden mit Touch-and-go, ein Flug mit fünf Minuten Zwischenstopp und zwei Minuten ohne Position; der Bereich bleibt Fliegen, das Angebot kommt zwei Minuten nach dem Stillstand und verschwindet beim Weiterrollen. Im Simulator mit der simulierten Platzrunde geprüft | – |
| PHASE-004 | Abheben und Aufsetzen | Der Kern erkennt Abheben und Aufsetzen getrennt vom Bereich und liefert Block- und Flugzeit; in simulierten Flügen auf 10 s genau, ein Touch-and-go zählt als Landung, beendet den Flug aber nicht | erledigt für simulierte Flüge: mit Höhe über Grund (Empfänger gegen Geländepaket) auf 10 s, auch wenn beide 25 m auseinanderliegen und die Höhe rauscht; das Touch-and-go zählt als Landung. Mit dem veröffentlichten Geländepaket für DE erkennt `ofd fly` beide Landungen der Platzrunde in Schönhagen. Ohne Höhe oder ohne Gelände entscheidet nur die Geschwindigkeit; ein Touch-and-go ist dann nicht zu erkennen. Einen echten Flug hat noch niemand damit gemacht | nein |
| PHASE-005 | Bereich ändert keine Warnung | Dieselbe Folge von Positionen löst in jedem Bereich dieselben Warnungen zur selben Zeit aus; Position und Aufzeichnung laufen in jedem Bereich | erledigt: ein Flug in die Kontrollzone Leipzig in jedem der drei Bereiche, Sekunde für Sekunde dieselben Warnungen, Töne, Positionen und dieselbe nächste Zone. Die Zeiten des Flugs laufen beim Planen wie beim Fliegen; der Wechsel nach „Nach dem Flug“ ist „Flug beenden“ und schließt sie ab | – |
| PHASE-006 | Anzeige je Bereich | Planen zeigt weder Datenleiste noch Direct-To, Nearest oder die rote Meldung zur fehlenden Position; Fliegen zeigt weder Routeneingabe noch Eingaben fürs Navlog, Daten oder Einstellungen; der Wechsel zurück nach Planen verlangt in Bewegung eine Bestätigung. Nachweis im Simulator und auf dem iPad | gebaut: Was ein Bereich zeigt, steht als Tabelle im Kern (`Phase::content`) und hat einen Test; die Bestätigung verlangt der Kern. Im Simulator geprüft, Bilder in [bereiche-m7b.md](bereiche-m7b.md). Im Flug bleibt das Navlog lesbar, und das QNH lässt sich über die Datenleiste setzen. Rene hat den simulierten Flug am 30.11.2026 ausprobiert: Die Funktionen sind gut, der Bildschirm im Flug ist ihm zu voll; ein UX-Aufräumen ist in `STATUS.md` vorgemerkt | – |
| PHASE-007 | Frequenz am Luftraum | Der Import übernimmt Frequenzen und Rufnamen eines Luftraums aus openAIP durch Datenbank und Paket, mit Herkunft; im Export für DE vom 28.11.2026 tragen 349 von 764 Lufträumen eine Frequenz. Eine Datenbank im alten Schema bleibt lesbar | erledigt, auf Renes Wunsch schon mit M7: 361 Frequenzen an 349 Lufträumen (alle 55 TMZ, 31 RMZ und 13 FIS-Sektoren, 59 von 158 TMA, 4 von 63 CTR), durch die Datenbank unverändert zurück. Die Datenbank hat dafür Schema 3; Schema 1 und 2 bleiben lesbar, dort ohne Frequenzen. Die Frequenz steht in der Warnung, in „Was ist hier“, in der Liste der Route und in `ofd plan`. Das Paket `navdata-de-2026-11-28.3` ist seit dem 29.11.2026 veröffentlicht, wieder geladen und geprüft | nein |
| PHASE-008 | Nächste Zone | Im Flug nennt die Anzeige den nächsten Luftraum auf Kurs und Flughöhe, der ein Handeln verlangt, mit Zeit bis zum Eintritt, Rufname und Frequenz; ohne Zone die FIS-Frequenz des aktuellen Sektors; fehlt die Frequenz in den Daten, steht das da und es wird keine geraten | erledigt im Kern (`ofd_core::next_zone`) und in der App: zehn Minuten voraus auf dem Kurs über Grund, mit der Höhe wie bei den Warnungen; liegt nichts voraus, der Luftraum, in dem das Flugzeug ist, sonst der FIS-Sektor. Mit den echten Daten etwa „RMZ EDAB in 2 min · BAUTZEN INFORMATION 120,605“; vor dem Luftraum C über Frankfurt und der Kontrollzone Hamburg steht „Frequenz nicht in den Daten“. Zeigt das Warnbanner denselben Luftraum, tritt die Zeile zurück. Gegen das Luftfahrthandbuch hat die Frequenzen noch niemand gehalten | nein |
| PHASE-009 | Nach dem Flug | Nach „Flug beenden“ zeigt die App Flugzeit und Strecke des Flugs; Logbuch (LOG-001) und Track (FLT-003) füllen den Bereich später | erledigt: Flugzeit, Blockzeit, Strecke in der Luft und mit Rollen, Landungen und die Uhrzeiten, gekennzeichnet als gerechnet. Der Flug übersteht einen Neustart; ein simulierter ist als Simulation gekennzeichnet und wird nicht gesichert | – |
| SIM-002 | Simulation eines ganzen Flugs | `position.simulate.flight` simuliert einen Flug von Stand zu Stand: stehen, rollen, abheben, steigen, Reiseflug, sinken, aufsetzen, ausrollen, stehen; entlang der geplanten Route, ohne Route als zwei Platzrunden in Schönhagen mit Touch-and-go | erledigt: Weg, Geschwindigkeit und Höhe passen in jeder Sekunde zusammen; am Boden folgt das Flugzeug dem Gelände. Die bisherige Simulation (SIM-001) ist unverändert | – |
| CLI-007 | Ganzen Flug simulieren | `ofd fly` simuliert einen ganzen Flug durch die Commands des Kerns und nennt jeden Wechsel des Bereichs, Abheben und Aufsetzen, die Zeile „Nächste Zone“, jede Warnung und am Ende die Zeiten des Flugs | erledigt | – |

Wo die Nachweise für M7b stehen: `crates/ofd-flight/src/flightstate.rs` und `flightlog.rs` (Losrollen, Abheben, Aufsetzen, Zeiten, mit erfundenen Folgen von Fixen), `crates/ofd-core/tests/phase.rs` (durch die Commands des Kerns, mit den echten Lufträumen für DE und erfundenem Gelände), `crates/ofd-core/src/phase.rs`, `next_zone.rs` und `sim.rs`, `crates/ofd-ffi/src/lib.rs` und `crates/ofd-cli/tests/cli.rs`. Die Festlegungen stehen in [decisions/0007-bereiche-nach-flugphase.md](decisions/0007-bereiche-nach-flugphase.md), was sich nur am Bildschirm zeigt, mit Bildern in [bereiche-m7b.md](bereiche-m7b.md).

Für PHASE-008: Bei Kontrollzonen steht die Frequenz des Turms meist am Flugplatz und nicht am Luftraum (im Export für DE nur bei 4 von 63 CTR). Die Regel, die den Flugplatz zuordnet, ist mit M7 gebaut (ALR-010, `ofd_core::alerting::contact_for`). Offen bleibt die Prüfung durch einen Menschen.

## M7c Flug und Flugzeug

Entschieden am 30.11.2026: Reisegeschwindigkeit und Verbrauch werden nicht mehr je Flug getippt, sondern kommen aus einem Flugzeugprofil, das man beim Planen auswählt. Dazu wird der Flug ein eigenes Ding im Kern. Gebaut wird das als M7c direkt nach M7b; die Regeln stehen im Implementierungsplan unter „Flug und Flugzeug“. ACFT-001 stand bis dahin in M9 und nannte auch die Steigleistung; sie steht jetzt als ACFT-002 dort.

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| ACFT-001 | Flugzeugprofil | Ein Flugzeug mit Name, Kennzeichen, Art, Reisegeschwindigkeit (TAS), Verbrauch, ausfliegbarem Tankinhalt, Reserve und Einheit der Geschwindigkeit wird über Commands angelegt, geändert, dupliziert und gelöscht; unbrauchbare Werte werden mit Grund abgelehnt; die Profile überstehen einen Neustart und nennen, wann sie zuletzt geändert wurden | offen | – |
| ACFT-003 | Flugzeug wählen | Das Navlog rechnet mit den Werten des gewählten Flugzeugs und liefert für dieselben Zahlen dasselbe wie FLT-001; ein Wechsel des Flugzeugs rechnet Navlog und Kraftstoff neu; ohne Flugzeug gibt es kein Navlog und keinen erfundenen Wert; ein neuer Flug nimmt das zuletzt benutzte Flugzeug | offen | – |
| ACFT-004 | Bisherige Eingaben bleiben | Die vor M7c gesicherten Angaben fürs Navlog werden beim ersten Start zu einem Profil; keine Angabe geht verloren, und nichts wird ergänzt, was nicht eingegeben war | offen | – |
| ACFT-005 | Einheit folgt dem Flugzeug | Steht im Profil km/h, nennt jede Anzeige zu diesem Flugzeug Geschwindigkeiten in km/h mit Einheit; umgerechnet wird nur über `ofd-units`, und das Navlog ändert sich dadurch nicht | offen | – |
| PLN-006 | Der Flug | Ein Flug hält Flugzeug, Route, geplante Höhe, Abflugzeit und Kraftstoff an Bord; anlegen, öffnen, duplizieren, umkehren („Rückflug“) und löschen sind Commands; Flüge überstehen einen Neustart und neue Daten wie PLN-004; die Route aus der Zeit vor M7c wird zum ersten Flug | offen | – |
| PLN-007 | Abflugzeit und Tageslicht | Sonnenuntergang und Ende der bürgerlichen Dämmerung am Ziel stimmen für Orte in DE über ein Jahr auf 1 min mit einer unabhängigen Rechnung überein; liegt die Ankunft danach, steht das als Hinweis da; ohne Abflugzeit oder Navlog wird nichts geraten | offen | nein |
| PLN-008 | Frequenzen in Flugreihenfolge | Für eine Route nennt der Kern Startplatz, FIS-Sektoren, jeden Luftraum mit Kontakt nach der Regel von ALR-010 und den Zielplatz in der Reihenfolge des Flugs, mit Rufname, Frequenz, Herkunft und Strecke ab Start; fehlt eine Frequenz in den Daten, steht das da und es wird keine geraten | offen | nein |
| PLN-009 | Zeile zeigt Ort auf der Karte | Für einen Luftraum, Wegpunkt, ein Leg oder eine Frequenzzeile liefert ein Command den Kartenausschnitt und die Fläche oder den Punkt zum Hervorheben; ein Tipp auf die Zeile lässt den Luftraum aufleuchten oder führt die Karte zum Ort. Nachweis im Simulator und auf dem iPad | offen | – |
| FUEL-001 | Urteil zum Kraftstoff | Aus Kraftstoff an Bord, Verbrauch und Reserve nennt der Kern den Rest bei der Landung als Menge und Zeit und den Rest an jedem Wegpunkt, mit genau einem von drei Ergebnissen: reicht, reicht nur mit Griff in die Reserve, reicht nicht (mit der fehlenden Menge); mehr an Bord, als der Tank fasst, wird abgelehnt; ohne Angabe gilt der volle Tank, und das steht da | offen | – |
| FUEL-002 | Kraftstoff im Flug | Ab dem Abheben (PHASE-004) nennt die Anzeige die Uhrzeit, bis zu der der Kraftstoff reicht, und die, ab der die Reserve angegriffen wird, als gerechnet gekennzeichnet; ohne Kraftstoffangabe oder ohne erkanntes Abheben steht nichts da | offen | – |
| BRF-001 | Bereit zum Flug | Die Liste hat die Zeilen Daten aktuell, Abstand zum Gelände, Lufträume mit Freigabe, Kraftstoff und Tageslicht; jede Zeile hat genau einen von vier Zuständen (in Ordnung, Hinweis, Problem, nicht geprüft) mit Grund und Ziel für den Tipp; was sich nicht prüfen lässt, ist „nicht geprüft“ und nie „in Ordnung“; ein Gesamturteil gibt es nicht | offen | – |

Für BRF-001: Jeder spätere Meilenstein fügt seine Zeile hinzu (Wetter mit M8, Masse und Schwerpunkt mit M9, NOTAMs und aktive Sperrgebiete mit M10, Flugplan mit M11) und bekommt dafür eine eigene Zeile in dieser Datei.

Für PLN-007: Die Rechnung für den Sonnenstand gehört am ehesten nach `ofd-geo` und geht dann nicht ohne Renes Durchsicht nach `main`.

## M8 Wetter und Verkehr

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| WX-001 | METAR/TAF | Parser übersteht Fuzzing und liest die aviationweather.gov-Sammeldatei für DE ohne Fehler | offen | – |
| WX-002 | Flugkategorie | VFR, MVFR, IFR, LIFR nach FAA-Definition aus Sicht und Wolkenuntergrenze | offen | – |
| WX-003 | Alter der Meldung | Alter sichtbar, Meldungen älter als 90 min markiert | offen | – |
| TRF-001 | GDL90 | Ownship und Traffic aus aufgezeichneten Stratux-Mitschnitten korrekt dekodiert | offen | – |
| TRF-002 | FLARM-NMEA | PFLAA/PFLAU aus Mitschnitten korrekt, relative Höhe mit Vorzeichen | offen | – |
| TRF-003 | NoTrack | Ziele mit NoTrack-Kennung werden nicht angezeigt | offen | – |

## M9 Flugzeug und Checklisten

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| ACFT-002 | Steig- und Sinkflug | Steig- und Sinkleistung je Flugzeug fließen ins Navlog und in die Einordnung der Lufträume entlang der Route ein (PLN-005); Reisegeschwindigkeit und Verbrauch kommen seit M7c aus dem Profil (ACFT-001) | offen | nein |
| WB-001 | Masse und Schwerpunkt | Ergebnis stimmt mit der Handrechnung aus dem Flughandbuch auf 0,1 kg bzw. 1 mm überein, Hüllkurve inkl. UL 600 kg | offen | nein |
| CHK-001 | Eigene Checklisten | Checklisten pro Flugzeug anlegen und im Flugmodus mit großen Tipps abhaken | offen | – |

## M10 NOTAMs und Sperrgebiete

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| NTM-001 | NOTAM-Import | NOTAMs aus FAA NMS mit Herkunft, Gültigkeit und Geometrie ins gemeinsame Modell | offen | – |
| NTM-002 | Vollständigkeit | Für 10 Routen durch DE fehlt gegenüber dem DFS-Briefing kein NOTAM | offen | nein |
| NTM-003 | Grafisch und Klartext | NOTAMs als Fläche auf der Karte und im Klartext, gefiltert entlang der Route | offen | – |
| ARS-001 | Aktive Sperrgebiete | Aktivierung von ED-R und TRA stimmt mit der Quelle überein, Datenstand sichtbar | offen | – |

## M11 Höhenwind, Etappen, Flugplan, Logbuch

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| WX-004 | Höhenwind | Navlog rechnet mit Prognosewind aus ECMWF/ICON in der gewählten Höhe | offen | – |
| FLT-006 | Mehrere Etappen | Strecke mit Zwischenlandungen, Navlog und Kraftstoff je Etappe | offen | – |
| FPL-001 | VFR-Flugplan | Flugplan aus der App aufgegeben und Bestätigung empfangen | offen | nein |
| LOG-001 | Logbuch | Flug mit Block- und Flugzeiten sowie Strecke automatisch eingetragen | offen | – |

## M12 Beta

| ID | Funktion | Akzeptanzkriterium | Status | Mensch |
| --- | --- | --- | --- | --- |
| FLT-003 | Track-Aufzeichnung | Aufzeichnung im Hintergrund, GPX-Export, der sich in gängigen Viewern öffnet | offen | – |
| APP-001 | Credits | Alle Datenquellen mit Attribution in einem Credits-Bildschirm | offen | – |
| APP-002 | Disclaimer | Beim ersten Start sichtbar, muss bestätigt werden | offen | – |
| APP-003 | Themes | Tag, Nacht und Farbsehschwäche-Theme gegen Golden-Screenshots | offen | – |
| APP-004 | Testflüge | 20 dokumentierte Testflüge ohne Absturz und ohne falsche Luftraumwarnung | offen | nein |
| APP-005 | Datenpakete im Takt | Ein Lauf ohne Mensch holt den aktuellen Export, baut und prüft die Pakete und veröffentlicht sie signiert; ein blockierender Mangel stoppt die Veröffentlichung und wird gemeldet | offen | – |
| APP-006 | Herausgeber bei Apple | Entschieden und eingerichtet ist, unter welchem Entwicklerkonto die App in TestFlight und im App Store erscheint; die Haftungsfrage ist geklärt | offen | – |
