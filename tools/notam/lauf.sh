#!/usr/bin/env bash
# OpenFlightDeck: ein Lauf ohne Mensch für NOTAMs (NTM-005). Ruft den
# NOTAM-Dienst ab, baut daraus ein signiertes Paket und legt es in der
# privaten Ablage ab. Der Lauf bei GitHub (.github/workflows/notam-lauf.yml)
# ruft dieses Skript etwa jede Stunde auf; es läuft genauso auf einem Mac.
#
# Aufruf:
#   tools/notam/lauf.sh <ofd-pipeline> <arbeitsordner>
#
# <ofd-pipeline> ist das gebaute Programm der Pipeline, der Arbeitsordner
# muss leer sein oder fehlen.
#
# Umgebung:
#   NMS_CLIENT_ID, NMS_CLIENT_SECRET   Zugang zum NOTAM-Dienst (oder die
#                                      Datei, die abruf.sh liest)
#   LAUF_SCHLUESSEL_DATEI              geheimer Schlüssel des Laufs
#   NOTAM_ABLAGE                       git-Adresse der privaten Ablage
#   NOTAM_ABLAGE_SCHLUESSEL_DATEI      SSH-Schlüssel mit Schreibrecht dort
#   NOTAM_QUELLE                       Name der Quelle im Paket, Vorgabe
#                                      „FAA NMS (Staging)“
#   NOTAM_ABRUF                        anderes Skript für den Abruf; nur für
#                                      die Probe ohne Dienst (NTM-005)
#
# Was dieses Skript ausgibt, steht im öffentlichen Protokoll des Laufs.
# Deshalb gibt es nie den Wortlaut eines NOTAM aus: Die Ausgabe der Pipeline
# geht in die Datei bau.log, und die liegt nur in der privaten Ablage. Die
# Lizenz der NOTAM-Daten ist nicht geklärt (docs/decisions/0011-notams.md).
set -euo pipefail

[ $# -eq 2 ] || { echo "Aufruf: $0 <ofd-pipeline> <arbeitsordner>" >&2; exit 2; }
PIPELINE="$1"
WORK="$2"
HERE="$(cd "$(dirname "$0")" && pwd)"

[ -x "$PIPELINE" ] || { echo "Kein ausführbares Programm: $PIPELINE" >&2; exit 2; }
: "${LAUF_SCHLUESSEL_DATEI:?LAUF_SCHLUESSEL_DATEI fehlt}"
: "${NOTAM_ABLAGE:?NOTAM_ABLAGE fehlt}"
: "${NOTAM_ABLAGE_SCHLUESSEL_DATEI:?NOTAM_ABLAGE_SCHLUESSEL_DATEI fehlt}"
[ -s "$LAUF_SCHLUESSEL_DATEI" ] || { echo "Schlüssel des Laufs fehlt oder ist leer." >&2; exit 2; }

mkdir -p "$WORK"
[ -z "$(ls -A "$WORK")" ] || { echo "Arbeitsordner ist nicht leer: $WORK" >&2; exit 2; }
BUILD_LOG="$WORK/bau.log"
: > "$BUILD_LOG"

# Geht etwas schief, kommt die Ausgabe der Pipeline in die private Ablage,
# damit sich der Fehler finden lässt, ohne dass Wortlaut öffentlich wird.
report_failure() {
  echo "Der Lauf ist gescheitert. Die Ausgabe der Pipeline steht nicht hier, weil sie" >&2
  echo "Wortlaut von NOTAMs enthalten kann. Sie liegt in der privaten Ablage im Zweig fehler." >&2
  "$HERE/ablegen.sh" fehler "$WORK" || echo "Auch das Ablegen des Fehlerberichts ist gescheitert." >&2
}

# 1. Abruf. abruf.sh nennt je Abfrage nur Namen, Status und Größe.
if ! bash "${NOTAM_ABRUF:-$HERE/abruf.sh}" "$WORK" > "$WORK/abruf.log" 2>&1; then
  grep -E '^(ok|FEHLER) ' "$WORK/abruf.log" >&2 || true
  echo "Abruf gescheitert." >&2
  cp "$WORK/abruf.log" "$BUILD_LOG"
  report_failure
  exit 1
fi
grep -E '^ok ' "$WORK/abruf.log" || true

ANSWERS="$(find "$WORK" -maxdepth 1 -type d -name 'antworten-*' | head -n 1)"
[ -n "$ANSWERS" ] || { echo "Abruf ohne Antworten." >&2; exit 1; }
STAMP="${ANSWERS##*/antworten-}"
FETCHED="$(cat "$ANSWERS/abruf.txt")"
PACKAGE="$WORK/notam-de-$STAMP"

# 2. Bau. Die Pipeline prüft das fertige Paket selbst gegen ihren Schlüssel.
if ! "$PIPELINE" notam \
    --input "$ANSWERS" --region DE --fetched "$FETCHED" \
    --source "${NOTAM_QUELLE:-FAA NMS (Staging)}" \
    --license "ungeklärt, nur zum eigenen Test, nicht weitergeben" \
    --attribution "NOTAM-Daten: FAA NOTAM Management Service" \
    --out "$PACKAGE" --key-file "$LAUF_SCHLUESSEL_DATEI" > "$BUILD_LOG" 2>&1; then
  echo "Bau gescheitert." >&2
  report_failure
  exit 1
fi
# Zeilen mit Einzelheiten zu einem NOTAM sind eingerückt und bleiben weg.
grep -v '^ ' "$BUILD_LOG" | grep -v '^$' || true

# 3. Ablage.
"$HERE/ablegen.sh" paket "$WORK" "$PACKAGE" "$FETCHED"
echo "Abgelegt: notam-de-$STAMP"
