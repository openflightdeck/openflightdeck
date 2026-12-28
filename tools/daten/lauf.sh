#!/usr/bin/env bash
# OpenFlightDeck: ein Lauf ohne Mensch für Navigationsdaten und
# Luftfahrtlayer (APP-005). Holt den Export von openAIP, baut daraus die
# beiden Pakete, prüft sie und veröffentlicht sie als Releases. Der Lauf bei
# GitHub (.github/workflows/daten-lauf.yml) ruft dieses Skript einmal am Tag
# auf; es läuft genauso auf einem Mac.
#
# Aufruf:
#   tools/daten/lauf.sh <ofd-pipeline> <arbeitsordner>
#
# <ofd-pipeline> ist das gebaute Programm der Pipeline, der Arbeitsordner
# muss leer sein oder fehlen.
#
# Was der Lauf tut:
#   1. liest die Liste der Releases und lädt das neueste Navigationsdatenpaket
#      als Vorgänger,
#   2. holt den Export (tools/daten/export-holen.sh),
#   3. hört auf, wenn der Export derselbe ist wie beim Vorgänger und der
#      Vorgänger jünger als sieben Tage ist: Dann gibt es nichts Neues,
#   4. baut die Navigationsdaten mit den Regeln für den Bau ohne Mensch
#      (NAV-016, NAV-018). Blockiert ein Mangel, entsteht nichts, und der
#      Lauf endet mit 3,
#   5. baut daraus den Luftfahrtlayer mit derselben Version und zählt nach,
#      ob jedes Objekt in den Kacheln steht (NAV-019),
#   6. prüft beide Pakete so, wie die App es tut,
#   7. veröffentlicht beide als Release, lädt sie wieder und prüft noch
#      einmal,
#   8. löscht ältere Releases dieser beiden Arten bis auf die neuesten drei.
#      Die App liest nur die ersten 100 Releases; ohne das Aufräumen rutschten
#      Karte und Gelände nach einigen Wochen aus ihrer Liste.
#
# Ende mit 0: veröffentlicht oder nichts Neues. Ende mit 3: Ein Mangel hat
# die Veröffentlichung gestoppt. Jedes andere Ende ist ein Fehler. In den
# beiden letzten Fällen ist nichts veröffentlicht, und der letzte Stand
# bleibt, wie er war. Was geschehen ist, steht in <arbeitsordner>/meldung.md.
#
# Umgebung:
#   LAUF_SCHLUESSEL_DATEI   geheimer Schlüssel des Laufs (Pflicht)
#   DATEN_PRUEFER           das gebaute Beispiel verify_package aus ofd-core
#                           (Pflicht); „keiner“ nur für die Probe mit
#                           Schlüsseln, die die App nicht kennt
#   GH_TOKEN                Zugang für das Programm gh
#   DATEN_REPO              Repository der Releases, Vorgabe
#                           openflightdeck/openflightdeck
#   DATEN_BESTAETIGT        Kennungen entfallener Lufträume, die ein Mensch
#                           bestätigt hat, durch Komma getrennt
#   DATEN_ERZWINGEN         „ja“ veröffentlicht auch einen unveränderten
#                           Export
#   DATEN_BEHALTEN          so viele Releases je Art bleiben, Vorgabe 3
#   DATEN_VORGAENGER_SCHLUESSEL  öffentliche Schlüssel, mit denen der
#                           Vorgänger außer dem Schlüssel des Laufs signiert
#                           sein darf; Vorgabe ist der Schlüssel des
#                           Maintainers aus ofd_core::packages
#   DATEN_ABRUF, DATEN_LAYERBAU, DATEN_TAG   Ersatz für Abruf, Kachelbau und
#                           das heutige Datum; nur für die Probe ohne Netz
set -euo pipefail

