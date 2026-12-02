# Fixtures

Testdaten, gegen die der Kern rechnet. Jede Datei nennt im Kopf ihre Quelle, das Erzeugungsdatum und ob ein Mensch sie geprüft hat (`human_verified`).

**Regel aus AGENTS.md:** Fixtures sind Wahrheit nur nach menschlicher Prüfung. Agenten dürfen Fixtures vorschlagen, aber `human_verified` nie selbst auf `true` setzen. Geprüft wird gegen die ICAO-Karte, mit Angabe von Stand und Quelle.

## geo/

| Datei | Test-ID | Inhalt | Quelle | Mensch |
| --- | --- | --- | --- | --- |
| `geodesic-geographiclib.json` | GEO-001 | 238 Strecken mit Distanz und Kursen | GeographicLib (Karney), Python-Paket 2.1 | nicht nötig, Rechenwerte |
| `wmm2025-testvalues.txt` | GEO-002 | 100 amtliche Prüfwerte zum WMM2025 | NOAA/NCEI, unverändert aus `WMM2025COF.zip`, gemeinfrei | nicht nötig, amtliche Werte |
| `magvar-noaa-de.json` | GEO-002 | Missweisung für 12 Orte in Deutschland an 4 Tagen | NOAA/NCEI Magnetic Field Calculator, abgerufen am 28.11.2026, gemeinfrei | nicht nötig, amtliche Werte |
| `route-airspace.json` | GEO-004 | 20 erfundene Lufträume mit Route und erwarteten Ein- und Austrittspunkten | unabhängig vom Kern gerechnet, siehe unten | nicht möglich, erfunden |
| `route-airspace-de.json` | GEO-004 | 20 Routen zwischen echten Flugplätzen durch echte Lufträume in Deutschland | Lufträume und Flugplätze von openAIP (CC BY-NC 4.0, Stand 28.11.2026); Punkte unabhängig vom Kern gerechnet | **offen** |
| `sun-de.json` | PLN-007 | Dämmerung, Sonnenaufgang und Sonnenuntergang für acht Orte in Deutschland an 75 Tagen von Dezember 2026 bis Dezember 2027 | PyEphem 4.2.1 (VSOP87), unabhängig vom Kern gerechnet | nicht nötig, Rechenwerte; gegen eine amtliche Tafel hat sie niemand gehalten |

### route-airspace.json

Die 20 Fälle sind frei erfunden. Sie haben die Formen echter Lufträume (Rechteck, Kreis, runde Enden, Sektor, Ausschnitt, L-Form, große Fläche mit langen Kanten), sind aber keine veröffentlichten Lufträume. Sie weisen nach, dass der Kern richtig rechnet. Sie weisen nicht nach, dass echte Lufträume stimmen.

Die erwarteten Punkte stammen aus `tools/geo-fixtures/route_airspace_reference.py`. Das Skript rechnet bewusst auf einem anderen Weg als der Kern (Abtasten und Eingrenzen auf dem Ellipsoid mit GeographicLib statt Vektoren auf der Kugel), damit ein Denkfehler nicht auf beiden Seiten gleich ausfällt. Die größte Abweichung zwischen beiden Wegen beträgt 2,1 m; gefordert sind 50 m.

### route-airspace-de.json

Die 20 Fälle mit echten Lufträumen: 8 Kontrollzonen, 3 RMZ, 3 TMZ, 4 Beschränkungsgebiete und 2 Lufträume der Klasse C oder D, jeweils gekreuzt von der geraden Linie zwischen zwei Flugplätzen mit ICAO-Kennung. Erzeugt von `tools/geo-fixtures/route_airspace_de.py` aus `fixtures/openaip/`.

Jeder Fall hat einen Abschnitt `verification` mit `verified_by`, `verified_on`, `chart` und `remark`. Den füllt, wer den Fall gegen die ICAO-Karte geprüft hat. Erst wenn alle 20 geprüft sind, setzt ein Mensch `human_verified` auf `true`; Agenten tun das nie selbst.

### Neu erzeugen

