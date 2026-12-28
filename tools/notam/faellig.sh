#!/usr/bin/env bash
# OpenFlightDeck: Ist ein neuer Abruf der NOTAMs fällig? (NTM-005)
#
# Der Lauf bei GitHub (.github/workflows/notam-lauf.yml) hat mehrere
# Startzeiten je Stunde, weil GitHub geplante Läufe oft auslässt. Damit der
# Dienst trotzdem höchstens etwa einmal je Stunde abgerufen wird, fragt jeder
# Start zuerst dieses Skript.
#
# Aufruf:
#   tools/notam/faellig.sh <mindestabstand in minuten> [<letzter erfolgreicher lauf>]
#
# Der Zeitpunkt des letzten erfolgreichen Laufs steht in UTC in der Form
# 2026-12-28T07:02:27Z. Fehlt er, ist er leer oder nicht lesbar, ist der
# Abruf fällig: Im Zweifel lieber ein Abruf zu viel als veraltete NOTAMs.
#
# Ausgabe: „ja“ oder „nein“ auf der Standardausgabe, der Grund auf der
# Fehlerausgabe. Das Skript endet nur bei falschem Aufruf mit einem Fehler.
#
# Umgebung:
#   NOTAM_JETZT   Sekunden seit 1970 statt der Uhr; nur für den Test
set -euo pipefail

[ $# -ge 1 ] && [ $# -le 2 ] || { echo "Aufruf: $0 <minuten> [<letzter erfolgreicher lauf>]" >&2; exit 2; }
GAP_MIN="$1"
LAST="${2:-}"
case "$GAP_MIN" in
  ''|*[!0-9]*) echo "Der Mindestabstand ist keine Zahl von Minuten: $GAP_MIN" >&2; exit 2 ;;
esac

NOW="${NOTAM_JETZT:-$(date -u +%s)}"

if [ -z "$LAST" ]; then
  echo "Kein erfolgreicher Lauf bekannt: fällig." >&2
  echo ja
  exit 0
fi

# Nur die eine feste Form gilt; alles andere zählt als nicht lesbar.
if ! printf '%s' "$LAST" | grep -Eq '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$'; then
  echo "Zeitpunkt des letzten Laufs ist nicht lesbar: fällig." >&2
  echo ja
  exit 0
fi
# GNU date (Linux, auch bei GitHub), sonst BSD date (macOS).
LAST_S="$(date -u -d "$LAST" +%s 2>/dev/null || date -u -j -f '%Y-%m-%dT%H:%M:%SZ' "$LAST" +%s 2>/dev/null || true)"
if [ -z "$LAST_S" ]; then
  echo "Zeitpunkt des letzten Laufs ist nicht lesbar: fällig." >&2
  echo ja
  exit 0
fi

AGE_MIN=$(( (NOW - LAST_S) / 60 ))
if [ "$NOW" -lt "$LAST_S" ]; then
  echo "Der letzte Lauf liegt in der Zukunft ($LAST): fällig." >&2
  echo ja
elif [ "$AGE_MIN" -ge "$GAP_MIN" ]; then
  echo "Letzter erfolgreicher Lauf vor $AGE_MIN min ($LAST), Mindestabstand $GAP_MIN min: fällig." >&2
  echo ja
else
  echo "Letzter erfolgreicher Lauf vor $AGE_MIN min ($LAST), Mindestabstand $GAP_MIN min: nicht fällig." >&2
  echo nein
fi
