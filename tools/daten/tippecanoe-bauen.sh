#!/usr/bin/env bash
# OpenFlightDeck: das Kachelwerkzeug tippecanoe in der festgelegten Version
# aus den Quellen bauen (APP-005).
#
# Aufruf:
#   tools/daten/tippecanoe-bauen.sh <zielordner>
#
# Danach liegt <zielordner>/tippecanoe da.
#
# Warum nicht aus der Paketquelle: Ubuntu 24.04 liefert Version 2.49. Mit
# demselben Aufruf (pipeline/karte/luftfahrtlayer.sh) schrieb sie am
# 28.12.2026 nur 5666 der 32 389 Objekte für Deutschland in die Kacheln,
# ohne einen Fehler zu melden. Version 2.79.0, mit der auch die Pakete vom
# Mac gebaut sind, schrieb alle. Der Lauf zählt trotzdem bei jedem Bau nach
# (ofd-pipeline layer-check, NAV-019).
#
# Festgelegt ist der Commit, nicht nur der Name der Version: Ein Tag lässt
# sich versetzen, ein Commit nicht. Lizenz von tippecanoe: BSD 2-Clause; das
# Werkzeug wird nur benutzt, nicht weitergegeben.
set -euo pipefail

[ $# -eq 1 ] || { echo "Aufruf: $0 <zielordner>" >&2; exit 2; }
OUT="$1"
VERSION="2.79.0"
COMMIT="68ab8dcc229f95b8b25877697d5e8d66783af503"
SOURCE="https://github.com/felt/tippecanoe.git"

for tool in git make c++; do
  command -v "$tool" >/dev/null 2>&1 || { echo "Fehlt: das Programm $tool" >&2; exit 2; }
done

BUILD="$(mktemp -d)"
trap 'rm -rf "$BUILD"' EXIT
git init --quiet "$BUILD"
git -C "$BUILD" fetch --quiet --depth 1 "$SOURCE" "$COMMIT"
git -C "$BUILD" checkout --quiet FETCH_HEAD
[ "$(git -C "$BUILD" rev-parse HEAD)" = "$COMMIT" ] || { echo "Falscher Stand der Quellen." >&2; exit 1; }
make -C "$BUILD" -j"$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 2)" tippecanoe > "$BUILD/bau.log" 2>&1 \
  || { tail -n 40 "$BUILD/bau.log" >&2; echo "tippecanoe ließ sich nicht bauen." >&2; exit 1; }
mkdir -p "$OUT"
cp "$BUILD/tippecanoe" "$OUT/tippecanoe"
found="$("$OUT/tippecanoe" --version 2>&1 || true)"
case "$found" in
  *"v$VERSION"*) echo "Gebaut: $found" ;;
  *) echo "Erwartet war Version $VERSION, gebaut ist: $found" >&2; exit 1 ;;
esac