```
python3 -m venv .venv && .venv/bin/pip install geographiclib
.venv/bin/python tools/geo-fixtures/geodesic_reference.py > fixtures/geo/geodesic-geographiclib.json
.venv/bin/python tools/geo-fixtures/magvar_noaa.py > fixtures/geo/magvar-noaa-de.json
.venv/bin/python tools/geo-fixtures/route_airspace_reference.py > fixtures/geo/route-airspace.json
.venv/bin/python tools/geo-fixtures/route_airspace_de.py > fixtures/geo/route-airspace-de.json
.venv/bin/pip install ephem && .venv/bin/python tools/geo-fixtures/sun_reference.py > fixtures/geo/sun-de.json
```

Die beiden letzten Skripte laufen rund drei und rund acht Minuten.

## aircraft/

| Datei | Test-ID | Inhalt | Quelle | Mensch |
| --- | --- | --- | --- | --- |
| `profiles-vorschlag.json` | ACFT-001 | Vier Flugzeugprofile als erste Testfälle: DA 20-A1, DA 40-180, Cessna 152, Cessna 172 N, je mit Reisegeschwindigkeit, Verbrauch, ausfliegbarem Tankinhalt und Reserve | Vorschlag des Agenten vom 1.12.2026: runde Planungswerte, ohne Flughandbuch aufgeschrieben | **offen** |

Die Zahlen sind ein Vorschlag und nicht aus den Flughandbüchern abgelesen. Rene prüft sie gegen die Handbücher seiner Flugzeuge und trägt je Profil in `verification` ein, wer wann gegen welches Handbuch geprüft hat. Erst dann setzt ein Mensch `human_verified` auf `true`; Agenten tun das nie selbst. Die App liefert diese Werte nicht mit: Jeder Nutzer legt sein Flugzeug selbst an. Der Test dazu prüft nur, dass der Kern die Profile annimmt und die Zahlen unverändert behält.

## openaip/

Der öffentliche Export von openAIP für Deutschland als fester Stand für Tests. Für diese Dateien gilt CC BY-NC 4.0, nicht die Lizenz des Codes; Einzelheiten in `openaip/README.md`.

## ofm/

Die Meldepunkte aus dem OFMX-Export von open flightmaps für Deutschland als fester Stand für Tests. Für diese Datei gilt die Lizenz von open flightmaps, nicht die des Codes; Einzelheiten in `ofm/README.md`.

## cli/

| Datei | Test-ID | Inhalt | Quelle | Mensch |
| --- | --- | --- | --- | --- |
| `route-plan-de.json` | CLI-001 | Sieben Routen durch Deutschland mit allen 249 seitlich gekreuzten Lufträumen, deren Grenzen und den Ein- und Austrittspunkten | Lufträume und Flugplätze von openAIP (CC BY-NC 4.0, Stand 28.11.2026); Schnitte unabhängig vom Kern gerechnet | **offen** |

Erzeugt von `tools/geo-fixtures/route_plan_de.py`. Das Skript prüft jeden der 764 Lufträume einzeln gegen jede Route, ohne Vorauswahl, auf dem Ellipsoid mit GeographicLib. Mit `--selfcheck` rechnet es die 20 Fälle von GEO-004 nach und vergleicht mit dem langsameren Verfahren, das sie erzeugt hat (Abweichung unter 0,01 mm).

```
.venv/bin/python tools/geo-fixtures/route_plan_de.py --selfcheck
.venv/bin/python tools/geo-fixtures/route_plan_de.py > fixtures/cli/route-plan-de.json
```

Der zweite Aufruf läuft rund zwei Minuten.

## flight/

| Datei | Test-ID | Inhalt | Quelle | Mensch |
| --- | --- | --- | --- | --- |
| `navlog-de.json` | FLT-001 | Sieben Routen zwischen Flugplätzen in Deutschland mit Kurs, Luvwinkel, Steuerkurs, Geschwindigkeit über Grund, Zeit und Kraftstoff je Leg | Flugplätze von openAIP (CC BY-NC 4.0, Stand 28.11.2026); Rechnung unabhängig vom Kern | nicht nötig, Rechenwerte |

