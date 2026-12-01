#!/bin/sh
# Packt das Modul-Archiv von Funkloch KI (FUNKLOCH.md §6): funkloch-ki,
# module.toml, Lizenzen und llama/ (llama-server aus llama.cpp, siehe
# llama-holen.sh).
#
#   packaging/ki/make-ki-module.sh <version> <plattform> <funkloch-ki> \
#     <third-party-lizenzen.txt> <zielordner> [cache-ordner]
#
# Der Cache-Ordner (oder die Umgebungsvariable FUNKLOCH_LLAMA_CACHE) hält die
# geladenen llama.cpp-Dateien; ohne ihn lädt llama-holen.sh nach $TMPDIR neu.
# Aufruf aus packaging/module/liste.sh (modul_packen) ohne den 6. Parameter.
#
# Beispiel:
#   packaging/ki/make-ki-module.sh 0.1.0 macos-aarch64 \
#     target/aarch64-apple-darwin/release/funkloch-ki \
#     licenses/THIRD-PARTY-funkloch-ki.txt dist
#
# Ergebnis: <zielordner>/funkloch-ki-<plattform>.tar.gz (Windows: .zip).
# Vulkan-Varianten (Grafikkarte) als eigenes Paket neben der CPU-Variante:
# Plattform linux-x86_64-vulkan, linux-aarch64-vulkan oder windows-x86_64-vulkan
# ergibt funkloch-ki-linux-x86_64-vulkan.tar.gz usw. (Windows: .zip). module.toml ist in beiden
# Varianten gleich (die Plattform steht nur im Katalog, nicht im Paket).
# macOS bewusst je Architektur (macos-aarch64, macos-x86_64) statt
# universell: llama.cpp liefert getrennte Dateien, so ist jeder Download
# nur halb so groß.
set -eu
export COPYFILE_DISABLE=1

version="$1"; platform="$2"; bin="$3"; third="$4"; out="$5"; cache="${6:-${FUNKLOCH_LLAMA_CACHE:-}}"
id="funkloch-ki"
root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

exe="$id"
case "$platform" in
  windows-*) exe="$id.exe" ;;
esac

cp "$bin" "$work/$exe"
chmod 755 "$work/$exe"
cat > "$work/module.toml" <<TOML
id = "$id"
version = "$version"
executable = "$id"
accepts_packs = ["gguf"]
TOML
cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$work/"
cp "$third" "$work/THIRD-PARTY-LICENSES.txt"
if [ -n "$cache" ]; then
  "$root/packaging/ki/llama-holen.sh" "$platform" "$work/llama" "$cache" >/dev/null
else
  "$root/packaging/ki/llama-holen.sh" "$platform" "$work/llama" >/dev/null
fi

mkdir -p "$out"
out="$(cd "$out" && pwd)"
files="module.toml $exe LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.txt llama"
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
