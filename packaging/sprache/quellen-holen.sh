#!/usr/bin/env bash
# Holt die Quellen von whisper.cpp und eSpeak NG mit festen Commits (pins.sh),
# prüft die Commits und wendet die Patches aus packaging/sprache/patches/ an:
#
#   packaging/sprache/quellen-holen.sh <zielordner>
#
# Ergebnis: <zielordner>/whisper.cpp, <zielordner>/espeak-ng (jeweils ein
# Git-Klon mit genau einem Commit; der eSpeak-Klon dient auch
# espeak-quellarchiv.sh). Eine Stempeldatei merkt sich Commits und
# Patch-Stand; passt sie, macht das Skript nichts.
# Es werden nur Quelltexte geholt, keine fertigen Programme.
set -euo pipefail
# Keine Zeilenende-Umwandlung (Windows-Runner haben core.autocrlf=true),
# sonst passen die Patches nicht und die eSpeak-Daten ändern sich.
export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.autocrlf GIT_CONFIG_VALUE_0=false

hier="$(cd "$(dirname "$0")" && pwd)"
. "$hier/pins.sh"
ziel="${1:?Aufruf: quellen-holen.sh <zielordner>}"
mkdir -p "$ziel"
ziel="$(cd "$ziel" && pwd)"

stempel="$WHISPER_COMMIT $ESPEAK_COMMIT"
for f in "$hier"/quellen-holen.sh "$hier"/patches/*.patch; do
  stempel="$stempel $(sha256 "$f")"
done
if [ -f "$ziel/.stempel" ] && [ "$(cat "$ziel/.stempel")" = "$stempel" ] \
   && [ -d "$ziel/whisper.cpp" ] && [ -d "$ziel/espeak-ng" ]; then
  echo "Quellen sind aktuell: $ziel"
  exit 0
fi

holen() { # holen <repo> <commit> <ordner>
  local repo="$1" commit="$2" ordner="$3"
  rm -rf "$ordner"
  git init -q "$ordner"
  git -C "$ordner" remote add origin "$repo"
  echo "Hole $repo @ $commit"
  git -C "$ordner" fetch -q --depth 1 origin "$commit"
  git -C "$ordner" -c advice.detachedHead=false checkout -q FETCH_HEAD
  if [ "$(git -C "$ordner" rev-parse HEAD)" != "$commit" ]; then
    echo "Falscher Commit in $ordner" >&2; exit 1
  fi
}

rm -f "$ziel/.stempel"
holen "$WHISPER_REPO" "$WHISPER_COMMIT" "$ziel/whisper.cpp"
holen "$ESPEAK_REPO" "$ESPEAK_COMMIT" "$ziel/espeak-ng"

for p in "$hier"/patches/*-whisper-*.patch; do
  echo "Patch $(basename "$p")"
  git -C "$ziel/whisper.cpp" apply --whitespace=nowarn "$p"
done

echo "$stempel" > "$ziel/.stempel"
echo "Quellen bereit: $ziel"