[ $# -eq 2 ] || { echo "Aufruf: $0 <ofd-pipeline> <arbeitsordner>" >&2; exit 2; }
PIPELINE="$1"
WORK="$2"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"

REPO="${DATEN_REPO:-openflightdeck/openflightdeck}"
REGION="de"
KEEP="${DATEN_BEHALTEN:-3}"
TODAY="${DATEN_TAG:-$(date -u +%F)}"
# Nach so vielen Tagen erscheint ein neuer Stand auch ohne Änderung, damit
# das Alter, das die App zeigt, zu einer Quelle passt, die sich nicht rührt.
REFRESH_DAYS=7
# Öffentlicher Schlüssel des Maintainers (TRUSTED_PACKAGE_KEYS). Nicht geheim.
PREVIOUS_KEYS="${DATEN_VORGAENGER_SCHLUESSEL:-44e50767489e0d44eaf5e25a2ce2e7b6b6e61d24a4728805ad9b23e9869f9889}"
SOURCE="openAIP"
LICENSE="CC BY-NC 4.0"
ATTRIBUTION="Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0"

[ -x "$PIPELINE" ] || { echo "Kein ausführbares Programm: $PIPELINE" >&2; exit 2; }
: "${LAUF_SCHLUESSEL_DATEI:?LAUF_SCHLUESSEL_DATEI fehlt}"
: "${DATEN_PRUEFER:?DATEN_PRUEFER fehlt}"
[ -s "$LAUF_SCHLUESSEL_DATEI" ] || { echo "Schlüssel des Laufs fehlt oder ist leer." >&2; exit 2; }
[ "$DATEN_PRUEFER" = "keiner" ] || [ -x "$DATEN_PRUEFER" ] || { echo "Kein ausführbares Programm: $DATEN_PRUEFER" >&2; exit 2; }
case "$KEEP" in ''|*[!0-9]*) echo "DATEN_BEHALTEN ist keine Zahl." >&2; exit 2 ;; esac
[ "$KEEP" -ge 2 ] || { echo "DATEN_BEHALTEN muss mindestens 2 sein." >&2; exit 2; }
for tool in gh jq; do
  command -v "$tool" >/dev/null 2>&1 || { echo "Fehlt: das Programm $tool" >&2; exit 2; }
done
# Linux nennt das Programm sha256sum, ein Mac shasum.
if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$@"; }
elif command -v shasum >/dev/null 2>&1; then
  sha256() { shasum -a 256 "$@"; }
else
  echo "Fehlt: sha256sum oder shasum" >&2; exit 2
fi

mkdir -p "$WORK"
[ -z "$(ls -A "$WORK")" ] || { echo "Arbeitsordner ist nicht leer: $WORK" >&2; exit 2; }
NOTE="$WORK/meldung.md"
: > "$NOTE"

say() { printf '%s\n' "$*"; }
note() { printf '%s\n' "$*" >> "$NOTE"; }
fail() {
  say "FEHLER: $*" >&2
  note "Der Lauf ist gescheitert: $*"
  note ""
  note "Es ist nichts veröffentlicht; der letzte Stand auf der Ablage ist unverändert."
  exit 1
}
check() {
  [ "$DATEN_PRUEFER" = "keiner" ] && return 0
  "$DATEN_PRUEFER" "$@"
}
german() { printf '%s.%s.%s' "${1:8:2}" "${1:5:2}" "${1:0:4}"; }
# Ganze Tage von einem Datum zum anderen. Mit jq gerechnet, weil date auf
# Linux und auf einem Mac verschiedene Optionen hat.
days_between() {
  jq -rn --arg from "$1" --arg to "$2" \
    '[$from, $to] | map(strptime("%Y-%m-%d") | mktime) | (.[1] - .[0]) / 86400 | floor'
}
# Alles bis auf die letzten $1 Zeilen.
all_but_last() {
  awk -v keep="$1" '{ line[NR] = $0 } END { for (i = 1; i <= NR - keep; i++) print line[i] }'
}

# 1. Die Ablage.
RELEASES="$WORK/releases.json"
gh api "repos/$REPO/releases?per_page=100" > "$RELEASES" \
  || fail "Die Liste der Releases ließ sich nicht lesen."
# Die Versionen einer Art, die älteste zuerst.
versions() {
  jq -r --arg prefix "$1-$REGION-" \
    '.[] | select(.draft | not) | .tag_name | select(startswith($prefix)) | ltrimstr($prefix)' \
    "$RELEASES" | sort -V
}
PREVIOUS_VERSION="$(versions navdata | tail -n 1)"
[ -n "$PREVIOUS_VERSION" ] \
  || fail "Auf der Ablage liegt kein Navigationsdatenpaket. Das erste Paket einer Region baut ein Mensch (pipeline/README.md)."
PREVIOUS_TAG="navdata-$REGION-$PREVIOUS_VERSION"
PREVIOUS="$WORK/davor"
gh release download "$PREVIOUS_TAG" --repo "$REPO" --dir "$PREVIOUS" \
  || fail "Das Paket davor, $PREVIOUS_TAG, ließ sich nicht laden."
say "Paket davor: $PREVIOUS_TAG"

