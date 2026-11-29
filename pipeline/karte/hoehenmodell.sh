#!/bin/sh
# Lädt das Höhenmodell Copernicus DEM GLO-30 für Deutschland.
#
# Aufruf:  pipeline/karte/hoehenmodell.sh <datenordner>
#
# Der Datenordner muss außerhalb des Repositorys liegen. Geladen werden die
# Kacheln von 47° bis 55° Nord und 5° bis 15° Ost aus dem öffentlichen
# Speicher bei AWS, je Grad eine GeoTIFF-Datei, zusammen rund 3 GB. Kacheln,
# die nur Meer enthalten, gibt es bei der Quelle nicht; das ist kein Fehler.
# Ihre Namen landen in meer.txt, damit die Umrechnung (ofd-pipeline terrain)
# sie von unvollständig geladenen Kacheln unterscheiden kann.
#
# Lizenz: GLO-30 Public, frei nutzbar mit Pflichtvermerk:
#   © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018
#   provided under COPERNICUS by the European Union and ESA; all rights reserved
#
# Höhen beziehen sich auf das Geoid EGM2008, also praktisch auf den mittleren
# Meeresspiegel. Es ist ein Oberflächenmodell: Wald und Gebäude zählen mit.
set -eu

QUELLE="https://copernicus-dem-30m.s3.amazonaws.com"
DATEN="${1:?Aufruf: hoehenmodell.sh <datenordner außerhalb des Repositorys>}"
mkdir -p "$DATEN"
cd "$DATEN"

if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    echo "Der Datenordner liegt in einem Git-Repository. Höhendaten gehören nicht ins Repository." >&2
    exit 1
fi

geladen=0
vorhanden=0
fehlt=0
: > meer.txt.teil
for lat in 47 48 49 50 51 52 53 54 55; do
    for lon in 5 6 7 8 9 10 11 12 13 14 15; do
        name=$(printf "Copernicus_DSM_COG_10_N%02d_00_E%03d_00_DEM" "$lat" "$lon")
        if [ -s "$name.tif" ]; then
            vorhanden=$((vorhanden + 1))
            continue
        fi
        code=$(curl -sS --retry 3 -o "$name.tif.teil" -w "%{http_code}" "$QUELLE/$name/$name.tif" || echo "000")
        case "$code" in
            200)
                mv "$name.tif.teil" "$name.tif"
                geladen=$((geladen + 1))
                ;;
            403 | 404)
                # Diese Kachel gibt es nicht: nur Meer.
                rm -f "$name.tif.teil"
                echo "$name" >> meer.txt.teil
                fehlt=$((fehlt + 1))
                ;;
            *)
                rm -f "$name.tif.teil" meer.txt.teil
                echo "Abbruch bei $name: Antwort $code. Erneut starten, vorhandene Kacheln bleiben." >&2
                exit 1
                ;;
        esac
    done
done

mv meer.txt.teil meer.txt

echo "Höhenmodell: $geladen geladen, $vorhanden schon vorhanden, $fehlt ohne Daten (Meer)."
