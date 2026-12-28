# Pipeline

Server-Jobs von OpenFlightDeck: aus den Exportdateien einer Quelle ein geprüftes, signiertes Datenpaket bauen, und die Karte dazu.

## Paket bauen

```
cargo run --release -p ofd-pipeline -- build \
  --input <ordner mit de_asp.json, de_apt.json, de_nav.json, de_obs.json, de_rpp.json> \
  --prefix de --as-of 2026-11-28 \
  --region DE --version 2026-11-28.1 \
  --source openAIP --license "CC BY-NC 4.0" \
  --attribution "Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0" \
  --previous <ordner des pakets davor> \
  --out <ausgabeordner> --key-file <schlüsseldatei>
```

Was passiert:

1. Die Dateien werden gelesen und ins gemeinsame Modell überführt.
2. Der Bestand wird geprüft (doppelte Objekte, unplausible Höhen).
3. Der Bestand wird mit dem Paket davor verglichen. Fehlt mehr als ein Zehntel einer Objektart, blockiert das.
4. Der Mängelbericht entsteht in jedem Fall, neben dem Ausgabeordner als `<ausgabeordner>-bericht.txt`. Er nennt die Zahlen neben denen des Pakets davor und jeden Luftraum, Flugplatz, jede Funknavigationsanlage und jeden Meldepunkt, der entfallen oder neu ist.
5. Blockiert ein Mangel, endet das Programm mit 2 und es entsteht kein Paket.
6. Sonst entstehen `navdata.sqlite`, `manifest.json` und `manifest.sig`. Das Programm öffnet das Ergebnis so, wie die App es tun wird, und gibt den Ordner erst danach frei.

Ein vorhandener Ausgabeordner wird nie überschrieben.

### Vergleich mit dem Paket davor

`--previous` ist Pflicht und nennt den Ordner des zuletzt veröffentlichten Pakets derselben Region, signiert mit demselben Schlüssel. Der Anlass: Am 27.12.2026 enthielt der Export von openAIP 5869 statt 29 834 Hindernisse, darunter fehlte der Berliner Fernsehturm, und jede Prüfung am einzelnen Datensatz war zufrieden.

- Stoppt der Bau wegen Schwund, entscheidet ein Mensch: auf die Quelle warten, bei ihr nachfragen, oder den Schwund als richtig bestätigen.
- `--previous keiner` baut ohne Vergleich. Das ist für das erste Paket einer Region gedacht und für den Fall, dass ein Mensch den Schwund geprüft hat. Der Bericht sagt dann, dass nicht verglichen wurde.
- Die Liste „Entfallen“ und „Neu“ im Bericht ist zum Lesen da: Ob ein Sperrgebiet zu Recht fehlt, weiß die Pipeline nicht. Vor dem Veröffentlichen gegen die Karte oder das Luftfahrthandbuch halten.

## Neue Daten holen

Der Export von openAIP für Deutschland steht unter <https://www.openaip.net/data/exports?country=DE> und wird täglich neu erzeugt. Die Seite nennt je Datei eine Adresse, die einen Tag gilt; gebraucht werden `de_asp.json`, `de_apt.json`, `de_nav.json`, `de_obs.json` und `de_rpp.json`. Aus den Navigationsdaten entsteht danach der Luftfahrtlayer mit derselben Version (siehe unten); beide werden zusammen veröffentlicht, sonst meldet die App verschiedene Stände. Navigationsdaten und Luftfahrtlayer gelten in der App nach 28 Tagen als veraltet.

## Zwei Quellen vergleichen

```
cargo run --release -p ofd-pipeline -- compare \
  --openaip <ordner>/de_rpp.json --openaip-as-of 2026-11-28 \
  --ofmx <ordner>/ofmx_ed.ofmx --ofmx-as-of 2026-11-29 \
  --out <protokoll.txt>
```

