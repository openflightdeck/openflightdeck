#!/usr/bin/env bash
# OpenFlightDeck: NOTAMs für Deutschland vom NOTAM-Dienst der FAA (NMS)
# abrufen, als Eingabe für `ofd-pipeline notam` (NTM-001).
#
# Aufruf:
#   tools/notam/abruf.sh <zielordner>
#
# Im Zielordner entsteht `antworten-<JJJJ-MM-TT.hhmm>/` mit einer Antwort je
# Abfrage und der Datei `abruf.txt` (Zeitpunkt des Abrufs in Sekunden seit
# 1970, UTC). Der Zielordner gehört nicht ins Repository: Die Lizenz der
# NOTAM-Daten ist nicht geklärt (siehe docs/decisions/0011-notams.md).
#
# Zugangsdaten werden nur lokal gelesen und nie gespeichert oder ausgegeben:
#   ~/.config/openflightdeck/nms.env mit NMS_CLIENT_ID und NMS_CLIENT_SECRET
#   (chmod 600). Eine andere Datei nennt NMS_ENV_FILE, einen anderen Dienst
#   NMS_HOST. Stehen NMS_CLIENT_ID und NMS_CLIENT_SECRET schon in der
#   Umgebung, wie im Lauf ohne Mensch (tools/notam/lauf.sh), wird keine Datei
#   gelesen.
#
# Abgefragt wird dreifach, weil keine einzelne Abfrage nachweislich alles
# liefert (NTM-002 ist offen):
#   1. je herausgebender Stelle (zivil, militärisch),
#   2. je Fluginformationsgebiet als Ort,
#   3. in Kreisen von 100 NM (mehr erlaubt der Dienst nicht), die
#      Deutschland überdecken; sie bringen auch NOTAMs der Nachbarn nahe
#      der Grenze.
# Die Pipeline legt wortgleiche Einträge zusammen.
set -euo pipefail

[ $# -eq 1 ] || { echo "Aufruf: $0 <zielordner>" >&2; exit 2; }
TARGET="$1"

if [ -z "${NMS_CLIENT_ID:-}" ] || [ -z "${NMS_CLIENT_SECRET:-}" ]; then
  ENV_FILE="${NMS_ENV_FILE:-$HOME/.config/openflightdeck/nms.env}"
  [ -f "$ENV_FILE" ] || { echo "Fehlt: $ENV_FILE (siehe Kopf des Skripts)" >&2; exit 1; }
  # shellcheck disable=SC1090
  source "$ENV_FILE"
  : "${NMS_CLIENT_ID:?NMS_CLIENT_ID fehlt in $ENV_FILE}"
  : "${NMS_CLIENT_SECRET:?NMS_CLIENT_SECRET fehlt in $ENV_FILE}"
fi

HOST="${NMS_HOST:-https://api-staging.cgifederal-aim.com}"
API="$HOST/nmsapi/v1"
# Der Dienst lässt wenige Abfragen je Sekunde zu.
PAUSE_S="1.6"

FETCHED="$(date -u +%s)"
STAMP="$(date -u -r "$FETCHED" +%Y-%m-%d.%H%M 2>/dev/null || date -u -d "@$FETCHED" +%Y-%m-%d.%H%M)"
OUT="$TARGET/antworten-$STAMP"
[ ! -e "$OUT" ] || { echo "Gibt es schon: $OUT" >&2; exit 1; }
mkdir -p "$OUT"

# Das Geheimnis geht nur an den Anmeldeendpunkt und wird nicht protokolliert.
TOKEN="$(curl -sS --fail -X POST "$HOST/v1/auth/token" -d grant_type=client_credentials \
  -u "$NMS_CLIENT_ID:$NMS_CLIENT_SECRET" \
  | sed -n 's/.*"access_token"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')"
[ -n "$TOKEN" ] || { echo "Anmeldung fehlgeschlagen (Antwort nicht protokolliert)." >&2; exit 1; }

FAILED=0
get() { # $1 = Name der Datei, $2 = Abfrage
  local name="$1" query="$2" code
  code="$(curl -sS -o "$OUT/$name.json" -w '%{http_code}' \
    -H "Authorization: Bearer $TOKEN" -H "nmsResponseFormat: GEOJSON" "$API/notams?$query" || true)"
  local size; size="$(wc -c < "$OUT/$name.json" | tr -d ' ')"
  if [ "$code" != "200" ] || ! grep -q '"status"[[:space:]]*:[[:space:]]*"Success"' "$OUT/$name.json"; then
    echo "FEHLER  $name ($query): HTTP $code, $size Bytes" >&2
    FAILED=1
  else
    echo "ok      $name ($query): $size Bytes"
  fi
  perl -e "select(undef, undef, undef, $PAUSE_S)"
}

# 1. Herausgebende Stellen: das NOTAM-Büro der DFS und das der Bundeswehr.
#    Weitere Stellen stehen in den Antworten (EDZZYNYX, ETCZYOTX), lassen
#    sich aber nicht einzeln abfragen; ihre NOTAMs kommen über Ort und Kreis.
for office in EDDZYNYX ETCZYOYX; do
  get "stelle-$office" "accountability=$office"
done

# 2. Fluginformationsgebiete und die Sammelkennung für Plätze ohne eigene
#    Kennung als Ort.
for location in EDWW EDGG EDMM EDUU EDVV EDXX; do
  get "ort-$location" "location=$location"
done

# 3. Kreise von 100 NM im Raster: vier Reihen, drei Spalten.
for lat in 47.9 50.1 52.3 54.5; do
  for lon in 6.9 10.3 13.7; do
    get "kreis-$lat-$lon" "latitude=$lat&longitude=$lon&radius=100"
  done
done

echo "$FETCHED" > "$OUT/abruf.txt"
if [ "$FAILED" -ne 0 ]; then
  echo "Mindestens eine Abfrage ist gescheitert. Aus diesem Abruf entsteht kein Paket:" >&2
  echo "ofd-pipeline lehnt eine Antwort ab, die kein Erfolg ist." >&2
  exit 1
fi

cat <<TEXT

Abruf $STAMP UTC liegt in $OUT
Paket bauen (der Ordner des Pakets heißt notam-<gebiet>-<version>):

  cargo run --release -p ofd-pipeline -- notam \\
    --input "$OUT" --region DE --fetched $FETCHED \\
    --source "FAA NMS (Staging)" \\
    --license "ungeklärt, nur zum eigenen Test, nicht weitergeben" \\
    --attribution "NOTAM-Daten: FAA NOTAM Management Service" \\
    --out "$TARGET/notam-de-$STAMP" \\
    --key-file ~/.config/openflightdeck/pipeline.key
TEXT
