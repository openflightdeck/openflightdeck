# OpenFlightDeck – Implementierungsplan Phase 0 und 1

Stand: 22.11.2026, Umfang von Phase 1 erweitert am 28.11.2026, Bereiche nach Flugphase (M7b) ergänzt am 29.11.2026, Flug und Flugzeug (M7c) ergänzt am 30.11.2026

## Ziel und Scope

Ziel von Phase 0 und 1 ist eine iPad-App für VFR in Deutschland, die beim Fliegen besser zu bedienen ist als jede freie Alternative und dabei verlässlich korrekte Luftraumdaten zeigt. Alles, was nicht dazu beiträgt, kommt später.

### Im MVP

- Moving Map offline mit eigener ICAO-artiger Vektorkarte, Track-up und North-up
- Luftraumwarnung mit Vorausschau, Frequenz und Vertikalprofil entlang des Tracks
- „Was ist hier“ per Tipp auf die Karte: Luftraum, Flugplatz, Distanz, Peilung, Zeit
- Routenplanung am Boden (Rubber-Band), Navlog mit Kurs, Zeit und Kraftstoff
- Der Flug als ein Ding: Flugzeug, Route, Höhe, Abflugzeit und Kraftstoff an Bord gehören zusammen; die App sagt, ob Kraftstoff und Tageslicht reichen
- Flugplatzinfos: Pisten, Frequenzen, Höhe, Platzrunde wo vorhanden
- METAR/TAF mit Flugkategorie auf der Karte, DWD-Radar als Overlay
- Verkehr über GDL90 und FLARM-NMEA (Stratux, SkyEcho, FLARM-Geräte)
- Direct-To und Nearest mit großem Button, Track-Aufzeichnung mit GPX-Export
- Tag-, Nacht- und Farbsehschwäche-Theme, Datenalter und Quelle immer sichtbar
- Flugzeugprofile mit Leistungsdaten, Masse und Schwerpunkt (inklusive UL 600 kg)
- Eigene Checklisten pro Flugzeug, im Flug abhakbar
- Grafische NOTAMs mit Klartext, aktive Sperrgebiete (ED-R, TRA)
- Höhenwind und Wolkenprognose, Strecken mit mehreren Etappen, VFR-Flugplanaufgabe, automatisches Logbuch

Die Planungsfunktionen ab Flugzeugprofilen standen ursprünglich in Phase 2. Am 28.11.2026 wurde entschieden, dass sie zum MVP gehören: Die ersten Testflüge finden erst statt, wenn sie eingebaut sind.

### Bewusst nicht im MVP

- IFR, Plates, Airways, IFR-Flugplanaufgabe
- Weitere Länder, Android (Phase 2)
- Web-Planer (Phase 4), Accounts, Cloud-Sync
- Synthetic Vision

### Definition of Done für Phase 1

- 20 dokumentierte Testflüge mit gültigem PIC ohne Absturz und ohne falsche Luftraumwarnung
- TestFlight-Beta mit mindestens 50 Piloten
- Über 99,5 % absturzfreie Sessions
- Jede Luftraumdarstellung in Deutschland stichprobenartig gegen die ICAO-Karte geprüft

## Architekturentscheidungen

Rust besitzt alles, was fliegerisch richtig sein muss; die iPad-App zeichnet nur und liest Sensoren. So läuft dieselbe Logik später unverändert auf Android, im Web und in Tests.

| Entscheidung | Wahl | Begründung |
| --- | --- | --- |
| Kernlogik | Rust-Workspace | Luftraumgeometrie, Warnungen, Route, Navlog, Datenzugriff an einer Stelle, testbar ohne Gerät |
| Brücke zur App | UniFFI, Ferrostar-Muster | erzeugt Swift-Bindings automatisch, später Kotlin für Android |
| Oberfläche | SwiftUI, iPad zuerst | Split View, VoiceOver, Hintergrundortung, beste UX |
| Karte | MapLibre Native iOS (Metal) | produktionsreif, Vektorkarten, Labels mit Kollisionserkennung, freie Styles |
| Kartenformat | PMTiles, offline auf dem Gerät | MapLibre Native liest PMTiles nativ: pmtiles:// wird seit MapLibre Native iOS v6.10.0 (Januar 2025) unterstützt; die URL muss vollständig angegeben sein |
| Navdaten auf dem Gerät | SQLite mit R*Tree, über rusqlite | schnelle räumliche Abfragen („Was ist hier“, Warnungen), ein File pro Datenpaket |
| Datenquellen MVP | openAIP, open flightmaps, OSM, Copernicus DEM, NOAA, DWD | alle frei nutzbar; openAIP-Freigabe schriftlich bestätigen lassen |
| Datenaufbereitung | eigener Server-Job, nicht auf dem Gerät | App lädt fertige, signierte Pakete; keine Abhängigkeit von Drittanbieter-APIs im Flug |
| Lizenz | MPL-2.0 für die App, MIT/Apache-2.0 für Bibliotheken | App-Store-tauglich, Bibliotheken für andere Projekte nutzbar |

