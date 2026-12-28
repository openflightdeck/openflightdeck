#!/usr/bin/env bash
# OpenFlightDeck: Wann hat der NOTAM-Lauf bei GitHub zuletzt ein Paket
# abgelegt? (NTM-005)
#
# Aufruf:
#   tools/notam/letzter-lauf.sh <owner/repository> <workflow-datei> <name des jobs>
#
# Gibt den Zeitpunkt (UTC, Form 2026-12-28T07:02:27Z) aus, zu dem der
# genannte Job zuletzt erfolgreich endete, oder nichts, wenn es in den
# letzten sechs Stunden keinen solchen Lauf gab. tools/notam/faellig.sh
# entscheidet daraus, ob ein neuer Abruf fällig ist.
#
# Gefragt wird die Liste der Läufe des öffentlichen Repositorys; dafür
# braucht es kein Geheimnis, nur das Token des Laufs (GH_TOKEN) mit dem
# Recht „actions: read“. Der Stand eines Laufs allein reicht nicht: Ein
# Start, der den Abruf überspringt, endet auch „erfolgreich“. Deshalb zählt
# der Job, der abruft und ablegt.
set -euo pipefail

[ $# -eq 3 ] || { echo "Aufruf: $0 <owner/repository> <workflow-datei> <name des jobs>" >&2; exit 2; }
REPO="$1"
WORKFLOW="$2"
JOB="$3"

SINCE_S=$(( $(date -u +%s) - 21600 ))
SINCE="$(date -u -d "@$SINCE_S" +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || date -u -r "$SINCE_S" +%Y-%m-%dT%H:%M:%SZ)"

# Neueste zuerst. Der laufende Start selbst und abgebrochene Läufe haben
# keinen erfolgreichen Job und fallen von selbst heraus.
RUNS="$(gh api "repos/$REPO/actions/workflows/$WORKFLOW/runs?per_page=40&created=%3E%3D$SINCE" --jq '.workflow_runs[].id')"
for run in $RUNS; do
  done_at="$(gh api "repos/$REPO/actions/runs/$run/jobs?per_page=30" \
    --jq "[.jobs[] | select(.name == \"$JOB\" and .conclusion == \"success\") | .completed_at] | max // empty")"
  if [ -n "$done_at" ]; then
    echo "$done_at"
    exit 0
  fi
done