# 2. Der Export.
EXPORT="$WORK/export"
if ! bash "${DATEN_ABRUF:-$HERE/export-holen.sh}" "$EXPORT" > "$WORK/abruf.log" 2>&1; then
  cat "$WORK/abruf.log" >&2
  fail "Der Export von openAIP ließ sich nicht holen. $(grep -E '^FEHLER ' "$WORK/abruf.log" | head -n 5 | tr '\n' ' ')"
fi
cat "$WORK/abruf.log"

# 3. Gibt es etwas Neues? Verglichen wird die Prüfsumme über die fünf
# Dateien mit der, die im Release des Vorgängers steht.
EXPORT_SUM="$(cd "$EXPORT" && sha256 de_asp.json de_apt.json de_nav.json de_obs.json de_rpp.json | sha256 | cut -d' ' -f1)"
PREVIOUS_SUM="$(jq -r --arg tag "$PREVIOUS_TAG" '.[] | select(.tag_name == $tag) | .body // ""' "$RELEASES" \
  | grep -oE 'Prüfsumme des Exports: [0-9a-f]{64}' | head -n 1 | cut -d' ' -f4 || true)"
PREVIOUS_DATE="${PREVIOUS_VERSION:0:10}"
AGE_DAYS="$(days_between "$PREVIOUS_DATE" "$TODAY" 2>/dev/null || echo 999)"
LAYER_THERE="$(versions luftfahrtlayer | grep -cxF "$PREVIOUS_VERSION" || true)"
if [ "$EXPORT_SUM" = "$PREVIOUS_SUM" ] && [ "$LAYER_THERE" -gt 0 ] \
   && [ "$AGE_DAYS" -lt "$REFRESH_DAYS" ] && [ "${DATEN_ERZWINGEN:-nein}" != "ja" ]; then
  say "Unverändert: Der Export ist derselbe wie bei $PREVIOUS_TAG. Nichts veröffentlicht."
  note "Der Export von openAIP ist derselbe wie beim Stand $PREVIOUS_VERSION. Es ist nichts veröffentlicht."
  echo "unveraendert" > "$WORK/ergebnis.txt"
  exit 0
fi

# Die Version ist der Tag des Abrufs mit laufender Nummer.
LAST_NUMBER="$( { versions navdata; versions luftfahrtlayer; } \
  | grep -E "^${TODAY}\.[0-9]+$" | sed -E 's/^.*\.([0-9]+)$/\1/' | sort -n | tail -n 1 || true)"
VERSION="$TODAY.$(( ${LAST_NUMBER:-0} + 1 ))"
NAV_TAG="navdata-$REGION-$VERSION"
LAYER_TAG="luftfahrtlayer-$REGION-$VERSION"
NAV="$WORK/$NAV_TAG"
LAYER="$WORK/$LAYER_TAG"
REPORT="$NAV-bericht.txt"

# 4. Navigationsdaten bauen.
set +e
"$PIPELINE" build \
  --input "$EXPORT" --prefix de --as-of "$TODAY" --created "$TODAY" \
  --region DE --version "$VERSION" \
  --source "$SOURCE" --license "$LICENSE" --attribution "$ATTRIBUTION" \
  --previous "$PREVIOUS" --previous-keys "$PREVIOUS_KEYS" \
  --unattended "${DATEN_BESTAETIGT:-keine}" \
  --out "$NAV" --key-file "$LAUF_SCHLUESSEL_DATEI" > "$WORK/bau.log" 2>&1
BUILD_STATUS=$?
set -e
cat "$WORK/bau.log"
if [ "$BUILD_STATUS" -eq 2 ] && [ -s "$REPORT" ]; then
  say "GESTOPPT: Ein Mangel blockiert. Es ist nichts veröffentlicht."
  note "Der Paketbau hat den Export von openAIP vom $(german "$TODAY") nicht angenommen. Es ist nichts veröffentlicht; auf der Ablage und in der App gilt weiter der Stand $PREVIOUS_VERSION."
  note ""
  note '```'
  grep -E '^(STOPP|Lufträume|Flugplätze|Navaids|Hindernisse|Meldepunkte|Mängel|Ergebnis|Vergleich)' "$REPORT" >> "$NOTE" || true
  note '```'
  note ""
  if grep -q 'ist nicht bestätigt' "$REPORT"; then
    confirm="$(grep -E '^STOPP: .* fehlt gegenüber dem Paket davor' "$REPORT" | sed -E 's/^.*\(([^()]+)\) fehlt gegenüber.*$/\1/' | paste -sd, -)"
    note "Fehlt ein Luftraum zu Recht (gegen die ICAO-Karte oder das Luftfahrthandbuch gehalten), bestätigt ein Mensch das mit einem Lauf von Hand:"
    note ""
    note '```'
    note "gh workflow run daten-lauf.yml --repo $REPO -f bestaetigt=$confirm"
    note '```'
    note ""
  fi
  note "Der ganze Bericht hängt am Lauf als Artefakt „bericht“."
  echo "gestoppt" > "$WORK/ergebnis.txt"
  exit 3