Erzeugt von `tools/flight-fixtures/navlog_reference.py`. Das Skript rechnet auf einem anderen Weg als der Kern: Strecke und Kurs in der Mitte des Legs mit GeographicLib, das Winddreieck mit Vektoren und Halbieren statt mit der Formel für den Luvwinkel. Missweisende Kurse stehen nicht in der Datei; die Missweisung prüft GEO-002.

```
.venv/bin/python tools/flight-fixtures/navlog_reference.py > fixtures/flight/navlog-de.json
```

| Datei | Test-ID | Inhalt | Quelle | Mensch |
| --- | --- | --- | --- | --- |
| `climb-de.json` | ACFT-002, CLI-009 | Neun Routen zwischen Flugplätzen in Deutschland mit Steig- und Sinkflug: Zeit und Kraftstoff je Leg, Ende des Steigflugs, Beginn des Sinkflugs, Kraftstoff im Ganzen mit Rollen | Flugplätze und Platzhöhen von openAIP (CC BY-NC 4.0, Stand 28.11.2026); Zahlen der Flugzeuge erfunden; Rechnung unabhängig vom Kern | **offen:** Vergleich mit einem Flughandbuch |
| `mass-balance.json` | WB-001, CLI-009 | 16 Beladungen erfundener Flugzeuge (Zweisitzer, Viersitzer, Reiseflugzeug, UL mit 600 kg; Beladeblätter in kg und m, lb und Zoll, kg und mm): Masse und Schwerpunkt ohne Kraftstoff, beim Abflug und bei der Landung, Lage zur Hüllkurve, überschrittene Höchstmassen | erfunden, steht für kein Muster; Rechnung unabhängig vom Kern | **offen:** Vergleich mit dem Beladebeispiel eines Flughandbuchs |
| `aircraft-zweisitzer.json` | CLI-009, CLI-011 | Ein Flugzeug als Datei für das Programm `ofd`: Leistung, Steig- und Sinkflug, Beladeblatt, zwei Checklisten, seit M11 die Angaben für den Flugplan (Typ, Ausrüstung, Farbe, Notausrüstung) | von Hand geschrieben, Zahlen erfunden; passend zu den Fällen, die CLI-009 aus den beiden Dateien darüber nachrechnet | nicht möglich, erfunden |

`climb-de.json` erzeugt `tools/flight-fixtures/climb_reference.py`. Das Skript fliegt Steig- und Sinkflug Sekunde für Sekunde mit einem Winddreieck aus Vektoren und GeographicLib; der Kern rechnet geschlossen. `mass-balance.json` erzeugt `tools/flight-fixtures/wb_reference.py` mit Brüchen in den Einheiten des Beladeblatts und der Umlaufzahl für die Hüllkurve; der Kern rechnet in Kilogramm und Metern und zählt für die Hüllkurve die Schnitte eines Strahls.

```
.venv/bin/python tools/flight-fixtures/climb_reference.py > fixtures/flight/climb-de.json
.venv/bin/python tools/flight-fixtures/wb_reference.py > fixtures/flight/mass-balance.json
```

Beide weisen nach, dass der Kern richtig rechnet. Ob ein Beladeblatt oder eine Steigrate zu einem echten Flugzeug passt, zeigen sie nicht.

## alerts/

| Datei | Test-ID | Inhalt | Quelle | Mensch |
| --- | --- | --- | --- | --- |
| `flights-de.json` | ALR-001, ALR-004 | Zwölf simulierte Flüge durch echte Lufträume in Deutschland; zu jedem je Sekunde, vor welchem Luftraum in welcher Stufe gewarnt werden muss, und die Zeit bis zum seitlichen Eintritt | Lufträume von openAIP (CC BY-NC 4.0, Stand 28.11.2026); Flüge erfunden; Warnungen unabhängig vom Kern gerechnet | **offen** |

Erzeugt von `tools/alert-fixtures/flights_reference.py`. Das Skript rechnet auf einem anderen Weg als der Kern: Das Flugzeug fliegt mit GeographicLib von Punkt zu Punkt; Schnitt und Lage sind ebene Geometrie in einer Projektion um die Mitte des Flugs (der Kern rechnet mit Vektoren auf der Kugel); welche Lufträume warnen, steht dort noch einmal als Tabelle über die Kennzahlen von openAIP. Haltezeit, Quittieren und Ton stehen nicht in der Datei; das sind Regeln der Anzeige, und der Test lässt dafür eine Haltezeit lang Nachlauf zu.

