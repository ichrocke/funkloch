#!/bin/sh
# Holt die gepinnte llama.cpp-Release-Datei für eine Plattform, prüft die
# SHA-256 und legt llama-server mit den nötigen Bibliotheken und den
# Lizenztexten in einen Ordner (im Modul-Archiv: llama/ neben funkloch-ki).
#
#   packaging/ki/llama-holen.sh <plattform> <zielordner> [cache-ordner]
#
# Plattformen: linux-x86_64, linux-aarch64, macos-aarch64, macos-x86_64,
#              windows-x86_64, windows-aarch64
#              Vulkan (Grafikkarte, zusätzlich zur CPU-Variante; eigenes Paket):
#              linux-x86_64-vulkan, linux-aarch64-vulkan, windows-x86_64-vulkan
#
# Es werden nur die offiziellen, unveränderten Dateien von
# github.com/ggml-org/llama.cpp benutzt (CPU-Varianten; unter macOS mit
# Metal; die Vulkan-Varianten enthalten dieselben Dateien plus ggml-vulkan,
# den Vulkan-Loader liefern wir nicht mit, der kommt mit dem Grafiktreiber).
# Symbolische Links werden aufgelöst, weil der Launcher in
# Modul-Archiven keine Links erlaubt.
set -eu

TAG="b12774"   # = llama.cpp v1.1.0 (2026-11-26), Commit 171527522
platform="$1"; dest="$2"; cache="${3:-${TMPDIR:-/tmp}/funkloch-llama-cache}"
here="$(cd "$(dirname "$0")" && pwd)"

case "$platform" in
  linux-x86_64)    asset="ubuntu-x64.tar.gz";   sha="ab5837cca2317cfb7ecb5f85b550934e7355cd9df74cdde6e106581457034dbb" ;;
  linux-aarch64)   asset="ubuntu-arm64.tar.gz"; sha="068e15b27cfaf2733855c313baad26fbce84952cbb770500e806073c41aa4214" ;;
  macos-aarch64)   asset="macos-arm64.tar.gz";  sha="70311c4751ed3221e63f47769327dd088d7400f76dcfb81c66ec843db165814d" ;;
  macos-x86_64)    asset="macos-x64.tar.gz";    sha="0368e3dbdae70065a928c130aa235efc84090bb7817c3267998f00df4e6ed862" ;;
  windows-x86_64)  asset="win-cpu-x64.zip";     sha="44b70b20f3374eec3d16a002beceefef33cc3565678caeb3eea5f6cacba61836" ;;
  windows-aarch64) asset="win-cpu-arm64.zip";   sha="0ba8524390eee562ce196a5a901ea26cc4af1ea539b932fef0e91f4a5f7c8b3c" ;;
  linux-x86_64-vulkan)   asset="ubuntu-vulkan-x64.tar.gz";   sha="75b7044df1232bd5bc78ffc753f14a5a44d9f3b5c67228b6103705c57084d02d" ;;
  linux-aarch64-vulkan)  asset="ubuntu-vulkan-arm64.tar.gz"; sha="e5023727501802ee7692396cf2a018790bb2f0acf989d8c8964bb44ea2b25c7b" ;;
  windows-x86_64-vulkan) asset="win-vulkan-x64.zip";         sha="d29a16265d26ef7598209caaf1a544cbfa6abe2858c24b0ce4ae6bff87a76f22" ;;
  *) echo "Unbekannte Plattform: $platform" >&2; exit 2 ;;
esac

file="llama-$TAG-bin-$asset"
url="https://github.com/ggml-org/llama.cpp/releases/download/$TAG/$file"
mkdir -p "$cache"
# Absolut machen: weiter unten wird in einen anderen Ordner gewechselt (unzip).
cache="$(cd "$cache" && pwd)"
if [ ! -f "$cache/$file" ]; then
  echo "Lade $url" >&2
  curl -fsSL --retry 3 -o "$cache/$file.part" "$url"
  mv "$cache/$file.part" "$cache/$file"
fi

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}
got="$(sha256 "$cache/$file")"
if [ "$got" != "$sha" ]; then
  echo "SHA-256 stimmt nicht für $file: $got (erwartet $sha)" >&2
  rm -f "$cache/$file"
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
case "$asset" in
  *.zip) (cd "$work" && unzip -q "$cache/$file") ;;
  *)     tar -xzf "$cache/$file" -C "$work" ;;
