#!/bin/sh
# Packt das Modul-Archiv von Funkloch Übersetzer (FUNKLOCH.md §6):
# funkloch-uebersetzer, module.toml, Lizenzen und bergamot/ (bergamot-worker
# und seine Lizenzliste LIZENZEN.txt, siehe docs/uebersetzer.md, „Bau“).
#
#   packaging/uebersetzer/make-uebersetzer-module.sh <version> <plattform> \
#     <funkloch-uebersetzer> <third-party-lizenzen.txt> <zielordner> [bergamot-worker]
#
# Der Worker kommt aus dem 6. Parameter, der Umgebungsvariablen
# FUNKLOCH_BERGAMOT_WORKER (eine Datei) oder FUNKLOCH_BERGAMOT_WORKER_DIR
# (Ordner mit <plattform>/bergamot-worker[.exe], z. B. macos-aarch64/ und
# macos-x86_64/ – so findet der Release-Workflow für beide macOS-Archive den
# passenden Worker; fehlt die Datei dort, ist das ein Fehler, kein Selbstbau).
# Fehlt alles, baut dieses Skript den Worker selbst
# (bergamot-bauen.sh, dauert einige Minuten und geht nur auf passender
# Maschine; macos-universal baut beide Architekturen und fügt sie mit lipo
# zusammen). Aufruf aus packaging/module/liste.sh (modul_packen) ohne den
# 6. Parameter.
#
# module.toml bekommt wie bei make-module.sh die Felder aus
# [package.metadata.funkloch] (FELDER_DATEI oder packaging/modul-info.py … felder)
# und den Abschnitt [freigabe] (FREIGABE_DATEI oder … freigabe).
#
# Beispiel:
#   packaging/uebersetzer/make-uebersetzer-module.sh 0.1.0 macos-aarch64 \
#     target/aarch64-apple-darwin/release/funkloch-uebersetzer \
#     licenses/THIRD-PARTY-funkloch-uebersetzer.txt dist target/uebersetzer/aus/bergamot-worker
#
# Ergebnis: <zielordner>/funkloch-uebersetzer-<plattform>.tar.gz (Windows: .zip).
set -eu
export COPYFILE_DISABLE=1

version="$1"; platform="$2"; bin="$3"; third="$4"; out="$5"
worker="${6:-${FUNKLOCH_BERGAMOT_WORKER:-}}"
id="funkloch-uebersetzer"
root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

exe="$id"
wexe="bergamot-worker"
case "$platform" in
  windows-*) exe="$id.exe"; wexe="bergamot-worker.exe" ;;
esac

# Worker besorgen (vorhanden oder selbst bauen).
if [ -z "$worker" ] && [ -n "${FUNKLOCH_BERGAMOT_WORKER_DIR:-}" ]; then
  worker="$FUNKLOCH_BERGAMOT_WORKER_DIR/$platform/$wexe"
fi
if [ -z "$worker" ]; then
  bau="$work/bau"
  case "$platform" in
    macos-universal)
      "$root/packaging/uebersetzer/bergamot-bauen.sh" macos-arm64 "$bau/arm64" >&2
      "$root/packaging/uebersetzer/bergamot-bauen.sh" macos-x86_64 "$bau/x86_64" >&2
      lipo -create -output "$bau/bergamot-worker" "$bau/arm64/bergamot-worker" "$bau/x86_64/bergamot-worker"
      worker="$bau/bergamot-worker"
      ;;
    *)
      case "$platform" in
        macos-aarch64) bp="macos-arm64" ;;
        *) bp="$platform" ;;
      esac
      "$root/packaging/uebersetzer/bergamot-bauen.sh" "$bp" "$bau" >&2
      worker="$bau/$wexe"
      ;;
  esac
fi
if [ ! -f "$worker" ]; then
  echo "make-uebersetzer-module.sh: bergamot-worker fehlt: $worker" >&2
  exit 1
fi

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
# THIRD-PARTY-LICENSES.txt: Rust-Bibliotheken (cargo about) und, aus Spalte 6
# der Modulliste, die Schriften der Oberfläche. Die Teile des Hilfsprogramms
# (Bergamot, Marian, …) stehen vollständig in bergamot/LIZENZEN.txt; hier ein
# Verweis darauf, damit eine Datei zu allem hinführt.
cp "$third" "$work/THIRD-PARTY-LICENSES.txt"
cat >> "$work/THIRD-PARTY-LICENSES.txt" <<'TEXT'


==============================================================================
bergamot/bergamot-worker (Hilfsprogramm zum Übersetzen)
==============================================================================

Bergamot und Marian (mozilla/translations, MPL-2.0) samt der eingebundenen
Bibliotheken: Übersicht, Quellen und vollständige Lizenztexte stehen in
bergamot/LIZENZEN.txt neben dem Hilfsprogramm. Die Übersetzungsmodelle
(Sprachpakete) stammen von Mozilla (Firefox Translations), Lizenz MPL-2.0.
TEXT
mkdir -p "$work/bergamot"
cp "$worker" "$work/bergamot/$wexe"
chmod 755 "$work/bergamot/$wexe"
cp "$root/packaging/uebersetzer/LIZENZEN.txt" "$work/bergamot/LIZENZEN.txt"

mkdir -p "$out"
out="$(cd "$out" && pwd)"
files="module.toml $exe LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.txt bergamot"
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