Zwei Dinge legen wir jetzt schon fest, weil sie später teuer zu ändern sind:

- **Alles ist ein Command:** Jede Nutzeraktion ist ein Befehl im Rust-Kern mit ID, Parametern und Test. SwiftUI, CLI und ein späterer MCP-Kanal rufen dieselben Befehle auf. Das macht die App für Coding-Agenten steuerbar und testbar.
- **Einheiten und Bezugssysteme explizit:** Höhen immer mit Bezug (AMSL, AGL, FL), Winkel immer mit Bezug (rechtweisend oder missweisend), als eigene Typen im Rust-Kern. Verwechslungen hier sind die gefährlichsten Fehler eines EFB.

## Repository, Tooling und agentischer Workflow

Ein Monorepo unter github.com/openflightdeck enthält Kern, App, Datenpipeline und Dokumentation, damit Agenten und Menschen immer den ganzen Zusammenhang sehen.

### Struktur

```
openflightdeck/
  crates/
    ofd-units      Typen für Höhen, Winkel, Distanzen mit Bezugssystem
    ofd-geo        Geodäsie, Luftraumgeometrie, Schnitte mit Route und Profil
    ofd-navdata    Import openAIP/open flightmaps, SQLite mit R*Tree, Abfragen
    ofd-wx         METAR/TAF-Parser, Flugkategorien, Radar-Metadaten
    ofd-traffic    GDL90, FLARM-NMEA, Geräteerkennung
    ofd-notam      NOTAM-Leser: Wortlaut nach ICAO, Zeitplan, Geometrie, Q-Code (seit M10)
    ofd-flight     Route, Navlog, Kraftstoff, Flugzustand, Track-Aufzeichnung
    ofd-alerts     Luftraum-Vorausschau, Priorisierung, Entprellung
    ofd-core       App-Zustand, Commands, Effekte
    ofd-ffi        UniFFI-Bindings für Swift
    ofd-cli        Headless-Planer, Fixture-Läufer, später MCP-Kanal
  pipeline/        Server-Jobs: Datenpakete, Vektorkacheln, Style-JSON
  apps/ios/        SwiftUI-App mit MapLibre
  design/          Tokens, Symbolik-Spezifikation, Komponentenkatalog
  fixtures/        geprüfte Testdaten: Lufträume, Routen, GDL90-Mitschnitte
  docs/            parity.md, decisions/, STATUS.md
  xtask/           Build- und Prüfaufgaben
  AGENTS.md
```

### Werkzeuge

- **Rust:** stable Toolchain, `cargo xtask ci` als einziges Gate (fmt, clippy mit Warnungen als Fehler, Tests, Layer-Prüfung)
- **iOS:** Xcode, Swift Package für die generierten Bindings, XCFramework aus `ofd-ffi`
- **CI:** GitHub Actions, Linux für den Kern, macOS-Runner für den iOS-Build
- **Sicherheit:** cargo-deny für Lizenzen und Abhängigkeiten, signierte Releases, SBOM

### Arbeiten mit Claude Code

- **AGENTS.md** legt die Regeln fest: Session startet mit `docs/STATUS.md`, eine Aufgabe pro Branch, kein Panic im Produktivcode, jede Fehlerbehebung bekommt einen Regressionstest, `cargo xtask ci` muss grün sein.
- **docs/parity.md** listet jede Funktion mit Akzeptanzkriterium und Test-ID. Agenten arbeiten Zeile für Zeile ab; ein grüner Test ist der Nachweis, nicht die Behauptung.
- **Agenten im Kern, Mensch bei der Fliegerei:** Agenten bauen vor allem in den Rust-Crates, wo Tests schnell und eindeutig sind. Fixtures zu Lufträumen, Höhen und Missweisung prüfst du selbst gegen die ICAO-Karte, bevor sie als Wahrheit gelten.
- **Parallele Agenten** arbeiten in getrennten git-Worktrees mit eigenem Build-Verzeichnis.
- **Review-Regel:** Änderungen an `ofd-geo`, `ofd-alerts` und `ofd-units` gehen nie ohne deine Durchsicht in `main`.

## Datenpipeline

