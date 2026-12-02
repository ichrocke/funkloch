#!/usr/bin/env bash
# Baut whisper-server (whisper.cpp, MIT) aus dem Quellbaum von quellen-holen.sh:
#
#   packaging/sprache/whisper-bauen.sh <plattform> <quellordner> <zielordner> [bauordner]
#
# Plattformen: linux-x86_64, linux-aarch64, windows-x86_64, macos-arm64, macos-x86_64
#
# - Linux/Windows: ggml mit GGML_BACKEND_DL + GGML_CPU_ALL_VARIANTS, also
#   whisper-server + gemeinsame Bibliotheken + eine CPU-Variante je
#   Prozessorgeneration (ggml wählt zur Laufzeit die beste; wie die
#   llama.cpp-Pakete des KI-Moduls). So läuft es auf alten Rechnern ohne AVX2
#   und nutzt neue voll aus.
# - macOS: ein statisches Programm (für lipo). arm64 mit Metal (Shader
#   eingebettet) und Accelerate; x86_64 ohne Metal, Grundlage AVX2/FMA/F16C
#   (Intel-Macs ab 2013).
# - Ohne OpenMP (keine zusätzliche Laufzeit-Bibliothek), ohne curl/ffmpeg/SDL.
#   Windows: CRT statisch (/MT), keine VC++-Laufzeit nötig.
# Ergebnis im Zielordner: whisper-server[.exe] und ggf. Bibliotheken, keine Links.
set -euo pipefail
plattform="${1:?Aufruf: whisper-bauen.sh <plattform> <quellordner> <zielordner> [bauordner]}"
quelle="$(cd "${2:?Quellordner fehlt}" && pwd)/whisper.cpp"
ziel="${3:?Zielordner fehlt}"
bau="${4:-$(dirname "$quelle")/bau-whisper-$plattform}"

jobs="$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)"
gemeinsam=(
  -DCMAKE_BUILD_TYPE=Release
  -DBUILD_SHARED_LIBS=OFF
  -DWHISPER_BUILD_TESTS=OFF -DWHISPER_BUILD_EXAMPLES=ON -DWHISPER_BUILD_SERVER=ON
  -DWHISPER_CURL=OFF -DWHISPER_SDL2=OFF -DWHISPER_FFMPEG=OFF
  -DGGML_NATIVE=OFF -DGGML_OPENMP=OFF -DGGML_CCACHE=OFF
)
ziele=(--target whisper-server)
case "$plattform" in
  linux-x86_64|linux-aarch64)
    extra=(-DBUILD_SHARED_LIBS=ON -DGGML_BACKEND_DL=ON -DGGML_CPU_ALL_VARIANTS=ON
           -DCMAKE_BUILD_WITH_INSTALL_RPATH=ON "-DCMAKE_INSTALL_RPATH=\$ORIGIN")
    ziele=() ;;   # alles: die CPU-Varianten sind eigene Ziele
  windows-x86_64)
    extra=(-G Ninja -DBUILD_SHARED_LIBS=ON -DGGML_BACKEND_DL=ON -DGGML_CPU_ALL_VARIANTS=ON
           -DCMAKE_POLICY_DEFAULT_CMP0091=NEW -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded)
    ziele=() ;;
  macos-arm64)
    extra=(-DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0
           -DGGML_METAL=ON -DGGML_METAL_EMBED_LIBRARY=ON -DGGML_BLAS=ON) ;;
  macos-x86_64)
    extra=(-DCMAKE_OSX_ARCHITECTURES=x86_64 -DCMAKE_OSX_DEPLOYMENT_TARGET=10.15
           -DGGML_METAL=OFF -DGGML_BLAS=ON
           -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON) ;;
  *) echo "Unbekannte Plattform: $plattform" >&2; exit 2 ;;
esac

cmake -S "$quelle" -B "$bau" "${gemeinsam[@]}" "${extra[@]}"
cmake --build "$bau" --config Release -j "$jobs" ${ziele[@]+"${ziele[@]}"}

b="$bau/bin"
rm -rf "$ziel"; mkdir -p "$ziel"
case "$plattform" in
  linux-*)
    cp -L "$b/whisper-server" "$ziel/"
    # Gelinkte Bibliotheken unter ihrem soname, dazu die CPU-Varianten.
    for n in $(readelf -d "$b/whisper-server" "$b"/libwhisper.so* "$b"/libggml*.so* 2>/dev/null \
               | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort -u); do
      [ -e "$b/$n" ] && cp -L "$b/$n" "$ziel/$n"
    done
    for f in "$b"/libggml-cpu-*.so; do cp -L "$f" "$ziel/"; done
    strip --strip-unneeded "$ziel"/*
    ;;
  windows-*)
    cp "$b/whisper-server.exe" "$b/whisper.dll" "$b/ggml.dll" "$b/ggml-base.dll" "$ziel/"
    for f in "$b"/ggml-cpu-*.dll; do cp "$f" "$ziel/"; done
    ;;
  macos-*)
    cp "$b/whisper-server" "$ziel/"
    strip -x "$ziel/whisper-server"
    ;;
esac
cp "$quelle/LICENSE" "$ziel/LICENSE-whisper.cpp.txt"
echo "whisper-server ($plattform):"
ls -l "$ziel"
