# iOS

Die iPad-App `OpenFlightDeck`: eine Karte mit eigener Position (M5), dazu Planen, Navlog, Direct-To und Flugplatzinfos (M6), Luftraumwarnungen und Vertikalprofil (M7), gegliedert in die drei Bereiche Planen, Fliegen und Nach dem Flug (M7b), mit Flugzeugen, Flügen, Kraftstoff, Tageslicht, Frequenzen in Flugreihenfolge und der Liste „Bereit zum Flug“ (M7c). Die App zeichnet und liest Sensoren. Was fliegerisch stimmen muss, rechnet der Rust-Kern; er kommt als Swift Package `OFDCore` in die App.

| Datei | Aufgabe |
| --- | --- |
| `App/Sources/AppModel.swift` | Reicht jede Aktion als Command an den Kern und holt zehnmal je Sekunde den Stand ab |
| `App/Sources/MapView.swift` | MapLibre mit dem Kartenstil aus dem Kern, Kamera, Tipp auf die Karte |
| `App/Sources/MapIcons.swift` | Zeichnet die Bilder, die der Kartenstil erwartet (Flugzeug, Flugplätze, Funkfeuer, Meldepunkte, Hindernisse) |
| `App/Sources/LocationSource.swift` | Fixe des eingebauten Empfängers an den Kern |
| `App/Sources/ContentView.swift` | Umschalter zwischen den drei Bereichen und was jeder zeigt: Datenleiste, nächste Zone, Hinweise, Schaltflächen, „Flug beenden“, die Zusammenfassung nach dem Flug und die Zeile mit Quelle und Stand der Daten. Was ein Bereich zeigt, sagt der Kern |
| `App/Sources/InspectionSheet.swift` | Die Auskunft „Was ist hier“ mit Direct-To und „Zur Route“ |
| `App/Sources/PlanPanel.swift` | Die Spalte neben der Karte: beim Planen Flugzeug und Flug, Suche, Route, Angaben zum Flug, Navlog, Kraftstoff, Tageslicht, Gelände, Frequenzen in Flugreihenfolge, Lufträume entlang der Route, „Bereit zum Flug“ und „Flug starten“; im Flug dieselbe Spalte nur zum Lesen. Ein Tipp auf eine Zeile zeigt ihren Ort auf der Karte |
| `App/Sources/FlightSheets.swift` | Die Liste der Flugzeuge mit Anlegen und Ändern, und die Liste „Meine Flüge“ |
| `App/Sources/NearestSheet.swift` | Die nächsten Flugplätze; ein Tipp ist Direct-To |
| `App/Sources/AirportSheet.swift` | Flugplatzinfos: Höhe, Pisten, Frequenzen |
| `App/Sources/AlertBanner.swift` | Die Luftraumwarnungen in drei Farben; ein Tipp quittiert |
| `App/Sources/AlertSound.swift` | Der Warnton (in der App erzeugt) und die Mitteilung bei gesperrtem Bildschirm |
| `App/Sources/ProfilePanel.swift` | Das Vertikalprofil unter der Karte |
| `App/Sources/Format.swift` | Zahlen in deutscher Schreibweise |
| `App/Sources/DataScreen.swift`, `PackageDownloads.swift` | Pakete auf dem Gerät mit Quellen, Pakete von der Ablage laden |
| `App/Resources/Schriften/` | Schriften der Karte |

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

- **Simulation:** Im Bildschirm „Daten“ einschalten. Sie fliegt die geplante Route in der geplanten Höhe ab, ohne Route einen Kreis um Schönhagen (EDAZ). Die Datenleiste zeigt dann „SIMULATION“; Fixe des Empfängers zählen währenddessen nicht. So lassen sich Warnungen und Profil am Boden ausprobieren: eine Route planen, die in eine Kontrollzone führt, eine Flughöhe eintragen, Simulation einschalten.
- **Ganzer Flug:** „Ganzen Flug simulieren“ im Bildschirm „Daten“ beginnt im Stand am ersten Wegpunkt, rollt, hebt ab, fliegt die Route, landet und stellt ab; ohne Route sind es zwei Platzrunden in Schönhagen mit Touch-and-go, rund 14 Minuten. Die App wechselt dabei wie im echten Flug beim Losrollen nach Fliegen und bietet zwei Minuten nach dem Stillstand „Flug beenden“ an. Ausgeschaltet wird beides mit dem Schalter „Simulation“.
- **Flugzeuge und Flüge** sichert die App als einen Text unter dem Schlüssel `ofdFlights` in ihren Einstellungen; der Kern liest und schreibt ihn (`flights.restore`). Die Schlüssel `ofdPlanning` und `ofdRoute` aus der Zeit vor M7c liest sie nur noch einmal, um daraus das erste Flugzeug und den ersten Flug zu machen.
- **Startargumente** für Bildschirmfotos und Tests: `-ofdSimulation YES`, `-ofdSimFlight YES` (ganzer Flug), `-ofdNight YES`, `-ofdNorthUp YES`, `-ofdPlan YES` (Spalte offen), `-ofdProfile YES` (Profil offen). Nur im Debug-Build: `-ofdPhase plan`, `fly` oder `debrief` beginnt in diesem Bereich. Nur im Debug-Build: `-ofdTestAltitudeFt 2000` gibt jedem Fix ohne Höhe diese Höhe; der Simulator liefert keine, und ohne Höhe bleibt jede Warnung bei Vorsicht.
- **Warnung im Hintergrund:** `xcrun simctl location <gerät> start --speed=51.4 --interval=1 51.42,11.875 51.42,12.30` fliegt mit 100 kt auf die Kontrollzone Leipzig zu. Mit der App im Hintergrund kommt die Warnung nach rund anderthalb Minuten als Mitteilung.
- **Mitlesen, was der Empfänger liefert:** `xcrun devicectl device process launch --console --terminate-existing --device <UDID> -- <Bundle-ID> -ofdLogFixes YES` schreibt jeden Fix mit Abstand, Alter und Genauigkeit auf die Konsole. Das iPad muss dafür entsperrt sein.
- **Position im Simulator:** `xcrun simctl location <gerät> set 52.2036,13.1586` setzt eine Position, `xcrun simctl location <gerät> clear` nimmt sie wieder weg. So lässt sich der Hinweis „Keine Position“ prüfen.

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

Beim ersten Start fragt die App nach der Ortung und zeigt den Bildschirm „Daten“. „Alle fehlenden laden“ holt die Pakete (rund 3,4 GB, am besten im WLAN).