Die Pipeline läuft auf einem kleinen Server und erzeugt pro Region versionierte, signierte Pakete; die App lädt sie und funktioniert danach komplett offline. Das ist der erste Baustein, weil ohne korrekte Daten keine Karte und keine Warnung entsteht.

### Ablauf

1. **Abholen:** openAIP (Flugplätze, Lufträume, Navaids, Hindernisse) und open flightmaps (Meldepunkte, Platzrunden, Naturschutzgebiete) per API bzw. Export, dazu OSM-Basisdaten für Deutschland und Copernicus DEM GLO-30.
2. **Normalisieren:** In Rust (`ofd-navdata`) in ein gemeinsames Modell überführen: Luftraumklasse, Unter- und Obergrenze mit Bezug, Geometrie, Quelle, Gültigkeit. Konflikte zwischen Quellen werden protokolliert, nicht stillschweigend gelöst.
3. **Prüfen:** Automatische Checks (geschlossene Polygone, plausible Höhen, keine doppelten Objekte) plus Vergleich gegen geprüfte Fixtures. Ein fehlgeschlagener Check stoppt die Veröffentlichung.
4. **Bauen:** Navdaten als SQLite mit R*Tree-Index; Kartenkacheln als PMTiles (Basiskarte, Geländeschummerung, Luftfahrtlayer getrennt); Style-JSON aus der Symbolik-Spezifikation generiert.
5. **Ausliefern:** Paket mit Manifest (Version, Quellen, Datenstand, Prüfsummen, Signatur) auf einem statischen Host; die App prüft die Signatur vor der Nutzung.
6. **Aktualisieren:** Wöchentlicher Lauf plus Lauf zum AIRAC-Stichtag (alle 28 Tage); die App zeigt das Datenalter dauerhaft an und warnt bei veralteten Paketen.

### Wetter

METAR, TAF und SIGMET kommen aus den Sammeldateien von aviationweather.gov, die der Server minütlich spiegelt; so bleibt die App unter dem Limit der NOAA-API. DWD-Radar wird als Kachelsatz bereitgestellt. Wetter ist online-only und klar als ergänzend gekennzeichnet.

**Stand mit M8 (1.12.2026):** Gebaut ist es ohne den Server. Die App lädt METAR und TAF für ein Rechteck um Deutschland direkt bei aviationweather.gov, in dem Takt, den der Kern vorgibt (METAR alle 10, TAF alle 30 Minuten, nach Fehlern und nach der Antwort 429 seltener), und das Radarbild als Kacheln direkt beim Kartendienst des DWD. Die letzten Meldungen bleiben mit ihrem Alter auf dem Gerät, auch ohne Netz. SIGMET sind nicht gebaut. Der Server bleibt für die Beta vorgemerkt; die Festlegungen stehen in [decisions/0009](decisions/0009-wetter-und-verkehr.md).

### Kosten und Betrieb

Für das MVP reicht ein kleiner VPS plus statischer Speicher (z.B. ein S3-kompatibler Bucket). Grobe Größenordnung: niedriger zweistelliger Euro-Betrag pro Monat (Schätzung). Alle Attributionen (openAIP, open flightmaps, OSM, Copernicus/DLR/Airbus, DWD, NOAA) erscheinen in einem Credits-Bildschirm.

## Rust-Kern

Der Kern wird von unten nach oben gebaut: erst Einheiten und Geometrie, dann Daten, dann Logik, zuletzt die Brücke zur App. Jede Schicht ist ohne iPad vollständig testbar.

| Reihenfolge | Crate | Liefert | Kernabhängigkeiten |
| --- | --- | --- | --- |
| 1 | ofd-units | Höhe (AMSL/AGL/FL), Kurs (rechtweisend/missweisend), Distanz, Geschwindigkeit als eigene Typen | uom oder eigene Newtypes |
| 2 | ofd-geo | Großkreis, Peilung, Luftraum-Polygone, Schnitt Route–Luftraum, Profil entlang Track, Missweisung | geo, geographiclib-rs |
| 3 | ofd-navdata | Import, SQLite-Schema mit R*Tree, Abfragen: „Was ist hier“, Flugplätze im Umkreis, Lufträume entlang Route | rusqlite, serde |
| 4 | ofd-wx | METAR/TAF-Parsing, Flugkategorie (VFR, MVFR, IFR, LIFR), Alter der Meldung | metar-taf-parser |
| 5 | ofd-traffic | GDL90 über UDP, FLARM-NMEA über TCP, Ziel-Liste mit relativer Höhe, NoTrack-Regel | gdl90 (erweitert), eigener NMEA-Parser |
| 6 | ofd-flight | Route, Navlog (Kurs, Zeit, Kraftstoff, Wind), Flugzustand, Track-Aufzeichnung, GPX | ofd-geo |
| 7 | ofd-alerts | Luftraum-Vorausschau (Zeit bis Eintritt), Hinweis/Vorsicht/Warnung, Entprellung, Quittieren | ofd-geo, ofd-flight |
| 8 | ofd-core | App-Zustand, Commands, Ereignisse an die Oberfläche | alle obigen |
| 9 | ofd-ffi | UniFFI-Schnittstelle, XCFramework für iOS | uniffi |

