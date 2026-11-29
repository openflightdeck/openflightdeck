# Status

Stand: 29.11.2026

Diese Datei ist der Einstieg für jede Session. Am Ende einer Session aktualisieren: erledigt, in Arbeit, nächster Schritt.

**Umfang Phase 1 erweitert (28.11.2026):** Die Planungsfunktionen aus Phase 2 gehören jetzt zum MVP: NOTAMs, aktive Sperrgebiete, Masse und Schwerpunkt, Leistungsprofile, Höhenwind, VFR-Flugplan, eigene Checklisten, mehrere Etappen und Logbuch. Neue Meilensteine M9 bis M11, die Beta ist jetzt M12. Der Web-Planer wandert nach Phase 4, Phase 2 sind nur noch weitere Länder und Android. Die Grafik `OpenFlightDeck - Roadmap.png` zeigt noch den alten Stand.

## M3 Datenpipeline Deutschland (in Arbeit)

Abnahmekriterium: Paket mit Navdaten und Karte für DE, Prüfungen grün, signiert ausgeliefert. Der Bau steht und läuft lokal mit echten Daten; die Nutzung der openAIP-Daten ist geklärt. Zum Ausliefern fehlen ein echter Signaturschlüssel und ein Ort für die Pakete.

| Punkt | Stand |
| --- | --- |
| Gemeinsames Datenmodell mit Quelle, Kennung und Datenstand je Datensatz | erledigt |
| openAIP-Import (Lufträume, Flugplätze, Navaids, Hindernisse, Meldepunkte) | erledigt (NAV-001): Der echte Export für DE vom 28.11.2026 liegt als Testdaten im Repo und geht ohne Mangel durch. Nutzung mit openAIP geklärt, siehe [decisions/0003](decisions/0003-openaip-nutzung.md) |
| open-flightmaps-Import (Meldepunkte, Platzrunden) | offen (NAV-002), Lizenztext steht aus |
| Konfliktprotokoll zwischen zwei Quellen | erledigt (NAV-003) |
| Datenprüfungen, die die Veröffentlichung stoppen | erledigt (NAV-004) |
| SQLite mit R*Tree, „Was ist hier“ und Flugplätze im Umkreis | erledigt (NAV-005) |
| Signiertes Paket: Manifest, Ed25519-Signatur, SHA-256 je Datei | erledigt (NAV-006) |
| Paketbau als Programm `ofd-pipeline build`: einlesen, prüfen, Bericht, SQLite, Manifest, Signatur, Gegenprüfung | erledigt (NAV-007), Anleitung in `pipeline/README.md` |
| Pipeline-Lauf auf dem Server: Daten regelmäßig abholen, Paket ausliefern | offen, braucht Datenfreigabe, Signaturschlüssel und Hosting |
| Basiskarte aus OpenStreetMap als PMTiles | erledigt (NAV-009), lokal gebaut am 29.11.2026: 3,1 GB, Zoom 0 bis 14, Protokoll in [karte-m3.md](karte-m3.md) |
| Luftfahrtlayer als PMTiles | erledigt (NAV-008), lokal aus den echten Daten gebaut: 12,5 MB |
| Karte, Gelände und Navigationsdaten als getrennte signierte Pakete | erledigt (NAV-011), von Rene am 29.11.2026 so entschieden |
| Geländeschummerung als Kacheln, Schriften für Beschriftungen, Style-JSON | offen |
| Geländedatei aus Copernicus DEM als Quelle für `ofd_geo::TerrainModel` | erledigt (NAV-010), lokal für DE gerechnet: 95 MB, Zellen von 3 Bogensekunden |
| 20 echte Fälle für GEO-004, gegen die ICAO-Karte geprüft | Fälle gebaut und gerechnet (`fixtures/geo/route-airspace-de.json`), Test grün; **Prüfung gegen die ICAO-Karte durch Rene offen**, Prüfbogen: <https://claude.ai/artifact/S4v5Yi1mVu7LmB3n52B98y> |

## M2 Einheiten und Geometrie (in `main` seit 28.11.2026, GEO-004 noch offen)

Abnahmekriterium: `ofd-units` und `ofd-geo` mit Tests; Schnitt Route–Luftraum stimmt für 20 geprüfte Fixture-Fälle. Rene hat den Merge von Pull Request 1 am 28.11.2026 freigegeben. Abgenommen ist M2 erst, wenn auch GEO-004 mit geprüften Fällen belegt ist.

