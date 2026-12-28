# iOS

Die iPad-App `OpenFlightDeck`: eine Karte mit eigener Position (M5), dazu Planen, Navlog, Direct-To und Flugplatzinfos (M6), Luftraumwarnungen und Vertikalprofil (M7), gegliedert in die drei Bereiche Planung, Flug und Nachbereitung (M7b), mit Flugzeugen, Flügen, Kraftstoff, Tageslicht, Frequenzen in Flugreihenfolge und dem „Briefing“ (M7c), dazu Wetter, Niederschlagsradar und der Verkehr eines Empfängers im WLAN (M8), Steig- und Sinkflug, Masse und Schwerpunkt und eigene Checklisten (M9). Die App zeichnet, liest Sensoren und holt aus dem Netz, was der Kern verlangt. Was fliegerisch stimmen muss, rechnet der Rust-Kern; er kommt als Swift Package `OFDCore` in die App.

| Datei | Aufgabe |
| --- | --- |
| `App/Sources/AppModel.swift` | Reicht jede Aktion als Command an den Kern und holt zehnmal je Sekunde den Stand ab |
| `App/Sources/MapView.swift` | MapLibre mit dem Kartenstil aus dem Kern, Kamera, Tipp auf die Karte |
| `App/Sources/MapIcons.swift` | Zeichnet die Bilder, die der Kartenstil erwartet (Flugzeug, Flugplätze, Funkfeuer, Meldepunkte, Hindernisse, Verkehr) |
| `App/Sources/LocationSource.swift` | Fixe des eingebauten Empfängers an den Kern |
| `App/Sources/WeatherLoader.swift` | Lädt METAR und TAF, wann der Kern es verlangt, und meldet ihm Antwort oder Fehler; sichert die letzten Meldungen |
| `App/Sources/WindsLoader.swift` | Lädt die Windvorhersage für die Route (Open-Meteo, Modell ICON), wann der Kern es verlangt, und meldet ihm Antwort oder Fehler; sichert die letzte Antwort |
| `App/Sources/TrafficSource.swift` | Hört im WLAN auf einen Verkehrsempfänger (GDL90 über UDP 4000, NMEA über UDP 10110 oder TCP) und reicht die Bytes an den Kern |
| `App/Sources/ContentView.swift` | Der Rahmen nach Entwurf C3 (`docs/bedienung-c3.md`): die Karte und darauf die festen Plätze, links oben Flugdaten und Meldungen, rechts oben „Ebenen“ und „Menü“, rechts unten Nearest, links unten die Quellenzeile, unten das Band mit dem Höhenprofil; dazu die Zusammenfassung der Nachbereitung. In der Planung steht statt der Karte die Seite Planung da, mit „Karte“ und „Menü“ rechts oben; auf der Karte der Planung heißt der erste Knopf „Plan“. Was ein Bereich zeigt, sagt der Kern |
| `App/Sources/Design.swift` | Das eine Maß der Knöpfe und Felder, Farben, der Knopf auf der Karte |
| `App/Sources/FlightDataField.swift` | Das Feld Flugdaten: GS, TRK, ALT GPS und der nächste Wegpunkt; ein Tipp öffnet das QNH |
| `App/Sources/MessageFields.swift` | Die Meldungen unter den Flugdaten als gleich große Felder: Warnungen in drei Stufen, nächste Zone, Hinweise, Direct-To, „Flug beenden“; ein Tipp bestätigt |
| `App/Sources/FramePanels.swift` | Die Felder „Ebenen“ und „Menü“ und die Quellenzeile |
| `App/Sources/InspectionSheet.swift` | Der Inhalt des Blatts „Was ist hier“ mit Direct-To, „Einfügen“ im Flug und „Zur Route“ in der Planung, dazu die NOTAMs an diesem Ort |
| `App/Sources/PlanningPage.swift` | Die Seite Planung (UX-010, UX-011): Überschrift mit dem Flug, das Ergebnis in einem Feld, vier Schritte als Reiter (Route, Flugzeug, Navlog, Briefing) mit Haken, leerem Kreis oder Warnzeichen (vollständig, offen, Problem), der Inhalt des Schritts in ein oder zwei Spalten, unten fest das Höhenprofil, die Zeile mit Quelle und Stand und „Weiter“ oder „Flug starten“. Was auf der Seite steht, was offen ist und was davon ein Problem, liefert der Kern (`plan.page`); welcher Schritt, ob Seite oder Karte und ob das Profil ausgeklappt ist, hält er auch (`plan.step`, `plan.view`, `plan.profile`). Alle vier Schritte bleiben aufgebaut, solange der Bereich Planung offen ist; so behält jeder die Stelle, bis zu der gerollt wurde |
| `App/Sources/PlanPanel.swift` | Die Abschnitte der Planung (`PlanSections`: Route, Navlog, Etappen, Kraftstoff, Tageslicht, Gelände, Frequenzen in Flugreihenfolge, Lufträume entlang der Route, Briefing), die die Seite Planung auf ihre Schritte verteilt, und der Inhalt des Blatts „Navlog“ im Flug (`NavlogContent`, UX-030 und UX-031): oben das QNH, mit dem gerechnet wird, mit „Ändern“, darunter die Route mit „Info“, „Direct-To“ und „Entfernen“ je Wegpunkt, „Zeigen“ und „Einfügen“ mit Suche, dann dieselben Abschnitte wie in der Planung nur zum Lesen und die Zeiten des Flugs. Nach einer Änderung steht „Route geändert“ mit „Rückgängig“ fest über der Liste. Ein Tipp auf eine Zeile zeigt ihren Ort auf der Karte |
| `App/Sources/MapSheet.swift` | Der gemeinsame Rahmen der Blätter über der Karte (UX-030): Kopf mit „Zurück“, Überschrift, „Niedriger“, „Höher“ und „Schließen“, darunter der Inhalt (Flugplatz, Nächste Flugplätze, Was ist hier, Navlog, Checklisten, Checkliste). Welches Blatt offen ist und wie hoch, hält der Kern (`sheet.open`, `sheet.back`, `sheet.close`, `sheet.height`); `SheetLayout` rechnet, wo das Blatt steht (hoch: ganze Breite mit einem Streifen für das eigene Flugzeug darüber; quer: 600 Punkte unten links) und wie weit die Karte dafür rückt |
| `App/Sources/SimulationFrame.swift` | Der gelbe Rahmen der Simulation (UX-040): ein eigenes Fenster über allem, das keine Berührung annimmt, mit dem Wort des Kerns oben in der Mitte |
| `App/Sources/PageScaffold.swift` | Der gemeinsame Rahmen der Seiten (UX-021): Kopf mit „Zurück“, Überschrift und Unterzeile, Meldungen, unten die Zeile mit Quelle und Stand und die wichtigste Aktion; die Zeile einer Liste mit Knopf, drei Punkten, Wischen und Rückfrage vor dem Löschen (UX-020); das Feld mit Zahlen wie das Ergebnis der Planung; die Rückfrage „Änderungen verwerfen?“ |
| `App/Sources/FlightPages.swift` | Welche Seite zum Stand des Kerns gehört (`PageHost`), die Seiten „Flüge“, „Flugzeuge“ und „Flugzeug“ |
| `App/Sources/DebriefPage.swift` | Die Seite Nachbereitung: Zahlen des letzten Flugs, Uhrzeiten, Eintrag im Logbuch und was daran offen ist. Was dasteht, baut der Kern |
| `App/Sources/LoadSheetPage.swift` | Die Seite „Beladeblatt“ eines Flugzeugs: Einheiten, Leermasse, Höchstmassen, Stationen, Kraftstoff, Punkte der Hüllkurve |
| `App/Sources/LoadingSection.swift` | Der Abschnitt „Masse und Schwerpunkt“ im Schritt Flugzeug und im Navlog im Flug: Beladung je Station, Beladeplan, Urteil und die Zeichnung der Hüllkurve. Gerechnet wird im Kern |
| `App/Sources/Checklists.swift` | Der Inhalt der Blätter „Checklisten“ und „Checkliste“ mit großen Zeilen und dem Knopf „Bestätigen“, und die Seite „Checkliste“ zum Anlegen und Ändern |
| `App/Sources/NearestSheet.swift` | Der Inhalt des Blatts „Nächste Flugplätze“; ein Tipp auf die Zeile oder auf „Direct-To“ ist Direct-To, „Info“ öffnet den Flugplatz |
| `App/Sources/AirportSheet.swift` | Der Inhalt des Blatts „Flugplatz“: zuoberst die Skizze, dann Direct-To und „Einfügen“ im Flug oder „Zur Route“ in der Planung, Frequenzen, Art und Höhe, dazu METAR, Wind je Piste und TAF, die Pisten und die NOTAMs des Platzes |
| `App/Sources/AirfieldSketch.swift` | Die Skizze des Platzes oben im Blatt „Flugplatz“ (UX-041): Pisten, Nordpfeil, Wind und die Piste gegen den Wind. Zeichnet nur, was der Kern liefert (`AirfieldSketchView`); eine Anflugkarte ist es nicht, und an dieser Stelle kann später eine stehen |
| `App/Sources/NotamPage.swift` | Die Seite „NOTAM“: die NOTAMs zum Flug in Gruppen, die Zeile eines NOTAM mit Klartext und Wortlaut, Quelle und Alter der NOTAMs |
| `App/Sources/FlightPlanPage.swift` | Die Seite „Flugplan“: der VFR-Flugplan je Etappe mit Feldern, Lücken und der Meldung zum Kopieren und Weitergeben, Angaben zu Flug, Pilot und Flugzeug, und was der Pilot zum Aufgeben festhält. Die App gibt nichts auf |
| `App/Sources/LogbookPages.swift` | Die Seiten „Logbuch“ (Summen, Flüge, Weitergabe als Tabelle) und „Eintrag“ |
| `App/Sources/AlertSound.swift` | Der Warnton (in der App erzeugt) und die Mitteilung bei gesperrtem Bildschirm |
| `App/Sources/ProfilePanel.swift` | Das Höhenprofil als Band am unteren Rand, schmal oder ausgeklappt |
| `App/Sources/Format.swift` | Zahlen in deutscher Schreibweise |
| `App/Sources/SettingsPage.swift`, `PackageDownloads.swift` | Die Seite „Einstellungen“ mit ihren Abschnitten: Pakete auf dem Gerät und von der Ablage; Stand von Wetter, Höhenwind und NOTAMs; Verkehrsempfänger; Luftraumwarnungen; Quellen und Lizenzen |
| `App/Resources/Schriften/` | Schriften der Karte |
| `App/Resources/Assets.xcassets/` | Das App-Icon in den Fassungen hell, dunkel und getönt (APP-007); gezeichnet von `app-icon/icon.py`, siehe [app-icon/README.md](app-icon/README.md) |

