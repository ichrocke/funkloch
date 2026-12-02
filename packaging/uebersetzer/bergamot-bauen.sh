#!/usr/bin/env bash
# Baut bergamot-worker (Funkloch Übersetzer) aus gepinnten Quellen.
#
#   packaging/uebersetzer/bergamot-bauen.sh <plattform> <ausgabeordner> [arbeitsordner]
#
# Plattformen: linux-x86_64, linux-aarch64, macos-arm64, macos-x86_64, windows-x86_64
# Ergebnis:    <ausgabeordner>/bergamot-worker[.exe] (gestrippt)
# Arbeitsordner (Quellen + Bauordner): Vorgabe target/uebersetzer im Repository.
#
# Holt die Quellen über bergamot-holen.sh (feste Commits, Patches), baut nur das
# Ziel bergamot-worker. Rechenkerne und Gleitkomma-GEMM je Plattform:
#   macOS arm64:   ruy (int8)    + Accelerate (System)
#   macOS x86_64:  intgemm (int8) + Accelerate (System)
#   Linux aarch64: ruy (int8)    + ruy-SGEMM
#   Linux x86_64:  intgemm (int8) + ruy-SGEMM   (kein MKL, kein OpenBLAS)
#   Windows x86_64: intgemm (int8) + ruy-SGEMM  (MSVC, statische Laufzeit /MT)
# Unter Windows muss die MSVC-Umgebung aktiv sein (vcvars64 bzw.
# ilammy/msvc-dev-cmd), das Skript läuft in der Git-Bash.
#
# Umgebungsvariablen:
#   UEBERSETZER_JOBS   parallele Bauprozesse (Vorgabe: alle Kerne)
#   UEBERSETZER_SGEMM  nur macOS: "ruy" statt Accelerate (zum Prüfen des x86-Wegs)
set -euo pipefail

plattform="${1:?Aufruf: bergamot-bauen.sh <plattform> <ausgabeordner> [arbeitsordner]}"
ausgabe="${2:?Ausgabeordner fehlt}"
hier="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$hier/../.." && pwd)"
arbeit="${3:-$repo/target/uebersetzer}"
mkdir -p "$arbeit" "$ausgabe"
arbeit="$(cd "$arbeit" && pwd)"
ausgabe="$(cd "$ausgabe" && pwd)"

"$hier/bergamot-holen.sh" "$arbeit/quelle"
commit="$(sed -n 's/^TRANSLATIONS_COMMIT="\([0-9a-f]*\)".*/\1/p' "$hier/bergamot-holen.sh")"

# Unser Programm als zusätzliches Ziel neben translator-cli einhängen
# (Quelle bleibt im Repository, CMake verweist nur darauf).
app_cmake="$arbeit/quelle/inference/src/app/CMakeLists.txt"
if ! grep -q bergamot-worker "$app_cmake"; then
  cat >> "$app_cmake" <<'EOF'

# Funkloch: bergamot-worker (packaging/uebersetzer/worker)
if(BERGAMOT_WORKER_QUELLE)
  add_executable(bergamot-worker ${BERGAMOT_WORKER_QUELLE}/bergamot_worker.cpp)
  target_link_libraries(bergamot-worker PRIVATE bergamot-translator-source)
  target_compile_definitions(bergamot-worker PRIVATE BERGAMOT_QUELL_COMMIT="${BERGAMOT_QUELL_COMMIT}")
endif()
EOF
fi

worker_quelle="$hier/worker"
exe=""
cxxflags=""
args=(
  -DCMAKE_BUILD_TYPE=Release
  -DCOMPILE_CUDA=OFF
  -DUSE_FBGEMM=OFF
  -DUSE_MKL=OFF
  -DUSE_NCCL=OFF
  -DUSE_DOXYGEN=OFF
  -DUSE_STATIC_LIBS=ON
  -DCOMPILE_TESTS=OFF
  -DCOMPILE_UNIT_TESTS=OFF
  -DSSPLIT_USE_INTERNAL_PCRE2=ON
  -DGIT_SUBMODULE=OFF
  # cpuinfo/clog und PCRE2 verlangen sehr alte CMake-Versionen (CMake 4 lehnt ab)
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5
  -DBERGAMOT_QUELL_COMMIT="$commit"
)
if [ -n "${UEBERSETZER_COMPILER_LAUNCHER:-}" ]; then
  args+=(-DCMAKE_C_COMPILER_LAUNCHER="$UEBERSETZER_COMPILER_LAUNCHER" -DCMAKE_CXX_COMPILER_LAUNCHER="$UEBERSETZER_COMPILER_LAUNCHER")
fi

