#!/usr/bin/env bash
# OpenFlightDeck: den täglichen Export von openAIP für Deutschland holen
# (APP-005). Der Lauf ohne Mensch ruft dieses Skript auf; es läuft genauso
# auf einem Mac.
#
# Aufruf:
#   tools/daten/export-holen.sh <zielordner>
#
# Im Zielordner, der leer sein oder fehlen muss, liegen danach de_asp.json,
# de_apt.json, de_nav.json, de_obs.json und de_rpp.json.
#
# Woher: openAIP erzeugt die Exportdateien einmal am Tag und nennt sie auf
# der Seite https://www.openaip.net/data/exports?country=DE. Jede Datei hat
# dort eine Adresse, die einen Tag gilt. Der Speicher dahinter lässt sich
# ohne diese Adressen nicht lesen (geprüft am 27.12.2026). Das Skript liest
# deshalb die Seite, sucht die fünf Adressen heraus und lädt die Dateien.
# Ändert openAIP den Aufbau der Seite, findet es die Adressen nicht mehr und
# bricht ab; der Lauf meldet das.
#
# Die Nutzung ist mit openAIP geklärt (docs/decisions/0003-openaip-nutzung.md):
# Zugang über die täglichen Exportdateien, die Antwort 429 ist zu beachten.
# Das Skript ruft die Seite einmal ab und jede Datei einmal; nennt der
# Server eine Wartezeit, hält curl sie ein.
#
# Umgebung:
#   OPENAIP_SEITE   andere Adresse der Seite; auch file:// für die Probe
#   OPENAIP_LAND    Kürzel des Landes in den Dateinamen, Vorgabe de
set -euo pipefail

[ $# -eq 1 ] || { echo "Aufruf: $0 <zielordner>" >&2; exit 2; }
OUT="$1"
COUNTRY="${OPENAIP_LAND:-de}"
PAGE_URL="${OPENAIP_SEITE:-https://www.openaip.net/data/exports?country=$(printf '%s' "$COUNTRY" | tr '[:lower:]' '[:upper:]')}"
AGENT="OpenFlightDeck-Datenlauf (+https://github.com/openflightdeck/openflightdeck)"
# Nur von hier werden Dateien geladen, gleich was auf der Seite steht.
ALLOWED_HOSTS='^([a-z0-9-]+\.)*openaip\.net$'

command -v curl >/dev/null 2>&1 || { echo "Fehlt: das Programm curl" >&2; exit 2; }
command -v jq >/dev/null 2>&1 || { echo "Fehlt: das Programm jq" >&2; exit 2; }

mkdir -p "$OUT"
[ -z "$(ls -A "$OUT")" ] || { echo "Zielordner ist nicht leer: $OUT" >&2; exit 2; }
PAGE="$(mktemp)"
trap 'rm -f "$PAGE"' EXIT

fetch() {
  # --retry wiederholt bei 429 und 5xx und hält eine genannte Wartezeit ein.
  curl --silent --show-error --fail --location \
    --retry 4 --retry-delay 20 --retry-max-time 600 --max-time 900 \
    --user-agent "$AGENT" --output "$2" "$1"
}

if ! fetch "$PAGE_URL" "$PAGE"; then
  echo "FEHLER  Die Seite mit den Exportdateien ließ sich nicht laden: $PAGE_URL" >&2
  exit 1
fi

# Die Adressen stehen je nach Aufbau der Seite als Verweis im Text oder in
# eingebetteten Daten; dort ist das Zeichen & anders geschrieben.
PAGE_TEXT="$(sed -e 's/\\u0026/\&/g' -e 's/&amp;/\&/g' "$PAGE")"

status=0
for kind in asp apt nav obs rpp; do
  file="${COUNTRY}_${kind}.json"
  # Die erste Adresse, deren Pfad mit dem Dateinamen endet.
  url="$(grep -oE "https://[A-Za-z0-9.-]+/[A-Za-z0-9._~/%-]*/${file}(\?[^\"'<> \\\\]*)?" <<< "$PAGE_TEXT" | head -n 1 || true)"
  if [ -z "$url" ]; then
    echo "FEHLER  $file: Auf der Seite steht keine Adresse für diese Datei." >&2
    status=1
    continue
  fi
  host="$(sed -E 's#^https://([^/]+)/.*#\1#' <<< "$url")"
  if ! grep -qE "$ALLOWED_HOSTS" <<< "$host"; then
    echo "FEHLER  $file: Die Adresse zeigt auf $host und nicht auf openAIP." >&2
    status=1
    continue
  fi
  if ! fetch "$url" "$OUT/$file"; then
    echo "FEHLER  $file: Die Datei ließ sich nicht laden." >&2
    rm -f "$OUT/$file"
    status=1
    continue
  fi
  # Eine Exportdatei ist eine Liste von Datensätzen. Alles andere, etwa
  # eine Fehlerseite, ist kein Export.
  if ! records="$(jq -e 'if type == "array" then length else error("keine Liste") end' "$OUT/$file" 2>/dev/null)"; then
    echo "FEHLER  $file: Die geladene Datei ist keine Liste von Datensätzen." >&2
    rm -f "$OUT/$file"
    status=1
    continue
  fi
  echo "ok      $file: $(wc -c < "$OUT/$file" | tr -d ' ') Bytes, $records Datensätze"
done
exit "$status"
