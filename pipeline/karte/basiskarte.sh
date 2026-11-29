#!/bin/sh
# Baut die Basiskarte für Deutschland als PMTiles aus OpenStreetMap.
#
# Aufruf:  pipeline/karte/basiskarte.sh <datenordner>
#
# Der Datenordner muss außerhalb des Repositorys liegen. Dort landen der
# OpenStreetMap-Auszug (rund 5 GB), Hilfsdaten (rund 1,5 GB), Zwischendateien
# und am Ende germany.pmtiles.
#
# Braucht Java 21 oder neuer. Auf dem Mac: brew install openjdk@21, dann
#   JAVA=/opt/homebrew/opt/openjdk@21/bin/java pipeline/karte/basiskarte.sh <datenordner>
#
# Quellen und Lizenzen der fertigen Karte, beide mit Pflicht zur Namensnennung:
#   Daten:  OpenStreetMap, ODbL 1.0  (© OpenStreetMap-Mitwirkende)
#   Schema: OpenMapTiles, CC BY 4.0  (© OpenMapTiles)
set -eu

PLANETILER_VERSION=0.10.2
PLANETILER_SHA256=f310bd0413e2e4512b27f4046d418664e8e1d3bf31603c2a70e23de06c167e4d
PLANETILER_URL="https://github.com/onthegomap/planetiler/releases/download/v${PLANETILER_VERSION}/planetiler.jar"
# Arbeitsspeicher für Java. 10 GB reichen für Deutschland.
JAVA_HEAP="${JAVA_HEAP:-10g}"
JAVA="${JAVA:-java}"

DATEN="${1:?Aufruf: basiskarte.sh <datenordner außerhalb des Repositorys>}"
mkdir -p "$DATEN"
cd "$DATEN"

if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    echo "Der Datenordner liegt in einem Git-Repository. Kartendaten gehören nicht ins Repository." >&2
    exit 1
fi

VERSION=$("$JAVA" -version 2>&1 | sed -n 's/.*version "\([0-9]*\).*/\1/p' | head -n 1)
if [ -z "$VERSION" ] || [ "$VERSION" -lt 21 ]; then
    echo "Java 21 oder neuer nötig, gefunden: ${VERSION:-keins}. Pfad über die Variable JAVA angeben." >&2
    exit 1
fi

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

if [ ! -f planetiler.jar ]; then
    echo "Lade Planetiler ${PLANETILER_VERSION} ..."
    curl -fsSL -o planetiler.jar.teil "$PLANETILER_URL"
    mv planetiler.jar.teil planetiler.jar
fi
if [ "$(sha256 planetiler.jar)" != "$PLANETILER_SHA256" ]; then
    echo "Prüfsumme von planetiler.jar stimmt nicht. Datei löschen und neu starten." >&2
    exit 1
fi

if [ -e germany.pmtiles ]; then
    echo "germany.pmtiles existiert bereits und wird nicht überschrieben." >&2
    exit 1
fi

# --download holt den Auszug von Geofabrik und die Hilfsdaten (Küstenlinien,
# Natural Earth, Seeachsen), soweit sie noch nicht in data/sources liegen.
"$JAVA" "-Xmx${JAVA_HEAP}" -jar planetiler.jar \
    --download --area=germany \
    --output=germany.pmtiles

echo "Fertig: $DATEN/germany.pmtiles"