# Die Bergamot-Quellen bekommen Marians ARM-Definitionen nicht mit
# (add_compile_definitions wirkt nur im Unterordner marian-fork); ohne sie sehen
# Bergamot und Marian unterschiedliche Klassen-Layouts.
arm_flags="-DARM -DFMA -DSSE -flax-vector-conversions"
ruy_sgemm=(-DUSE_RUY=ON -DUSE_RUY_SGEMM=ON)

case "$plattform" in
  macos-arm64)
    # Nur auf einem arm64-Mac (Marians TargetArch.cmake kennt "arm64" in
    # CMAKE_OSX_ARCHITECTURES nicht, erkennt arm64 aber am Compiler).
    args+=(-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0 -DBUILD_ARCH=armv8-a)
    cxxflags="$arm_flags"
    if [ "${UEBERSETZER_SGEMM:-}" = ruy ]; then args+=(-DUSE_APPLE_ACCELERATE=OFF -DUSE_RUY_SGEMM=ON); fi
    ;;
  macos-x86_64)
    # Mindestens macOS 11: älteres lehnt die libc++ aktueller SDKs ab
    args+=(-DCMAKE_OSX_ARCHITECTURES=x86_64 -DCMAKE_SYSTEM_PROCESSOR=x86_64
           -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0 -DBUILD_ARCH=x86-64-v2)
    if [ "${UEBERSETZER_SGEMM:-}" = ruy ]; then args+=(-DUSE_APPLE_ACCELERATE=OFF "${ruy_sgemm[@]}"); fi
    ;;
  linux-x86_64)
    args+=(-DBUILD_ARCH=x86-64-v2 "${ruy_sgemm[@]}"
           "-DCMAKE_EXE_LINKER_FLAGS=-static-libstdc++ -static-libgcc")
    ;;
  linux-aarch64)
    args+=(-DBUILD_ARCH=armv8-a
           "-DCMAKE_EXE_LINKER_FLAGS=-static-libstdc++ -static-libgcc")
    cxxflags="$arm_flags"
    ;;
  windows-x86_64)
    exe=".exe"
    command -v cl >/dev/null || { echo "cl.exe nicht gefunden – MSVC-Umgebung fehlt" >&2; exit 1; }
    # In der Git-Bash liegt /usr/bin/link.exe (coreutils) im Suchpfad; den
    # MSVC-Linker neben cl.exe ausdrücklich nennen (wie in release.yml).
    msvc_bin="$(cygpath -m "$(dirname "$(command -v cl)")")"
    args+=(-G Ninja -DCMAKE_C_COMPILER=cl -DCMAKE_CXX_COMPILER=cl
           "-DCMAKE_LINKER=$msvc_bin/link.exe" "-DCMAKE_AR=$msvc_bin/lib.exe"
           -DBUILD_ARCH=x86-64-v2 "${ruy_sgemm[@]}"
           -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded
           "-DCMAKE_C_FLAGS_RELEASE=/MT /O2 /DNDEBUG")
    # Git-Bash: Pfade für CMake/MSVC in Windows-Form
    worker_quelle="$(cygpath -m "$worker_quelle")"
    ;;
  *) echo "Unbekannte Plattform: $plattform" >&2; exit 2 ;;
esac
if [ -n "$cxxflags" ]; then args+=("-DCMAKE_CXX_FLAGS=$cxxflags"); fi
args+=(-DBERGAMOT_WORKER_QUELLE="$worker_quelle")

bau="$arbeit/bau-$plattform"
mkdir -p "$bau"
quelle="$arbeit/quelle/inference"
if [ "$plattform" = windows-x86_64 ]; then quelle="$(cygpath -m "$quelle")"; fi

jobs="${UEBERSETZER_JOBS:-$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo "${NUMBER_OF_PROCESSORS:-4}")}"
echo "Konfiguriere ($plattform)"
(cd "$bau" && cmake "$quelle" "${args[@]}")
echo "Baue bergamot-worker mit $jobs Prozessen"
weiter=()
# Ninja (Windows): bei Fehlern weiterbauen, damit ein CI-Lauf alle Fehler zeigt
if [ "$plattform" = windows-x86_64 ]; then weiter=(-- -k 0); fi
cmake --build "$bau" --target bergamot-worker --parallel "$jobs" ${weiter[@]+"${weiter[@]}"}

programm="$(find "$bau" -name "bergamot-worker$exe" -type f | head -n 1)"
test -n "$programm"
cp "$programm" "$ausgabe/bergamot-worker$exe"
case "$plattform" in
  macos-*) strip -x "$ausgabe/bergamot-worker" ;;
  linux-*) strip --strip-unneeded "$ausgabe/bergamot-worker" ;;
esac
echo "Fertig: $ausgabe/bergamot-worker$exe ($(wc -c < "$ausgabe/bergamot-worker$exe") Bytes)"
