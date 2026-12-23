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

TAG="b13368"   # = llama.cpp v1.2.0 (2026-12-16), Commit 7b923e60a
STAND="v1.2.0"
# Intel-Macs: llama.cpp liefert seit dem 11.12.2026 keine Datei mehr dafür
# (ggml-org/llama.cpp#34402). Letzte stabile Version mit Intel-Datei ist v1.1.1.
TAG_INTEL_MAC="b12977"   # = llama.cpp v1.1.1 (2026-12-04), Commit 1579b0254
STAND_INTEL_MAC="v1.1.1"
platform="$1"; dest="$2"; cache="${3:-${TMPDIR:-/tmp}/funkloch-llama-cache}"
here="$(cd "$(dirname "$0")" && pwd)"

case "$platform" in
  linux-x86_64)    asset="ubuntu-x64.tar.gz";   sha="20bc773e5520fd593df1cd7f51d9845f4b7e565296fbda940db739727358ba83" ;;
  linux-aarch64)   asset="ubuntu-arm64.tar.gz"; sha="d8d87879ea308f4f3e6bfcd2ed2b913e39da20d1da890958607be6aa51494580" ;;
  macos-aarch64)   asset="macos-arm64.tar.gz";  sha="615d610946ca893197d29d6fe4fced29db4a65aafc06c6883617902cdf8b066c" ;;
  macos-x86_64)    asset="macos-x64.tar.gz";    sha="3c8fd1a9910907f13bb47481499222bad2ad47d23772347cb1c16663ace83a0f" ;;
  windows-x86_64)  asset="win-cpu-x64.zip";     sha="6ddc1b22f4d41c191097cb1474e6ccc64d76f006c2b178cb04c61e64cddc103f" ;;
  windows-aarch64) asset="win-cpu-arm64.zip";   sha="657c75770f99e64ad1be8714244af0889e68fa77cb12fc080867e497286c7598" ;;
  linux-x86_64-vulkan)   asset="ubuntu-vulkan-x64.tar.gz";   sha="cf3808175fe69d93f2b5283a9585638603cb61a7b4e6bb7e03fc2f8994ebddd5" ;;
  linux-aarch64-vulkan)  asset="ubuntu-vulkan-arm64.tar.gz"; sha="fc115b1915440b027e787cbeb323afca71c79f461ac3e264f0df744b0c4f31be" ;;
  windows-x86_64-vulkan) asset="win-vulkan-x64.zip";         sha="77549767d85ad0fa04d8c5823394baad7b24ee032e2f444b065c65d51e125a07" ;;
  *) echo "Unbekannte Plattform: $platform" >&2; exit 2 ;;
esac

# Ab hier meint TAG den Stand dieser Plattform.
[ "$platform" = "macos-x86_64" ] && { TAG="$TAG_INTEL_MAC"; STAND="$STAND_INTEL_MAC"; }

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
  *.zip)
    # Die Windows-Runner von GitHub haben kein unzip mehr (Dezember 2026), aber 7z.
    if command -v unzip >/dev/null 2>&1; then (cd "$work" && unzip -q "$cache/$file")
    else (cd "$work" && 7z x -y "$cache/$file" >/dev/null); fi ;;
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
  sed -e "s/@TAG@/$TAG/g" -e "s/@STAND@/$STAND/g" "$here/LIZENZEN-llama.txt"
  line="------------------------------------------------------------------------"
  case "$platform" in *-vulkan)
    # Seit v1.2.0 stecken Shaderc, SPIRV-Tools und glslang in ggml-vulkan. Der Text
    # ist licenses/LICENSE-shaderc aus llama.cpp (fehlt in den Release-Dateien).
    printf '\n\n%s\nShaderc, SPIRV-Tools, glslang (in ggml-vulkan)\n%s\n\n' "$line" "$line"
    cat "$here/LIZENZEN-shaderc.txt" ;;
  esac
  if [ -f "$src/LICENSE-LLVM-OpenMP" ]; then
    printf '\n\n%s\nLLVM OpenMP (libomp.dll)\n%s\n\n' "$line" "$line"
    cat "$src/LICENSE-LLVM-OpenMP"
  fi
} > "$dest/LIZENZEN.txt"
printf 'llama.cpp %s (%s)\nQuelle: %s\nSHA-256: %s\n' "$TAG" "$STAND" "$url" "$sha" > "$dest/VERSION.txt"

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