fi
[ "$BUILD_STATUS" -eq 0 ] || fail "Der Paketbau ist abgebrochen (Ende mit $BUILD_STATUS): $(tail -n 3 "$WORK/bau.log" | tr '\n' ' ')"

# 5. Luftfahrtlayer aus genau diesen Navigationsdaten.
"$PIPELINE" layers --database "$NAV/navdata.sqlite" --out "$WORK/layer" > "$WORK/layer.log" 2>&1 \
  || { cat "$WORK/layer.log" >&2; fail "Die Layer-Dateien ließen sich nicht schreiben."; }
mkdir -p "$LAYER"
"${DATEN_LAYERBAU:-$ROOT/pipeline/karte/luftfahrtlayer.sh}" "$WORK/layer" "$LAYER/luftfahrt.pmtiles" >> "$WORK/layer.log" 2>&1 \
  || { tail -n 20 "$WORK/layer.log" >&2; fail "Die Kacheln des Luftfahrtlayers ließen sich nicht bauen."; }
# Das Kachelwerkzeug lässt je nach Version Objekte weg, ohne einen Fehler zu
# melden. Darum zählt die Pipeline selbst nach (NAV-019).
if ! "$PIPELINE" layer-check --layers "$WORK/layer" --tiles "$LAYER/luftfahrt.pmtiles" > "$WORK/layer-pruefung.log" 2>&1; then
  cat "$WORK/layer-pruefung.log" >&2
  fail "Im Luftfahrtlayer fehlen Objekte, die in den Navigationsdaten stehen: $(grep -E ' von ' "$WORK/layer-pruefung.log" | tr '\n' ';' | sed 's/;$//; s/;/; /g')"
fi
cat "$WORK/layer-pruefung.log"
jq -n --arg version "$VERSION" --arg today "$TODAY" --arg source "$SOURCE" \
      --arg license "$LICENSE" --arg attribution "$ATTRIBUTION" \
  '{region: "DE", version: $version, created: $today,
    sources: [{name: $source, as_of: $today, license: $license, attribution: $attribution}],
    files: ["luftfahrt.pmtiles"]}' > "$WORK/layer-paket.json"
"$PIPELINE" seal --spec "$WORK/layer-paket.json" --dir "$LAYER" --key-file "$LAUF_SCHLUESSEL_DATEI" >> "$WORK/layer.log" 2>&1 \
  || { tail -n 20 "$WORK/layer.log" >&2; fail "Der Luftfahrtlayer ließ sich nicht versiegeln."; }
say "Luftfahrtlayer gebaut: $(wc -c < "$LAYER/luftfahrt.pmtiles" | tr -d ' ') Bytes"

# 6. Nimmt die App beide an?
check "$NAV" "$LAYER" || fail "Die App nähme die gebauten Pakete nicht an."