Die Karte selbst steckt nicht in der App. Sie kommt aus signierten Datenpaketen, die die App von den Releases auf GitHub lädt und unter `Library/Pakete` ablegt: Basiskarte, Luftfahrtlayer, Navigationsdaten, Gelände und Geländeschummerung.

## Bauen

Voraussetzungen: macOS mit Apple Silicon, Xcode, XcodeGen (`brew install xcodegen`) und die Rust-Ziele für iOS:

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
```

Dann aus der Wurzel des Repos:

```bash
cargo xtask ios
```

```bash
cd apps/ios && xcodegen && open OpenFlightDeck.xcodeproj
```

`cargo xtask ios` baut `ofd-ffi` für Gerät und Simulator und legt das XCFramework samt Swift-Bindings in `OFDCore/` ab; mit `--simulator` nur für den Simulator. Beides, das Xcode-Projekt und `App/Info.plist` (XcodeGen schreibt sie aus `project.yml`, mit der Anmeldung von Ortung und Ton im Hintergrund) sind nicht eingecheckt und nach Änderungen an `ofd-ffi` oder `project.yml` neu zu erzeugen.

Für den Simulator lässt sich die App ohne Apple-Developer-Konto ad hoc signiert bauen:

```bash
xcodebuild -project apps/ios/OpenFlightDeck.xcodeproj -scheme OpenFlightDeck -sdk iphonesimulator -configuration Debug -destination 'generic/platform=iOS Simulator' -derivedDataPath apps/ios/build CODE_SIGN_IDENTITY=- CODE_SIGN_STYLE=Manual build
```

Denselben Bau macht die CI (`.github/workflows/ios.yml`), aber nur, wenn sich die App, `ofd-ffi` oder `ofd-core` ändern.

## Ausprobieren ohne zu fliegen

- **Simulation:** „Simulieren“ im Briefing der Planung, grau neben „Flug starten“. Der geplante Flug beginnt im Stand am ersten Wegpunkt, rollt, hebt ab, fliegt die Route, landet und stellt ab; ohne Route sind es zwei Platzrunden in Schönhagen (EDAZ) mit Touch-and-go, rund 14 Minuten. Die App wechselt dabei sofort in den Bereich Flug. Solange die Simulation läuft, steht ein gelber Rahmen mit dem Wort „Simulation“ um den ganzen Bildschirm (`SimulationFrame.swift`, ein eigenes Fenster über allem), und die Meldung „Simulation · Die Position ist nicht echt“ hat die Knöpfe „Anhalten“ oder „Fortsetzen“ und „Beenden“. Fixe des Empfängers zählen währenddessen nicht; rollt oder fliegt das Flugzeug wirklich, endet die Simulation von selbst. So lassen sich Warnungen und Profil am Boden ausprobieren: eine Route planen, die in eine Kontrollzone führt, eine Flughöhe wählen, „Simulieren“.
- **Zielplatz (UX-041):** Das Blatt „Flugplatz“ beginnt mit einer Skizze aus den Pistendaten mit Wind und der Piste gegen den Wind; gerechnet und formuliert im Kern (`airfieldSketch`), gezeichnet in `AirfieldSketch.swift`. Im Flug öffnet es sich 10 NM oder 5 Minuten vor dem Ziel von selbst in der niedrigsten Höhe. Zum Ausprobieren einen kurzen Flug öffnen (etwa EDAZ → EDOJ, 19 NM) und „Simulieren“: Nach rund sechs Minuten öffnet sich das Blatt. Mit einem anderen offenen Blatt (`-ofdSheet nearest`) bietet stattdessen die Meldung „Zielplatz EDOJ“ den Knopf „Öffnen“. Der Schalter dazu steht in den Einstellungen unter „Wetter und NOTAM“ und liegt unter dem Schlüssel `ofdArrivalSheet`.
- **Echte Bewegung im Simulator:** `xcrun simctl location <Gerät> start --speed=20 52.2036,13.1586 52.24,13.30` lässt die Position des Simulators mit 39 kt losfahren (die Ortung muss der App erlaubt sein). Eine laufende Simulation endet dann nach fünf Sekunden.
- **Flugzeuge und Flüge** sichert die App als einen Text unter dem Schlüssel `ofdFlights` in ihren Einstellungen; der Kern liest und schreibt ihn (`flights.restore`). Die Schlüssel `ofdPlanning` und `ofdRoute` aus der Zeit vor M7c liest sie nur noch einmal, um daraus das erste Flugzeug und den ersten Flug zu machen.
- **Beladung und Checklisten (M9):** Beladeblatt und Checklisten gehören zum Flugzeug, Beladung und Haken zum Flug; alles steht im selben Text unter `ofdFlights` (Format 2, Format 1 aus M7c wird gelesen). Zum Ausprobieren ein Flugzeug anlegen, „Beladeblatt“ einschalten und die Zahlen aus `fixtures/flight/aircraft-zweisitzer.json` eintragen; `ofd wb --aircraft fixtures/flight/aircraft-zweisitzer.json --load 1=150 --load 2=10 --fuel 60` zeigt, was die App dann zeigen muss.
- **Startargumente** für Bildschirmfotos und Tests: `-ofdSimulation YES` (Flug in der Luft entlang der Route, ohne Route ein Kreis um Schönhagen; nur noch so erreichbar), `-ofdSimFlight YES` (ganzer Flug wie „Simulieren“, ohne den Wechsel in den Bereich Flug), `-ofdNight YES` und `-ofdDay YES` (Nacht- oder Tagstil statt „Automatisch“), `-ofdNorthUp YES`, `-ofdPlan YES` (Blatt „Navlog“ im Flug offen), `-ofdProfile YES` (Band mit dem Höhenprofil ausgeklappt). Nur im Debug-Build: `-ofdPhase plan`, `fly` oder `debrief` beginnt in diesem Bereich, `-ofdPanel layers` oder `menu` mit dem offenen Feld „Ebenen“ oder „Menü“. Ohne weiteres Argument beginnt die App mit der Karte (UX-044). `-ofdPlanStep route`, `aircraft`, `navlog` oder `briefing` öffnet die Seite Planung in diesem Schritt, `-ofdPlanView page` die Seite im Schritt Route, `-ofdPlanView map` die Karte der Planung. `-ofdPage flights`, `aircraft`, `aircraft-edit`, `load-sheet` oder `logbook` öffnet diese Seite (Flugzeug und Beladeblatt für das Flugzeug des offenen Flugs), `-ofdPage debrief` die Seite der Nachbereitung und `-ofdPage debrief-map` ihre Karte, `-ofdSettings data`, `weather`, `traffic`, `alerts`, `sources` oder `about` die Einstellungen in diesem Abschnitt. `-ofdSheet navlog`, `nearest`, `checklists` oder `checklist` öffnet dieses Blatt (die Checkliste, die als nächste dran ist), `-ofdSheetHeight low`, `half` oder `high` stellt seine Höhe. Nur im Debug-Build: `-ofdTestAltitudeFt 2000` gibt jedem Fix ohne Höhe diese Höhe; der Simulator liefert keine, und ohne Höhe bleibt jede Warnung bei Vorsicht.
- **Wetter:** Die App lädt METAR und TAF von selbst, sobald es Netz gibt. `-ofdRadar YES` legt das Radar für diesen Start über die Karte (dasselbe wie die Kachel „Radar“ unter „Ebenen“), `-ofdRadar NO` nimmt es weg. `-ofdNoWeather YES` startet ohne Wetter: Die App holt weder den letzten Bestand noch lädt sie neu (für Bilder der Skizze ohne Wind). Nur im Debug-Build: `-ofdAirport EDDB` öffnet das Blatt dieses Flugplatzes, sobald Wetter geladen ist, `-ofdData YES` die Seite „Einstellungen“, `-ofdNotams YES` die Seite „NOTAM“.
- **Verkehr ohne Empfänger:** `-ofdTraffic YES` schaltet das Hören auf einen Empfänger ein (dasselbe wie der Schalter in den Einstellungen unter „Verkehrsempfänger“). `python3 tools/traffic-fixtures/replay.py fixtures/traffic/gdl90-nachgestellt.capture` spielt einen nachgestellten Mitschnitt in einer Schleife an den Simulator auf demselben Mac; mit `--host <Adresse>` an ein iPad im selben WLAN. Das eigene Flugzeug des Mitschnitts fliegt bei Schönhagen. Die Mitschnitte sind erfunden und kein Ersatz für die Probe mit einem echten Gerät.
- **Höhenwind, Flugplan und Logbuch (M11):** Den Höhenwind lädt die App von selbst, sobald der Flug Route, Flughöhe, Abflugzeit und Flugzeug hat und es Netz gibt. Eine Zwischenlandung legt man über das Zeichen am Flugplatz in der Route an. Nur im Debug-Build: `-ofdFlightPlan YES` öffnet die Seite „Flugplan“, `-ofdPage logbook` das Logbuch. Ein Startargument darf nie heißen wie ein Schlüssel, unter dem die App etwas ablegt (`ofdLogbook`, `ofdFlights`): Es verdeckt den abgelegten Stand für diesen Start. Was der Flugplan über das Flugzeug wissen will, steht als Beispiel in `fixtures/flight/aircraft-zweisitzer.json` unter `flight_plan`; `ofd fpl --aircraft fixtures/flight/aircraft-zweisitzer.json …` zeigt, was die App dann zeigen muss.
- **Ein Flug, der im Logbuch zählt, ohne zu fliegen:** `xcrun simctl location <gerät> start --speed=51.4 --interval=1 52.2041,13.1564 52.3083,13.1006` fliegt mit 100 kt von Schönhagen nach Saarmund. Davor einige Sekunden Stillstand und langsames Rollen, danach wieder. Für den Stillstand nach der Landung taugt `set` nicht: Der Simulator liefert zu einer gleichen Position keinen neuen Fix und zu `set` keine Geschwindigkeit, und die App meldet „Keine Position“. Stattdessen `start --speed=0.3 --interval=1` zwischen zwei Punkten, die 50 m auseinanderliegen: Das sind drei Minuten lang Fixe mit weniger als 1 kt, und der Kern erkennt den Stillstand.
- **Warnung im Hintergrund:** `xcrun simctl location <gerät> start --speed=51.4 --interval=1 51.42,11.875 51.42,12.30` fliegt mit 100 kt auf die Kontrollzone Leipzig zu. Mit der App im Hintergrund kommt die Warnung nach rund anderthalb Minuten als Mitteilung.
- **Mitlesen, was der Empfänger liefert:** `xcrun devicectl device process launch --console --terminate-existing --device <UDID> -- <Bundle-ID> -ofdLogFixes YES` schreibt jeden Fix mit Abstand, Alter und Genauigkeit auf die Konsole. Das iPad muss dafür entsperrt sein.
- **Position im Simulator:** `xcrun simctl location <gerät> set 52.2036,13.1586` setzt eine Position, `xcrun simctl location <gerät> clear` nimmt sie wieder weg. So lässt sich der Hinweis „Keine Position“ prüfen.

## NOTAMs von der Ablage des Testlaufs

Während des NOTAM-Testlaufs ([docs/decisions/0013-datenlauf.md](../../docs/decisions/0013-datenlauf.md)) holt die App das stündliche Paket selbst (NTM-006): beim Start, danach alle 15 Minuten und sofort, wenn sie wieder nach vorn kommt. Was zu laden ist, sagt der Kern; er prüft Signatur und Prüfsummen und nimmt nur ein Paket, das neuer ist als das geladene. Unter Einstellungen › „Wetter und NOTAM“ und auf der Seite „NOTAM“ steht unter dem Paket, wann zuletzt nachgesehen wurde oder warum das Holen scheiterte.

Die Ablage ist ein privates Repository. Die App braucht deshalb einen Lesezugang, und der steckt nur im eigenen Bau:

1. Bei GitHub ein Token anlegen, das nur lesen darf: Settings › Developer settings › Fine-grained tokens, „Resource owner“ `openflightdeck`, „Only select repositories“ `notam-test`, unter „Repository permissions“ nur „Contents: Read-only“.
2. In `apps/ios/Local.xcconfig` (nicht eingecheckt) die Zeile `OFD_NOTAM_TOKEN = github_pat_…` eintragen, dann `xcodegen` und neu bauen.

**Das Token landet lesbar in der App. Ein Bau mit dieser Zeile wird nie weitergegeben, auch nicht über TestFlight.** Ohne die Zeile holt die App nichts und verhält sich wie vorher; NOTAM-Pakete lassen sich dann weiter von Hand in die Paketablage legen. `-ofdNoNotamFeed YES` startet auch mit Token ohne Holen, für Bildschirmfotos mit einem festen Stand.

## Luftfahrtdaten von selbst aktuell

Navigationsdaten und Luftfahrtlayer hält die App selbst aktuell (APP-008, [docs/decisions/0014-luftfahrtdaten-im-takt.md](../../docs/decisions/0014-luftfahrtdaten-im-takt.md)): Sie sieht beim Start, beim Zurückkommen nach vorn und höchstens einmal in der Stunde in der Liste der Releases nach, lädt ein neues Paar und benutzt es, sobald das Flugzeug steht und der Bereich nicht „Flug“ ist. Was wann zu tun ist, sagt der Kern (`UpdateLoader.swift` holt nur). Die Ablage ist öffentlich; ein Zugang ist dafür nicht nötig. Unter Einstellungen › „Daten“ steht im Abschnitt „Von selbst aktuell“, wann zuletzt nachgesehen wurde, und der Schalter „Nur im WLAN laden“. Zu Basiskarte, Gelände und Schummerung erscheint nur eine Meldung mit „Laden“ und „Später“.

`-ofdNoUpdates YES` startet ohne Nachsehen, für Bildschirmfotos mit einem festen Stand. Nur im Debug-Bau: `-ofdCatalogFile <datei>` gibt dem Kern eine Liste der Ablage aus einer Datei, etwa um das Angebot eines großen Pakets anzusehen.

## Auf ein echtes iPad bringen

Einmalig:

1. **Team eintragen:** `apps/ios/Local.xcconfig` anlegen (wird nicht eingecheckt) mit `DEVELOPMENT_TEAM = <Team-ID>`. Ist die Bundle-ID `org.openflightdeck.app` im Team schon vergeben, zusätzlich `OFD_BUNDLE_ID = <eigene ID>`. Mit einem kostenlosen persönlichen Team läuft die App sieben Tage und muss dann neu installiert werden.
2. **Entwicklermodus am iPad:** iPad per Kabel an den Mac, „Diesem Computer vertrauen“ bestätigen. Dann am iPad unter Einstellungen › Datenschutz & Sicherheit › Entwicklermodus einschalten und neu starten.

Bauen und installieren:

```bash
cargo xtask ios && cd apps/ios && xcodegen
```

```bash
xcodebuild -project apps/ios/OpenFlightDeck.xcodeproj -scheme OpenFlightDeck -configuration Release -destination 'generic/platform=iOS' -derivedDataPath apps/ios/build -allowProvisioningUpdates build
```

```bash
xcrun devicectl device install app --device <UDID> apps/ios/build/Build/Products/Release-iphoneos/OpenFlightDeck.app
```

Beim ersten Start fragt die App nach der Ortung und zeigt die Einstellungen mit dem Abschnitt „Daten“. „Alle fehlenden laden“ holt die Pakete (rund 3,4 GB, am besten im WLAN).
