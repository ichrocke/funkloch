#!/usr/bin/env bash
# Holt Mozilla-Übersetzungsmodelle aus der gepinnten Liste modelle-liste.txt,
# prüft SHA-256 der gepackten (.zst) und der entpackten Datei und legt sie im
# Layout von bergamot-worker ab: <zielordner>/<von>-<nach>/<datei>.
#
#   packaging/uebersetzer/modelle-holen.sh <zielordner> <paar> [<paar> …]
#   z. B. modelle-holen.sh modelle de-en en-de
#
# Gepackte Dateien bleiben in <zielordner>/.zst (Wiederverwendung, z. B. CI-Cache).
# Benötigt: curl, zstd.
set -euo pipefail

ziel="${1:?Aufruf: modelle-holen.sh <zielordner> <paar> [<paar> …]}"
shift
[ $# -gt 0 ] || { echo "Kein Sprachpaar angegeben" >&2; exit 2; }
hier="$(cd "$(dirname "$0")" && pwd)"
liste="$hier/modelle-liste.txt"
basis="https://firefox-settings-attachments.cdn.mozilla.net"
command -v zstd >/dev/null || { echo "zstd fehlt" >&2; exit 1; }

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

mkdir -p "$ziel/.zst"
for paar in "$@"; do
  gefunden=0
  while read -r p version datei ort sha_zst sha_roh; do
    case "$p" in ''|\#*) continue ;; esac
    [ "$p" = "$paar" ] || continue
    gefunden=$((gefunden + 1))
    mkdir -p "$ziel/$paar"
    roh="$ziel/$paar/$datei"
    if [ -f "$roh" ] && [ "$(sha256 "$roh")" = "$sha_roh" ]; then
      echo "vorhanden: $paar/$datei"
      continue
    fi
    zst="$ziel/.zst/$sha_zst.zst"
    if [ ! -f "$zst" ] || [ "$(sha256 "$zst")" != "$sha_zst" ]; then
      echo "lade: $paar/$datei ($version)"
      curl -fsSL --retry 3 -o "$zst.part" "$basis/$ort"
      mv "$zst.part" "$zst"
    fi
    ist="$(sha256 "$zst")"
    if [ "$ist" != "$sha_zst" ]; then
      echo "SHA-256 (.zst) stimmt nicht für $paar/$datei: $ist" >&2; rm -f "$zst"; exit 1
    fi
    zstd -q -d -f "$zst" -o "$roh.part"
    ist="$(sha256 "$roh.part")"
    if [ "$ist" != "$sha_roh" ]; then
      echo "SHA-256 (entpackt) stimmt nicht für $paar/$datei: $ist" >&2; rm -f "$roh.part"; exit 1
    fi
    mv "$roh.part" "$roh"
    echo "geprüft: $paar/$datei"
  done < "$liste"
  [ "$gefunden" -gt 0 ] || { echo "Paar $paar steht nicht in modelle-liste.txt" >&2; exit 1; }
done
