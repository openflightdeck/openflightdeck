#!/usr/bin/env bash
# OpenFlightDeck: den NOTAM-Lauf ohne Mensch einrichten (NTM-005). Einmal auf
# dem Rechner des Maintainers ausführen, aus dem Repository heraus:
#
#   tools/notam/lauf-einrichten.sh
#
# Das Skript braucht das Programm gh, angemeldet mit einem Konto, das die
# Repositories der Organisation verwalten darf, und den Zugang zum
# NOTAM-Dienst in ~/.config/openflightdeck/nms.env (wie tools/notam/abruf.sh).
# In der Organisation müssen Deploy Keys eingeschaltet sein (Settings, Member
# privileges, Deploy keys); neue Organisationen haben sie ausgeschaltet.
#
# Was es tut, jeder Schritt nur, wenn er noch fehlt:
#   1. legt das private Repository für die NOTAM-Pakete an,
#   2. erzeugt den Schlüssel des Laufs (~/.config/openflightdeck/lauf.key),
#   3. erzeugt einen SSH-Schlüssel, mit dem der Lauf in das private
#      Repository schreiben darf, und trägt ihn dort ein,
#   4. legt im öffentlichen Repository die Umgebung „daten-lauf“ an, die nur
#      der Zweig main benutzen darf, und hinterlegt dort die vier Geheimnisse,
#   5. schaltet den Lauf ein (Variable NOTAM_LAUF=an).
#
# Kein Geheimnis wird ausgegeben. Am Ende nennt das Skript den öffentlichen
# Teil des Schlüssels des Laufs; der kommt nach Durchsicht in
# crates/ofd-core/src/packages.rs (RUN_PACKAGE_KEYS).
#
# Abschalten: gh variable set NOTAM_LAUF --repo openflightdeck/openflightdeck --body aus
set -euo pipefail

REPO="${OFD_REPO:-openflightdeck/openflightdeck}"
STORE="${OFD_NOTAM_ABLAGE:-openflightdeck/notam-test}"
ENVIRONMENT="daten-lauf"
CONFIG="$HOME/.config/openflightdeck"
NMS_ENV="${NMS_ENV_FILE:-$CONFIG/nms.env}"
RUN_KEY="$CONFIG/lauf.key"
DEPLOY_KEY="$CONFIG/notam-ablage"
DEPLOY_TITLE="Stündlicher NOTAM-Lauf"

step() { printf '\n== %s\n' "$1"; }
need() { command -v "$1" >/dev/null 2>&1 || { echo "Fehlt: das Programm $1" >&2; exit 1; }; }

need gh
need openssl
need ssh-keygen
need cargo
gh auth status >/dev/null 2>&1 || { echo "gh ist nicht angemeldet: gh auth login" >&2; exit 1; }
[ -f "$NMS_ENV" ] || { echo "Fehlt: $NMS_ENV mit NMS_CLIENT_ID und NMS_CLIENT_SECRET" >&2; exit 1; }
[ -f Cargo.toml ] && [ -d pipeline ] || { echo "Bitte im Ordner des Repositorys ausführen." >&2; exit 1; }
# shellcheck disable=SC1090
source "$NMS_ENV"
: "${NMS_CLIENT_ID:?NMS_CLIENT_ID fehlt in $NMS_ENV}"
: "${NMS_CLIENT_SECRET:?NMS_CLIENT_SECRET fehlt in $NMS_ENV}"
mkdir -p "$CONFIG"
chmod 700 "$CONFIG"

step "1. Privates Repository $STORE"
if gh repo view "$STORE" --json visibility --jq .visibility >/dev/null 2>&1; then
  visibility="$(gh repo view "$STORE" --json visibility --jq .visibility)"
  [ "$visibility" = "PRIVATE" ] || { echo "$STORE ist nicht privat ($visibility). Abbruch." >&2; exit 1; }
  echo "gibt es schon, privat"
else
  gh repo create "$STORE" --private \
    --description "NOTAM-Pakete des Testlaufs. Nicht öffentlich: Die Weitergabe der Daten ist nicht geklärt."
fi

step "2. Schlüssel des Laufs"
if [ -s "$RUN_KEY" ]; then
  echo "gibt es schon: $RUN_KEY"
else
  (umask 077; openssl rand -hex 32 > "$RUN_KEY")
  echo "erzeugt: $RUN_KEY (bitte im Passwortmanager sichern)"
fi

step "3. Schreibzugang des Laufs zur Ablage"
if [ ! -s "$DEPLOY_KEY" ]; then
  ssh-keygen -q -t ed25519 -N "" -C "openflightdeck notam-lauf" -f "$DEPLOY_KEY"
  echo "erzeugt: $DEPLOY_KEY"
fi
# Verglichen wird der Schlüssel selbst, nicht sein Name.
deploy_public="$(cut -d' ' -f1,2 "$DEPLOY_KEY.pub")"
known_keys="$(gh api "repos/$STORE/keys" --jq '.[].key')"
if grep -qxF "$deploy_public" <<< "$known_keys"; then
  echo "im Repository schon eingetragen"
else
  gh repo deploy-key add "$DEPLOY_KEY.pub" --repo "$STORE" --allow-write --title "$DEPLOY_TITLE"
fi

step "4. Umgebung $ENVIRONMENT und Geheimnisse in $REPO"
# Nur der Zweig main darf die Umgebung und damit die Geheimnisse benutzen.
printf '%s' '{"deployment_branch_policy":{"protected_branches":false,"custom_branch_policies":true}}' \
  | gh api --method PUT "repos/$REPO/environments/$ENVIRONMENT" --input - >/dev/null
allowed_branches="$(gh api "repos/$REPO/environments/$ENVIRONMENT/deployment-branch-policies" \
  --jq '.branch_policies[].name')"
if ! grep -qxF main <<< "$allowed_branches"; then
  gh api --method POST "repos/$REPO/environments/$ENVIRONMENT/deployment-branch-policies" \
    -f name=main >/dev/null
fi
# Die Werte gehen über die Standardeingabe an gh und werden dort
# verschlüsselt; sie stehen in keiner Befehlszeile.
printf '%s' "$NMS_CLIENT_ID"     | gh secret set NMS_CLIENT_ID     --repo "$REPO" --env "$ENVIRONMENT"
printf '%s' "$NMS_CLIENT_SECRET" | gh secret set NMS_CLIENT_SECRET --repo "$REPO" --env "$ENVIRONMENT"
gh secret set LAUF_SCHLUESSEL         --repo "$REPO" --env "$ENVIRONMENT" < "$RUN_KEY"
gh secret set NOTAM_ABLAGE_SCHLUESSEL --repo "$REPO" --env "$ENVIRONMENT" < "$DEPLOY_KEY"

step "5. Lauf einschalten"
gh variable set NOTAM_LAUF --repo "$REPO" --body an
echo "Der Lauf startet zur nächsten Stunde, sobald .github/workflows/notam-lauf.yml in main ist."
echo "Sofort starten: gh workflow run notam-lauf.yml --repo $REPO"

step "Öffentlicher Schlüssel des Laufs"
PUBLIC="$(cargo run --quiet --release -p ofd-pipeline -- public-key --key-file "$RUN_KEY")"
echo "$PUBLIC"
echo
echo "Diese 64 Zeichen sind nicht geheim. Sie kommen nach Durchsicht in"
echo "crates/ofd-core/src/packages.rs (RUN_PACKAGE_KEYS); erst dann nimmt die App"
echo "Pakete des Laufs an."