| Punkt | Stand |
| --- | --- |
| `ofd-units`: Höhe AMSL/AGL/FL, QNH, Kurs rechtweisend/missweisend, Missweisung, Distanz, Geschwindigkeit | erledigt, UNITS-001 bis 004 grün |
| `ofd-geo`: Distanz, Peilung, Zielpunkt auf WGS84 | erledigt, GEO-001 grün gegen GeographicLib |
| `ofd-geo`: Missweisung aus WMM2025 | erledigt, GEO-002 grün gegen die 100 amtlichen Prüfwerte und den NOAA-Rechner |
| `ofd-geo`: seitliche Grenze mit Kreisbögen, Höhengrenzen GND/AGL/AMSL/FL/UNL, Punkt in Luftraum | erledigt, GEO-003 grün |
| `ofd-geo`: Schnitt Route–Luftraum | Rechnung erledigt, 20 erfundene und 20 echte Fälle grün; **Prüfung der echten Fälle gegen die ICAO-Karte offen** (GEO-004) |
| `ofd-geo`: Vertikalprofil mit Gelände-Schnittstelle | erledigt, GEO-005 grün mit erfundenen Daten |
| `cargo xtask ci` führt jetzt auch die Beispiele in Doku-Kommentaren aus | erledigt |
| Festlegungen in `docs/decisions/0002-luftraumgeometrie.md` | mit Pull Request 1 übernommen |

## M1 Spike (abgenommen am 28.11.2026)

Abnahmekriterium: iPad zeigt eine lokale PMTiles-Karte mit Overlay aus Rust bei 10 Hz flüssig. Details und Messwerte in [spike-m1.md](spike-m1.md).

| Punkt | Stand |
| --- | --- |
| `ofd-ffi` mit UniFFI, simulierter Flug in `ofd_core::spike` | erledigt |
| `cargo xtask ios` (XCFramework, Swift Package `apps/ios/OFDCore`) | erledigt |
| `cargo xtask spike-tiles` (synthetische PMTiles-Testkarte) | erledigt |
| Spike-App `apps/ios` baut für Simulator und Gerät | erledigt |
| Messung im Simulator (10, 20, 60 Hz) | erledigt, flüssig, siehe spike-m1.md |
| Messung auf einem echten iPad (iPad Air 4) | erledigt, flüssig: p95 unter 1,8 ms, 56 bis 60 fps |
| macOS-Job in CI für den iOS-Build | offen |

## M0 Fundament (abgeschlossen bis auf Organisatorisches)

Abnahmekriterium: Repo, AGENTS.md, parity.md, `cargo xtask ci` grün in CI; Domains und GitHub-Organisation gesichert; openAIP-Freigabe angefragt.

| Punkt | Stand |
| --- | --- |
| GitHub-Organisation `openflightdeck` und Repository | erledigt |
| Lizenzdateien (MPL-2.0, MIT, Apache-2.0) und DCO | erledigt |
| AGENTS.md, CONTRIBUTING.md | erledigt |
| docs/STATUS.md, docs/parity.md | erledigt |
| Cargo-Workspace mit allen zehn Crates als Skelett | erledigt |
| `cargo xtask ci` (fmt, clippy, Tests, Schichten und Lizenzen) | erledigt, grün in CI |
| GitHub Actions: xtask ci, cargo-deny, DCO-Prüfung | erledigt, grün |
| Domains openflightdeck.com, .org, .app | offen (Rene) |
| openAIP: schriftliche Freigabe | erledigt, Antwort von openAIP am 29.11.2026 festgehalten in [decisions/0003](decisions/0003-openaip-nutzung.md). Ein API-Schlüssel ist vorerst nicht nötig: Die Pipeline arbeitet mit den täglichen Exportdateien |
| open flightmaps: Lizenztext | offen (Rene) |

## Nächste Schritte

1. GEO-004 abschließen: Rene prüft die 20 echten Fälle mit dem Prüfbogen gegen die ICAO-Karte; danach wird die Prüfung in `fixtures/geo/route-airspace-de.json` eingetragen.
2. Was M3 noch fehlt: ein echter Signaturschlüssel und ein Ort für die Pakete (einfacher Dateispeicher, z.B. GitHub Releases, kein eigener Server; die Basiskarte ist mit 3,1 GB größer als die dort erlaubten 2 GB je Datei). Für die Karte in der App (M5) außerdem Geländeschummerung als Kacheln, Schriften und Style-JSON.
3. Entscheiden, wo der Signaturschlüssel der Pipeline liegt und wie er abgelöst wird; Hosting für die Pakete auswählen.
4. Branch-Schutz für `main` einrichten (CI und DCO als Pflicht-Checks, Review für `ofd-units`, `ofd-geo`, `ofd-alerts` per CODEOWNERS).
5. Program License Agreement im Firmen-Developer-Konto bestätigen, damit Builds aufs iPad nicht nur 7 Tage laufen (bis dahin persönliches Team in `apps/ios/Local.xcconfig`).