Liest die Meldepunkte von openAIP und aus dem OFMX-Export von open flightmaps und schreibt jeden Unterschied ins Protokoll: abweichende Lage, strittige Pflicht, Punkte, die nur eine Quelle kennt. Aufgelöst wird nichts; in die Pakete geht openAIP (`docs/decisions/0005-open-flightmaps.md`). Ein vorhandenes Protokoll wird nicht überschrieben.

## Schlüssel

Der geheime Schlüssel ist eine Datei mit 64 Hex-Zeichen:

```
openssl rand -hex 32 > pipeline.key
```

Die Datei gehört nie ins Repository (`*.key` steht in `.gitignore`) und nie in die App. Die App bekommt den öffentlichen Schlüssel:

```
cargo run --release -p ofd-pipeline -- public-key --key-file pipeline.key
```

Der echte Schlüssel der Pipeline liegt außerhalb des Repositorys in `~/.config/openflightdeck/pipeline.key`. Sein öffentlicher Teil steht in `crates/ofd-core/src/packages.rs`; nur Pakete mit dieser Signatur nimmt die App an. Daneben gibt es Schlüssel des Laufs für den Bau ohne Mensch; sie gelten in der App nur für Navigationsdaten, Luftfahrtlayer und NOTAMs (`docs/decisions/0013-datenlauf.md`). Wie ein Schlüssel abgelöst wird, steht in `docs/decisions/0004-pakete-schluessel-und-ablage.md`.

Ob die App ein Paket annimmt, zeigt:

```
cargo run --release -p ofd-core --example verify_package -- <paketordner>...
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

Den Kartenstil schreibt der Kern (`ofd_core::mapstyle`), die Schriften liegen in der App (`apps/ios/App/Resources/Schriften`).

### Geländeschummerung

```
cargo run --release -p ofd-pipeline -- relief \
  --input <höhenordner> --south 47 --west 5 --rows 9 --cols 11 \
  --source "Copernicus DEM GLO-30" --attribution "<Pflichtvermerk der Quelle>" \
  --out <ziel>/schummerung.pmtiles
```

Aus denselben Kacheln des Höhenmodells wie die Geländedatei entstehen Bildkacheln, in denen jeder Bildpunkt eine Höhe trägt (Kodierung „Terrarium“, PNG, 256 Bildpunkte, Zoom 4 bis 10, Höhen auf 0,25 m gerundet). Die Karte der App rechnet daraus die Schummerung und kann sie für Tag und Nacht verschieden zeichnen. Für Deutschland sind das 1891 Kacheln und 107 MB; der Lauf dauert rund 80 Sekunden und braucht 1 GB Arbeitsspeicher.

Jeder Bildpunkt trägt die mittlere Höhe der Quelle, nicht die höchste: Diese Kacheln sind nur zum Zeichnen da. Höhen für Abfragen und Profil kommen aus der Geländedatei.

Was in einer PMTiles-Datei steckt, zeigt:

```
cargo run --release -p ofd-pipeline --example pmtiles_info -- <datei> [zoom x y]
```

## Gelände

```
pipeline/karte/hoehenmodell.sh <höhenordner>
cargo run --release -p ofd-pipeline -- terrain \
  --input <höhenordner> --south 47 --west 5 --rows 9 --cols 11 \
  --source "Copernicus DEM GLO-30" --as-of <JJJJ-MM-TT> \
  --out <ziel>/gelaende.ofdterr
