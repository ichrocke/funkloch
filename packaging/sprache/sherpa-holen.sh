#!/usr/bin/env bash
# Holt die statischen sherpa-onnx-Bibliotheken (Apache-2.0, mit onnxruntime,
# MIT) für eine Plattform, prüft die SHA-256 aus pins.sh und entpackt sie:
#
#   packaging/sprache/sherpa-holen.sh <plattform> <zielordner> [cache-ordner]
#
# Plattformen: linux-x86_64, linux-aarch64, macos-arm64, macos-x86_64, windows-x86_64
#
# Ergebnis: <zielordner>/lib mit den .a/.lib-Dateien. Beim Bauen eines
# Rust-Programms mit dem Crate sherpa-onnx-sys:
#   SHERPA_ONNX_LIB_DIR=<zielordner>/lib cargo build --locked ...
# Dann lädt build.rs des Crates nichts nach (es würde sonst dieselbe Datei
# ohne Prüfsumme von GitHub holen). Windows: Die Bibliotheken sind mit
# statischer CRT (/MT) gebaut, das Rust-Programm braucht deshalb
#   RUSTFLAGS="-C target-feature=+crt-static".
set -euo pipefail
hier="$(cd "$(dirname "$0")" && pwd)"
. "$hier/pins.sh"
plattform="${1:?Aufruf: sherpa-holen.sh <plattform> <zielordner> [cache-ordner]}"
ziel="${2:?Zielordner fehlt}"
cache="${3:-${TMPDIR:-/tmp}/funkloch-sherpa-cache}"

# Das Testprogramm (selbsttest/Cargo.lock) muss genau den gepinnten Crate nutzen.
if ! grep -A3 'name = "sherpa-onnx-sys"' "$hier/selbsttest/Cargo.lock" | grep -q "checksum = \"$SHERPA_CRATE_SHA256\""; then
  echo "selbsttest/Cargo.lock: sherpa-onnx-sys passt nicht zu SHERPA_CRATE_SHA256" >&2; exit 1
fi
read -r datei soll < <(sherpa_datei "$plattform") || { echo "Unbekannte Plattform: $plattform" >&2; exit 2; }
# Absolut und im Shell-Format (unter Windows /d/… statt D:\…, sonst stolpert tar)
mkdir -p "$cache" "$ziel"
cache="$(cd "$cache" && pwd)"; ziel="$(cd "$ziel" && pwd)"
laden "$SHERPA_URL/$datei" "$cache/$datei" "$soll"

rm -rf "$ziel"; mkdir -p "$ziel"
# relativer Archivname: GNU tar hielte "D:…" sonst für einen entfernten Rechner
( cd "$cache" && tar -xjf "$datei" -C "$ziel" )
stamm="${datei%.tar.bz2}"
mv "$ziel/$stamm/lib" "$ziel/lib"
rm -rf "${ziel:?}/${stamm:?}"
printf 'sherpa-onnx v%s\nQuelle: %s/%s\nSHA-256: %s\n' "$SHERPA_VERSION" "$SHERPA_URL" "$datei" "$soll" > "$ziel/VERSION.txt"
echo "sherpa-onnx ($plattform): $ziel/lib"
ls -l "$ziel/lib"
