#!/usr/bin/env bash
# OpenFlightDeck: ein NOTAM-Paket in die private Ablage legen (NTM-005).
#
# Aufruf:
#   tools/notam/ablegen.sh paket  <arbeitsordner> <paketordner> <abruf in sekunden seit 1970>
#   tools/notam/ablegen.sh fehler <arbeitsordner>
#
# Die Ablage ist ein privates git-Repository. Der Zweig „aktuell“ besteht
# immer aus genau einem Stand, den jeder Lauf überschreibt:
#
#   notam-de/manifest.json, manifest.sig, notam.json   das neueste Paket
#   protokoll.csv                                      eine Zeile je Lauf
#   bau.log, bericht.txt                               Ausgabe und Bericht der Pipeline
#
# Der Stand wechselt in einem Schritt; wer liest, sieht nie ein halbes Paket.
# Nach einem gescheiterten Lauf bleibt „aktuell“, wie er war, und die
# Ausgabe der Pipeline kommt in den Zweig „fehler“.
#
# Umgebung:
#   NOTAM_ABLAGE                    git-Adresse, z.B. git@github.com:<org>/<name>.git
#   NOTAM_ABLAGE_SCHLUESSEL_DATEI   SSH-Schlüssel mit Schreibrecht (Deploy Key)
#
# Privat ist die Ablage, weil die Lizenz der NOTAM-Daten nicht geklärt ist
# (docs/decisions/0011-notams.md). Dieses Skript gibt keinen Wortlaut aus.
set -euo pipefail

MODE="${1:-}"
case "$MODE" in
  paket)  [ $# -eq 4 ] || { echo "Aufruf: $0 paket <arbeitsordner> <paketordner> <abruf>" >&2; exit 2; } ;;
  fehler) [ $# -eq 2 ] || { echo "Aufruf: $0 fehler <arbeitsordner>" >&2; exit 2; } ;;
  *)      echo "Aufruf: $0 paket|fehler ..." >&2; exit 2 ;;
esac
WORK="$2"
: "${NOTAM_ABLAGE:?NOTAM_ABLAGE fehlt}"
: "${NOTAM_ABLAGE_SCHLUESSEL_DATEI:?NOTAM_ABLAGE_SCHLUESSEL_DATEI fehlt}"
[ -s "$NOTAM_ABLAGE_SCHLUESSEL_DATEI" ] || { echo "SSH-Schlüssel der Ablage fehlt oder ist leer." >&2; exit 2; }

# Der Schlüssel des Servers steht fest hier, damit der Lauf nur mit GitHub
# spricht. Quelle: „GitHub's SSH key fingerprints“ in der Dokumentation von
# GitHub, gelesen am 27.12.2026.
KNOWN_HOSTS="$WORK/known_hosts"
echo "github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl" > "$KNOWN_HOSTS"
export GIT_SSH_COMMAND="ssh -i $NOTAM_ABLAGE_SCHLUESSEL_DATEI -o IdentitiesOnly=yes -o BatchMode=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile=$KNOWN_HOSTS"

NOW="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
STAGE="$WORK/ablage-$MODE"
rm -rf "$STAGE"

commit_and_push() { # $1 = Zweig, $2 = Betreff
  git -C "$STAGE" add -A
  git -C "$STAGE" -c user.name="OpenFlightDeck Lauf" -c user.email="lauf@openflightdeck.invalid" \
    commit -q -m "$2"
  git -C "$STAGE" push -q --force "$NOTAM_ABLAGE" "HEAD:refs/heads/$1"
}

if [ "$MODE" = "fehler" ]; then
  git init -q -b fehler "$STAGE"
  cp "$WORK/bau.log" "$STAGE/bau.log" 2>/dev/null || : > "$STAGE/bau.log"
  [ ! -f "$WORK/abruf.log" ] || cp "$WORK/abruf.log" "$STAGE/abruf.log"
  echo "$NOW" > "$STAGE/zeitpunkt.txt"
  commit_and_push fehler "Gescheiterter Lauf $NOW"
  exit 0
fi

PACKAGE="$3"
FETCHED="$4"
for file in manifest.json manifest.sig notam.json; do
  [ -s "$PACKAGE/$file" ] || { echo "Im Paket fehlt $file." >&2; exit 1; }
done

git init -q -b aktuell "$STAGE"
# Das Protokoll des vorigen Stands übernehmen. Gibt es den Zweig noch
# nicht, beginnt es neu; ist die Ablage nicht erreichbar, scheitert unten
# das Ablegen.
HEADER="abruf_utc,abgelegt_utc,geltende_notams,paket_bytes"
if git -C "$STAGE" fetch -q --depth 1 "$NOTAM_ABLAGE" aktuell 2>/dev/null \
    && git -C "$STAGE" show FETCH_HEAD:protokoll.csv > "$STAGE/protokoll.alt" 2>/dev/null; then
  # Die letzten 5000 Läufe reichen; das sind bei stündlichem Lauf sieben Monate.
  { echo "$HEADER"; tail -n +2 "$STAGE/protokoll.alt" | tail -n 5000; } > "$STAGE/protokoll.csv"
else
  echo "$HEADER" > "$STAGE/protokoll.csv"
fi
rm -f "$STAGE/protokoll.alt"

mkdir "$STAGE/notam-de"
cp "$PACKAGE/manifest.json" "$PACKAGE/manifest.sig" "$PACKAGE/notam.json" "$STAGE/notam-de/"
cp "$WORK/bau.log" "$STAGE/bau.log"
[ ! -f "$PACKAGE-bericht.txt" ] || cp "$PACKAGE-bericht.txt" "$STAGE/bericht.txt"

FETCHED_UTC="$(date -u -r "$FETCHED" +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || date -u -d "@$FETCHED" +%Y-%m-%dT%H:%M:%SZ)"
VALID="$(sed -n 's/^\([0-9][0-9]*\) geltende NOTAMs.*/\1/p' "$WORK/bau.log" | head -n 1)"
BYTES="$(wc -c < "$PACKAGE/notam.json" | tr -d ' ')"
echo "$FETCHED_UTC,$NOW,${VALID:-},$BYTES" >> "$STAGE/protokoll.csv"

commit_and_push aktuell "NOTAM-Paket ${PACKAGE##*/}"