### Schnittstelle zur App

Die App gibt Positionen (10 Hz), Geräteereignisse und Nutzeraktionen in den Kern. Der Kern liefert einen kompakten Anzeigezustand zurück: eigene Position, aktive Warnung, nächster Wegpunkt mit ETE, Verkehrsziele, Profil-Daten. Kartengeometrie fließt nicht durch die Brücke; MapLibre liest die PMTiles direkt, der Kern liefert nur dynamische Overlays (Route, Track, Verkehr, Warnzonen) als kleines GeoJSON.

### Erster Prototyp-Spike

Vor dem eigentlichen Bau prüft ein Spike die zwei offenen technischen Fragen: ob UniFFI-Aufrufe bei 10 bis 20 Hz mit Overlay-Updates auf dem iPad flüssig bleiben, und ob MapLibre lokale PMTiles-Dateien aus dem App-Container zuverlässig lädt.

## iPad-App

Die App hat drei klar getrennte Bereiche auf derselben Karte: Planen am Boden mit allen Eingaben, Fliegen mit großen Zielen und nur Tippen und Wischen, Nach dem Flug mit Track, Zeiten und Logbuch. Gleiche Aktion, gleicher Ort, in allen Bereichen. Jeder Bereich zeigt nur, was in dieser Phase gebraucht wird.

Bis M6 stand alles auf einem Bildschirm. Am 29.11.2026 hat Rene entschieden, die Gliederung als eigenen Meilenstein M7b direkt nach M7 zu bauen, bevor mit M8 bis M11 die übrigen Bildschirme dazukommen.

### Bereiche

| Bereich | Wann | Zeigt | Zeigt bewusst nicht |
| --- | --- | --- | --- |
| Planen | am Boden | Karte mit Planungsspalte: Route, Navlog, Wetter, Flugzeug, NOTAMs, Flugplan; Daten und Einstellungen | Datenleiste, Direct-To, Nearest, rote Meldung zur fehlenden Position |
| Fliegen | vom Losrollen bis zum Abstellen | vollflächige Karte, geplante Strecke, Datenleiste, nächster Wegpunkt, nächste Zone mit Frequenz, Warnungen, Vertikalprofil, Direct-To und Nearest, Checklisten | Routeneingabe ohne Bestätigung, Eingaben fürs Navlog, Daten laden, Einstellungen |
| Nach dem Flug | nach der Landung | geflogener Track, Flugzeiten, Logbucheintrag, Export | alles aus Planen und Fliegen |

### Wechsel zwischen den Bereichen

- Ein Umschalter an fester Stelle zeigt immer den Bereich und wechselt ihn von Hand. Am Ende der Planung steht zusätzlich „Flug starten“.
- **Automatisch nach Fliegen**, sobald das Flugzeug rollt. Startwert: schneller als 10 kt für 5 Sekunden; der Wert wird im Simulator und in den ersten Flügen eingestellt.
- **Nie automatisch aus Fliegen heraus.** Steht das Flugzeug nach einem Flug 2 Minuten, bietet die App „Flug beenden“ an; erst der Tipp führt zu Nach dem Flug. Platzrunden, Touch-and-go und Zwischenstopps ändern den Bereich nicht.
- Zurück nach Planen geht im Flug nur mit Bestätigung, solange sich das Flugzeug bewegt.
- Bei Positionsverlust und nach einem Neustart der App im Flug bleibt die App im Bereich Fliegen oder kehrt dorthin zurück.
- **Der Bereich bestimmt nur die Anzeige.** Position, Warnungen und Aufzeichnung laufen unabhängig vom Bereich, sobald sich das Flugzeug bewegt. Eine Warnung erscheint auch, wenn der Pilot im Flug im Bereich Planen ist.
- Abheben und Aufsetzen erkennt der Kern getrennt vom Bereich, für Flugzeiten und Logbuch. Die Schwelle kommt seit M9 aus dem Flugzeugprofil, wenn es die Mindestgeschwindigkeit nennt; sonst gilt ein fester Wert.

