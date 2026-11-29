# Pipeline

Server-Jobs von OpenFlightDeck: aus den Exportdateien einer Quelle ein geprüftes, signiertes Datenpaket bauen, und die Karte dazu.

## Paket bauen

```
cargo run --release -p ofd-pipeline -- build \
  --input <ordner mit de_asp.json, de_apt.json, de_nav.json, de_obs.json, de_rpp.json> \
  --prefix de --as-of 2026-11-28 \
  --region DE --version 2026-11-28.1 \
  --source openAIP --license "<wie mit der Quelle geklärt>" --attribution "<wie die Quelle sie verlangt>" \
  --out <ausgabeordner> --key-file <schlüsseldatei>
```

Was passiert:

1. Die Dateien werden gelesen und ins gemeinsame Modell überführt.
2. Der Bestand wird geprüft (doppelte Objekte, unplausible Höhen).
3. Der Mängelbericht entsteht in jedem Fall, neben dem Ausgabeordner als `<ausgabeordner>-bericht.txt`.
4. Blockiert ein Mangel, endet das Programm mit 2 und es entsteht kein Paket.
5. Sonst entstehen `navdata.sqlite`, `manifest.json` und `manifest.sig`. Das Programm öffnet das Ergebnis so, wie die App es tun wird, und gibt den Ordner erst danach frei.

Ein vorhandener Ausgabeordner wird nie überschrieben.

## Schlüssel

Der geheime Schlüssel ist eine Datei mit 64 Hex-Zeichen:

```
openssl rand -hex 32 > pipeline.key
```

Die Datei gehört nie ins Repository (`*.key` steht in `.gitignore`) und nie in die App. Die App bekommt den öffentlichen Schlüssel:

```
cargo run --release -p ofd-pipeline -- public-key --key-file pipeline.key
```

## Karte

Die Karte besteht aus getrennten PMTiles-Dateien. Alle entstehen außerhalb des Repositorys.

### Basiskarte

```
JAVA=/opt/homebrew/opt/openjdk@21/bin/java pipeline/karte/basiskarte.sh <datenordner>
```

Das Skript lädt Planetiler (mit Prüfsumme), den OpenStreetMap-Auszug für Deutschland von Geofabrik und die Hilfsdaten und baut `germany.pmtiles` im Schema von OpenMapTiles, Zoom 0 bis 14. Braucht Java 21, rund 10 GB Arbeitsspeicher und reichlich freien Platz (mitten im Bau waren es 16 GB, mit 25 GB ist man auf der sicheren Seite). Messwerte eines Laufs stehen in `docs/karte-m3.md`.

Die Karte muss sichtbar nennen: © OpenMapTiles © OpenStreetMap-Mitwirkende.

### Luftfahrtlayer

```
cargo run --release -p ofd-pipeline -- layers --database <paket>/navdata.sqlite --out <layer-ordner>
pipeline/karte/luftfahrtlayer.sh <layer-ordner> <ziel.pmtiles>
```

Der erste Schritt schreibt je Objektart eine Datei mit einem GeoJSON-Objekt je Zeile: `airspaces`, `airports`, `navaids`, `obstacles`, `reporting_points`. Jedes Objekt trägt Kennung, Quelle und Datenstand. Luftraumflächen folgen der Grenze, gegen die der Kern rechnet. Der zweite Schritt baut daraus mit tippecanoe die Kacheln, Zoom 3 bis 12, ohne ein Objekt wegzulassen.

Noch offen: Geländeschummerung, Schriften für Beschriftungen und das Style-JSON.

## Daten

Exportdateien und fertige Pakete liegen außerhalb des Repositorys. Ein Paket aus echten Daten wird erst verteilt, wenn die Nutzung mit der Quelle geklärt ist; Lizenz und Namensnennung im Manifest sind deshalb Pflichtangaben ohne Vorgabewert.
