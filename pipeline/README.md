# Pipeline

Server-Jobs von OpenFlightDeck. Bisher einer: aus den Exportdateien einer Quelle ein geprüftes, signiertes Datenpaket bauen.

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

## Daten

Exportdateien und fertige Pakete liegen außerhalb des Repositorys. Ein Paket aus echten Daten wird erst verteilt, wenn die Nutzung mit der Quelle geklärt ist; Lizenz und Namensnennung im Manifest sind deshalb Pflichtangaben ohne Vorgabewert.