```

Das Skript lädt Copernicus DEM GLO-30 für Deutschland (94 Dateien, rund 3 GB) und schreibt `meer.txt` mit den Kacheln, die es bei der Quelle nicht gibt, weil sie nur Meer enthalten. Der zweite Schritt rechnet die Kacheln in die Geländedatei der App um: Raster in 3 Bogensekunden, je Zelle die höchste Höhe der Quelle, aufgerundet auf ganze Meter. Eine fehlende Kachel, die nicht in `meer.txt` steht, bricht die Umrechnung ab.

Das Höhenmodell ist ein Oberflächenmodell (Wald und Gebäude zählen mit) und muss in der App mit seinem Pflichtvermerk genannt werden; der Wortlaut steht im Skript.

## NOTAM-Paket

```
tools/notam/abruf.sh <datenordner>
cargo run --release -p ofd-pipeline -- notam \
  --input <datenordner>/antworten-<JJJJ-MM-TT.hhmm> \
  --region DE --fetched <sekunden seit 1970> \
  --source "FAA NMS (Staging)" --license "<wie mit der Quelle geklärt>" \
  --attribution "<Namensnennung der Quelle>" \
  --out <datenordner>/notam-de-<JJJJ-MM-TT.hhmm> --key-file <schlüsseldatei>
```

Das Skript ruft den NOTAM-Dienst der FAA für Deutschland ab (20 Abfragen: je herausgebender Stelle, je Fluginformationsgebiet, in zwölf Kreisen von 100 NM) und nennt am Ende den Aufruf der Pipeline mit dem Zeitpunkt des Abrufs. Die Zugangsdaten liest es aus `~/.config/openflightdeck/nms.env`; sie stehen nie im Repository und nie in der Ausgabe. Scheitert eine Abfrage, bricht es ab.

Der zweite Schritt liest jede Antwort, legt wortgleiche Einträge zusammen und schreibt `notam.json` mit dem Wortlaut jedes NOTAM, der herausgebenden Stelle und dem Zeitpunkt der letzten Änderung, dazu `manifest.json` und `manifest.sig`. Die Ausgabe des Programms nennt, was gelesen wurde und was nicht: ersetzte und aufgehobene NOTAMs, Prüflisten, Einträge, die der Leser nicht versteht, ungelesene Zeitpläne. Ohne ein einziges lesbares NOTAM entsteht kein Paket.

Das Paket gehört in die Paketablage der App (`Library/Pakete`); die App liest das neueste. **Die Lizenz der NOTAM-Daten ist nicht geklärt: Antworten und Pakete bleiben außerhalb des Repositorys und werden nicht veröffentlicht** (siehe [docs/decisions/0011-notams.md](../docs/decisions/0011-notams.md)).

### NOTAM-Lauf ohne Mensch (Testlauf)

Dieselben zwei Schritte laufen als Test jede Stunde bei GitHub (`.github/workflows/notam-lauf.yml`, NTM-005). Der Lauf signiert mit einem eigenen Schlüssel, dem Schlüssel des Laufs, und legt das Paket in das private Repository `openflightdeck/notam-test` (Zweig `aktuell`: das neueste Paket unter `notam-de/`, dazu `protokoll.csv` mit einer Zeile je Lauf). Sein öffentliches Protokoll enthält keinen Wortlaut. Die Festlegungen stehen in [docs/decisions/0013-datenlauf.md](../docs/decisions/0013-datenlauf.md).

Einrichten, einmal auf dem Rechner des Maintainers (braucht `gh`, angemeldet, und `~/.config/openflightdeck/nms.env`; in der Organisation müssen Deploy Keys eingeschaltet sein, unter Settings, Member privileges). Für `openflightdeck/openflightdeck` ist das am 27.12.2026 geschehen:

```
tools/notam/lauf-einrichten.sh
```

Das Skript legt das private Repository an, erzeugt den Schlüssel des Laufs (`~/.config/openflightdeck/lauf.key`) und den Schreibzugang zur Ablage, hinterlegt die Geheimnisse in der Umgebung `daten-lauf` und schaltet den Lauf ein. Am Ende nennt es den öffentlichen Teil des Schlüssels; erst wenn der in `ofd_core::packages::RUN_PACKAGE_KEYS` steht, nimmt die App Pakete des Laufs an (NAV-017).

```
gh workflow run notam-lauf.yml                # sofort starten
gh variable set NOTAM_LAUF --body aus         # abschalten
```

Ein Lauf von Hand, etwa zur Probe auf dem eigenen Rechner: `tools/notam/lauf.sh <ofd-pipeline> <leerer arbeitsordner>` mit den Angaben aus dem Kopf des Skripts.

Die App holt das Paket von dort selbst (NTM-006), wenn ihr Bau einen Lesezugang zur Ablage mitbringt; wie, steht in [apps/ios/README.md](../apps/ios/README.md) unter „NOTAMs von der Ablage des Testlaufs“.

## Pakete für Karte und Gelände

Karte, Gelände und Navigationsdaten sind getrennte Pakete, jedes mit eigener Version und eigener Signatur. Für Karte und Gelände beschreibt eine kleine JSON-Datei, was ins Paket gehört:

```json
{
  "region": "DE",
  "version": "2026-11-29.1",
  "sources": [
    { "name": "OpenStreetMap", "as_of": "2026-11-28",
      "license": "ODbL 1.0", "attribution": "© OpenStreetMap-Mitwirkende" },
    { "name": "OpenMapTiles", "as_of": "2026-03-28",
      "license": "CC BY 4.0", "attribution": "© OpenMapTiles" }
  ],
  "files": ["germany.pmtiles"]
}
```

```
cargo run --release -p ofd-pipeline -- seal --spec <beschreibung.json> --dir <ordner> --key-file pipeline.key
```

Im Ordner entstehen `manifest.json` und `manifest.sig`. Ein Ordner, der schon ein Manifest enthält, wird nicht angefasst.

Der Luftfahrtlayer ist ein eigenes, viertes Paket mit derselben Version wie die Navigationsdaten, aus denen er gebaut ist. Die Geländeschummerung ist das fünfte.

Die App erkennt an der Datei, zu welcher Art ein Paket gehört: `navdata.sqlite`, `luftfahrt.pmtiles`, `gelaende.ofdterr`, `schummerung.pmtiles`; jede andere PMTiles-Datei ist eine Basiskarte. Der Tag des Releases muss dazu passen, sonst nimmt die App das Paket nicht.

## Veröffentlichen

Die Pakete liegen als Releases auf GitHub, ein Release je Paket und Version mit dem Tag `<art>-<region>-<version>`:

```
gh release create navdata-de-2026-11-28.1 --prerelease --title "Navigationsdaten DE 2026-11-28.1" \
  --notes-file <text mit Quelle und Lizenz> \
  <paket>/manifest.json <paket>/manifest.sig <paket>/navdata.sqlite
