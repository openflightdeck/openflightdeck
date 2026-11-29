# ofd

Der Planer ohne Oberfläche. Er rechnet nichts selbst: Jeder Befehl baut einen Command des Kerns (`ofd-core`), führt ihn aus und gibt das Ergebnis als Text aus. Die App wird dieselben Commands benutzen.

## Route planen

```
cargo run --release -p ofd-cli -- plan --data <paketordner> EDAZ EDDC
```

`<paketordner>` ist ein Navigationsdatenpaket mit `navdata.sqlite`, `manifest.json` und `manifest.sig`, zum Beispiel das Release `navdata-de-…` von <https://github.com/openflightdeck/openflightdeck/releases>. Das Programm benutzt es nur, wenn Signatur und Prüfsummen stimmen.

Ein Wegpunkt ist eine ICAO-Ortskennung (`EDAZ`) oder Breite,Länge in Dezimalgrad (`52.2036,13.1586`; Süd und West negativ). Mindestens zwei, beliebig viele.

Die Ausgabe nennt die Route mit Länge und rechtweisendem Kurs je Leg und danach jeden Luftraum, dessen seitliche Grenze die Route kreuzt, mit Art, Klasse, Unter- und Obergrenze und dem Abschnitt der Route darin. **Nach Flughöhe wird nicht gefiltert.** Am Ende stehen immer Paket, Quelle, Datenstand und Lizenz.

## Daten ansehen

```
cargo run --release -p ofd-cli -- data --data <paketordner>
```

## Eigene Testpakete

Ein selbst gebautes Paket ist mit einem eigenen Schlüssel signiert und wird sonst abgelehnt. `--also-trust <öffentlicher Schlüssel in Hex>` lässt es für diesen einen Aufruf zu. Den öffentlichen Schlüssel nennt `ofd-pipeline public-key`.

## Ende

0: ausgeführt. 1: Fehler, etwa ein unbekannter Flugplatz oder ein abgelehntes Paket. 2: falscher Aufruf.