Der Bereich ist Zustand im Kern (`ofd-core`) und wird über Commands gewechselt; die Erkennung von Rollen, Abheben und Aufsetzen liegt in `ofd-flight`. Die Oberfläche zeigt nur an. Was beim Bauen von M7b dazu festgelegt wurde, steht in `docs/decisions/0007-bereiche-nach-flugphase.md`.

### Nächste Zone

Im Bereich Fliegen steht unter dem nächsten Wegpunkt eine ruhige Zeile mit dem nächsten Luftraum auf dem Kurs und in der Flughöhe, in dem der Pilot etwas tun muss: Zeit bis zum Eintritt, Rufname der Stelle und Frequenz. Wird es eng, übernimmt das Warnbanner aus M7. Steht keine Zone an, nennt die Zeile die FIS-Frequenz des Sektors, in dem das Flugzeug fliegt. Kurz vor dem Ziel wechselt sie auf den Zielplatz mit Frequenz, Pisten und Platzhöhe. (Gebaut mit M7c: näher als zehn Seemeilen am Zielplatz.) Voraussetzung ist die Frequenz am Luftraum im Datenmodell: openAIP liefert sie, der Import übernimmt sie bis M7 noch nicht.

### Flug und Flugzeug

Bis M7 tippt der Pilot beim Planen sieben Zahlen ein: Reisegeschwindigkeit, Verbrauch, Reserve, Flughöhe, QNH, Windrichtung und Windstärke. Im Kern gibt es dafür einen einzigen Satz Werte, der für jede Route gilt. Am 30.11.2026 hat Rene entschieden, das als eigenen Meilenstein M7c direkt nach M7b zu ändern. Der Grundsatz: Jede Angabe wird nur einmal gemacht und kommt von dort, wo sie hingehört, und die App gibt Antworten statt Zahlen.

| Angabe | Kommt von | Ab |
| --- | --- | --- |
| Reisegeschwindigkeit, Verbrauch | Flugzeugprofil | M7c |
| Reserve | Vorgabe im Flugzeugprofil, je Flug änderbar | M7c |
| Flughöhe, Abflugzeit, Kraftstoff an Bord | Flug | M7c |
| QNH | METAR der nächsten Station, mit Quelle und Alter, von Hand überschreibbar | M8 (Vorschlag) |
| Wind | Höhenwind aus der Vorhersage je Leg, von Hand überschreibbar | M11 |

**Flugzeugprofil, Stufe 1 (M7c).** Ein Flugzeug wird einmal angelegt und danach nur noch ausgewählt. Es trägt Name und Kennzeichen, die Art (Motorflugzeug, UL, Motorsegler), Reisegeschwindigkeit (TAS), Verbrauch im Reiseflug, ausfliegbaren Tankinhalt, eine Reserve als Vorgabe und die Einheit der Geschwindigkeit (kt oder km/h, wie auf dem Fahrtmesser).

- Eine Zeile oben in „Planen“ nennt das Flugzeug; ein Tipp öffnet die Liste, ein zweiter wählt. Navlog und Kraftstoff rechnen sofort neu.
- Ein neuer Flug nimmt das zuletzt benutzte Flugzeug.
- Die Werte, die vor M7c in der App standen, werden zum ersten Profil.
- Ohne Flugzeug gibt es Route, Lufträume und Gelände wie bisher, aber kein Navlog. Der Kern erfindet kein Standardflugzeug.
- Jeder Nutzer legt sein Flugzeug selbst an; die App ist nicht auf bestimmte Muster zugeschnitten (Rene, 30.11.2026). Mitgelieferte Zahlen für gängige Muster gibt es in Stufe 1 nicht, weil ungeprüfte Leistungsdaten nicht in die App gehören. Das Profil zeigt, wann seine Angaben zuletzt geändert wurden.
- Die Einheit folgt dem Flugzeug: Steht im Profil km/h, zeigt die App für dieses Flugzeug Geschwindigkeiten in km/h. Umgerechnet wird nur über `ofd-units`.

**Stufe 2 (M9)** bleibt, was gegen das Flughandbuch geprüft werden muss: Steig- und Sinkflug im Navlog, Masse und Schwerpunkt mit Hüllkurve, Checklisten pro Flugzeug, die Schwelle für Abheben und Aufsetzen. Gebaut am 1.12.2026; wie, steht in [decisions/0010](decisions/0010-flugzeug-und-checklisten.md). Checklisten, die zur Flugphase von selbst angeboten werden, sind nicht dabei.