```

GitHub nimmt je Datei weniger als 2 GiB an. Eine größere Datei wird vorher geteilt:

```
cargo run --release -p ofd-pipeline -- split --file <paket>/germany.pmtiles --out <ablageordner>
```

Im Ablageordner entstehen `germany.pmtiles.teil-000`, `-001` und so weiter zu je 1 GiB und die Liste `germany.pmtiles.teile.json` mit Größe und Prüfsumme jedes Teils. Hochgeladen werden Manifest, Signatur, Liste und Teile. Das Manifest nennt weiter die ganze Datei; nach dem Laden setzt man sie wieder zusammen und prüft das Paket wie jedes andere:

```
cargo run --release -p ofd-pipeline -- join --list <ordner>/germany.pmtiles.teile.json --out <ordner>/germany.pmtiles
cargo run --release -p ofd-core --example verify_package -- <ordner>
```

Nach jedem Hochladen: das Release in einen leeren Ordner laden und mit `verify_package` prüfen.

## Daten

Fertige Pakete liegen außerhalb des Repositorys, veröffentlicht unter <https://github.com/openflightdeck/openflightdeck/releases>. Lizenz und Namensnennung im Manifest sind Pflichtangaben ohne Vorgabewert, damit dort nur steht, was mit der Quelle geklärt ist. Für openAIP ist es geklärt, siehe `docs/decisions/0003-openaip-nutzung.md`; ein fester Stand des Exports liegt als Testdaten in `fixtures/openaip/`.