esac
src="$work"
[ -d "$work/llama-$TAG" ] && src="$work/llama-$TAG"

rm -rf "$dest"
mkdir -p "$dest"
# cp -L: Links auflösen, unter dem Namen, den die Programme suchen.
take() { cp -L "$src/$1" "$dest/$1"; }
case "$platform" in
  macos-*)
    take llama-server
    take libllama-server-impl.dylib
    for n in llama-common mtmd llama ggml ggml-base ggml-cpu ggml-blas ggml-metal ggml-rpc; do
      [ -e "$src/lib$n.1.dylib" ] && take "lib$n.1.dylib"
    done
    ;;
  linux-*)
    take llama-server
    take libllama-server-impl.so
    for n in llama-common mtmd llama ggml ggml-base; do take "lib$n.so.1"; done
    # CPU-Varianten (ggml wählt zur Laufzeit die beste für den Prozessor).
    for f in "$src"/libggml-cpu-*.so; do take "$(basename "$f")"; done
    # Vulkan-Variante: das Vulkan-Backend (lädt libvulkan.so.1 vom System).
    case "$platform" in *-vulkan) take libggml-vulkan.so ;; esac
    ;;
  windows-*)
    for f in llama-server.exe llama-server-impl.dll llama-common.dll mtmd.dll llama.dll \
             ggml.dll ggml-base.dll libomp.dll; do take "$f"; done
    for f in "$src"/ggml-cpu*.dll; do take "$(basename "$f")"; done
    # Vulkan-Variante: das Vulkan-Backend (lädt vulkan-1.dll vom Grafiktreiber).
    case "$platform" in *-vulkan) take ggml-vulkan.dll ;; esac
    ;;
esac
chmod 755 "$dest"/llama-server* 2>/dev/null || true

{
  cat "$here/LIZENZEN-llama.txt"
  if [ -f "$src/LICENSE-LLVM-OpenMP" ]; then
    line="------------------------------------------------------------------------"
    printf '\n\n%s\nLLVM OpenMP (libomp.dll)\n%s\n\n' "$line" "$line"
    cat "$src/LICENSE-LLVM-OpenMP"
  fi
} > "$dest/LIZENZEN.txt"
printf 'llama.cpp %s (v1.1.0)\nQuelle: %s\nSHA-256: %s\n' "$TAG" "$url" "$sha" > "$dest/VERSION.txt"

# Kurzer Selbsttest, wenn die Plattform zum Rechner passt.
host="$(uname -s)-$(uname -m)"
case "$platform:$host" in
  macos-aarch64:Darwin-arm64|macos-x86_64:Darwin-x86_64|linux-x86_64:Linux-x86_64|linux-aarch64:Linux-aarch64)
    "$dest/llama-server" --version >/dev/null 2>&1 || { echo "llama-server startet nicht" >&2; exit 1; }
    ;;
  # Vulkan-Pakete: Start und sauberes Ende, auch ohne Vulkan-Loader/Treiber (dann
  # wird das Backend übersprungen und es bleibt der Prozessor). Ob ein Gerät
  # gelistet wird, ist absichtlich nicht Teil der Prüfung (mit Software-Vulkan
  # kann eins auftauchen); die Ausgabe kommt ins Protokoll.
  linux-x86_64-vulkan:Linux-x86_64|linux-aarch64-vulkan:Linux-aarch64|windows-x86_64-vulkan:MINGW64_NT-*-x86_64|windows-x86_64-vulkan:MSYS_NT-*-x86_64)
    exe="$dest/llama-server"
    [ -f "$exe.exe" ] && exe="$exe.exe"
    "$exe" --version >/dev/null 2>&1 || { echo "llama-server ($platform) startet nicht" >&2; exit 1; }
    echo "llama-server --list-devices ($platform):" >&2
    if ! "$exe" --list-devices >&2; then
      echo "llama-server --list-devices ($platform) endet mit Fehler" >&2
      exit 1
    fi
    ;;
esac
if [ "$(uname -s)" = "Darwin" ] && [ "$platform" = "macos-aarch64" ]; then
  # Apple Silicon startet nur signierte Programme. Die Dateien sind von
  # llama.cpp ad hoc signiert; das muss gültig bleiben. (Die Intel-Dateien
  # sind unsigniert; Intel-Macs verlangen keine Signatur.)
  for f in "$dest"/llama-server "$dest"/*.dylib; do codesign --verify --strict "$f"; done
fi
echo "$dest"
