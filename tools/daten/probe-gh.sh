#!/usr/bin/env bash
# OpenFlightDeck: Ersatz für das Programm gh in der Probe des Daten-Laufs
# (APP-005). Die Tests in pipeline/tests/datenlauf.rs legen dieses Skript
# unter dem Namen gh vor das echte in den Suchpfad. Es spricht mit niemandem:
# Die „Ablage“ ist der Ordner in GH_ABLAGE, ein Unterordner je Release mit
# text.md (dem Text des Releases) und dateien/ (seinen Dateien).
#
# Es kennt genau die vier Aufrufe, die tools/daten/lauf.sh benutzt:
#   gh api "repos/<repo>/releases?per_page=100"
#   gh release download <tag> --repo <repo> --dir <ordner>
#   gh release create <tag> --repo <repo> --prerelease --title <titel> --notes-file <datei> <dateien>...
#   gh release delete <tag> --repo <repo> --yes --cleanup-tag
#
# GH_SCHEITERT nennt einen Anfang von Tags, bei denen „create“ scheitert,
# damit sich ein halb veröffentlichter Stand nachstellen lässt.
set -euo pipefail

: "${GH_ABLAGE:?GH_ABLAGE fehlt}"
mkdir -p "$GH_ABLAGE"

case "${1:-} ${2:-}" in
  "api repos/"*)
    for dir in "$GH_ABLAGE"/*/; do
      [ -d "$dir" ] || continue
      jq -n --arg tag "$(basename "$dir")" --rawfile body "$dir/text.md" \
        '{tag_name: $tag, draft: false, prerelease: true, body: $body}'
    done | jq -s .
    ;;
  "release download")
    tag="$3"; shift 3
    target=""
    while [ $# -gt 0 ]; do
      case "$1" in
        --dir) target="$2"; shift 2 ;;
        --repo) shift 2 ;;
        *) shift ;;
      esac
    done
    [ -d "$GH_ABLAGE/$tag/dateien" ] || { echo "release not found: $tag" >&2; exit 1; }
    mkdir -p "$target"
    cp "$GH_ABLAGE/$tag/dateien/"* "$target/"
    ;;
  "release create")
    tag="$3"; shift 3
    notes=""
    files=()
    while [ $# -gt 0 ]; do
      case "$1" in
        --repo|--title) shift 2 ;;
        --notes-file) notes="$2"; shift 2 ;;
        --prerelease) shift ;;
        *) files+=("$1"); shift ;;
      esac
    done
    if [ -n "${GH_SCHEITERT:-}" ] && [ "${tag#"$GH_SCHEITERT"}" != "$tag" ]; then
      echo "HTTP 500 (nachgestellt)" >&2
      exit 1
    fi
    [ ! -e "$GH_ABLAGE/$tag" ] || { echo "a release with the same tag name already exists: $tag" >&2; exit 1; }
    mkdir -p "$GH_ABLAGE/$tag/dateien"
    cp "$notes" "$GH_ABLAGE/$tag/text.md"
    cp "${files[@]}" "$GH_ABLAGE/$tag/dateien/"
    ;;
  "release delete")
    tag="$3"
    [ -d "$GH_ABLAGE/$tag" ] || { echo "release not found: $tag" >&2; exit 1; }
    rm -rf "${GH_ABLAGE:?}/$tag"
    ;;
  *)
    echo "probe-gh.sh kennt diesen Aufruf nicht: $*" >&2
    exit 2
    ;;
esac