**Der Flug.** Ein Flug fasst zusammen, was zusammengehört: Flugzeug, Route, geplante Höhe, Abflugzeit und Kraftstoff an Bord, später Beladung (M9) und Etappen (M11). Derselbe Flug wird geplant, geflogen und steht danach mit seinen Zeiten im Logbuch. Die Bereiche aus M7b sagen, in welcher Phase der Pilot ist; der Flug sagt, wovon gerade die Rede ist. Eine Liste „Meine Flüge“ bietet „Noch einmal fliegen“ und „Rückflug“.

**Urteil zum Kraftstoff.** Aus Kraftstoff an Bord (Vorgabe: voll), Verbrauch und Reserve sagt die App, ob es reicht, und nennt den Rest bei der Landung als Menge und als Zeit, dazu den Rest an jedem Wegpunkt. Im Flug nennt sie ab dem Abheben die Uhrzeit, bis zu der der Kraftstoff reicht. Das ist gerechnet und nicht gemessen, und so steht es da.

**Abflugzeit und Tageslicht.** Mit der Abflugzeit rechnet der Kern Sonnenuntergang und Ende der bürgerlichen Dämmerung am Ziel und hält sie gegen die Ankunftszeit. Dieselbe Zeit nutzen später der TAF zur Ankunft (M8), die NOTAMs (M10) und der Höhenwind (M11).

**„Bereit zum Flug“.** Vor „Flug starten“ steht eine Liste. Jede Zeile hat einen von vier Zuständen (in Ordnung, Hinweis, Problem, nicht geprüft) mit Grund, und ein Tipp führt an die Stelle, um die es geht. Mit M7c: Daten aktuell, Abstand zum Gelände, Lufträume mit Freigabe samt Frequenz, Kraftstoff, Tageslicht. Jeder spätere Meilenstein fügt seine Zeile hinzu (Wetter, Masse und Schwerpunkt, NOTAMs, Flugplan). Die Liste nennt nie ein Gesamturteil: Sie sagt, was die App geprüft hat, und ausdrücklich, was sie nicht prüfen kann.

**Frequenzen in Flugreihenfolge.** Aus der Route entsteht eine Liste vom Startplatz über die FIS-Sektoren und jede Zone, in der jemand zu rufen ist, bis zum Zielplatz, mit Rufname, Frequenz und Strecke. Sie benutzt dieselbe Regel wie die Warnung (ALR-010). Fehlt eine Frequenz in den Daten, steht das da.

**Zeile und Karte hängen zusammen.** Jede Zeile, die einen Ort hat, zeigt ihn auf der Karte, wenn man sie antippt: Ein Luftraum leuchtet auf, bei einem Wegpunkt oder Leg springt die Karte dorthin. Das gilt überall gleich.

Flugzeuge und Flüge sind Zustand im Kern (`ofd-core`) und werden über Commands angelegt, geändert und gewählt; die Typen und die Rechnung liegen in `ofd-flight`. Gespeichert wird auf dem Gerät, ohne Konto. Was beim Bauen von M7c dazu festgelegt wurde, steht in `docs/decisions/0008-flug-und-flugzeug.md`; der Sonnenstand für das Tageslicht liegt in `ofd-geo`.

Der Vorschlag mit allen Ideen und ihrer Einordnung: <https://claude.ai/artifact/TnbRdvkGF6hKTBd1FeEM1o>. Für die Meilensteine nach M7c vorgeschlagen, aber noch nicht beschlossen: QNH aus dem Wetter und Wind je Piste am Ziel (M8); Checklisten, die zur Flugphase von selbst angeboten werden, Wahl der Höhe im Profilbild und Plätze, die zum Flugzeug passen (M9); ein Profil, das aus den Flügen lernt (M11).

### Bildschirme

| Bildschirm | Inhalt | Bereich |
| --- | --- | --- |
| Karte (Fly) | vollflächige Karte, Datenleiste oben (GS, TRK, ALT, nächster Wegpunkt, ETE), Zeile „Nächste Zone“, einklappbares Vertikalprofil unten, großer Direct-To/Nearest-Button | Fliegen |
| Warnbanner | Hinweis, Vorsicht (Amber), Warnung (Rot mit Ton), Quittieren mit einem Tipp | alle, sobald sich das Flugzeug bewegt |
| Was ist hier | Sheet nach Tipp auf die Karte: Lufträume mit Grenzen, Flugplatz, Distanz, Peilung, Zeit | alle |
| Planen | Flugzeug und Flug wählen, Route per Rubber-Band und Suche, Flughöhe, Abflugzeit, Kraftstoff an Bord, Navlog-Tabelle, Wind, Frequenzen in Flugreihenfolge, „Bereit zum Flug“ | Planen; im Flug Navlog und Frequenzen nur lesend |
| Flugzeuge | Profile anlegen, ändern, duplizieren | Planen |
| Meine Flüge | geplante und geflogene Flüge, „Noch einmal fliegen“, „Rückflug“ | Planen, Nach dem Flug |
| Flugplatz | Pisten, Frequenzen, Höhe, METAR/TAF, Platzrunde | alle |
| Verkehr | Geräteverbindung, Status, Liste der Ziele | einrichten in Planen, Ziele in Fliegen |
| Checklisten | anlegen und pro Flugzeug pflegen, im Flug abhaken | anlegen in Planen, abhaken in Fliegen |
| Zusammenfassung des Flugs | Track, Block- und Flugzeiten, Logbucheintrag, GPX-Export | Nach dem Flug |
| Daten | Pakete laden, Datenstand, Quellen, Credits | Planen, Nach dem Flug |
| Einstellungen | Themes, Einheiten, Warnschwellen, Datenleiste | Planen, Nach dem Flug |

