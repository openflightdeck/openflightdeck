#!/bin/sh
# Baut aus den Layer-Dateien von `ofd-pipeline layers` die Vektorkacheln der
# Luftfahrtlayer als PMTiles.
#
# Aufruf:  pipeline/karte/luftfahrtlayer.sh <layer-ordner> <ziel.pmtiles>
#
# Braucht tippecanoe ab Version 2.17 (auf dem Mac: brew install tippecanoe).
# Layer-Ordner und Ziel liegen außerhalb des Repositorys.
set -eu

LAYER="${1:?Aufruf: luftfahrtlayer.sh <layer-ordner> <ziel.pmtiles>}"
ZIEL="${2:?Aufruf: luftfahrtlayer.sh <layer-ordner> <ziel.pmtiles>}"

if [ -e "$ZIEL" ]; then
    echo "$ZIEL existiert bereits und wird nicht überschrieben." >&2
    exit 1
fi

# Kein Objekt darf wegfallen: keine Ausdünnung, keine Grenze für Größe oder
# Zahl der Objekte je Kachel. Ab welcher Zoomstufe ein Objekt erscheint, steht
# in den Layer-Dateien. Über Zoom 12 vergrößert die Karte die Kacheln von
# Zoom 12; die Koordinaten sind dort auf rund einen Meter genau.
tippecanoe \
    --output="$ZIEL" \
    --minimum-zoom=3 --maximum-zoom=12 \
    --drop-rate=1 \
    --no-feature-limit --no-tile-size-limit \
    --no-tiny-polygon-reduction \
    --name="OpenFlightDeck Luftfahrtlayer" \
    --named-layer=airspaces:"$LAYER/airspaces.geojsonl" \
    --named-layer=airports:"$LAYER/airports.geojsonl" \
    --named-layer=navaids:"$LAYER/navaids.geojsonl" \
    --named-layer=obstacles:"$LAYER/obstacles.geojsonl" \
    --named-layer=reporting_points:"$LAYER/reporting_points.geojsonl"

echo "Fertig: $ZIEL"