Ob eine Warnung zur richtigen Zeit kommt, ist damit gerechnet. Ob die Grenze eines Luftraums in den Daten stimmt, zeigt erst der Vergleich mit der ICAO-Karte.

```
.venv/bin/python tools/alert-fixtures/flights_reference.py > fixtures/alerts/flights-de.json
```

Der Aufruf läuft wenige Sekunden. Dieselbe Datei spielt `ofd replay --data <paket> fixtures/alerts/flights-de.json` durch den Kern.

## wx/

| Datei | Test-ID | Inhalt | Quelle | Mensch |
| --- | --- | --- | --- | --- |
| `aviationweather-2026-12-01/metar.txt` | WX-001, WX-002 | 68 METAR für Deutschland und seine Nachbarn im Wortlaut | aviationweather.gov, abgerufen am 1.12.2026, gemeinfrei | nicht nötig, die Quelle selbst |
| `aviationweather-2026-12-01/taf.txt` | WX-001 | 55 TAF für dasselbe Gebiet im Wortlaut | aviationweather.gov, abgerufen am 1.12.2026, gemeinfrei | nicht nötig, die Quelle selbst |
| `open-meteo-2026-12-02/winds.json` | WX-004, CLI-011 | Höhenwind für drei Orte an der Strecke Schönhagen, Großenhain, Dresden: Wind in 10 m über Grund und auf zehn Druckflächen von 1000 bis 500 hPa, stündlich für den 3.12.2026 von 09:00 bis 15:00 UTC | Open-Meteo, Modell ICON des Deutschen Wetterdienstes, abgerufen am 2.12.2026, CC BY 4.0; unverändert | nicht nötig, die Quelle selbst; die erwarteten Winde stehen mit Rechnung im Test |

Einzelheiten in `wx/aviationweather-2026-12-01/README.md` und `wx/open-meteo-2026-12-02/README.md`.

## traffic/

| Datei | Test-ID | Inhalt | Quelle | Mensch |
| --- | --- | --- | --- | --- |
| `gdl90-nachgestellt.capture` mit `.expected.json` | TRF-001, TRF-004, TRF-006 | 15 Sekunden GDL90, wie ein Stratux sie sendet, mit den erwarteten Zielen | erfunden, nach der Spezifikation gebaut; erwartete Werte unabhängig vom Kern gerechnet | nicht möglich, erfunden |
| `flarm-nachgestellt.capture` mit `.expected.json` | TRF-002, TRF-003 | 15 Sekunden NMEA eines FLARM mit den erwarteten Zielen | erfunden, nach der Schnittstellenbeschreibung gebaut; erwartete Werte unabhängig vom Kern gerechnet | nicht möglich, erfunden |

Echte Mitschnitte fehlen noch. Einzelheiten in `traffic/README.md`.

## notam/

| Datei | Test-ID | Inhalt | Quelle | Mensch |
| --- | --- | --- | --- | --- |
| `nms-nachgestellt.json` | NTM-001, NTM-003, NTM-004, ARS-001, BRF-004, CLI-010 | Eine Antwort in der Form des NOTAM-Dienstes der FAA (NMS, GeoJSON) mit 30 Einträgen: NOTAMs für Start- und Zielplatz, entlang der Route EDAZ nach EDBM, gebietsweit, ein per NOTAM aktiviertes ED-R, dazu Ersatz, Aufhebung, Prüfliste, ein wortgleich weitergegebenes und ein unlesbares NOTAM | erfunden von `tools/notam-fixtures/make_nms.py`; kein Amt hat diese NOTAMs herausgegeben. Flugplätze und Gebiete sind echt, damit der Kern sie gegen `openaip/` halten kann | nicht möglich, erfunden |

Echte Antworten des Dienstes stehen nicht im Repository: Die Lizenz der NOTAM-Daten ist nicht geklärt. Einzelheiten in `notam/README.md`.
