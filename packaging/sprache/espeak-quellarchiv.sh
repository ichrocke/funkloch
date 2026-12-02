#!/usr/bin/env bash
# Erzeugt das Quellarchiv zum ausgelieferten eSpeak NG (GPL-3.0-Pflicht:
# vollständiger Quelltext der ausgelieferten Fassung). Gehört als Datei zu
# jeder Funkloch-Veröffentlichung, deren Sprach-Modul espeak-ng enthält.
#
#   packaging/sprache/espeak-quellarchiv.sh <quellordner> <ausgabeordner>
#   (<quellordner> = Zielordner von quellen-holen.sh)
#
# Ergebnis: <ausgabeordner>/espeak-ng-<commit>.tar.gz (unveränderter Baum des
# gepinnten Commits, ohne .git) und daneben eine .sha256-Datei. Der Inhalt ist
# derselbe wie unter https://github.com/espeak-ng/espeak-ng/tree/<commit>.
# Unsere Bauweise (CMake-Optionen) steht in espeak-bauen.sh; Patches gibt es
# für eSpeak NG keine.
set -euo pipefail
hier="$(cd "$(dirname "$0")" && pwd)"
. "$hier/pins.sh"
quelle="$(cd "${1:?Aufruf: espeak-quellarchiv.sh <quellordner> <ausgabeordner>}" && pwd)/espeak-ng"
aus="${2:?Ausgabeordner fehlt}"
mkdir -p "$aus"
aus="$(cd "$aus" && pwd)"

ist="$(git -C "$quelle" rev-parse HEAD)"
if [ "$ist" != "$ESPEAK_COMMIT" ]; then
  echo "Quellbaum steht auf $ist, erwartet $ESPEAK_COMMIT" >&2; exit 1
fi
if [ -n "$(git -C "$quelle" status --porcelain)" ]; then
  echo "Quellbaum ist verändert: $quelle" >&2; exit 1
fi
name="espeak-ng-$ESPEAK_COMMIT"
git -C "$quelle" archive --format=tar --prefix="$name/" HEAD | gzip -n -9 > "$aus/$name.tar.gz"
( cd "$aus" && printf '%s  %s\n' "$(sha256 "$name.tar.gz")" "$name.tar.gz" > "$name.tar.gz.sha256" )
ls -l "$aus/$name.tar.gz"
cat "$aus/$name.tar.gz.sha256"
