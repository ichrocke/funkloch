#!/bin/sh
# Packt das Modul-Archiv von Funkloch Sprache (FUNKLOCH.md §6, docs/sprache.md):
#
#   funkloch-sprache[.exe]      Programm (mit Feature tts gebaut, siehe unten)
#   module.toml                 aus Modulliste und Crate-Metadaten
#   LICENSE-MIT, LICENSE-APACHE, THIRD-PARTY-LICENSES.txt (Rust-Abhängigkeiten)
#   LIZENZEN.txt                whisper.cpp, sherpa-onnx, ONNX Runtime … (packaging/sprache/LIZENZEN.txt)
#   LIZENZEN-onnxruntime-Drittteile.txt  Pflicht (lizenzen-sammeln.sh), aus
#                               FUNKLOCH_SPRACHE_LIZENZEN (Ordner) oder packaging/sprache/
#   whisper/                    whisper-server[.exe] samt Bibliotheken, LICENSE-whisper.cpp.txt
#   espeak/                     espeak-ng[.exe], espeak-ng-data/, COPYING (GPL-3.0), QUELLE.txt
#
# Aufruf (wie packaging/module/liste.sh es tut):
#   packaging/sprache/make-sprache-module.sh <version> <plattform> \
#     <funkloch-sprache> <third-party-lizenzen.txt> <zielordner>
#
# whisper/ und espeak/ kommen aus FUNKLOCH_SPRACHE_WHISPER und
# FUNKLOCH_SPRACHE_ESPEAK (Ordner, vorher mit whisper-bauen.sh/espeak-bauen.sh
# gebaut) oder aus FUNKLOCH_SPRACHE_DIR/<plattform>/whisper und …/espeak (so
# macht es der Release-Workflow, je Archiv-Plattform ein Unterordner, z. B.
# macos-aarch64/ und macos-x86_64/). Fehlen sie, baut dieses Skript sie
# selbst (quellen-holen.sh + whisper-bauen.sh + espeak-bauen.sh; geht nur auf
# passender Maschine). macOS: Plattform macos-aarch64 bzw. macos-x86_64
# („je-architektur“); die eSpeak-Daten sind überall gleich, für macos-x86_64
# kommen sie aus FUNKLOCH_SPRACHE_ESPEAK_DATEN (Ordner espeak-ng-data eines
# anderen Baus), sonst aus einem eigenen arm64-Bau.
#
# Das Programm muss mit `--features tts` und gesetztem SHERPA_ONNX_LIB_DIR
# gebaut sein (Windows zusätzlich RUSTFLAGS="-C target-feature=+crt-static");
# das prüft dieses Skript nicht (ohne Feature meldet das Modul „Vorlesen nicht
# enthalten“).
#
# Ergebnis: <zielordner>/funkloch-sprache-<plattform>.tar.gz (Windows: .zip).
set -eu
export COPYFILE_DISABLE=1

version="$1"; platform="$2"; bin="$3"; third="$4"; out="$5"
id="funkloch-sprache"
root="$(cd "$(dirname "$0")/../.." && pwd)"
hier="$root/packaging/sprache"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

exe="$id"; x=""
case "$platform" in
  windows-*) exe="$id.exe"; x=".exe" ;;
esac
case "$platform" in
  macos-aarch64) bp="macos-arm64" ;;
  *) bp="$platform" ;;
esac

whisper="${FUNKLOCH_SPRACHE_WHISPER:-}"
espeak="${FUNKLOCH_SPRACHE_ESPEAK:-}"
if [ -n "${FUNKLOCH_SPRACHE_DIR:-}" ]; then
  [ -n "$whisper" ] || whisper="$FUNKLOCH_SPRACHE_DIR/$platform/whisper"
  [ -n "$espeak" ] || espeak="$FUNKLOCH_SPRACHE_DIR/$platform/espeak"
fi
drittteile="${FUNKLOCH_SPRACHE_LIZENZEN:-$hier}/LIZENZEN-onnxruntime-Drittteile.txt"
if [ ! -f "$drittteile" ]; then
  echo "make-sprache-module.sh: fehlt: $drittteile (lizenzen-sammeln.sh erzeugt sie)" >&2
  exit 1