### Kartenintegration

MapLibre Native als SwiftUI-View; Basiskarte, Gelände und Luftfahrtlayer kommen aus lokalen PMTiles, dynamische Overlays aus dem Rust-Kern. Track-up rotiert die Karte, die Beschriftungen bleiben lesbar. Die Symbolik folgt ICAO Annex 4 und der DFS-Konvention; statische Sperrgebiete werden entsättigt gezeichnet, damit kräftiges Rot den aktiven Warnungen vorbehalten bleibt.

### Ortung und Sensoren

- CoreLocation mit Hintergrundmodus für Navigation, damit Warnungen auch bei gesperrtem Bildschirm laufen
- Positionspriorität: externer Empfänger (GDL90-Ownship), internes GNSS, manueller Fallback
- Local-Network-Freigabe für UDP und TCP zu Stratux und FLARM
- Verlust der Position wird sofort sichtbar: Flugzeugsymbol verschwindet, Banner erscheint

### Designsystem

Tokens in physischen Millimetern statt Punkten: mindestens 15 mm Touch-Fläche, 22 mm für Primäraktionen im Flug, Feedback unter 100 ms, 200 ms Entprellung nach einer Berührung. Drei Themes: Tag, Nacht (dunkel, kein Rotfilter), Farbsehschwäche (Muster statt Farbe). Die Tokens liegen in `design/` und werden für Swift und den Kartenstyle generiert.

## Meilensteine

Fünfzehn Meilensteine führen vom leeren Repository zur TestFlight-Beta; jeder endet mit einem prüfbaren Kriterium, nicht mit einem Datum. M0 bis M4 bilden Phase 0, M5 bis M12 Phase 1. M7b kam am 29.11.2026 dazu, M7c am 30.11.2026; die Nummern der übrigen Meilensteine bleiben, wie sie sind.

| # | Meilenstein | Abnahmekriterium |
| --- | --- | --- |
| M0 | Fundament | Repo, AGENTS.md, parity.md, `cargo xtask ci` grün in CI; Domains und GitHub-Organisation gesichert; openAIP-Freigabe angefragt |
| M1 | Spike | iPad zeigt eine lokale PMTiles-Karte mit Overlay aus Rust bei 10 Hz flüssig |
| M2 | Einheiten und Geometrie | `ofd-units` und `ofd-geo` mit Tests; Schnitt Route–Luftraum stimmt für 20 geprüfte Fixture-Fälle |
| M3 | Datenpipeline Deutschland | Paket mit Navdaten und Karte für DE, Prüfungen grün, signiert ausgeliefert |
| M4 | Headless-Planer | `ofd-cli` plant eine Route durch Deutschland und listet alle durchflogenen Lufträume mit korrekten Grenzen |
| M5 | Moving Map | iPad-App mit Karte, eigener Position, Track-up, „Was ist hier“, Tag- und Nachttheme |
| M6 | Planen und Navlog | Route am Boden bauen, Navlog mit Wind und Kraftstoff, Direct-To, Nearest |
| M7 | Warnungen und Profil | Luftraum-Vorausschau mit drei Stufen und Ton, Vertikalprofil; Simulatorflüge ohne Fehlalarm |
| M7b | Bereiche nach Flugphase | App in drei Bereichen (Planen, Fliegen, Nach dem Flug); Wechsel nach Fliegen beim Losrollen, heraus nur per Tipp; Zeile „Nächste Zone“ mit Rufname und Frequenz; simulierte Flüge mit Platzrunde und Touch-and-go ohne falschen Wechsel |
| M7c | Flug und Flugzeug | Ein Flug lässt sich mit einem gewählten Flugzeug planen, ohne eine Leistungszahl zu tippen; die App sagt, ob Kraftstoff und Tageslicht reichen; ein Wechsel des Flugzeugs rechnet alles neu; die bisherigen Eingaben sind als erstes Profil erhalten |
| M8 | Wetter und Verkehr | METAR/TAF auf der Karte, DWD-Radar, Verkehr von Stratux und FLARM mit relativer Höhe |
| M9 | Flugzeug und Checklisten | Steig- und Sinkflug aus dem Flugzeugprofil im Navlog, Masse und Schwerpunkt stimmt mit der Handrechnung aus dem Flughandbuch, eigene Checklisten im Flugmodus bedienbar |
| M10 | NOTAMs und Sperrgebiete | NOTAMs grafisch und im Klartext, für 10 Routen vollständig gegenüber dem DFS-Briefing; aktive ED-R und TRA stimmen |
| M11 | Höhenwind, Etappen, Flugplan, Logbuch | Navlog rechnet mit Prognosewind, Strecken mit mehreren Etappen, VFR-Flugplan aufgegeben und bestätigt, Logbuch füllt sich automatisch |
| M12 | Beta | Track-Aufzeichnung, Credits, Disclaimer; 20 Testflüge, TestFlight mit 50 Piloten |