# 7. Veröffentlichen. Der Text jedes Releases nennt Quelle, Lizenz und was
# sich geändert hat.
CHANGES="$WORK/aenderungen.txt"
{
  grep -E '^(Vergleich mit dem Paket davor|Lufträume: |Flugplätze: |Navaids: |Hindernisse: |Meldepunkte: )' "$REPORT" | grep -E 'davor' || true
  echo
  grep -E '^(Entfallen|Neu)' "$REPORT" | head -n 400 || true
} > "$CHANGES"
release_notes() {
  cat <<EOF
Datenpaket für OpenFlightDeck, Region Deutschland. $1

**Entwicklungsstand, nicht für die Navigation.** Die App nimmt das Paket nur an, wenn die Signatur in \`manifest.sig\` zum hinterlegten Schlüssel passt und jede Datei die Prüfsumme aus \`manifest.json\` hat.

Quelle und Lizenz:
- openAIP (https://www.openaip.net), CC BY-NC 4.0. Die Daten dürfen nicht verkauft werden.

Gebaut und veröffentlicht von einem Lauf ohne Mensch (\`tools/daten/lauf.sh\`, \`docs/decisions/0014-luftfahrtdaten-im-takt.md\`). Kein Mensch hat diesen Stand gegen die ICAO-Karte geprüft.

Prüfsumme des Exports: $EXPORT_SUM

Änderungen gegenüber dem Stand $PREVIOUS_VERSION:

\`\`\`
$(cat "$CHANGES")
\`\`\`
EOF
}
release_notes "Lufträume, Flugplätze, Funknavigationsanlagen, Hindernisse und Meldepunkte als SQLite-Datei, Datenstand $(german "$TODAY")." > "$WORK/navdata-text.md"
release_notes "Lufträume, Flugplätze, Funknavigationsanlagen, Hindernisse und Meldepunkte als Kartenlayer (PMTiles), gebaut aus dem Navigationsdatenpaket gleichen Stands." > "$WORK/layer-text.md"

# Erst der Layer, dann die Navigationsdaten: Die App wechselt nur auf einen
# Stand, zu dem beide Pakete da sind, und der nächste Lauf nimmt die
# Navigationsdaten als Vorgänger. Scheitert der zweite Schritt, verschwindet
# der erste wieder.
gh release create "$LAYER_TAG" --repo "$REPO" --prerelease \
  --title "Luftfahrtlayer DE $VERSION" --notes-file "$WORK/layer-text.md" \
  "$LAYER/manifest.json" "$LAYER/manifest.sig" "$LAYER/luftfahrt.pmtiles" > /dev/null \
  || fail "Das Release $LAYER_TAG ließ sich nicht anlegen."
if ! gh release create "$NAV_TAG" --repo "$REPO" --prerelease \
    --title "Navigationsdaten DE $VERSION" --notes-file "$WORK/navdata-text.md" \
    "$NAV/manifest.json" "$NAV/manifest.sig" "$NAV/navdata.sqlite" > /dev/null; then
  gh release delete "$LAYER_TAG" --repo "$REPO" --yes --cleanup-tag > /dev/null 2>&1 || true
  gh release delete "$NAV_TAG" --repo "$REPO" --yes --cleanup-tag > /dev/null 2>&1 || true
  fail "Das Release $NAV_TAG ließ sich nicht anlegen."
fi

# Wieder laden und prüfen, was wirklich auf der Ablage liegt.
BACK="$WORK/zurueck"
for tag in "$NAV_TAG" "$LAYER_TAG"; do
  gh release download "$tag" --repo "$REPO" --dir "$BACK/$tag" \
    || fail "Das veröffentlichte Release $tag ließ sich nicht wieder laden."
done
cmp -s "$NAV/navdata.sqlite" "$BACK/$NAV_TAG/navdata.sqlite" \
  && cmp -s "$LAYER/luftfahrt.pmtiles" "$BACK/$LAYER_TAG/luftfahrt.pmtiles" \
  && cmp -s "$NAV/manifest.sig" "$BACK/$NAV_TAG/manifest.sig" \
  && cmp -s "$LAYER/manifest.sig" "$BACK/$LAYER_TAG/manifest.sig" \
  || fail "Auf der Ablage liegt etwas anderes als gebaut wurde ($NAV_TAG, $LAYER_TAG). Bitte ansehen."
check "$BACK/$NAV_TAG" "$BACK/$LAYER_TAG" \
  || fail "Die App nähme die veröffentlichten Pakete nicht an ($NAV_TAG, $LAYER_TAG). Bitte ansehen."
say "Veröffentlicht: $NAV_TAG und $LAYER_TAG"

# 8. Aufräumen: Von beiden Arten bleiben die neuesten Releases. Karte,
# Gelände und Schummerung rührt der Lauf nie an.
REMOVED=""
for kind in navdata luftfahrtlayer; do
  for old in $( { versions "$kind"; echo "$VERSION"; } | sort -V -u | all_but_last "$KEEP"); do
    if gh release delete "$kind-$REGION-$old" --repo "$REPO" --yes --cleanup-tag > /dev/null; then
      REMOVED="$REMOVED $kind-$REGION-$old"
    else
      # Bleibt ein altes Release liegen, schadet das nicht; der nächste
      # Lauf versucht es wieder.
      say "Hinweis: $kind-$REGION-$old ließ sich nicht löschen."
    fi
  done
done
[ -z "$REMOVED" ] || say "Aufgeräumt:$REMOVED"

note "Veröffentlicht: Luftfahrtdaten mit dem Stand $(german "$TODAY") ($NAV_TAG und $LAYER_TAG)."
note ""
note '```'
cat "$CHANGES" >> "$NOTE"
note '```'
[ -z "$REMOVED" ] || note "Gelöscht, weil neuere da sind:$REMOVED"
echo "veroeffentlicht $VERSION" > "$WORK/ergebnis.txt"