fi
if [ -z "$whisper" ] || [ -z "$espeak" ]; then
  "$hier/quellen-holen.sh" "$work/quellen" >&2
fi
if [ -z "$whisper" ]; then
  whisper="$work/whisper"
  "$hier/whisper-bauen.sh" "$bp" "$work/quellen" "$whisper" >&2
fi
if [ -z "$espeak" ]; then
  espeak="$work/espeak"
  "$hier/espeak-bauen.sh" "$bp" "$work/quellen" "$espeak" >&2
fi
if [ ! -d "$espeak/espeak-ng-data" ]; then
  # Nicht im Ordner des Aufrufers ablegen: in eine Arbeitskopie
  mkdir -p "$work/espeak-kopie"
  cp -R "$espeak/." "$work/espeak-kopie/"
  espeak="$work/espeak-kopie"
  daten="${FUNKLOCH_SPRACHE_ESPEAK_DATEN:-}"
  if [ -z "$daten" ]; then
    [ -d "$work/quellen" ] || "$hier/quellen-holen.sh" "$work/quellen" >&2
    "$hier/espeak-bauen.sh" macos-arm64 "$work/quellen" "$work/espeak-daten" >&2
    daten="$work/espeak-daten/espeak-ng-data"
  fi
  cp -R "$daten" "$espeak/espeak-ng-data"
fi
for f in "$whisper/whisper-server$x" "$espeak/espeak-ng$x" "$espeak/COPYING" "$espeak/QUELLE.txt"; do
  if [ ! -f "$f" ]; then
    echo "make-sprache-module.sh: fehlt: $f" >&2
    exit 1
  fi
done

if [ -n "${FREIGABE_DATEI:-}" ]; then
  freigabe="$(cat "$FREIGABE_DATEI")"
else
  freigabe="$("$root/packaging/modul-info.py" "$id" freigabe)"
fi
if [ -n "${FELDER_DATEI:-}" ]; then
  felder="$(cat "$FELDER_DATEI")"
else
  felder="$("$root/packaging/modul-info.py" "$id" felder)"
fi

cp "$bin" "$work/$exe"
chmod 755 "$work/$exe"
cat > "$work/module.toml" <<TOML
id = "$id"
version = "$version"
executable = "$id"
accepts_packs = []
TOML
if [ -n "$felder" ]; then
  printf '%s\n' "$felder" >> "$work/module.toml"
fi
if [ -n "$freigabe" ]; then
  printf '\n%s\n' "$freigabe" >> "$work/module.toml"
fi
cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$work/"
cp "$third" "$work/THIRD-PARTY-LICENSES.txt"
cp "$hier/LIZENZEN.txt" "$work/LIZENZEN.txt"
cp "$drittteile" "$work/LIZENZEN-onnxruntime-Drittteile.txt"
files="module.toml $exe LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.txt LIZENZEN.txt LIZENZEN-onnxruntime-Drittteile.txt whisper espeak"
mkdir -p "$work/whisper" "$work/espeak"
cp -R "$whisper/." "$work/whisper/"
cp -R "$espeak/." "$work/espeak/"
chmod 755 "$work/whisper/whisper-server$x" "$work/espeak/espeak-ng$x"

mkdir -p "$out"
out="$(cd "$out" && pwd)"
case "$platform" in
  windows-*)
    rm -f "$out/$id-$platform.zip"
    if command -v 7z >/dev/null 2>&1; then
      (cd "$work" && 7z a -tzip -mx=9 "$out/$id-$platform.zip" $files >/dev/null)
    else
      (cd "$work" && zip -qr -9 "$out/$id-$platform.zip" $files)
    fi
    echo "$out/$id-$platform.zip"
    ;;
  *)
    tar -czf "$out/$id-$platform.tar.gz" -C "$work" $files
    echo "$out/$id-$platform.tar.gz"
    ;;
esac