## Offene Punkte

- Schroffe Alpengipfel sind im Höhenmodell von Copernicus zu niedrig (Großglockner 140 m, Watzmann 54 m, Zugspitze 12 m; Mittelgebirge stimmen auf wenige Meter). Für Geländewarnungen im Hochgebirge braucht es einen Sicherheitszuschlag oder eine zweite Quelle (M7). Messwerte in [karte-m3.md](karte-m3.md).
- openAIP führt mehrere Hubschrauberlandeplätze mit einer Platzhalter-Höhe von 35 m. Ein Abgleich von Platzhöhe und Gelände wäre eine sinnvolle weitere Datenprüfung.
- Karte, Höhenmodell und Geländedatei liegen auf Renes Mac in `~/Code/openflightdeck-daten` (rund 12 GB), außerhalb des Repositorys. Die Luftfahrtlayer dort stammen aus dem echten openAIP-Export; weitergeben darf man sie nur mit Namensnennung und unter CC BY-NC 4.0.
- Die Zoomstufen, ab denen Luftfahrtobjekte erscheinen, sind eine erste Setzung in `pipeline/src/layers.rs`. Die Symbolik-Spezifikation legt sie später fest.
- `rust-version` im Workspace ist von 1.85 auf 1.89 gestiegen: Erst `rusqlite` ab 0.41 bringt ein SQLite ohne die Lücke RUSTSEC-2026-0459 mit, und das verlangt Rust 1.89.
- Aus der Antwort von openAIP folgt für später: Die App soll openAIP sichtbar als Quelle nennen (Credits und Datenstand auf der Karte). Gewünscht ist außerdem ein Link vom Datensatz zum Eintrag bei openAIP; die Kennung dafür ist im Modell, der Link ist noch nicht gebaut. Ein Abruf über die API müsste die Antwort 429 behandeln.
- Was der Lauf mit dem echten Export für DE vom 28.11.2026 gezeigt hat: Kein Luftraum hat Löcher oder mehrere Teilflächen, die höchste Obergrenze ist FL660, „unbegrenzt“ kommt nicht vor. Rund vier von fünf Hindernissen haben keine Höhenangabe (meist Windkraftanlagen aus OpenStreetMap); sie bleiben mit unbekannter Höhe im Bestand. Acht Lufträume sind befristet.
- Betriebszeiten von Lufträumen je Wochentag (`hoursOfOperation`) sind noch nicht im Modell. Ein Luftraum gilt innerhalb seiner Befristung als durchgehend aktiv; das ist die vorsichtige Seite, zeigt aber mehr an als nötig.
- Das Konfliktprotokoll vergleicht nur. Welche Quelle für welche Objektart gilt, muss für die Pipeline noch ausdrücklich festgelegt werden.
- GEO-004 ist erst abgeschlossen, wenn 20 Fälle mit echten Lufträumen von einem Menschen gegen die ICAO-Karte geprüft sind. Die jetzigen 20 Fälle sind erfunden und belegen nur die Rechnung.
- `ofd-core::spike` rechnet noch mit nackten `f64`; das Modul wird ersetzt, sobald `ofd-flight` und `ofd-alerts` existieren.
- Höhen aus dem GNSS sind keine barometrischen Höhen. `ofd-geo` vergleicht, was es bekommt; die Korrektur gehört in `ofd-flight` oder `ofd-alerts` (M7).
- WMM2025 gilt bis Ende 2029. Danach liefert `ofd-geo` einen Fehler statt einer veralteten Missweisung, bis WMM2030 eingebettet ist.
- `ofd-ffi` hat eigene Lints mit `unsafe_code = "deny"` und erlaubt unsafe nur für den von UniFFI erzeugten Code (begründet in `lib.rs`).
- Labels auf der Karte brauchen lokale Glyphen (Font-PBFs); der Spike zeichnet deshalb noch keine Texte.
- Testpiloten, Enroute-Team, NOTAM-Quelle, UL-Regeln und Hosting: siehe Implementierungsplan, „Offene Punkte“.