Die Reihenfolge ist bewusst so gewählt, dass die fliegerisch heikelsten Teile (Geometrie, Daten, Warnungen) früh und ohne Oberfläche getestet werden. Die App kommt erst dazu, wenn der Kern nachweislich richtig rechnet.

## Tests und Qualität

Qualität wird auf vier Ebenen geprüft, von schnell und automatisch bis langsam und echt; erst wenn alle vier grün sind, geht eine Version an Tester.

1. **Unit- und Property-Tests im Kern:** Geometrie, Einheiten, Navlog und Warnlogik; Fuzzing für alle Parser (openAIP, METAR, GDL90, NMEA). Läuft bei jedem Commit.
2. **Fixture-Tests:** von dir geprüfte Wahrheiten, z.B. „Route EDAZ–EDDC schneidet diese Lufträume mit diesen Grenzen“. Jede gefundene Abweichung im Flug wird zu einem neuen Fixture.
3. **Simulator- und Replay-Tests:** aufgezeichnete GDL90- und NMEA-Ströme sowie simulierte Flüge laufen headless durch `ofd-cli`; geprüft werden Warnzeitpunkte und Fehlalarme.
4. **Golden-Screenshots und Testflüge:** Kartendarstellung je Theme gegen Referenzbilder, Bedientests auf dem iPad, dann echte Testflüge mit Protokoll.

Zusätzlich gilt ab dem ersten Release: Absturzberichte ohne personenbezogene Daten, sichtbarer Datenstand in der App und ein klarer Disclaimer beim ersten Start.

## Erste Schritte und offene Punkte

Die ersten Schritte sind organisatorisch und in wenigen Abenden erledigt; danach startet M0 im Repository.

### Diese Woche

- [ ] openflightdeck.com, .org und .app registrieren
- [ ] GitHub-Organisation „openflightdeck“ anlegen, Lizenzdateien (MPL-2.0, MIT/Apache-2.0) und DCO einrichten
- [ ] openAIP: API-Schlüssel beantragen und Nutzung für eine freie App schriftlich bestätigen lassen
- [ ] open flightmaps: Lizenztext anfordern
- [ ] Apple Developer Program, iPad mit Mobilfunk-Modul (für GNSS) bereitlegen
- [ ] Verkehrsempfänger organisieren, z.B. Stratux Europe Edition
- [ ] Claude-Projekt mit Konzept und diesem Plan anlegen, AGENTS.md als erste Aufgabe

### Offene Punkte

- **Testpiloten:** Wer fliegt die 20 Testflüge, solange deine eigene Lizenz noch im Aufbau ist? Verein oder Bekannte früh ansprechen.
- **Enroute-Team:** Kontakt aufnehmen, Abgrenzung und mögliche Zusammenarbeit bei Datenaufbereitung klären.
- **NOTAMs:** FAA NMS liefert deutsche NOTAMs (Staging-Test 23.11.2026); vor M10 Vollständigkeit gegen das DFS-Briefing prüfen und Produktivzugang beantragen.
- **Aktive Sperrgebiete:** Freie Quelle für die Aktivierung von ED-R und TRA finden und Nutzung klären (vor M10).
- **VFR-Flugplan:** Weg für die Aufgabe aus der App klären, Schnittstelle und Bedingungen (vor M11).
- **UL-Regeln:** Kartenmitführungspflicht und Besonderheiten für UL mit DULV oder DAeC klären.
- **Hosting:** Server und Bucket auswählen, sobald M3 ansteht.
